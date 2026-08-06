
use env.nu *
use stop.nu *
use nginx.nu *

export def run [] {
	load_env_dev
	
	cargo run
}

# Sets up the development environment
# For new clones of the repo
export def dev_setup [] {
	load_env_dev

	mkdir keys
	mkdir .tmp/vreji_db
	cargo run --bin gen_key
	print "Ready. `run_dev` brings the whole box up at http://talebox.localhost:8000."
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
# One slepau, in the foreground, for focused work on it.
#
# The seven `run_*` below are one-line aliases for muscle memory. The
# service's own config is loaded *if it exists* — `run_lasna` used to load
# vreji's by copy-paste, and there is no config/lasna/.
export def run_slepau [name: string, --release] {
	load_env_dev
	let conf = $"config/($name)/dev.toml"
	if ($conf | path exists) { open $conf | load-env }

	mut args = [--bin $name]
	if $release { $args = ($args | prepend "--release") }
	cargo run ...$args
}
export def run_auth [] { run_slepau auth }
export def run_chunk [] { run_slepau chunk }
export def run_media [] { run_slepau media }
export def run_vreji [] { run_slepau vreji }
export def run_lasna [] { run_slepau lasna }
# The two that are unbearably slow unoptimized (radio timing, image work).
export def run_samn [] { run_slepau samn --release }
export def run_zarci [] { run_slepau zarci --release }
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
# nginx alone, in the foreground, against a freshly rendered dev config.
#
#   run_nginx              # unprivileged, on routes.toml's dev port (8000)
#   run_nginx --port 80    # the real front door; needs sudo, hence --sudo
#
# Nothing is written outside .tmp/nginx/dev — the tracked configs are
# templates now, not scratch space (docs/routing_plan.md).
export def run_nginx [--port: int, --sudo] {
	let dir = (render_nginx dev --listen ($port | default (route_ports "dev").nginx))
	let listen = ($port | default (route_ports "dev").nginx)
	let prefix = $"($env.PWD)/($dir)"
	print $"\nTalebox -> http://talebox.localhost:($listen)\n"
	if $sudo {
		sudo nginx -g $"daemon off;pid /tmp/nginx.pid;user (whoami);" -p $prefix -c nginx.conf
	} else {
		^nginx -g "daemon off;pid logs/nginx.pid;" -p $prefix -c nginx.conf
	}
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