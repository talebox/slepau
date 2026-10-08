"""**What moved, frame by frame.** For each consecutive pair of frames, find the
vertical shift of the chat column that best aligns them, and the residual left at
that shift. A pure scroll matches at some shift with almost no residual; a box
that *grew* (a picture landing, a chart swapping) cannot be matched by any shift
— the residual stays high, and the amount it grew is the shift that best aligns
the content *below* it.
"""
import sys, glob
import numpy as np
from PIL import Image

DIR = "/home/rubend/p/talebox/.mush/scratch/vid"
# the chat column: inside the pane, above the composer, clear of the scrollbar
X0, X1, Y0, Y1 = 1215, 1880, 100, 850
MAX = 260
SS = 2  # subsample


def load(path):
    im = Image.open(path).convert("L")
    a = np.asarray(im, dtype=np.float32)[Y0:Y1, X0:X1]
    return a[::SS, ::SS]


def best_shift(a, b):
    """The shift s (in real pixels) that best maps a onto b: b[y] ≈ a[y - s]."""
    h = a.shape[0]
    best = (None, 1e9)
    for s in range(-MAX // SS, MAX // SS + 1):
        if s >= 0:
            aa, bb = a[: h - s], b[s:]
        else:
            aa, bb = a[-s:], b[: h + s]
        if aa.shape[0] < 60:
            continue
        # compare the middle band only, so the composer/tray never enters
        d = np.abs(aa - bb).mean()
        if d < best[1]:
            best = (s * SS, d)
    return best


files = sorted(glob.glob(f"{DIR}/f_*.png"))
prev = load(files[0])
print(f"{'frames':>12}  {'shift':>6}  {'residual':>8}")
for i in range(1, len(files)):
    cur = load(files[i])
    s, d = best_shift(prev, cur)
    t0, t1 = (i - 1) / 12.0, i / 12.0
    flag = ""
    if abs(s) >= 6 or d > 6:
        flag = "  <-- moved"
    print(f"{t0:5.2f}-{t1:5.2f}s {s:6d}  {d:8.2f}{flag}")
    prev = cur
