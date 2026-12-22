//! GPU screen capture through DXGI Desktop Duplication.

use super::PixelFormat;
use crate::error::{Error, Result};
use crate::pixels::rgb_pixel_to_gray;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::Interface;

fn err(e: impl std::fmt::Display) -> Error {
    Error::Capture(format!("DXGI: {e}"))
}

pub(crate) struct DxgiCapture {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    duplication: IDXGIOutputDuplication,
    /// CPU-readable copy of the last desktop frame. It keeps its contents between
    /// calls, so when the screen has not changed we read it again instead of
    /// handing back whatever happened to be in the caller's buffer.
    staging: Option<ID3D11Texture2D>,
    has_frame: bool,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) origin_x: i32,
    pub(crate) origin_y: i32,
}

// The D3D11 device and DXGI duplication objects are free-threaded; we only ever use
// them through `&mut self`, so moving the capture to another thread is sound.
unsafe impl Send for DxgiCapture {}

impl DxgiCapture {
    pub(crate) fn new() -> Result<Self> {
        unsafe {
            let mut device = None;
            let mut context = None;
            let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
            D3D11CreateDevice(
                None::<&IDXGIAdapter>,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .map_err(err)?;
            let device: ID3D11Device = device.ok_or_else(|| err("no D3D11 device"))?;
            let context = context.ok_or_else(|| err("no D3D11 context"))?;
            let adapter = device
                .cast::<IDXGIDevice>()
                .map_err(err)?
                .GetAdapter()
                .map_err(err)?;

            // Prefer the primary monitor (the one at desktop position 0,0).
            let mut chosen = None;
            let mut index = 0;
            while let Ok(output) = adapter.EnumOutputs(index) {
                if let Ok(desc) = output.GetDesc()
                    && desc.AttachedToDesktop.as_bool()
                {
                    let primary =
                        desc.DesktopCoordinates.left == 0 && desc.DesktopCoordinates.top == 0;
                    if primary || chosen.is_none() {
                        chosen = Some((output, desc));
                    }
                    if primary {
                        break;
                    }
                }
                index += 1;
            }
            let (output, desc) = chosen.ok_or_else(|| err("no monitor attached to this GPU"))?;
            let rect = desc.DesktopCoordinates;
            let duplication = output
                .cast::<IDXGIOutput1>()
                .map_err(err)?
                .DuplicateOutput(&device)
                .map_err(err)?;
            Ok(Self {
                device,
                context,
                duplication,
                staging: None,
                has_frame: false,
                width: (rect.right - rect.left).max(1) as u32,
                height: (rect.bottom - rect.top).max(1) as u32,
                origin_x: rect.left,
                origin_y: rect.top,
            })
        }
    }

    fn staging(&mut self) -> Result<ID3D11Texture2D> {
        if let Some(texture) = &self.staging {
            return Ok(texture.clone());
        }
        let desc = D3D11_TEXTURE2D_DESC {
            Width: self.width,
            Height: self.height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut texture = None;
        unsafe {
            self.device
                .CreateTexture2D(&desc, None, Some(&mut texture))
                .map_err(err)?;
        }
        let texture = texture.ok_or_else(|| err("no staging texture"))?;
        self.staging = Some(texture.clone());
        Ok(texture)
    }

    /// Grabs the newest desktop frame into `out` as BGRA or grayscale.
    pub(crate) fn capture(&mut self, out: &mut Vec<u8>, format: PixelFormat) -> Result<()> {
        let mut staging = self.staging()?;
        unsafe {
            // Drain pending updates. A timeout means "nothing changed since last time" and
            // the staging texture still holds the last real frame.
            //
            // A frame with `LastPresentTime == 0` only carries a mouse-pointer update: its
            // texture does not contain a desktop image (it reads as black), so it must not
            // be copied. Before the first real frame we keep waiting, up to a deadline.
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
            loop {
                let timeout_ms = if self.has_frame { 0 } else { 50 };
                let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
                let mut resource = None;
                match self
                    .duplication
                    .AcquireNextFrame(timeout_ms, &mut info, &mut resource)
                {
                    Ok(()) => {
                        let copied = if info.LastPresentTime == 0 {
                            Ok(false)
                        } else {
                            resource
                                .ok_or_else(|| err("empty frame"))
                                .and_then(|r| r.cast::<ID3D11Texture2D>().map_err(err))
                                .and_then(|texture| {
                                    // Size the copy from the real texture, not from the
                                    // monitor rectangle: without DPI awareness Windows
                                    // reports a scaled-down rectangle and a mismatched
                                    // CopyResource silently produces a black frame.
                                    let mut desc = D3D11_TEXTURE2D_DESC::default();
                                    texture.GetDesc(&mut desc);
                                    if (desc.Width, desc.Height) != (self.width, self.height) {
                                        self.width = desc.Width;
                                        self.height = desc.Height;
                                        self.staging = None;
                                        staging = self.staging()?;
                                    }
                                    self.context.CopyResource(&staging, &texture);
                                    Ok(true)
                                })
                        };
                        let _ = self.duplication.ReleaseFrame();
                        if copied? {
                            self.has_frame = true;
                            break;
                        }
                    }
                    Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {
                        if self.has_frame {
                            break;
                        }
                    }
                    Err(e) => return Err(err(e)),
                }
                if !self.has_frame && std::time::Instant::now() >= deadline {
                    // Nothing has been drawn since duplication started (fully static
                    // screen). Let the caller fall back to GDI, which always works.
                    return Err(err("no desktop frame received yet"));
                }
            }

            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(err)?;
            let width = self.width as usize;
            let height = self.height as usize;
            let row_bytes = width * 4;
            let pitch = mapped.RowPitch as usize;
            let src = mapped.pData as *const u8;
            if src.is_null() || pitch < row_bytes {
                self.context.Unmap(&staging, 0);
                return Err(err(format!(
                    "unexpected DXGI mapped buffer (null={}, pitch={pitch}, need>={row_bytes})",
                    src.is_null()
                )));
            }
            // SAFETY: `Map` succeeded, `src` is non-null, and `pitch >= width * 4` so
            // every row `y` in `0..height` exposes at least `width * 4` readable bytes.
            match format {
                PixelFormat::Bgra => {
                    out.resize(row_bytes * height, 0);
                    for (y, dst) in out.chunks_exact_mut(row_bytes).enumerate() {
                        dst.copy_from_slice(std::slice::from_raw_parts(
                            src.add(y * pitch),
                            row_bytes,
                        ));
                    }
                }
                PixelFormat::Gray => {
                    out.resize(width * height, 0);
                    for (y, dst) in out.chunks_exact_mut(width).enumerate() {
                        let row = std::slice::from_raw_parts(src.add(y * pitch), row_bytes);
                        for (p, o) in row.as_chunks::<4>().0.iter().zip(dst) {
                            *o = rgb_pixel_to_gray(p[2], p[1], p[0]);
                        }
                    }
                }
            }
            self.context.Unmap(&staging, 0);
        }
        Ok(())
    }
}
