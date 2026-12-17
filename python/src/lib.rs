//! Python bindings. The GIL is released during every capture, search and OCR call,
//! so other Python threads keep running while Rust works.

// Python keyword arguments map to many Rust parameters; that is fine here.
#![allow(clippy::too_many_arguments)]

use ::ferriseye as fe;
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;

fn py_err(error: fe::Error) -> PyErr {
    match error {
        fe::Error::ImageLoad(_)
        | fe::Error::EmptyImage
        | fe::Error::FlatTemplate
        | fe::Error::BufferSize { .. }
        | fe::Error::InvalidRegion
        | fe::Error::TooLarge => PyValueError::new_err(error.to_string()),
        _ => PyRuntimeError::new_err(error.to_string()),
    }
}

fn options(confidence: f32, threads: usize, fast: bool) -> PyResult<fe::FindOptions> {
    if !(-1.0..=1.0).contains(&confidence) {
        return Err(PyValueError::new_err(
            "confidence must be between -1.0 and 1.0",
        ));
    }
    Ok(fe::FindOptions::default()
        .with_confidence(confidence)
        .with_threads(threads)
        .with_fast(fast))
}

/// Where a template was found. `x`, `y` are the top-left corner.
#[pyclass(frozen, module = "ferriseye", name = "Match")]
#[derive(Clone)]
struct PyMatch {
    #[pyo3(get)]
    x: i32,
    #[pyo3(get)]
    y: i32,
    #[pyo3(get)]
    width: u32,
    #[pyo3(get)]
    height: u32,
    /// Similarity, 1.0 = pixel-perfect.
    #[pyo3(get)]
    score: f32,
}

impl From<fe::Match> for PyMatch {
    fn from(m: fe::Match) -> Self {
        Self {
            x: m.x,
            y: m.y,
            width: m.width,
            height: m.height,
            score: m.score,
        }
    }
}

#[pymethods]
impl PyMatch {
    /// Center point `(x, y)`, handy for clicking.
    #[getter]
    fn center(&self) -> (i32, i32) {
        (
            self.x + (self.width / 2) as i32,
            self.y + (self.height / 2) as i32,
        )
    }

    /// `(x, y, width, height)`
    #[getter]
    fn rect(&self) -> (i32, i32, u32, u32) {
        (self.x, self.y, self.width, self.height)
    }

    fn __repr__(&self) -> String {
        format!(
            "Match(x={}, y={}, width={}, height={}, score={:.4})",
            self.x, self.y, self.width, self.height, self.score
        )
    }
}

/// A word or phrase found by OCR, with its box.
#[pyclass(frozen, module = "ferriseye", name = "TextBox")]
#[derive(Clone)]
struct PyTextBox {
    #[pyo3(get)]
    text: String,
    #[pyo3(get)]
    x: i32,
    #[pyo3(get)]
    y: i32,
    #[pyo3(get)]
    width: i32,
    #[pyo3(get)]
    height: i32,
}

#[pymethods]
impl PyTextBox {
    #[getter]
    fn center(&self) -> (i32, i32) {
        (self.x + self.width / 2, self.y + self.height / 2)
    }

    #[getter]
    fn rect(&self) -> (i32, i32, i32, i32) {
        (self.x, self.y, self.width, self.height)
    }

    fn __repr__(&self) -> String {
        format!(
            "TextBox(text={:?}, x={}, y={}, width={}, height={})",
            self.text, self.x, self.y, self.width, self.height
        )
    }
}

impl From<fe::OcrWord> for PyTextBox {
    fn from(w: fe::OcrWord) -> Self {
        Self {
            text: w.text,
            x: w.x,
            y: w.y,
            width: w.width,
            height: w.height,
        }
    }
}

impl From<fe::TextMatch> for PyTextBox {
    fn from(w: fe::TextMatch) -> Self {
        Self {
            text: w.text,
            x: w.x,
            y: w.y,
            width: w.width,
            height: w.height,
        }
    }
}

/// A pre-processed template image. Build once, search many times.
///
/// >>> t = Template("button.png")
/// >>> t.find_in_file("screenshot.png")
/// Match(x=812, y=440, width=64, height=32, score=0.9987)
#[pyclass(frozen, module = "ferriseye", name = "Template")]
struct PyTemplate {
    inner: fe::Template,
}

