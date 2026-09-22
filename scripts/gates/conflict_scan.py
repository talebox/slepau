#!/usr/bin/env python3
"""No conflict marker rides a commit (docs/ui/audit_apps.md).

The merge night of 2026-09-21 landed eight contributor branches. One of
them (`ac4fd066`) hit a conflict in `docs/ui/audit_apps.md`, resolved it
by hand, and committed the `<<<<<<< HEAD` line along with the
resolution. Every lane was green: nothing read the docs for a marker.
It rode to master and left in a commit whose only job was to delete
that line (`3c05b07c`).

The list is `git ls-files`, not a walk: `.mush/wt/**` is other agents'
checkouts, `target/`, `web/node_modules/` and `.tmp/` are build output,
and a marker in an untracked scratch file is not a commit yet. The
tracked file's *working-tree* bytes are what gets read — that is the
tree the next commit writes.

What counts as git's marker, exactly:
  * `<<<<<<< `, `>>>>>>> ` and diff3's `||||||| ` — seven of the
    character and then a space, because git writes the ref after the
    marker. A run of `<` with no ref is ASCII art until git says
    otherwise.
  * `=======` is ambiguous: it is also a markdown setext heading
    underline, and this tree's docs are full of `=` rules. So a line of
    exactly seven `=` is a finding only in a file that also carries one
    of the markers above. `==========` is never one (a doc rule), and
    neither is `======= text` (git writes no text after it).
A NUL in the first 8 KiB is git's own test for binary, and a symlink's
blob is its target path, not a file — both are skipped.

Prints `file:line: the marker — what to do` per finding, a count and a
nonzero exit; prints `conflict_scan OK (N tracked text files)` and exits
0 when clean; exits 2 when the list itself cannot be had (not a repo).
Run from the repo root: python3 scripts/gates/conflict_scan.py .
"""
import os, re, subprocess, sys

# git writes the ref after the marker, so the space is the evidence that
# this is git's line and not prose. diff3 (`merge.conflictStyle`) adds
# the base marker, the pipes.
UNAMBIGUOUS = re.compile(r"^(?:<{7}|>{7}|\|{7}) ")
# Seven exactly: git never writes more. Markdown's setext heading
# underline is exactly this line, which is why it is only ever a finding
# beside a marker from the set above.
AMBIGUOUS = re.compile(r"^={7}\s*$")
NUL_WINDOW = 8192

WHY_GIT = "a merge marker — the conflict was not resolved"
WHY_SEP = "git's conflict separator, beside a marker in the same file"


def markers(text):
	"""`(unambiguous, ambiguous)` marker lines in one file's text.

	Each is a list of `(line number, the line)`, in file order. Only the
	caller knows the file, so only the caller can say whether an
	ambiguous `=======` is a separator or a setext underline.
	"""
	unamb, amb = [], []
	for n, line in enumerate(text.split("\n"), 1):
		# Every marker's line starts with one of four characters; the
		# regex is only paid on a line that could be one.
		if line[:1] not in ("<", ">", "|", "="):
			continue
		line = line.rstrip("\r")
		if UNAMBIGUOUS.match(line):
			unamb.append((n, line))
		elif AMBIGUOUS.match(line):
			amb.append((n, line))
	return unamb, amb


def tracked_text(root):
	"""`(path, text)` for each tracked text file under `root`.

	`git ls-files` is the list, so gitignored trees and untracked files
	are out of scope by construction, not by a skip list that drifts.
	"""
	run = subprocess.run(
		["git", "ls-files", "-z"],
		cwd=root,
		capture_output=True,
		text=True,
		errors="replace",
	)
	if run.returncode != 0:
		print(
			f"conflict_scan: `git ls-files` failed in {root!r}: "
			f"{run.stderr.strip()}",
			file=sys.stderr,
		)
		sys.exit(2)
	out = []
	for path in run.stdout.split("\0"):
		if not path:
			continue
		full = os.path.join(root, path)
		if os.path.islink(full) or not os.path.isfile(full):
			continue
		with open(full, "rb") as f:
			head = f.read(NUL_WINDOW)
			if b"\0" in head:
				continue
			data = head + f.read()
		out.append((path, data.decode("utf-8", errors="replace")))
	return out


def main(root):
	files = tracked_text(root)
	bad = []
	for path, text in files:
		unamb, amb = markers(text)
		found = [(n, line, WHY_GIT) for n, line in unamb]
		# The file has a marker git wrote, so its bare `=======` is not
		# a doc's heading underline.
		if unamb:
			found += [(n, line, WHY_SEP) for n, line in amb]
		for n, line, why in sorted(found):
			bad.append((path, n, line, why))
	for path, n, line, why in bad:
		print(f"{path}:{n}: `{line}` — {why}")
	if bad:
		print(f"\n{len(bad)} conflict marker(s) — a merge landed unresolved.")
		sys.exit(1)
	print(f"conflict_scan OK ({len(files)} tracked text files)")


if __name__ == "__main__":
	main(sys.argv[1] if len(sys.argv) > 1 else ".")
