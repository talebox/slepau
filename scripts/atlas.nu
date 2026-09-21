#!/bin/nu

# Atlas: what each screen shows, from a dedicated Parcel observation build.
#
# `web/atlas/run.mjs` drives @parcel/core over every door's html entry with
# `.parcelrc-atlas` (own cache and dist under .tmp, raw compressors) so the
# reporter gets the real resolved graph — aliases, lazy island seams, doors —
# while `web/atlas/extract.cjs` reads the original sources with the svelte
# compiler for the meaning: routes, socket resources, http calls, gates,
# links. `web/atlas/assemble.cjs` writes `docs/ui/atlas.md`: one compact map
# of routes, per-screen data, and a link check. Regenerate after touching
# routes, stores, or links, and read it before deciding where a fix lands.

# Renders docs/ui/atlas.md from a throwaway Parcel build (~10s).
export def "atlas render" [] {
	cd web
	node atlas/run.mjs
}

# Checks the checked-in `docs/ui/atlas.md` against a fresh render — the gate
# that keeps a generated doc from drifting silently. Non-destructive by
# construction: the reporter is the atlas's only writer and takes its
# destination from `ATLAS_OUT` (web/atlas/reporter.cjs), so the check renders
# to `.tmp/atlas/atlas.check.md` and diffs that against the checked-in file
# instead of overwriting what it is judging. `atlas render` stays the only
# thing that rewrites `docs/ui/atlas.md`.
#
# The observation build is run.mjs's own — throwaway cache and dist under
# `.tmp/atlas`, no server, no fixed port — so the dev watch's `.parcel-cache`
# and the live stack are neither read nor disturbed. Needs `web/node_modules`:
# a missing toolchain says so, non-zero, rather than answering "current"
# without a render.
#
# `atlas.md is current` when the two agree; otherwise non-zero, naming the
# file and summarizing the diff against the fresh render.
export def "atlas check" [] {
	if (which node | is-empty) {
		error make --unspanned {msg: "atlas check: node isn't on PATH — web/atlas/run.mjs has no toolchain to run on"}
	}

	cd web
	if not ("node_modules/@parcel/core" | path exists) {
		error make --unspanned {msg: "atlas check: web/node_modules is missing — run `yarn install` in web/ first"}
	}

	let repo = ($env.PWD | path dirname)
	let fresh = ($repo | path join ".tmp" "atlas" "atlas.check.md")
	mkdir ($fresh | path dirname)

	# Renders beside the checked-in copy; the only writer (reporter.cjs) goes
	# where ATLAS_OUT points. On any failure keep the toolchain's own words
	# and exit code — silence has to mean "current", never "nothing ran".
	let run = (do {
		with-env { ATLAS_OUT: $fresh } { ^node atlas/run.mjs }
	} | complete)
	if $run.exit_code != 0 {
		if ($run.stdout | is-not-empty) { print ($run.stdout | str trim --right --char "\n") }
		if ($run.stderr | is-not-empty) { print --stderr ($run.stderr | str trim --right --char "\n") }
		error make --unspanned {msg: $"atlas render failed \(exit ($run.exit_code)\) — fix the build above; the checked-in atlas is untouched"}
	}

	cd $repo
	if not ("docs/ui/atlas.md" | path exists) {
		error make --unspanned {msg: "docs/ui/atlas.md is missing: run atlas render"}
	}

	# `--unified=0`: the changed lines are the summary, no context noise. Exit
	# 0 = identical, 1 = different; anything else is git failing to answer.
	let d = (do {
		^git diff --no-index --unified=0 --no-renames -- docs/ui/atlas.md .tmp/atlas/atlas.check.md
	} | complete)
	if $d.exit_code == 0 {
		print "atlas.md is current"
		return
	}
	if $d.exit_code != 1 {
		if ($d.stderr | is-not-empty) { print --stderr ($d.stderr | str trim) }
		error make --unspanned {msg: "atlas check: git could not diff the render — the check cannot answer"}
	}

	let changed = (
		$d.stdout | lines
		| where {|l| ($l | str starts-with "+") or ($l | str starts-with "-") }
		| where {|l| not (($l | str starts-with "+++") or ($l | str starts-with "---")) }
	)
	let added = ($changed | where {|l| $l | str starts-with "+" } | length)
	let removed = ($changed | length) - $added
	let head = ($changed | first 10 | each {|l|
		let mark = (if ($l | str starts-with "+") { "+" } else { "-" })
		$"  ($mark) ($l | str substring 1..)"
	} | str join "\n")
	let more = ($changed | length) - ($changed | first 10 | length)
	let tail = (if $more > 0 { $"\n  … and ($more) more changed lines" } else { "" })
	error make --unspanned {msg: $"docs/ui/atlas.md is stale: run atlas render\n\n+($added) -($removed) changed lines against the fresh render at .tmp/atlas/atlas.check.md:\n($head)($tail)"}
}
