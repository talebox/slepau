#!/usr/bin/env python3
"""What the dependency graph costs, and what it earns — one PNG.

    python3 scripts/deps_chart.py [--out .tmp/deps_chart.png] [--no-plot]

Three questions, three stacked panels, one figure, and a text summary on
stdout beside it. Every number is a re-read of a measurement another lane
already took — #261's cold `cargo --timings` report of the workspace build,
the size audit's per-crate bytes, the earn-its-keep survey — so this script
runs no cargo, triggers no build and touches no network: it reads, adds up,
and draws.

Why these three panels
----------------------
A dependency has two ledgers and both have to be on the page at once, or
the picture lies. `loc_history.py` counts what the code *is*; this chart
counts what the graph *costs* — panel 1, seconds, which is the only budget
a cold build has — and what it *earns*: panel 3, call sites, the evidence a
crate is still pulling its weight. Panel 2 sits between them because a
dependency has a second price, the bytes it leaves in the binary the owner
runs; when the build carries debug info, that price is mostly debug info,
which is the one number nobody wants to hear and the reason it is drawn
instead of footnoted.

Panel 1 — build cost (cargo unit seconds, by crate)
---------------------------------------------------
One row per crate, the sum of its units: `rustc` compile of the crate
(lib or bin), `rustc` compile of its `build.rs`, and the run of that build
script. A cargo unit is the right unit because it is what the scheduler
paid for, and `wall = max(end)` is read off the same report, not guessed;
the deps.md §1 reference (853 units, 1187.4 s, 156.3 s wall — `SANITY`) is
a check, not an assumption — an identity for #261's one run, and the §1
seconds quoted through this file are that run's too (150.5 s of C build
scripts, 344.0 s of path crates): on this box a same-graph repeat spans
×1.2–1.4 in unit seconds and ×1.13–1.22 in wall, so they are not a cost
to compare another run against (AGENTS.md's build-noise band, measured
2026-09-25 at `ad663e4d`). The workspace's own crates sit at the top,
green; dependencies below the rule, blue; the crates whose build script is
really a C/cmake/asm build (`C_BUILD_SCRIPTS`, deps.md §1) are shaded
amber, because their seconds have nothing to do with Rust. The band and
the critical-path sentence come from the report's own `start`/`end`
columns: the longest same-crate run of units that touch end → start
(`build.rs → the C build → lib`, or `lib → bin`) is drawn as a band whose
width is its span and named with its share of the wall. Which of the
deps.md §2 cuts the picture holds is read off the unit list too — a crate
present means that measurement pre-dates the cut, absent means it
post-dates it — so the same script renders the pre-#260 report and the
after-cuts one without either claiming the other's state. `--note TEXT`
labels a run by hand.

Panel 2 — bytes in the final binary, by crate
---------------------------------------------
The other price. Primary source `size.tsv` — the size audit's rows are
(binary × crate): `kind=total` rows measure a whole binary by section class
(code / `.debug_*` / other), the crate rows carry code plus data symbols but
no `.debug_*`, because a symbol sum cannot see a section. So the panel draws
one binary's crates — the node the owner runs, `target/debug/talebox`,
unless `--bin` names another — and, under them, that same binary whole in
each shape the audit measured (`as built` with its own debug info,
`strip=debuginfo`, `strip=symbols`): 356 MB → 198 MB → 119 MB is the
shipped-shape story a per-crate stack can never tell. (The dev profile has
since gone `debug = 0` + `strip = "debuginfo"`, 2026-09-25: a fresh
`as built` carries no DWARF.) A simpler table of crate × scope
(`debug`/`release`) still works: the two scopes become the panel's two
series, the second hatched.

When `size.tsv` is missing the panel falls back to `nm` over the same
binary, attributing each symbol's size to the first path segment of its
demangled name (the method published in the sibling audit's `nmat.py`),
folding the C library prefixes (`aws_lc_*`, `ring_core_*`, `LZ4_*`,
`ZSTD_*`, `WebP*`/`VP8*`) onto named rows (the nm result is cached under
`.tmp/deps_chart/nmat-<binary>.json`, keyed on path + size + mtime, and the
caption says when the cache was used). Either way the panel says what it
cannot see: the bars are code and data symbols only, so `.debug_*` is
drawn as its own strip rather than silently dropped — ~158 MB of it in the
audit's as-built shape, next to none under the current dev profile. A
chart that drew only the bars would be a lie of omission.
There is no `target/release` for the focus binary, so the caption names
that gap and reports the scratch-dir release shapes the audit did measure.

Panel 3 — what it adds (the counterweight)
------------------------------------------
Call sites per dependency — how many places in the tree name it — coloured
by the earn-its-keep verdict, with the deps.md §2 saving a quoted cut would
buy annotated on every row that carries one. The survey is one row per
(crate × feature set), so the panel folds it to one row per crate: its
most-cutting verdict and its largest quote, at the call-site count of its
best-documented feature set. Cut candidates come first, then the rule and
the crates that keep — the actionable rows must not be buried under the
most-used ones. Where the survey is missing, the fallback is the cheapest
honest proxy available with no cargo and no build: the number of
`[[package]]` blocks in `Cargo.lock` that list the crate in
`dependencies` — declared-by fan-in, pure parse. It is a proxy and the
panel says `fallback` on its face; it cannot know whether a dependency
earns its keep, only that the graph reaches for it.

Degradation, and why gaps are drawn
-----------------------------------
A panel never disappears into a blank rectangle: each either draws data and
names its source file and the columns it used, or draws a centred
"no data — <reason>" note. `--deps /nonexistent` is a supported invocation,
not a crash: panel 2 falls to the nm interim and panel 3 to `Cargo.lock`.
The stdout summary names every gap in the same words the figure uses, so a
run that could not find a file is still a report. `--timings FILE` too:
a missing report is stated, with the paths that were looked at.

Reading it again
----------------
The inputs are other lanes' artefacts, so they may land after this script
was written; every run re-reads the search list rather than caching a
choice. `size.tsv` and `earn-its-keep.tsv` are searched under `.tmp/audit`
(and the newest `.mush/wt/*/.tmp/audit` when the repo is a worktree), the
timings report under `.tmp/raw/b1.tsv`, then #261's worktree, then
`.tmp/deps_chart/`, then the raw cargo-timing HTML's `UNIT_DATA` array.

Flags: --repo ROOT (default: the repo of the cwd), --out PATH (default
.tmp/deps_chart.png, relative to the repo root), --dpi N (default 150),
--no-plot (summary only), --quiet (no progress lines), --timings FILE,
--deps DIR, --size FILE, --keep FILE (each overrides its search exactly),
--bin PATH (default target/debug/talebox, this worktree first, then the
main checkout; also picks which binary's crates panel 2 draws when
`size.tsv` covers several), --note TEXT (a label for this run, echoed in
the summary and the caption), --top N (default 40: max rows in panel 1).
"""
import argparse, csv, datetime as dt, glob, json, os, re, shutil, subprocess, sys, textwrap, time
from collections import defaultdict

# ---------------------------------------------------------------- crates

# The 18 workspace members, as cargo reports them in the timings report.
CRATES = [
    "auth", "chunk", "client", "common", "dacru", "kurji", "lanli", "lasna",
    "notci", "pool", "progra", "samn", "smuni", "talebox", "tavla", "tcima",
    "vreji", "zarci",
]
# samn-common is a submodule, not a workspace member, but it is our path
# source and its 5 crates are ours too: the 23 names below summed 344.0 s,
# the split deps.md §1 quotes (verified against cargo metadata).
SAMN_COMMON = ["samn-common", "cc1101", "nrf24", "bity", "errors"]
PATH_CRATES = frozenset(CRATES + SAMN_COMMON)
# Git dependencies (deps.md §1): 13.4 s together. Everything else is registry.
GIT_DEPS = frozenset(["sonnerie", "proquint", "searxng-rs", "postcard",
                      "lines_from_request", "escape_string"])
# deps.md §1: the six crates whose build script is a C/cmake/asm build —
# 150.5 s of unit time, 141.9 s of it their own run phase (build.rs compile
# included in the per-crate totals; every build-script run in the report
# sums to 145.8 s across all 79 scripts, the number deps.md §1 quotes).
C_BUILD_SCRIPTS = frozenset([
    "aws-lc-sys", "lz4-sys", "libwebp-sys", "zstd-sys", "ring", "openssl-sys",
])
# The cuts the timing data can testify to, as (label, crates). A crate in the
# unit list says that measurement predates the cut, absent says it postdates
# it — and only when the crates are there does the prose name their seconds.
CUT_GROUPS = [
    ("#260 aws-lc-rs", ("aws-lc-sys", "aws-lc-rs")),
    ("#267 avif + exr", ("ravif", "rav1e", "exr")),
    ("#268 searxng", ("searxng-rs",)),
]
# The earn-its-keep survey names tavla's git dependency `searxng`; the unit
# list names the package. Used only to match a survey row to a unit-list crate.
SURVEY_ALIAS = {"searxng": "searxng-rs"}
# Same-crate units that touch end → start this closely are one build run
# (build.rs → the C build → lib → bin); 50 ms is above cargo's scheduling
# jitter and far below any unit worth calling a chain step.
CHAIN_EPS = 0.05
# #261's report, the numbers every parse is checked against (deps.md §1) —
# an identity, not a cost: see the noise band in the module docstring.
SANITY = {"units": 853, "unit_s": 1187.4, "wall": 156.3}

# ---------------------------------------------------------------- style

BLUE, GREEN, AMBER, GREY = "#2b6cb0", "#2f855a", "#c88a1e", "#cbd5e0"
LIGHT_AMBER, SLATE = "#e8c877", "#a0aec0"
TEXT, MUTED, GRID, EDGE = "#4a5568", "#718096", "#e2e8f0", "#94a3b8"
WARN, BAND = "#c53030", "#eef2f7"
INK = "#1a202c"
VERDICT_C = {"keep": GREEN, "feature-gate": AMBER, "replace": BLUE,
             "drop": WARN, "other": GREY}
NM_METHOD = "nm -S --size-sort --demangle; first path segment of the demangled name" \
            " + C prefix fold (nmat.py method, wt/271)"
# The C library prefixes the sibling audit publishes: fold them onto one named
# row each so six rows carry the whole C story instead of 10k mangled keys.
C_FOLD = [
    (re.compile(r"^aws_lc_\d"), "aws-lc-sys (C)"),
    (re.compile(r"^ring_core_"), "ring (C)"),
    (re.compile(r"^LZ4"), "lz4-sys (C)"),
    (re.compile(r"^ZSTD"), "zstd-sys (C)"),
    (re.compile(r"^(WebP|VP8)"), "webp (C)"),
]
BOGUS = {
    "__executable_start", "_TLS_MODULE_BASE_", "_GLOBAL_OFFSET_TABLE_",
    "_edata", "_end", "__bss_start", "_DYNAMIC", "_init", "_fini",
    "__init_array_start", "__init_array_end", "__fini_array_start",
    "__fini_array_end", "__preinit_array_start", "__preinit_array_end",
    "_IO_stdin_used",
}
ELF_CLASSES = [
    ("debug", lambda n: n.startswith(".debug")),
    ("symtab", lambda n: n in (".symtab", ".strtab", ".dynsym", ".dynstr")),
    ("code", lambda n: n in (".text", ".init", ".fini", ".plt", ".plt.got",
                             ".plt.sec", ".tm_clone_table")),
    ("unwind", lambda n: n in (".eh_frame", ".eh_frame_hdr", ".gcc_except_table")),
    ("rodata", lambda n: n.startswith(".rodata")),
    ("data", lambda n: n.startswith(".data") or n in
     (".bss", ".got", ".got.plt", ".tdata", ".tbss", ".relro_padding",
      ".dynamic", ".init_array", ".fini_array")),
    ("reloc", lambda n: n.startswith(".rela") or n.startswith(".rel")),
]
ELF_ORDER = ["debug", "code", "symtab", "unwind", "rodata", "data", "reloc", "other"]
ELF_COLOR = {"debug": AMBER, "code": BLUE, "symtab": GREY, "unwind": "#a3b8cc",
             "rodata": "#8fb3d9", "data": "#b7d0e8", "reloc": "#7d93a8",
             "other": SLATE}

