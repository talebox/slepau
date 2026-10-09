#!/usr/bin/env python3
"""Every nushell script in the tree parses.

A syntax error in a lane script is invisible until the night someone runs
that lane. `scripts/nginx.nu` was broken exactly that way: its comment
gained a parenthesised clause inside a `$"…"` string, and nushell reads
`(…)` there as a command, so the file stopped parsing and only
`nginx render` would have said so.

`nu-check <file>` is the parser alone — no sourcing, no globals evaluated,
no side effects — so this is a read of the tree, one `nu` per file (~18
of them, about a second) so the culprit can be named rather than counted.
Prints `scripts parse OK` and exits 0 when clean; otherwise the file and
nushell's own complaint, non-zero. Run from the repo root:

	python3 scripts/gates/nu_parse.py .
"""
import glob, json, os, subprocess, sys

ROOT = sys.argv[1] if len(sys.argv) > 1 else "."
SKIP = (".mush", ".tmp", "target", "node_modules", "dist_watch")

files = sorted(
	p
	for p in glob.glob(os.path.join(ROOT, "**", "*.nu"), recursive=True)
	if not any(
		p.startswith(os.path.join(ROOT, s) + os.sep)
		or os.sep + s + os.sep in p
		for s in SKIP
	)
)

bad = []
for path in files:
	# The path goes to nushell as a quoted word; the answer is `true`/`false`.
	# `--debug` is what makes the answer usable: nushell prints the file and
	# column the parser stopped at, and a module it cannot read takes every
	# importer down with it, so the complaint names the true culprit.
	run = subprocess.run(
		["nu", "--commands", f"nu-check -d {json.dumps(path)}"],
		capture_output=True,
		text=True,
	)
	if run.returncode != 0 or run.stdout.strip() != "true":
		bad.append((path, run.stderr.strip()))

if not files:
	print("nu_parse: no nushell script found to check", file=sys.stderr)
	sys.exit(1)
for path, _ in bad:
	print(f"# {path} does not parse")
if bad:
	print(f"\n{len(bad)} script(s) nushell cannot read — a lane that fails only when run.")
	# A broken module takes its importers with it: each diagnostic is printed
	# once, however many files reported it.
	for why in dict.fromkeys(w for _, w in bad if w):
		print()
		print(why)
	sys.exit(1)
print(f"scripts parse OK ({len(files)})")
