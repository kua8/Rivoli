import sys
from pathlib import Path
import numpy as np
from PIL import Image

W, H, K = 820, 520, 1.5
y, x = np.mgrid[0:int(H * K), 0:int(W * K)].astype(np.float32) / K
beam = np.zeros((*x.shape, 3), np.float32)
for at, lean, wide, power, tone in [(420, 0.62, 70, 0.95, (92, 124, 255)), (500, 0.55, 120, 0.8, (59, 54, 255)), (640, 0.42, 170, 0.6, (34, 40, 190)), (372, 0.68, 26, 0.5, (190, 205, 255))]:
    off = (x - at - y * lean) / wide
    ray = np.where(off > 0, np.exp(-(off ** 2) * 1.1), np.exp(-(off ** 2) * 7))
    beam += (ray * np.clip(1 - y / H * 0.7, 0, 1) ** 1.2 * power)[..., None] * np.array(tone, np.float32)
beam *= np.clip((x - 340) / 220, 0, 1)[..., None] ** 1.2
rng = np.random.default_rng(4)
beam = np.clip(beam * 0.75 + rng.uniform(-0.8, 0.8, (*x.shape, 1)), 0, 255).round().astype(np.uint8)
Image.fromarray(beam, "RGB").save(Path(sys.argv[1]) / "beam.png", optimize=True)
