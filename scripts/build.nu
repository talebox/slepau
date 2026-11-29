#!/bin/nu

# Release artifacts. The web dist first, then the one binary that bakes it in.

use env.nu *
use optics.nu *

# ── the generated inputs a fresh checkout (or worktree) has none of ────
#
# Every one is gitignored — correctly, it is output — so a clean worktree
# used to mean eight agents hand-copying the same four things out of the
# developer's main checkout. Each lane that reads one calls its `ensure_*`
# first instead, and a generator that fails *ends the command*: a missing
# input is a red lane, never a note.

# Runs an *external* generator, keeping its transcript for a failure only,
# and stops the command on a non-zero exit. `what` is the whole sentence the
# failure gets — it names the step and where its output belongs. An internal
# command (`optics render`) is called directly instead: `complete` cannot
# wrap one, and its own `error make` already ends the command.
def generate [what: string, run: closure] {
	print $"($what)…"
	let r = (do $run out+err>| complete)
	if ($r.stdout | is-not-empty) { print --no-newline $r.stdout }
	if $r.exit_code != 0 {
		let err = ($r.stderr | str trim)
		if ($err | is-not-empty) { print --stderr $err }
		error make --unspanned {msg: $"($what) failed"}
	}
}

# `web/node_modules`: what every Parcel build and the web test suite (the
# Svelte compiler rides it) resolve against. Frozen to `web/yarn.lock`, so a
# clean worktree gets the versions the tree pins or the lane goes red.
export def ensure_web_deps [] {
	if ("web/node_modules" | path exists) { return }
	generate "web/node_modules is missing — yarn install --frozen-lockfile" {||
		cd web
		^yarn install --frozen-lockfile
	}
}

# `web/common/optics/gen` (every page's icons and manifests), `app/src-tauri/icons`
# (the shell's `generate_context!` reads icons/icon.png before cargo can compile
# at all) and **the Android TV banner the manifest points at**: all three are
# `optics render`'s output and none of them is committed. The banner was the
# one nobody asked about, so a regenerated `src-tauri/gen/android` (an `android
# init`, a cleaned tree) lost it while the other two still existed — and the
# APK then died at the far end of a build, in AAPT: `resource drawable/banner
# not found`. A missing output is the answer to "is there anything to render",
# so ask about all of them, and only about the banner where there is an Android
# project to build.
const OPTICS_OUT = ["web/common/optics/gen" "app/src-tauri/icons/icon.png"]
const OPTICS_BANNER = "app/src-tauri/gen/android/app/src/main/res/drawable-xhdpi/banner.png"

# What `optics render` owes this checkout: nothing on a rendered tree, and the
# list of missing paths otherwise.
export def optics_owed []: nothing -> list<string> {
	let android = (("app/src-tauri/gen/android" | path exists))
	$OPTICS_OUT
		| append (if $android { [$OPTICS_BANNER] } else { [] })
		| where {|p| not ($p | path exists) }
}

export def ensure_optics [] {
	let owed = (optics_owed)
	if ($owed | is-empty) { return }
	# The tools `optics render` drives; a missing one is a starved machine, not
	# a missing input to fetch.
	for tool in [rsvg-convert magick] {
		if (which $tool | is-empty) {
			error make --unspanned {msg: $"optics render needs ($tool) on PATH"}
		}
	}
	print $"($owed | str join ', ') missing — optics render…"
	optics render
	let still = (optics_owed)
	if not ($still | is-empty) {
		error make --unspanned {msg: $"optics render left ($still | str join ', ') missing — see its words above"}
	}
}

# The cross-language fixtures, consumed by `web/common/utils/diff.test.js` and
# `web/apps/auth/invite_blob.test.js`. Each is written by the Rust test that
# owns the other side of the contract (`generate_js_fixtures`); the filter is
# that test's whole name, so nothing else in the crate runs here.
const DIFF_FIXTURE = "web/tests/fixtures/diffs.json"
const INVITE_FIXTURE = "web/tests/fixtures/invite.json"

