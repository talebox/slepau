#!/usr/bin/env python3
"""Lines of code over time, per seam, for the talebox monorepo — one PNG.

    python3 scripts/loc_history.py [--out .tmp/loc_history.png] [--no-plot]

Four line kinds are counted at each sampled revision — prod, tests,
comments, empty — for each seam of the current tree, plus an overall
`talebox` panel that sums them; the result is one big stacked-step PNG
(default `.tmp/loc_history.png`, gitignored) beside a text summary on
stdout. No checkout per sample and no cargo: every revision is read
straight out of the object database (`git ls-tree -r -z <rev>` for the
tree, one `git cat-file --batch` for the blobs the sample has not seen
before). A blob is classified once and cached by object id, so the run is
one pass over the history's objects, not one pass per bucket.

Panels
------
Twenty-one seams: the eighteen workspace crates (`client`, `dacru`,
`pool`, `common`, `smuni`, `notci`, `tcima` and the eleven under
`slepau/`), plus `app` (the Tauri shell), `web` (the Svelte/Parcel tree)
and `other` (root files, `scripts/`, `config/`, `container/`, and every
path that belongs to no current seam — the 2017/2022/2023 legacy roots,
`slepau/media` before it was dropped). Panels are fixed by name, so a dead
crate folds into `other` instead of growing a panel of its own; the
overall `talebox` panel is the sum of all twenty-one.

Categories, per line, at each sampled revision
---------------------------------------------
  empty    whitespace only.
  comment  the first non-space token opens a comment: `//` or `/*` in
           Rust/JS/TS/Svelte/CSS/Kotlin, `#` in .toml/.nu/.py/.sh, `<!--`
           in .html/.svelte. Block state is carried across lines, so the
           bare `*` and `*/` lines of a `/* ... */` block count as
           comments too. Rust is read through a mask that blanks comment
           bodies and literal contents alike (newlines kept, so line
           numbers survive): a `*` opening a line outside an open block is
           left as code — in Rust that is a deref, not prose — and a line
           whose first token is string content, like the lines of a
           multi-line `format!("…")`, is code and never a comment.
  code     everything else, split by role:
    tests  a path with a `tests/`, `test/` or `e2e/` component; a basename
           matching `*.test.{js,mjs,cjs,ts,svelte}`, `*.spec.*`, or
           `tests.rs` / `tests_*.rs` / `*_tests.rs` / `test_env.rs`; or, in
           any Rust file, the lines of a brace-matched body opened by
           `#[cfg(test)]`, `#[test]`, `#[tokio::test]` (any `x::test`
           attribute) or `mod tests` — the trigger line through the
           closing brace. Both a `#[cfg(test)] mod tests { … }` and a bare
           `#[test] fn` therefore count.
    prod   the rest.
A line's kind beats its role: a comment inside a test file is a comment.
That keeps the four categories a partition of the file's lines and makes
tests% a share of *code* lines (prod+tests) only.

Extensions counted
------------------
.rs .js .mjs .cjs .ts .svelte .css .scss .html .nu .sh .py .toml .kt .kts
(.md prose, .json/.xml/.lock data and binary assets are outside the set)

Excluded — generated, vendored, data, prose
-------------------------------------------
any `target/` `node_modules/` `dist/` `.parcel-cache/` `vendor/` `.tmp/`
path component, `web/common/optics/gen/`, the `samn-common/` submodule,
`docs/` (prose), `*.d.ts`, `*.min.js`, `*.min.mjs`, `*.map`,
`Cargo.lock`/`yarn.lock`/`package-lock.json`/`pnpm-lock.yaml`, symlinks
(a symlink's blob is its target path) and any blob with a NUL in its first
8 KiB (binary — git's own test). `app/src-tauri/gen/android` is Tauri's
generated Android shell and *is* counted for its .kt/.kts files: the
handwritten Kotlin lives there and nothing generated inside it is in the
extension set.

Bucketing: monthly, then weekly — and why
-----------------------------------------
The numbers here are the 2026-09-24 snapshot (HEAD c75812f5): 1528 commits
span 2017-11-28 → HEAD, but 1277 of them (84%) land in the last 53 days —
the architecture push of 2026-08/09 that rebuilt the whole tree. Monthly
buckets over the full range give the entire living project ~2 points;
daily buckets would walk 3000 trees to draw a flat line for eight years.
So the density follows the commits: monthly bucket ends from the first
commit to the switch (2026-08-01), weekly bucket ends after it, plus HEAD
itself — eight points across the push, each a jump of tens of thousands of
lines. Both counts are recomputed from the repo on every run (the figure
and the summary print the live ones), so this paragraph only fixes the
shape that motivated the scheme. The switch is a faint rule on every panel
and is named in the footer. A sample is the tree of the last commit before
its bucket end and the series are drawn `step='post'`, so the stretch
between two samples shows the state the tree actually held; a month with
no commits re-uses the previous tree and its step is flat — the dormant
tail, honest.

The figure's header names the generating date and the HEAD sha; the
overall panel carries tests-as-%-of-code on a right axis — the maturation
curve (the share, not the size). Every panel, the overall one included,
carries an inset that draws its own stack again over the push alone — the
push at sample resolution instead of the sliver the main axis gives it, y
autoscaled, so a seam born in the push reads as well as the biggest crate.
The inset runs from the first weekly sample after the switch (the dormant
2026-02 → 2026-08 stretch folds into the one before it) to HEAD, and sits
in the flat legacy run; a panel whose lines before the switch fall inside
it (`other`) lifts the inset above their step.

Checking it
-----------
`--explain PATH` prints one file's split, the rust test-body line ranges
it brace-matched, and an example line per category. A panel's total equals
`git ls-files <dir> | xargs wc -l` over the counted files exactly: both
count a file whose last line carries no newline (`wc -l` does not).

Flags: --out PATH (default .tmp/loc_history.png, relative to the repo
root), --no-plot (summary only), --repo PATH (default: the repo of the
cwd), --dpi N, --subsample N (every Nth bucket, for a fast preview),
--window push (the per-seam panels over the push window alone: the panel
is then the inset, so no inset is drawn), and --explain PATH [--rev REV]
to print how one file's lines were classified.
"""
import argparse, bisect, datetime as dt, os, re, subprocess, sys
from collections import OrderedDict

