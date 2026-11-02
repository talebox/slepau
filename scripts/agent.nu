#!/bin/nu

# Commands for coding agents. Same work as the dev wrappers, but the output
# is plain — no color, no progress bars — and shaped to stay small while
# keeping compile errors and failure details. Warnings are dropped unless
# asked for (`--warnings`). Deliberately absent from `commands`' index
# (help.nu's FAMILIES): a dev types the dev wrappers.

use env.nu *
use nginx.nu *
use build.nu *
use atlas.nu *

# The dev env plus plain output, whatever the shell looks like. Agents hold
# a pty, so tty detection (cargo's, libtest's, chalk's) colors for them.
def --env agent_env [] {
	load_env_dev
	no_incremental
	cap_tokio_workers
	$env.CARGO_TERM_COLOR = "never"
	$env.CARGO_TERM_PROGRESS_WHEN = "never"
	$env.NO_COLOR = "1"
	$env.FORCE_COLOR = "0"
}

# Runs cargo with JSON diagnostics and re-renders only what matters: rustc
# *errors*, cargo's own errors, and any raw (test) output. Warnings never
# reach the transcript — filtering here is what keeps the build cache shared
# with the dev's (`RUSTFLAGS=-Awarnings` would refingerprint every crate).
# Exits the shell with cargo's own code on failure — these run in `nu -c`,
# where that is the shell's last act anyway.
def cargo_errors [args: list<string>] {
	let run = (cargo ...$args out+err>| complete)
	let out = ($run.stdout | lines | each {|line|
		let msg = (try { $line | from json } catch { null })
		if ($msg | describe | str starts-with "record") and $msg.reason? != null {
			# A cargo message. Only failed diagnostics are worth the space.
			if $msg.reason == "compiler-message" and ($msg.message.level | str contains "error") {
				$msg.message.rendered | str trim --right --char "\n"
			}
		} else if $line =~ '^(warning|note: to see what the problems were)' {
			# cargo's stderr summaries ("`common` (lib) generated 2 warnings",
			# the future-incompat note) — noise without the diagnostics above.
		} else {
			$line
		}
	} | compact | str join "\n" | str trim)
	if ($out | is-not-empty) { print $out }
	if $run.exit_code != 0 { exit $run.exit_code }
}

# The line every `agent *` command ends on, and the rule in front of it:
# success is stated (`check OK`), failure is the command's own transcript
# and code — never an `OK` after something that didn't. The external runs
# through `complete` so its exit code is read directly; a plain external
# call in a nu script does not update `$env.LAST_EXIT_CODE` (0.115), so it
# cannot answer that question.
def ok_when [label: string, run: closure] {
	let r = (do $run out+err>| complete)
	if ($r.stdout | is-not-empty) { print --no-newline $r.stdout }
	if $r.exit_code != 0 { exit $r.exit_code }
	print $label
}

# `cargo check` — the workspace, or one package. Prints `check OK (what)`
# when it passes; failures keep their full detail. `--warnings` shows the
# full cargo output, warnings included.
#
# **Warnings are only as fresh as the compile**: cargo re-emits none for a
# crate it does not rebuild, so a `--warnings` run over a warm cache is
# silent whatever the code says (review Q11). Touch the file, or
# `cargo clean -p <pkg>`, when the warnings themselves are the question.
export def "agent check" [package?: string, --warnings] {
	agent_env
	let pkg = if ($package | is-empty) { ["--workspace"] } else { ["-p" $package] }
	let what = if ($package | is-empty) { "workspace" } else { $package }
	if $warnings {
		ok_when $"check OK \(($what)\)" { cargo check ...$pkg }
	} else {
		cargo_errors [check ...$pkg --quiet --message-format json]
		print $"check OK \(($what)\)"
	}
}

# The features a package's suite needs that the manifest default does not
# carry. samn's whole lib — and every one of its tests — sits behind `radio`
# (`slepau/samn/Cargo.toml`): a bare `cargo nextest run -p samn` compiles an
# empty crate, runs 0 tests and exits 0, a green lane over nothing, which is
# worse than no lane at all. Same spelling as `dev up`'s `samn/radio`.
def test_features [package: string]: nothing -> list<string> {
	match $package {
		"samn" => [--features radio]
		_ => []
	}
}

