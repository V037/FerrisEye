//! Text recognition with the OCR engine built into Windows 10 and 11.
//!
//! No model download and no extra install: it uses the language packs already on the
//! machine. Accuracy is good for UI text and printed fonts, weaker for stylized game fonts.

use crate::capture::Screen;
use crate::error::{Error, Result};
use crate::pixels::{Region, crop};
use crate::text::{OcrWord, TextMatch, contains_phrase, find_phrase};
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::core::HSTRING;

fn err(e: impl std::fmt::Display) -> Error {
    Error::Ocr(e.to_string())
}

/// Recognized text plus the position of every word.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OcrResult {
    /// All text, lines separated by newlines.
    pub text: String,
    pub words: Vec<OcrWord>,
}

impl OcrResult {
    /// Case- and punctuation-insensitive phrase search.
    pub fn contains(&self, phrase: &str) -> bool {
        contains_phrase(&self.text, phrase)
    }

    /// Bounding box of the first occurrence of `phrase`.
    pub fn find(&self, phrase: &str) -> Option<TextMatch> {
        find_phrase(&self.words, phrase)
    }

    fn offset(mut self, dx: i32, dy: i32) -> Self {
        for word in &mut self.words {
            word.x += dx;
            word.y += dy;
        }
        self
    }
}

/// A Windows OCR engine. Cheap to clone; create it once and reuse it.
#[derive(Clone)]
pub struct Ocr {
    engine: OcrEngine,
}

impl std::fmt::Debug for Ocr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ocr").finish_non_exhaustive()
    }
}

impl Ocr {
    /// Uses the languages from the Windows user profile.
    pub fn new() -> Result<Self> {
        OcrEngine::TryCreateFromUserProfileLanguages()
            .map(|engine| Self { engine })
            .map_err(|e| {
                err(format!(
                    "no OCR language pack is installed ({e}); add one in Settings > Time & language"
                ))
            })
    }

    /// Uses a specific language, e.g. `"en-US"` or `"it-IT"`. Its OCR pack must be installed.
    pub fn with_language(tag: &str) -> Result<Self> {
        let language = Language::CreateLanguage(&HSTRING::from(tag)).map_err(err)?;
        OcrEngine::TryCreateFromLanguage(&language)
            .map(|engine| Self { engine })
            .map_err(|e| err(format!("OCR language '{tag}' is not installed ({e})")))
    }

    /// Largest width or height Windows OCR accepts; bigger images must be cropped.
    pub fn max_dimension() -> u32 {
        OcrEngine::MaxImageDimension().unwrap_or(10_000)
    }

    /// Reads text from BGRA pixels.
    pub fn recognize_bgra(&self, bgra: &[u8], width: u32, height: u32) -> Result<OcrResult> {
        crate::pixels::check_buffer(bgra, width, height, 4)?;
        let max = Self::max_dimension();
        if width > max || height > max {
            return Err(err(format!(
                "image is {width}x{height}; Windows OCR accepts at most {max}x{max}, crop it first"
            )));
        }
        let writer = DataWriter::new().map_err(err)?;
        writer.WriteBytes(bgra).map_err(err)?;
        let buffer = writer.DetachBuffer().map_err(err)?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &buffer,
            BitmapPixelFormat::Bgra8,
            width as i32,
            height as i32,
        )
        .map_err(err)?;
        // Blocks until the async recognition finishes (no busy-waiting).
        let result = self
            .engine
            .RecognizeAsync(&bitmap)
            .map_err(err)?
            .join()
            .map_err(err)?;

        let mut words = Vec::new();
        let mut lines_text = Vec::new();
        for line in result.Lines().map_err(err)? {
            lines_text.push(line.Text().map_err(err)?.to_string_lossy());
            for word in line.Words().map_err(err)? {
                let rect = word.BoundingRect().map_err(err)?;
                words.push(OcrWord {
                    text: word.Text().map_err(err)?.to_string_lossy(),
                    x: rect.X.round() as i32,
                    y: rect.Y.round() as i32,
                    width: rect.Width.round() as i32,
                    height: rect.Height.round() as i32,
                });
            }
        }
        Ok(OcrResult {
            text: lines_text.join("\n"),
            words,
        })
    }

    /// Reads text from any decoded image.
    pub fn recognize_image(&self, image: &image::DynamicImage) -> Result<OcrResult> {
        let rgba = image.to_rgba8();
        let (width, height) = rgba.dimensions();
        let mut bgra = rgba.into_raw();
        for pixel in bgra.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        self.recognize_bgra(&bgra, width, height)
    }

    /// Reads text from an image file.
    pub fn recognize_file(&self, path: impl AsRef<std::path::Path>) -> Result<OcrResult> {
        self.recognize_image(&image::open(path)?)
    }

    /// Captures the screen (or a `region` of it) and reads the text.
    /// Word positions are returned in desktop coordinates, ready for clicking.
    pub fn recognize_screen(
        &self,
        screen: &mut Screen,
        region: Option<Region>,
    ) -> Result<OcrResult> {
        let frame = screen.capture_bgra()?;
        let (ox, oy) = (frame.origin_x, frame.origin_y);
        match region {
            Some(region) => {
                let pixels = crop(frame.data, frame.width, frame.height, 4, region)?;
                Ok(self
                    .recognize_bgra(&pixels, region.width, region.height)?
                    .offset(ox + region.x as i32, oy + region.y as i32))
            }
            None => Ok(self
                .recognize_bgra(frame.data, frame.width, frame.height)?
                .offset(ox, oy)),
        }
    }
}
