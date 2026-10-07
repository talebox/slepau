#!/usr/bin/env python3
# Revert proofs for the fold-stands-down change: for each production fact, turn it
# off, run the cells that pin it, print what went red, restore from the commit.
import subprocess, sys, os

ROOT = "/home/rubend/p/talebox/.mush/wt/335"
WEB = os.path.join(ROOT, "web")

CLAMP_PROP = ("\t/** **Is this conversation hers alone?** — you and the box, nobody else, and the\n"
              "\t *  same of a draft with nobody named yet (`lib/rooms.js::her_chat`, which the App\n"
              "\t *  hands down). **Nothing in such a conversation is capped and no mark is drawn**\n"
              "\t *  (`lib/long.js::clampable`'s `hers`): the log is the conversation being read, not\n"
              "\t *  a many-voiced room being skimmed. */\n\texport let hers = false\n")

GUARD = ("\t/** **A row no candidate draws no cap and no mark** — the step's own height and the\n"
         "\t *  short fade are handed to the sheet **only for a candidate** (`--clamp-h` is the\n"
         "\t *  cap the sheet reads under `.clamped`), and the two measure states go with it: a\n"
         "\t *  step kept for this row (`App.svelte::long_steps`, by node key) is left where it\n"
         "\t *  is and touches nothing — no stale cap, and **no button left behind** when a\n"
         "\t *  conversation becomes hers under the reader's hand. A row that later becomes a\n"
         "\t *  candidate draws its cap again and is re-measured by the size shell. */\n"
         "\t$: if (!candidate) {\n\t\tover = false\n\t\tfit = false\n\t}\n\n")

TOLERANT = "\tassert.match(app, /import \\{ [^}]*\\bpane_hue\\b[^}]*\\} from \"\\.\\/lib\\/rooms\\.js\"/, \"the pane asks the room\")"
STRICT = "\tassert.match(app, /import \\{ pane_hue \\} from \"\\.\\/lib\\/rooms\\.js\"/, \"the pane asks the room\")"

NEUTERS = [
    ("A: long.js drops the `hers` rule", ["web/apps/tavla/lib/long.js"],
     [("\tif (hers) return false\n", "")], "apps/tavla/long.test.js"),
    ("B: App stops handing the fact down", ["web/apps/tavla/App.svelte"],
     [("\t\t\thers={hers_alone}\n", "")], "apps/tavla/long.test.js"),
    ("C: App drops the fact itself (import + reactive)", ["web/apps/tavla/App.svelte"],
     [("\timport { her_chat, pane_hue } from \"./lib/rooms.js\"", "\timport { pane_hue } from \"./lib/rooms.js\""),
      ("\t$: hers_alone = her_chat($room, $me$)\n", "")], "apps/tavla/long.test.js"),
    ("D: Clamp stops asking the module's rule", ["web/apps/tavla/Clamp.svelte"],
     [("$: candidate = clampable(msg, arrived, hers)", "$: candidate = clampable(msg, arrived)")],
     "apps/tavla/long.test.js"),
    ("E: both roles stop passing it to the wrapper", ["web/apps/tavla/UserMessage.svelte", "web/apps/tavla/AssistantMessage.svelte"],
     [(" step={long_step} on_more={on_more} {hers}>", " step={long_step} on_more={on_more}>")],
     "apps/tavla/long.test.js"),
    ("F: Clamp hands the cap to every row again", ["web/apps/tavla/Clamp.svelte"],
     [("style={candidate ? `--clamp-h:${height_at(step)}rem;--clamp-fade:${FADE_REM}rem` : null}",
       "style=\"--clamp-h:{height_at(step)}rem;--clamp-fade:{FADE_REM}rem\"")],
     "apps/tavla/long.test.js"),
    ("G: Clamp keeps a stale over/fit on a non-candidate", ["web/apps/tavla/Clamp.svelte"],
     [(GUARD, "")], "apps/tavla/long.test.js"),
    ("H: Log loses its `hers` prop", ["web/apps/tavla/Log.svelte"],
     [("\texport let hers = false\n", "")], "apps/tavla/long.test.js"),
    ("I: Log stops passing it to the rows", ["web/apps/tavla/Log.svelte"],
     [("\t\t\t\t\t\t{hers}\n", "")], "apps/tavla/long.test.js"),
    ("J: Clamp loses its `hers` prop", ["web/apps/tavla/Clamp.svelte"],
     [(CLAMP_PROP, "")], "apps/tavla/long.test.js"),
    ("K: the pane-hue import cell back to its strict form (new import in place)",
     ["web/apps/tavla/voices.test.js"], [(TOLERANT, STRICT)], "apps/tavla/voices.test.js"),
    ("L: the two roles lose the `hers` prop (a compile error)", ["web/apps/tavla/UserMessage.svelte", "web/apps/tavla/AssistantMessage.svelte"],
     [("\texport let hers = false\n", "")], "apps/tavla/long.test.js"),
]

def run(test_file):
    p = subprocess.run(["node", "--test", test_file], cwd=WEB, capture_output=True, text=True)
    out = p.stdout + p.stderr
    fails = []
    lines = out.splitlines()
    for i, l in enumerate(lines):
        if l.startswith("not ok"):
            err = next((lines[j].strip() for j in range(i, min(i + 12, len(lines)))
                        if lines[j].strip().startswith("error:")), "")
            fails.append((l.strip(), err))
    return p.returncode, fails, out

for name, files, subs, test_file in NEUTERS:
    for f in files:
        p = os.path.join(ROOT, f)
        s = open(p).read()
        for old, new in subs:
            assert old in s, f"neuter {name}: not found in {f}: {old[:60]!r}"
            s = s.replace(old, new)
        open(p, "w").write(s)
    code, fails, out = run(test_file)
    print(f"\n=== {name}")
    if not fails:
        print("   !!! NO CELL WENT RED (code", code, ") — check the neuter")
        print("\n".join(out.splitlines()[-8:]))
    for n, e in fails:
        print("   RED", n, "\n       ", e[:160])
    subprocess.run(["git", "checkout", "--"] + files, cwd=ROOT, check=True)

print("\nrestored:", subprocess.run(["git", "status", "--short"], cwd=ROOT, capture_output=True, text=True).stdout.strip() or "(clean)")