# `cargo nextest` — the workspace, or one package, or one module of it:
# `agent test`, `agent test common`, `agent test talebox first_boot::`.
# One process per test (docs/testing.md): a suite cannot share a process's
# state by accident, and a deadlocked test is killed and named on
# `.config/nextest.toml`'s clock instead of holding the run. Compile errors
# come through the JSON filter; nextest's own transcript is kept for
# failures. The doctests nextest doesn't run are run after — workspace and
# package scopes only, since a filter that names a module has no doctests
# to find. Ends `test OK (scope)` — the filter the run actually used, so a
# transcript of several runs can tell them apart. `--warnings` shows the
# full cargo output, warnings included.
export def "agent test" [package?: string, filter?: string, --warnings] {
	agent_env
	require_nextest
	let pkg = if ($package | is-empty) { ["--workspace"] } else { ["-p" $package] }
	let feats = if ($package | is-empty) { [] } else { test_features $package }
	let wanted = if ($filter | is-empty) { [] } else { [$filter] }
	let scope = if ($package | is-empty) { "workspace" } else if ($filter | is-empty) { $package } else { $"($package) ($filter)" }
	if ($package | is-empty) {
		# A workspace run carries one feature set, so a package's gated suite
		# is outside it — say so rather than let `test OK (workspace)` read
		# as "everything ran". Samn's is the one such suite in the tree.
		print "note: samn's suite is behind `radio` — a workspace run skips it; `agent test samn` carries the flag"
	}
	if $warnings {
		let build = (do { cargo test ...$pkg ...$feats --no-run } out+err>| complete)
		if ($build.stdout | is-not-empty) { print --no-newline $build.stdout }
		if $build.exit_code != 0 { exit $build.exit_code }
		let run = (do { cargo nextest run ...$pkg ...$feats --no-fail-fast ...$wanted } out+err>| complete)
		if ($run.stdout | is-not-empty) { print --no-newline $run.stdout }
		if $run.exit_code != 0 { exit $run.exit_code }
		doctests $pkg $wanted $feats
		print $"test OK \(($scope)\)"
	} else {
		# Compile first, through the JSON filter: nextest's own build output
		# is cargo's prose, and a compile error should read like one.
		cargo_errors [test ...$pkg ...$feats --no-run --quiet --message-format json]
		# One line before the long, captured run: a nextest pass prints
		# nothing until it ends, and silence over a real suite reads as a
		# wedge.
		print $"testing ($scope)…"
		quiet_run { cargo nextest run ...$pkg ...$feats --no-fail-fast ...$wanted }
		doctests $pkg $wanted $feats
		print $"test OK \(($scope)\)"
	}
}

# Runs a captured command for its exit code, keeping the transcript for
# failures only: nothing on success — the caller prints the one verdict
# line — and on failure the output minus bare `warning` lines, then the
# command's own code. The same promise `cargo_errors` keeps for the build,
# one level up (nextest's output is not JSON).
def quiet_run [run: closure] {
	let r = (do $run out+err>| complete)
	if $r.exit_code != 0 {
		let kept = ($r.stdout | lines | where {|line| $line !~ '^\s*warning' } | str join "\n" | str trim)
		if ($kept | is-not-empty) { print $kept }
		exit $r.exit_code
	}
}

# The doctests, which nextest deliberately does not run — a red one should
# not wait for a human to remember the second command. Skipped when a filter
# names a module: doctests carry no module path for one to match, and skipped
# for a package with no library target (`lasna` is a bare binary): cargo
# refuses the whole command there rather than answering zero doctests, which
# is not a red test.
def doctests [pkg: list<string>, wanted: list<string>, feats: list<string>] {
	if ($wanted | is-not-empty) { return }
	let r = (do { cargo test ...$pkg ...$feats --doc --quiet } out+err>| complete)
	if $r.exit_code == 0 { return }
	let why = (($r | get -o stdout | default "") + ($r | get -o stderr | default ""))
	if ($why | str contains "no library targets found") { return }
	let kept = ($why | lines | where {|line| $line !~ '^\s*warning' } | str join "\n" | str trim)
	if ($kept | is-not-empty) { print $kept }
	exit $r.exit_code
}

