import sys
from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw

out = Path(sys.argv[1])

W, H = 1120, 380
y, x = np.mgrid[0:H, 0:W].astype(np.float32)
beam = np.zeros((H, W, 3), np.float32)
for at, lean, wide, power, tone in [(640, 0.95, 90, 0.95, (92, 124, 255)), (760, 0.8, 130, 0.75, (59, 54, 255)), (930, 0.62, 170, 0.6, (34, 40, 190)), (560, 1.05, 34, 0.5, (190, 205, 255))]:
    off = (x - at - y * lean) / wide
    ray = np.where(off > 0, np.exp(-(off ** 2) * 1.1), np.exp(-(off ** 2) * 7))
    fade = np.clip(1 - y / H * 0.75, 0, 1) ** 1.3
    beam += (ray * fade * power)[..., None] * np.array(tone, np.float32)
beam *= np.clip((x - 380) / 420, 0, 1)[..., None] ** 1.2
rng = np.random.default_rng(4)
beam = np.clip(beam * 0.8 + np.array((4, 4, 6), np.float32) + rng.uniform(-1.2, 1.2, (H, W, 1)), 0, 255).astype(np.uint8)
Image.fromarray(beam, "RGB").save(out / "beam.png", optimize=True)

BLUE, WHITE, CORAL = "#4358ff", "#ffffff", "#ff6a55"


def logo(size, track, knob, stem, leg, box):
    # Each shape is left, top, right, bottom, corner.
    big = 2048
    k = big / box
    im = Image.new("RGBA", (big, big), (67, 88, 255, 0))
    d = ImageDraw.Draw(im)
    at = lambda *v: tuple(round(x * k) for x in v)
    l, t, r, b, c = track
    d.rounded_rectangle(at(l, t, r, b), (b - t) / 2 * k, fill=BLUE)
    d.rectangle(at(l, t + c, (l + r) / 2, b), fill=BLUE)
    d.rounded_rectangle(at(l, t, (l + r) / 2, b), c * k, fill=BLUE, corners=(True, False, False, False))
    x, y, q = knob
    d.ellipse(at(x - q, y - q, x + q, y + q), fill=WHITE)
    l, t, r, b, c = stem
    d.rounded_rectangle(at(l, t, r, b), c * k, fill=BLUE, corners=(False, False, True, True))
    l, t, r, b, c = leg
    d.pieslice(at(2 * l - r, t, r, 2 * b - t), 270, 360, fill=CORAL)
    d.rectangle(at(l, b - c, l + c, b), fill=(0, 0, 0, 0))
    d.pieslice(at(l, b - 2 * c, l + 2 * c, b), 90, 180, fill=CORAL)
    # Colour under see-through pixels, so the edges don't pick up a dark rim.
    a = np.asarray(im, np.float32)
    n = big // size if big % size == 0 else None
    if n:
        a = a.reshape(size, n, size, n, 4)
        w = a[..., 3:]
        total = w.sum((1, 3))
        rgb = (a[..., :3] * w).sum((1, 3)) / np.maximum(total, 1)
        return Image.fromarray(np.dstack([rgb, total / (n * n)]).round().astype(np.uint8), "RGBA")
    return im.convert("RGBa").resize((size, size), Image.LANCZOS).convert("RGBA")


def at_size(n):
    if n <= 24:
        return logo(n, (1, 1, 15, 8, 1), (11.5, 4.5, 2.1), (1, 9, 7, 15, 1), (8, 9, 15, 15, 1), 16)
    return logo(n, (56, 48, 464, 256, 40), (360, 152, 68), (56, 272, 248, 464, 40), (264, 272, 464, 464, 40), 512)


at_size(256).save(out / "logo.png", optimize=True)
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
all_sizes = [at_size(n) for n in sizes]
all_sizes[-1].save(out / "icon.ico", sizes=[(n, n) for n in sizes], append_images=all_sizes[:-1])
