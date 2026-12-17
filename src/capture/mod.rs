//! Fast Windows screen capture.
//!
//! [`Screen`] tries GPU capture (DXGI Desktop Duplication, ~12 ms for a 4K frame) of the
//! primary monitor first and falls back to GDI `BitBlt` of the whole virtual desktop
//! when DXGI is unavailable (Remote Desktop, some VMs, secure desktop / UAC prompts).

mod dxgi;
mod gdi;

use crate::error::{Error, Result};
use crate::pixels::Region;
use crate::template::{FindOptions, Match, Template};
use dxgi::DxgiCapture;
use gdi::GdiCapture;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PixelFormat {
    Bgra,
    Gray,
}

/// Which capture method a [`Screen`] is currently using.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    /// GPU desktop duplication of the primary monitor.
    Dxgi,
    /// GDI `BitBlt` of the whole virtual desktop.
    Gdi,
}

/// One captured frame, borrowed from the [`Screen`] that took it.
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    pub width: u32,
    pub height: u32,
    /// Desktop position of the frame's top-left pixel. Add this to coordinates
    /// inside the frame to get coordinates you can move the mouse to.
    pub origin_x: i32,
    pub origin_y: i32,
    /// Pixels, row by row: 4 bytes (B, G, R, A) per pixel or 1 byte for grayscale.
    pub data: &'a [u8],
}

enum Inner {
    Dxgi(DxgiCapture),
    Gdi(GdiCapture),
}

/// A reusable screen capture session.
///
/// Keep one around and call it in a loop: GPU resources and buffers are created once,
/// so repeated captures are much faster than the first one.
pub struct Screen {
    backend: Option<Inner>,
    buffer: Vec<u8>,
}

impl Default for Screen {
    fn default() -> Self {
        Self::new()
    }
}

impl Screen {
    /// Creates a session. Nothing is allocated until the first capture.
    ///
    /// The first call also makes the process per-monitor DPI aware (if nothing has set
    /// DPI awareness yet), so on scaled displays (125 %, 150 %, ...) captured pixels and
    /// match coordinates are real screen pixels, the same units mouse clicks use.
    pub fn new() -> Self {
        enable_dpi_awareness();
        Self {
            backend: None,
            buffer: Vec::new(),
        }
    }

    /// The capture method in use, or `None` before the first capture.
    pub fn backend(&self) -> Option<Backend> {
        match self.backend {
            Some(Inner::Dxgi(_)) => Some(Backend::Dxgi),
            Some(Inner::Gdi(_)) => Some(Backend::Gdi),
            None => None,
        }
    }

    /// Captures the screen as BGRA (4 bytes per pixel).
    pub fn capture_bgra(&mut self) -> Result<Frame<'_>> {
        self.grab(PixelFormat::Bgra)
    }

    /// Captures the screen as 8-bit grayscale (1 byte per pixel). This is what matching uses.
    pub fn capture_gray(&mut self) -> Result<Frame<'_>> {
        self.grab(PixelFormat::Gray)
    }

    /// Captures the screen and finds `template` on it. The match is in desktop coordinates.
    pub fn find(&mut self, template: &Template, options: &FindOptions) -> Result<Option<Match>> {
        let frame = self.capture_gray()?;
        let (dx, dy) = (frame.origin_x, frame.origin_y);
        Ok(template
            .find(frame.data, frame.width, frame.height, options)?
            .map(|m| m.offset(dx, dy)))
    }

    /// Captures the screen and finds up to `max_results` copies of `template`.
    pub fn find_all(
        &mut self,
        template: &Template,
        options: &FindOptions,
        max_results: usize,
    ) -> Result<Vec<Match>> {
        let frame = self.capture_gray()?;
        let (dx, dy) = (frame.origin_x, frame.origin_y);
        Ok(template
            .find_all(frame.data, frame.width, frame.height, options, max_results)?
            .into_iter()
            .map(|m| m.offset(dx, dy))
            .collect())
    }

    /// Captures a rectangle of the screen as BGRA. `region` is relative to the frame
    /// (`Frame::origin_x/y`), which is the primary monitor's top-left with DXGI.
    pub fn capture_region_bgra(&mut self, region: Region) -> Result<(Vec<u8>, Frame<'_>)> {
        let frame = self.capture_bgra()?;
        let cropped = crate::pixels::crop(frame.data, frame.width, frame.height, 4, region)?;
        Ok((cropped, frame))
    }

    fn grab(&mut self, format: PixelFormat) -> Result<Frame<'_>> {
        attach_input_desktop();
        if self.backend.is_none() {
            self.backend = Some(match DxgiCapture::new() {
                Ok(dxgi) => Inner::Dxgi(dxgi),
                Err(_) => Inner::Gdi(GdiCapture::new()?),
            });
        }
        let backend = self.backend.as_mut().expect("initialized above");
        if let Inner::Dxgi(dxgi) = backend
            && dxgi.capture(&mut self.buffer, format).is_err()
        {
            // Display mode change, UAC prompt, full-screen app switch...: rebuild once,
            // then fall back to GDI for this session.
            let rebuilt = DxgiCapture::new().and_then(|mut fresh| {
                fresh.capture(&mut self.buffer, format)?;
                Ok(fresh)
            });
            *backend = match rebuilt {
                Ok(fresh) => Inner::Dxgi(fresh),
                Err(_) => {
                    let mut gdi = GdiCapture::new()?;
                    gdi.capture(&mut self.buffer, format)?;
                    Inner::Gdi(gdi)
                }
            };
        } else if let Inner::Gdi(gdi) = backend {
            // Monitors may have been added, removed or resized since last time.
            let (x, y, w, h) = gdi::virtual_screen()?;
            if (gdi.origin_x, gdi.origin_y, gdi.width, gdi.height) != (x, y, w as u32, h as u32) {
                *gdi = GdiCapture::new()?;
            }
            gdi.capture(&mut self.buffer, format)?;
        }
        let (width, height, origin_x, origin_y) = match self.backend.as_ref() {
            Some(Inner::Dxgi(d)) => (d.width, d.height, d.origin_x, d.origin_y),
            Some(Inner::Gdi(g)) => (g.width, g.height, g.origin_x, g.origin_y),
            None => return Err(Error::Capture("not initialized".into())),
        };
        Ok(Frame {
            width,
            height,
            origin_x,
            origin_y,
            data: &self.buffer,
        })
    }
}

/// Attaches the calling thread to the desktop that currently receives input, so capture
/// works from background threads and console processes (for example Python scripts).
/// Done once per thread: the desktop handle stays assigned to the thread afterwards.
fn attach_input_desktop() {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn OpenInputDesktop(flags: u32, inherit: i32, access: u32) -> *mut core::ffi::c_void;
        fn SetThreadDesktop(desktop: *mut core::ffi::c_void) -> i32;
        fn CloseDesktop(desktop: *mut core::ffi::c_void) -> i32;
    }
    const DESKTOP_SWITCHDESKTOP: u32 = 0x0100;
    thread_local!(static ATTACHED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if ATTACHED.get() {
        return;
    }
    ATTACHED.set(true);
    unsafe {
        let desktop = OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP);
        // Fails harmlessly if the thread already owns windows; then it keeps its desktop.
        if !desktop.is_null() && SetThreadDesktop(desktop) == 0 {
            let _ = CloseDesktop(desktop);
        }
    }
}

/// Opts the process into per-monitor DPI awareness, once. Fails silently if the host
/// application already chose a DPI mode (that choice wins and cannot be changed).
fn enable_dpi_awareness() {
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
    };
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    });
}