# `cargo fmt --check` over both workspaces — prints the offending diffs and
# `fmt OK` when clean; changes nothing. `app/` is its own workspace, so it
# gets its own pass (`fmt OK (app)`), not a root invocation that would skip it.
export def "agent fmt" [] {
	agent_env
	# Both workspaces. The root one excludes `app/` (`Cargo.toml`), so a bare
	# root `cargo fmt --check` never sees the shell's files — which is how the
	# app's half drifted unnoticed while only `app check` ran its formatter.
	# `--manifest-path` finds the same root `rustfmt.toml` from `app/src-tauri`.
	ok_when "fmt OK" { cargo fmt --check }
	ok_when "fmt OK (app)" { cargo fmt --manifest-path app/src-tauri/Cargo.toml -- --check }
}

# `cargo clippy` — the sweep's passes, and only *our* crates' diagnostics
# count. Its exit code is not the answer: cargo exits 0 with warnings, which
# is how the 2026-09-26 sweep left 0 in our crates with 71 upstream (the
# pinned `samn-common`) and nothing keeping it there.
#
# The passes are §1 of that sweep: the workspace, the three feature sets a
# workspace run cannot carry, and `app/`'s own workspace (excluded from the
# root one; skipped, with a note, when a fresh checkout has no generated
# icons). A site counts once, the way the sweep counted it, and where it
# lands decides the side it falls on: registry sources and git checkouts
# arrive absolute, the submodule as `samn-common/…`, generated code under
# `target/` — all three upstream, reported, never red.
#
# `--message-format json` is the reliable read (cargo's own non-JSON lines
# are dropped); a pass that does not compile is its errors and cargo's exit
# code, not a lint count. Red prints the first 10 diagnostics and the count.
# A crate that is not rebuilt still gets a verdict — cargo replays the
# diagnostics it cached from the compile still current, so a second run with
# no edit in between is red for a red tree (measured: same transcript, 1.9 s).
export def "agent clippy" [] {
	agent_env
	require_clippy
	let passes = [
		{label: "workspace", args: [--workspace --all-targets]}
		{label: "samn/radio", args: [-p samn --all-targets --features radio]}
		{label: "tavla/web-search", args: [-p tavla --all-targets --features web-search]}
		{label: "talebox/web-search", args: [-p talebox --all-targets --features web-search]}
	]
	# A `for`, not an `each`: `clippy_pass` exits on a pass that does not
	# compile (cargo's own code), and `exit` from inside an `each` closure
	# is a nushell error, not an exit.
	mut found = []
	for pass in $passes {
		$found = ($found | append (clippy_pass $pass.label $pass.args))
	}
	$found = ($found | append (clippy_app))
	let ours = ($found | where {|d| $d.ours })
	let upstream = ($found | where {|d| not $d.ours })
	if ($ours | is-not-empty) {
		let shown = 10
		print ($ours | first $shown | each {|d| $d.rendered } | str join "\n")
		let capped = if ($ours | length) > $shown { $" \(($shown) shown\)" } else { "" }
		print $"clippy: ($ours | length) in our crates($capped); ($upstream | length) upstream"
		exit 1
	}
	print $"clippy OK \(0 in our crates; ($upstream | length) upstream\)"
}

# `app`'s own workspace, when it can compile at all: its
# `src-tauri/icons/` is generated and gitignored, so a fresh checkout has
# none and `generate_context!` fails inside a proc macro — a red the change
# did not cause. Missing icons skip the pass, and a note says which command
# puts them back (docs/best_practices.md's fresh-worktree list).
def clippy_app []: nothing -> list<record> {
	if not ("app/src-tauri/icons" | path exists) {
		print "note: app is skipped — `app/src-tauri/icons/` is generated and missing here (`optics render`)"
		return []
	}
	clippy_pass "app" [--manifest-path app/Cargo.toml --workspace --all-targets]
}

# Clippy ships with the pinned toolchain (`rust-toolchain.toml`), so a
# missing component is that toolchain's problem — said here, at the top,
# rather than as a mysterious exit 101 minutes later from a pass that never
# ran (`require_nextest`'s promise, scripts/env.nu).
def require_clippy [] {
	if ((do { cargo clippy --version } | complete).exit_code != 0) {
		error make { msg: "clippy isn't installed — `rustup component add clippy` (rust-toolchain.toml pins it with the toolchain)" }
	}
}

