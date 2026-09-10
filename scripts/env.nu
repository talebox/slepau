#!/bin/nu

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
