#!/bin/nu

# The Talebox app: a Tauri 2 shell in `app/`, its own cargo workspace.
# Android needs ANDROID_HOME, NDK_HOME, JAVA_HOME and the android rust targets
# — `app android-sdk` installs the minimal set into ~/Android and `app android`
# finds it there on its own. **Two ABIs, one APK** (arm64 for a phone, armv7 for
# the televisions, which are 32-bit far more often than not — a 64-bit-only
# universal APK installs nowhere on one: `INSTALL_FAILED_NO_MATCHING_ABIS`). Signing reads TALEBOX_KEYSTORE/_PASS and
# TALEBOX_KEY_ALIAS/_PASS, or keys/apk-release.{jks,pass,alias}. Install
# details live in app/readme.md.
#
#   app run                # dev loop against the :8000 door
#   app run --bundled      # the binary we ship, on Tauri's asset protocol
#   app stack              # throwaway auth+chunk+kurji+nginx, then the app
#   app android-sdk        # the toolchain, once (~2.8 GB, mostly the NDK)
#   app android --debug    # an unsigned APK you can sideload

use env.nu *
use nginx.nu *
use stack.nu *
use build.nu *


# `cp` with a content check: only writes when the destination is missing or
# differs. Returns true when it copied. Mirrors `build.rs`'s `copy_shell` — a
# `rerun-if-changed` path is watching `app/dist`, so touching files we didn't
# need to touch would rebuild the crate for nothing.
def copy_if_changed [from: string, to: string] {
	mkdir ( $to | path dirname)
	let same = ($to | path exists) and ((open -r $from) == (open -r $to))
	if $same { return false }
	cp $from $to
	true
}

# Recursively mirror `src/` into `dst/`, writing only changed files. Skips
# Parcel's brotli twins (`*.br`) — the app's asset resolver never negotiates
# brotli, so they'd roughly double the embedded weight for nothing. A
# `rm -rf` + `cp -r` would bump every mtime and force a cargo rebuild even
# when the bundle is byte-identical. Returns {changed: count of files
# written, made: every destination path} — `made` feeds `app_dist`'s prune.
def mirror_if_changed [src: string, dst: string] {
	mut changed = 0
	mut made = []
	for e in (ls -af $src) {
		if $e.type == dir {
			let sub = (mirror_if_changed $e.name ($dst | path join ($e.name | path basename)))
			$changed = $changed + $sub.changed
			$made = ($made | append $sub.made)
		} else if not ($e.name | str ends-with ".br") {
			let to = ($dst | path join ($e.name | path basename))
			if (copy_if_changed $e.name $to) { $changed = $changed + 1 }
			$made = ($made | append $to)
		}
	}
	{changed: $changed, made: $made}
}