# One clippy pass: cargo's JSON rows in, one row per diagnostic out, tagged
# with the side of the count it falls on. A pass that does not compile is
# not a lint count — its errors are printed (or cargo's own words, when the
# failure never reached a compiler: a dependency's build script, a missing
# command) and its exit code ends the shell, the promise `cargo_errors`
# keeps for the build.
def clippy_pass [label: string, args: list<string>]: nothing -> list<record> {
	let run = (do { cargo clippy ...$args --message-format json } | complete)
	let msgs = ($run.stdout | lines | each {|line|
		let m = (try { $line | from json } catch { null })
		# Non-JSON lines are cargo's own (a build script's note) — not rows.
		if ($m | describe | str starts-with "record") and $m.reason? == "compiler-message" { $m.message }
	} | compact)
	if $run.exit_code != 0 {
		let errors = ($msgs | where {|m| ($m.level? | default "") == "error" } | uniq-by rendered)
		let kept = if ($errors | is-empty) {
			$run.stderr | str trim
		} else {
			$errors | each {|m| $m.rendered | str trim --right --char "\n" } | str join "\n"
		}
		if ($kept | is-not-empty) { print $kept }
		print $"clippy: ($label) did not compile \(exit ($run.exit_code)\)"
		exit $run.exit_code
	}
	$msgs
	| where {|m| ($m.level? | default "") == "warning" }
	| uniq-by rendered
	| each {|m| {rendered: ($m.rendered | str trim --right --char "\n"), ours: (in_our_crates (clippy_file $m))} }
}

# The file a diagnostic landed in: its primary span's, or the first span's
# when the compiler marked none primary; empty when it has no span at all.
def clippy_file [m: record]: nothing -> string {
	let spans = ($m.spans? | default [])
	let span = (($spans | where {|s| $s.is_primary? == true } | default $spans) | first)
	$span | get -o file_name | default ""
}

# Whether a path is one of our crates. Registry sources and git checkouts are
# absolute; the submodule and generated code are relative but not ours.
def in_our_crates [file: string]: nothing -> bool {
	not (($file | is-empty) or
		($file | str starts-with "/") or
		($file | str starts-with "samn-common/") or
		($file | str starts-with "target/"))
}

# The production web bundles (`build web`): skip-if-newer, into `web/dist`.
# The island lint runs first (web/lint_islands.js, inside `build web`) and is
# advisory: a cross-island <Link>/navigate() prints `file:line: what — rule`
# and the build carries on (`build web`'s `lint_islands`).
export def "agent web" [] {
	agent_env
	build web
	print "web OK"
}

# `nginx -t` on every rendered flavor (`nginx check`).
export def "agent nginx" [] {
	agent_env
	nginx check
	print "nginx OK"
}

# `atlas check` (`scripts/atlas.nu`): the checked-in `docs/ui/atlas.md`
# against a fresh Parcel observation render of the routes, stores and links.
# Non-destructive — the render lands under `.tmp/atlas` — and current →
# `atlas.md is current`, then `atlas OK`; stale → non-zero with the diff
# summary. Needs `web/node_modules` (a missing toolchain says so).
# Deliberately not folded into `agent guards` or `dev web test`: both must
# stay fast and cargo/node_modules-free.
export def "agent atlas check" [] {
	atlas check
	print "atlas OK"
}

