"""Mean absolute Laplacian of a region: crude sharpness / noise metric. Usage: sharpness.py img x0 y0 x1 y1"""
import sys
import numpy as np
from PIL import Image
img = np.asarray(Image.open(sys.argv[1]).convert("L")).astype(float)
x0, y0, x1, y1 = map(int, sys.argv[2:6])
r = img[y0:y1, x0:x1]
lap = np.abs(4 * r[1:-1, 1:-1] - r[:-2, 1:-1] - r[2:, 1:-1] - r[1:-1, :-2] - r[1:-1, 2:])
print("%s laplacian %.3f" % (sys.argv[1], lap.mean()))
