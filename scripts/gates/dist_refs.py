#!/usr/bin/env python3
"""Every hashed reference in `web/dist` resolves inside its own target folder
— or a deployed node serves a 404 nobody sees until a page calls it.

Parcel gives several targets one bundle by emitting it into only one of their
folders (the cross-target dedup `web/common/stores/registry.js` warns about),
and `scripts/build.nu`'s `heal_web_dist` copies the emitted file into every
target that names it. The heal is a fixpoint over a regex, so it only ever
sees the suffixes it was taught, and its failures are one advisory line among
dozens. The deployed release shipped exactly that hole: the deployed
`home.talebox.dev` shell asked for `emoji_index2_ba6c2796.db` — a `url:`
import (`web/common/comps/emoji_db/index.js`), deduped into `emojis/` only —
`shell/` never had it, and the picker died on `sql.js` reading an empty body
("RangeError: read past end"). Nothing failed; a person found it in a browser
console.

So this asks the served question instead: for every `.js`/`.html` file under
each target folder, take the hashed names it mentions and require each one to
exist **beside the file that asks for it**. Why the own folder and not the
dist: the loader resolves the name relative to itself, so a copy in a
sibling target is not a fix — it is the heal's job, and its absence here is
the bug.

The name is parsed, never constructed (the deployed build used `_` where this
host's Parcel uses `.`, and no rule of ours may assume the separator or the
hash), on the same suffix allowlist as the heal's regex — one list, two
languages, and a suffix that moves in one belongs in the other. The
extension is read as the whole token after the hash, so `x.<hash>.json` is
never read as `x.<hash>.js`. A reference no target holds at all is prose in
a JS string as often as it is a Parcel bug, so it is reported as its own
finding: it is still a 404 the browser would make, and a name that is truly
prose is a word to add to the allowlist, not a finding to silence here.

Prints `dist_refs OK (N hashed references, each in its own target)` and exits
0 when every reference resolves; in a tree with no `web/dist` it prints one
line saying so and exits 0, because a checkout between builds is not a lie
about the invariant. A finding is `<file>: references <name> — …` and the
exit is 1. Run from the repo root:

	python3 scripts/gates/dist_refs.py .
"""
import os, re, sys

# The heal's list (`scripts/build.nu`) exactly: what a `url:` import emits.
# This dist names js, css, png, svg, db and gif today; wasm, the fonts,
# webmanifest and media are the same kind of asset, and the heal copies all
# of them.
EXTS = frozenset(
	(
		"webmanifest", "woff2", "woff", "jpeg", "jpg", "json", "html",
		"wasm", "webm", "webp", "avif", "png", "gif", "svg", "ico",
		"css", "ttf", "otf", "eot", "mp3", "mp4", "vtt", "pdf", "js",
		"db",
	)
)
# Stem, hash, extension **taken whole**. Reading the extension as the token
# after the hash is what replaces a lookahead — `x.<hash>.json` ends on
# `json` and never on `js`, and `x.<hash>.pngx` falls out of the set instead
# of matching a name that is not there.
CAND = re.compile(r"[\w-][\w.-]*[._][0-9a-f]{8}\.([A-Za-z0-9]+)")


def main():
	root = sys.argv[1] if len(sys.argv) > 1 else "."
	dist = os.path.join(root, "web", "dist")
	if not os.path.isdir(dist):
		print("dist_refs: web/dist is absent — nothing to resolve (run `build web`)")
		return 0

	# Every folder Parcel wrote for a target. A reference held here but not in
	# the asking folder is the healable case; held nowhere is the other one.
	targets = sorted(
		e for e in os.listdir(dist) if os.path.isdir(os.path.join(dist, e))
	)
	held = {}
	for target in targets:
		for dirpath, _, names in os.walk(os.path.join(dist, target)):
			for name in names:
				held.setdefault(name, []).append(dirpath)

	findings, refs = [], 0
	for target in targets:
		for dirpath, _, names in os.walk(os.path.join(dist, target)):
			for name in names:
				if not name.endswith((".js", ".html")):
					continue
				path = os.path.normpath(os.path.join(dirpath, name))
				src = open(path, encoding="utf-8", errors="replace").read()
				for m in CAND.finditer(src):
					if m.group(1) not in EXTS:
						continue
					ref = m.group(0)
					refs += 1
					if os.path.exists(os.path.join(dirpath, ref)):
						continue
					where = [
						os.path.normpath(d) for d in held.get(ref, []) if d != dirpath
					]
					findings.append((path, ref, where))

	if not refs:
		print(f"dist_refs: web/dist holds no hashed reference to resolve ({len(targets)} target folders)")
		return 0
	if findings:
		for path, ref, where in findings:
			if where:
				print(
					f"{path}: references {ref}, which its own folder does not hold "
					f"(it is in {', '.join(sorted(set(where)))}) — heal_web_dist should "
					"have copied it, and the deployed loader resolves only beside itself."
				)
			else:
				print(
					f"{path}: references {ref}, which no target holds — a 404 on the "
					"served bundle, and nothing to heal from."
				)
		print(
			f"\n{len(findings)} hashed reference(s) in web/dist do not resolve in the "
			"folder that asks for them. A deployed node serves this bundle as-is: the "
			"file 404s and the feature that calls it dies. Rebuild with "
			"`nu -c 'source scripts/source.nu; build web'` — and if the heal still "
			"cannot find the name, it is `scripts/build.nu`'s suffix list and the "
			"heal's own `no target holds it` line that need the fix."
		)
		return 1
	print(f"dist_refs OK ({refs} hashed references, each in its own target)")
	return 0


if __name__ == "__main__":
	sys.exit(main())