# --------------------------------------------------------------- panels

CRATES = [
    "client", "dacru", "pool", "common", "smuni", "notci", "tcima",
    "slepau/auth", "slepau/chunk", "slepau/kurji", "slepau/lanli",
    "slepau/progra", "slepau/samn", "slepau/talebox", "slepau/tavla",
    "slepau/vreji", "slepau/lasna", "slepau/zarci",
]
PANELS = CRATES + ["app", "web", "other"]          # render order follows size
PANEL_NAMES = set(PANELS)
OVERALL = "talebox"
ZERO = (0, 0, 0, 0)

EXT_KIND = {
    ".rs": "rust", ".js": "cstyle", ".mjs": "cstyle", ".cjs": "cstyle",
    ".ts": "cstyle", ".svelte": "cstyle", ".css": "cstyle", ".scss": "cstyle",
    ".kt": "cstyle", ".kts": "cstyle", ".html": "html", ".toml": "hash",
    ".nu": "hash", ".py": "hash", ".sh": "hash",
}

TEST_DIRS = {"tests", "test", "e2e"}               # a path component
TEST_BASENAME = re.compile(r"^(?:tests?|tests?_.*|.*_tests?|test_env)\.rs$")
TEST_STEM = re.compile(r"\.(?:test|spec)\.(?:js|mjs|cjs|ts|mts|svelte)$")

EXCLUDED_SEGMENTS = {
    "target", "node_modules", "dist", ".parcel-cache", "vendor", ".tmp",
    "samn-common",
}
EXCLUDED_PREFIXES = ("web/common/optics/gen/", "docs/")
EXCLUDED_BASENAMES = {"Cargo.lock", "yarn.lock", "package-lock.json", "pnpm-lock.yaml"}
EXCLUDED_SUFFIXES = (".d.ts", ".min.js", ".min.mjs", ".map")

LINE_MARKERS = {                     # first non-space token opens a comment
    "rust": ("//",),
    "cstyle": ("//", "<!--"),
    "html": ("<!--",),
    "hash": ("#",),
}
BLOCK_MARKERS = {                    # (open, close) pairs, tracked across lines
    "rust": (("/*", "*/"),),
    "cstyle": (("/*", "*/"), ("<!--", "-->")),
    "html": (("<!--", "-->"),),
    "hash": (),
}

LABELS = ("prod", "tests", "comments", "empty")    # stack order, bottom first
COLORS = ("#2b6cb0", "#2f855a", "#c88a1e", "#cbd5e0")
SWITCH = dt.date(2026, 8, 1)

# ------------------------------------------------------------ git plumbing


def git(repo, *args, binary=False):
    """One git read; a failure is the caller's."""
    p = subprocess.run(["git"] + list(args), cwd=repo, stdout=subprocess.PIPE,
                       stderr=subprocess.PIPE)
    if p.returncode != 0:
        raise RuntimeError("git %s: %s" % (" ".join(args),
                                           p.stderr.decode(errors="replace").strip()))
    return p.stdout if binary else p.stdout.decode(errors="replace")


def rev_for(repo, date):
    """The last commit strictly before `date` 00:00, or None."""
    out = git(repo, "rev-list", "-1", "--before=%sT00:00:00" % date.isoformat(), "HEAD").strip()
    return out or None


def tree_of(repo, rev):
    """[(oid, path)] for every blob in `rev`'s tree — submodules, symlinks aside."""
    out = git(repo, "ls-tree", "-r", "-z", rev, binary=True)
    entries = []
    for rec in out.split(b"\0"):
        if not rec:
            continue
        meta, _, path = rec.partition(b"\t")
        mode, typ, oid = meta.split(b" ")
        if typ != b"blob" or mode == b"120000":
            continue
        entries.append((oid.decode(), path.decode(errors="replace")))
    return entries


def read_blobs(repo, oids):
    """{oid: bytes} — one `git cat-file --batch`, fed on stdin."""
    if not oids:
        return {}
    p = subprocess.run(["git", "cat-file", "--batch"], cwd=repo,
                       input=("\n".join(oids) + "\n").encode(),
                       stdout=subprocess.PIPE)
    if p.returncode != 0:
        raise RuntimeError("git cat-file --batch failed")
    out, pos, blobs = p.stdout, 0, {}
    while pos < len(out):
        nl = out.index(b"\n", pos)
        head = out[pos:nl].split()
        if len(head) < 3 or head[1] == b"missing":
            pos = nl + 1
            continue
        size = int(head[2])
        blobs[head[0].decode()] = out[nl + 1:nl + 1 + size]
        pos = nl + 1 + size + 1
    return blobs


# ------------------------------------------------------------ classifying


def panel_of(path):
    """The seam a path belongs to; anything without one is `other`."""
    parts = path.split("/")
    if parts[0] == "slepau" and len(parts) > 1:
        cand = "slepau/" + parts[1]
        return cand if cand in PANEL_NAMES else "other"
    return parts[0] if parts[0] in PANEL_NAMES else "other"


def is_test_path(path):
    parts = path.split("/")
    if any(p in TEST_DIRS for p in parts[:-1]):
        return True
    base = parts[-1]
    return bool(TEST_BASENAME.match(base) or TEST_STEM.search(base))


