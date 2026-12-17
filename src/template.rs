//! Template matching: find where a small image appears inside a bigger one.

use crate::error::{Error, Result};
use crate::pixels::{bgra_to_gray, check_buffer, rgba_to_gray, to_gray};
use crate::pool;
use std::path::Path;

/// Default minimum similarity score for a hit (0.0 – 1.0).
pub const DEFAULT_CONFIDENCE: f32 = 0.90;

/// A hit this good ends the search early: nothing else could be a clearly better match.
const CERTAIN_SCORE: f32 = 0.99;

/// Maximum pyramid depth for the coarse-to-fine search. Four levels shrink a 1080p frame
/// to about 240×135 for the first pass, which is where most of the speed comes from.
const MAX_PYRAMID_LEVELS: usize = 4;

/// Smallest template side (in pixels) allowed at the coarsest pyramid level. Below this
/// the shrunken template no longer carries enough detail and real matches get missed.
const MIN_COARSE_SIDE: u32 = 8;

/// Picks the deepest pyramid that still leaves the template at least `MIN_COARSE_SIDE`
/// pixels on its shorter side: 64 px → 4 levels, 32 px → 3, 16 px → 2, smaller → 1.
fn pyramid_levels(width: u32, height: u32) -> usize {
    let side = width.min(height) / MIN_COARSE_SIDE;
    let levels = if side == 0 {
        1
    } else {
        side.ilog2() as usize + 1
    };
    levels.clamp(1, MAX_PYRAMID_LEVELS)
}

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
    /// Skip the alignment retry (see [`Template::find`]). Up to ~4× faster when the
    /// template is *not* on screen, but misses some targets that sit at odd pixel
    /// positions. Default `false`.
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

/// One compiled search pattern: the whole template, or the template minus its first
/// `dx` columns / `dy` rows (see [`Template::find`] for why those exist).
struct Variant {
    matcher: corrmatch::Matcher,
    dx: u32,
    dy: u32,
}

impl Variant {
    fn build(
        gray: &[u8],
        width: u32,
        height: u32,
        dx: u32,
        dy: u32,
        levels: usize,
    ) -> Result<Option<Self>> {
        let (w, h) = (width - dx, height - dy);
        let mut pixels = Vec::with_capacity((w * h) as usize);
        for row in dy..height {
            let start = (row * width + dx) as usize;
            pixels.extend_from_slice(&gray[start..start + w as usize]);
        }
        if pixels.iter().all(|&p| p == pixels[0]) {
            return Ok(None);
        }
        let template = corrmatch::Template::new(pixels, w as usize, h as usize)
            .map_err(|e| Error::Matcher(e.to_string()))?;
        let mut compile = corrmatch::CompileConfigNoRot::default();
        compile.max_levels = levels;
        let compiled = corrmatch::CompiledTemplate::compile_unrotated(&template, compile)
            .map_err(|e| Error::Matcher(e.to_string()))?;
        let mut config = corrmatch::MatchConfig::default();
        config.parallel = true;
        config.max_image_levels = levels;
        let matcher = corrmatch::Matcher::new(compiled)
            .try_with_config(config)
            .map_err(|e| Error::Matcher(e.to_string()))?;
        Ok(Some(Self { matcher, dx, dy }))
    }
}

