#!/bin/nu

# Release artifacts. The web dist first, then the one binary that bakes it in.

use env.nu *

# The production web bundles, into `web/dist`. Everything downstream — the
# rendered nginx roots, `build node`'s embed — reads that one directory.
export def "build web" [] {
	load_env_prod

	enter web
		rm -rf dist
		^yarn build
	dexit
	print "web/dist built."
}

# The node: one file, web dist baked in.
#
#   build node                                          # this host
#   build node --target armv7-unknown-linux-gnueabihf
export def "build node" [--target: string = "", --features: string = ""] {
	load_env_prod

	if not ("web/dist" | path exists) {
		error make {msg: "web/dist is missing; run `build web` first."}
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
