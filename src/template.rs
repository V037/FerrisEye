//! Template matching: find where a small image appears inside a bigger one.

use crate::error::{Error, Result};
use crate::pixels::{bgra_to_gray, check_buffer, rgba_to_gray, to_gray};
use crate::pool;
use crate::search::Engine;
use std::path::Path;

/// Default minimum similarity score for a hit (0.0 – 1.0).
pub const DEFAULT_CONFIDENCE: f32 = 0.90;

/// Where a template was found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Match {
    /// Left edge of the match. Can be negative for screen matches on a monitor
    /// left of / above the primary one.
    pub x: i32,
    /// Top edge of the match.
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Similarity in `-1.0 ..= 1.0` (zero-mean normalized cross-correlation).
    /// `1.0` is a pixel-perfect match; real hits are usually above `0.9`.
    pub score: f32,
}

impl Match {
    /// Center point of the match, handy for clicking.
    pub fn center(&self) -> (i32, i32) {
        (
            self.x + (self.width / 2) as i32,
            self.y + (self.height / 2) as i32,
        )
    }

    /// Returns the same match moved by `(dx, dy)`.
    pub fn offset(self, dx: i32, dy: i32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            ..self
        }
    }
}

/// Search settings.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct FindOptions {
    /// Minimum score for a hit. Default `0.90`. Lower finds more, with more false hits.
    pub confidence: f32,
    /// Worker threads. `0` (default) uses every core.
    pub threads: usize,
    /// Search the shrunken image only with the unshifted template (see
    /// [`Template::find`]). About 2× less coarse work (typically ~15–25 % faster
    /// end-to-end), but misses more targets that sit at odd pixel positions.
    /// Default `false`.
    pub fast: bool,
}

impl Default for FindOptions {
    fn default() -> Self {
        Self {
            confidence: DEFAULT_CONFIDENCE,
            threads: 0,
            fast: false,
        }
    }
}

impl FindOptions {
    pub fn with_confidence(mut self, confidence: f32) -> Self {
        self.confidence = confidence;
        self
    }

    pub fn with_threads(mut self, threads: usize) -> Self {
        self.threads = threads;
        self
    }

    pub fn with_fast(mut self, fast: bool) -> Self {
        self.fast = fast;
        self
    }
}

/// A template image, pre-processed once so every search afterwards is as fast as possible.
///
/// Build it once, then call [`Template::find`] as often as you like. It is `Send + Sync`,
/// so it can be shared across threads.
pub struct Template {
    width: u32,
    height: u32,
    engine: Engine,
}

impl std::fmt::Debug for Template {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Template")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

impl Template {
    /// Loads a template from an image file (PNG, JPEG or BMP).
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Self::from_image(&image::open(path)?)
    }

    /// Decodes a template from encoded file bytes (PNG, JPEG or BMP).
    pub fn from_bytes(encoded: &[u8]) -> Result<Self> {
        Self::from_image(&image::load_from_memory(encoded)?)
    }

    /// Builds a template from an already decoded image.
    pub fn from_image(image: &image::DynamicImage) -> Result<Self> {
        let gray = to_gray(image);
        let (width, height) = gray.dimensions();
        Self::from_gray(gray.into_raw(), width, height)
    }

    /// Builds a template from packed RGBA bytes.
    pub fn from_rgba(rgba: &[u8], width: u32, height: u32) -> Result<Self> {
        Self::from_gray(rgba_to_gray(rgba, width, height)?, width, height)
    }

    /// Builds a template from packed BGRA bytes (for example a crop of a screenshot).
    pub fn from_bgra(bgra: &[u8], width: u32, height: u32) -> Result<Self> {
        Self::from_gray(bgra_to_gray(bgra, width, height)?, width, height)
    }