export def ensure_js_fixtures [] {
	if ($DIFF_FIXTURE | path exists) and ($INVITE_FIXTURE | path exists) { return }
	load_env_dev
	if not ($DIFF_FIXTURE | path exists) {
		generate "web/tests/fixtures/diffs.json is missing — cargo test -p common generate_js_fixtures" {||
			cargo test -p common generate_js_fixtures --quiet
		}
	}
	if not ($INVITE_FIXTURE | path exists) {
		generate "web/tests/fixtures/invite.json is missing — cargo test -p auth generate_js_fixtures" {||
			cargo test -p auth generate_js_fixtures --quiet
		}
	}
	# A filter that matched no test, or a generator that wrote nothing, is the
	# silent skip this lane exists to refuse.
	if not (($DIFF_FIXTURE | path exists) and ($INVITE_FIXTURE | path exists)) {
		error make --unspanned {msg: "the JS fixtures are still missing after their generators ran"}
	}
}

# The `profile`/`build_args` pair every lane derives from one `--release`
# flag — cargo's profile directory name and the args that select it, in one
# place (docs/dedup_2026-08-30.md 2.7).
export def cargo_profile [release: bool]: nothing -> record {
	if $release { {profile: "release", args: ["--release"]} } else { {profile: "debug", args: []} }
}

# The slepau the one binary carries beyond the plain core, plus the search a
# person expects in its tool list. `progra` is Cargo-optional (the core does
# not need it) but **front-routed**: dacru dials `/progra/repos/bundle`, so a
# node built without it 502s its own pages. `web-search` is tavla's 50-engine
# metasearch (`slepau/tavla/Cargo.toml`), which a node's user expects to find
# in the tool list. Both are the shipped default — `build node` (what
# `release publish` seals) and the dev lanes carry them; the cargo default
# stays bare, so a bare `cargo build --workspace` (every cold agent build)
# skips `searxng-rs`'s second HTTP/TLS stack. Pass `--features ''` for that
# build.
#
# **`lanli` left this list with the listener** (`docs/lanli.md`):
# the loop is a kurji task now, so there is no lanli service to carry and no
# `lanli` cargo feature on talebox at all — `--features lanli` is a build
# error, not a narrower box.
#
# `samn` and `zarci` are the next step of the same bargain and are **not**
# here (routes.toml marks them `optional`): a family node has no radio and
# no store, so `build node` skips them — and `--features samn` forwards to
# samn's own `samn/radio` (`slepau/samn/Cargo.toml`), making the build that
# asks for the antenna the only one that compiles `linux-embedded-hal`.
export const NODE_FEATURES = "progra,web-search"

# Where `build node` / `build dacru` leave their artifact dirs, keyed on the
# bare/host build having no suffix (docs/dedup_2026-08-30.md 1.6). release.nu
# asks here rather than re-deriving, so a convention change can't build a
# binary and then fail to find it — or seal a stale one.
export def node_out_dir [target: string = ""]: nothing -> string {
	if $target == "" { "out/bin_node" } else { $"out/bin_node_($target)" }
}

export def dacru_out_dir [target: string = ""]: nothing -> string {
	if $target == "" { "out/bin_dacru" } else { $"out/bin_dacru_($target)" }
}

# **Where a release's node row points**, and where its seed is written.
#
# `build node` leaves a bare binary; the seed is a *copy* of it with the
# container on its tail — `<bare>.seeded`, beside it — and never the bare
# file itself. So the build is an input: byte-identical from one publish to
# the next, and a second publish overwrites the copy from it instead of
# growing anything (`docs/talebox_release.md`, "The seed"). One spelling,
# asked by `build node --seed`, `release publish` and its dry run, so the
# artifact row cannot name a file the seed step did not write.
export def seeded_binary [bare: string]: nothing -> string { $"($bare).seeded" }

