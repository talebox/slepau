#!/usr/bin/env python3
"""Doc citations resolve, and status banners carry a date.

A doc that lies is a bug (docs/best_practices.md §9), and the cheapest lie
is a pointer that moved. `docs/promises.toml` already proves the test half
for promises (`slepau/talebox/tests/it/promises.rs` reads `covers`, checks
the file exists and the name is in it); this is the same rule for the docs
themselves, plus paths and banner dates. `docs/ram.md`'s meta-pattern is
the reason it is a script and not a paragraph.

Four checks over `docs/*.md` at the top level and `AGENTS.md` — not
`docs/ui/` or `docs/tales/`, which carry their own conventions. Fenced
blocks are skipped by checks 1-3: an example is not a citation. Everything
is a read of the tree, so it is fast, local, no cargo and no network.

1. Path citations. A token is a citation when its first segment is a real
   top-level entry and it either ends in a known extension, ends in `/`,
   or (inside a code span) has two or more slashes; a `:N`/`:N–N` line
   suffix is stripped first. It resolves if the path exists — or, for a
   `.rs` token, if it is the Rust module file under the other layout
   (`x/conn.rs` where `x/conn/mod.rs` is the module). A brace group in a
   citation (`it/{first_boot.rs,node/mod.rs}`) is prose's shorthand for
   its members, and each member is checked (`expand`). That is the only
   alias: the tree's crate-relative shorthand (`common/socket.rs` for
   `common/src/socket.rs`) is *reported*, because `promises.toml` and the
   docs' own majority write paths from the repo root. Generated paths are
   named in ALLOW with a reason rather than papered over in the regex.

2. Test citations, `path:test_name`. The rule is promises.rs's: split at
   the first colon, resolve root-relative, and the file's text must contain
   the name. A name that is a line number (`x.js:33-35`) is a line
   reference, and `x.rs::item` is an item citation — neither is a test
   name, and both are the path check's business. A whole-file citation is
   check 1's.

3. Banners. Every `Status:` blockquote/list in a live doc must contain a
   `YYYY-MM-DD` *as a date* — a date inside a filename it cites
   (`docs/robustness_2026-09-06.md`) does not count, so a lag stays
   visible. `AGENTS.md`'s "Last swept against the tree" line must carry one
   too. Dated records are the named exception in RECORDS.

4. Fenced code blocks may not teach a guard shape `guard_scan.py` bans.
   The deleted `style.md` is the reason: a doc outlives its code, and a
   fence is invisible to the Rust gate, so a shape the tree refuses can go
   on being copied out of a doc for years. One shape and the same regex as
   `scripts/gates/guard_scan.py` — `.read()`/`.write()`/`.lock()` followed
   by `.unwrap()`/`.expect()` (`docs/best_practices.md` §4 is the rule) —
   over every `.md` under `docs/` at any depth and every crate readme
   (`readme.md`, any case); the same `raw guard:` marker on the shape's
   line or the line above is the one escape hatch, for a doc quoting the
   doctrine on purpose. `AGENTS.md` is not walked: it cites code rather
   than showing it, and the fence rule is about examples.

Prints `doc_cites OK` and exits 0 when clean; otherwise the list and a
non-zero exit. Run from the repo root: python3 scripts/gates/doc_cites.py .
"""
import glob, os, re, sys

# The one shape `scripts/gates/guard_scan.py` refuses, kept identical on
# purpose: a doc's fence and a `.rs` line are the same mistake.
SHAPE = re.compile(r"\.(?:read|write|lock)\s*\(\s*\)\s*\.(?:unwrap|expect)\s*\(")
# `.mush`/`.claude` are other checkouts of this tree (agent worktrees);
# the rest are build output. The same set guard_scan.py skips.
DOC_SKIP = {"target", "node_modules", ".git", "dist", ".tmp", "out", ".mush", ".claude"}
RAW_MARK = "raw guard:"

ROOT = sys.argv[1] if len(sys.argv) > 1 else "."
FILES = sorted(glob.glob(os.path.join(ROOT, "docs", "*.md")))
FILES.append(os.path.join(ROOT, "AGENTS.md"))

