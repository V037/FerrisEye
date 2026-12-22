# FerrisEye 🦀👁️

[![crates.io](https://img.shields.io/crates/v/ferriseye.svg)](https://crates.io/crates/ferriseye)
[![docs.rs](https://docs.rs/ferriseye/badge.svg)](https://docs.rs/ferriseye)
[![PyPI](https://img.shields.io/pypi/v/ferriseye.svg)](https://pypi.org/project/ferriseye/)
[![CI](https://github.com/V037/FerrisEye/actions/workflows/ci.yml/badge.svg)](https://github.com/V037/FerrisEye/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT)

**Find an image inside another image, fast.** FerrisEye is a lightweight template-matching
library written in Rust — designed as a small, fast substitute for OpenCV's
`matchTemplate(TM_CCOEFF_NORMED)` when all you need is finding a known template in a
screenshot, frame, or image. Give it a small picture (a button, an icon, a sprite) and a
big one, and it usually returns in **11–30 ms for a 4K frame** on CPU (vs ~306–346 ms for
OpenCV's exact `matchTemplate` + `minMaxLoc` on the same machine).

![FerrisEye live detection on a synthetic 1080p UI frame](https://raw.githubusercontent.com/V037/FerrisEye/main/docs/demo-match.png)

*Live FerrisEye v0.2.0 `find()` and `find_all()` detections run on a synthetic 1080p UI
frame (warm-run, all CPU cores, grayscale).*

It ships as:

- a **Rust crate** (`ferriseye`)
- a **Python extension** (`import ferriseye`, works with Python 3.10+)
- a **C-compatible DLL** (`ferriseye_c.dll` + `ferriseye.h`), usable from C, C++, C#, Go, AutoHotkey...

On Windows it also includes fast **screen capture** (GPU, ~12 ms for a 4K frame) and
**text recognition (OCR)** through the engine built into Windows. Nothing extra to install.

## Honest disclaimer: what this is, and what it is not

FerrisEye is **classic computer vision** (*template matching*), not an AI model — and it
uses a **coarse-to-fine pyramid** rather than OpenCV's exact exhaustive scan:

| | FerrisEye | OpenCV `TM_CCOEFF_NORMED` | AI models (YOLO, CLIP, ...) |
| --- | --- | --- | --- |
| Finds | the **same** picture you gave it | the **same** picture you gave it | *kinds* of things ("a cat", "any button") |
| Accuracy on exact crops | ~96.7–100% (pyramid) | 100% (exact exhaustive) | semantic / probabilistic |
| Size / rotation changes | ❌ must match size & angle | ❌ must match size & angle | ✅ handles them |
| Lighting / color changes | ⚠️ tolerates brightness/contrast | ⚠️ tolerates brightness/contrast | ✅ |
| 4K UI search (CPU) | ⚡ **11–30 ms** | ~306–346 ms | usually needs a GPU |
| Setup / footprint | ~1 MB, no model, no OpenCV | heavy native dependency | model files, often a GPU |

So it is **inferior to real image recognition models** at understanding images, and it
trades OpenCV's guaranteed exhaustive scan for roughly **10–30× faster 4K searches**. It is
**great** when you know exactly what you are looking for and want it found *now*: game bots
and macros, UI test automation, "click this button when it appears", finding sprites in
screenshots, checking whether a logo appears in a frame.

## Quick start

### Python

Install from [PyPI](https://pypi.org/project/ferriseye/) (pre-built wheels for Windows and
Linux x86-64; macOS ARM wheels are also on the
[Releases page](https://github.com/V037/FerrisEye/releases)):

```powershell
pip install ferriseye
```

```python
import ferriseye

button = ferriseye.Template("button.png")          # prepare once
hit = button.find_in_file("screenshot.png")         # search many times
if hit:
    print(hit.center, hit.score)                    # (x, y), 0.0–1.0

# Windows: search the live screen. Keep the Screen object and reuse it in loops.
screen = ferriseye.Screen()
hit = screen.find(button, confidence=0.9)
for m in screen.find_all(button, max_results=5):   # every copy, best first
    print(m.rect)

# Windows OCR
print(screen.read_text(region=(0, 0, 800, 300)))   # (x, y, width, height)
box = screen.find_text("Start game")                # case and punctuation ignored
if box:
    print("click at", box.center)
```

Full list:

| Python | What it does |
| --- | --- |
| `Template(path)`, `Template.from_bytes/from_gray/from_rgba/from_bgra(...)` | Load and prepare a template |
| `t.find_in_file(path)`, `t.find_all_in_file(path, max_results=10)` | Search an image file |
| `t.find_in_gray(data, w, h)`, `t.find_all_in_gray(...)` | Search raw 8-bit grayscale bytes |
| `find_in_image(template_path, image_path)` | One-shot helper |
| `Screen()` (Windows) | `.find`, `.find_all`, `.capture_gray`, `.capture_bgra`, `.read_text`, `.read_words`, `.find_text`, `.contains_text`, `.backend` |
| `find_on_screen(path)`, `read_screen_text()`, `read_image_text(path)` (Windows) | One-shot helpers |

Every search takes `confidence=0.9`, `threads=0` (0 = all cores) and `fast=False`.
Results are `Match(x, y, width, height, score)` with `.center` and `.rect`.
The GIL is released while Rust works, so other Python threads keep running.

### Rust

Install from [crates.io](https://crates.io/crates/ferriseye) ([API docs on docs.rs](https://docs.rs/ferriseye)):

```powershell
cargo add ferriseye
```

Or in `Cargo.toml`:

```toml
[dependencies]
ferriseye = "0.2.1"
```

```rust
use ferriseye::{FindOptions, Template};

let button = Template::open("button.png")?;
let screenshot = ferriseye::load_gray("screenshot.png")?;
let opts = FindOptions::default().with_confidence(0.9);
if let Some(hit) = button.find(screenshot.as_raw(), screenshot.width(), screenshot.height(), &opts)? {
    println!("found at {:?} (score {:.3})", hit.center(), hit.score);
}

// Windows only (features "capture" and "ocr", on by default):
let mut screen = ferriseye::Screen::new();
let hit = screen.find(&button, &opts)?;
let text = ferriseye::Ocr::new()?.recognize_screen(&mut screen, None)?;
println!("{}", text.text);

```

On Linux and macOS the matching works everywhere; `Screen` and `Ocr` are simply not compiled.
Disable them on Windows too with `default-features = false`.

### C / C++ / other languages

Download `ferriseye_c.dll`, `ferriseye_c.dll.lib` and [`ffi/include/ferriseye.h`](ffi/include/ferriseye.h)
from the Releases page. See [`ffi/examples/find.c`](ffi/examples/find.c).

```c
FeTemplate *t = fe_template_open("button.png");
FeMatch m;
if (fe_find_in_file(t, "screenshot.png", 0.9f, 0, &m) == 1)
    printf("found at %d,%d score %.3f\n", m.x, m.y, m.score);
fe_template_free(t);
```

## How it works (and why it's fast)

1. **Grayscale.** Color is dropped (BT.601 luma), cutting memory and pixel work by 3× for
   RGB (or 4× for RGBA/BGRA).
2. **ZNCC score.** Each candidate position is scored with *zero-mean normalized
   cross-correlation*: 1.0 means identical, and it ignores uniform brightness/contrast changes.
3. **Image pyramid.** Both images are shrunk 2×, 4×, 8×. The tiny version is searched
   everywhere, then the best ~1000 distinct spots are refined level by level, with small
   local searches, to an exact full-size score. That's most of the speed: a
   full-resolution brute-force search is 10–100× slower.
4. **Alignment.** Shrinking averages blocks of pixels, so a target that is not aligned with
   the blocks looks a little different from the shrunken template. The tiny version is
   also searched with the template shifted by half a block, which halves the worst
   misalignment. `fast=True` skips that second pattern (about 2× less coarse-level work,
   typically ~15–25% faster end-to-end).
5. **SIMD + multithreading.** On x86-64, the heavy loops use **SSE2** vector instructions
   (eight positions at a time) and all cores (Rayon). Non-x86-64 targets (such as ARM)
   currently use a scalar fallback; AVX2 and NEON kernels are not implemented yet. A search
   costs about the same whether or not the template is there.

FerrisEye started on the [`corrmatch`](https://github.com/VitalyVorobyev/corrmatch-rs)
crate by Vitaly Vorobyev (MIT/Apache-2.0); the current search engine is its own, written
to make "not on screen" searches as fast as successful ones.

## Benchmarks (vs OpenCV `TM_CCOEFF_NORMED`)

Measured on an **Intel Xeon E5-2680 v4** (14 cores / 28 threads, 2016), **Windows 11**,
with **FerrisEye v0.2.0** (release wheel) and **OpenCV 5.1.0** (`opencv-python-headless`).
Both libraries searched identical contiguous 8-bit grayscale buffers, and OpenCV timings
include `cv2.minMaxLoc()` so both return the winning `(x, y)` coordinate and score.

> **Fairness note:** OpenCV's `matchTemplate(TM_CCOEFF_NORMED)` computes an **exact
> exhaustive** ZNCC map (guaranteed 100% recall on exact crops). FerrisEye uses a
> **coarse-to-fine pyramid** (fast, with the recall rates shown below).

### 1. 4K UI frame (3840×2160) by template size

![4K UI frame: FerrisEye vs OpenCV by template size](https://raw.githubusercontent.com/V037/FerrisEye/main/docs/bench-template-sizes.png)

Absent template (flipped patch not present in the frame) and 60-patch recall check on the
synthetic 4K UI frame (all 28 threads for FerrisEye; both 28T and 1T for OpenCV):

| template | FerrisEye default (ms) | FerrisEye `fast` (ms) | OpenCV 28T (ms) | OpenCV 1T (ms) | speedup (default / `fast`) | recall, 60 patches (default / `fast`) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 16×16 | 29.6 | 21.4 | 308.1 | 310.3 | 10.4× / 14.4× | 98.3% / 95.0% |
| 24×24 | 27.9 | 20.6 | 306.1 | 318.8 | 11.0× / 14.9× | 98.3% / 96.7% |
| 32×32 | 18.4 | 13.8 | 317.8 | 313.5 | 17.3× / 23.0× | 100.0% / 100.0% |
| 48×48 | 20.7 | 15.6 | 342.6 | 325.1 | 16.6× / 22.0× | 98.3% / 95.0% |
| 64×64 | 18.5 | 16.1 | 336.5 | 332.3 | 18.2× / 20.9× | 96.7% / 96.7% |
| 96×96 | 13.7 | 12.5 | 314.9 | 315.2 | 23.0× / 25.2× | 100.0% / 100.0% |
| 128×128 | 11.3 | 10.6 | 346.0 | 340.6 | 30.6× / 32.6× | 100.0% / 100.0% |

Present-template times were similar (13.7–34.4 ms default, 12.2–22.5 ms `fast`,
305.5–349.6 ms OpenCV). Note that OpenCV's FFT-based `TM_CCOEFF_NORMED` path barely
scales with threads on this CPU (1T and 28T are virtually identical).

For reference, on a real 3840×2160 desktop screenshot (`examples/accuracy.rs`), the
previous `corrmatch`-based engine (0.1.0) found 81–98% of random patches and took
140–500 ms when the template was absent; v0.2.0 brought that down to 14–30 ms and
95–100% recall (on a 60-patch sample, `fast` can occasionally hit one more patch than
default when the shifted coarse phase crowds the top-K candidate cap with repeated
patterns).

### 2. Thread scaling on worst-case noise (1920×1080, 64×64 template)

Pure random noise has no smooth areas, making it the hardest input for a pyramid search:

![Thread scaling on worst-case 1080p noise](https://raw.githubusercontent.com/V037/FerrisEye/main/docs/bench-threads.png)

| threads | FerrisEye present (ms) | FerrisEye absent (ms) | FerrisEye `fast` present / absent (ms) | OpenCV present / absent (ms) |
| --- | ---: | ---: | ---: | ---: |
| 1 | 60.1 | 60.9 | 58.8 / 58.1 | 93.8 / 84.0 |
| 2 | 36.8 | 32.8 | 31.8 / 32.0 | 92.0 / 84.6 |
| 4 | 20.4 | 21.0 | 17.3 / 17.2 | 95.0 / 94.8 |
| 8 | 14.4 | 13.7 | 11.7 / 11.1 | 86.4 / 90.5 |
| all (28) | 13.2 | 13.3 | 11.2 / 10.4 | 84.3 / 84.5 |

Takeaways:

- **Faster even single-threaded** on the worst-case 1080p noise frame (60–61 ms vs 84–94 ms),
  and scales cleanly across cores down to ~10–13 ms.
- **Absent costs the same as present**, so polling loops ("wait until the button appears")
  are cheap. `fast=True` saves roughly 15–25% end-to-end.
- **Bigger templates are faster and more reliable** (they shrink cleanly and are more
  distinctive at the coarsest pyramid level).

**Screen capture** (Windows, DXGI): ~12 ms per 3840×2160 frame in Rust (grayscale). Smaller
screens are proportionally faster. From Python, a 4K capture is ~20 ms because 8 MB has to
be copied into a Python `bytes`.

Run the Rust benchmarks on your own machine with:

```powershell
cargo run --release --example bench
cargo run --release --example accuracy -- your_screenshot.png
```

## Tips

- **Same scale.** Take the template from a screenshot at the same resolution and Windows
  display scaling as the screen you search.
- **Confidence.** `0.9` is a good default. Raise it (0.95+) if you get false hits; lower it
  (0.8) if the target is slightly different (anti-aliasing, transparency, small animations).
- **Flat templates fail.** A template that is one solid color has nothing to match and is
  rejected with an error. Include some edges or texture.
- **Reuse objects.** Build a `Template` once and keep one `Screen`. Setup takes ~100–300 ms;
  searches and captures after that are fast.
- **DPI.** Creating a `Screen` makes the process per-monitor DPI aware (if the app hasn't chosen
  a DPI mode already), so captured pixels and match coordinates are real screen pixels, the
  same units mouse-click APIs use.
- **Multiple monitors.** The GPU path captures the primary monitor. If it is unavailable
  (Remote Desktop, some VMs), FerrisEye falls back to GDI, which captures all monitors.
  Check `screen.backend`.
- **OCR languages.** Windows OCR uses the language packs installed in
  *Settings → Time & language → Language*.

## Building from source

Requirements: Rust 1.88+. On Windows, the MSVC toolchain.

```powershell
cargo test                                  # library tests
cargo test -- --ignored                     # + live screen / OCR tests (Windows, needs a desktop)
cargo build --release -p ferriseye-ffi      # C DLL -> target/release/ferriseye_c.dll
pip install maturin
cd python; maturin build --release          # Python wheel -> target/wheels/
```

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
Free for any use, including commercial.

FerrisEye grew out of the image-clicking engine of [RustyClicker](https://github.com/V037/RustyClicker).