P2_CAP = 16        # crate rows in panel 2 when size.tsv supplies the data
NM_TOP = 13        # symbol-prefix rows, plus one folded remainder row
KEEP_CAP = 40      # dependency rows in panel 3 (all cuts first, then the top keeps)
CUT_CAP = 40       # every cut verdict is shown: capping them would hide a flagged crate
P3_GAP = 1.15      # blank rows between panel 3's blocks, in row heights
LOCK_TOP = 25      # dependency rows in panel 3's Cargo.lock fallback
ROW_IN = 0.15      # inches per bar row, the same in every panel


# ------------------------------------------------------------- plumbing


def sh(cmd):
    """Run a read-only tool, return stdout; RuntimeError carries stderr."""
    p = subprocess.run(cmd, capture_output=True, text=True)
    if p.returncode != 0:
        raise RuntimeError((p.stderr or "exit %d" % p.returncode).strip().splitlines()[-1])
    return p.stdout


def git(repo, *args):
    try:
        return sh(["git", "-C", repo] + list(args))
    except (RuntimeError, FileNotFoundError) as e:
        raise RuntimeError(str(e))


def git_toplevel(path):
    return git(path, "rev-parse", "--show-toplevel").strip()


def git_common_root(repo):
    """The main checkout of a worktree (where the shared target/ and .mush live)."""
    try:
        d = git(repo, "rev-parse", "--path-format=absolute", "--git-common-dir").strip()
        if os.path.basename(d) == ".git":
            return os.path.dirname(d)
        return repo
    except RuntimeError:
        try:
            d = git(repo, "rev-parse", "--git-common-dir").strip()
            d = d if os.path.isabs(d) else os.path.join(repo, d)
            return os.path.dirname(d) if os.path.basename(d) == ".git" else repo
        except RuntimeError:
            return repo


def rel_to(path, roots):
    """A path as a reader would say it: relative to the repo, else the checkout."""
    if path is None:
        return None
    for r in roots:
        r = r.rstrip("/")
        if path == r:
            return "."
        if path.startswith(r + "/"):
            return os.path.relpath(path, r)
    return path


def resolve(path, repo):
    return path if os.path.isabs(path) else os.path.join(repo, path)


def num(s):
    """A tolerant number: blanks, thousands separators, kB/MB/GB suffixes."""
    s = str(s).strip().replace(",", "").replace("_", "")
    if not s or s in ("-", "—", "n/a", "N/A"):
        return None
    m = re.match(r"^([-+]?[0-9]*\.?[0-9]+(?:[eE][-+]?\d+)?)\s*([KkMmGg]?i?[Bb]?)$", s)
    if not m:
        return None
    mult = {"": 1.0, "b": 1.0, "k": 1e3, "kb": 1e3, "kib": 1024.0,
            "m": 1e6, "mb": 1e6, "mib": 1024.0 ** 2,
            "g": 1e9, "gb": 1e9, "gib": 1024.0 ** 3}
    return float(m.group(1)) * mult.get(m.group(2).lower(), 1.0)


def read_tsv(path):
    """(header, rows) — lowercased header cells, blank rows dropped."""
    with open(path, newline="", encoding="utf-8", errors="replace") as f:
        rows = [r for r in csv.reader(f, delimiter="\t")]
    rows = [r for r in rows if any(c.strip() for c in r)]
    if not rows:
        raise ValueError("empty file")
    head = [c.strip().lower().replace(" ", "_") for c in rows[0]]
    return head, rows[1:]


def pick(head, names):
    for n in names:
        if n in head:
            return head.index(n)
    return None


def fmt_s(v):
    if v >= 100:
        return "%.0f s" % v
    if v >= 10:
        return "%.1f s" % v
    if v >= 0.95:
        return "%.1f s" % v
    return "%.2f s" % v


def fmt_b(v):
    """Decimal units, like the audit's own numbers: 356,334,996 B is 356.3 MB."""
    if v >= 1e9:
        return "%.2f GB" % (v / 1e9)
    if v >= 100e6:
        return "%.0f MB" % (v / 1e6)
    if v >= 1e6:
        return "%.1f MB" % (v / 1e6)
    if v >= 1e4:
        return "%.0f kB" % (v / 1e3)
    return "%.0f B" % v


def fmt_n(v):
    if v >= 10000:
        return "%.0fk" % (v / 1000.0)
    if v >= 1000:
        return "%.1fk" % (v / 1000.0)
    if v >= 10 or v == int(v):
        return "%d" % round(v)
    return "%.1f" % v


# --------------------------------------------------------- panel 1: timings


def _timings_search(args, repo, common):
    if args.timings:
        return [resolve(args.timings, repo)], True
    rel = [".tmp/raw/b1.tsv", ".mush/wt/261/.tmp/raw/b1.tsv",
           ".mush/wt/261/.tmp/b1.tsv", ".tmp/deps_chart/b1.tsv"]
    roots = [repo] if repo == common else [repo, common]
    return [os.path.join(r, p) for r in roots for p in rel], False


def _html_dirs(repo, common):
    roots = [repo] if repo == common else [repo, common]
    rel = [".tmp/raw", ".mush/wt/261/.tmp/raw"]
    seen = []
    for r in roots:
        for p in rel:
            d = os.path.join(r, p)
            if d not in seen:
                seen.append(d)
    return seen


def scan_json_array(text, start):
    """The balanced [ ... ] at `start`, string-aware (JSON inside HTML)."""
    depth, i, instr, esc = 0, start, False, False
    while i < len(text):
        c = text[i]
        if instr:
            if esc:
                esc = False
            elif c == "\\":
                esc = True
            elif c == '"':
                instr = False
        elif c == '"':
            instr = True
        elif c in "[{":
            depth += 1
        elif c in "]}":
            depth -= 1
            if depth == 0:
                return text[start:i + 1]
        i += 1
    return None


def units_from_html(path):
    """Every UNIT_DATA array in a cargo-timing HTML page, earliest first."""
    text = open(path, encoding="utf-8", errors="replace").read()
    out = []
    for m in re.finditer(r"UNIT_DATA\s*=\s*\[", text):
        start = text.index("[", m.end() - 1)
        chunk = scan_json_array(text, start)
        if not chunk:
            continue
        try:
            arr = json.loads(chunk)
        except ValueError:
            continue
        if arr and isinstance(arr, list) and isinstance(arr[0], dict) and "duration" in arr[0]:
            out.append(arr)
    return out


def normalize_units(arr):
    units = []
    for u in arr:
        d = num(u.get("duration"))
        if d is None or not str(u.get("name", "")).strip():
            continue
        s = num(u.get("start")) or 0.0
        e = num(u.get("end"))
        if e is None:
            e = s + d                      # cargo's own HTML omits `end`
        units.append({"name": str(u["name"]).strip(), "mode": str(u.get("mode", "")).strip(),
                      "target": str(u.get("target", "")).strip(),
                      "start": s, "duration": d, "end": e})
    return units


def read_timings_tsv(path):
    head, body = read_tsv(path)
    i_name = pick(head, ("name", "crate", "package"))
    i_dur = pick(head, ("duration", "duration_s", "seconds", "secs", "time_s", "total_s"))
    i_mode = pick(head, ("mode", "kind", "unit_mode"))
    i_tgt = pick(head, ("target", "unit_target"))
    i_start = pick(head, ("start", "start_s", "begin"))
    i_end = pick(head, ("end", "end_s", "finish"))
    if i_name is None or i_dur is None:
        return None, None, "no name/duration column (header: %s)" % ", ".join(head[:8])
    units, skipped = [], 0
    for r in body:
        if max(i_name, i_dur) >= len(r):
            skipped += 1
            continue
        d = num(r[i_dur])
        if d is None:
            skipped += 1
            continue
        s = num(r[i_start]) if i_start is not None and i_start < len(r) else None
        e = num(r[i_end]) if i_end is not None and i_end < len(r) else None
        s = s if s is not None else 0.0
        units.append({"name": r[i_name].strip(),
                      "mode": r[i_mode].strip() if i_mode is not None and i_mode < len(r) else "",
                      "target": r[i_tgt].strip() if i_tgt is not None and i_tgt < len(r) else "",
                      "start": s, "duration": d, "end": e if e is not None else s + d})
    cols = "duration" + ("" if i_name is None else ", name") + ", " \
        + ", ".join(n for n, i in (("mode", i_mode), ("target", i_tgt),
                                   ("start", i_start), ("end", i_end)) if i is not None)
    note = None
    if i_mode is None or i_tgt is None:
        note = "no mode/target columns — build-script phases not split"
    if i_start is None or i_end is None:
        note = ((note + "; ") if note else "") + "no start/end columns — wall is the sum of unit times"
    return units, (cols, skipped, note), None


def phases_of(units):
    """name -> [rustc, build.rs compile, build-script run, other] seconds.

    Three unit kinds in a cargo timings report, and the 17 workspace bins are
    `mode=todo` with a `x "bin"` target, so they are rustc work too — a
    classifier that only knew `target == ''` would pile ~72 s of our own bins
    into an "other" segment.
    """
    per = defaultdict(lambda: [0.0, 0.0, 0.0, 0.0])
    for u in units:
        t = u["target"]
        if u["mode"] == "todo" and t == "build-script":
            per[u["name"]][1] += u["duration"]
        elif u["mode"] == "run-custom-build":
            per[u["name"]][2] += u["duration"]
        elif u["mode"] == "todo" and (t == "" or t.endswith('"bin"')):
            per[u["name"]][0] += u["duration"]
        else:
            per[u["name"]][3] += u["duration"]
    return per


def unit_step(u):
    """A unit as one step of its crate's build: `build.rs`, `C build`, `lib`, `<bin>`."""
    if u["mode"] == "run-custom-build":
        return "C build"
    if u["mode"] == "todo" and u["target"] == "build-script":
        return "build.rs"
    m = re.search(r'"([^"]+)"', u["target"])
    if m:
        return m.group(1)
    return "lib" if u["mode"] == "todo" else (u["mode"] or "unit")


def schedule_chain(units, eps=CHAIN_EPS):
    """The longest same-crate run of units that touch end → start.

    A b1.tsv carries no dependency edges — cargo's `unblocked_units` live in
    the timing HTML and are flattened away — so the chain cannot be recomputed
    from the DAG. What `start`/`end`/`duration` do testify to is adjacency: a
    unit of a crate beginning within `eps` of the previous unit of the same
    crate is that crate's next build step. The longest such run is a span read
    from the columns, not the quoted 67.1 s of deps.md §1 (that chain also
    counts the fs_extra step feeding aws-lc-sys, which is not its unit).
    """
    by = defaultdict(list)
    for u in units:
        by[u["name"]].append(u)
    best = None
    for name, us in by.items():
        us.sort(key=lambda u: (u["start"], u["end"]))
        run, runs = [us[0]], []
        for u in us[1:]:
            if u["start"] - run[-1]["end"] <= eps:
                run.append(u)
            else:
                runs.append(run)
                run = [u]
        runs.append(run)
        for r in runs:
            span = r[-1]["end"] - r[0]["start"]
            if best is None or span > best["span"]:
                best = {"name": name, "start": r[0]["start"], "end": r[-1]["end"],
                        "span": span, "steps": [unit_step(x) for x in r]}
    return best


def cut_state(per):
    """What the unit list itself says about the deps.md §2 cuts: per group, the
    crates present with their summed seconds, and the ones absent."""
    out = []
    for label, crates in CUT_GROUPS:
        have = sorted(((c, sum(per[c])) for c in crates if c in per), key=lambda kv: -kv[1])
        out.append({"label": label, "have": have,
                    "absent": [c for c in crates if c not in per]})
    return out


def cuts_note(p1):
    """One line: which of the cuts this unit list contains, in its own numbers."""
    if p1["kind"] != "timings":
        return p1["gap"]
    parts = []
    for g in p1["cuts"]:
        if not g["have"]:
            parts.append("%s — absent from this unit list" % g["label"])
            continue
        txt = "%s — in this unit list: %s" % (
            g["label"], ", ".join("%s %.1f s" % (c, s) for c, s in g["have"]))
        c = p1.get("chain")
        if c and c["name"] == g["have"][0][0] and p1["wall"]:
            txt += " — its %s run is %.0f %% of the wall" % (fmt_s(c["span"]),
                                                              100.0 * c["span"] / p1["wall"])
        parts.append(txt)
    return "; ".join(parts)


