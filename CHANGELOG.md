# Changelog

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
