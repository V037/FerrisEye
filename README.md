# FerrisEye 🦀👁️

**Find an image inside another image, fast.** FerrisEye is an image recognition library
written in Rust and built for speed. Give it a small picture (a button, an icon, a sprite)
and a big one (a screenshot, a photo, a video frame), and it tells you where the small one is,
usually in **10–30 ms for a full-HD frame** on an ordinary CPU.

It ships as:

- a **Rust crate** (`ferriseye`)
- a **Python extension** (`import ferriseye`, works with Python 3.10+)
- a **C-compatible DLL** (`ferriseye_c.dll` + `ferriseye.h`), usable from C, C++, C#, Go, AutoHotkey...

On Windows it also includes fast **screen capture** (GPU, ~12 ms for a 4K frame) and
**text recognition (OCR)** through the engine built into Windows. Nothing extra to install.

## Honest disclaimer: what this is, and what it is not

FerrisEye is **classic computer vision** (*template matching*), not an AI model.

| | FerrisEye | AI models (YOLO, CLIP, ...) |
| --- | --- | --- |
| Finds | the **same** picture you gave it | *kinds* of things ("a cat", "any button") |
| Size / rotation changes | ❌ must match the size and angle | ✅ handles them |
| Lighting / color changes | ⚠️ tolerates brightness and contrast, not big changes | ✅ |
| Speed | ⚡ ~6–30 ms per 1080p frame on a CPU | usually needs a GPU to be real-time |
| Setup | none: no model, no training, no GPU | model files, often a GPU |
| Binary size | ~1 MB | hundreds of MB |

So it is **inferior to real image recognition models** at understanding images. It is
**great** when you know exactly what you are looking for and want it found *now*: game bots
and macros, UI test automation, "click this button when it appears", finding sprites in
screenshots, checking whether a logo appears in a frame.

## Quick start

### Python

Download the wheel for your platform from the
[Releases page](https://github.com/V037/FerrisEye/releases) and install it:

```powershell
pip install ferriseye-0.1.0-cp310-abi3-win_amd64.whl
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

```toml
[dependencies]
ferriseye = { git = "https://github.com/V037/FerrisEye" }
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

1. **Grayscale.** Color is dropped (BT.601 luma), which cuts the work by 3×.
2. **ZNCC score.** Each candidate position is scored with *zero-mean normalized
   cross-correlation*: 1.0 means identical, and it ignores uniform brightness/contrast changes.
3. **Image pyramid.** Both images are shrunk 2×, 4×, 8×. The tiny version is searched
   everywhere, then the best ~1000 distinct spots are refined level by level, with small
   local searches, to an exact full-size score. That's most of the speed: a
   full-resolution brute-force search is 10–100× slower.
4. **Alignment.** Shrinking averages blocks of pixels, so a target that is not aligned with
   the blocks looks a little different from the shrunken template. The tiny version is
   also searched with the template shifted by half a block, which halves the worst
   misalignment. `fast=True` skips that second pattern (about 2× less coarse work).
5. **SIMD + multithreading.** The heavy loops use SSE2 vector instructions (eight positions
   at a time) and all cores (Rayon). A search costs the same whether or not the template
   is there.

FerrisEye started on the [`corrmatch`](https://github.com/VitalyVorobyev/corrmatch-rs)
crate by Vitaly Vorobyev (MIT/Apache-2.0); the current search engine is its own, written
to make "not on screen" searches as fast as successful ones.

## Benchmarks

Measured on an Intel Xeon E5-2680 v4 (14 cores / 28 threads, 2016), Windows 11, release build.
Newer CPUs will be faster. Run the examples to measure your own machine.

**Real screenshot, 3840×2160** is the number that matters. 60 random patches per size, all cores
(`cargo run --release --example accuracy -- your_screenshot.png`). A hit is the right spot
(±1 px) or an identical-looking one elsewhere:

| template size | found (default) | time if found | found (`fast`) | time if absent (default / fast) |
| --- | ---: | ---: | ---: | ---: |
| 16 px | 100 % | 30 ms | 98 % | 27 / 19 ms |
| 24 px | 100 % | 30 ms | 98 % | 31 / 23 ms |
| 32 px | 95 % | 18 ms | 100 % | 19 / 15 ms |
| 48 px | 100 % | 19 ms | 100 % | 19 / 15 ms |
| 64 px | 100 % | 18 ms | 100 % | 18 / 16 ms |
| 96 px | 100 % | 14 ms | 100 % | 14 / 13 ms |

The previous engine (0.1.0) found 81–98 % of the same patches and took 140–500 ms when
the template was absent.

Takeaways:

- **Absent costs the same as present**, so polling loops ("wait until the button appears")
  are cheap. `fast=True` saves a further ~20 %.
- **Bigger templates are more reliable.** Crop your template generously; templates with
  strong, distinctive features do better than small patches of text, which repeat on screen.

**Worst case: pure random noise**, 1920×1080 frame, 64×64 template
(`cargo run --release --example bench`). Noise has no smooth areas, which is the hardest
input for a pyramid search:

| threads | present | absent | present, `fast` | absent, `fast` |
| --- | ---: | ---: | ---: | ---: |
| 1 | 59 ms | 64 ms | 64 ms | 64 ms |
| 4 | 23 ms | 20 ms | 18 ms | 19 ms |
| 8 | 16 ms | 15 ms | 12 ms | 12 ms |
| all (28) | 14 ms | 14 ms | 12 ms | 12 ms |

**Screen capture** (Windows, DXGI): ~12 ms per 3840×2160 frame in Rust (grayscale). Smaller screens
are proportionally faster.
From Python, a 4K capture is ~20 ms because 8 MB has to be copied into a Python `bytes`.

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