def p1_line(p1):
    """The figure header's panel-1 clause: the provenance the data verifies, then
    the #260 state read off the unit list."""
    if p1["kind"] != "timings":
        return "panel 1: no cargo --timings report"
    g = p1["cuts"][0]
    if g["have"]:
        name, sec = g["have"][0]
        state = "%s still in (%s ≈ %.0f %% of the wall)" % (
            name, fmt_s(sec), 100.0 * sec / p1["wall"] if p1["wall"] else 0.0)
    else:
        state = "%s absent from the unit list" % "/".join(g["absent"])
    if p1.get("sanity"):
        return "panel 1 = #261's report (6c17ae69), pre-#260 — " + state
    return "panel 1: %d units, %s wall — %s" % (p1["n"], fmt_s(p1["wall"]), state)


def stale_survey_cuts(p1, p3):
    """Survey rows carrying a cut verdict for a crate panel 1's units no longer have."""
    if p1["kind"] != "timings" or p3["kind"] != "keep":
        return []
    gone = {c for g in p1["cuts"] for c in g["absent"]}
    out = []
    for r in p3["rows"]:
        if not r.get("cut"):
            continue
        crate = SURVEY_ALIAS.get(r["dep"], r["dep"])
        if crate in gone:
            out.append((r["dep"], crate, r["verdict"], r.get("saving")))
    return out


def load_panel1(args, repo, common, quiet):
    cands, exact = _timings_search(args, repo, common)
    src, units, cols, note, skipped = None, None, None, None, 0
    for c in cands:
        if not os.path.isfile(c):
            continue
        try:
            units, meta, err = read_timings_tsv(c)
        except (OSError, ValueError) as e:
            units, meta, err = None, None, str(e)
        if units:
            src, (cols, skipped, note) = c, meta
            break
        note = err
    if units is None and not exact:
        for d in _html_dirs(repo, common):
            if not os.path.isdir(d):
                continue
            best, best_n, best_s = None, -1, 0.0
            for h in sorted(glob.glob(os.path.join(d, "*.html"))):
                for arr in units_from_html(h):
                    u = normalize_units(arr)
                    s = sum(x["duration"] for x in u)
                    sig = len(u) == SANITY["units"] and abs(s - SANITY["unit_s"]) < 0.6
                    if sig and (best is None or 0 > best_n):
                        best, best_n, best_s, src = u, len(u), s, h
                    elif best is None and len(u) > best_n:
                        best, best_n, best_s, src = u, len(u), s, h
            if best:
                units, cols = best, "UNIT_DATA (HTML)"
                note = None if (len(units) == SANITY["units"]
                                and abs(best_s - SANITY["unit_s"]) < 0.6) else \
                    "unverified UNIT_DATA signature (%d units, %.1f s)" % (len(units), best_s)
                break
    roots = [repo] if repo == common else [repo, common]
    if not units:
        tried = ", ".join(rel_to(c, roots) for c in cands)
        return {"kind": "gap", "src": None, "cols": None, "n": 0,
                "gap": "no data — cargo --timings report not found or unreadable"
                       + (" (%s)" % note if note else "") + " (looked at %s)" % tried}
    per = phases_of(units)
    tot = sum(u["duration"] for u in units)
    wall = max(u["end"] for u in units)
    wall_note = note
    if wall < max(u["start"] + u["duration"] for u in units) - 1e-6:
        wall = max(u["start"] + u["duration"] for u in units)
    split = {"path": 0.0, "git": 0.0, "reg": 0.0}
    for n, ph in per.items():
        k = "path" if n in PATH_CRATES else "git" if n in GIT_DEPS else "reg"
        split[k] += sum(ph)
    c_list = sorted(((c, sum(per[c])) for c in C_BUILD_SCRIPTS if c in per),
                    key=lambda kv: -kv[1])
    c_total = sum(v for _, v in c_list)
    c_run = sum(per[c][2] for c in C_BUILD_SCRIPTS if c in per)
    run_all = sum(ph[2] for ph in per.values())
    ours = sorted((n for n in per if n in PATH_CRATES), key=lambda n: -sum(per[n]))
    deps = sorted((n for n in per if n not in PATH_CRATES), key=lambda n: -sum(per[n]))
    top = max(1, args.top)
    shown_deps = deps[:max(0, top - len(ours))]
    rows = [(n, per[n], sum(per[n]), True) for n in ours] + \
           [(n, per[n], sum(per[n]), False) for n in shown_deps]
    chain = schedule_chain(units)
    last = max(units, key=lambda u: u["end"])
    sanity = (len(units) == SANITY["units"] and abs(tot - SANITY["unit_s"]) < 0.6
              and abs(wall - SANITY["wall"]) < 0.6)
    check = ("matches deps.md §1 / #261" if sanity
             else "differs from the deps.md §1 reference (%d units, %.1f s, wall %.1f s)"
                  % (SANITY["units"], SANITY["unit_s"], SANITY["wall"]))
    if not quiet:
        print("panel 1: %s — %d units, %.1f s unit time, %.1f s wall (%s)"
              % (rel_to(src, roots), len(units), tot, wall, check))
    return {"kind": "timings", "src": src, "cols": cols, "gap": None,
            "n": len(units), "unit_s": tot, "wall": wall, "wall_note": wall_note,
            "per": dict(per), "rows": rows, "n_ours": len(ours), "n_deps": len(deps),
            "n_deps_shown": len(shown_deps), "split": split, "c_list": c_list,
            "c_total": c_total, "c_run": c_run, "run_all": run_all,
            "chain": chain, "last": {"name": last["name"], "step": unit_step(last),
                                     "end": last["end"]},
            "cuts": cut_state(per), "sanity": sanity, "check": check,
            "skipped": skipped}


# ----------------------------------------------------------- panel 2: bytes


def _audit_candidates(args, repo, common, name):
    if args.deps:
        return [os.path.join(resolve(args.deps, repo), name)]
    cands = [os.path.join(repo, ".tmp/audit", name)]
    if common != repo:
        cands.append(os.path.join(common, ".tmp/audit", name))
    cands += sorted(glob.glob(os.path.join(common, ".mush/wt/*/.tmp/audit", name)))
    return cands


def _audit_pick(args, repo, common, name):
    """The newest existing candidate: a sibling lane's fresh TSV wins."""
    cands = _audit_candidates(args, repo, common, name)
    live = [c for c in cands if os.path.isfile(c) and os.path.getsize(c) > 0]
    if not live:
        return None, cands
    return max(live, key=os.path.getmtime), cands


def read_size_tsv(path, focus=None):
    """The size audit's table, in whichever shape it landed in.

    The audit writes rows as (binary x crate): columns `crate, kind, binary,
    code_bytes, debug_bytes, other_bytes, total_bytes, method`. `kind` marks
    whole-binary `total` rows and ours/git/registry crates; per-crate
    `debug_bytes` is empty, because a symbol sum cannot see `.debug_*` — only
    the whole-binary rows carry it, which is exactly why the panel draws that
    binary's shape variants beside the crate bars. A simpler table
    (crate x scope, scopes `debug`/`release`) still works: the two scopes then
    become the panel's two series.
    """
    head, body = read_tsv(path)
    i_crate = pick(head, ("crate", "package", "name", "crate_name"))
    i_code = pick(head, ("code", "text", "code_bytes", "text_bytes"))
    i_debug = pick(head, ("debug", "debug_bytes", "debug_info", "debuginfo"))
    i_other = pick(head, ("other", "other_bytes", "rest"))
    i_total = pick(head, ("total_bytes", "total", "bytes", "size"))
    i_series = pick(head, ("binary", "scope", "profile", "series", "build"))
    i_kind = pick(head, ("kind", "class", "category"))
    i_method = pick(head, ("method", "source", "how"))
    if i_crate is None:
        return None, None, "no crate/package/name column (header: %s)" % ", ".join(head[:8])
    if all(i is None for i in (i_code, i_debug, i_other, i_total)):
        return None, None, "no bytes column (code/debug/other/total)"
    src_rows, skipped = [], 0
    for r in body:
        g = lambda i: (r[i].strip() if i is not None and i < len(r) else "")
        if not g(i_crate):
            skipped += 1
            continue
        code, dbg, oth = (num(g(i_code)) or 0.0, num(g(i_debug)) or 0.0, num(g(i_other)) or 0.0)
        total = num(g(i_total))
        if total is None:
            total = code + dbg + oth
        elif not (code or dbg or oth):
            oth = total
        if total <= 0:
            skipped += 1
            continue
        src_rows.append({"crate": g(i_crate), "series": g(i_series) or "all",
                         "kind": g(i_kind).lower(), "code": max(0.0, code),
                         "debug": max(0.0, dbg), "other": max(0.0, oth),
                         "total": max(0.0, total), "method": g(i_method)})
    per_crate = [r for r in src_rows if r["kind"] != "total"]
    totals = [r for r in src_rows if r["kind"] == "total"]
    sets = defaultdict(set)
    for r in per_crate:
        sets[r["series"]].add(r["crate"])
    ranked_s = sorted((s for s, c in sets.items() if len(c) >= 2), key=lambda s: -len(sets[s]))
    want = os.path.basename(focus) if focus else "talebox"
    focus_series = ([s for s in ranked_s if want and want in s]
                    or [s for s in ranked_s if "talebox" in s]
                    or ranked_s or ["all"])[0]
    focus_crates = sets.get(focus_series, set())
    draw = [s for s in ranked_s if sets[s] == focus_crates and s != focus_series][:1]
    draw = [focus_series] + draw                      # same crate set = same binary, two profiles
    agg, kindof, meth = defaultdict(lambda: [0.0, 0.0, 0.0, 0.0]), {}, {}
    for r in per_crate:
        if r["series"] not in draw:
            continue
        v = agg[(r["crate"], r["series"])]
        v[0] += r["code"]
        v[1] += r["debug"]
        v[2] += r["other"]
        v[3] += r["total"]
        kindof[r["crate"]] = kindof.get(r["crate"], False) or r["kind"] in ("ours", "git")
        meth.setdefault(r["crate"], r["method"])
    crates = sorted({c for c, _s in agg},
                    key=lambda c: -max(agg[(c, s)][3] for s in draw if (c, s) in agg))
    rows = []
    for c in crates[:P2_CAP]:
        series = []
        for s in draw:
            v = agg.get((c, s))
            if v is None or v[3] <= 0:
                continue
            segs = [(v[0], "code", BLUE), (v[1], "debug info", AMBER),
                    (v[2], "data symbols" if meth.get(c, "").startswith("nm") else "other", GREY)]
            series.append((s, [x for x in segs if x[0] > 0], v[3]))
        if series:
            rows.append((c, series, kindof.get(c, False) or c in PATH_CRATES))
    ident = focus_series.split(" (")[0]
    strip = []
    for r in totals:
        if r["series"].split(" (")[0] != ident:
            continue
        var = r["series"][len(ident):].strip(" ()") or "as built"
        strip.append((var, [(r["code"], BLUE, "code"), (r["debug"], AMBER, ".debug_*"),
                            (r["other"], GREY, "other")], r["total"]))
    strip.sort(key=lambda b: (b[0] != "as built", b[0]))
    rel = sorted(((r["series"], r["total"]) for r in totals if "release" in r["series"]),
                 key=lambda kv: kv[1])
    cols = ["crate"] + [n for n, i in (("binary", i_series), ("kind", i_kind), ("code", i_code),
                                       ("debug", i_debug), ("other", i_other), ("total", i_total),
                                       ("method", i_method)) if i is not None]
    return {"kind": "size", "rows": rows, "series": draw, "cols": ", ".join(cols),
            "focus": focus_series, "strip": strip or None, "n_crates": len(sets.get(focus_series, ())),
            "shown": min(P2_CAP, len(crates)), "n_series": len(draw), "skipped": skipped,
            "release": rel, "snapshot": (strip[0][2] if strip else None)}, None, None


def find_bin(args, repo, common):
    if args.bin:
        return resolve(args.bin, repo), False
    roots = [repo] if repo == common else [repo, common]
    for r in roots:
        for p in ("target/debug/talebox",):
            q = os.path.join(r, p)
            if os.path.isfile(q):
                return q, r != repo
    return None, False


def crate_key(name):
    n = name.lstrip("<").strip()
    m = re.match(r"([A-Za-z0-9_][A-Za-z0-9_\-]*)", n)
    if not m:
        return None
    k = m.group(1)
    for rx, folded in C_FOLD:
        if rx.match(k):
            return folded
    return k