# The production web bundles, into `web/dist` — the canonical UI every
# downstream reads (the rendered nginx roots, `build node`'s embed, the
# Tauri shell's `app/dist`). `web/package.json` targets `dist_watch` (the
# dev HMR lane); this is the one-off that retargets `distDir` to `dist`,
# because `--dist-dir` can't override a per-target `distDir`. Skipped when
# `web/dist` **and a finished build's own mark** both say so: a no-op rebuild
# still costs ~5s and cascades into `app_dist` + a cargo rebuild, and the mtime
# test alone shipped a node with no `shell.html` (2026-11-02 — a dist left over
# from an older build is newer than every source it is not made of). The skip
# asks the stamp this function writes as its *last* act (`web/.dist_stamp`,
# carrying the target list a build really finished) and that every one of those
# targets still holds a page. A build killed mid-flight leaves no stamp.
#
# The default set is `web/targets.js`'s: every target but the demo-only ones
# (`zarci`, a store nothing uses yet). `--all` carries them, which is the
# demo road — `dev node --features samn,zarci` asks for it. The skip is
# conditional on that too, so a default build of a dist carrying the store
# rebuilds without it (and vice versa) rather than calling it up to date.
#
# Env: `load_env` only — the UI build consumes REGEX_* (regex.toml) and
# APP_VERSION/APP_BUILD_TIME, full stop. The service config `load_env_prod`
# would set — the box's home and the keys and pools under it
# (docs/data_dir.md) — is irrelevant to parcel, so it is wrong here: it would
# load config the build never reads. Calling
# this from a dev or stack flow is therefore safe — nothing flavor-specific
# leaks into `$env`.
# The island lint (web/lint_islands.js): a cross-island <Link>/navigate()
# is still worth a line — one `file:line: what — rule` per finding — but it
# no longer blanks a page (the shell swaps on the URL moving), so the lint
# is **advisory**: it prints and exits 0, and a finding does not stop the
# build. Only node itself failing (a crash, a missing toolchain) does.
# `yarn test` runs the same lint (web/lint_islands.test.js).
def lint_islands [] {
	let run = (^node web/lint_islands.js out+err>| complete)
	if $run.exit_code != 0 {
		if ($run.stdout | is-not-empty) { print ($run.stdout | str trim) }
		if ($run.stderr | is-not-empty) { print --stderr ($run.stderr | str trim) }
		error make --unspanned {msg: "The island lint didn't run — node's own words above."}
	}
}

export def "build web" [--all] {
	load_env
	# The two inputs a clean worktree has none of, before anything reads them:
	# node_modules (Parcel, and the Svelte compiler), and optics/gen + the app
	# icons. Both are gitignored output, so the lane generates them.
	ensure_web_deps
	ensure_optics
	lint_islands

	# Who rides: the default targets, or every one with `--all` (`web/targets.js`
	# is the one list). A dist already carrying the store is not "up to date"
	# for a default build, and one without it is not up to date for `--all`.
	let names = (^node web/targets.js ...(if $all { [--all] } else { [] }) --names
		| str trim | split row " ")
	if ($names | is-empty) {
		error make --unspanned {msg: "build web: web/targets.js named no targets"}
	}
	let want_store = ("zarci" in $names)
	# the finished build's own mark, beside the dist it describes (and outside it:
	# the dist's files are embedded into the node binary, and a stamp is not a page)
	let stamp = "web/.dist_stamp"

	if ("web/dist" | path exists) {
		let newest_src = ([(glob web/apps/**/*) (glob web/common/**/*)] | flatten
			| where ($in | path type) == file
			| each { ls -l $in | get modified | first }
			| sort
			| last)
		let dist_built = (ls -af web/dist | get modified | sort | last)
		let have_store = ("web/dist/zarci" | path exists)
		# …and a build said it finished, for this very target list, with a page
		# inside each of its targets
		let marked = ($stamp | path exists) and (((open $stamp) | str trim) == ($names | str join " "))
		let pages = ($names | all {|t| (glob $"web/dist/($t)/*.html" | is-not-empty) })
		if $marked and $pages and (($dist_built | into datetime) >= ($newest_src | into datetime)) and ($want_store == $have_store) {
			# "Up to date" is a claim about sources, and the heal is in *this*
			# file: a dist built by an older heal is untouched by every source
			# mtime and still 404s (the emoji index). Cheap as the gate is, it
			# is what tells the two apart — a dist it refuses is rebuilt rather
			# than served to a release.
			if (^python3 scripts/gates/dist_refs.py . | complete).exit_code == 0 {
				print "web/dist is up to date."
				return
			}
			print "web/dist is newer than its sources but not servable — rebuilding it."
		}
	}
	rm -rf web/dist web/.prod_build
	# no stamp while nothing has been built: a run that dies from here is not fresh
	rm -f $stamp
	mkdir web/.prod_build

	# Symlink source, deps, and config into the temp project.
	for f in [apps common deps node_modules .parcelrc .terserrc] {
		if ($"web/($f)" | path exists) {
			^ln -s $"../($f)" $"web/.prod_build/($f)"
		}
	}

	# Generated package.json: distDir → ../dist/<target> (--dist-dir can't
	# override per-target distDir, so this is the only way). Only the targets
	# `names` named, so the default bundle simply has no zarci entry to build.
	let pkg = (open web/package.json)
	mut targets = {}
	for key in $names {
		$targets = ($targets | upsert $key ($pkg.targets | get $key | update distDir $"../dist/($key)"))
	}
	$pkg | upsert targets $targets | to json | save -f web/.prod_build/package.json

	cd web/.prod_build
	try {
		^../node_modules/.bin/parcel build --public-url /web --no-source-maps --no-cache
	} catch {|err|
		cd ../..
		rm -rf web/.prod_build
		error make {msg: $"Parcel build failed: ($err)"}
	}
	cd ../..
	rm -rf web/.prod_build
	heal_web_dist
	# The heal above is advisory by nature — it skips what it cannot copy — and
	# the deployed 404 that cost the emoji picker shipped under a heal message
	# nobody read. This is the same question asked as a gate: every hashed
	# reference a target's js/html names must exist in that same folder, or the
	# build is not a bundle anyone can serve.
	^python3 scripts/gates/dist_refs.py .
	# chunk's build script watches this file as the proxy for "the bundle may
	# have appeared" — a `rerun-if-changed` on `web/dist/...` itself would be
	# always-dirty until the bundle exists, which costs every dev checkout a
	# chunk + talebox relink per cargo command (21 s, measured 2026-09-16).
	# This touch is what flips the page chunk bakes from the placeholder to
	# the real bundle.
	touch slepau/chunk/page.placeholder.html
	# **The mark of a finished build** — the last thing this function does, and the
	# only thing that may call this dist fresh (see the header). The target list
	# travels in it: a default build of a dist carrying the store is still not up
	# to date for `--all`.
	$names | str join " " | save --force $stamp
	print "web/dist built."
}

