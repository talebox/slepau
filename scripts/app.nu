#!/bin/nu

# The Talebox app (Tauri 2 shell in `app/`).
#
# `app/` is its own cargo workspace on purpose, so no service's `cargo check`
# grows GTK/webkit. Everything here runs from the repo root.
#
# ── what a human has to install once ────────────────────────────────────────
#
# Desktop (Linux):
#   cargo install tauri-cli --version '^2'      # provides `cargo tauri`
#   webkit2gtk-4.1, libsoup-3, gtk3, librsvg, patchelf, pkg-config
#   (Arch: webkit2gtk-4.1 libsoup3 gtk3 librsvg patchelf)
#
# Android (the second target, and the point of the exercise):
#   ANDROID_HOME   the SDK root, e.g. ~/Android/Sdk
#   NDK_HOME       the NDK, e.g. $ANDROID_HOME/ndk/<version>
#   JAVA_HOME      a JDK 17+ (Android Gradle Plugin needs it)
#   rustup target add aarch64-linux-android armv7-linux-androideabi \
#                     i686-linux-android x86_64-linux-android
#   cargo tauri android init                    # once, writes app/src-tauri/gen
#
#   Signing a release .apk/.aab (Gradle reads these):
#   TALEBOX_KEYSTORE        path to the .jks/.keystore
#   TALEBOX_KEYSTORE_PASS   its password
#   TALEBOX_KEY_ALIAS       the key alias inside it
#   TALEBOX_KEY_PASS        the key's password (often the same)
#   `build_app_android` writes these into
#   app/src-tauri/gen/android/keystore.properties, which is gitignored.
#   Without them you get an unsigned debug build, which is fine for a phone
#   you own (`--apk --debug` sideloads).
#
# ── pointing the app at a stack ─────────────────────────────────────────────
#
# The app asks for its home node on first run and remembers it. For a dev
# loop, `TALEBOX_NODE` skips the typing (same variable the headless client
# uses), and `TALEBOX_DATA` moves the journal/cache/token somewhere throwaway:
#
#   run_nginx ; run_auth ; run_chunk        # in other terminals
#   run_app                                 # node defaults to http://localhost
#
# See app/readme.md for what's tested vs best-effort.

use env.nu *

# The dev stack behind nginx (monolithic layout: /chunk/stream, /auth/login)
const DEV_NODE = "http://localhost"

# The Parcel bundles the shell hosts. Same `--public-url /web` build the
# browser gets: the app renders the *same* files, byte for byte.
export def app_web [] {
	load_env_dev
	cd web
	yarn build
}

# Assembles app/dist: the shell's own screen (build.rs copies app/src) plus
# the Parcel bundles, laid out at the URLs they were built for.
#
# Note: Tauri embeds `frontendDist` at *compile* time, so this has to run
# before cargo does. `src-tauri/build.rs` declares `../dist` as a
# rerun-if-changed input, so a reassembled bundle rebuilds the crate.
#
# Parcel's `--public-url /web` means every asset is referenced absolutely as
# `/web/<app>/…`, and chunk's router computes its basepath from the path — so
# the bundles are mirrored into the same URL layout nginx serves in
# `config/nginx/sites/monolithic.conf`, and Tauri's asset protocol resolves
# them unchanged. That's the "one early spike" the plan's webview-matrix risk
# asks for, paid here in ten lines of copying.
export def app_dist [] {
	if not ("web/dist" | path exists) {
		error make {msg: "web/dist is missing — run `run_web build` (or build_app) first"}
	}
	mkdir app/dist
	rm -rf app/dist/web app/dist/chunk app/dist/auth app/dist/media app/dist/login

	# /web/<app>/… — every hashed asset, exactly as built
	mkdir app/dist/web
	cp -r web/dist/* app/dist/web/

	# The pages, at the paths their routers expect
	mkdir app/dist/chunk/app app/dist/login
	cp web/dist/chunk/index.html app/dist/chunk/app/index.html
	cp web/dist/chunk/home.html app/dist/chunk/index.html
	cp web/dist/login/index.html app/dist/login/index.html

	print "app/dist assembled (shell + web bundles)."
}

# Debug build + run, with the webview attached (this is the dev loop).
export def run_app [--node: string = $DEV_NODE, --data: string = ".tmp/app"] {
	load_env_dev
	app_web
	app_dist

	$env.TALEBOX_NODE = $node
	$env.TALEBOX_DATA = $"(pwd)/($data)"
	print $"Running the app against ($node), data in ($data)."

	cd app/src-tauri
	cargo tauri dev
}

# Release bundle for this desktop (deb + AppImage, per tauri.conf.json).
export def build_app [] {
	load_env_dev
	app_web
	app_dist

	cd app/src-tauri
	cargo tauri build
	print "App bundled under app/src-tauri/target/release/bundle/."
}

# Android. `--apk` alone is enough to sideload; `--aab` is for the store we
# don't use. Needs the SDK/NDK env documented at the top of this file.
export def build_app_android [--debug, --targets: string = "aarch64"] {
	load_env_dev
	app_web
	app_dist

	for v in ["ANDROID_HOME", "NDK_HOME"] {
		if ($env | get -o $v | is-empty) {
			error make {msg: $"($v) isn't set — see the header of scripts/app.nu"}
		}
	}
	if not ("app/src-tauri/gen/android" | path exists) {
		print "No android project yet; running `cargo tauri android init`."
		cd app/src-tauri
		cargo tauri android init
		cd ../..
	}

	# Signing, when a keystore was handed to us. Gradle reads this file; it
	# lives under gen/ which is gitignored, and it never holds a default.
	if not ($env | get -o TALEBOX_KEYSTORE | is-empty) {
		let props = [
			$"storeFile=($env.TALEBOX_KEYSTORE)"
			$"storePassword=($env.TALEBOX_KEYSTORE_PASS)"
			$"keyAlias=($env.TALEBOX_KEY_ALIAS)"
			$"keyPassword=($env | get -o TALEBOX_KEY_PASS | default $env.TALEBOX_KEYSTORE_PASS)"
		] | str join "\n"
		$props | save -f app/src-tauri/gen/android/keystore.properties
		print "Wrote gen/android/keystore.properties (signed build)."
	} else {
		print "No TALEBOX_KEYSTORE: this will be an unsigned build."
	}

	let args = if $debug { ["--apk", "--debug"] } else { ["--apk"] }
	cd app/src-tauri
	cargo tauri android build ...$args --target $targets
	print "APK under app/src-tauri/gen/android/app/build/outputs/."
}

# Type-check + fmt + unit tests of the shell, without a webview in sight.
export def check_app [] {
	load_env_dev
	# The Tauri macro embeds app/dist at compile time, and build.rs puts the
	# shell's own screen there — so this works without the Parcel bundles.
	cd app/src-tauri
	cargo check
	cargo fmt -- --check
	cargo test
}