def nm_bytes(bin_path, cache_path, quiet):
    """{key: [code, data, symbols]} from nm; cached on (path, size, mtime)."""
    st = os.stat(bin_path)
    key = {"path": os.path.abspath(bin_path), "size": st.st_size,
           "mtime": int(st.st_mtime), "method": NM_METHOD}
    if os.path.isfile(cache_path):
        try:
            c = json.load(open(cache_path))
            if c.get("key") == key and c.get("method") == NM_METHOD:
                if not quiet:
                    print("panel 2: nm cache hit — %s" % cache_path)
                return ({k: list(v) for k, v in c["keys"].items()}, key, True)
        except (OSError, ValueError, KeyError):
            pass
    t0 = time.monotonic()
    out = sh(["nm", "-S", "--size-sort", "--demangle", bin_path])
    keys = defaultdict(lambda: [0, 0, 0])
    for line in out.splitlines():
        parts = line.split(None, 3)
        if len(parts) < 4:
            continue
        _addr, sz, typ, name = parts
        if typ in "aAnNu" or name in BOGUS or name.startswith("__") \
                or typ not in "TtWwRrDdBbVvGg":
            continue
        try:
            size = int(sz, 16)
        except ValueError:
            continue
        k = crate_key(name) or "unattributed symbols"
        keys[k][0 if typ in "TtWw" else 1] += size
        keys[k][2] += 1
    if not quiet:
        print("panel 2: nm over %s — %d keys in %.1fs" % (bin_path, len(keys), time.monotonic() - t0))
    try:
        os.makedirs(os.path.dirname(cache_path) or ".", exist_ok=True)
        json.dump({"key": key, "method": NM_METHOD, "keys": dict(keys)}, open(cache_path, "w"))
    except OSError:
        pass
    return dict(keys), key, False


def elf_classes(bin_path):
    """readelf -SW section sizes folded into the classes elfsplit.py publishes."""
    out = sh(["readelf", "-SW", bin_path])
    rx = re.compile(r"^\s*\[\s*\d+\]\s+(\S+)\s+(\S+)\s+([0-9a-f]+)\s+([0-9a-f]+)\s+([0-9a-f]+)")
    agg, total = defaultdict(int), 0
    for line in out.splitlines():
        m = rx.match(line)
        if not m:
            continue
        name, _typ, _addr, _off, size = m.groups()
        size = int(size, 16)
        total += size
        k = next((k for k, f in ELF_CLASSES if f(name)), "other")
        agg[k] += size
    return {"classes": dict(agg), "sections": total, "file": os.path.getsize(bin_path)}


def load_panel2(args, repo, common, quiet):
    roots = [repo] if repo == common else [repo, common]
    size_path, cands = (resolve(args.size, repo), [resolve(args.size, repo)]) \
        if args.size else _audit_pick(args, repo, common, "size.tsv")
    if size_path and os.path.isfile(size_path):
        try:
            data, _, err = read_size_tsv(size_path, focus=(args.bin or "target/debug/talebox"))
        except (OSError, ValueError) as e:
            data, err = None, str(e)
        if data and data["rows"]:
            data.update({"src": rel_to(size_path, roots), "gap": None,
                         "mtime": os.path.getmtime(size_path)})
            now = None
            if data["focus"].startswith("target/"):
                for r in roots:
                    p = os.path.join(r, data["focus"])
                    if os.path.isfile(p):
                        st = os.stat(p)
                        if data["snapshot"] and abs(st.st_size - data["snapshot"]) > 1024:
                            now = "%s @ %s" % (fmt_b(st.st_size), time.strftime(
                                "%Y-%m-%d %H:%M", time.localtime(st.st_mtime)))
                        break
            data["now"] = now
            if not quiet:
                print("panel 2: %s — focus %s, %d crates, series %s, columns %s"
                      % (data["src"], data["focus"], data["n_crates"], "/".join(data["series"]),
                         data["cols"]))
            return data
        if not quiet:
            print("panel 2: %s unusable (%s)" % (size_path, err or "no rows"))
    bin_path, foreign = find_bin(args, repo, common)
    if bin_path:
        cache = os.path.join(repo, ".tmp/deps_chart",
                             "nmat-%s.json" % os.path.basename(bin_path))
        try:
            keys, key, cached = nm_bytes(bin_path, cache, quiet)
            elf = None
            if shutil.which("readelf"):
                try:
                    elf = elf_classes(bin_path)
                except (RuntimeError, OSError):
                    elf = None
            ranked = sorted(keys.items(), key=lambda kv: -(kv[1][0] + kv[1][1]))
            ranked = [(k, v) for k, v in ranked if v[0] + v[1] > 0]
            shown = ranked[:NM_TOP]
            keep = set(k for k, _v in shown)
            rest = [k for k, _v in ranked if k not in keep]
            rows = [(k, [("", [s for s in ((v[0], "code symbols (T/t/W/w)", BLUE),
                                           (v[1], "data symbols (R/r/D/d/B/b/V/v/G/g)", GREEN))
                                  if s[0] > 0], v[0] + v[1])], k in PATH_CRATES)
                    for k, v in shown]
            if rest:
                code = sum(keys[k][0] for k in rest)
                data = sum(keys[k][1] for k in rest)
                rows.append(("all other keys — long tail (%d)" % len(rest),
                             [("", [s for s in ((code, "code symbols (T/t/W/w)", BLUE),
                                                (data, "data symbols (R/r/D/d/B/b/V/v/G/g)", GREEN))
                                    if s[0] > 0], code + data)], False))
            ours = sum(v[0] + v[1] for k, v in keys.items() if k in PATH_CRATES)
            sym_total = sum(v[0] + v[1] for v in keys.values())
            top = ranked[0][0] if ranked else "-"
            stamp = "%s @ %s" % (fmt_b(key["size"]),
                                 time.strftime("%Y-%m-%d %H:%M", time.localtime(key["mtime"])))
            return {"kind": "nm", "src": bin_path, "gap": None, "rows": rows, "elf": elf,
                    "cols": "nm -S --size-sort --demangle — symbol bytes by name prefix",
                    "series": [""], "n_crates": len(keys), "shown": len(rows),
                    "n_series": 1, "cache": cached, "sym_total": sym_total, "ours": ours,
                    "top_key": top, "key": key, "foreign": foreign, "stamp": stamp,
                    "sym_note": ("cached nm measurement — %s (keyed on the binary's path, size "
                                  "and mtime)" % rel_to(cache, roots)) if cached else
                                 "measured this run"}
        except (RuntimeError, OSError) as e:
            nm_err = str(e)
    else:
        nm_err = "no target/debug/talebox (looked at %s)" % ", ".join(
            rel_to(os.path.join(r, "target/debug/talebox"), roots) for r in roots)
    if bin_path and shutil.which("readelf"):
        try:
            st = os.stat(bin_path)
            elf = elf_classes(bin_path)
            return {"kind": "elf", "src": bin_path, "gap": None, "rows": [], "elf": elf,
                    "cols": "readelf -SW (whole-binary section classes only)",
                    "series": [""], "n_crates": 0, "shown": 0, "n_series": 1,
                    "cache": False, "sym_total": 0, "ours": 0, "top_key": "-",
                    "foreign": foreign, "stamp": "%s @ %s" % (
                        fmt_b(st.st_size),
                        time.strftime("%Y-%m-%d %H:%M", time.localtime(st.st_mtime))),
                    "sym_note": "nm unavailable: %s" % nm_err}
        except (RuntimeError, OSError) as e:
            nm_err = "%s; readelf: %s" % (nm_err, e)
    tried = ", ".join(rel_to(c, roots) for c in cands[:6])
    return {"kind": "gap", "src": None, "gap":
            "no data — size.tsv absent or unusable (looked at %s) and no per-crate bytes "
            "readable (%s)" % (tried, nm_err), "rows": [], "elf": None, "cols": None,
            "series": [], "n_crates": 0, "shown": 0, "n_series": 0, "cache": False,
            "sym_total": 0, "ours": 0, "top_key": "-", "foreign": False, "sym_note": None}


# -------------------------------------------------------- panel 3: the keep


def norm_verdict(v):
    v = (v or "").strip().lower().replace("_", "-").replace(" ", "-")
    if not v:
        return "other"
    if "keep" in v:
        return "keep"
    if "gate" in v or "defer" in v or "opt-in" in v:
        return "feature-gate"
    if "replace" in v or "swap" in v:
        return "replace"
    if "drop" in v or "remove" in v or "cut" in v:
        return "drop"
    return "other"


VERDICT_RANK = {"drop": 0, "replace": 1, "feature-gate": 2, "other": 3, "keep": 4}


def call_count(s):
    """Call sites in whatever shape the survey wrote them.

    Three shapes in the wild: a plain count; an `Nf/Mh` header followed by the
    paths (take the hits); or a list of `file:line` references (count them).
    A crate's row is the max over its feature rows — the same call site is
    listed again under each feature set, so summing would multiply it.
    """
    s = str(s or "").strip()
    if not s:
        return None
    m = re.match(r"(\d+)\s*f\s*/\s*(\d+)\s*h\b", s)
    if m:
        return float(m.group(2))
    if re.fullmatch(r"[0-9]+(?:\.[0-9]+)?", s):
        return float(s)
    n = sum(len([p for p in part.split(",") if p.strip()]) for part in s.split(";"))
    return float(n) if n else None


def read_keep_tsv(path):
    head, body = read_tsv(path)
    i_dep = pick(head, ("dep", "crate", "package", "name", "dependency"))
    i_calls = pick(head, ("call_sites", "callsites", "calls", "sites", "files",
                          "word_hits", "path_uses", "uses", "hits"))
    i_verd = pick(head, ("verdict", "decision", "status", "class"))
    i_save = pick(head, ("saving_s", "saving", "seconds", "save_s", "saving_seconds"))
    i_decl = pick(head, ("declared_by", "parents", "users", "dependents", "declaredby"))
    if i_dep is None:
        return None, None, "no dep/crate/package/name column (header: %s)" % ", ".join(head[:8])
    if i_calls is None and i_save is None:
        return None, None, "no call-sites or saving_s column"
    by_dep, skipped, n_rows = {}, 0, 0
    for r in body:
        if i_dep >= len(r) or not r[i_dep].strip():
            skipped += 1
            continue
        g = lambda i: (r[i].strip() if i is not None and i < len(r) else "")
        calls = call_count(g(i_calls))
        save = num(g(i_save))
        decl = num(g(i_decl))
        if calls is None and not save:
            skipped += 1
            continue
        n_rows += 1
        dep = r[i_dep].strip()
        e = by_dep.setdefault(dep, {"dep": dep, "x": 0.0, "verdict": None,
                                    "saving": None, "declared": None, "rows": 0,
                                    "ours": dep in PATH_CRATES})
        e["rows"] += 1
        e["x"] = max(e["x"], calls if calls else abs(save))
        v = norm_verdict(g(i_verd))
        if e["verdict"] is None or VERDICT_RANK[v] < VERDICT_RANK[e["verdict"]]:
            e["verdict"] = v
        if save:
            e["saving"] = max(e["saving"] or 0.0, abs(save))
        if decl:
            e["declared"] = max(e["declared"] or 0.0, decl)
    entries = list(by_dep.values())
    cutv = ("drop", "replace", "feature-gate")
    for e in entries:
        e["cut"] = e["verdict"] in cutv
        # A 0 s cut verdict is a real recommendation with no measured saving:
        # a dead (test-only) declaration, or a subtree another line already
        # pins (earn-its-keep.md §0). It gets its own faded block and says
        # `0 s` on the row, so a `drop` folded up from lasna's test-only
        # serde_json cannot read as "drop serde_json".
        e["zero"] = e["cut"] and not e["saving"]
    cuts = sorted((e for e in entries if e["cut"]),
                  key=lambda e: (-(e["saving"] or 0.0), -e["x"]))[:CUT_CAP]
    keeps = sorted((e for e in entries if not e["cut"]), key=lambda e: -e["x"])
    paid = [e for e in cuts if not e["zero"]]
    free = [e for e in cuts if e["zero"]]
    rows = paid + free + keeps[:max(0, KEEP_CAP - len(cuts))]
    for i, e in enumerate(rows):
        e["block"] = 0 if i < len(paid) else (1 if i < len(paid) + len(free) else 2)
    cols = ["dep"] + [n for n, i in (("call_sites", i_calls), ("verdict", i_verd),
                                     ("saving_s", i_save), ("declared_by", i_decl)) if i is not None]
    n_cut = sum(1 for e in entries if e["cut"])
    return {"kind": "keep", "rows": rows, "n_total": len(entries),
            "n_rows": n_rows, "n_cut": n_cut, "n_cut_shown": len(cuts),
            "n_paid": len(paid), "n_free": len(free),
            "xlabel": "call sites" if i_calls is not None else "saving_s (no call-sites column)",
            "cols": ", ".join(cols), "skipped": skipped}, None, None