    /// Builds a template from 8-bit grayscale pixels, row by row.
    pub fn from_gray(gray: Vec<u8>, width: u32, height: u32) -> Result<Self> {
        check_buffer(&gray, width, height, 1)?;
        let engine = Engine::new(&gray, width, height).ok_or(Error::FlatTemplate)?;
        Ok(Self {
            width,
            height,
            engine,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Finds the best match in a grayscale image (`width × height` bytes, row by row).
    ///
    /// Returns `Ok(None)` when nothing scores at least `options.confidence`, or when the
    /// template is bigger than the image.
    ///
    /// **How it stays fast:** the search scans a shrunken copy of both images first
    /// (an image pyramid) and only refines the best spots at full size. Shrinking
    /// averages blocks of pixels, so a target that is not aligned with the blocks looks
    /// a little different from the shrunken template. The shrunken image is therefore
    /// also searched with the template shifted by half a block (unless
    /// [`FindOptions::fast`] is set), and many candidate spots are refined, not just
    /// the best one. A search costs about the same whether or not the template is there.
    pub fn find(
        &self,
        haystack: &[u8],
        width: u32,
        height: u32,
        options: &FindOptions,
    ) -> Result<Option<Match>> {
        check_buffer(haystack, width, height, 1)?;
        if self.width > width || self.height > height {
            return Ok(None);
        }
        let found = self.search(haystack, width, height, options, self.engine.candidates)?;
        Ok(found
            .into_iter()
            .next()
            .and_then(|hit| self.accept(hit, options.confidence)))
    }

    /// Finds up to `max_results` separate matches, best first. Overlapping hits on the
    /// same spot are merged, so each object is reported once.
    pub fn find_all(
        &self,
        haystack: &[u8],
        width: u32,
        height: u32,
        options: &FindOptions,
        max_results: usize,
    ) -> Result<Vec<Match>> {
        check_buffer(haystack, width, height, 1)?;
        if max_results == 0 || self.width > width || self.height > height {
            return Ok(Vec::new());
        }
        // Ask for extra candidates: some will be near-duplicates of the same hit.
        let limit = self.engine.candidates.max(max_results.saturating_mul(3));
        let hits = self.search(haystack, width, height, options, limit)?;
        let hits = hits
            .into_iter()
            .filter_map(|hit| self.accept(hit, options.confidence));
        let mut kept: Vec<Match> = Vec::with_capacity(max_results);
        for hit in hits {
            let overlaps = kept.iter().any(|k| {
                (k.x - hit.x).unsigned_abs() < self.width.div_ceil(2)
                    && (k.y - hit.y).unsigned_abs() < self.height.div_ceil(2)
            });
            if !overlaps {
                kept.push(hit);
                if kept.len() == max_results {
                    break;
                }
            }
        }
        Ok(kept)
    }

    /// Finds the best match in any decoded image.
    pub fn find_in_image(
        &self,
        image: &image::DynamicImage,
        options: &FindOptions,
    ) -> Result<Option<Match>> {
        let gray = to_gray(image);
        self.find(gray.as_raw(), gray.width(), gray.height(), options)
    }

    /// Finds up to `max_results` matches in any decoded image.
    pub fn find_all_in_image(
        &self,
        image: &image::DynamicImage,
        options: &FindOptions,
        max_results: usize,
    ) -> Result<Vec<Match>> {
        let gray = to_gray(image);
        self.find_all(
            gray.as_raw(),
            gray.width(),
            gray.height(),
            options,
            max_results,
        )
    }

    fn search(
        &self,
        haystack: &[u8],
        width: u32,
        height: u32,
        options: &FindOptions,
        limit: usize,
    ) -> Result<Vec<crate::search::Candidate>> {
        pool::run(options.threads, || {
            self.engine.search(
                haystack,
                width as usize,
                height as usize,
                options.fast,
                limit,
            )
        })
    }

    /// A [`Match`] for a search result, or `None` if it scores below `confidence`.
    fn accept(&self, hit: crate::search::Candidate, confidence: f32) -> Option<Match> {
        if hit.score.is_nan() || hit.score < confidence {
            return None;
        }
        Some(Match {
            x: hit.x as i32,
            y: hit.y as i32,
            width: self.width,
            height: self.height,
            score: hit.score.min(1.0),
        })
    }
}