def counted_kind(path):
    """The text kind to read a path as, or None when it is not counted."""
    parts = path.split("/")
    base = parts[-1]
    if any(p in EXCLUDED_SEGMENTS for p in parts[:-1]) or path.startswith(EXCLUDED_PREFIXES):
        return None
    if base in EXCLUDED_BASENAMES or base.endswith(EXCLUDED_SUFFIXES):
        return None
    return EXT_KIND.get(os.path.splitext(base)[1])


# --- rust: blank comments and literals so braces can be matched -----------
#
# Brace matching has to see code, not prose and not the braces inside
# `format!("{}")`, so the file is copied into a same-length mask where
# comment bodies and literal contents become spaces and newlines stay put.
# Offsets survive, so line numbers do too.

RAW_RE = re.compile(r"(?:b?r|br)(#*)\"")
LIFETIME_RE = re.compile(r"'(?:[A-Za-z_][A-Za-z0-9_]*)")


def mask_rust(src, reasons=False):
    """Blank out comments and literal contents, newlines kept — same length,
    so offsets and line numbers survive.

    Each branch consumes its own text, so a `"` inside a comment is never
    read as the start of a string and a `//` inside a string is never read
    as a comment. With `reasons`, a same-length string tagging every blanked
    char comes back too: 'c' inside a comment, 's' inside a literal. That is
    what lets the line classifier tell a comment line from a line of string
    content without a lexer of its own."""
    out, n, i = list(src), len(src), 0
    tags = ["\n" if ch == "\n" else " " for ch in src] if reasons else None

    def blank(a, b, tag):
        for k in range(a, min(b, n)):
            if out[k] != "\n":
                out[k] = " "
                if tags is not None and tags[k] == " ":
                    tags[k] = tag

    while i < n:
        c = src[i]
        if c == "/" and src.startswith("//", i):
            j = src.find("\n", i)
            blank(i, n if j < 0 else j, "c")
            i = n if j < 0 else j
        elif c == "/" and src.startswith("/*", i):
            depth, j = 1, i + 2            # rust block comments nest
            while j < n and depth:
                if src.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif src.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            blank(i, j, "c")
            i = j
        elif c == "r" or (c == "b" and src.startswith(('r"', 'r#'), i + 1)):
            m = RAW_RE.match(src, i)
            if m:
                close = '"' + m.group(1)
                j = src.find(close, m.end())
                j = n if j < 0 else j + len(close)
                blank(i, j, "s")
                i = j
            else:
                i += 1
        elif c == '"' or (c in "bc" and src.startswith('"', i + 1)):
            j = i + (2 if c in "bc" else 1)
            while j < n:
                if src[j] == "\\":
                    j += 2
                    continue
                if src[j] == '"':
                    j += 1
                    break
                j += 1
            blank(i, j, "s")
            i = j
        elif c == "'":
            m = LIFETIME_RE.match(src, i)
            if m and not src.startswith("'", m.end()):
                i = m.end()                     # `'a` in `&'a str`, not a char
                continue
            j = i + 1
            while j < n:
                if src[j] == "\\":
                    j += 2
                    continue
                if src[j] == "'":
                    j += 1
                    break
                j += 1
            blank(i, j, "s")
            i = j
        else:
            i += 1
    return ("".join(out), "".join(tags)) if reasons else "".join(out)


RUST_TRIGGER = re.compile(
    r"#\[\s*(?:[A-Za-z_][A-Za-z0-9_]*::)*test\s*\]"     # #[test], #[tokio::test]
    r"|#\[\s*cfg\s*\(\s*test\s*\)\s*\]"                 # #[cfg(test)]
    r"|\bmod\s+tests?\b"
)


def rust_test_lines(src):
    """Line indexes of every brace-matched test body: trigger line through
    closing brace. A trigger whose item ends in `;` (a `use`, a
    `mod tests;`) opens no body and contributes nothing."""
    masked = mask_rust(src)
    starts = [0]
    for i, ch in enumerate(masked):
        if ch == "\n":
            starts.append(i + 1)
    lines = set()
    for m in RUST_TRIGGER.finditer(masked):
        j = m.end()
        while j < len(masked) and masked[j] in " \t\r\n":
            j += 1
        while j < len(masked) and masked[j] not in "{;":     # the item signature
            j += 1
        if j >= len(masked) or masked[j] == ";":
            continue
        depth, k, end = 0, j, len(masked) - 1
        while k < len(masked):
            if masked[k] == "{":
                depth += 1
            elif masked[k] == "}":
                depth -= 1
                if depth == 0:
                    end = k
                    break
            k += 1
        lo = bisect.bisect_right(starts, m.start()) - 1
        hi = bisect.bisect_right(starts, end) - 1
        lines.update(range(lo, hi + 1))
    return lines


def line_kinds(text, kind, test_lines, path_is_test, masked=None, tags=None):
    """The kind index of every line: 0 empty, 1 comment, 2 prod, 3 test.

    Empty and comment are line kinds and win outright; the code lines that
    remain split prod/tests (`test_lines` is only consulted for rust).
    Block-comment state is carried from line to line, so the `*` and `*/`
    lines of a `/* … */` block count as comments.

    `masked`/`tags` (rust only) are the blanked text and its per-char
    reason. A line whose first non-space char is string content is code — a
    `//` or a `*` inside a multi-line `format!("…")` is not a comment; a
    line that starts inside a comment stays one."""
    lines = text.splitlines()
    mlines = masked.splitlines() if masked is not None else None
    rlines = tags.splitlines() if tags is not None else None
    line_markers = LINE_MARKERS[kind]
    blocks = BLOCK_MARKERS[kind]
    open_block = None
    for idx, raw in enumerate(lines):
        if not raw.strip():
            yield 0
            continue
        k = None
        if rlines is not None:
            first = len(raw) - len(raw.lstrip())
            tag = rlines[idx][first] if first < len(rlines[idx]) else " "
            if tag == "s":                     # string content, not prose
                k = 2
            elif tag == "c":                   # inside a comment already
                k = 1 if not mlines[idx].strip() else 2
        if k is None:
            s = (mlines[idx] if mlines is not None else raw).strip()
            if open_block:
                op, cl = open_block
                j = s.find(cl)
                if j < 0:
                    k = 1
                else:
                    open_block = None
                    rest = s[j + len(cl):].strip()
                    k = 1 if (not rest or rest.startswith("*") or rest.startswith(op)
                              or any(rest.startswith(m) for m in line_markers)) else 2
            else:
                k = 2
                for op, cl in blocks:
                    if s.startswith(op):
                        k = 1
                        if s.count(op) > s.count(cl):
                            open_block = (op, cl)
                        break
                else:
                    if s.startswith("*/") or any(s.startswith(m) for m in line_markers):
                        k = 1
        if k == 2 and not path_is_test and idx in test_lines:
            k = 3
        yield k