# Every guard recovers (AGENTS.md; `common::utils::LockRecover`).
#
# Refuses `.read()`/`.write()`/`.lock()` followed by `.unwrap()`/`.expect()`
# — the one shape that is always wrong, because `std` poisons a lock forever
# and a `.lock().unwrap()` in a `Drop` that is already unwinding aborts the
# process. Clippy's `disallowed-methods` was measured for this job and
# refused: it bans the *method*, so it cannot tell the bug from the fix, and
# it wanted 54 `#[allow]`s (docs/ram.md, G2).
#
# Two escape hatches, each demanding a reason: `// raw guard: …` above one
# site, `//! raw guards: …` for a whole file. Ends `guards OK` when clean.
#
# The marker lane (`scripts/gates/conflict_scan.py`): every tracked text
# file is read for the lines git writes into a conflicted merge — at line
# start, seven of `<`, `>` or diff3's `|`, then a space and the ref. A bare
# `=======` is a finding only beside one of those: it is markdown's setext
# heading underline too, and this tree's docs are full of `=` rules. The
# list is `git ls-files`, so other agents' `.mush/wt/**` checkouts, `target/`
# and `web/node_modules/` are never read. The night of 2026-09-21 merged
# eight branches and one such line rode `docs/ui/plan.md` onto master
# (`ac4fd066`, deleted in `3c05b07c`). Prints `conflict_scan OK (N tracked
# text files)`.
#
# The doc lane rides here too (`scripts/gates/doc_cites.py`): every repo path
# a live doc cites resolves, every `path:test_name` citation lands on its file
# and its name — the rule `slepau/talebox/tests/it/promises.rs` reads `covers`
# with — and every `Status:` banner carries a date, so a lag is visibly a lag.
# It also refuses a fenced code block in a doc or a crate readme that teaches a
# shape `guard_scan.py` bans: a fence is invisible to the Rust walk, and a doc
# outlives the code it was written beside (the deleted `style.md`'s lesson). It
# rides in this script rather than a new lane because it is the same walk and
# the same fence parsing, one more pass over files already read. Dated records,
# generated output and still-unbuilt plans are named in the script, not guessed
# at by a pattern. Prints `doc_cites OK`.
#
# And the script lane (`scripts/gates/nu_parse.py`): every `*.nu` in the tree
# parses. A lane script that does not parse fails only when someone runs that
# lane — `scripts/nginx.nu` was broken exactly that way once (a parenthesised
# clause inside a `$"…"`, where nushell reads `(…)` as a command). Prints
# `scripts parse OK (N)`.
#
# The version lane (`scripts/gates/version_scan.py`): the release's one number
# has two homes — `Cargo.toml`'s `[workspace.package] version` (the published
# head, the node, the web bundle, the package) and `app/Cargo.toml`'s (the
# shell's own version and the APK's versionCode) — and a release published
# from a root-only bump is one no installed phone can ever reach. Refuses a
# tree where the two differ, naming both files and both numbers. Prints
# `Cargo.toml and app/Cargo.toml both say 0.8.3`.
#
# The mark lane (`scripts/gates/marks_draw.py`): a person with no photo wears
# one of four glyphs, and it is drawn twice — the web's SVG
# (`UserImg.svelte`) and the phone's Canvas (`Notices.kt`'s `disc`, because
# `IconCompat.createWithResource` cannot tint a name's hue). The two are one
# handful of numbers, and the phone's copy is off every test path, so it
# drifts in silence. Refuses a mark whose web numbers are not all in the
# Kotlin's arm. **The box's own lyre** (`LyraMark.svelte`, redrawn in
# `Notices.kt`'s `lyre`) rides the same lane: every path the web draws must be
# in the phone's, and the same stroke width. Prints `marks_draw OK (4 glyphs +
# the lyre)`.
#
# The dist lane (`scripts/gates/dist_refs.py`): every hashed name a target's
# js or html asks for must sit in that same folder, because the loader
# resolves it beside itself and the node serves `web/dist` as it is. Parcel
# dedups a shared bundle into one target only and `heal_web_dist` copies it
# into the rest — a fixpoint over a regex, so it sees only the suffixes it
# was taught. The deployed release shipped `emoji_index2.<hash>.db` in
# `emojis/` only, the `shell/` island 404'd on it, and the picker died on an
# empty body: one advisory heal line nobody read. This counts them and
# refuses, naming the file, the name and the folder that holds it. It skips
# in a tree with no `web/dist` (one line saying so), so a checkout between
# builds is not red — and `build web` runs it right after the heal, so a
# broken bundle cannot leave the build green. Prints
# `dist_refs OK (N hashed references, each in its own target)`.
export def "agent guards" [] {
	ok_when "guards OK" { python3 scripts/gates/guard_scan.py . }
	ok_when "conflict markers OK" { python3 scripts/gates/conflict_scan.py . }
	ok_when "doc cites OK" { python3 scripts/gates/doc_cites.py . }
	ok_when "scripts parse OK" { python3 scripts/gates/nu_parse.py . }
	ok_when "versions agree" { python3 scripts/gates/version_scan.py . }
	ok_when "marks draw OK" { python3 scripts/gates/marks_draw.py . }
	ok_when "dist refs OK" { python3 scripts/gates/dist_refs.py . }
}
