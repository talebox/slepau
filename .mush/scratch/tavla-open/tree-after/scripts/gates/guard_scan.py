#!/usr/bin/env python3
"""Every guard recovers (AGENTS.md; `common::utils::LockRecover`).

A `std` lock poisons itself forever the moment a thread panics holding a
guard, so `.read().unwrap()` turns one request's bug into every later
request's panic, and a `.lock().unwrap()` in a `Drop` that is already
unwinding aborts the process. Guards go through `rlock`/`wlock`/`mlock`.

This refuses that one shape and nothing else. A `.read()` that *branches*
on the poison is a decision, not the bug — there are 68 of those in this
tree, which is why `clippy`'s `disallowed-methods` (it bans the method,
not the mistake) was the wrong instrument for the same job.

A site that genuinely wants the raw call says so on the line above:
    // raw guard: this test asserts the cascade

A whole file opts out with a reason in its module docs:
    //! raw guards: dacru's production takes go through `lock_ok`; these
    //! are its tests, where a poisoned lock is a finding and must be loud.

The file-level form is the coarse one and it is here for exactly one
case — dacru, whose 66 sites are all in `#[cfg(test)]` blocks scattered
across ten files, and whose production code takes every lock through its
own `lock_ok`. Marking them one by one would bury the reason in noise.
It costs a hole: a *new* raw guard in one of those files goes unseen. If
you reach for this and you are not dacru, mark the sites instead.

`.mush` and `.claude` are skipped with the build dirs: they are other
checkouts of this same tree (agent worktrees), so walking them counts one
site twice and reports paths nobody edits.
"""
import os, re, sys

SHAPE = re.compile(r"\.(?:read|write|lock)\s*\(\s*\)\s*\.(?:unwrap|expect)\s*\(")
SKIP = {"target", "node_modules", ".git", "dist", ".tmp", "out", ".mush", ".claude"}
MARK = "raw guard:"
FILE_MARK = "raw guards:"

bad = []
for root, dirs, files in os.walk(sys.argv[1] if len(sys.argv) > 1 else "."):
	dirs[:] = [d for d in dirs if d not in SKIP]
	for f in sorted(files):
		if not f.endswith(".rs"):
			continue
		p = os.path.join(root, f)
		src = open(p, encoding="utf-8", errors="replace").read()
		if FILE_MARK in src:
			continue
		# Blank the `//` lines: the doctrine's own prose quotes the shape.
		lines = src.split("\n")
		hidden = "\n".join("" if l.lstrip().startswith("//") else l for l in lines)
		for m in SHAPE.finditer(hidden):
			n = hidden.count("\n", 0, m.start()) + 1
			if any(MARK in l for l in lines[max(0, n - 2):n]):
				continue
			bad.append((p, n, m.group(0)))

for p, n, txt in bad:
	print(f"{p}:{n}: raw guard `{txt})` — use rlock()/wlock()/mlock()")
if bad:
	print(f"\n{len(bad)} raw guard(s): a poisoned lock must not brick the box.")
sys.exit(1 if bad else 0)