def classify(text, kind, test_lines, path_is_test, masked=None, tags=None):
    """(empty, comment, prod, test) for one decoded file."""
    counts = [0, 0, 0, 0]
    for k in line_kinds(text, kind, test_lines, path_is_test, masked, tags):
        counts[k] += 1
    return tuple(counts)


def blob_counts(data, kind):
    """(empty, comment, prod, test-block) for a blob's bytes — content only,
    path-independent — or None when the blob is binary."""
    if b"\0" in data[:8192]:
        return None
    text = data.decode("utf-8", errors="replace")
    if kind == "rust":
        masked, tags = mask_rust(text, reasons=True)
        return classify(text, kind, rust_test_lines(text), False, masked, tags)
    return classify(text, kind, frozenset(), False)


# ---------------------------------------------------------------- sampling


def bucket_ends(first, head_date):
    """Monthly bucket ends up to the switch, weekly ends after, then HEAD."""
    out = []
    cut = min(SWITCH, head_date - dt.timedelta(days=1))
    d = dt.date(first.year + (first.month == 12), first.month % 12 + 1, 1)
    while d <= cut:
        out.append(d)
        d = dt.date(d.year + (d.month == 12), d.month % 12 + 1, 1)
    d = SWITCH + dt.timedelta(days=7)
    while d < head_date:
        out.append(d)
        d += dt.timedelta(days=7)
    if not out or out[-1] != head_date:
        out.append(head_date)              # HEAD itself is always the last sample
    return out


def sample_points(repo):
    """[(date, rev)] — one per bucket, deduped where the tree did not move."""
    head_sha = git(repo, "rev-parse", "HEAD").strip()
    head_date = dt.date.fromisoformat(git(repo, "log", "-1", "--format=%cs", "HEAD").strip())
    first = dt.date.fromisoformat(
        git(repo, "log", "--reverse", "--format=%cs", "HEAD").splitlines()[0].strip())
    ends = bucket_ends(first, head_date)
    points, seen = [], None
    for i, d in enumerate(ends):
        rev = head_sha if i == len(ends) - 1 else rev_for(repo, d)
        if rev is None:
            continue
        if rev != seen:                        # a dormant stretch re-uses its tree
            points.append((d, rev))
            seen = rev
    return points, head_sha, head_date, first


def collect(repo, subsample=1, quiet=False):
    """(samples, stats) with samples = [(date, rev, {panel: (e, c, prod, test)})]."""
    points, head_sha, head_date, first = sample_points(repo)
    if subsample > 1:                          # fast preview; HEAD is always kept
        keep = points[::subsample]
        if keep[-1] != points[-1]:
            keep.append(points[-1])
        points = keep
    raw_cache, samples = {}, []          # (oid, kind) -> content-only counts
    blobs_read = bytes_read = skipped = files_at_head = 0
    for n, (date, rev) in enumerate(points, 1):
        counted, agg = [], {}
        for oid, path in tree_of(repo, rev):
            kind = counted_kind(path)
            if kind is not None:
                counted.append((oid, kind, path))
        fresh = list(OrderedDict.fromkeys(
            oid for oid, kind, _ in counted if (oid, kind) not in raw_cache))
        got = read_blobs(repo, fresh)
        blobs_read += len(got)
        bytes_read += sum(len(v) for v in got.values())
        for oid, kind, path in counted:
            key = (oid, kind)
            if key not in raw_cache:
                data = got.get(oid)
                raw_cache[key] = blob_counts(data, kind) if data is not None else None
            raw = raw_cache[key]
            if raw is None:               # binary or undecodable
                skipped += 1
                continue
            empty, comment, prod, test = raw
            if is_test_path(path):        # the whole file is a test file
                test, prod = test + prod, 0
            slot = agg.setdefault(panel_of(path), [0, 0, 0, 0])
            for i, v in enumerate((empty, comment, prod, test)):
                slot[i] += v
        files_at_head = len(counted)
        samples.append((date, rev, agg))
        if not quiet:
            print("[%3d/%3d] %s  %s  %4d files  %8d LOC  (%d blobs read)"
                  % (n, len(points), date.isoformat(), rev[:9], len(counted),
                     sum(map(sum, agg.values())), len(got)), flush=True)
    total = int(git(repo, "rev-list", "--count", "HEAD").strip())
    pushed = int(git(repo, "rev-list", "--count", "--after=%sT00:00:00" % SWITCH.isoformat(),
                     "HEAD").strip())
    stats = dict(head=head_sha, head_date=head_date, first=first, total_commits=total,
                 push_commits=pushed, blobs=blobs_read, bytes=bytes_read,
                 files=files_at_head, skipped=skipped, samples=len(samples))
    return samples, stats


def series_of(samples, panel):
    """[[prod], [tests], [comments], [empty]] over the samples."""
    if panel == OVERALL:
        return [[sum(s[2].get(p, ZERO)[i] for p in PANEL_NAMES) for s in samples]
                for i in (2, 3, 1, 0)]                     # prod, test, comment, empty
    return [[s[2].get(panel, ZERO)[i] for s in samples] for i in (2, 3, 1, 0)]


