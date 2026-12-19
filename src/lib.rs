//! # FerrisEye
//!
//! Fast template matching in Rust: give it a small picture (the *template*) and a big
//! picture (a screenshot, a photo, a video frame) and it tells you where the small one is.
//!
//! ```no_run
//! use ferriseye::{FindOptions, Template};
//!
//! let button = Template::open("button.png")?;
//! let screenshot = image::open("screenshot.png")?;
//! if let Some(hit) = button.find_in_image(&screenshot, &FindOptions::default())? {
//!     println!("found at {:?}, score {:.3}", hit.center(), hit.score);
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! On Windows you also get [`Screen`] (GPU screen capture) and [`Ocr`] (text recognition).
//!
//! ## What it is, and what it is not
//!
//! This is classic computer vision, not a neural network. It finds a template that looks
//! the *same* as on screen: same size, same rotation, similar lighting. It will not
//! recognize "a cat" or a button that has been resized. In exchange it needs no model,
//! no GPU, no training, and a full-HD search takes a few tens of milliseconds.

#![cfg_attr(docsrs, feature(doc_cfg))]

mod error;
pub mod pixels;
mod pool;
mod search;
mod template;
pub mod text;

#[cfg(all(windows, feature = "capture"))]
pub mod capture;
#[cfg(all(windows, feature = "ocr"))]
pub mod ocr;

pub use error::{Error, Result};
pub use image;
pub use pixels::{Region, load_gray, to_gray};
pub use pool::MAX_THREADS;
pub use template::{DEFAULT_CONFIDENCE, FindOptions, Match, Template};
pub use text::{OcrWord, TextMatch};

#[cfg(all(windows, feature = "capture"))]
pub use capture::{Backend, Frame, Screen};
#[cfg(all(windows, feature = "ocr"))]
pub use ocr::{Ocr, OcrResult};

/// Library version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