# Dated records: evidence at the commit they name, not live pointers. Their
# banner, their paths and their test names were true when written and are
# allowed to stay historical. Named per file, with the reason, so a new
# record has to be added deliberately and out loud.
RECORDS = {
	"docs/dedup_2026-08-30.md": "dated record: executed 2026-08-31",
}

# Paths a doc may name that a fresh tree legitimately does not have, keyed
# by exact path or by `/`-terminated prefix, one reason each. Generated and
# runtime output goes here; the pattern itself is not weakened for it.
ALLOW = {
	"target": "cargo output (never committed)",
	"web/dist": "`build web` output (never committed)",
	"web/common/optics/gen": "generated and gitignored: `optics render`",
	"app/src-tauri/icons": "generated and gitignored (app/.gitignore): `optics render` — the shell gate needs it before `app check` can run (docs/best_practices.md §8)",
	"slepau/lanli/src/bench/mod.rs": "Track C's bench is still open",
	"slepau/lanli/fixtures": "Track C's bench is still open",
	"keys/push.json": "auth's publication and the device registry beside it: the crates' default `keys/` paths (gitignored `**/keys/**`, never committed), which `config/dev.toml` moves to `.tmp/` in the dev lane, so a fresh tree has them only after a box has run",
	"keys/devices.json": "the device registry beside `push.json` — the same default `keys/` paths, gitignored `**/keys/**` and moved to `.tmp/` by `config/dev.toml`",
	"node": "a deployed box's data dir — the paths `config/talebox/prod.toml` names, produced at run time and never committed (the dev box's `node/` holds the folders, not the `.db.json` files)",
	# No `.tmp/…` entry: `TOKEN` never yields a dot-leading token (first char
	# in `[A-Za-z0-9_]`, no preceding `.`), so it would be dead config.
	# AGENTS.md's build-noise band says its `.tmp/` evidence is cited unchecked.
	# No `out/…` entry: `out/` is built output, but no citation reaches the
	# checker with it (every `out/…` mention is one segment deep, or follows a
	# path character, so `TOKEN` makes nothing of it), and a built tree has the
	# directory anyway. No `web/e2e/pixels`: the harness is tracked now, so its
	# citations resolve. No `pool/fed/doc.json`: no doc names it.
}

EXTS = {
	"rs", "toml", "md", "nu", "js", "ts", "svelte", "json", "sh", "py",
	"sql", "html", "css", "scss", "yaml", "yml", "lock", "txt", "conf",
	"nix", "service", "svg", "png", "db", "part", "iso", "sig",
}
# Roots come from the tree, plus the generated ones, so the answer does not
# change between a fresh checkout and a built one.
ROOTS = set(os.listdir(ROOT) if os.path.isdir(ROOT) else []) | set(ALLOW)

SPAN = re.compile(r"`([^`\n]+)`")
BRACES = re.compile(r"\{([^{}]*)\}")
# A line may not fan out without bound; four groups of three is already
# more citations than a sentence can carry.
BRACE_LIMIT = 32
# A repo-path token, not preceded by a path/URL character. The capture ends
# before a `:N`/`:N-N` suffix; trailing sentence punctuation is stripped in
# `paths_of`.
TOKEN = re.compile(
	r"(?<![\w/:@.~-])([A-Za-z0-9_][A-Za-z0-9_.@+-]*(?:/[A-Za-z0-9_.+-]+)+)"
	r"(?::\d+(?:[-\u2013]\d+)?)?"
)
TEST_SPAN = re.compile(r"^([^\s:]+\.(?:rs|js|ts|py|nu|sh)):(\S.*)$")
TEST_PROSE = re.compile(
	r"(?<![\w/:@.~-])([A-Za-z0-9_][\w.+-]*(?:/[\w.+-]+)*"
	r"\.(?:rs|js|ts|py|nu|sh)):([A-Za-z_][\w:]*)"
)
STATUS = re.compile(r"^(?:> )?\*{0,2}Status:")
DATE = re.compile(r"(?<![\w-])\d{4}-\d{2}-\d{2}(?![\w-])")
FENCE = "```"


def rel(path):
	return os.path.relpath(path, ROOT).replace(os.sep, "/")


def is_record(path):
	return rel(path) in RECORDS


