"""Renders hillshade + slope + contour images of a dumped height grid.
Usage: python tools/height_view.py target/height_7.f32 out_prefix"""
import sys
import numpy as np
from PIL import Image

path, prefix = sys.argv[1], sys.argv[2]
size = 160.0
data = np.fromfile(path, dtype="<f4")
n = int(round(len(data) ** 0.5))
height = data.reshape(n, n)
cell = size / n
gy, gx = np.gradient(height, cell)
slope = np.hypot(gx, gy)
print("max h %.2f min h %.2f max slope(deg) %.1f" % (height.max(), height.min(), np.degrees(np.arctan(slope.max()))))
land = height > 0
print("land area m2 %.0f, equiv diameter %.1f" % (land.sum() * cell * cell, 2 * np.sqrt(land.sum() * cell * cell / np.pi)))
ys, xs = np.nonzero(land)
print("land bbox m x %.1f..%.1f z %.1f..%.1f" % ((xs.min() / n - .5) * size, (xs.max() / n - .5) * size, (ys.min() / n - .5) * size, (ys.max() / n - .5) * size))
for lo, hi in [(0, 5), (5, 10), (10, 20), (20, 30), (30, 90)]:
	m = land & (np.degrees(np.arctan(slope)) >= lo) & (np.degrees(np.arctan(slope)) < hi)
	print("slope %2d-%2d deg: %.1f%% of land" % (lo, hi, 100 * m.sum() / land.sum()))
# hillshade, light from the west-north
az, alt = np.radians(315), np.radians(35)
nx, ny, nz = -gx * 3, -gy * 3, np.ones_like(gx)
ln = np.sqrt(nx**2 + ny**2 + nz**2)
light = np.array([np.cos(alt) * np.sin(az), np.cos(alt) * np.cos(az), np.sin(alt)])
shade = np.clip((nx * light[0] + ny * light[1] + nz * light[2]) / ln, 0, 1)
rgb = np.stack([shade] * 3, -1)
water = height <= 0
depth = np.clip(-height / 4, 0, 1)
rgb[water] = np.stack([0.1 + 0.2 * (1 - depth), 0.3 + 0.3 * (1 - depth), 0.5 + 0.3 * (1 - depth)], -1)[water] * (0.7 + 0.3 * shade[water, None])
rgb[~water] *= np.array([1.0, 0.9, 0.7])
contour = (np.abs(height % 0.5) < 0.012) & (height > -3)
rgb[contour] = rgb[contour] * 0.5
Image.fromarray((np.clip(rgb, 0, 1) * 255).astype(np.uint8)).save(prefix + "_shade.png")
sl = np.clip(np.degrees(np.arctan(slope)) / 30, 0, 1)
Image.fromarray((sl * 255).astype(np.uint8)).save(prefix + "_slope.png")