def totals_at(sample_agg, panel):
    """(prod, tests, comments, empty, total) at one sample."""
    if panel == OVERALL:
        v = [sum(sample_agg.get(p, ZERO)[i] for p in PANEL_NAMES) for i in (2, 3, 1, 0)]
    else:
        v = [sample_agg.get(panel, ZERO)[i] for i in (2, 3, 1, 0)]
    return tuple(v) + (sum(v),)


# --------------------------------------------------------------- the text


def summary(samples, stats, out=sys.stdout):
    """Per-panel totals at HEAD, the shares, the growth, what was skipped."""
    head = samples[-1]
    rows = [(p, totals_at(head[2], p)) for p in PANELS]
    rows.sort(key=lambda r: (r[0] == "other", -r[1][4]))
    overall = totals_at(head[2], OVERALL)
    w = out.write
    w("talebox LOC history — %s — HEAD %s · %s commits, %s → %s\n"
      % (dt.date.today().isoformat(), stats["head"][:9], stats["total_commits"],
         stats["first"], stats["head_date"]))
    w("sampling: monthly bucket ends → %s, weekly after (+HEAD) · %d samples (a month with no "
      "commit re-uses the previous tree and is folded) · %d blobs read (%.0f MiB) · "
      "%d counted files at HEAD\n\n"
      % (SWITCH, stats["samples"], stats["blobs"], stats["bytes"] / 2**20, stats["files"]))
    w("%-16s %9s %9s %9s %9s %10s %7s %7s\n"
      % ("panel", "prod", "tests", "comment", "empty", "total", "test%", "cmt%"))
    w("-" * 80 + "\n")
    for name, v in rows + [(OVERALL + " (sum)", overall)]:
        prod, test, com, emp, tot = v
        code = prod + test
        w("%-16s %9s %9s %9s %9s %10s %6s%% %6s%%\n"
          % (name, "%d" % prod, "%d" % test, "%d" % com, "%d" % emp, "%d" % tot,
             "%d" % round(100.0 * test / code) if code else "-",
             "%d" % round(100.0 * com / tot) if tot else "-"))
    w("\n")
    at_switch = [s for s in samples if s[0] <= SWITCH][-1]
    old = totals_at(at_switch[2], OVERALL)
    new = overall
    w("growth: the switch (%s) %s LOC → HEAD %s LOC  (%+d, x%.2f)%s\n"
      % (SWITCH, "{:,}".format(old[4]), "{:,}".format(new[4]),
         new[4] - old[4], (new[4] / old[4]) if old[4] else float("nan"),
         "" if at_switch[0] == SWITCH else "  [no commit between %s and the switch]" % at_switch[0]))
    w("        the push: %d commits in %d days after the switch; %d commits in the %d days before it\n"
      % (stats["push_commits"], (stats["head_date"] - SWITCH).days,
         stats["total_commits"] - stats["push_commits"],
         (SWITCH - stats["first"]).days))
    code = new[0] + new[1]
    w("        tests %d of %d code lines (%.1f%%), comments %d of %d lines (%.1f%%)\n"
      % (new[1], code, 100.0 * new[1] / code if code else 0.0,
         new[2], new[4], 100.0 * new[2] / new[4] if new[4] else 0.0))
    w("        skipped at HEAD: %d binary/undecodable blobs; other files are outside the "
      "extension set or on the exclusion list\n" % stats["skipped"])


# ------------------------------------------------------------ the picture


def fmt_day(d):
    """`Aug 1` — the compact date the inset labels use (no leading zero)."""
    return "%s %d" % (d.strftime("%b"), d.day)


def kfmt(v, _pos=None):
    if v >= 10000:
        return "%.0fk" % (v / 1000.0)
    if v >= 1000:
        return "%.1fk" % (v / 1000.0)
    return "%d" % v