/// A template image, pre-processed once so every search afterwards is as fast as possible.
///
/// Build it once, then call [`Template::find`] as often as you like. It is `Send + Sync`,
/// so it can be shared across threads.
pub struct Template {
    width: u32,
    height: u32,
    /// Grayscale template pixels, kept to score alignment-retry hits exactly.
    gray: Vec<u8>,
    main: Variant,
    shifted: Vec<Variant>,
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
        let levels = pyramid_levels(width, height);
        let main =
            Variant::build(&gray, width, height, 0, 0, levels)?.ok_or(Error::FlatTemplate)?;
        let mut shifted = Vec::new();
        // Without a pyramid the search is exhaustive and alignment cannot hide a target.
        if levels > 1 {
            // One level shallower than the main pass: deeper levels also misalign (in steps
            // of 4, 8 px), and a shallower retry recovers most of those targets. Never go
            // below 2 levels, which would turn the retry into a slow exhaustive search.
            let retry_levels = (levels - 1).max(2);
            for (dx, dy) in [(1, 0), (0, 1), (1, 1)] {
                if let Some(variant) = Variant::build(&gray, width, height, dx, dy, retry_levels)? {
                    shifted.push(variant);
                }
            }
        }
        Ok(Self {
            width,
            height,
            gray,
            main,
            shifted,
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
    /// **How it stays fast:** the search runs on shrunken copies of both images first
    /// (an image pyramid) and only refines the best spots at full size. Shrinking
    /// averages 2×2 pixel blocks, so a target at an odd x or y lines up differently
    /// with the blocks than the template does, and can be missed. When the first pass
    /// finds nothing, the search is repeated with the template shifted by one pixel
    /// (unless [`FindOptions::fast`] is set), which catches those targets.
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
        let view = corrmatch::ImageView::from_slice(haystack, width as usize, height as usize)
            .map_err(|e| Error::Matcher(e.to_string()))?;
        let retries: &[Variant] = if options.fast { &[] } else { &self.shifted };
        let mut best: Option<Match> = None;
        for variant in std::iter::once(&self.main).chain(retries) {
            let found = match pool::run(options.threads, || variant.matcher.match_image(view))? {
                Ok(found) => found,
                Err(error) => {
                    no_candidates_is_none(error)?;
                    continue;
                }
            };
            if let Some(hit) =
                self.accept(variant, found, haystack, width, height, options.confidence)
                && best.is_none_or(|b| hit.score > b.score)
            {
                best = Some(hit);
            }
            // A near-perfect hit cannot be beaten in a meaningful way: stop here. A merely
            // good one may be a look-alike (another glyph, a similar icon) while the real
            // target was hidden by pyramid alignment, so keep looking.
            if best.is_some_and(|b| b.score >= CERTAIN_SCORE) {
                break;
            }
        }
        Ok(best)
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
        let view = corrmatch::ImageView::from_slice(haystack, width as usize, height as usize)
            .map_err(|e| Error::Matcher(e.to_string()))?;
        // Ask for extra candidates: some will be near-duplicates of the same hit.
        let k = max_results.saturating_mul(3).max(8);
        let retries: &[Variant] = if options.fast { &[] } else { &self.shifted };
        let mut hits = Vec::new();
        for variant in std::iter::once(&self.main).chain(retries) {
            let candidates = match pool::run(options.threads, || {
                variant.matcher.match_image_topk(view, k)
            })? {
                Ok(candidates) => candidates,
                Err(error) => {
                    no_candidates_is_none(error)?;
                    continue;
                }
            };
            hits.extend(candidates.into_iter().filter_map(|found| {
                self.accept(variant, found, haystack, width, height, options.confidence)
            }));
        }
        hits.sort_by(|a, b| b.score.total_cmp(&a.score));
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

    /// Converts a raw candidate into a [`Match`] for the full template, or `None` if it
    /// scores below `confidence`. Candidates from shifted variants are re-scored with
    /// the full template, so every reported score means the same thing.
    fn accept(
        &self,
        variant: &Variant,
        found: corrmatch::Match,
        haystack: &[u8],
        width: u32,
        height: u32,
        confidence: f32,
    ) -> Option<Match> {
        if found.score.is_nan() || found.score < confidence - 0.05 {
            return None;
        }
        let max_x = (width - self.width) as f32;
        let max_y = (height - self.height) as f32;
        let x = (found.x.round() - variant.dx as f32).clamp(0.0, max_x) as u32;
        let y = (found.y.round() - variant.dy as f32).clamp(0.0, max_y) as u32;
        let score = if variant.dx == 0 && variant.dy == 0 {
            found.score
        } else {
            zncc_at(&self.gray, self.width, self.height, haystack, width, x, y)
        };
        if score.is_nan() || score < confidence {
            return None;
        }
        Some(Match {
            x: x as i32,
            y: y as i32,
            width: self.width,
            height: self.height,
            score: score.min(1.0),
        })
    }
}

/// Exact zero-mean normalized cross-correlation of the template placed at `(x, y)`.
fn zncc_at(template: &[u8], tw: u32, th: u32, image: &[u8], iw: u32, x: u32, y: u32) -> f32 {
    let n = f64::from(tw * th);
    let (mut st, mut si, mut stt, mut sii, mut sti) = (0u64, 0u64, 0u64, 0u64, 0u64);
    for row in 0..th {
        let t = &template[(row * tw) as usize..((row + 1) * tw) as usize];
        let start = ((y + row) * iw + x) as usize;
        let i = &image[start..start + tw as usize];
        for (&a, &b) in t.iter().zip(i) {
            let (a, b) = (u64::from(a), u64::from(b));
            st += a;
            si += b;
            stt += a * a;
            sii += b * b;
            sti += a * b;
        }
    }
    let (st, si) = (st as f64, si as f64);
    let cov = sti as f64 - st * si / n;
    let var_t = stt as f64 - st * st / n;
    let var_i = sii as f64 - si * si / n;
    if var_t <= 0.0 || var_i <= 0.0 {
        return 0.0;
    }
    (cov / (var_t * var_i).sqrt()) as f32
}

/// corrmatch reports "no candidate survived the coarse pass" as an error;
/// for us that simply means "not found".
fn no_candidates_is_none(error: corrmatch::CorrMatchError) -> Result<()> {
    match error {
        corrmatch::CorrMatchError::NoCandidates { .. } => Ok(()),
        other => {
            let message = other.to_string();
            if message.contains("no candidates") {
                Ok(())
            } else {
                Err(Error::Matcher(message))
            }
        }
    }
}