def allowed(path):
	p = path.rstrip("/")
	for entry, why in ALLOW.items():
		a = entry.rstrip("/")
		if p == a or p.startswith(a + "/"):
			return why
	return None


def resolves(path):
	if ".." in path.split("/"):
		return False
	p = path.rstrip("/")
	full = os.path.join(ROOT, p)
	if path.endswith("/"):
		return os.path.isdir(full)
	if os.path.exists(full):
		return True
	# A Rust module: `client/conn.rs` is the module in `client/conn/mod.rs`
	# just as `client/conn/mod.rs` is.
	return path.endswith(".rs") and os.path.exists(
		os.path.join(ROOT, path[:-3], "mod.rs")
	)


def expand(line):
	"""The line with each `{a,b}` group written out once per member.

	Prose uses the brace form to name several paths at once
	(`it/{first_boot.rs,node/mod.rs}`); a citation is a path, and a member
	of the group is one. One level deep and bounded, so a line that braces
	wildly is still tokenized rather than exploded.
	"""
	out = [line]
	for _ in range(8):
		grown = []
		for text in out:
			m = BRACES.search(text)
			if not m:
				grown.append(text)
				continue
			for alt in m.group(1).split(","):
				grown.append(text[: m.start()] + alt.strip() + text[m.end():])
				if len(grown) > BRACE_LIMIT:
					return [line]
		out = grown
		if all(not BRACES.search(t) for t in out):
			break
	return out


def looks_like_path(tok, in_span):
	first, last = tok.split("/")[0], tok.split("/")[-1]
	if first not in ROOTS:
		return False
	ext = last.rsplit(".", 1)[-1].lower() if "." in last else ""
	if ext in EXTS or tok.endswith("/"):
		return True
	# Outside a code span an extensionless `a/b` is prose far more often
	# than a path (`read/write`, `slepau/sorcu` named as absent); inside
	# one, a deep token is deliberate.
	return in_span and tok.count("/") >= 2


def paths_of(line):
	"""The path citations on one line, brace groups written out."""
	out = []
	for text in expand(line):
		spans = [(m.start(1), m.end(1)) for m in SPAN.finditer(text)]
		for m in TOKEN.finditer(text):
			tok = m.group(1).rstrip(".,;:)]}")
			if not tok or "/" not in tok or tok in out:
				continue
			in_span = any(a <= m.start(1) and m.end(1) <= b for a, b in spans)
			if looks_like_path(tok, in_span):
				out.append(tok)
	return out


def doc_files(root):
	"""The files check 4 walks: every `docs/**/*.md`, every crate readme."""
	out = []
	for base, dirs, files in os.walk(os.path.join(root, "docs")):
		dirs[:] = [d for d in dirs if d not in DOC_SKIP]
		out += [os.path.join(base, f) for f in sorted(files) if f.endswith(".md")]
	for base, dirs, files in os.walk(root):
		dirs[:] = [d for d in dirs if d not in DOC_SKIP]
		out += [
			os.path.join(base, f)
			for f in sorted(files)
			if f.lower() == "readme.md"
		]
	return sorted(set(out))


def lines_of(path):
	"""The file's lines with fenced blocks blanked, as `(n, text)`."""
	out, fenced = [], False
	for n, line in enumerate(
		open(path, encoding="utf-8", errors="replace").read().split("\n"), 1
	):
		if line.lstrip().startswith(FENCE):
			fenced = not fenced
			continue
		if not fenced:
			out.append((n, line))
	return out


def banner(text, i):
	"""The banner that starts at `text[i]`: its blockquote, or its
	paragraph — a bare `Status:` with nothing after it owns the list below."""
	block = [text[i]]
	if text[i].lstrip().startswith(">"):
		j = i + 1
		while j < len(text) and text[j].lstrip().startswith(">"):
			block.append(text[j])
			j += 1
		return "\n".join(block)
	bare = text[i].strip().rstrip("*").endswith("Status:")
	j = i + 1
	while j < len(text):
		line = text[j]
		if line.strip() == "":
			k = j + 1
			while k < len(text) and text[k].strip() == "":
				k += 1
			if bare and k < len(text) and re.match(r"\s*[-*+] ", text[k]):
				block.append(line)
				j += 1
				continue
			break
		if line.startswith("#"):
			break
		block.append(line)
		j += 1
	return "\n".join(block)