# Parcel sometimes emits a bundle two targets share into only one of their
# folders (the cross-target dedup `web/common/stores/registry.js` warns
# about): every other target then 404s on a file its own loader references.
# Hashed names are content-addressed, so copying the emitted one in is
# byte-exact — and looped to a fixpoint, because the copy can carry hashed
# references of its own.
#
# **A reference is any hashed asset, not just a script or a stylesheet.** A
# `url:` import (`import db_url from "url:./emoji_index2.db"`,
# `web/common/comps/emoji_db/index.js`) is emitted as a hashed asset and is
# deduped across targets exactly like a chunk — and the emoji index is the
# one this lane learned the hard way: the deployed shell's
# `island.b04b1e4a.js` asked for `emoji_index2.<hash>.db` beside itself, no
# such file was ever copied there, and the picker died on sql.js reading an
# empty body ("read past end"). So the name is *parsed out of the bundle*,
# never constructed, and matched on the suffixes Parcel emits for an asset:
# what this dist references today (js, css, png, svg, db, gif) plus the ones
# a `url:` import obviously produces (wasm, the fonts, webmanifest, media).
# The `<stem>[._]<8 hex>` spelling is both: this host's Parcel writes
# `emoji_index2.ba6c2796.db`, the deployed build wrote
# `emoji_index2_ba6c2796.db`, and a lane that knew only one separator would
# miss exactly the release it is meant to heal. The extensions go
# longest-first and the match must end on a non-word character: `json` is
# never read as `js`, and `x.<hash>.pngx` is not a name at all rather than a
# copy attempt on a file that does not exist.
#
# A name no target holds is prose in a JS string as often as it is a parcel
# bug — it cannot be copied from anywhere — so it stays reported and skipped.
# `scripts/gates/dist_refs.py` is the lane that counts those and refuses a
# dist where any hashed reference would 404; `build web` runs it below, so
# the report above is a hint and the gate is the refusal.
def heal_web_dist [] {
	mut passes = 0
	loop {
		mut copied = 0
		for dir in (glob web/dist/* | where {|p| ($p | path type) == "dir" }) {
			let refs = (
				glob $"($dir)/*.{js,html}"
				| each {|f|
					open --raw $f
					# A stem may carry dots (`mermaid.core.<hash>.js`) and the
					# hash may be joined by `.` or `_`; the extensions go
					# longest-first and the match ends on a boundary, so `json` is
					# never read as `js`.
					| parse --regex '(?<name>[\w-]+(?:\.[\w-]+)*[._][0-9a-f]{8}\.(?:webmanifest|woff2|woff|jpeg|json|jpe?g|html|wasm|webm|webp|avif|png|gif|svg|ico|css|ttf|otf|eot|mp3|mp4|vtt|pdf|js|db))(?<end>[^A-Za-z0-9]|$)'
					| get name
				}
				| flatten | uniq
			)
			for name in $refs {
				if ($"($dir)/($name)" | path exists) { continue }
				let found = (glob $"web/dist/*/($name)")
				if ($found | is-empty) {
					print $"[web] ($dir | path basename)/ references ($name), which no target holds — a real parcel bug, not healable."
					continue
				}
				let src = ($found | first)
				cp $src $"($dir)/($name)"
				if ($"($src).br" | path exists) { cp $"($src).br" $"($dir)/($name).br" }
				print $"[web] healed ($dir | path basename)/($name) — parcel emitted it only in ($src | path dirname | path basename)/."
				$copied += 1
			}
		}
		$passes += 1
		if $copied == 0 or $passes > 5 { break }
	}
}