def render(samples, stats, out_path, dpi=150, window="full"):
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.dates as mdates
    import matplotlib.pyplot as plt
    from matplotlib import ticker
    from matplotlib.lines import Line2D
    from matplotlib.gridspec import GridSpec

    plt.rcParams.update({
        "font.size": 10, "axes.titlesize": 11.5, "axes.labelsize": 9.5,
        "xtick.labelsize": 9, "ytick.labelsize": 9, "legend.fontsize": 10,
        "figure.dpi": dpi, "savefig.dpi": dpi, "axes.edgecolor": "#94a3b8",
        "axes.linewidth": 0.6, "font.family": "DejaVu Sans",
    })
    SHARE_C = "#c53030"
    HOLD = dt.timedelta(days=10)      # the last sample holds to the right spine
    dates = [dt.datetime.combine(s[0], dt.time(12, 0)) for s in samples]
    switch_at = dt.datetime.combine(SWITCH, dt.time(12, 0))
    final = samples[-1][2]
    sizes = {p: totals_at(final, p)[4] for p in PANELS}
    at_switch = [s for s in samples if s[0] <= SWITCH][-1][2]
    order = sorted([p for p in PANELS if p != "other"], key=lambda p: -sizes[p]) + ["other"]
    panes = [OVERALL] + order

    # The push — 2026-08-01 → HEAD, weekly: the one slice every panel zooms.
    # It is under 2% of the main x-axis but most of the commits; a three-day
    # hold after HEAD, as on the main plots, so the last step is a band and
    # not a zero-width tick.
    push_window = window == "push"
    push = [s for s in samples if s[0] >= SWITCH]
    push_dates = [dt.datetime.combine(s[0], dt.time(12, 0)) for s in push]
    push_x = push_dates + [push_dates[-1] + dt.timedelta(days=3)]
    push_ins_x, push_ins_w, push_ins_top = 0.07, 0.475, 0.84

    def draw_push_inset(ax, name, box, title, title_fs, tick_fs, xloc=None):
        """The push at its own resolution: same four bands, y autoscaled."""
        ins = ax.inset_axes(box)
        ps = [v + [v[-1]] for v in series_of(push, name)]
        ins.stackplot(push_x, ps[0], ps[1], ps[2], ps[3], colors=COLORS, step="post",
                      linewidth=0, baseline="zero")
        ins.step(push_x, [sum(v) for v in zip(*ps)], where="post", color="#4a5568", lw=0.8)
        ins.set_xlim(push_dates[0], push_x[-1])
        ins.set_ylim(0, max(sum(v) for v in zip(*ps)) * 1.16)
        ins.set_title(title, fontsize=title_fs, pad=3.5)
        ins.set_axisbelow(True)
        ins.grid(axis="y", color="#e2e8f0", lw=0.5)
        ins.yaxis.set_major_formatter(ticker.FuncFormatter(kfmt))
        ins.yaxis.set_major_locator(ticker.MaxNLocator(3))
        ins.xaxis.set_major_locator(xloc or mdates.AutoDateLocator())
        ins.xaxis.set_major_formatter(mdates.DateFormatter("%b %d"))
        ins.tick_params(labelsize=tick_fs, length=3)
        ins.patch.set_facecolor("white")
        for sp in ins.spines.values():
            sp.set_color("#94a3b8")
        ins.axvline(switch_at, color="#4a5568", lw=0.8, ls="--", alpha=0.45)
        return ins

    ncols = 3
    nrows = (len(order) + ncols - 1) // ncols
    panel_h, overall_h, header_h, footer_h = 2.35, 3.6, 1.25, 1.75
    width = 8.6 * ncols
    height = header_h + overall_h + panel_h * nrows + footer_h
    fig = plt.figure(figsize=(width, height), dpi=dpi)
    fig.patch.set_facecolor("white")
    gs = fig.add_gridspec(nrows + 1, ncols, height_ratios=[overall_h] + [panel_h] * nrows,
                          top=1 - header_h / height, bottom=footer_h / height,
                          left=0.045, right=0.985, hspace=0.7, wspace=0.26)

    fig.suptitle("talebox — lines of code over time, per seam", y=0.995,
                 fontsize=21, fontweight="bold", x=0.045, ha="left")
    fig.text(0.045, 1 - 0.52 / height,
             "generated %s · HEAD %s · %s commits, %s → %s   |   "
             "sampling: monthly bucket ends → %s, weekly after, HEAD last (faint rule on every panel)"
             "%s"
             % (dt.date.today().isoformat(), stats["head"][:9], stats["total_commits"],
                stats["first"], stats["head_date"], SWITCH,
                "   |   --window push: the seam panels are the push alone" if push_window else ""),
             fontsize=11, color="#4a5568", va="top", ha="left")
    handles = [plt.Rectangle((0, 0), 1, 1, fc=c, ec="none") for c in COLORS]
    handles.append(Line2D([], [], color="#4a5568", lw=0.9))
    labels = list(LABELS) + ["total (top edge)"]
    handles.append(Line2D([], [], color=SHARE_C, lw=1.3, ls=(0, (5, 2))))
    labels.append("tests % of code (right axis, overall panel)")
    fig.legend(handles, labels, loc="upper right", bbox_to_anchor=(0.985, 0.995), ncol=3,
               frameon=False, handlelength=1.6, columnspacing=1.8, borderaxespad=0.0,
               fontsize=10)

    for idx, name in enumerate(panes):
        # `--window push`: a per-seam panel *is* the push at its own
        # resolution, so it gets no inset — the two would be one picture.
        zoom = push_window and name != OVERALL
        src, base = (push, push_dates) if zoom else (samples, dates)
        ax = fig.add_subplot(gs[0, :] if name == OVERALL else
                             gs[1 + (idx - 1) // ncols, (idx - 1) % ncols])
        # the last sample is held to the spine: without it `step='post'` draws
        # the final rise as a zero-width tick and today's state is invisible.
        xs = base + [base[-1] + (dt.timedelta(days=3) if zoom else HOLD)]
        prod, test, comment, empty = [v + [v[-1]] for v in series_of(src, name)]
        totals = [p + t + c + e for p, t, c, e in zip(prod, test, comment, empty)]
        ymax = max(totals) or 1
        ax.stackplot(xs, prod, test, comment, empty, colors=COLORS, step="post",
                     linewidth=0, baseline="zero", zorder=2)
        ax.step(xs, totals, where="post", color="#4a5568", lw=0.8, zorder=4)
        ax.set_axisbelow(True)
        ax.grid(axis="y", color="#e2e8f0", lw=0.5)
        ax.set_xlim(base[0], xs[-1])
        ax.set_ylim(0, ymax * 1.14)
        ax.yaxis.set_major_formatter(ticker.FuncFormatter(kfmt))
        ax.yaxis.set_major_locator(ticker.MaxNLocator(4, integer=(ymax < 2000)))
        if zoom:                # 54 days: weekly ticks with month-day labels
            ax.xaxis.set_major_locator(mdates.AutoDateLocator())
            ax.xaxis.set_major_formatter(mdates.DateFormatter("%b %d"))
        else:
            ax.xaxis.set_major_locator(mdates.YearLocator())
            ax.xaxis.set_major_formatter(mdates.DateFormatter("%Y"))
            ax.axvline(switch_at, color="#4a5568", lw=0.9, ls="--", alpha=0.45, zorder=5)
        ax.tick_params(axis="x", which="both", length=3)
        prod_i, test_i, com_i, emp_i = totals_at(final, name)[:4]
        code = prod_i + test_i
        title = "%s — %s LOC" % (name, kfmt(prod_i + test_i + com_i + emp_i))
        if code:
            title += " · %d%% tests" % round(100.0 * test_i / code)
        if name == OVERALL:
            title = "talebox — all %d panels — %s LOC · %d%% tests" % (
                len(PANELS), kfmt(prod_i + test_i + com_i + emp_i),
                round(100.0 * test_i / code) if code else 0)
        if zoom:
            title += " — the push, weekly"
        ax.set_title(title, fontweight="bold", pad=5)

        if name != OVERALL and not zoom and sizes[name] and not totals_at(at_switch, name)[4]:
            # a crate born in the push: 13 of the 21 panels hold not one line
            # before the switch, so their whole history is a few pixels wide.
            # The note runs along the x-axis, right of the inset and clear of
            # the last sample's step, which stands at the right spine.
            first = next(s[0] for i, s in enumerate(samples) if totals[i])
            ax.text(0.965, 0.025,
                    "no line before the switch:\nall %d days are in the inset (%.1f%% of this axis)"
                    % ((stats["head_date"] - first).days,
                       100.0 * (stats["head_date"] - first).days /
                       (stats["head_date"] - stats["first"]).days),
                    transform=ax.transAxes, ha="right", va="bottom", fontsize=8.5,
                    color="#718096", zorder=7, linespacing=1.35)

        if name == OVERALL:
            share = [100.0 * t / (p + t) if (p + t) else 0.0 for p, t in zip(prod[:-1], test[:-1])]
            ax2 = ax.twinx()
            ax2.plot([*dates, xs[-1]], [*share, share[-1]], color=SHARE_C, lw=1.3,
                     ls=(0, (5, 2)), zorder=6)
            ax2.set_ylim(0, max(10.0, max(share) * 1.45))
            ax2.set_ylabel("tests as % of code", color=SHARE_C, fontsize=9.5)
            ax2.tick_params(axis="y", colors=SHARE_C, labelsize=9)
            ax2.set_zorder(ax.get_zorder() + 1)
            ax2.patch.set_visible(False)
            ax.axvspan(dates[0], switch_at, color="#eef2f7", zorder=0)
            if len(push) > 2:
                # the push is a sliver of the x-axis, so the same stack is
                # drawn again at its own resolution, in the empty legacy half.
                draw_push_inset(ax, OVERALL, [0.055, 0.26, 0.42, 0.46],
                                "the push, at sample resolution — %s → HEAD, weekly" % SWITCH,
                                10.0, 9.0)
            ax.text(0.012, 0.975,
                    "the legacy tail: %s commits over %s days — the 2017 JS, 2022 and 2023 roots. "
                    "Monthly samples: every flat step is a month nothing landed in."
                    % ("{:,}".format(stats["total_commits"] - stats["push_commits"]),
                       "{:,}".format((SWITCH - stats["first"]).days)),
                    transform=ax.transAxes, va="top", ha="left", fontsize=9.5,
                    color="#4a5568", zorder=7)
            ax.text(0.012, 0.895,
                    "the push: %s commits (%d%% of the history) in the last %d days → sampled weekly; "
                    "%d of the %d panels hold not one line before it."
                    % ("{:,}".format(stats["push_commits"]),
                       round(100.0 * stats["push_commits"] / stats["total_commits"]),
                       (stats["head_date"] - SWITCH).days,
                       sum(1 for p in PANELS if sizes[p] and not totals_at(at_switch, p)[4]),
                       len(PANELS)),
                    transform=ax.transAxes, va="top", ha="left", fontsize=9.5,
                    color="#4a5568", zorder=7)

        elif name != OVERALL and not zoom and len(push) > 2:
            # Every other panel zooms the push too, inside the flat legacy run
            # it is born out of; `other`, which does have lines before the
            # switch inside the inset's span, lifts the inset above their step.
            cover, span = 0.0, (xs[-1] - xs[0]).total_seconds()
            for s, tot in zip(samples, totals):
                if s[0] >= SWITCH or not tot:
                    continue
                at = (dt.datetime.combine(s[0], dt.time(12, 0)) - xs[0]).total_seconds() / span
                if at <= push_ins_x + push_ins_w:
                    cover = max(cover, tot / (ymax * 1.14) + 0.13)
            y0 = min(0.34, max(0.16, cover))
            # ticks on the samples themselves (every other one), so a tick and
            # a step are the same date and the labels never run past HEAD.
            draw_push_inset(ax, name, [push_ins_x, y0, push_ins_w, push_ins_top - y0],
                            "the push, weekly — %s → %s"
                            % (fmt_day(SWITCH), fmt_day(stats["head_date"])), 9.5, 8.5,
                            xloc=ticker.FixedLocator(mdates.date2num(push_dates[::2])))

    foot = [
        "categories — empty: whitespace only. comment: the first non-space token opens a comment — "
        "`//` and `/*` in Rust/JS/TS/Svelte/CSS/Kotlin, `#` in .toml/.nu/.py/.sh, `<!--` in "
        ".html/.svelte, plus the `*` and `*/` lines of an open block comment.",
        "            code splits by role — prod, and tests: a path under tests/, test/ or e2e/, a "
        "`*.test.*`/`*.spec.*` basename, `tests.rs`/`tests_*.rs`/`*_tests.rs`/`test_env.rs`, or "
        "Rust lines in a brace-matched `#[cfg(test)]` / `#[test]` / `#[tokio::test]` / `mod tests` "
        "body (a `mod tests;` declaration opens none).",
        "            a line's kind beats its role: a comment inside a test file is a comment, so the "
        "four categories partition every line and tests%% is a share of code lines (prod+tests) only.",
        "counted — .rs .js .mjs .cjs .ts .svelte .css .scss .html .nu .sh .py .toml .kt .kts  ·  "
        "excluded — target/ node_modules/ dist/ .parcel-cache/ vendor/ .tmp/, web/common/optics/gen/, "
        "the samn-common/ submodule, docs/ (prose), *.d.ts, *.min.js, *.map, lockfiles, symlinks, "
        "binary blobs.",
        "bucketing — monthly bucket ends (%s) → the switch %s, weekly after, HEAD last: %s of %s "
        "commits land after the switch, so the density follows them. A sample is the tree of the "
        "last commit before its bucket end and `step='post'` draws the stretch that tree held."
        % (stats["first"], SWITCH, "{:,}".format(stats["push_commits"]),
           "{:,}".format(stats["total_commits"])),
        "panels — the current seams; every other path (root files, scripts/, config/, container/, "
        "dead crates, the legacy roots) folds into `other`. %s counted files at HEAD, %s lines."
        % ("{:,}".format(stats["files"]), "{:,}".format(totals_at(final, OVERALL)[4])),
        "insets — every panel zooms its own push (%s → HEAD, weekly, y autoscaled) into the same "
        "four bands: the push is %.1f%% of the main x-axis but %d%% of the commits, and a sliver "
        "cannot be read."
        % (SWITCH, 100.0 * (stats["head_date"] - SWITCH).days /
           max(1, (stats["head_date"] - stats["first"]).days),
           round(100.0 * stats["push_commits"] / stats["total_commits"])),
    ]
    fig.text(0.045, 0.006, "\n".join(foot), fontsize=9, color="#4a5568", va="bottom",
             ha="left", linespacing=1.55)

    os.makedirs(os.path.dirname(os.path.abspath(out_path)) or ".", exist_ok=True)
    fig.savefig(out_path, facecolor="white")
    plt.close(fig)
    return out_path


# ------------------------------------------------------------- --explain


def explain(repo, path, rev):
    kind = counted_kind(path)
    if kind is None:
        print("%s: not counted (extension set or exclusion list)" % path)
        return
    try:
        blob = git(repo, "show", "%s:%s" % (rev, path), binary=True)
    except RuntimeError as e:
        print("cannot read %s at %s: %s" % (path, rev, e))
        return
    text = blob.decode("utf-8", errors="replace")
    test_path = is_test_path(path)
    test_lines = rust_test_lines(text) if kind == "rust" else frozenset()
    lines = text.splitlines()
    print("%s at %s" % (path, rev[:9] if len(rev) >= 9 else rev))
    print("  kind=%s  test path=%s  lines=%d  panel=%s" % (kind, test_path, len(lines),
                                                            panel_of(path)))
    raw = blob_counts(blob, kind)
    if raw is None:
        print("  binary (a NUL in the first 8 KiB) — skipped by the counter")
        return
    empty, comment, prod, test = raw
    if test_path:                          # counted as it lands in a panel
        test, prod = test + prod, 0
    print("  empty=%d comment=%d prod=%d test=%d  (total %d)"
          % (empty, comment, prod, test, empty + comment + prod + test))
    if test_lines:
        runs, start, prev = [], None, None
        for i in sorted(test_lines):
            if start is None:
                start = prev = i
            elif i == prev + 1:
                prev = i
            else:
                runs.append((start, prev))
                start = prev = i
        if start is not None:
            runs.append((start, prev))
        print("  rust test bodies: " + ", ".join("%d-%d" % (a + 1, b + 1) for a, b in runs[:12])
              + (" (+%d more)" % (len(runs) - 12) if len(runs) > 12 else ""))
    seen = {}
    mask = tags = None
    if kind == "rust":
        mask, tags = mask_rust(text, reasons=True)
    for idx, k in enumerate(line_kinds(text, kind, test_lines, test_path, mask, tags)):
        seen.setdefault(3 if (test_path and k == 2) else k, []).append(idx)
    for i, cat in enumerate(LABELS):        # prod, tests, comments, empty
        picks = seen.get((2, 3, 1, 0)[i], [])[:3]
        print("  %-8s n=%-5d %s" % (cat, len(seen.get((2, 3, 1, 0)[i], [])),
                                    " | ".join("%d: %s" % (n + 1, lines[n].strip()[:64])
                                               for n in picks)))


# ------------------------------------------------------------------- main


def main(argv=None):
    ap = argparse.ArgumentParser(description="lines of code over time, per seam (one PNG)")
    ap.add_argument("--repo", default=None, help="repo root (default: the git repo of the cwd)")
    ap.add_argument("--out", default=None, help="PNG path, relative to the repo root")
    ap.add_argument("--dpi", type=int, default=150)
    ap.add_argument("--no-plot", action="store_true", help="print the summary only")
    ap.add_argument("--subsample", type=int, default=1, help="every Nth bucket (fast preview)")
    ap.add_argument("--window", choices=("full", "push"), default="full",
                    help="per-seam panels over the full history (default) or the push alone")
    ap.add_argument("--quiet", action="store_true", help="no per-bucket progress")
    ap.add_argument("--explain", metavar="PATH", help="print how one file is classified")
    ap.add_argument("--rev", default="HEAD", help="revision for --explain")
    args = ap.parse_args(argv)

    try:
        repo = args.repo or git(os.getcwd(), "rev-parse", "--show-toplevel").strip()
    except RuntimeError as e:
        print("not a git repo: %s" % e, file=sys.stderr)
        return 2
    out = args.out or os.path.join(repo, ".tmp/loc_history.png")
    if not os.path.isabs(out):
        out = os.path.join(repo, out)

    if args.explain:
        explain(repo, args.explain, args.rev)
        return 0

    t0 = dt.datetime.now()
    samples, stats = collect(repo, subsample=max(1, args.subsample), quiet=args.quiet)
    print("read %d unique blobs (%.0f MiB) in %.1fs across %d samples"
          % (stats["blobs"], stats["bytes"] / 2**20, (dt.datetime.now() - t0).total_seconds(),
             stats["samples"]))
    summary(samples, stats)
    if not args.no_plot:
        path = render(samples, stats, out, dpi=args.dpi, window=args.window)
        print("wrote %s (%.0f KiB) in %.1fs"
              % (path, os.path.getsize(path) / 1024.0,
                 (dt.datetime.now() - t0).total_seconds()))
    return 0


if __name__ == "__main__":
    sys.exit(main())
