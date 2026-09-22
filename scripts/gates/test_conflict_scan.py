#!/usr/bin/env python3
"""Pins `scripts/gates/conflict_scan.py` — the lane the incident wanted.

`docs/ui/audit_apps.md` carried a literal `<<<<<<< HEAD` line through the
merge `ac4fd066` (2026-09-21) and kept it until `3c05b07c`. All lanes
were green, so the lane's edges are what need pinning:
  * each marker git writes fails, at its own line, nonzero;
  * a bare `=======` with no companion marker does not — it is a
    markdown setext heading underline and this tree's docs are full of
    `=` rules — while the same line beside a `<<<<<<< ` does;
  * a marker in a gitignored file is not read: the scan is `git ls-files`.

Fixtures are throwaway `git init`s under the system temp dir, staged
only (`git ls-files` reads the index), so this test commits no marker
anywhere. Nothing imports the gate: it is exercised through the same
interface `agent guards` uses — argv, stdout, exit code.

	python3 scripts/gates/test_conflict_scan.py
"""
import os, shutil, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "conflict_scan.py")

LT = "<" * 7 + " HEAD"
GT = ">" * 7 + " contributor/tavla"
PIPES = "|" * 7 + " merged common ancestors"
EQ = "=" * 7

ROOTS, CASES = [], []


def fixture(files):
	"""A throwaway repo with `files` staged under it; its root path."""
	root = tempfile.mkdtemp(prefix="conflict_scan_")
	ROOTS.append(root)
	subprocess.run(["git", "init", "-q", root], check=True, capture_output=True)
	for rel, text in files.items():
		full = os.path.join(root, rel)
		os.makedirs(os.path.dirname(full), exist_ok=True)
		with open(full, "w", encoding="utf-8") as f:
			f.write(text)
	subprocess.run(
		["git", "-C", root, "add", "-A"], check=True, capture_output=True
	)
	return root


def case(name, files, code, *needles):
	"""Run the gate over a fresh fixture; pin its exit code and output."""
	run = subprocess.run(
		[sys.executable, GATE, fixture(files)], capture_output=True, text=True
	)
	bad = run.returncode != code or any(n not in run.stdout for n in needles)
	print(f"{'FAIL' if bad else 'ok  '} {name}")
	if bad:
		print(f"     wanted exit {code} and {needles!r}; got exit {run.returncode}")
		for line in run.stdout.splitlines():
			print(f"     | {line}")
	CASES.append(not bad)


def main():
	case(
		"a `<<<<<<< HEAD` line fails at its own line",
		{"docs/notes.md": "# notes\n\ntext\n" + LT + "\nmore\n"},
		1,
		"docs/notes.md:4:",
		LT,
	)
	case(
		"a `>>>>>>> branch` line fails",
		{"a.md": "x\n" + GT + "\n"},
		1,
		"a.md:2:",
	)
	case(
		"diff3's `||||||| base` fails",
		{"a.md": PIPES + "\n"},
		1,
		"a.md:1:",
	)
	case(
		"a bare `=======` alone is a setext underline, not a finding",
		{"doc.md": "Title\n" + EQ + "\nbody\n"},
		0,
		"conflict_scan OK",
	)
	case(
		"a ten-`=` rule is not git's seven",
		{"doc.md": "Title\n==========\nbody\n"},
		0,
		"conflict_scan OK",
	)
	case(
		"`======= text` is not git's separator",
		{"doc.md": "a\n" + EQ + " pricing\nb\n"},
		0,
		"conflict_scan OK",
	)
	case(
		"`=======` beside a marker fails, in line order",
		{"doc.md": "a\n" + LT + "\nb\n" + EQ + "\nc\n"},
		1,
		"doc.md:2:",
		"doc.md:4:",
	)
	case(
		"a gitignored marker is not read",
		{
			".gitignore": "scratch/\n",
			"scratch/notes.md": LT + "\n",
			"clean.md": "hi\n",
		},
		0,
		"conflict_scan OK",
	)
	case(
		"the 2026-09-21 shape: a marker above a blockquote banner",
		{"docs/ui/audit_apps.md": "> banner\n>\n" + LT + "\n> **Since.**\n"},
		1,
		"docs/ui/audit_apps.md:3:",
	)

	failed = CASES.count(False)
	for root in ROOTS:
		shutil.rmtree(root, ignore_errors=True)
	if failed:
		print(f"\n{failed}/{len(CASES)} conflict_scan case(s) failed.")
		sys.exit(1)
	print(f"\nconflict_scan tests OK ({len(CASES)} cases)")


if __name__ == "__main__":
	main()