def read_lock_declared(path):
    """{crate: how many [[package]] blocks list it in dependencies} — pure parse."""
    pkgs = None
    try:
        import tomllib
        with open(path, "rb") as f:
            pkgs = tomllib.load(f).get("package", [])
    except (ImportError, OSError, ValueError, AttributeError, TypeError):
        pkgs = None
    if pkgs is None:
        text = open(path, encoding="utf-8", errors="replace").read()
        pkgs = []
        for block in re.split(r"^\[\[package\]\]\s*$", text, flags=re.M)[1:]:
            deps = re.search(r"^dependencies\s*=\s*\[(.*?)\]", block, flags=re.S | re.M)
            pkgs.append({"dependencies": re.findall(r'"([^"]+)"', deps.group(1)) if deps else []})
    cnt = defaultdict(int)
    for p in pkgs:
        for dep in p.get("dependencies", []) or []:
            cnt[str(dep).split()[0]] += 1
    rows = [{"dep": k, "x": v, "verdict": None, "saving": None, "declared": v,
             "ours": k in PATH_CRATES} for k, v in
            sorted(cnt.items(), key=lambda kv: (-kv[1], kv[0]))[:LOCK_TOP]]
    return {"kind": "lock", "rows": rows, "n_total": len(cnt), "n_pkgs": len(pkgs),
            "xlabel": "declared-by count — Cargo.lock [[package]] blocks that list it",
            "cols": "package name, dependencies", "skipped": 0}, None, None


def load_panel3(args, repo, common, quiet):
    roots = [repo] if repo == common else [repo, common]
    path, cands = (resolve(args.keep, repo), [resolve(args.keep, repo)]) \
        if args.keep else _audit_pick(args, repo, common, "earn-its-keep.tsv")
    err = None
    if path and os.path.isfile(path):
        try:
            data, _, err = read_keep_tsv(path)
        except (OSError, ValueError) as e:
            data, err = None, str(e)
        if data and data["rows"]:
            data.update({"src": rel_to(path, roots), "gap": None})
            if not quiet:
                print("panel 3: %s — %d rows, columns %s" % (data["src"], data["n_total"], data["cols"]))
            return data
        if not quiet:
            print("panel 3: %s unusable (%s)" % (path, err or "no rows"))
    lock = None
    for r in roots:
        p = os.path.join(r, "Cargo.lock")
        if os.path.isfile(p):
            lock = p
            break
    if lock:
        try:
            data, _, _ = read_lock_declared(lock)
            data["src"] = rel_to(lock, roots)
            data["gap"] = None
            if not quiet:
                print("panel 3: fallback — %s, %d packages, top %d shown"
                      % (data["src"], data["n_pkgs"], len(data["rows"])))
            return data
        except (OSError, ValueError) as e:
            err = str(e)
    tried = ", ".join(rel_to(c, roots) for c in (cands or [])[:6])
    return {"kind": "gap", "rows": [], "gap":
            "no data — earn-its-keep.tsv absent or unusable (looked at %s) and no Cargo.lock "
            "declared-by fallback (%s) (looked at %s)"
            % (tried, err, ", ".join(rel_to(os.path.join(r, "Cargo.lock"), roots) for r in roots)),
            "n_total": 0, "cols": None, "xlabel": "", "skipped": 0, "src": None}


# ------------------------------------------------------------- collect+text


def collect(args, repo, common, quiet):
    return {"panel1": load_panel1(args, repo, common, quiet),
            "panel2": load_panel2(args, repo, common, quiet),
            "panel3": load_panel3(args, repo, common, quiet),
            "date": dt.date.today().isoformat(), "repo": repo, "common": common,
            "note": (args.note or "").strip(),
            "head": git(repo, "rev-parse", "--short=9", "HEAD").strip()}


def summary(data, out=sys.stdout):
    """Panel by panel: the source, the totals, the rows; then every gap."""
    p1, p2, p3 = data["panel1"], data["panel2"], data["panel3"]
    w = out.write
    w("talebox deps — what the graph costs and earns — %s — HEAD %s\n"
      % (data["date"], data["head"]))
    if data.get("note"):
        w("note: %s\n" % data["note"])
    w("\npanel 1 — build cost (cargo unit seconds)\n")
    if p1["kind"] == "gap":
        w("  %s\n" % p1["gap"])
    else:
        sp = p1["split"]
        w("  source: %s [%s]%s\n" % (rel_to(p1["src"], [data["repo"], data["common"]]),
                                     p1["cols"], ("  · " + p1["wall_note"]) if p1["wall_note"] else ""))
        w("  %d units · %.1f s unit time · %.1f s wall · parse %s\n"
          % (p1["n"], p1["unit_s"], p1["wall"], p1["check"]))
        w("  split: path crates %.1f s (%.1f%%) · git %.1f s (%.1f%%) · registry %.1f s (%.1f%%)\n"
          % (sp["path"], 100.0 * sp["path"] / p1["unit_s"] if p1["unit_s"] else 0.0,
             sp["git"], 100.0 * sp["git"] / p1["unit_s"] if p1["unit_s"] else 0.0,
             sp["reg"], 100.0 * sp["reg"] / p1["unit_s"] if p1["unit_s"] else 0.0))
        w("  C build scripts (C_BUILD_SCRIPTS): %.1f s (%.1f%% of unit time; their own run phase "
          "%.1f s; all build-script runs together %.1f s): %s\n"
          % (p1["c_total"], 100.0 * p1["c_total"] / p1["unit_s"] if p1["unit_s"] else 0.0,
             p1["c_run"], p1.get("run_all", 0.0),
             ", ".join("%s %.1f" % kv for kv in p1["c_list"]) or "-"))
        w("  cuts: %s\n" % cuts_note(p1))
        if p1.get("chain"):
            c = p1["chain"]
            w("  critical path (start/end columns): %s — %s — %.2f → %.2f s, %s ≈ %.0f%% of the "
              "%.1f s wall\n"
              % (c["name"], " → ".join(c["steps"]), c["start"], c["end"], fmt_s(c["span"]),
                 100.0 * c["span"] / p1["wall"] if p1["wall"] else 0.0, p1["wall"]))
            if p1.get("sanity") and "aws-lc-sys" in p1.get("per", {}):
                w("  (deps.md §1's edge-derived chain is 67.1 s — it also counts the fs_extra step "
                  "feeding aws-lc-sys, which is not one of that crate's units)\n")
        if p1.get("last"):
            w("  last unit to finish: %s %s at %.2f s\n"
              % (p1["last"]["name"], p1["last"]["step"], p1["last"]["end"]))
        w("  ours (%d, %.1f s): %s\n" % (p1["n_ours"],
          sum(r[2] for r in p1["rows"] if r[3]),
          " · ".join("%s %.1f" % (r[0], r[2]) for r in p1["rows"] if r[3]) or "-"))
        w("  dependencies (top %d of %d, %.1f s): %s\n"
          % (p1["n_deps_shown"], p1["n_deps"],
             sum(r[2] for r in p1["rows"] if not r[3]),
             " · ".join("%s %.1f" % (r[0], r[2]) for r in p1["rows"] if not r[3]) or "-"))
        if p1.get("skipped"):
            w("  %d malformed rows skipped\n" % p1["skipped"])
    w("\npanel 2 — bytes in the final binary\n")
    if p2["kind"] == "gap":
        w("  %s\n" % p2["gap"])
    else:
        src = rel_to(p2["src"], [data["repo"], data["common"]])
        w("  source: %s [%s]\n" % (src, p2["cols"]))
        if p2["kind"] == "size":
            w("  focus: %s — %d crates, top %d shown; audited columns %s\n"
              % (p2["focus"], p2["n_crates"], p2["shown"], p2["cols"]))
            multi = len(p2["series"]) > 1
            for name, ss, _ours in p2["rows"]:
                w("    %-30s %s\n" % (name, " · ".join(
                    ("%s %s" % (s, fmt_b(t))) if multi else fmt_b(t) for s, _segs, t in ss)))
            if p2.get("strip"):
                w("  whole-binary shapes: %s\n"
                  % " · ".join("%s %s" % (n, fmt_b(t)) for n, _s, t in p2["strip"]))
                dbg = next((v for _n, segs, _t in p2["strip"] for v, _c, lbl in segs
                            if lbl == ".debug_*"), 0.0)
                w("  caveat: per-crate rows carry no .debug_* — the %s of it belongs to the whole "
                  "binary only, so the crate bars are code + data/other\n" % fmt_b(dbg))
            if p2.get("now"):
                w("  the audit's snapshot is %s; %s on this box now is %s (rebuilt since)\n"
                  % (fmt_b(p2["snapshot"]), p2["focus"], p2["now"]))
            for s, t in p2.get("release") or []:
                w("  release: %s %s\n"
                  % (s.split(":", 1)[1] if ":" in s else s, fmt_b(t)))
            if not p2.get("release"):
                w("  release: no data (no target/release, no out/ on this box)\n")
        elif p2["kind"] == "nm":
            w("  interim: %s%s\n" % (p2["sym_note"], " [cache]" if p2["cache"] else ""))
            w("  binary %s (%s) · attributed symbol bytes %s · ours %s (%.1f%%)\n"
              % (rel_to(p2["src"], [data["repo"], data["common"]]), p2.get("stamp", "?"),
                 fmt_b(p2["sym_total"]), fmt_b(p2["ours"]),
                 100.0 * p2["ours"] / p2["sym_total"] if p2["sym_total"] else 0.0))
            for name, ss, _ours in p2["rows"]:
                w("    %-42s %s\n" % (name[:42], " · ".join(
                    "%s %s" % (s or "-", fmt_b(t)) for s, _segs, t in ss)))
            elf = p2.get("elf")
            if elf:
                tot = sum(elf["classes"].values()) or 1
                w("  whole binary (readelf -SW): file %s, sections %s — %s\n"
                  % (fmt_b(elf["file"]), fmt_b(elf["sections"]),
                     " · ".join("%s %s (%.0f%%)" % (k, fmt_b(elf["classes"].get(k, 0)),
                                                    100.0 * elf["classes"].get(k, 0) / tot)
                                for k in ELF_ORDER if elf["classes"].get(k, 0) > 0)))
                w("  caveat: nm attributes code+data symbols only — the %.1f MB of .debug_* is "
                  "not attributable per crate\n" % (elf["classes"].get("debug", 0) / 1e6))
        else:
            elf = p2.get("elf") or {}
            w("  no per-crate data (%s); whole-binary classes only\n" % p2.get("sym_note"))
    w("\npanel 3 — what it adds\n")
    if p3["kind"] == "gap":
        w("  %s\n" % p3["gap"])
    else:
        w("  source: %s [%s]%s\n" % (rel_to(p3["src"], [data["repo"], data["common"]]),
                                     p3["cols"],
                                     "  · FALLBACK: %s" % p3["xlabel"] if p3["kind"] == "lock" else ""))
        if p3["kind"] == "lock":
            w("  %d dependencies fan in on this lock (top %d shown)\n" % (p3["n_total"], len(p3["rows"])))
        else:
            w("  %d crates over %d survey rows — %d carry a cut verdict (drop/replace/feature-gate: "
              "%d with a measured saving, %d at 0 s); one row per crate, %d shown\n"
              % (p3["n_total"], p3.get("n_rows", 0), p3.get("n_cut", 0), p3.get("n_paid", 0),
                 p3.get("n_free", 0), len(p3["rows"])))
            for dep, crate, verdict, saving in stale_survey_cuts(p1, p3):
                w("  note: the survey predates panel 1's unit list — %s (%s%s) is drawn as the "
                  "survey measured it, but %s is absent from the units\n"
                  % (dep, verdict, ", %s" % fmt_s(abs(saving)) if saving else "", crate))
        for r in p3["rows"]:
            extra = "" if p3["kind"] == "lock" else ("  declared-by %d" % r["declared"]
                                                      if r["declared"] else "")
            w("    %-30s %8s %-13s%s%s%s\n" % (r["dep"][:30], fmt_n(r["x"]),
              r["verdict"] or "", "  saving %s" % fmt_s(abs(r["saving"]))
              if r["saving"] else "", "  0 s" if r.get("zero") else "", extra))
        if p3.get("skipped"):
            w("  %d rows skipped (no call sites or saving)\n" % p3["skipped"])
    w("\n")


