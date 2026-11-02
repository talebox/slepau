#!/usr/bin/env python3
"""Pins `scripts/gates/dist_refs.py` — the lane the deployed 404 wanted.

The heal in `scripts/build.nu` copies a hashed bundle into every target that
names it, and until a `url:` import cost a release it only knew `.js` and
`.css`: `emoji_index2.<hash>.db` stayed in `emojis/`, the `shell/` island
asked for it beside itself, and the picker died on an empty body. The gate
must refuse exactly that, and must not refuse what is fine:

  * every reference beside its own file → exit 0, and the count is said;
  * a name held by another target only → exit 1, naming the file, the name
    and the folder that holds it (the heal's job, undone);
  * the deployed spelling — `name_<hash>.ext` — is read the same as this
    host's `name.<hash>.ext`, because the gate must never assume the
    separator;
  * a name no target holds is a finding too (a 404 either way), and says it
    cannot be healed;
  * `x.<hash>.json` is not read as `x.<hash>.js` (the boundary);
  * no `web/dist` at all → exit 0 with one line saying so, not silence;
  * a `.br` sibling of a reference is not itself a reference.

Fixtures are throwaway trees under the system temp dir, shaped like a dist
(`web/dist/<target>/…`). Nothing imports the gate: it is exercised through
the same interface `agent guards` and `build web` use — argv, stdout, exit
code.

	python3 scripts/gates/test_dist_refs.py
"""
import os, shutil, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "dist_refs.py")

ROOTS, CASES = [], []


def fixture(files):
	root = tempfile.mkdtemp(prefix="dist_refs_")
	ROOTS.append(root)
	for rel, text in files.items():
		full = os.path.join(root, rel)
		os.makedirs(os.path.dirname(full) or root, exist_ok=True)
		with open(full, "w", encoding="utf-8") as f:
			f.write(text)
	return root


def case(name, files, code, *needles, absent=()):
	run = subprocess.run(
		[sys.executable, GATE, fixture(files)], capture_output=True, text=True
	)
	bad = (
		run.returncode != code
		or any(n not in run.stdout for n in needles)
		or any(n in run.stdout for n in absent)
	)
	print(f"{'FAIL' if bad else 'ok  '} {name}")
	if bad:
		print(f"     wanted exit {code} and {needles!r}; got exit {run.returncode}")
		for line in run.stdout.splitlines():
			print(f"     | {line}")
	CASES.append(not bad)


def main():
	# The name the deployed browser asked for, underscore and all: the gate
	# parses it out of the bundle, so both spellings must be one case.
	db = "emoji_index2.ba6c2796.db"
	db_deployed = "emoji_index2_ba6c2796.db"
	island = 'import"u">;x="%s";function e(){}' % db

	case(
		"everything resolves beside its file: exit 0 and the count is said",
		{
			"web/dist/emojis/island.b04b1e4a.js": island,
			"web/dist/emojis/emoji_index2.ba6c2796.db": "",
			"web/dist/shell/island.b04b1e4a.js": island,
			"web/dist/shell/emoji_index2.ba6c2796.db": "",
			"web/dist/shell/emoji_index2.ba6c2796.db.br": "",
		},
		0,
		"dist_refs OK",
		"2 hashed references",
	)
	case(
		"a db held only by another target fails, naming it and its holder",
		{
			"web/dist/emojis/island.b04b1e4a.js": island,
			"web/dist/emojis/emoji_index2.ba6c2796.db": "",
			"web/dist/shell/island.b04b1e4a.js": island,
		},
		1,
		"web/dist/shell/island.b04b1e4a.js: references " + db,
		"web/dist/emojis",
		"heal_web_dist should have copied it",
	)
	case(
		"the deployed `_` spelling is the same finding",
		{
			"web/dist/emojis/island.b04b1e4a.js": 'x="%s"' % db_deployed,
			"web/dist/emojis/emoji_index2_ba6c2796.db": "",
			"web/dist/shell/island.b04b1e4a.js": 'x="%s"' % db_deployed,
		},
		1,
		"web/dist/shell/island.b04b1e4a.js: references " + db_deployed,
	)
	case(
		"a name no target holds is a finding, and says so",
		{
			"web/dist/shell/island.b04b1e4a.js": 'see "map.0badc0de.png" for the map',
			"web/dist/shell/shell.4b0b0f69.js": "",
		},
		1,
		"references map.0badc0de.png, which no target holds",
		"nothing to heal from",
	)
	case(
		"`json` is not read as `js`: the boundary holds",
		{
			"web/dist/shell/app.ba5eba11.js": 'x="i18n.0123abcd.json"',
			"web/dist/shell/i18n.0123abcd.json": "",
			"web/dist/shell/i18n.0123abcd.js": "",
		},
		0,
		"dist_refs OK",
		# the `_` in `i18n_0123abcd.js` never appears: `json` is not cut to `js`
		absent=("0123abcd.js",),
	)
	case(
		"no web/dist at all is one line and exit 0, not silence",
		{"README": "a checkout between builds"},
		0,
		"web/dist is absent",
	)
	case(
		"an html page's hashed reference is read too",
		{
			"web/dist/login/index.html": '<link rel="icon" href="login.93081ea9.svg">',
			"web/dist/login/login.93081ea9.svg": "",
		},
		0,
		"dist_refs OK",
		"1 hashed reference",
	)

	failed = CASES.count(False)
	for root_dir in ROOTS:
		shutil.rmtree(root_dir, ignore_errors=True)
	if failed:
		print(f"\n{failed}/{len(CASES)} dist_refs case(s) failed.")
		sys.exit(1)
	print(f"\ndist_refs tests OK ({len(CASES)} cases)")


if __name__ == "__main__":
	main()
