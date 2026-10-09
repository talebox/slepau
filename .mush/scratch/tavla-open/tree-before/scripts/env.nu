#!/bin/nu

# The repo root, from this file's own path. The dev config's scratch paths
# are relative by convention (`.tmp/…`, `keys/…`); anchoring them here is
# what keeps a process whose cwd is a package — a crate's test binary, a
# sidecar — from scattering state into `slepau/<crate>/.tmp` and
# `slepau/<crate>/keys`, where no lane looks and no wipe reaches.
const REPO_ROOT = (path self | path dirname | path dirname)

# Anchor every `.tmp/…` or `keys/…` value in the dev env to [`REPO_ROOT`].
# Those two prefixes are the tree's convention for scratch and for secrets,
# so the value itself says it wants rooting; an absolute value passes
# through untouched. Without this, a process whose cwd is a package — a
# crate's test binary, a sidecar — resolves them beside itself
# (`slepau/<crate>/.tmp/…`, `slepau/<crate>/keys/…`).
def --env anchor_dev_paths [] {
	mut anchored = {}
	for entry in ($env | transpose key value) {
		let v = $entry.value
		let wanted = (
			(($v | describe) == "string")
			and (($v | str starts-with '.tmp/') or ($v | str starts-with 'keys/'))
		)
		if $wanted {
			$anchored = ($anchored | insert $entry.key ($REPO_ROOT | path join $v))
		}
	}
	if ($anchored | is-not-empty) { load-env $anchored }
}

# The env the *web* build needs: config/regex.toml (Parcel inlines
# `process.env.REGEX_*` — web/common/utils/regex.js), the version, the
# build time.
#
# Cargo needs none of it. `common/build.rs` and `dacru/build.rs` read the
# same table themselves and chunk's page template resolves in
# `slepau/chunk/build.rs`, so bare `cargo check` works and rust-analyzer is
# green on a fresh clone (docs/ram.md, T2). `CHUNK_PAGE_PATH` used to be
# set here and is deliberately gone: pointing every build at a bundle that
# a clone hasn't built yet is exactly the failure T2 removed. It survives
# as an *override* the build script reads when something sets it.
export def --env load_env [] {
	open "config/regex.toml" | flatten | rotate --ccw | rename name value | reduce -f {} {|it,acc| $acc | upsert $"REGEX_($it.name)" $it.value} | load-env
	$env.APP_VERSION = (open Cargo.toml | get workspace.package.version)
	$env.APP_BUILD_TIME = (date now | format date "%D %R")
}

# `load_env` plus config/prod.toml.
export def --env load_env_prod [] {
	load_env
	open "config/prod.toml" | load-env
}

# `load_env` plus config/dev.toml. This is the one an agent wants:
# `nu -c 'source scripts/source.nu; load_env_dev; cargo test -p common'`.
export def --env load_env_dev [] {
	load_env
	open "config/dev.toml" | load-env
	anchor_dev_paths
}

# Cargo's incremental cache is a per-fingerprint pile that nothing ever
# collects — two days of building left 26 GB in target/debug/incremental.
# The batch lanes (agents, tests) compile once and throw the result away, so
# it buys them nothing; the dev's interactive loop keeps it. Note this does
# refingerprint workspace crates, so alternating a batch lane with `dev up`
# rebuilds the leaf crates each way — deps are untouched either way.
export def --env no_incremental [] {
	$env.CARGO_INCREMENTAL = "0"
}

# Tokio sizes a multi-thread runtime to the whole machine unless somebody
# says otherwise, and a test lane starts hundreds of boxes: at 384 cores
# that is 384 workers apiece, and the suite spends its wall clock switching
# between tens of thousands of threads. Four is what one box needs to
# overlap its few real-time waits. `TOKIO_WORKER_THREADS` is the env var
# tokio reads when nobody called `.worker_threads` — which is the one
# binary's `main` and every it-suite runtime that doesn't pick a number.
export def --env cap_tokio_workers [] {
	$env.TOKIO_WORKER_THREADS = "4"
}

# cargo-nextest, or a sentence a reader can act on. It is the runner for
# Rust tests now (`test unit`, `agent test`; docs/testing.md): one process
# per test, and a hang dies on `.config/nextest.toml`'s clock. Fail here,
# at the top of the wrapper, rather than half a run later on a bare "command
# not found".
export def require_nextest [] {
	if (which cargo-nextest | is-empty) {
		error make {
			msg: "cargo-nextest isn't installed — `curl -LsSf https://get.nexte.st/latest/linux | tar zxf - -C ~/.cargo/bin` (docs/testing.md)"
		}
	}
}