def caption_lines(data, args, out_path):
    """The footer: sources, totals, the cuts this unit list testifies to, the re-run command."""
    p1, p2, p3 = data["panel1"], data["panel2"], data["panel3"]
    roots = [data["repo"], data["common"]]
    L = []
    if p1["kind"] == "gap":
        L.append("panel 1 — %s" % p1["gap"])
    else:
        sp = p1["split"]
        prov = ("#261's cold `cargo build --workspace --locked` at tree 6c17ae69"
                if p1.get("sanity") else
                "a cargo --timings report; no match for the deps.md §1 reference (%d units / %.1f s "
                "/ %.1f s wall), so no tree is claimed for it"
                % (SANITY["units"], SANITY["unit_s"], SANITY["wall"]))
        L.append("panel 1 — source %s (columns %s): %s, %d units, %.1f s of unit time in %.1f s "
                 "of wall."
                 % (rel_to(p1["src"], roots), p1["cols"], prov, p1["n"], p1["unit_s"], p1["wall"]))
        L.append("          split: path crates (the 18 members + samn-common's 5) %.1f s (%.1f %%) · "
                 "git deps %.1f s (%.1f %%) · registry %.1f s (%.1f %%); C build scripts %.1f s "
                 "(%.1f %%, %.1f s of it their own run phase)."
                 % (sp["path"], 100 * sp["path"] / p1["unit_s"] if p1["unit_s"] else 0,
                    sp["git"], 100 * sp["git"] / p1["unit_s"] if p1["unit_s"] else 0,
                    sp["reg"], 100 * sp["reg"] / p1["unit_s"] if p1["unit_s"] else 0,
                    p1["c_total"], 100 * p1["c_total"] / p1["unit_s"] if p1["unit_s"] else 0,
                    p1["c_run"]))
        if p1.get("chain"):
            c = p1["chain"]
            L.append("          critical path, from the report's own start/end columns: the longest "
                     "same-crate run is %s — %s — %.2f → %.2f s, %s ≈ %.0f %% of the wall (units "
                     "starting within %.2f s of the previous unit of the same crate)."
                     % (c["name"], " → ".join(c["steps"]), c["start"], c["end"], fmt_s(c["span"]),
                        100 * c["span"] / p1["wall"] if p1["wall"] else 0, CHAIN_EPS))
            if p1.get("sanity") and "aws-lc-sys" in p1.get("per", {}):
                L.append("          deps.md §1's edge-derived chain is 67.1 s — it also counts the "
                         "fs_extra step feeding aws-lc-sys, which is not one of that crate's units.")
        if p1.get("last"):
            L.append("          the last unit to finish is %s %s at %.2f s."
                     % (p1["last"]["name"], p1["last"]["step"], p1["last"]["end"]))
        L.append("          cuts: %s." % cuts_note(p1))
        if any(g["have"] for g in p1["cuts"][1:]):
            L.append("          deps.md §2 priced the avif+exr and searxng cuts at ~50.6 s / 39 "
                     "packages and ~129.5 s / 142 packages — quotes from that report, not "
                     "measurements here.")
    if p2["kind"] == "gap":
        L.append("panel 2 — %s" % p2["gap"])
    elif p2["kind"] == "size":
        L.append("panel 2 — source %s (columns %s): the size audit's rows are (binary x crate), and "
                 "the panel draws the crates of %s — top %d of %d."
                 % (rel_to(p2["src"], roots), p2["cols"], p2["focus"], p2["shown"],
                    p2["n_crates"]))
        if p2.get("strip"):
            dbg = next((v for _n, segs, _t in p2["strip"] for v, _c, lbl in segs
                        if lbl == ".debug_*"), 0.0)
            L.append("          the same binary, whole: %s (kind=total rows). Per-crate rows carry no "
                     ".debug_* — the %s of it is a whole-binary fact — so the crate bars are code "
                     "plus data/other only."
                     % ("; ".join("%s %s" % (n, fmt_b(t)) for n, _s, t in p2["strip"]), fmt_b(dbg)))
        if p2.get("now"):
            L.append("          the audit's snapshot is %s; %s on this box is %s (rebuilt since) — the "
                     "audit's numbers are drawn as it measured them."
                     % (fmt_b(p2["snapshot"]), p2["focus"], p2["now"]))
        if p2.get("release"):
            L.append("          release: no target/release for the focus binary; the audit measured %s "
                     "in a scratch target dir."
                     % "; ".join("%s %s" % (s.split(":", 1)[1] if ":" in s else s, fmt_b(t))
                                for s, t in p2["release"][:4]))
        else:
            L.append("          release: no data (no target/release, no out/ on this box) — only the "
                     "debug shape is drawn.")
    elif p2["kind"] in ("nm", "elf"):
        elf = p2.get("elf") or {}
        tot = sum(elf.get("classes", {}).values()) or 1
        tool = "nm -S --size-sort --demangle" if p2["kind"] == "nm" else "readelf -SW"
        how = ("symbol bytes attributed by the first path segment of the demangled name "
               "(nmat.py's method), C prefixes folded (aws_lc_*/ring_core_*/LZ4_*/ZSTD_*/WebP*/VP8*)"
               if p2["kind"] == "nm" else
               "nm was unavailable, so only the whole-binary section split is drawn")
        L.append("panel 2 — interim fallback, no size.tsv: %s over %s (%s, %s) — %s."
                 % (tool, rel_to(p2["src"], roots), p2.get("stamp", "?"),
                    p2.get("sym_note", ""), how))
        if elf:
            L.append("          the whole binary, for scale (readelf -SW): file %s, sections %s — "
                     "debug %.1f %% · code %.1f %% · symtab %.1f %% · rest %.1f %%. nm attributes "
                     "code+data symbols only, so the %.1f MB of .debug_* is not attributable per "
                     "crate: the bars are %.1f MB of a %.1f MB file."
                     % (fmt_b(elf["file"]), fmt_b(elf["sections"]),
                        100 * elf["classes"].get("debug", 0) / tot,
                        100 * elf["classes"].get("code", 0) / tot,
                        100 * elf["classes"].get("symtab", 0) / tot,
                        100 * (tot - elf["classes"].get("debug", 0) - elf["classes"].get("code", 0)
                               - elf["classes"].get("symtab", 0)) / tot,
                        elf["classes"].get("debug", 0) / 1e6,
                        p2.get("sym_total", 0) / 1e6, elf["file"] / 1e6))
        L.append("          release: no data (no target/release, no out/ on this box); size.tsv absent "
                 "— a named gap this run could not fill.")
    if p3["kind"] == "gap":
        L.append("panel 3 — %s" % p3["gap"])
    elif p3["kind"] == "keep":
        L.append("panel 3 — source %s (columns %s): call sites per dependency, colour = verdict, "
                 "with the deps.md §2 saving an estimated cut would buy on every row a cut was "
                 "quoted for. One row per crate: its most-cutting verdict and largest quote over "
                 "%d survey rows (%d crates carry a cut verdict)."
                 % (rel_to(p3["src"], roots), p3["cols"], p3.get("n_rows", 0), p3.get("n_cut", 0)))
    else:
        L.append("panel 3 — fallback, no earn-its-keep.tsv: %s (columns %s) — declared-by fan-in, "
                 "how many Cargo.lock packages list the crate; a proxy for use, not a verdict."
                 % (rel_to(p3["src"], roots), p3["cols"]))
    for dep, crate, verdict, saving in stale_survey_cuts(p1, p3):
        L.append("          panel 3's survey predates panel 1's unit list: %s (%s%s) is a snapshot, "
                 "not a pending cut — %s is absent from the units."
                 % (dep, verdict, ", %s" % fmt_s(abs(saving)) if saving else "", crate))
    if data.get("note"):
        L.append("note — %s." % data["note"])
    L.append("re-run — python3 scripts/deps_chart.py   (summary only: python3 scripts/deps_chart.py "
             "--no-plot) · every input is re-read on every run: %s, %s, %s, %s."
             % (rel_to(p1["src"], roots) or "--timings missing",
                ".tmp/audit/size.tsv", ".tmp/audit/earn-its-keep.tsv", "Cargo.lock"))
    return L


# ------------------------------------------------------------- the picture


def _panel_title(ax, title, subtitle, h_in, handles=(), labels=(), ncol=4):
    """Title, source line, and legend, all above the axes, stacked in inches.

    The legend is drawn first and measured before the title is placed: a
    two-row legend is taller than a one-row one, and the gap below the panel
    above is a fixed number of inches, so guessing the height would collide.
    """
    sub = _wrap_txt(subtitle, 150)
    nsub = sub.count("\n") + 1
    top_in = 0.04

    def y(inches):
        return 1.0 + inches / h_in
    if handles:
        leg = ax.legend(handles, labels, loc="lower left", bbox_to_anchor=(0, y(0.02)),
                        ncol=ncol, frameon=False, fontsize=9, handlelength=1.5,
                        columnspacing=1.6, borderaxespad=0.0, labelspacing=0.3)
        try:
            ax.figure.canvas.draw()
            top_in = leg.get_window_extent(ax.figure.canvas.get_renderer()).height \
                / ax.figure.dpi + 0.06
        except Exception:
            top_in = 0.46
    ax.text(0, y(top_in + 0.06 + 0.145 * nsub), title, transform=ax.transAxes, fontsize=11.5,
            fontweight="bold", color=INK, va="bottom", ha="left")
    ax.text(0, y(top_in + 0.06), sub, transform=ax.transAxes, fontsize=8.8, color=MUTED,
            va="bottom", ha="left")


def _wrap_txt(s, n):
    return textwrap.fill(s, n, break_long_words=False)


def _short(s, n=27):
    return s if len(s) <= n else s[:n - 1] + "\u2026"


def _axes(fig, rect, rows_in):
    ax = fig.add_axes(rect)
    ax.set_axisbelow(True)
    ax.grid(axis="x", color=GRID, lw=0.5)
    ax.h_in = max(0.2, rect[3] * fig.get_size_inches()[1])
    return ax


def _row_labels(ax, names, sizes=None, top_pad=0.65, pos=None):
    """Row names at `pos` (default 0..n-1) — a caller may space blocks apart."""
    pos = list(pos) if pos is not None else list(range(len(names)))
    ax.set_yticks(pos)
    ax.set_yticklabels(names, fontsize=sizes or (8.8 if any(len(n) > 16 for n in names) else 9))
    ax.tick_params(axis="y", length=0)
    if not pos:                      # a gap panel draws no rows; keep it plottable
        ax.set_ylim(-0.35, -top_pad)
        ax.set_xlim(left=0)
        return
    ax.set_ylim(max(pos) + 0.35, min(pos) - top_pad)
    ax.set_xlim(left=0)


def _ticks_in_view(ax, nbins=6, edge=0.97):
    """Nice ticks strictly inside the view — matplotlib labels edge ticks that stick out."""
    from matplotlib import ticker
    lo, hi = ax.get_xlim()
    if not hi > lo:
        return
    loc = ticker.MaxNLocator(nbins=nbins, steps=[1, 2, 2.5, 5, 10])
    ax.set_xticks([t for t in loc.tick_values(lo, hi) if lo <= t <= lo + (hi - lo) * edge])


def _rect(fc, ec="none", hatch=None, lw=0.6):
    from matplotlib.patches import Rectangle
    return Rectangle((0, 0), 1, 1, fc=fc, ec=ec, hatch=hatch, lw=lw)