bad_paths, bad_tests, bad_banners = [], [], []

for path in FILES:
	if not os.path.exists(path) or is_record(path):
		continue
	lines = lines_of(path)
	text = [t for _, t in lines]
	for i, (n, line) in enumerate(lines):
		for tok in paths_of(line):
			if allowed(tok) or resolves(tok):
				continue
			bad_paths.append((rel(path), n, tok))
		# Test citations: the span form is a whole citation, so a name with
		# spaces (a playwright title) survives; prose keeps a tight name.
		found = []
		for span in (m.group(1) for m in SPAN.finditer(line)):
			m = TEST_SPAN.match(span)
			# A name is a Rust ident or a playwright title; a digit, `::`
			# or `~` after the colon is a line/item reference instead.
			if m and re.match(r"[A-Za-z_]", m.group(2)):
				found.append((m.group(1), m.group(2)))
		spans = [(m.start(1), m.end(1)) for m in SPAN.finditer(line)]
		for m in TEST_PROSE.finditer(line):
			if any(a <= m.start(1) and m.end(2) <= b for a, b in spans):
				continue
			found.append((m.group(1), m.group(2)))
		for left, name in found:
			if "//" in left or left.startswith((".", "/")):
				continue
			left = left.rstrip(".,;:")
			if not os.path.exists(os.path.join(ROOT, left)):
				bad_tests.append((rel(path), n, left, name, "that file is gone"))
				continue
			body = open(
				os.path.join(ROOT, left), encoding="utf-8", errors="replace"
			).read()
			if name and name not in body:
				bad_tests.append((rel(path), n, left, name, "the name is not in it"))
		if STATUS.match(line) and not DATE.search(banner(text, i)):
			bad_banners.append(
				(rel(path), n, "the Status banner carries no YYYY-MM-DD")
			)
	if rel(path) == "AGENTS.md":
		swept = False
		for n, line in lines:
			if "Last swept against the tree" not in line:
				continue
			swept = True
			if not DATE.search(line):
				bad_banners.append(
					(
						rel(path),
						n,
						"'Last swept against the tree' carries no YYYY-MM-DD",
					)
				)
		if not swept:
			bad_banners.append(
				(
					rel(path),
					1,
					"no 'Last swept against the tree' line to date",
				)
			)

bad_shapes = []
for path in doc_files(ROOT):
	fenced, prev = False, ""
	for n, line in enumerate(
		open(path, encoding="utf-8", errors="replace").read().split("\n"), 1
	):
		if line.lstrip().startswith(FENCE):
			fenced, prev = not fenced, line
			continue
		if fenced:
			m = SHAPE.search(line)
			if m and RAW_MARK not in line and RAW_MARK not in prev:
				bad_shapes.append((rel(path), n, m.group(0)))
		prev = line

fail = 0
if bad_shapes:
	print(f"# Fenced code blocks teaching a banned guard shape ({len(bad_shapes)})")
	for f, n, txt in bad_shapes:
		print(
			f"{f}:{n}: fenced `{txt})` — guard_scan.py bans this shape; "
			"use rlock()/wlock()/mlock() (or mark the line `raw guard: …`)"
		)
	fail += len(bad_shapes)
if bad_paths:
	print(f"# Path citations that do not resolve ({len(bad_paths)})")
	for f, n, tok in bad_paths:
		print(f"{f}:{n}: `{tok}` is not in the tree")
	fail += len(bad_paths)
if bad_tests:
	print(f"# Test citations that do not resolve ({len(bad_tests)})")
	for f, n, left, name, why in bad_tests:
		print(f"{f}:{n}: `{left}:{name}` — {why}")
	fail += len(bad_tests)
if bad_banners:
	print(f"# Banners with no date ({len(bad_banners)})")
	for f, n, why in bad_banners:
		print(f"{f}:{n}: {why}")
	fail += len(bad_banners)
if fail:
	print(f"\ndoc_cites: {fail} finding(s) — a doc that lies is a bug.")
	sys.exit(1)
print("doc_cites OK")