# Assembles app/dist: the shell's own screen (build.rs copies app/src) plus the
# Parcel bundles, mirrored into the URL layout nginx serves so each router's
# basepath resolves unchanged. Tauri embeds `frontendDist` at *compile* time,
# so this has to run before cargo does — but only changed files are written,
# so an unchanged bundle doesn't trigger a rebuild.
export def app_dist [] {
	build web
	mkdir app/dist app/dist/web app/dist/app app/dist/login

	# Every destination path this run produces. The prune at the end deletes
	# anything else under app/dist, so stale hashed bundles, retired pages
	# (e.g. the old member-app mirror under app/dist/chunk/app) and `.br`
	# twins that shipped before can't stay embedded forever.
	mut made = []

	# /web/<app>/… — every hashed asset, exactly as built (minus `.br` twins)
	let web = (mirror_if_changed web/dist app/dist/web)
	mut n = $web.changed
	$made = ($made | append $web.made)

	# The pages, at the paths their routers expect
	# /app — the shell, which is where the app lands. Its islands live one
	# segment deeper (/app/chunk, /app/kurji); `protocol.rs` walks up to this
	# file for all of them, the way nginx's `~ ^/app` does.
	$n = $n + (if (copy_if_changed web/dist/shell/shell.html app/dist/app/index.html) { 1 } else { 0 })
	$made = ($made | append "app/dist/app/index.html")
	# The guest face(s) from the table ([front].public — chunk today): the one
	# guest home the bundle holds. `protocol.rs`'s generated `routing::PAGES`
	# reads the same key, so the door and the bundle agree by construction.
	for svc in (open config/routes.toml | get front.public | values | uniq) {
		let to = $"app/dist/($svc)/index.html"
		if (copy_if_changed $"web/dist/($svc)/home.html" $to) { $n = $n + 1 }
		$made = ($made | append $to)
	}
	$n = $n + (if (copy_if_changed web/dist/login/index.html app/dist/login/index.html) { 1 } else { 0 })
	$made = ($made | append "app/dist/login/index.html")

	# `parcel build` (unlike `parcel watch`) emits a runtime chunk map with bare
	# filenames — `import("./island.XXX.js")` instead of
	# `import("./../chunk/island.XXX.js")`. Shared chunks that live in another
	# target's dir (chunk's island, emojis' emoji db, samn's island) are missed
	# by the shell's `./`-relative loader, and Tauri's asset resolver falls
	# back to index.html (text/html) for them — the MIME error that freezes the
	# island mid-dive. Collect every shared chunk into the shell's own dir so
	# the bare-filename lookup resolves. Content hashes mean same name = same
	# bytes, so this can't shadow anything.
	for f in ((glob web/dist/*/island.*.js) ++ (glob web/dist/*/island.*.css) ++ (glob web/dist/*/emoji_index2.*.db)) {
		let to = $"app/dist/web/shell/($f | path basename)"
		if (copy_if_changed $f $to) { $n = $n + 1 }
		$made = ($made | append $to)
	}

	# The `talebox` target carries `publicUrl: "/"` because nginx's front-door
	# root IS `web/dist/talebox/` (routes.toml: `root = "talebox"`). Shared
	# bundles and assets referenced from shell.html therefore land at `/` —
	# fine under nginx (root = the talebox dir), but the bundle's root is
	# `app/dist/`, not the talebox dir. Mirror the talebox dir's hashed assets
	# (JS, CSS, images, fonts, db) to `app/dist/` so root-referenced URLs
	# resolve. HTML pages stay out: `app/dist/index.html` is the first-run
	# screen (a different page than talebox's `home.html`), and `run.html` /
	# `what.html` are guest-only pages the app doesn't carry. `.br` twins stay
	# out too — `run.html.br` parses as extension `br`, so this also closes
	# the hole that let the html twins slip past the `[html htm]` check.
	for f in (ls web/dist/talebox | where type == file) {
		if ($f.name | path parse | get extension) in [html htm br] { continue }
		let to = $"app/dist/($f.name | path basename)"
		if (copy_if_changed $f.name $to) { $n = $n + 1 }
		$made = ($made | append $to)
	}

	# `build.rs`'s `copy_shell` copies the shell's first-run screen (app/src/*,
	# flat) into app/dist — not ours to write, but ours to keep: without these
	# in the expected set the prune below would eat them. `bridge.js`,
	# `bridge.test.js` and `shell.test.js` are deliberately absent — build.rs no
	# longer copies them, and the prune clears any old copies.
	for f in (ls app/src | where type == file) {
		let base = ($f.name | path basename)
		if $base in ["bridge.js" "bridge.test.js" "shell.test.js"] { continue }
		$made = ($made | append $"app/dist/($base)")
	}

	# Anything under app/dist this run didn't produce is a stale hash from an
	# older bundle, embedded into every release until someone deletes it — so
	# delete it. Both sides normalized to absolute paths for the comparison.
	let expected = ($made | each {|p| $p | path expand -n })
	let stale = (glob --no-dir app/dist/**/* | where {|p| $p not-in $expected })
	if ($stale | length) > 0 {
		for p in $stale { rm $p }
		# …and the empty directories that leaves behind, deepest first.
		for d in (glob --no-file app/dist/**/* | sort --reverse) {
			if (ls -a $d | is-empty) { rm $d }
		}
		print $"app/dist pruned ($stale | length) stale files."
	}

	if $n > 0 {
		print $"app/dist assembled ($n) files changed."
	} else {
		print "app/dist is up to date."
	}
}

# Debug build + run with the webview attached — the desktop dev loop.
#
# `--no-dev-server` by default, so the webview loads `tauri://localhost` off
# the front door in `src-tauri/src/protocol.rs` — the same door a release uses.
# The frontend here is static and already built by `app_dist`, so the CLI's
# dev server bought only a reload-without-rebuild, and cost a lane where
# `<img src="/kurji/…">` couldn't resolve (the protocol handler isn't reached
# from an http origin). `--dev-server` puts it back.
#
# `--bundled` is still a different environment: a release embeds the bundle
# and is built in release mode. Routing and storage now match; build flags and
# asset freshness don't.
export def "app run" [
	--family: string = "" # the family's root key in hex (or an invite); default: the app's stored family
	--record: string = "" # a record file (`fed/doc.json`) the app may boot from
	--data: string = ".tmp/app"
	--bundled     # build a real binary and run that
	--dev-server  # the CLI's static server on :1430 instead of the front door
] {
	load_env_dev
	app_dist

	# Key first: no address is handed to the app any more. A bare `app run`
	# uses whatever family this data dir already holds (or shows the key
	# screen); `app stack` passes the throwaway stack's root and record.
	if ($family | is-empty) {
		print $"Running the app on its stored family, data in ($data)."
	} else {
		$env.TALEBOX_ROOT = $family
		$env.TALEBOX_RECORD = (if ($record | is-empty) { "" } else { $record | path expand })
		print $"Running the app on family ($family), data in ($data)."
	}
	$env.TALEBOX_DATA = $"(pwd)/($data)"

	if $bundled {
		# --no-bundle: we want the binary, not a deb/AppImage.
		print "Building the bundle (asset protocol, no dev server)…"
		do { cd app/src-tauri; cargo tauri build --debug --no-bundle }
		print "Running app/target/debug/talebox-app — this is the shipped environment."
		^./app/target/debug/talebox-app
	} else if $dev_server {
		print "Dev server on :1430 — node paths won't resolve for element loads."
		cd app/src-tauri
		cargo tauri dev
	} else {
		cd app/src-tauri
		# app/dist is embedded at compile time, so it has to be watched too
		cargo tauri dev --no-dev-server --additional-watch-folders ../dist
	}
}

# Brings up a throwaway nginx + auth + chunk + kurji on :8123 and runs the app
# against them, tearing the stack down on exit — including Ctrl-C.
export def "app stack" [
	--release
	--data: string = ".tmp/app"
	--bundled     # run the shipped app, not the dev loop — see `app run`
	--one-binary  # one `talebox` process instead of three, on the same ports
] {
	# The box's owner, seeded so the door is usable without a terminal.
	let stack = (stack up --release=$release --one-binary=$one_binary --seed "rubend:rdpmzxqwer")
	let node = $stack.node
	print $"[stack] the browser door is the same stack: ($node)/app/chunk"

	let code = try {
		print $"[stack] launching the app on the stack's family."
		if $bundled {
			app run --family $stack.root --record $stack.record --data $data --bundled
		} else {
			app run --family $stack.root --record $stack.record --data $data
		}
		0
	} catch {|e|
		# Ctrl-C (SIGINT) is how you exit the app, not a failure; the catch is
		# here so cleanup always runs.
		let text = ($e | get -o msg | default ($e | into string))
		if not ($text | str contains "signal") {
			print $e
			1
		} else {
			0
		}
	}

	stack down --dir $stack.dir
	if $code != 0 {
		print $"Stack run failed, logs in ($stack.dir)/logs/"
		error make {msg: "stack run failed"}
	}
}


# The release binary for this desktop. No deb/AppImage: `bundle.active` is
# false (`tauri.conf.json`, since the app became an Arch package), so cargo
# tauri only makes the executable `release publish` wraps with
# app/pkg/PKGBUILD.
export def "app build" [] {
	load_env_dev
	app_dist

	cd app/src-tauri
	cargo tauri build
	print "Release binary: app/target/release/talebox-app."
}

# The Android toolchain, pinned. cmdline-tools + platform-tools + one
# platform + one build-tools + the NDK is the smallest set `cargo tauri
# android build` accepts; the JDK is separate because Gradle/AGP wants
# 17–21 and a newer system JDK will not do.
const ANDROID_ROOT = "~/Android"
const ANDROID_NDK = "27.2.12479018"
const ANDROID_API = "36"
const ANDROID_CLT = "13114758"

# Points ANDROID_HOME/NDK_HOME/JAVA_HOME at ~/Android when they aren't
# already set, so an `app android-sdk` install works with no profile edits.
# Anything you exported yourself wins.
export def --env android_env [] {
	let root = ($ANDROID_ROOT | path expand)
	if ($env | get -o ANDROID_HOME | is-empty) and ($"($root)/Sdk" | path exists) {
		$env.ANDROID_HOME = $"($root)/Sdk"
	}
	if ($env | get -o NDK_HOME | is-empty) and not ($env | get -o ANDROID_HOME | is-empty) {
		let ndks = (glob $"($env.ANDROID_HOME)/ndk/*" | sort)
		if not ($ndks | is-empty) { $env.NDK_HOME = ($ndks | last) }
	}
	if ($env | get -o JAVA_HOME | is-empty) and ($"($root)/jdk21" | path exists) {
		$env.JAVA_HOME = $"($root)/jdk21"
	}
}

# Downloads the Android toolchain into ~/Android: sdkmanager, the NDK, one
# platform, one build-tools, a JDK 21 for Gradle, and the aarch64 rust
# target. Idempotent — every piece is skipped when already there, so a
# broken download is fixed by running it again.
export def "app android-sdk" [] {
	let root = ($ANDROID_ROOT | path expand)
	let sdk = $"($root)/Sdk"
	let jdk = $"($root)/jdk21"
	mkdir $root

	if not ($jdk | path exists) {
		let arch = (if (uname | get machine) == "aarch64" { "aarch64" } else { "x64" })
		print "JDK 21 (Gradle wants 17–21)…"
		http get $"https://api.adoptium.net/v3/binary/latest/21/ga/linux/($arch)/jdk/hotspot/normal/eclipse" | save -f /tmp/talebox-jdk21.tar.gz
		mkdir $jdk
		^tar xzf /tmp/talebox-jdk21.tar.gz -C $jdk --strip-components=1
		rm /tmp/talebox-jdk21.tar.gz
	}
	$env.JAVA_HOME = $jdk

	let mgr = $"($sdk)/cmdline-tools/latest/bin/sdkmanager"
	if not ($mgr | path exists) {
		print "sdkmanager…"
		http get $"https://dl.google.com/android/repository/commandlinetools-linux-($ANDROID_CLT)_latest.zip" | save -f /tmp/talebox-clt.zip
		rm -rf /tmp/talebox-clt
		^unzip -q /tmp/talebox-clt.zip -d /tmp/talebox-clt
		mkdir $"($sdk)/cmdline-tools"
		mv /tmp/talebox-clt/cmdline-tools $"($sdk)/cmdline-tools/latest"
		rm -rf /tmp/talebox-clt /tmp/talebox-clt.zip
	}

	print "SDK packages (the NDK is ~700 MB, be patient)…"
	^sh -c $"yes | '($mgr)' --licenses > /dev/null 2>&1"
	^$mgr platform-tools $"platforms;android-($ANDROID_API)" $"build-tools;($ANDROID_API).0.0" $"ndk;($ANDROID_NDK)"

	let installed = (^rustup target list --installed | lines)
	for target in ["aarch64-linux-android" "armv7-linux-androideabi"] {
		if $target not-in $installed { ^rustup target add $target }
	}

	print $"Done — ($root). `app android` finds it on its own; for anything else:"
	print $"  export ANDROID_HOME=($sdk)"
	print $"  export NDK_HOME=($sdk)/ndk/($ANDROID_NDK)"
	print $"  export JAVA_HOME=($jdk)"
}

# Where the Android signing keystore lives when it isn't in the environment.
# Gitignored, and named in the escrow ceremony (docs/talebox_recovery.md).
const APK_KEYSTORE = "keys/apk-release.jks"
const APK_PASS = "keys/apk-release.pass"
const APK_ALIAS = "keys/apk-release.alias"

# The keystore path: TALEBOX_KEYSTORE, then $K_APK_KEYSTORE (the name `pool`
# escrows it under), then keys/apk-release.jks.
def apk_keystore []: nothing -> string {
	let from_env = ($env | get -o TALEBOX_KEYSTORE | default "")
	if $from_env != "" { return $from_env }
	$env | get -o K_APK_KEYSTORE | default $APK_KEYSTORE
}

# Its password: TALEBOX_KEYSTORE_PASS, then keys/apk-release.pass.
def apk_pass []: nothing -> string {
	let from_env = ($env | get -o TALEBOX_KEYSTORE_PASS | default "")
	if $from_env != "" { return $from_env }
	if ($APK_PASS | path exists) { return (open --raw $APK_PASS | str trim) }
	""
}

# The alias: TALEBOX_KEY_ALIAS, then keys/apk-release.alias, then `talebox`.
def apk_alias []: nothing -> string {
	let from_env = ($env | get -o TALEBOX_KEY_ALIAS | default "")
	if $from_env != "" { return $from_env }
	if ($APK_ALIAS | path exists) { return (open --raw $APK_ALIAS | str trim) }
	"talebox"
}

# Puts Gradle's signing inputs where it looks and returns whether the build
# will be signed. With `required`, a missing keystore is an error instead: an
# unsigned APK cannot update the one on anybody's phone.
def apk_signing [required: bool]: nothing -> bool {
	let store = (apk_keystore)
	let pass = (apk_pass)
	if not ($store | path exists) {
		if $required {
			error make {msg: $"No Android keystore at ($store). Generate the family's one with `app keystore`, or point TALEBOX_KEYSTORE at the one you already have — and escrow it \(docs/talebox_recovery.md\). Android will not install an update signed by a different key, so this cannot be skipped for a release."}
		}
		print $"No keystore at ($store): this will be an unsigned build, good for a phone you own and for nothing else."
		return false
	}
	if $pass == "" {
		error make {msg: $"($store) is here but its password isn't. Set TALEBOX_KEYSTORE_PASS, or put it in ($APK_PASS) — one line, gitignored like every other key."}
	}
	# Gradle reads this file; it lives under gen/, which is gitignored.
	let props = [
		$"storeFile=($store | path expand)"
		$"storePassword=($pass)"
		$"keyAlias=(apk_alias)"
		$"keyPassword=($env | get -o TALEBOX_KEY_PASS | default $pass)"
	] | str join "\n"
	$props | save -f app/src-tauri/gen/android/keystore.properties
	print $"Wrote gen/android/keystore.properties from ($store) \(signed build\)."
	true
}

# Tauri's generated gradle project doesn't sign releases at all — its docs
# say to hand-edit build.gradle.kts, and `gen/` is disposable, so the edit
# is re-applied here after every init instead. Signing stays conditional on
# keystore.properties existing, so unsigned debug builds keep working.
def apk_gradle_signing [] {
	let gradle = "app/src-tauri/gen/android/app/build.gradle.kts"
	let src = (open -r $gradle)
	if ($src | str contains "keystoreProperties") { return }
	let head = 'val keystoreProperties = Properties().apply {
    val propFile = file("../keystore.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}

android {
    signingConfigs {
        create("release") {
            if (keystoreProperties.containsKey("storeFile")) {
                keyAlias = keystoreProperties["keyAlias"] as String
                keyPassword = keystoreProperties["keyPassword"] as String
                storeFile = file(keystoreProperties["storeFile"] as String)
                storePassword = keystoreProperties["storePassword"] as String
            }
        }
    }'
	let sign = 'getByName("release") {
            if (keystoreProperties.containsKey("storeFile")) {
                signingConfig = signingConfigs.getByName("release")
            }'
	$src
	| str replace "android {" $head
	| str replace 'getByName("release") {' $sign
	| save -f $gradle
	print "Wired keystore.properties into gen's build.gradle.kts (signed release builds)."
}

# Generates the family's Android signing keystore. Once, ever — rotating it
# costs every phone an uninstall. Needs `keytool` from the JDK on PATH.
export def "app keystore" [--alias: string = "talebox", --years: int = 30] {
	let store = (apk_keystore)
	if ($store | path exists) {
		error make {msg: $"($store) already exists. There is exactly one of these per family and rotating it costs every phone an uninstall — if you meant to make a new one, move the old one aside deliberately."}
	}
	if (which keytool | is-empty) {
		error make {msg: "No `keytool` on PATH. It ships with the JDK the Android build already needs; set JAVA_HOME or install a JDK 17+."}
	}
	mkdir ($store | path dirname)
	let pass = (random chars --length 32)
	^keytool -genkeypair -v -keystore $store -alias $alias -keyalg RSA -keysize 4096 -validity ($years * 365) -storepass $pass -keypass $pass -dname $"CN=talebox, OU=family, O=talebox, C=US"
	$pass | save -f $APK_PASS
	$alias | save -f $APK_ALIAS
	chmod 600 $store $APK_PASS
	print $"\nWrote ($store), ($APK_PASS) and ($APK_ALIAS)."
	print "Escrow them today — a lost keystore means every phone in the family"
	print "uninstalls and reinstalls once:"
	print $"\n  pool escrow seal --secret ($store) --secret ($APK_PASS)\n"
}

# Builds the Android APK and prints its path. Finds the toolchain from an
# `app android-sdk` install (or your own env, which wins); `--signed`
# refuses to build without the family's keystore.
export def "app android" [--debug, --targets: string = "aarch64,armv7", --signed] {
	load_env_dev
	android_env
	app_dist

	for v in ["ANDROID_HOME", "NDK_HOME"] {
		if ($env | get -o $v | is-empty) {
			error make {msg: $"($v) isn't set — run `app android-sdk`, or see the header of scripts/app.nu"}
		}
	}
	if not ("app/src-tauri/gen/android" | path exists) {
		print "No android project yet; running `cargo tauri android init`."
		cd app/src-tauri
		cargo tauri android init
		cd ../..
	}

	# Tauri's generated gradle project compiles at Java 8 level, which a
	# JDK 17+ warns about twice per build; this is Google's own off switch.
	# And Gradle's daemon idles for three hours at ~2 GiB by default — a
	# minute still covers a rebuild loop, then the JVM goes away.
	let props = "app/src-tauri/gen/android/gradle.properties"
	for line in [
		"android.javaCompile.suppressSourceTargetDeprecationWarning=true"
		"org.gradle.daemon.idletimeout=60000"
	] {
		if not (open -r $props | str contains $line) {
			$"\n($line)\n" | save -a $props
		}
	}

	# The CLI is supposed to write tauri.properties itself each build, but our
	# `version.workspace = true` defeats its manifest parse and it never does —
	# versionCode would sit at gradle's fallback of 1 forever, so updates never
	# install over each other. Same formula Tauri uses; written every build so
	# version bumps flow through on their own. (Gitignored, like the CLI expects.)
	let ver = (open app/Cargo.toml | get workspace.package.version)
	let v = ($ver | split row '.' | into int)
	$"tauri.android.versionCode=($v.0 * 1000000 + $v.1 * 1000 + $v.2)\ntauri.android.versionName=($ver)\n"
	| save -f app/src-tauri/gen/android/app/tauri.properties

	# 16 KB-page devices (Android 15+) refuse 4 KB-aligned libs, and NDK r27
	# still defaults to 4 KB. Target-scoped so desktop builds keep their
	# fingerprints; yours wins if you've exported one.
	for t in [AARCH64_LINUX_ANDROID ARMV7_LINUX_ANDROIDEABI I686_LINUX_ANDROID X86_64_LINUX_ANDROID] {
		let key = $"CARGO_TARGET_($t)_RUSTFLAGS"
		if ($env | get -o $key | is-empty) {
			load-env {$key: "-C link-arg=-Wl,-z,max-page-size=16384"}
		}
	}

	let is_signed = (apk_signing $signed)
	if $is_signed { apk_gradle_signing }

	let args = if $debug { ["--apk", "--debug"] } else { ["--apk"] }
	do { cd app/src-tauri; cargo tauri android build ...$args --target ...($targets | split row "," | each {|t| $t | str trim } | where {|t| $t != "" }) }
	print $"APK \((if $is_signed { "signed" } else { "unsigned" })\) under app/src-tauri/gen/android/app/build/outputs/."
	apk_path
}

# The .apk a release build just wrote. Newest wins, because a rebuild for a
# different target leaves the old one there.
export def apk_path []: nothing -> string {
	let found = (
		glob "app/src-tauri/gen/android/app/build/outputs/apk/**/*.apk"
		| where {|p| not ($p | str contains "unsigned") }
		| sort-by {|p| ls $p | get 0.modified }
	)
	if ($found | is-empty) { "" } else { $found | last }
}

# Type-check + fmt + unit tests of the shell, without a webview in sight.
export def "app check" [] {
	load_env_dev
	# `src-tauri/icons/` is generated and gitignored (`optics render`), and
	# `generate_context!` reads icons/icon.png before cargo can compile at all
	# — so the lane renders it rather than skip the app on a clean worktree.
	ensure_optics
	# Every shell test in one pass: adding `deeplink.test.js` (the talebox://
	# door) must not mean remembering to wire it here. Node's own --test
	# expands the glob.
	node --test app/src/*.test.js
	# build.rs puts the shell's own screen in app/dist, so this needs no bundles.
	cd app/src-tauri
	cargo check
	cargo fmt -- --check
	cargo test
}