#[pymethods]
impl PyTemplate {
    /// Load a template from an image file (PNG, JPEG, BMP).
    #[new]
    fn new(py: Python<'_>, path: std::path::PathBuf) -> PyResult<Self> {
        let inner = py.detach(|| fe::Template::open(path)).map_err(py_err)?;
        Ok(Self { inner })
    }

    /// Decode a template from encoded image bytes (the contents of a PNG/JPEG/BMP file).
    #[staticmethod]
    fn from_bytes(data: &[u8]) -> PyResult<Self> {
        Ok(Self {
            inner: fe::Template::from_bytes(data).map_err(py_err)?,
        })
    }

    /// Build a template from raw grayscale pixels (1 byte per pixel).
    #[staticmethod]
    fn from_gray(data: &[u8], width: u32, height: u32) -> PyResult<Self> {
        Ok(Self {
            inner: fe::Template::from_gray(data.to_vec(), width, height).map_err(py_err)?,
        })
    }

    /// Build a template from raw RGBA pixels (4 bytes per pixel).
    #[staticmethod]
    fn from_rgba(data: &[u8], width: u32, height: u32) -> PyResult<Self> {
        Ok(Self {
            inner: fe::Template::from_rgba(data, width, height).map_err(py_err)?,
        })
    }

    /// Build a template from raw BGRA pixels, e.g. a crop of `Screen.capture_bgra()`.
    #[staticmethod]
    fn from_bgra(data: &[u8], width: u32, height: u32) -> PyResult<Self> {
        Ok(Self {
            inner: fe::Template::from_bgra(data, width, height).map_err(py_err)?,
        })
    }

    #[getter]
    fn width(&self) -> u32 {
        self.inner.width()
    }

    #[getter]
    fn height(&self) -> u32 {
        self.inner.height()
    }

    /// Best match in a grayscale buffer, or None.
    #[pyo3(signature = (data, width, height, confidence=0.9, threads=0, fast=false))]
    fn find_in_gray(
        &self,
        py: Python<'_>,
        data: &[u8],
        width: u32,
        height: u32,
        confidence: f32,
        threads: usize,
        fast: bool,
    ) -> PyResult<Option<PyMatch>> {
        let opts = options(confidence, threads, fast)?;
        py.detach(|| self.inner.find(data, width, height, &opts))
            .map(|m| m.map(Into::into))
            .map_err(py_err)
    }

    /// Up to `max_results` matches in a grayscale buffer, best first.
    #[pyo3(signature = (data, width, height, max_results=10, confidence=0.9, threads=0, fast=false))]
    fn find_all_in_gray(
        &self,
        py: Python<'_>,
        data: &[u8],
        width: u32,
        height: u32,
        max_results: usize,
        confidence: f32,
        threads: usize,
        fast: bool,
    ) -> PyResult<Vec<PyMatch>> {
        let opts = options(confidence, threads, fast)?;
        py.detach(|| self.inner.find_all(data, width, height, &opts, max_results))
            .map(|v| v.into_iter().map(Into::into).collect())
            .map_err(py_err)
    }

    /// Best match inside an image file, or None.
    #[pyo3(signature = (path, confidence=0.9, threads=0, fast=false))]
    fn find_in_file(
        &self,
        py: Python<'_>,
        path: std::path::PathBuf,
        confidence: f32,
        threads: usize,
        fast: bool,
    ) -> PyResult<Option<PyMatch>> {
        let opts = options(confidence, threads, fast)?;
        py.detach(|| {
            let gray = fe::load_gray(path)?;
            self.inner
                .find(gray.as_raw(), gray.width(), gray.height(), &opts)
        })
        .map(|m| m.map(Into::into))
        .map_err(py_err)
    }

    /// Up to `max_results` matches inside an image file, best first.
    #[pyo3(signature = (path, max_results=10, confidence=0.9, threads=0, fast=false))]
    fn find_all_in_file(
        &self,
        py: Python<'_>,
        path: std::path::PathBuf,
        max_results: usize,
        confidence: f32,
        threads: usize,
        fast: bool,
    ) -> PyResult<Vec<PyMatch>> {
        let opts = options(confidence, threads, fast)?;
        py.detach(|| {
            let gray = fe::load_gray(path)?;
            self.inner.find_all(
                gray.as_raw(),
                gray.width(),
                gray.height(),
                &opts,
                max_results,
            )
        })
        .map(|v| v.into_iter().map(Into::into).collect())
        .map_err(py_err)
    }

