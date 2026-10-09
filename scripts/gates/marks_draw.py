#!/usr/bin/env python3
"""A mark is drawn twice — the web's SVG and the phone's Canvas — and the
second copy is the silent one.

`web/common/comps/UserImg.svelte` draws a person with no photo one of four
glyphs (atoms, an orbit, a gear, a wave), punched out of a disc tinted with
the name's own hue. The phone draws the same four into a bitmap for the
notification's `Person` (`Notices.kt`'s `disc`): `IconCompat.createWithResource`
cannot tint a name's hue, so it redraws rather than recolours. The two are the
same handful of numbers on purpose, and the phone's is off every test path —
change an atom's radius on one side and the other keeps drawing the shape it
always drew, in silence, forever. Nothing would ever fail.

So this reads both drawings and refuses a pair that disagrees. Per mark, every
number of the web's arm must be in the Kotlin's arm, and the Kotlin must carry
all four arms; the finding names the mark, the number the other side still
draws, and both files' lines.

Extra numbers on the Kotlin side are allowed and expected: `stroke-width` and
`stroke-dasharray` are attributes on the SVG's own shape but paint settings
here, a dash phase `0f` has no web counterpart, and a signed number (`q 5 -11`)
is read without its sign on both sides. Order is not compared, for the same
reason: Kotlin must set a paint before it draws with it, the SVG carries the
width on the shape. Numbers are read as they are written — `18.5f * scale` is
18.5 — because the Kotlin names the box's units and scales once.

The four web arms are `{#if mark === 0}` … `{/if}` in order; the Kotlin's are
the `// mark N` comment first inside each branch of `disc`'s `when`, which the
function's own docs say the lane reads. Prints `marks_draw OK (4 glyphs)` and
exits 0 when the four agree, one finding per mark that does not and exit 1,
and exit 2 when a file a mark is drawn in is missing. Run from the repo root:

	python3 scripts/gates/marks_draw.py .
"""
import os, re, sys
from collections import Counter

WEB = "web/common/comps/UserImg.svelte"
KOT = "app/src-tauri/gen/android/app/src/main/java/dev/talebox/app/Notices.kt"

# The four web arms in the order they are written. `{:else}` is the wave: the
# web's own last case, which carries no number to read.
WEB_ARM = re.compile(r"\{#if mark === (\d)\}|\{:else if mark === (\d)\}|\{:else\}")
# The Kotlin's anchors, first thing inside each branch of `disc`'s `when`.
KOT_ARM = re.compile(r"^[ \t]*// mark (\d)\b", re.M)
# Every number as written, sign dropped: `18.5f`, `6.5`, `-11` is 11.
NUMBER = re.compile(r"\d+(?:\.\d+)?")
# A branch ends at the line that holds nothing but its closing brace, so the
# `0 -> {` of the next arm (and the `}` of the `when` itself) is never read as
# part of this glyph's numbers.
CLOSE = re.compile(r"\n[ \t]*\}")


def web_arms(src):
	"""`{n: (body, line)}` — each glyph's arm of the SVG, keyed by its mark id."""
	start = src.find("{#if mark === 0}")
	if start < 0:
		return {}
	stop = src.find("{/if}", start)
	region = src[start:stop if stop > 0 else len(src)]
	marks = list(WEB_ARM.finditer(region))
	out = {}
	for i, m in enumerate(marks):
		end = marks[i + 1].start() if i + 1 < len(marks) else len(region)
		n = m.group(1) or m.group(2) or "3"
		out[int(n)] = (region[m.end():end], src.count("\n", 0, start + m.start()) + 1)
	return out


def kotlin_arms(src):
	"""`{n: (body, line)}` — each glyph's branch of `disc`, keyed by its mark id."""
	out = {}
	for m in KOT_ARM.finditer(src):
		close = CLOSE.search(src, m.end())
		out[int(m.group(1))] = (
			src[m.end():close.start() if close else len(src)],
			src.count("\n", 0, m.start()) + 1,
		)
	return out


def numbers(body):
	return [float(n) for n in NUMBER.findall(body)]


def first_missing(wanted, have):
	"""The index of the first of `wanted`, in order, that `have` cannot pay for."""
	left = Counter(have)
	for i, value in enumerate(wanted):
		if left[value] <= 0:
			return i
		left[value] -= 1
	return None


def main():
	root = sys.argv[1] if len(sys.argv) > 1 else "."
	src = {}
	for rel in (WEB, KOT):
		full = os.path.join(root, rel)
		if not os.path.exists(full):
			print(f"{rel}: missing — a mark is drawn here")
			sys.exit(2)
		src[rel] = open(full, encoding="utf-8", errors="replace").read()

	web, kot = web_arms(src[WEB]), kotlin_arms(src[KOT])
	bad = []
	for n in range(4):
		if n not in web:
			bad.append(f"{WEB}: no `{{#if mark === {n}}}` arm — the four glyphs are read from there")
		if n not in kot:
			bad.append(f"{KOT}: no `// mark {n}` arm in `disc` — the four glyphs are drawn there")
	for n in sorted(set(web) & set(kot)):
		body, line = web[n]
		kbody, kline = kot[n]
		wanted = numbers(body)
		i = first_missing(wanted, numbers(kbody))
		if i is not None:
			# The web's own line for that number, not just its arm's: the
			# body starts on the arm's line, so the newlines before it count.
			hit = list(NUMBER.finditer(body))[i]
			wline = line + body.count("\n", 0, hit.start())
			bad.append(f"{KOT}:{kline}: mark {n} misses {wanted[i]:g} — `{WEB}:{wline}` draws it")

	for line in bad:
		print(line)
	if bad:
		print(f"\n{len(bad)} mark(s) drifted: the web's glyph and the phone's are one drawing.")
		sys.exit(1)
	print(f"marks_draw OK ({len(web)} glyphs)")


if __name__ == "__main__":
	main()
