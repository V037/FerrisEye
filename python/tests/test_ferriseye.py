"""Tests for the Python bindings. Run with:  python -m pytest python/tests  (or plain python)."""

import os
import random
import sys
import tempfile
import time

import ferriseye


def noise(width, height, seed):
    rng = random.Random(seed)
    return bytes(rng.randrange(256) for _ in range(width * height))


def crop(data, width, x, y, w, h):
    return b"".join(data[(y + r) * width + x:(y + r) * width + x + w] for r in range(h))


def test_find_in_gray():
    w, h = 400, 300
    screen = noise(w, h, 1)
    tpl = ferriseye.Template.from_gray(crop(screen, w, 123, 77, 40, 40), 40, 40)
    m = tpl.find_in_gray(screen, w, h)
    assert m is not None
    assert (m.x, m.y, m.width, m.height) == (123, 77, 40, 40)
    assert m.center == (143, 97)
    assert m.score > 0.99
    assert "Match(" in repr(m)


def test_not_found_and_errors():
    w, h = 300, 200
    tpl = ferriseye.Template.from_gray(noise(32, 32, 7), 32, 32)
    assert tpl.find_in_gray(noise(w, h, 2), w, h) is None
    for bad in (
        lambda: ferriseye.Template.from_gray(bytes(100), 10, 10),  # flat
        lambda: ferriseye.Template.from_gray(b"abc", 2, 2),  # wrong size
        lambda: tpl.find_in_gray(b"", w, h),
        lambda: tpl.find_in_gray(noise(w, h, 2), w, h, confidence=2.0),
        lambda: ferriseye.Template("does-not-exist.png"),
    ):
        try:
            bad()
        except ValueError:
            pass
        else:
            raise AssertionError("expected ValueError")


def test_find_all_and_files():
    from PIL import Image

    w, h = 500, 300
    screen = bytearray(noise(w, h, 3))
    icon = noise(32, 32, 4)
    for x, y in [(20, 30), (300, 200)]:
        for r in range(32):
            screen[(y + r) * w + x:(y + r) * w + x + 32] = icon[r * 32:(r + 1) * 32]
    with tempfile.TemporaryDirectory() as tmp:
        shot = os.path.join(tmp, "shot.png")
        icon_path = os.path.join(tmp, "icon.png")
        Image.frombytes("L", (w, h), bytes(screen)).save(shot)
        Image.frombytes("L", (32, 32), icon).save(icon_path)

        tpl = ferriseye.Template(icon_path)
        assert (tpl.width, tpl.height) == (32, 32)
        hits = tpl.find_all_in_file(shot)
        assert sorted((m.x, m.y) for m in hits) == [(20, 30), (300, 200)]
        best = ferriseye.find_in_image(icon_path, shot, threads=2)
        assert best is not None and (best.x, best.y) in [(20, 30), (300, 200)]
        with open(icon_path, "rb") as f:
            assert ferriseye.Template.from_bytes(f.read()).width == 32


def test_screen():
    if sys.platform != "win32":
        return
    screen = ferriseye.Screen()
    w, h, data = screen.capture_gray()
    assert len(data) == w * h and screen.backend in ("dxgi", "gdi")
    w2, h2, bgra = screen.capture_bgra()
    assert (w2, h2) == (w, h) and len(bgra) == w * h * 4
    start = time.perf_counter()
    screen.capture_gray()
    print(f"  capture: {(time.perf_counter() - start) * 1000:.1f} ms ({screen.backend}, {w}x{h})")
    assert isinstance(screen.read_text(region=(0, 0, min(w, 800), min(h, 400))), str)


if __name__ == "__main__":
    print("ferriseye", ferriseye.__version__)
    for name, fn in list(globals().items()):
        if name.startswith("test_"):
            fn()
            print("ok ", name)