def render(data, out_path, dpi=150):
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as plt
    from matplotlib import ticker
    p1, p2, p3 = data["panel1"], data["panel2"], data["panel3"]
    plt.rcParams.update({
        "font.size": 10, "axes.titlesize": 11.5, "axes.labelsize": 9.5,
        "xtick.labelsize": 9, "ytick.labelsize": 9, "legend.fontsize": 10,
        "figure.dpi": dpi, "savefig.dpi": dpi, "axes.edgecolor": EDGE,
        "axes.linewidth": 0.6, "font.family": "DejaVu Sans",
    })
    W = 12.6
    TITLE_IN, GAP = 0.62, 1.25
    n1 = max(1, len(p1["rows"])) if p1["kind"] == "timings" else 1
    n2 = max(1, len(p2["rows"])) if p2["kind"] in ("size", "nm") else 1
    n3 = max(1, len(p3["rows"])) if p3["kind"] != "gap" else 1
    want_strip = (p2.get("elf") is not None and p2["kind"] in ("nm", "elf")) or \
        bool(p2["kind"] == "size" and p2.get("strip"))
    n_strip = len(p2["strip"]) if (p2["kind"] == "size" and p2.get("strip")) else 1
    STRIP_IN = 0.16 + 0.20 * n_strip
    h1 = TITLE_IN + (n1 + 2.15) * ROW_IN      # two banner rows above the bars
    h2 = TITLE_IN + (n2 + 0.30) * ROW_IN
    h3 = TITLE_IN + (n3 + (2 * P3_GAP + 1.80 if p3["kind"] == "keep"
                           and p3.get("n_cut_shown") else 0.30)) * ROW_IN
    # The gaps carry the title blocks and the axis labels of the panel above,
    # measured in inches: a legend that grows a row must not run into it.
    header_h = 1.90
    blocks = [(h1, GAP), (h2, 0.80 if want_strip else GAP)]
    if want_strip:
        blocks.append((STRIP_IN, GAP))
    blocks.append((h3, 1.05))
    cap = caption_lines(data, None, out_path)
    cap_txt = "\n".join(textwrap.fill(s, 152, subsequent_indent=" " * 10,
                                      break_long_words=False) for s in cap)
    footer_h = 0.34 + 0.1875 * (cap_txt.count("\n") + 1) + 0.10
    H = header_h + sum(h for h, _g in blocks) + sum(g for _h, g in blocks) + footer_h
    fig = plt.figure(figsize=(W, H), dpi=dpi)
    fig.patch.set_facecolor("white")
    left, right = 0.135, 0.988
    width = right - left
    top = 1.0 - header_h / H

    def place(h_in, gap_in):
        nonlocal top
        b = top - h_in / H
        rect = [left, b, width, h_in / H]
        top = b - gap_in / H
        return rect

    rects = [place(h, g) for h, g in blocks]
    r1, r2 = rects[0], rects[1]
    r3, r4 = (rects[2], rects[3]) if want_strip else (None, rects[2])

    fig.suptitle("talebox — what the dependencies cost, and what they earn", y=0.995,
                 fontsize=21, fontweight="bold", x=0.045, ha="left")
    p1line = " · ".join(x for x in ("generated %s" % data["date"], "HEAD %s" % data["head"],
                                    data.get("note") or "", p1_line(p1)) if x)
    fig.text(0.045, 1 - 0.56 / H, p1line, fontsize=11, color=TEXT, va="top", ha="left")

    # ---- panel 1 -------------------------------------------------------
    ax = _axes(fig, r1, n1)
    names = [r[0] for r in p1["rows"]] if p1["kind"] == "timings" else []
    if p1["kind"] == "timings":
        for i, (name, ph, total, ours) in enumerate(p1["rows"]):
            x = 0.0
            segs = [(ph[0], GREEN if ours else BLUE), (ph[1], LIGHT_AMBER),
                    (ph[2], AMBER if name in C_BUILD_SCRIPTS else SLATE), (ph[3], GREY)]
            for w_, col in segs:
                if w_ > 0:
                    ax.barh(i, w_, left=x, height=0.66, color=col, zorder=3)
                    x += w_
            ax.text(total + max(p1["unit_s"] * 0.006, 0.25), i, fmt_s(total), va="center",
                    ha="left", fontsize=8.2, color=TEXT, zorder=6)
        if p1["n_ours"] < len(p1["rows"]):
            sep = p1["n_ours"] - 0.5
            ax.axhline(sep, color=EDGE, lw=0.8, zorder=4)
            ax.text(0.004, sep - 0.06, "dependencies — %d crates, top %d shown"
                    % (p1["n_deps"], p1["n_deps_shown"]),
                    transform=ax.get_yaxis_transform(), fontsize=8.5, color=MUTED,
                    va="top", ha="left", zorder=6,
                    bbox=dict(fc="white", ec="none", alpha=0.85, pad=1.2))
        xmax = max((r[2] for r in p1["rows"]), default=1.0)
        ax.set_xlim(0, xmax * 1.24)
        _ticks_in_view(ax, 6)
        ax.xaxis.set_major_formatter(ticker.FuncFormatter(lambda v, p: "%g" % v))
        ax.set_xlabel("cargo unit seconds — one rustc compile, one build.rs compile, or one "
                      "build-script run", fontsize=9.3)
        if p1.get("chain"):
            c = p1["chain"]
            # The band's width is the chain's span in the axis's own units (cargo
            # unit seconds), so it fits whatever the wall clock did: the after
            # chain (80.85 → 117.03 s) could never sit inside a 0–45 s axis.
            ax.axvspan(0, c["span"], color=BAND, zorder=0)
            ax.text(0.02 * c["span"], -1.22, _wrap_txt(
                "the critical path: %s — %s — runs %.2f → %.2f s of the wall (start/end "
                "columns); the band is its %.1f s span ≈ %.0f %% of the %.1f s wall"
                % (c["name"], " → ".join(c["steps"]), c["start"], c["end"], c["span"],
                   100 * c["span"] / p1["wall"] if p1["wall"] else 0, p1["wall"]), 112),
                fontsize=8.3, color=MUTED, ha="left", va="center", zorder=6)
        _row_labels(ax, [_short(n, 22) for n in names], top_pad=2.15)
        _panel_title(
            ax, "build cost — cargo unit seconds, by crate",
            "%s · %s · %d units, %.1f s unit / %.1f s wall · parse %s"
            % (rel_to(p1["src"], [data["repo"], data["common"]]), p1["cols"], p1["n"],
               p1["unit_s"], p1["wall"], p1["check"]),
            ax.h_in,
            [_rect(GREEN), _rect(BLUE), _rect(LIGHT_AMBER), _rect(AMBER), _rect(SLATE)],
            ["rustc compile — path crates", "rustc compile — dependencies",
             "build.rs compile (rust)", "C/cmake/asm build script (C_BUILD_SCRIPTS)",
             "rust build-script run"], ncol=3)
    else:
        _row_labels(ax, [])
        ax.set_xticks([])
        ax.text(0.5, 0.5, _wrap_txt(p1["gap"], 104), transform=ax.transAxes, ha="center",
                va="center", fontsize=10.5, color=MUTED)
        _panel_title(ax, "build cost — cargo unit seconds, by crate",
                     "no source: %s" % p1["gap"], ax.h_in)

    # ---- panel 2 -------------------------------------------------------
    ax = _axes(fig, r2, n2)
    if p2["kind"] == "size":
        names = [r[0] for r in p2["rows"]]
        seg_col = {"code": BLUE, "debug info": AMBER, "other": GREY}
        multi = any(len(r[1]) > 1 for r in p2["rows"])
        bh = 0.5 if multi else 0.66
        for i, (name, series, ours) in enumerate(p2["rows"]):
            s_n = len(series)
            for k, (sname, segs, total) in enumerate(series):
                off = ((k - (s_n - 1) / 2.0) * 0.62) if s_n > 1 else 0.0
                hatch = "//" if (multi and k) else None
                x = 0.0
                for w_, lbl, col in segs:
                    if w_ > 0:
                        ax.barh(i + off, w_, left=x, height=bh, color=col, zorder=3, hatch=hatch,
                                edgecolor=EDGE if hatch else "none", lw=0.5)
                        x += w_
                ax.text(total * 1.015, i + off,
                        fmt_b(total) + ((" · " + sname) if s_n > 1 else ""),
                        va="center", ha="left", fontsize=8.2, color=TEXT, zorder=6)
        ys = [i for i, r in enumerate(p2["rows"]) if r[2]]
        if ys:                      # a dark left edge marks our crates, no extra legend row
            ax.barh(ys, [0] * len(ys), left=0, height=bh, color="none", edgecolor=INK,
                    lw=2.4, zorder=6)
        _row_labels(ax, [_short(n, 22) for n in names])
        xmax = max((s[2] for r in p2["rows"] for s in r[1]), default=1.0)
        ax.set_xlim(0, xmax * 1.28)
        _ticks_in_view(ax, 6)
        ax.xaxis.set_major_formatter(ticker.FuncFormatter(lambda v, p: fmt_b(v) if v else "0"))
        ax.set_xlabel("bytes in the binary (per crate: code + data symbols; the strip below is "
                      "the whole binary)", fontsize=9.3)
        lbls = [lbl for name, series, _ in p2["rows"] for sname, segs, t in series
                for _w, lbl, _c in segs]
        seen, h, l = set(), [], []
        for lbl in lbls:
            if lbl not in seen:
                seen.add(lbl)
                h.append(_rect(seg_col.get(lbl, GREY)))
                l.append(lbl)
        h.append(_rect("none", ec=INK, lw=2.4))
        l.append("path crates (ours) — dark left edge")
        if multi:
            h.append(_rect("white", ec=EDGE, hatch="//"))
            l.append("%s (hatched)" % (p2["series"][1] if len(p2["series"]) > 1 else "second series"))
        _panel_title(ax, "bytes in the final binary, by crate",
                     "%s · %s · %s — %d crates, top %d shown"
                     % (rel_to(p2["src"], [data["repo"], data["common"]]), p2["cols"],
                        p2["focus"], p2["n_crates"], p2["shown"]), ax.h_in, h, l, ncol=3)
        if p2.get("strip"):
            dbg = next((v for _n, segs, _t in p2["strip"] for v, _c, lbl in segs
                        if lbl == ".debug_*"), 0.0)
            _strip(fig, r3, p2["strip"],
                   "the same binary in its shipped shapes (kind=total rows): %s — the %s of .debug_* "
                   "belongs to the whole binary, not to a crate"
                   % (" → ".join("%s %s" % (n, fmt_b(t)) for n, _s, t in p2["strip"]), fmt_b(dbg)))
    elif p2["kind"] == "nm":
        names = [r[0] for r in p2["rows"]]
        for i, (name, series, ours) in enumerate(p2["rows"]):
            x = 0.0
            sname, segs, total = series[0]
            for w_, lbl, col in segs:
                if w_ > 0:
                    ax.barh(i, w_, left=x, height=0.66, color=col, zorder=3)
                    x += w_
            ax.text(total + max(p2["sym_total"] * 0.006, 1024), i, fmt_b(total), va="center",
                    ha="left", fontsize=8.2, color=TEXT, zorder=6)
        ys = [i for i, r in enumerate(p2["rows"]) if r[2]]
        if ys:
            ax.barh(ys, [0] * len(ys), left=0, height=0.66, color="none", edgecolor=INK,
                    lw=2.4, zorder=6)
        _row_labels(ax, [_short(n, 22) for n in names])
        ax.set_xlim(0, max((s[2] for r in p2["rows"] for s in r[1]), default=1.0) * 1.24)
        _ticks_in_view(ax, 6)
        ax.xaxis.set_major_formatter(ticker.FuncFormatter(lambda v, p: fmt_b(v) if v else "0"))
        ax.set_xlabel("bytes of code+data symbols (nm) — debug info, symtab and relocations are "
                      "outside this axis", fontsize=9.3)
        _panel_title(ax, "bytes in the final binary — interim: nm symbol bytes",
                     "%s · %s · %s · %s · %d keys"
                     % (rel_to(p2["src"], [data["repo"], data["common"]]), p2["cols"],
                        "cache" if p2["cache"] else "measured", p2.get("stamp", "?"),
                        p2["n_crates"]),
                     ax.h_in,
                     [_rect(BLUE), _rect(GREEN), _rect("none", ec=INK, lw=2.4)],
                     ["code symbols (T/t/W/w)", "data symbols (R/r/D/d/B/b/V/v/G/g)",
                      "path crates (ours) — dark left edge"], ncol=3)
        if want_strip:
            _strip(fig, r3, _elf_bars(p2["elf"], rel_to(p2["src"], [data["repo"], data["common"]])),
                   _elf_title(p2["elf"]))
    else:
        _row_labels(ax, [])
        ax.set_xticks([])
        note = p2["gap"] if p2["kind"] == "gap" else \
            "no per-crate bytes: %s" % p2.get("sym_note")
        ax.text(0.5, 0.55, _wrap_txt(note, 104), transform=ax.transAxes, ha="center",
                va="center", fontsize=10.5, color=MUTED)
        _panel_title(ax, "bytes in the final binary", _wrap_txt(note, 150), ax.h_in)
        if want_strip and p2["kind"] == "elf":
            _strip(fig, r3, _elf_bars(p2["elf"], rel_to(p2["src"], [data["repo"], data["common"]])),
                   _elf_title(p2["elf"]))

    # ---- panel 3 -------------------------------------------------------
    ax = _axes(fig, r4, n3)
    if p3["kind"] != "gap":
        rows = p3["rows"]
        names = [r["dep"] for r in rows]
        xs = [r["x"] for r in rows]
        log = min(xs) > 0 and (max(xs) / min(xs)) > 30
        xmin = min(xs) * 0.9 if log else 0.0
        # Panel 3's blocks — paid cuts, 0 s verdicts, keeps — are spaced by a
        # blank row each (P3_GAP) so every block caption and rule sits in
        # whitespace. A caption drawn across a bar (it happened, on regex) is
        # text the reader cannot trust.
        from matplotlib.colors import to_rgba
        ys, off, prev = [], 0.0, None
        for r in rows:
            b = r.get("block", 0)
            if prev is not None and b != prev:
                off += P3_GAP
            ys.append(len(ys) + off)
            prev = b
        for i, r in enumerate(rows):
            base = VERDICT_C.get(r["verdict"] or "other", GREY) if p3["kind"] == "keep" \
                else (GREEN if r["ours"] else BLUE)
            # a 0 s verdict keeps its colour but fades: the survey would change
            # the declaration, and the panel must not sell it as a second cut.
            col = to_rgba(base, 0.30) if r.get("zero") else base
            left = xmin if log else 0.0
            ax.barh(ys[i], r["x"] - left, left=left, height=0.66, color=col,
                    edgecolor=base if r.get("zero") else "none", lw=0.7, zorder=3)
            lab = fmt_n(r["x"])
            warn = bool(r["saving"]) and (r["verdict"] or "other") != "keep"
            if p3["kind"] == "keep" and warn:
                lab += " · cut %s" % fmt_s(r["saving"])
            elif p3["kind"] == "keep" and r.get("zero"):
                lab += " · 0 s"
            ax.text(r["x"] * (1.12 if log else 1.0) + max(max(xs) * 0.012, 0.15), ys[i], lab,
                    va="center", ha="left", fontsize=8.2, zorder=6,
                    color=WARN if warn else (MUTED if r.get("zero") else TEXT))
        _row_labels(ax, [_short(r["dep"], 22) for r in rows], pos=ys,
                    top_pad=1.45 if p3.get("n_cut_shown") else 0.65)
        n_cut = sum(1 for r in rows if r.get("cut"))
        if p3["kind"] == "keep" and n_cut:
            heads = [ys[i] for i, r in enumerate(rows)
                     if i == 0 or r.get("block", 0) != rows[i - 1].get("block", 0)]
            caps = [
                "cut candidates — %d with a measured saving: the figure is the deps.md §2 unit "
                "seconds the cut would buy" % p3.get("n_paid", n_cut),
                "0 s verdicts — %d crates with a declaration the survey would change but no "
                "seconds to buy (test-only, or a subtree another line already pins — "
                "earn-its-keep.md §0)" % p3.get("n_free", 0),
                "keep — the crates that earn their place, by call sites",
            ]
            for k, y0 in enumerate(heads[:len(caps)]):
                if k:
                    ax.axhline(y0 - 0.62, color=EDGE, lw=0.8, zorder=4)
                ax.text(0.004, y0 - 0.72, caps[k], transform=ax.get_yaxis_transform(),
                        fontsize=8.5, color=MUTED, va="center", ha="left", zorder=6,
                        bbox=dict(fc="white", ec="none", alpha=0.9, pad=1.2))
        if log:
            ax.set_xscale("log")
            ax.set_xlim(xmin, max(xs) * 3.2)
            lo, hi = ax.get_xlim()
            ax.set_xticks([t for t in ticker.LogLocator(base=10).tick_values(lo, hi)
                           if lo <= t <= hi * 0.9])
            ax.xaxis.set_major_formatter(ticker.FuncFormatter(
                lambda v, p: fmt_n(v) if v >= 1 else ""))
            ax.xaxis.set_minor_locator(ticker.NullLocator())
        else:
            ax.set_xlim(0, max(xs) * 1.45)
            _ticks_in_view(ax, 6)
            ax.xaxis.set_major_formatter(ticker.FuncFormatter(lambda v, p: fmt_n(v)))
        ax.set_xlabel(p3["xlabel"] + (" — log scale" if log else ""), fontsize=9.3)
        if p3["kind"] == "keep":
            h = [_rect(VERDICT_C[k]) for k in ("keep", "feature-gate", "replace", "drop", "other")]
            l = ["keep", "feature-gate", "replace", "drop", "other"]
            _panel_title(ax, "what it adds — call sites per dependency, with the verdicts",
                         "%s · %s · %d crates from %d survey rows, %d shown · one row per crate: "
                         "the survey's most-cutting verdict and its largest quoted saving; a "
                         "solid row carries a deps.md §2 cut, a faded row a 0 s verdict"
                         % (rel_to(p3["src"], [data["repo"], data["common"]]), p3["cols"],
                            p3["n_total"], p3.get("n_rows", 0), len(rows)),
                         ax.h_in, h, l, ncol=5)
        else:
            _panel_title(ax, "what it adds — fallback: declared-by fan-in",
                         "FALLBACK — earn-its-keep.tsv absent: %s · %s · %d dependencies, top %d "
                         "shown. Declared-by counts the Cargo.lock [[package]] blocks that list "
                         "the crate: a proxy for use, not a verdict."
                         % (rel_to(p3["src"], [data["repo"], data["common"]]), p3["cols"],
                            p3["n_total"], len(rows)), ax.h_in,
                         [_rect(BLUE), _rect(GREEN)], ["dependency", "path crates (ours)"], ncol=2)
    else:
        _row_labels(ax, [])
        ax.set_xticks([])
        ax.text(0.5, 0.5, _wrap_txt(p3["gap"], 104), transform=ax.transAxes, ha="center",
                va="center", fontsize=10.5, color=MUTED)
        _panel_title(ax, "what it adds — call sites per dependency", _wrap_txt(p3["gap"], 150),
                     ax.h_in)

    # ---- caption -------------------------------------------------------
    fig.text(0.045, 0.10 / H, cap_txt, fontsize=9, color=TEXT, va="bottom", ha="left",
             linespacing=1.5)
    bad = _clipped(fig, dpi)
    os.makedirs(os.path.dirname(os.path.abspath(out_path)) or ".", exist_ok=True)
    fig.savefig(out_path, facecolor="white")
    plt.close(fig)
    return out_path, bad


