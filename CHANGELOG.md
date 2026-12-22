# Changelog

## [0.2.2] - 2026-12-22

### Changed

- Updated `README.md` with crates.io, docs.rs, PyPI, CI, and license badges plus
  `cargo add ferriseye` / `pip install ferriseye` install instructions.
- Automated PyPI wheel publishing via Trusted Publishing in `release.yml` (temporarily
  Windows + Linux x86-64; macOS ARM wheels can still be built from source or grabbed from
  previous releases).

## [0.2.1] - 2026-12-22

### Changed

- Added OpenCV 5.1.0 (`TM_CCOEFF_NORMED`) comparison benchmarks, charts, and a synthetic
  UI detection demo to `README.md`, and clarified SSE2 vs scalar fallback behavior.
- Added `[package.metadata.docs.rs]` so `docs.rs` documents the Windows-only `capture`
  and `ocr` modules.
- Fast path in `to_gray()` when input is already `DynamicImage::ImageLuma8`.
- Tightened `SAFETY:` comment bounds in `row_dots` and added explicit null/pitch checks
  before reading DXGI mapped frames.
- Removed the unused `Error::Matcher` variant left over from `corrmatch`.

### Fixed

- Checked `width * height` (and `* 4`) multiplication in the C API (`ferriseye-ffi`) to
  prevent integer overflow on huge dimensions.

## [0.2.0] - 2026-12-19

### Changed

- New built-in search engine replaces `corrmatch`. Searches where the template is not in
  the image are no longer 5–25× slower than successful ones (3840×2160 screenshot, all
  cores: 140–500 ms -> 12–30 ms), and more real-screenshot targets are found (81–98 % ->
  95–100 %). The haystack pyramid is built once per search; the coarsest level is searched
  with the template and a half-block-shifted copy, and up to ~1000 peaks are refined.
- `FindOptions::fast` now skips the shifted coarse pattern (it used to skip the one-pixel
  alignment retries, which no longer exist).

## [0.1.0] - 2026-12-17

First release, extracted from the image-clicking engine of RustyClicker and reworked as a
general-purpose library.

### Added

- Template matching (ZNCC, coarse-to-fine image pyramid, SIMD, multithreaded) with
  `Template::find` and `Template::find_all` (multiple matches, overlap-merged).
- Pyramid depth chosen from the template size, so small templates are not shrunk to a
  few pixels and lost.
- Alignment retry with one-pixel-shifted templates, raising the hit rate on real
  screenshots from 65–96 % to 93–98 %. `FindOptions::fast` skips it.
- Any thread count (`0` = all cores), with reusable worker pools.
- Windows `Screen`: DXGI GPU capture with automatic GDI fallback, per-monitor DPI awareness.
- Windows `Ocr`: text recognition with the engine built into Windows, phrase search with
  bounding boxes, region cropping.
- Python extension (`pip install` wheel, Python 3.10+, GIL released during work).
- C API (`ferriseye_c.dll` / `.so`) with `ferriseye.h`.

### Fixed (compared to the RustyClicker code it came from)

- DXGI capture returned all-black frames on scaled (high-DPI) displays and when the first
  duplicated frame carried only a mouse-pointer update.
- Mixing grayscale and BGRA captures on a static screen could return an empty or stale buffer.
- A leftover `[GDI DEBUG]` line was printed to stdout on every GDI fallback.
- The input-desktop attach leaked a desktop handle on every capture.
- OCR busy-waited (1 ms sleep loop) for results; it now blocks on the async operation.
