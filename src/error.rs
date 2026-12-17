use std::fmt::{Display, Formatter};

/// Result type used throughout FerrisEye.
pub type Result<T> = std::result::Result<T, Error>;

/// Everything that can go wrong in FerrisEye.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The image or template has zero width or height.
    EmptyImage,
    /// The template is a single flat color, so there is no pattern to look for.
    FlatTemplate,
    /// A pixel buffer does not match the given width × height × channels.
    BufferSize { expected: usize, actual: usize },
    /// The image dimensions overflow what can be addressed safely.
    TooLarge,
    /// A crop region falls outside the image.
    InvalidRegion,
    /// An image file could not be opened or decoded.
    ImageLoad(String),
    /// The matching engine reported an error.
    Matcher(String),
    /// A worker thread pool could not be created.
    ThreadPool(String),
    /// Screen capture failed (Windows only).
    Capture(String),
    /// Text recognition failed (Windows only).
    Ocr(String),
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyImage => f.write_str("image has zero width or height"),
            Self::FlatTemplate => {
                f.write_str("template is a single flat color; it needs some contrast to be matched")
            }
            Self::BufferSize { expected, actual } => {
                write!(f, "pixel buffer has {actual} bytes, expected {expected}")
            }
            Self::TooLarge => f.write_str("image dimensions are too large"),
            Self::InvalidRegion => f.write_str("region is empty or outside the image"),
            Self::ImageLoad(e) => write!(f, "could not load image: {e}"),
            Self::Matcher(e) => write!(f, "matching failed: {e}"),
            Self::ThreadPool(e) => write!(f, "could not create worker threads: {e}"),
            Self::Capture(e) => write!(f, "screen capture failed: {e}"),
            Self::Ocr(e) => write!(f, "text recognition failed: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<image::ImageError> for Error {
    fn from(error: image::ImageError) -> Self {
        Self::ImageLoad(error.to_string())
    }
}
