#!/bin/nu

# Release artifacts. The web dist first, then the one binary that bakes it in.

use env.nu *

# The production web bundles, into `web/dist` — the canonical UI every
# downstream reads (the rendered nginx roots, `build node`'s embed, the
# Tauri shell's `app/dist`). `web/package.json` targets `dist_watch` (the
# dev HMR lane); this is the one-off that retargets `distDir` to `dist`,
# because `--dist-dir` can't override a per-target `distDir`. Skipped when
# `web/dist` is already newer than every source — a no-op rebuild still
# costs ~5s and cascades into `app_dist` + a cargo rebuild.
#
# Env: `load_env` only — the UI build consumes REGEX_* (regex.toml) and
# APP_VERSION/APP_BUILD_TIME, full stop. The prod/dev service config
# (K_FAMILY, POOL_*, DB_*) is irrelevant to parcel, so `load_env_prod` is
# wrong here: it would load service config the build never reads. Calling
# this from a dev or stack flow is therefore safe — nothing flavor-specific
# leaks into `$env`.
export def "build web" [] {
	load_env

	if ("web/dist" | path exists) {
		let newest_src = ([(glob web/apps/**/*) (glob web/common/**/*)] | flatten
			| where ($in | path type) == file
			| each { ls -l $in | get modified | first }
			| sort
			| last)
		let dist_built = (ls -af web/dist | get modified | sort | last)
		if ($dist_built | into datetime) >= ($newest_src | into datetime) {
			print "web/dist is up to date."
			return
		}
	}
	rm -rf web/dist web/.prod_build
	mkdir web/.prod_build

	# Symlink source, deps, and config into the temp project.
	for f in [apps common deps node_modules .parcelrc .terserrc] {
		if ($"web/($f)" | path exists) {
			^ln -s $"../($f)" $"web/.prod_build/($f)"
		}
	}

	# Generated package.json: distDir → ../dist/<target> (--dist-dir can't
	# override per-target distDir, so this is the only way).
	let pkg = (open web/package.json)
	mut targets = {}
	for key in ($pkg.targets | columns) {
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
	print "web/dist built."
}

# The node: one file, web dist baked in.
#
#   build node                                          # this host
#   build node --target armv7-unknown-linux-gnueabihf
export def "build node" [--target: string = "", --features: string = ""] {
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
	let dir = if $target == "" { "out/bin_node" } else { $"out/bin_node_($target)" }
	if $target != "" { $args = ($args | append [--target $target]) }

	mkdir $dir
	cargo build -Zunstable-options --artifact-dir $dir ...$args
	print $"The node binary is ($dir)/talebox — one file."
}