    fn __repr__(&self) -> String {
        format!(
            "Template(width={}, height={})",
            self.inner.width(),
            self.inner.height()
        )
    }
}

/// Find `template_path` inside `image_path`. Returns a Match or None.
#[pyfunction]
#[pyo3(signature = (template_path, image_path, confidence=0.9, threads=0, fast=false))]
fn find_in_image(
    py: Python<'_>,
    template_path: std::path::PathBuf,
    image_path: std::path::PathBuf,
    confidence: f32,
    threads: usize,
    fast: bool,
) -> PyResult<Option<PyMatch>> {
    let template = PyTemplate::new(py, template_path)?;
    template.find_in_file(py, image_path, confidence, threads, fast)
}

#[cfg(windows)]
mod windows_only {
    use super::*;
    use std::sync::Mutex;

    type PyRegion = Option<(u32, u32, u32, u32)>;

    fn region(r: PyRegion) -> Option<fe::Region> {
        r.map(|(x, y, w, h)| fe::Region::new(x, y, w, h))
    }

    struct State {
        screen: fe::Screen,
        ocr: Option<fe::Ocr>,
    }

    impl State {
        fn ocr(&mut self) -> fe::Result<fe::Ocr> {
            if self.ocr.is_none() {
                self.ocr = Some(fe::Ocr::new()?);
            }
            Ok(self.ocr.clone().expect("set above"))
        }
    }

    /// A reusable screen capture session (Windows). Keep one and call it in a loop:
    /// after the first frame, captures are much faster (GPU path).
    #[pyclass(frozen, module = "ferriseye", name = "Screen")]
    pub(super) struct PyScreen {
        state: Mutex<State>,
    }

    impl PyScreen {
        fn with<R: Send>(
            &self,
            py: Python<'_>,
            job: impl FnOnce(&mut State) -> fe::Result<R> + Send,
        ) -> PyResult<R> {
            py.detach(|| {
                let mut state = self.state.lock().unwrap_or_else(|p| p.into_inner());
                job(&mut state)
            })
            .map_err(py_err)
        }
    }

    #[pymethods]
    impl PyScreen {
        #[new]
        fn new() -> Self {
            Self {
                state: Mutex::new(State {
                    screen: fe::Screen::new(),
                    ocr: None,
                }),
            }
        }

        /// "dxgi" (GPU, primary monitor), "gdi" (all monitors) or None before the first capture.
        #[getter]
        fn backend(&self) -> Option<&'static str> {
            let state = self.state.lock().unwrap_or_else(|p| p.into_inner());
            state.screen.backend().map(|b| match b {
                fe::Backend::Dxgi => "dxgi",
                fe::Backend::Gdi => "gdi",
            })
        }

        /// Capture as grayscale. Returns `(width, height, bytes)`, 1 byte per pixel.
        fn capture_gray(&self, py: Python<'_>) -> PyResult<(u32, u32, Vec<u8>)> {
            self.with(py, |s| {
                let f = s.screen.capture_gray()?;
                Ok((f.width, f.height, f.data.to_vec()))
            })
        }

        /// Capture as BGRA. Returns `(width, height, bytes)`, 4 bytes per pixel.
        fn capture_bgra(&self, py: Python<'_>) -> PyResult<(u32, u32, Vec<u8>)> {
            self.with(py, |s| {
                let f = s.screen.capture_bgra()?;
                Ok((f.width, f.height, f.data.to_vec()))
            })
        }

        /// Find a template on screen. Coordinates are desktop coordinates (clickable).
        #[pyo3(signature = (template, confidence=0.9, threads=0, fast=false))]
        fn find(
            &self,
            py: Python<'_>,
            template: &PyTemplate,
            confidence: f32,
            threads: usize,
            fast: bool,
        ) -> PyResult<Option<PyMatch>> {
            let opts = options(confidence, threads, fast)?;
            self.with(py, |s| s.screen.find(&template.inner, &opts))
                .map(|m| m.map(Into::into))
        }

