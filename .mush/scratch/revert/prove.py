#!/usr/bin/env python3
"""One revert proof per new/changed cell: break the rule, run *that* cell, show
the red, restore. Run from the workspace root: `python3 .mush/scratch/revert/prove.py`."""
import subprocess, sys, shutil
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]

CASES = [
    ("picker.js::first_ask — a blank field is the plain listing, words are the search",
     "web/apps/chunk/comps/picker.js",
     '\tconst words = String(query ?? "").trim()\n\treturn words ? { search: words, limit: PAGE } : { limit: PAGE }',
     '\treturn { limit: PAGE }',
     "apps/chunk/comps/picker.test.js", "a blank field"),
    ("picker.js::next_ask — no step past the end of a list",
     "web/apps/chunk/comps/picker.js",
     "\tif (done || !items?.length) return null",
     "\tif (!items?.length) return null",
     "apps/chunk/comps/picker.test.js", "a step carries the question"),
    ("picker.js::accepts — another asker's answer is not this list's",
     "web/apps/chunk/comps/picker.js",
     "\t!!page &&\n\t(page.query?.search ?? null) === (first_ask(query).search ?? null)",
     "\t!!page",
     "apps/chunk/comps/picker.test.js", "an answer is this list"),
    ("picker.js::land — a step appends, the first page replaces",
     "web/apps/chunk/comps/picker.js",
     "\treturn page?.query?.cursor ? [...(items ?? []), ...data] : data",
     "\treturn data",
     "apps/chunk/comps/picker.test.js", "the first page of a question replaces"),
    ("picker.js::at_end — a short page is the end",
     "web/apps/chunk/comps/picker.js",
     "export const at_end = (page) => (page?.data?.length ?? 0) < (page?.query?.limit ?? PAGE)",
     "export const at_end = (page) => (page?.data?.length ?? 0) <= (page?.query?.limit ?? PAGE)",
     "apps/chunk/comps/picker.test.js", "a short page is the end"),
    ("picker.js::toggle — the selection is by id, never by object",
     "web/apps/chunk/comps/picker.js",
     "\t(selected ?? []).some((m) => m.id === item.id)",
     "\t(selected ?? []).some((m) => m === item)",
     "apps/chunk/comps/picker.test.js", "a tap takes a record in and out"),
    ("picker.js::empty_line — the door's refusal wins",
     "web/apps/chunk/comps/picker.js",
     "\tif (said) return String(said)",
     "\tif (false) return String(said)",
     "apps/chunk/comps/picker.test.js", "the door's refusal wins"),
    ("MediaPicker.svelte — the picker takes a page only when it is its ask",
     "web/apps/chunk/comps/MediaPicker.svelte",
     "\t\tif (!accepts(page, query)) return;",
     "\t\t",
     "apps/kurji/listing_door.test.js", "the picker and the overlay"),
    ("socket_use.test.js — subscribeTo's own option keys include value",
     "web/apps/chunk/socket_use.test.js",
     'const OPTIONS = new Set(["init_with", "request_on", "request_on_reconnect", "value"])',
     'const OPTIONS = new Set(["init_with", "request_on", "request_on_reconnect"])',
     "apps/chunk/socket_use.test.js", "every subscribeTo option key"),
]

for label, rel, old, new, test_file, pattern in CASES:
    path = ROOT / rel
    text = path.read_text()
    if old not in text:
        print(f"!! {label}: the break did not apply (needle not found)")
        continue
    path.write_text(text.replace(old, new, 1))
    print(f"── revert proof: {label}")
    out = subprocess.run(
        ["node", "--test", f"--test-name-pattern={pattern}", test_file],
        cwd=ROOT / "web", capture_output=True, text=True,
    ).stdout
    for line in out.splitlines():
        if line.startswith(("ok ", "not ok ", "# tests ", "# pass ", "# fail ")):
            print("   " + line.split("  ---")[0])
    path.write_text(text)

diff = subprocess.run(["git", "diff", "--stat"], cwd=ROOT, capture_output=True, text=True).stdout
print("restored; git diff --stat:")
print(diff or "   (clean)")
