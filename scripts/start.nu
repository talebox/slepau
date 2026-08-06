
use env.nu *
use stop.nu *

export def main [] {
	stop_force
	load_env_dev
	
	/bin/env scripts/start.sh
}

export def run [] {
	load_env_dev
	
	cargo run
}

# Sets up the development environment
# For new clones of the repo
export def dev_setup [] {
	load_env_dev
	
	mkdir config/nginx/logs
	mkdir keys
	mkdir .tmp/vreji_db
	cargo run --bin gen_key
}

export def run_web [script] {
	load_env_dev
	
	enter web
		if $script == 'clean' {
			rm -rf .parcel-cache dist
		} else if $script == 'watch' {
			# Clean first
			rm -rf dist
			yarn $script
		} else {
			yarn $script
		}
}
export def run_auth [] {
	load_env_dev
	open "config/auth/dev.toml" | load-env
	
	cargo run --bin auth
}
export def run_chunk [] {
	load_env_dev
	open "config/chunk/dev.toml" | load-env
	
	cargo run --bin chunk
}
export def run_media [] {
	load_env_dev
	open "config/media/dev.toml" | load-env
	
	cargo run --bin media
}
export def run_vreji [] {
	load_env_dev
	open "config/vreji/dev.toml" | load-env
	
	cargo run --bin vreji
}
export def run_lasna [] {
	load_env_dev
	open "config/vreji/dev.toml" | load-env
	
	cargo run --bin lasna
}
export def run_samn [] {
	load_env_dev
	open "config/samn/dev.toml" | load-env
	
	cargo run --release --bin samn
}
export def run_zarci [] {
	load_env_dev
	open "config/zarci/dev.toml" | load-env
	
	cargo run --release --bin zarci
}
# The one binary (M3): every carried slepau in one process, on the same
# ports nginx already proxies to, plus the web dist on :4000.
#
# The dev loop keeps `run_auth`/`run_chunk`/`run_media` — this is the
# *release artifact*, run the way it ships. Its data lives under
# .tmp/node, separate from the per-service dev dbs, so the two lanes
# can't fight over a file. `--features` for the optional slepau:
#
#   run_node                       # auth, chunk, media, vreji
#   run_node --features samn,zarci # …and the two behind cargo features
#   run_node --release             # what a release actually runs
export def run_node [--release, --features: string = ""] {
	load_env_dev
	open "config/talebox/dev.toml" | load-env

	mkdir .tmp/node .tmp/node/vreji_db .tmp/node/media .tmp/node/media_cache

	mut args = [--bin talebox]
	if $release { $args = ($args | append "--release") }
	if $features != "" { $args = ($args | append [--features $features]) }

	cargo run ...$args
}

# The release artifact: one file, web dist baked in.
#
#   build_node                                  # this host
#   build_node --target armv7-unknown-linux-gnueabihf
#
# Needs web/dist to exist (the `embed-web` feature reads it at compile
# time and says so if it doesn't) — `build_web` or `run_web build` first.
export def build_node [--target: string = "", --features: string = ""] {
	load_env_prod

	if not ("web/dist" | path exists) {
		error make {msg: "web/dist is missing; run `build_web` (or `run_web build`) first."}
	}
	# include_bytes! wants absolute paths, and cargo runs build.rs from the
	# crate dir
	$env.WEB_DIST_EMBED = $"(pwd)/web/dist"

	mut feats = "embed-web"
	if $features != "" { $feats = $"($feats),($features)" }
	mut args = [--release --bin talebox --features $feats]
	let dir = if $target == "" { "out/bin_node" } else { $"out/bin_node_($target)" }
	if $target != "" { $args = ($args | append [--target $target]) }

	mkdir $dir
	cargo build -Zunstable-options --artifact-dir $dir ...$args
	print $"The node binary is ($dir)/talebox — one file."
}

export def build_media [] {
	load_env_dev
	open "config/media/dev.toml" | load-env
	
	cargo build --bin media
}
export def run_nginx [] {
	$env.WEB_DIR = $"(pwd)/web/dist"
	# X-Accel-Redirect aliases (sites/media.internal) need absolute paths; the
	# media config's folders are relative to the repo root
	let media = (open "config/media/dev.toml")
	$env.MEDIA_DIR = $"(pwd)/($media.MEDIA_FOLDER)"
	$env.MEDIA_CACHE_DIR = $"(pwd)/($media.CACHE_FOLDER)"

	enter config/nginx
		sudo -E ./nginx.sh
}

export def test [package] {
	load_env_dev
	
	# cargo test --package $package -- --nocapture
	cargo test --package $package
}
export def bench [package] {
	load_env_dev
	
	cargo bench --package $package -- --nocapture
}

export def check [] {
	load_env_dev
	
	cargo check
}