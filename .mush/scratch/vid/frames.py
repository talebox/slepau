"""**Every real frame, pair by pair.** The recording is a person switching
between chats (each switch repaints the pane from scratch), so the interesting
question is not "what changed between two arbitrary frames" but "inside one
chat's own display, what moved, and did it move by scrolling or by growing".

For each consecutive pair at the source's own 60 fps: the mean absolute
difference over the log column, the vertical shift (in real pixels) that best
aligns the pair, and the residual left at that shift. A scroll matches at some
shift with a small residual; a box that *grew* matches at no shift at all.
"""
import glob
import numpy as np
from PIL import Image

DIR = "/home/rubend/p/talebox/.mush/scratch/vid"
X0, X1, Y0, Y1 = 1205, 1905, 100, 870
MAX = 320


def load(path):
    return np.asarray(
        Image.open(path).convert("L").crop((X0, Y0, X1, Y1)), dtype=np.float32
    )


def best_shift(a, b):
    h = a.shape[0]
    best = (0, 1e9)
    for s in range(-MAX, MAX + 1):
        if s >= 0:
            aa, bb = a[: h - s], b[s:]
        else:
            aa, bb = a[-s:], b[: h + s]
        if aa.shape[0] < 120:
            continue
        d = float(np.abs(aa - bb).mean())
        if d < best[1]:
            best = (s, d)
    return best


files = sorted(glob.glob(f"{DIR}/p_*.png"))
prev = load(files[0])
print(f"{'#':>4} {'t':>6} {'mean':>6} {'shift':>6} {'res':>7}   what")
for i in range(1, len(files)):
    cur = load(files[i])
    mean = float(np.abs(cur - prev).mean())
    if mean > 0.5:
        s, res = best_shift(prev, cur)
        kind = "REPAINT (new chat?)" if res > 6 else ("scroll" if s else "in-place")
        print(f"{i:4d} {i/60:6.2f} {mean:6.2f} {s:6d} {res:7.2f}   {kind}")
    prev = cur
