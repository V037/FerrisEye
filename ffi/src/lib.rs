//! C ABI for FerrisEye. See `include/ferriseye.h` for the documented interface.
#![allow(clippy::missing_safety_doc)]

use ferriseye::{FindOptions, Match, Template};
use std::cell::RefCell;
use std::ffi::{CStr, CString, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FeMatch {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub score: f32,
}

impl From<Match> for FeMatch {
    fn from(m: Match) -> Self {
        Self {
            x: m.x,
            y: m.y,
            width: m.width,
            height: m.height,
            score: m.score,
        }
    }
}

/// Opaque template handle.
pub struct FeTemplate(Template);

thread_local!(static LAST_ERROR: RefCell<CString> = RefCell::new(CString::default()));

fn set_error(message: impl Into<String>) {
    let message = CString::new(message.into().replace('\0', " ")).unwrap_or_default();
    LAST_ERROR.with(|e| *e.borrow_mut() = message);
}

/// Runs `body`, converting errors and panics into `fallback` + `fe_last_error()`.
fn guard<T>(fallback: T, body: impl FnOnce() -> Result<T, String>) -> T {
    match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(value)) => value,
        Ok(Err(message)) => {
            set_error(message);
            fallback
        }
        Err(_) => {
            set_error("internal panic");
            fallback
        }
    }
}

unsafe fn path<'a>(p: *const c_char) -> Result<&'a str, String> {
    if p.is_null() {
        return Err("path is NULL".into());
    }
    unsafe { CStr::from_ptr(p) }
        .to_str()
        .map_err(|_| "path is not valid UTF-8".into())
}

fn buffer_len(width: u32, height: u32, channels: usize) -> Result<usize, String> {
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(channels))
        .filter(|&bytes| bytes <= isize::MAX as usize)
        .ok_or_else(|| "image dimensions are too large".into())
}

unsafe fn pixels<'a>(data: *const u8, len: usize) -> Result<&'a [u8], String> {
    if data.is_null() {
        return Err("pixel pointer is NULL".into());
    }
    Ok(unsafe { std::slice::from_raw_parts(data, len) })
}

fn boxed(t: Result<Template, ferriseye::Error>) -> Result<*mut FeTemplate, String> {
    t.map(|t| Box::into_raw(Box::new(FeTemplate(t))))
        .map_err(|e| e.to_string())
}

fn found(result: ferriseye::Result<Option<Match>>, out: *mut FeMatch) -> Result<i32, String> {
    match result.map_err(|e| e.to_string())? {
        Some(m) => {
            if !out.is_null() {
                unsafe { *out = m.into() };
            }
            Ok(1)
        }
        None => Ok(0),
    }
}

fn opts(confidence: f32, threads: u32) -> FindOptions {
    FindOptions::default()
        .with_confidence(confidence)
        .with_threads(threads as usize)
}

#[unsafe(no_mangle)]
pub extern "C" fn fe_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}

#[unsafe(no_mangle)]
pub extern "C" fn fe_last_error() -> *const c_char {
    LAST_ERROR.with(|e| e.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn fe_template_open(path_utf8: *const c_char) -> *mut FeTemplate {
    guard(std::ptr::null_mut(), || {
        boxed(Template::open(unsafe { path(path_utf8) }?))
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn fe_template_from_gray(
    data: *const u8,
    width: u32,
    height: u32,
) -> *mut FeTemplate {
    guard(std::ptr::null_mut(), || {
        let len = buffer_len(width, height, 1)?;
        boxed(Template::from_gray(
            unsafe { pixels(data, len) }?.to_vec(),
            width,
            height,
        ))
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn fe_template_from_rgba(
    data: *const u8,
    width: u32,
    height: u32,
) -> *mut FeTemplate {
    guard(std::ptr::null_mut(), || {
        let len = buffer_len(width, height, 4)?;
        boxed(Template::from_rgba(
            unsafe { pixels(data, len) }?,
            width,
            height,
        ))
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn fe_template_free(template: *mut FeTemplate) {
    if !template.is_null() {
        drop(unsafe { Box::from_raw(template) });
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn fe_template_width(template: *const FeTemplate) -> u32 {
    unsafe { template.as_ref() }.map_or(0, |t| t.0.width())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn fe_template_height(template: *const FeTemplate) -> u32 {
    unsafe { template.as_ref() }.map_or(0, |t| t.0.height())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn fe_find_in_gray(
    template: *const FeTemplate,
    data: *const u8,
    width: u32,
    height: u32,
    confidence: f32,
    threads: u32,
    out: *mut FeMatch,
) -> i32 {
    guard(-1, || {
        let t = unsafe { template.as_ref() }.ok_or("template is NULL")?;
        let len = buffer_len(width, height, 1)?;
        let haystack = unsafe { pixels(data, len) }?;
        found(
            t.0.find(haystack, width, height, &opts(confidence, threads)),
            out,
        )
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn fe_find_in_file(
    template: *const FeTemplate,
    image_path_utf8: *const c_char,
    confidence: f32,
    threads: u32,
    out: *mut FeMatch,
) -> i32 {
    guard(-1, || {
        let t = unsafe { template.as_ref() }.ok_or("template is NULL")?;
        let gray =
            ferriseye::load_gray(unsafe { path(image_path_utf8) }?).map_err(|e| e.to_string())?;
        found(
            t.0.find(
                gray.as_raw(),
                gray.width(),
                gray.height(),
                &opts(confidence, threads),
            ),
            out,
        )
    })
}

#[cfg(windows)]
mod screen {
    use super::*;

    /// Opaque screen capture session (Windows only).
    pub struct FeScreen(ferriseye::Screen);

    #[unsafe(no_mangle)]
    pub extern "C" fn fe_screen_new() -> *mut FeScreen {
        Box::into_raw(Box::new(FeScreen(ferriseye::Screen::new())))
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn fe_screen_free(screen: *mut FeScreen) {
        if !screen.is_null() {
            drop(unsafe { Box::from_raw(screen) });
        }
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn fe_screen_find(
        screen: *mut FeScreen,
        template: *const FeTemplate,
        confidence: f32,
        threads: u32,
        out: *mut FeMatch,
    ) -> i32 {
        guard(-1, || {
            let s = unsafe { screen.as_mut() }.ok_or("screen is NULL")?;
            let t = unsafe { template.as_ref() }.ok_or("template is NULL")?;
            found(s.0.find(&t.0, &opts(confidence, threads)), out)
        })
    }
}