        /// Find up to `max_results` copies of a template on screen, best first.
        #[pyo3(signature = (template, max_results=10, confidence=0.9, threads=0, fast=false))]
        fn find_all(
            &self,
            py: Python<'_>,
            template: &PyTemplate,
            max_results: usize,
            confidence: f32,
            threads: usize,
            fast: bool,
        ) -> PyResult<Vec<PyMatch>> {
            let opts = options(confidence, threads, fast)?;
            self.with(py, |s| {
                s.screen.find_all(&template.inner, &opts, max_results)
            })
            .map(|v| v.into_iter().map(Into::into).collect())
        }

        /// Read all text on screen, or inside `region=(x, y, width, height)`.
        #[pyo3(signature = (region=None))]
        fn read_text(&self, py: Python<'_>, region: PyRegion) -> PyResult<String> {
            self.with(py, |s| {
                let ocr = s.ocr()?;
                Ok(ocr
                    .recognize_screen(&mut s.screen, super::windows_only::region(region))?
                    .text)
            })
        }

        /// Read every word on screen with its box (desktop coordinates).
        #[pyo3(signature = (region=None))]
        fn read_words(&self, py: Python<'_>, region: PyRegion) -> PyResult<Vec<PyTextBox>> {
            self.with(py, |s| {
                let ocr = s.ocr()?;
                Ok(ocr
                    .recognize_screen(&mut s.screen, super::windows_only::region(region))?
                    .words
                    .into_iter()
                    .map(Into::into)
                    .collect())
            })
        }

        /// Locate a phrase on screen. Case and punctuation are ignored.
        #[pyo3(signature = (phrase, region=None))]
        fn find_text(
            &self,
            py: Python<'_>,
            phrase: &str,
            region: PyRegion,
        ) -> PyResult<Option<PyTextBox>> {
            self.with(py, |s| {
                let ocr = s.ocr()?;
                Ok(ocr
                    .recognize_screen(&mut s.screen, super::windows_only::region(region))?
                    .find(phrase)
                    .map(Into::into))
            })
        }

        /// True if the phrase is visible on screen. Case and punctuation are ignored.
        #[pyo3(signature = (phrase, region=None))]
        fn contains_text(&self, py: Python<'_>, phrase: &str, region: PyRegion) -> PyResult<bool> {
            self.with(py, |s| {
                let ocr = s.ocr()?;
                Ok(ocr
                    .recognize_screen(&mut s.screen, super::windows_only::region(region))?
                    .contains(phrase))
            })
        }
    }

    /// Find an image file on screen once. For loops, keep a `Template` and a `Screen` instead.
    #[pyfunction]
    #[pyo3(signature = (template_path, confidence=0.9, threads=0, fast=false))]
    pub(super) fn find_on_screen(
        py: Python<'_>,
        template_path: std::path::PathBuf,
        confidence: f32,
        threads: usize,
        fast: bool,
    ) -> PyResult<Option<PyMatch>> {
        let template = PyTemplate::new(py, template_path)?;
        PyScreen::new().find(py, &template, confidence, threads, fast)
    }

    /// Read all text on screen once.
    #[pyfunction]
    #[pyo3(signature = (region=None))]
    pub(super) fn read_screen_text(py: Python<'_>, region: PyRegion) -> PyResult<String> {
        PyScreen::new().read_text(py, region)
    }

    /// Read the text in an image file. Returns `(text, words)`.
    #[pyfunction]
    pub(super) fn read_image_text(
        py: Python<'_>,
        path: std::path::PathBuf,
    ) -> PyResult<(String, Vec<PyTextBox>)> {
        py.detach(|| {
            let result = fe::Ocr::new()?.recognize_file(path)?;
            Ok((
                result.text,
                result.words.into_iter().map(Into::into).collect(),
            ))
        })
        .map_err(py_err)
    }
}

/// FerrisEye: fast template matching written in Rust.
#[pymodule]
fn ferriseye(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", fe::VERSION)?;
    m.add_class::<PyMatch>()?;
    m.add_class::<PyTemplate>()?;
    m.add_class::<PyTextBox>()?;
    m.add_function(wrap_pyfunction!(find_in_image, m)?)?;
    #[cfg(windows)]
    {
        m.add_class::<windows_only::PyScreen>()?;
        m.add_function(wrap_pyfunction!(windows_only::find_on_screen, m)?)?;
        m.add_function(wrap_pyfunction!(windows_only::read_screen_text, m)?)?;
        m.add_function(wrap_pyfunction!(windows_only::read_image_text, m)?)?;
    }
    Ok(())
}