# The node: one file, web dist baked in, [`NODE_FEATURES`] carried
# (`--features` defaults to it), and — with `--seed` — the release's own
# apps inside the file, so a box founded from it serves them from the
# first second with nothing published (`docs/talebox_release.md`, "The
# seed").
#
#   build node                                          # this host
#   build node --target armv7-unknown-linux-gnueabihf
#   build node --features ''                            # bare, feature-off check
#   build node --seed [apk:android:out/talebox.apk desktop:x86_64-unknown-linux-gnu:out/talebox-app.pkg.tar.zst]
#
# `--seed` is a list of `<kind>:<target>:<path>` specs (the spelling
# `release publish --artifact` uses), one per carried artifact; it refuses
# a `node` spec, because a binary cannot contain its own final digest. It
# needs the release root secret, and it writes no channel head — `release
# publish` lands that. The seed lands on a **sibling** (`seeded_binary`):
# the build is never appended to, so a rebuild is never a half-seeded file,
# and a second run overwrites the sibling rather than stacking a seed on the
# one already there.
export def "build node" [
	--target: string = ""
	--features: string = $NODE_FEATURES
	--seed: list<string> = []
	--channel: string = "stable"
	--notes: string = ""
] {
	load_env_prod

	# `build web` is skip-if-newer, so this is a no-op when the dist is
	# fresh — and when it isn't, rebuilding here beats embedding a stale
	# bundle (the old `path exists` guard couldn't tell the difference).
	build web
	# include_bytes! wants absolute paths, and cargo runs build.rs from the
	# crate dir
	$env.WEB_DIST_EMBED = $"(pwd)/web/dist"

	mut feats = "embed-web"
	if $features != "" { $feats = $"($feats),($features)" }
	mut args = [--release --bin talebox --features $feats]
	let dir = (node_out_dir $target)
	if $target != "" { $args = ($args | append [--target $target]) }

	mkdir $dir
	cargo build -Zunstable-options --artifact-dir $dir ...$args
	let binary = $"($dir)/talebox"

	if ($seed | is-not-empty) {
		# **The build is an input.** The seed goes on a *copy* of it, beside
		# it: the file cargo just wrote stays byte-identical, the copy is
		# written fresh from it, and a sibling an earlier run left behind is
		# overwritten rather than grown.
		let seeded = (seeded_binary $binary)
		cp $binary $seeded
		# `pool release …` is release.nu's shim, spelled here because
		# release.nu is the file that uses this one — one cargo line is
		# cheaper than the cycle.
		mut seed_args = [release seed --channel $channel --version $env.APP_VERSION --append-to $seeded]
		if $notes != "" { $seed_args = ($seed_args | append [--notes $notes]) }
		for spec in $seed { $seed_args = ($seed_args | append [--artifact $spec]) }
		cargo run --quiet --release --bin pool -- ...$seed_args
		print $"The node binary is ($binary), bare — and ($seeded) carries its release: ($seed | length) artifact\(s)."
		return
	}
	print $"The node binary is ($binary) — one file."
}

# The filesystem door: one binary too, and no web dist to bake in.
#
#   build dacru
#   build dacru --target aarch64-unknown-linux-gnu
export def "build dacru" [--target: string = ""] {
	load_env_prod

	mut args = [--release --bin dacru]
	let dir = (dacru_out_dir $target)
	if $target != "" { $args = ($args | append [--target $target]) }

	mkdir $dir
	cargo build -Zunstable-options --artifact-dir $dir ...$args
	print $"The filesystem door is ($dir)/dacru — one file."
}
