#!/usr/bin/env python3
"""Pins `scripts/gates/marks_draw.py` — the lane the two drawings need.

A name with no photo wears one of four glyphs: the web draws it in
`UserImg.svelte`'s SVG, the phone redraws it in `Notices.kt`'s `disc`. Two
copies of one handful of numbers, and the phone's copy fails *silently* — a
notification is not on anybody's test path. What the lane must do is exact:

  * the real tree's four glyphs agree → exit 0, and the count is said out loud;
  * a radius changed on one side alone → exit 1, naming the mark, the number
    the other side still draws, and both files;
  * the extra numbers a paint needs (a dash repeated, a phase `0f`) are not a
    finding — that is the real tree's own case, and it is green;
  * an arm whose anchor comment is gone is a finding, not a shrug — the lane
    would otherwise read three glyphs and pass;
  * a file the lane reads that is not there → exit 2, with its name.

The green case is the real tree itself; the red ones mutate throwaway copies
of the real files under the system temp dir. Nothing imports the gate: it is
exercised through the same interface `agent guards` uses — argv, stdout, exit
code.

	python3 scripts/gates/test_marks_draw.py
"""
import os, shutil, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
GATE = os.path.join(HERE, "marks_draw.py")

WEB = "web/common/comps/UserImg.svelte"
KOT = "app/src-tauri/gen/android/app/src/main/java/dev/talebox/app/Notices.kt"

ROOTS, CASES = [], []


def real(rel):
	with open(os.path.join(ROOT, rel), encoding="utf-8") as f:
		return f.read()


def fixture(files):
	root = tempfile.mkdtemp(prefix="marks_draw_")
	ROOTS.append(root)
	for rel, text in files.items():
		full = os.path.join(root, rel)
		os.makedirs(os.path.dirname(full) or root, exist_ok=True)
		with open(full, "w", encoding="utf-8") as f:
			f.write(text)
	return root


def case(name, root, code, *needles):
	run = subprocess.run(
		[sys.executable, GATE, root], capture_output=True, text=True
	)
	bad = run.returncode != code or any(n not in run.stdout for n in needles)
	print(f"{'FAIL' if bad else 'ok  '} {name}")
	if bad:
		print(f"     wanted exit {code} and {needles!r}; got exit {run.returncode}")
		for line in run.stdout.splitlines():
			print(f"     | {line}")
	CASES.append(not bad)


def case_copy(name, files, code, *needles):
	"""The same, over a throwaway copy of the real pair — the red cases."""
	case(name, fixture(files), code, *needles)


def tree(kot=None, web=None):
	"""The real pair of files, one side optionally rewritten."""
	return {WEB: web or real(WEB), KOT: kot or real(KOT)}


def main():
	case("the real tree's four glyphs agree", ROOT, 0, "marks_draw OK (4 glyphs)")
	case_copy(
		"an atom's radius changed on the phone alone",
		tree(kot=real(KOT).replace("6.5f * scale", "7.5f * scale")),
		1,
		"mark 0 misses 6.5",
		f"`{WEB}:",
	)
	case_copy(
		"an orbit redrawn wider on the phone alone",
		tree(kot=real(KOT).replace("10f * scale", "12f * scale")),
		1,
		"mark 1 misses 10",
	)
	case_copy(
		"a glyph arm whose anchor is gone is a finding",
		tree(kot=real(KOT).replace("// mark 2", "// the gear")),
		1,
		"no `// mark 2` arm",
	)
	case_copy(
		"a file a mark is drawn in, missing",
		{WEB: real(WEB)},
		2,
		"Notices.kt: missing",
	)

	failed = CASES.count(False)
	for root_dir in ROOTS:
		shutil.rmtree(root_dir, ignore_errors=True)
	if failed:
		print(f"\n{failed}/{len(CASES)} marks_draw case(s) failed.")
		sys.exit(1)
	print(f"\nmarks_draw tests OK ({len(CASES)} cases)")


if __name__ == "__main__":
	main()
