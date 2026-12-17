//! Fallback screen capture through GDI `BitBlt`. Slower than DXGI but works everywhere,
//! including Remote Desktop sessions and machines without a usable GPU.

use super::PixelFormat;
use crate::error::{Error, Result};
use crate::pixels::{buffer_len, rgb_pixel_to_gray};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HBITMAP, HDC, HGDIOBJ, ReleaseDC, SRCCOPY,
    SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

/// Position and size of the whole virtual desktop (all monitors).
pub(crate) fn virtual_screen() -> Result<(i32, i32, i32, i32)> {
    let (x, y, w, h) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    if w <= 0 || h <= 0 {
        return Err(Error::Capture("Windows reported an empty desktop".into()));
    }
    Ok((x, y, w, h))
}

pub(crate) struct GdiCapture {
    memory_dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pixels: *const u8,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) origin_x: i32,
    pub(crate) origin_y: i32,
}

// The DC and DIB section are owned exclusively by this struct and only used via `&mut self`.
unsafe impl Send for GdiCapture {}

impl GdiCapture {
    pub(crate) fn new() -> Result<Self> {
        let (origin_x, origin_y, width, height) = virtual_screen()?;
        buffer_len(width as u32, height as u32, 4)?;
        unsafe {
            let screen = GetDC(None);
            if screen.is_invalid() {
                return Err(Error::Capture("GetDC failed".into()));
            }
            let memory_dc = CreateCompatibleDC(Some(screen));
            if memory_dc.is_invalid() {
                ReleaseDC(None, screen);
                return Err(Error::Capture("CreateCompatibleDC failed".into()));
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height, // top-down rows
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = std::ptr::null_mut();
            let bitmap =
                CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut pixels, None, 0);
            ReleaseDC(None, screen);
            let bitmap = match bitmap {
                Ok(b) if !b.is_invalid() && !pixels.is_null() => b,
                other => {
                    if let Ok(b) = other
                        && !b.is_invalid()
                    {
                        let _ = DeleteObject(b.into());
                    }
                    let _ = DeleteDC(memory_dc);
                    return Err(Error::Capture("CreateDIBSection failed".into()));
                }
            };
            let previous = SelectObject(memory_dc, bitmap.into());
            if previous.is_invalid() {
                let _ = DeleteObject(bitmap.into());
                let _ = DeleteDC(memory_dc);
                return Err(Error::Capture("SelectObject failed".into()));
            }
            Ok(Self {
                memory_dc,
                bitmap,
                previous,
                pixels: pixels.cast(),
                width: width as u32,
                height: height as u32,
                origin_x,
                origin_y,
            })
        }
    }

    pub(crate) fn capture(&mut self, out: &mut Vec<u8>, format: PixelFormat) -> Result<()> {
        let (w, h) = (self.width as i32, self.height as i32);
        unsafe {
            let screen = GetDC(None);
            if screen.is_invalid() {
                return Err(Error::Capture("GetDC failed".into()));
            }
            // CAPTUREBLT includes layered (transparent) windows; retry without it if refused.
            let blit = |rop| {
                BitBlt(
                    self.memory_dc,
                    0,
                    0,
                    w,
                    h,
                    Some(screen),
                    self.origin_x,
                    self.origin_y,
                    rop,
                )
            };
            let result = blit(SRCCOPY | CAPTUREBLT).or_else(|_| blit(SRCCOPY));
            ReleaseDC(None, screen);
            result.map_err(|e| Error::Capture(format!("BitBlt: {e}")))?;

            let bgra =
                std::slice::from_raw_parts(self.pixels, buffer_len(self.width, self.height, 4)?);
            match format {
                PixelFormat::Bgra => {
                    out.clear();
                    out.extend_from_slice(bgra);
                }
                PixelFormat::Gray => {
                    out.clear();
                    out.extend(
                        bgra.as_chunks::<4>()
                            .0
                            .iter()
                            .map(|p| rgb_pixel_to_gray(p[2], p[1], p[0])),
                    );
                }
            }
        }
        Ok(())
    }
}

impl Drop for GdiCapture {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.memory_dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.memory_dc);
        }
    }
}
