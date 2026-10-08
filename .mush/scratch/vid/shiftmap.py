"""Where the move is: for a pair of frames, the local vertical shift at every row
of the pane. A uniform scroll is one flat line; a box that grew shows a step, and
the row of the step is the growth point.

Usage: python3 shiftmap.py 254 255
"""
import sys
import numpy as np
from PIL import Image

X0, X1, Y0, Y1 = 1215, 1880, 100, 870
MAX = 420
PATCH = 24


def load(n):
    p = f"/home/rubend/p/talebox/.mush/scratch/vid/p_{int(n):04d}.png"
    return np.asarray(Image.open(p).convert("L"), dtype=np.float32)[Y0:Y1, X0:X1]


a, b = load(sys.argv[1]), load(sys.argv[2])  # a = before, b = after
h, w = a.shape
prof = []
for y in range(PATCH, h - PATCH, 8):
    strip = b[y - PATCH : y + PATCH]
    best, bs = 1e9, 0
    for s in range(0, MAX):  # b[y] ≈ a[y + s]  (content moved up by s)
        if y + PATCH + s > h:
            break
        d = np.abs(strip - a[y - PATCH + s : y + PATCH + s]).mean()
        if d < best:
            best, bs = d, s
    prof.append((y + Y0, bs, round(best, 1)))
for y, s, d in prof:
    bar = "#" * int(s / 4)
    print(f"y {y:4d}  shift {s:4d}  res {d:6.1f}  {bar}")
