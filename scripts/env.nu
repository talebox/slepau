#!/bin/nu

# The env every script and every cargo invocation needs: config/regex.toml
# (read at compile time by common's `env!`), the version, the build time.
export def --env load_env [] {
	open "config/regex.toml" | flatten | rotate --ccw | rename name value | reduce -f {} {|it,acc| $acc | upsert $"REGEX_($it.name)" $it.value} | load-env
	$env.APP_VERSION = (open Cargo.toml | get workspace.package.version)
	$env.APP_BUILD_TIME = (date now | format date "%D %R")
	$env.CHUNK_PAGE_PATH = $"(pwd)/web/dist/chunk/page.html"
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
