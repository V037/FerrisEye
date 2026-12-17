"""FerrisEye quick tour. Needs Windows for the screen and OCR parts.

    pip install ferriseye-*.whl
    python demo.py button.png
"""

import sys
import time

import ferriseye

template_path = sys.argv[1] if len(sys.argv) > 1 else "button.png"

# 1. Prepare the template once (this is the slow-ish part, a few ms).
button = ferriseye.Template(template_path)
print("template:", button)

# 2. Keep one Screen around and reuse it: GPU resources stay alive between calls.
screen = ferriseye.Screen()

for _ in range(5):
    start = time.perf_counter()
    hit = screen.find(button, confidence=0.9)
    ms = (time.perf_counter() - start) * 1000
    if hit:
        print(f"found at {hit.center} (score {hit.score:.3f}) in {ms:.1f} ms")
    else:
        print(f"not on screen ({ms:.1f} ms)")
    time.sleep(0.5)

# 3. Every copy on screen, best first.
for m in screen.find_all(button, max_results=5):
    print("  copy at", m.rect, f"score={m.score:.3f}")

# 4. Read text with the OCR engine built into Windows.
print("text in the top-left corner:", screen.read_text(region=(0, 0, 800, 300))[:200])
box = screen.find_text("File")
if box:
    print("'File' is at", box.center)
