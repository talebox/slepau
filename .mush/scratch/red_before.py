#!/usr/bin/env python3
"""Red-before proof for the paste rule's cells: break one leg, run its own
cell file, keep the failure, restore. Prints the failure lines only."""
import subprocess, sys, shutil, os

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CASES = [
    ("clipboard: the uri-list leg is never read",
     "web/common/clipboard.js",
     '''	const listed = String(data?.getData?.("text/uri-list") ?? "")
		.split(/\\r?\\n/)
		.map((line) => line.trim())
		// RFC 2483: a `#` line is a comment, and anything but a file is a link
		.filter((line) => line.startsWith("file:"));''',
     "	const listed = [];",
     "web/common/clipboard.test.js"),
    ("clipboard: one plain line is taken as a path",
     "web/common/clipboard.js",
     '	if (lines.length === 1 && !lines[0].startsWith("file://")) return [];\n',
     "",
     "web/common/clipboard.test.js"),
    ("clipboard: a path paste with no shell is dropped, not said",
     "web/common/clipboard.js",
     '			? { action: "attach", files: [], paths: clip.paths }\n			: { action: "say", why: "paths_no_shell", paths: clip.paths };',
     '			? { action: "attach", files: [], paths: clip.paths }\n			: { action: "words", text: String(clip.text ?? "") };',
     "web/common/clipboard.test.js"),
    ("clipboard: the guard's edge is off by one (strict <)",
     "web/common/clipboard.js",
     "	lines <= budget.lines && columns <= budget.columns && bytes <= budget.bytes;",
     "	lines < budget.lines && columns < budget.columns && bytes < budget.bytes;",
     "web/common/clipboard.test.js"),
    ("chunk: the old paste rule — files only, no words guard",
     "web/apps/chunk/paste.test.js",
     "const on_paste = (flavors, { files = [], can_read_paths = false } = {}) =>\n	decide({\n		clip: read_clipboard(clipboard(flavors, files)),\n		budget: INSERT_BUDGET,\n		can_read_paths,\n	});",
     "const on_paste = (flavors, { files = [], can_read_paths = false } = {}) =>\n	files.length ? { action: \"attach\", files, paths: [] } : null;",
     "web/apps/chunk/paste.test.js"),
    ("tavla: a failed paste never gives the words back",
     "web/apps/tavla/lib/attach.js",
     '\t(chips || []).some((f) => f.state === "error") ? words : ""',
     '\t"";',
     "web/apps/tavla/attach.test.js"),
    ("kurji: words are handed on instead of said",
     "web/apps/kurji/paste.js",
     '\tif (call.action === "words" || call.action === "insert")\n\t\treturn { action: "say", why: "words_no_home", text: NOTICE.words_no_home };\n',
     "",
     "web/apps/kurji/paste.test.js"),
]


def run(case):
    name, path, old, new, test = case
    full = os.path.join(ROOT, path)
    src = open(full).read()
    if old not in src:
        print(f"!! {name}: the text to break was not found in {path}")
        return
    open(full, "w").write(src.replace(old, new, 1))
    try:
        r = subprocess.run(["node", "--test", test.removeprefix("web/")],
                           cwd=os.path.join(ROOT, "web"), capture_output=True, text=True)
    finally:
        open(full, "w").write(src)
    lines = [l for l in r.stdout.splitlines() if l.startswith("not ok") or l.strip().startswith("error:") or l.strip().startswith("# fail")]
    print(f"\n── {name}  ({path} → {test})")
    for l in lines[:4]:
        print("   " + l.strip()[:160])
    if not lines:
        print("   !! nothing failed — the cell does not hold this leg")


for case in CASES:
    run(case)