def _elf_bars(elf, label):
    segs = [(elf["classes"].get(k, 0), ELF_COLOR[k], k) for k in ELF_ORDER
            if elf["classes"].get(k, 0)]
    return [(label, segs, elf["file"])]


def _elf_title(elf):
    return ("the whole binary, by section class (readelf -SW) — %s file: the %s of .debug_* cannot "
            "be attributed per crate by nm"
            % (fmt_b(elf["file"]), fmt_b(elf["classes"].get("debug", 0))))


def _strip(fig, rect, bars, title):
    """A thin axes of full-width stacked bars: whole-binary shapes, one per row.

    Where panel 2's crate bars cannot see `.debug_*` (a symbol sum has no
    section), this is the honest counterweight: the same binary whole, as
    built and in each stripped variant the audit measured.
    """
    from matplotlib import ticker
    s = _axes(fig, rect, rect[3] * fig.get_size_inches()[1])
    s.grid(False)
    xmax = max((b[2] for b in bars), default=1.0)
    for i, (name, segs, total) in enumerate(bars):
        x = 0.0
        for v, col, lbl in segs:
            s.barh(i, v, left=x, height=0.62, color=col, zorder=3)
            if xmax and v / xmax > 0.06 and lbl:
                s.text(x + v / 2, i, "%s %s" % (lbl, fmt_b(v)), ha="center", va="center",
                       fontsize=8.2, color="white", zorder=6)
            x += v
        s.text(total + 0.012 * xmax, i, fmt_b(total), va="center", ha="left", fontsize=8.2,
               color=TEXT, zorder=6)
    s.set_yticks(list(range(len(bars))))
    s.set_yticklabels([b[0] for b in bars], fontsize=8.4)
    s.tick_params(axis="y", length=0)
    s.set_ylim(len(bars) - 0.4, -0.6)
    s.set_xlim(0, xmax * 1.16)
    lo, hi = s.get_xlim()
    s.set_xticks([t for t in ticker.MaxNLocator(nbins=5).tick_values(lo, hi)
                  if lo <= t <= hi * 0.9])
    s.xaxis.set_major_formatter(ticker.FuncFormatter(lambda v, p: fmt_b(v) if v else "0"))
    s.tick_params(axis="x", length=3)
    s.set_title(_wrap_txt(title, 165), fontsize=8.6, color=MUTED, loc="left", pad=3)
    return s


def _clipped(fig, dpi):
    """Text artists whose extent runs off the canvas — the figure reports, not hides."""
    from matplotlib.text import Text
    fig.canvas.draw()
    r = fig.canvas.get_renderer()
    W, H = fig.get_size_inches() * dpi
    bad = []
    for t in fig.findobj(Text):
        if not t.get_text().strip() or not t.get_visible():
            continue
        bb = t.get_window_extent(renderer=r)
        if bb.x0 < -0.5 or bb.y0 < -0.5 or bb.x1 > W + 0.5 or bb.y1 > H + 0.5:
            bad.append((t.get_text().replace("\n", " ")[:48],
                        (round(bb.x0), round(bb.y0), round(bb.x1), round(bb.y1))))
    return bad


# ------------------------------------------------------------------- main


def main(argv=None):
    ap = argparse.ArgumentParser(
        description="what the dependency graph costs and earns (one PNG)")
    ap.add_argument("--repo", default=None, help="repo root (default: the git repo of the cwd)")
    ap.add_argument("--out", default=None, help="PNG path, relative to the repo root")
    ap.add_argument("--dpi", type=int, default=150)
    ap.add_argument("--no-plot", action="store_true", help="print the summary only")
    ap.add_argument("--quiet", action="store_true", help="no progress lines")
    ap.add_argument("--note", metavar="TEXT",
                    help="a label for this run (e.g. after #260/#267/#268); echoed in the summary "
                         "and the caption")
    ap.add_argument("--timings", metavar="FILE", help="cargo --timings TSV (default: search)")
    ap.add_argument("--deps", metavar="DIR", help="audit dir for size.tsv/earn-its-keep.tsv")
    ap.add_argument("--size", metavar="FILE", help="size.tsv exactly")
    ap.add_argument("--keep", metavar="FILE", help="earn-its-keep.tsv exactly")
    ap.add_argument("--bin", metavar="PATH", help="ELF binary for the nm fallback")
    ap.add_argument("--top", type=int, default=40, help="max rows in panel 1 (default 40)")
    args = ap.parse_args(argv)

    try:
        repo = args.repo or git_toplevel(os.getcwd())
    except RuntimeError as e:
        print("not a git repo: %s" % e, file=sys.stderr)
        return 2
    repo = os.path.abspath(repo)
    common = os.path.abspath(git_common_root(repo))
    out = args.out or ".tmp/deps_chart.png"
    if not os.path.isabs(out):
        out = os.path.join(repo, out)
    t0 = time.monotonic()
    data = collect(args, repo, common, args.quiet)
    summary(data)
    if args.no_plot:
        return 0
    try:
        import matplotlib                                     # noqa: F401
    except ImportError as e:
        print("no plot: matplotlib is not importable (%s) — the summary above ran in full" % e,
              file=sys.stderr)
        return 1
    path, bad = render(data, out, dpi=args.dpi)
    print("wrote %s (%.0f KiB) in %.1fs" % (path, os.path.getsize(path) / 1024.0,
                                            time.monotonic() - t0))
    if bad:
        print("warning: %d text artists run past the canvas: %s"
              % (len(bad), "; ".join("%r %s" % b for b in bad[:4])), file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
