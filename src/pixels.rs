//! Pixel format helpers: grayscale conversion and cropping.

use crate::error::{Error, Result};

/// A rectangle inside an image, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Region {
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// True when the region is non-empty and fits inside a `width × height` image.
    pub fn fits(&self, width: u32, height: u32) -> bool {
        self.width > 0
            && self.height > 0
            && self.x.checked_add(self.width).is_some_and(|r| r <= width)
            && self.y.checked_add(self.height).is_some_and(|b| b <= height)
    }
}

/// Number of bytes a `width × height` image with `channels` bytes per pixel needs.
pub(crate) fn buffer_len(width: u32, height: u32, channels: usize) -> Result<usize> {
    usize::try_from(width)
        .ok()
        .zip(usize::try_from(height).ok())
        .and_then(|(w, h)| w.checked_mul(h))
        .and_then(|pixels| pixels.checked_mul(channels))
        .filter(|&bytes| bytes <= isize::MAX as usize)
        .ok_or(Error::TooLarge)
}

pub(crate) fn check_buffer(data: &[u8], width: u32, height: u32, channels: usize) -> Result<()> {
    if width == 0 || height == 0 {
        return Err(Error::EmptyImage);
    }
    let expected = buffer_len(width, height, channels)?;
    if data.len() != expected {
        return Err(Error::BufferSize {
            expected,
            actual: data.len(),
        });
    }
    Ok(())
}

/// Converts one RGB pixel to 8-bit luma (BT.601 weights, fixed point, same as OpenCV).
#[inline]
pub fn rgb_pixel_to_gray(red: u8, green: u8, blue: u8) -> u8 {
    let gray = 4_899 * u32::from(red) + 9_617 * u32::from(green) + 1_868 * u32::from(blue) + 8_192;
    (gray >> 14) as u8
}

/// Converts packed RGB bytes to a grayscale buffer.
pub fn rgb_to_gray(rgb: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    check_buffer(rgb, width, height, 3)?;
    Ok(rgb
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| rgb_pixel_to_gray(p[0], p[1], p[2]))
        .collect())
}

/// Converts packed RGBA bytes to a grayscale buffer (alpha is ignored).
pub fn rgba_to_gray(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    check_buffer(rgba, width, height, 4)?;
    Ok(rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| rgb_pixel_to_gray(p[0], p[1], p[2]))
        .collect())
}

/// Converts packed BGRA bytes (the Windows screen format) to a grayscale buffer.
pub fn bgra_to_gray(bgra: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    check_buffer(bgra, width, height, 4)?;
    Ok(bgra
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| rgb_pixel_to_gray(p[2], p[1], p[0]))
        .collect())
}

/// Converts any decoded image to grayscale with the same weights as the rest of FerrisEye.
pub fn to_gray(image: &image::DynamicImage) -> image::GrayImage {
    if let image::DynamicImage::ImageLuma8(gray) = image {
        return gray.clone();
    }
    let rgb = image.to_rgb8();
    let (width, height) = rgb.dimensions();
    let gray = rgb
        .as_raw()
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| rgb_pixel_to_gray(p[0], p[1], p[2]))
        .collect();
    image::GrayImage::from_raw(width, height, gray).expect("buffer size matches dimensions")
}

/// Opens an image file and converts it to grayscale.
pub fn load_gray(path: impl AsRef<std::path::Path>) -> Result<image::GrayImage> {
    Ok(to_gray(&image::open(path)?))
}

/// Copies a rectangle out of a packed image with `channels` bytes per pixel.
pub fn crop(
    data: &[u8],
    width: u32,
    height: u32,
    channels: usize,
    region: Region,
) -> Result<Vec<u8>> {
    check_buffer(data, width, height, channels)?;
    if !region.fits(width, height) {
        return Err(Error::InvalidRegion);
    }
    let stride = width as usize * channels;
    let row = region.width as usize * channels;
    let mut out = Vec::with_capacity(row * region.height as usize);
    for y in region.y..region.y + region.height {
        let start = y as usize * stride + region.x as usize * channels;
        out.extend_from_slice(&data[start..start + row]);
    }
    Ok(out)
}
