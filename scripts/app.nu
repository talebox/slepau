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
#   Without them you get an unsigned build, which is fine for a phone you
#   own (`--apk --debug` sideloads).
#
#   Any of these may also live in keys/ (gitignored) instead of the
#   environment, which is where the escrow ceremony expects them:
#   keys/apk-release.jks    the keystore \(K_APK_KEYSTORE's default\)
#   keys/apk-release.pass   its password, one line
#   keys/apk-release.alias  the alias, one line \(default: talebox\)
#   `init_apk_keystore` generates all three, once, and `--signed` refuses
#   to build without them. Android will not install an update signed by a
#   different key, so this keystore is generated once, never rotated
#   casually, and escrowed the same day \(docs/talebox_recovery.md\).
#
# iOS (the store lane — macOS only; everything here fails with a sentence
# on Linux rather than an Xcode backtrace):
#   a Mac, Xcode + its command line tools (`xcode-select --install`),
#   an Apple Developer account, and:
#   rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
#   cargo install tauri-cli --version '^2'
#   cd app/src-tauri && cargo tauri ios init      # once; writes gen/apple
#
#   Signing a release .ipa (read from the environment, never committed):
#   TALEBOX_APPLE_TEAM      Apple Developer Team ID, the 10-character one.
#                           Exported as APPLE_DEVELOPMENT_TEAM, which is
#                           what `cargo tauri ios init/build` reads.
#   TALEBOX_IOS_PROFILE     path to the .mobileprovision, copied into
#                           ~/Library/MobileDevice/Provisioning Profiles/
#   The signing certificate itself has to be in the login keychain —
#   `build_app_ios` checks (`security find-identity`) and says so when it
#   isn't, because importing somebody's .p12 behind their back is not a
#   thing a build script should do.
#
#   Any of these may also live in keys/ios/ (gitignored) rather than in the
#   environment; see `ios_env` below for the exact names it looks for.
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
#
# `--bundled` runs **what we ship** instead of the dev loop, and the two are
# materially different environments — this is not a nicety:
#
#   | | `cargo tauri dev` | `--bundled` (and every release) |
#   |---|---|---|
#   | origin | `http://127.0.0.1:1430` (the CLI's own dev server) | `tauri://localhost` |
#   | assets | HTTP, live-reloaded | embedded, via Tauri's asset protocol |
#   | secure context | yes — service workers register | custom scheme — they don't |
#   | storage | one origin's localStorage | a *different* one |
#   | history.pushState | plain http, always allowed | a custom scheme; webview-dependent |
#
# So a bug can exist in only one of them. Anything about routing, storage or
# asset resolution has to be seen here before it counts as fixed.
export def run_app [
	--node: string = $DEV_NODE
	--data: string = ".tmp/app"
	--bundled  # build a real binary and run that (asset protocol, no dev server)
] {
	load_env_dev
	app_web
	app_dist

	$env.TALEBOX_NODE = $node
	$env.TALEBOX_DATA = $"(pwd)/($data)"
	print $"Running the app against ($node), data in ($data)."

	if $bundled {
		# --no-bundle: we want the binary, not a deb/AppImage. --debug keeps the
		# compile honest-length; the environment is what we're testing, not -O.
		print "Building the bundle (asset protocol, no dev server)…"
		do { cd app/src-tauri; cargo tauri build --debug --no-bundle }
		print "Running app/target/debug/talebox-app — this is the shipped environment."
		^./app/target/debug/talebox-app
	} else {
		cd app/src-tauri
		cargo tauri dev
	}
}

# One command: brings up nginx + auth + chunk in the background (no sudo,
# port 8123, data under .tmp/app_stack) and runs the app against them. Tears
# the stack down on exit — including Ctrl-C. Modeled on test_e2e's spawn
# pattern, but leaves the stack up for the app instead of running tests.
#
#   run_stack                                  # everything, fresh data
#   run_stack --data .tmp/mydata               # keep app data across runs
#   run_stack --release                        # release services + app
#   run_stack --bundled                        # run the *shipped* app, not the
#                                              # dev loop — see run_app's table
#   run_stack --one-binary                     # one `talebox` process instead of
#                                              # three, on the same three ports —
#                                              # the M3 release artifact, driven by
#                                              # the same nginx and the same app
export def run_stack [
	--release
	--data: string = ".tmp/app"
	--bundled
	--one-binary
] {
	let node = (stack_up --release=$release --one-binary=$one_binary)

	let code = try {
		print $"[stack] launching the app against ($node)."
		# run_app builds the web bundles + app and launches the webview.
		if $bundled {
			run_app --node $node --data $data --bundled
		} else {
			run_app --node $node --data $data
		}
		0
	} catch {|e|
		# Ctrl-C (SIGINT) is the normal way to exit the app, not a failure.
		# A real build/runtime error from cargo is already visible in its own
		# output; the catch is here so cleanup always runs.
		let text = ($e | get -o msg | default ($e | into string))
		if not ($text | str contains "signal") {
			print $e
			1
		} else {
			0
		}
	}

	stack_down
	if $code != 0 {
		print $"Stack run failed, logs in (stack_dir)/logs/"
		error make {msg: "stack run failed"}
	}
}

# Where the throwaway stack lives. One directory: config, keys, dbs, pidfiles,
# logs — so `stack_down` can find it from a different shell than `stack_up`.
export def stack_dir [] { $env.PWD | path join ".tmp/app_stack" }

const STACK_PORTS = { auth: 4121, chunk: 4122, media: 4123, vreji: 4124, web: 4120, nginx: 8123 }

# Brings up nginx + auth + chunk + media in the background and returns the node
# URL. Wipes the previous stack's data: a fresh db every time is the point.
#
# Split out from `run_stack` so both doors can be driven against one stack:
#
#   stack_up                       # -> http://chunk.localhost:8123
#   run_app --node (stack_up)      # the app
#   xdg-open http://chunk.localhost:8123/chunk/app   # the *guest door*, same data
#   stack_down
#
# `--one-binary` swaps the three service processes for one `talebox`
# process carrying the same three routers on the same three ports. Nothing
# else changes — not the nginx config, not the app, not the ports — which
# is exactly the claim M3 makes and the cheapest way to check it.
export def stack_up [--release, --one-binary]: nothing -> string {
	load_env_dev

	let profile = if $release { "release" } else { "debug" }
	let build_args = if $release { ["--release"] } else { [] }
	print "[stack] building services…"
	if $one_binary {
		cargo build ...$build_args --bin talebox --bin gen_key
	} else {
		cargo build ...$build_args --bin auth --bin chunk --bin media --bin gen_key
	}

	let root = $env.PWD
	let t = (stack_dir)
	let auth_port = $STACK_PORTS.auth
	let chunk_port = $STACK_PORTS.chunk
	let media_port = $STACK_PORTS.media
	let vreji_port = $STACK_PORTS.vreji
	let web_port = $STACK_PORTS.web
	let nginx_port = $STACK_PORTS.nginx
	let node = $"http://chunk.localhost:($nginx_port)"

	rm -rf $t
	mkdir $"($t)/logs" $"($t)/sites" $"($t)/vreji_auth" $"($t)/vreji_chunk" $"($t)/vreji_media" $"($t)/vreji_node" $"($t)/media" $"($t)/media_cache"

	# PASETO keys, shared by auth + chunk (PASETO local is symmetric), plus
	# the pool's two. All of them under $t: config/dev.toml points K_FAMILY
	# and K_NODE at the repo's real keys/, and a throwaway stack that sealed
	# into the family's actual sealing key would be neither throwaway nor
	# a stack you'd want to `rm -rf`.
	let keys = {
		K_PRIVATE: $"($t)/private.k"
		K_PUBLIC:  $"($t)/public.k"
		K_SECRET:  $"($t)/secret.k"
		K_FAMILY:  $"($t)/family.k"
		K_NODE:    $"($t)/node.k"
	}
	with-env $keys { ^$"($root)/target/($profile)/gen_key" }
	print "[stack] keys + dirs ready"

	# Kill leftovers from a previous interrupted run
	do -i { ^fuser -k -TERM $"($auth_port)/tcp" $"($chunk_port)/tcp" $"($media_port)/tcp" $"($vreji_port)/tcp" $"($web_port)/tcp" $"($nginx_port)/tcp" out+err> /dev/null }
	sleep 300ms

	stack_nginx_conf $t $root



	# Spawn a service in the background, pid → logs/<name>.pid
	let spawn = {|name: string, port: int, extra: record|
		let svc_env = $keys | merge {
			SOCKET: $"127.0.0.1:($port)"
			URL: $"http://localhost:($port)"
			DB_PATH: $"($t)/($name).db.json"
			CACHE_PATH: $"($t)/($name).cache.json"
			DB_BACKUP_FOLDER: $"($t)/($name)_back"
			DB_PATH_LOG: $"($t)/vreji_($name)"
			WEB_DIST: $"web/dist/($name)"
			RATE_LIMIT_FACTOR: "1000"
		} | merge $extra
		with-env $svc_env {
			^sh -c $"nohup '($root)/target/($profile)/($name)' > '($t)/logs/($name).log' 2>&1 & echo \$! > '($t)/logs/($name).pid'"
		}
	}
	if $one_binary {
		# One process, the same three ports. Every name that differs per
		# service carries its prefix (common::conf: {SERVICE}_{NAME}, then
		# {NAME}) — which is the whole of M3's config change.
		let node_env = $keys | merge {
			AUTH_SOCKET: $"127.0.0.1:($auth_port)"
			AUTH_URL: $"http://localhost:($auth_port)"
			AUTH_DB_PATH: $"($t)/auth.db.json"
			AUTH_CACHE_PATH: $"($t)/auth.cache.json"
			AUTH_DB_BACKUP_FOLDER: $"($t)/auth_back"
			CHUNK_SOCKET: $"127.0.0.1:($chunk_port)"
			CHUNK_URL: $"http://localhost:($chunk_port)"
			CHUNK_DB_PATH: $"($t)/chunk.db.json"
			CHUNK_CACHE_PATH: $"($t)/chunk.cache.json"
			CHUNK_DB_BACKUP_FOLDER: $"($t)/chunk_back"
			MEDIA_SOCKET: $"127.0.0.1:($media_port)"
			MEDIA_URL: $"http://localhost:($media_port)"
			MEDIA_DB_PATH: $"($t)/media.db.json"
			MEDIA_CACHE_PATH: $"($t)/media.cache.json"
			MEDIA_DB_BACKUP_FOLDER: $"($t)/media_back"
			MEDIA_MEDIA_FOLDER: $"($t)/media"
			MEDIA_CACHE_FOLDER: $"($t)/media_cache"
			VREJI_SOCKET: $"127.0.0.1:($vreji_port)"
			VREJI_URL: $"http://localhost:($vreji_port)"
			POOL_FOLDER: $"($t)/pool"
			DB_PATH_LOG: $"($t)/vreji_node"
			TALEBOX_WEB_SOCKET: $"127.0.0.1:($web_port)"
			TALEBOX_WEB_DIST: $"($root)/web/dist"
			TALEBOX_FIRST_BOOT: "0"
			RATE_LIMIT_FACTOR: "1000"
		}
		with-env $node_env {
			^sh -c $"nohup '($root)/target/($profile)/talebox' > '($t)/logs/talebox.log' 2>&1 & echo \$! > '($t)/logs/talebox.pid'"
		}
		print $"[stack] one binary spawned \(web on :($web_port)\)"
	} else {
		do $spawn "auth" $auth_port {}
		do $spawn "chunk" $chunk_port {}
		# media's own two folders; converters are picked up from PATH at boot, and
		# MEDIA_XACCEL stays off so nothing depends on sites/media.internal
		do $spawn "media" $media_port {
			MEDIA_FOLDER: $"($t)/media"
			CACHE_FOLDER: $"($t)/media_cache"
		}
		print "[stack] services spawned"
	}

	# The shipped nginx.conf names no `pid` — nginx.sh passes it, because the
	# compiled default is /run/nginx.pid and that needs root. Same here.
	^nginx -p $t -c nginx.conf -g "pid logs/nginx.pid;"
	print "[stack] nginx up, checking liveness…"
	sleep 500ms

	# Fail fast if anything died on startup
	for name in (if $one_binary { [talebox] } else { [auth chunk media] }) {
		let pid = (open $"($t)/logs/($name).pid" | into int)
		if not (try { ^kill -0 $pid; true } catch { false }) {
			stack_down
			error make {msg: $"($name) died on startup, see ($t)/logs/($name).log"}
		}
	}

	print "[stack] waiting for stack…"
	let up = (try { with-env { E2E_BASE: $node } { ^node web/e2e/wait_up.mjs }; true } catch { false })
	if not $up {
		stack_down
		error make {msg: $"Stack didn't come up, see ($t)/logs/"}
	}

	print $"[stack] up at ($node)"

	# Seed a default super admin so the door is usable without a terminal.
	# The auth service promotes the first registered user to super admin
	# (see slepau/auth/src/ends/mod.rs::register), so this is idempotent
	# only against an empty db — `stack_up` wipes the db above, so it always
	# runs against emptiness.
	print "[stack] seeding default super user 'rubend'…"
	let reg_body = ({user: "rubend", pass: "rdpmzxqwer"} | to json -r)
	let reg = (try {
		with-env {E2E_BASE: $node} {
			^node -e "const b=process.argv[1];fetch(process.env.E2E_BASE+'/auth/register',{method:'POST',headers:{'content-type':'application/json'},body:b}).then(r=>process.exit(r.ok?0:1)).catch(()=>process.exit(1))" $reg_body
		}
		true
	} catch { false })
	if not $reg {
		print "[stack] WARNING: default super user seeding failed; register manually at /login"
	} else {
		print "[stack] default super user ready: rubend / rdpmzxqwer"
	}

	print $"[stack] logs: ($t)/logs/"
	print $"  tail -f ($t)/logs/chunk.log"
	$node
}

# Writes the stack's nginx config by **templating the one we ship**
# (`config/nginx/nginx.conf` + `sites/monolithic.conf`), never by hand-rolling a
# second one.
#
# Why it matters: a hand-written "minimal" config drifts, and the drift is
# invisible from the app. The first version of this omitted `include
# mime.types`, so nginx served every `.js` as its built-in `default_type`
# (`text/plain`) and browsers refused every module script — Firefox reports that
# as `NS_ERROR_CORRUPTED_CONTENT`, which reads like a compression bug. The app
# never noticed, because its assets come from Tauri's asset protocol; only the
# guest door broke. Templating the real thing makes that class of bug
# impossible.
#
# Four things genuinely have to differ, and nothing else does:
#   - the listen port, so no sudo is needed \(:80 wants root\)
#   - the upstream ports, so a dev stack on 4001-4003 can keep running
#   - the web/media roots, which is what config/nginx/nginx.sh already
#     substitutes for run_nginx, through the same #MARKER comments
#   - temp paths, because we run unprivileged
#
# Substitutions land on *copies*: nginx.sh sed's the tracked files in place
# \(which is why they hold someone's absolute paths in git\); the stack must not.
def stack_nginx_conf [t: string, root: string] {
	let web = $"($root)/web/dist"

	# Only monolithic's own files. nginx.conf does `include sites/*.conf`, so
	# leaving the per-subdomain server blocks out is how we select the layout.
	cp config/nginx/mime.types $"($t)/mime.types"
	for f in [monolithic.conf slepau.part stream.part media.part media.internal login.location] {
		cp $"config/nginx/sites/($f)" $"($t)/sites/($f)"
	}

	# The brotli module is loaded by absolute path on nginx.conf's first line.
	# It's a hard requirement for run_nginx; here it degrades instead, so a box
	# without it still gets a stack \(Parcel writes an uncompressed twin beside
	# every .br\).
	let brotli = "/usr/lib/nginx/modules/ngx_http_brotli_static_module.so"
	let has_brotli = ($brotli | path exists)
	if not $has_brotli {
		print "[stack] no brotli_static module; serving uncompressed assets"
	}

	# Unprivileged: nginx's default temp paths live under /var/lib/nginx, and
	# they're http-context, so they can't ride along on `-g`.
	let temp_paths = "http {
  client_body_temp_path logs/body;
  proxy_temp_path logs/proxy;
  fastcgi_temp_path logs/fastcgi;
  uwsgi_temp_path logs/uwsgi;
  scgi_temp_path logs/scgi;"
	mut conf = (open config/nginx/nginx.conf | str replace "http {" $temp_paths)
	if not $has_brotli {
		$conf = ($conf | str replace --all --regex '(?m)^load_module.*$' "")
	}
	$conf | save --force $"($t)/nginx.conf"

	# `chunk.localhost` resolves to ::1 as well as 127.0.0.1, so both families
	# have to listen or half the clients stall before falling back.
	let listen = $"listen ($STACK_PORTS.nginx) default_server;\n\tlisten [::]:($STACK_PORTS.nginx) default_server;"
	open $"($t)/sites/monolithic.conf"
	| str replace --all "listen 80 default_server;" $listen
	| stack_ports
	| stack_roots $t $web
	| save --force $"($t)/sites/monolithic.conf"

	for f in [login.location media.internal] {
		open $"($t)/sites/($f)" | stack_ports | stack_roots $t $web
		| save --force $"($t)/sites/($f)"
	}
}

def stack_ports []: string -> string {
	$in
	| str replace --all "127.0.0.1:4001" $"127.0.0.1:($STACK_PORTS.auth)"
	| str replace --all "127.0.0.1:4002" $"127.0.0.1:($STACK_PORTS.chunk)"
	| str replace --all "127.0.0.1:4003" $"127.0.0.1:($STACK_PORTS.media)"
}

# The same #MARKER substitutions config/nginx/nginx.sh does for run_nginx,
# applied to a copy instead of to the tracked file.
def stack_roots [t: string, web: string]: string -> string {
	$in
	| str replace --all --regex 'root [^;]*;#TALEBOX' $"root ($web)/talebox;#TALEBOX"
	| str replace --all --regex 'root [^;]*;#WEB_MONO' $"root ($web);#WEB_MONO"
	| str replace --all --regex 'alias [^;]*;#WEB_MONO' $"alias ($web)/;#WEB_MONO"
	| str replace --all --regex 'alias [^;]*;#MEDIA_DIR' $"alias ($t)/media/;#MEDIA_DIR"
	| str replace --all --regex 'alias [^;]*;#MEDIA_CACHE_DIR' $"alias ($t)/media_cache/;#MEDIA_CACHE_DIR"
}

# Tears the stack down. Best-effort and silent by design: SIGINT propagates to
# the process group, so the pids are often already gone by the time we look.
export def stack_down [] {
	print "[stack] cleaning up…"
	for name in [auth chunk media talebox nginx] {
		let pidfile = ((stack_dir) | path join $"logs/($name).pid")
		if ($pidfile | path exists) {
			let pid = (open $pidfile | into int)
			do -i { ^kill $pid out+err> /dev/null }
		}
	}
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

# ── the Android signing keystore ────────────────────────────────────────────
#
# The environment first, `keys/` second — the same shape as the iOS lane
# below, for the same reason: a secret belongs in one of those two places
# and in neither `config/` nor git.
#
# It is one more secret in `keys/`, and it is named in the escrow ceremony
# because a recovery kit that rebuilds the estate but not the ability to
# ship a phone an update is half a kit.
const APK_KEYSTORE = "keys/apk-release.jks"
const APK_PASS = "keys/apk-release.pass"
const APK_ALIAS = "keys/apk-release.alias"

# TALEBOX_KEYSTORE, then $K_APK_KEYSTORE, then keys/apk-release.jks.
#
# K_APK_KEYSTORE is the variable `pool` names it by (it never reads it —
# it escrows it), so the two halves of the release lane agree on one path
# without either importing the other.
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

# Puts Gradle's signing inputs where it looks, and says what is missing.
#
# Returns whether the build will be signed. With `required`, a missing
# keystore is an error instead: an unsigned APK cannot update the one on
# anybody's phone, so shipping one from the release lane would be a silent
# dead end rather than a degraded mode.
def apk_signing [required: bool]: nothing -> bool {
	let store = (apk_keystore)
	let pass = (apk_pass)
	if not ($store | path exists) {
		if $required {
			error make {msg: $"No Android keystore at ($store). Generate the family's one with `init_apk_keystore`, or point TALEBOX_KEYSTORE at the one you already have — and escrow it \(docs/talebox_recovery.md\). Android will not install an update signed by a different key, so this cannot be skipped for a release."}
		}
		print $"No keystore at ($store): this will be an unsigned build, good for a phone you own and for nothing else."
		return false
	}
	if $pass == "" {
		error make {msg: $"($store) is here but its password isn't. Set TALEBOX_KEYSTORE_PASS, or put it in ($APK_PASS) — one line, gitignored like every other key."}
	}
	# Gradle reads this file; it lives under gen/ which is gitignored, and it
	# never holds a default.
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

# Generates the family's Android signing keystore. Once, ever.
#
# The toolchain tax, paid once and encoded: `keytool` ships with the JDK
# the Android Gradle Plugin already needs. The password is generated rather
# than invented — same reason the recovery passphrase is — and lands beside
# the keystore so the escrow ceremony picks up both.
export def init_apk_keystore [--alias: string = "talebox", --years: int = 30] {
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

# Android. `--apk` alone is enough to sideload; `--aab` is for the store we
# don't use. Needs the SDK/NDK env documented at the top of this file.
#
# `--signed` is the release lane's spelling: it refuses to build at all
# without the family's keystore, and prints the path of the APK it made so
# `publish_release` can seal exactly that file.
export def build_app_android [--debug, --targets: string = "aarch64", --signed] {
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

	let is_signed = (apk_signing $signed)

	let args = if $debug { ["--apk", "--debug"] } else { ["--apk"] }
	do { cd app/src-tauri; cargo tauri android build ...$args --target $targets }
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

# ── iOS ─────────────────────────────────────────────────────────────────────
#
# The store lane. It is an external dependency (an account, a review, a
# signing identity) with zero architectural feedback: nothing inside the app
# changes for it, which is the whole point. What it costs is encoded here,
# the way Android's keystore is, so nobody has to rediscover it.
#
# The build itself is macOS-only. This repo develops on Linux, so every
# command below refuses with a sentence rather than a missing-Xcode
# backtrace \(see `ios_ready`\).

# Where iOS secrets may live instead of the environment. Gitignored, like
# every other key in this repo, and never written to by anything here.
const IOS_KEYS = "keys/ios"

# Xcode's names for what a build is for. `debugging` is a device you own;
# `app-store-connect` is the lane this workstream is about.
const IOS_EXPORT = "app-store-connect"

# Refuses, with a sentence, when this machine cannot build for iOS.
#
# Every item is a hard external requirement: Apple ships no cross-compiler
# and no linker for anybody else. So the honest thing is to name the piece
# that is missing, not to let `cargo tauri` die somewhere inside xcodebuild
# with a stack trace about a tool that was never going to be there.
def ios_ready [] {
	let os = $nu.os-info.name
	if $os != "macos" {
		error make {msg: $"iOS builds need macOS; this is ($os). Apple ships no toolchain for anything else, so there is no degraded mode to offer — build the store lane on a Mac. Everything else in this repo keeps working here."}
	}
	if (which xcrun | is-empty) {
		error make {msg: "No `xcrun` on PATH. Install Xcode from the App Store, then run `xcode-select --install`."}
	}
	if (which cargo-tauri | is-empty) {
		error make {msg: "No `cargo tauri`. Run `cargo install tauri-cli --version '^2'`."}
	}
	let want = [aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios]
	let have = (^rustup target list --installed | lines | str trim)
	let missing = ($want | where {|t| not ($t in $have) })
	if not ($missing | is-empty) {
		error make {msg: $"Missing rust targets. Run: rustup target add ($missing | str join ' ')"}
	}
	if not ("app/src-tauri/icons/icon.png" | path exists) {
		error make {msg: "app/src-tauri/icons/icon.png is missing; `cargo tauri icon` builds the iOS asset catalog from it."}
	}
}

# The Apple Team ID: the environment first, `keys/ios/team` second.
#
# It is exported as APPLE_DEVELOPMENT_TEAM, which is the variable
# `cargo tauri ios init/build` reads. It is never written into
# tauri.conf.json: one Apple account publishes for every family, and the
# account is the publisher's, not the repo's.
def ios_team []: nothing -> string {
	let from_env = ($env | get -o TALEBOX_APPLE_TEAM | default "")
	if $from_env != "" { return $from_env }
	let file = ($IOS_KEYS | path join "team")
	if ($file | path exists) { return (open --raw $file | str trim) }
	""
}

# The provisioning profile: the environment first, `keys/ios/` second.
# Empty when there is none, which is a debug build's normal state.
def ios_profile []: nothing -> string {
	let from_env = ($env | get -o TALEBOX_IOS_PROFILE | default "")
	if $from_env != "" { return $from_env }
	let found = (glob $"($IOS_KEYS)/*.mobileprovision")
	if ($found | is-empty) { "" } else { $found | first }
}

# Puts the signing inputs where Xcode looks, and says what is missing.
#
# Returns the env record the build runs under. Nothing here imports a
# certificate: a .p12 belongs in a human's login keychain, put there by a
# human who typed the password, and a build script that did it silently
# would be the wrong kind of convenient.
def ios_signing []: nothing -> record {
	let team = (ios_team)
	if $team == "" {
		print "No TALEBOX_APPLE_TEAM (or keys/ios/team): this can only be a simulator build."
		return {}
	}
	let identities = (do -i { ^security find-identity -v -p codesigning } | default "")
	if not ($identities | str contains $team) {
		print $"Team ($team) has no codesigning identity in this keychain."
		print "  Import the .p12 yourself: security import <cert>.p12 -k ~/Library/Keychains/login.keychain-db -T /usr/bin/codesign"
		print "  Then run this again; `security find-identity -v -p codesigning` should list it."
	}
	let profile = (ios_profile)
	if $profile == "" {
		print "No TALEBOX_IOS_PROFILE (or keys/ios/*.mobileprovision); Xcode will look for one it already has."
	} else if ($profile | path exists) {
		let dest = ($nu.home-path | path join "Library/MobileDevice/Provisioning Profiles")
		mkdir $dest
		cp $profile $dest
		print $"Installed ($profile | path basename) for Xcode to find."
	} else {
		error make {msg: $"TALEBOX_IOS_PROFILE points at ($profile), which isn't there."}
	}
	{APPLE_DEVELOPMENT_TEAM: $team}
}

# Creates gen/apple the first time, the way build_app_android does.
def ios_init [] {
	if ("app/src-tauri/gen/apple" | path exists) { return }
	print "No iOS project yet; running `cargo tauri ios init`."
	do { cd app/src-tauri; cargo tauri ios init }
}

# One-time setup for a Mac that has never built this: the Xcode project and
# the icon set. Everything after it is `build_app_ios` / `run_app_ios`.
export def init_app_ios [] {
	load_env_dev
	ios_ready
	with-env (ios_signing) {
		do { cd app/src-tauri; cargo tauri icon icons/icon.png }
		ios_init
	}
	print "app/src-tauri/gen/apple is ready (gitignored, like gen/android)."
}

# The dev loop on a simulator or a plugged-in phone.
#
# The same caveat as everywhere else applies, harder: `cargo tauri ios dev`
# is not the app we ship. Verify anything about routing, storage or asset
# resolution with `build_app_ios --debug`, which uses the asset protocol.
export def run_app_ios [
	--node: string = $DEV_NODE
	--data: string = ".tmp/app"
	--device: string = ""      # a simulator or device name; empty asks
] {
	load_env_dev
	ios_ready
	app_web
	app_dist
	ios_init

	$env.TALEBOX_NODE = $node
	$env.TALEBOX_DATA = $"(pwd)/($data)"
	print $"Running the app against ($node), data in ($data)."
	let args = if $device == "" { [] } else { [$device] }
	with-env (ios_signing) {
		cd app/src-tauri
		cargo tauri ios dev ...$args
	}
}

# The .ipa. `--debug` is a build for a device you own; the default is the
# store lane, which is what this workstream exists for.
#
# One Apple account publishes for every family: the binary is a shell that
# pins *your* node and phones home to nobody, so the review is about the
# shell, and the family's data never touches Apple.
export def build_app_ios [
	--debug
	--export: string = ""      # override the Xcode export method
	--targets: string = "aarch64"
	--open                     # hand the project to Xcode instead of building
] {
	load_env_dev
	ios_ready
	app_web
	app_dist
	ios_init

	let method = if $export != "" {
		$export
	} else if $debug {
		"debugging"
	} else {
		$IOS_EXPORT
	}
	let args = ([
		(if $debug { ["--debug"] } else { [] })
		["--target" $targets "--export-method" $method]
		(if $open { ["--open"] } else { [] })
	] | flatten)

	with-env (ios_signing) {
		do { cd app/src-tauri; cargo tauri ios build ...$args }
	}
	print $"iOS build done \(($method)\); artifacts under app/src-tauri/gen/apple/build/."
	if not $debug {
		print "Upload with Xcode's Organizer, or `xcrun altool --upload-app -f <the .ipa>`."
	}
}

# Type-check + fmt + unit tests of the shell, without a webview in sight.
export def check_app [] {
	load_env_dev
	# The bridge is plain JS with no bundler and no types, and it's the only
	# thing between the webview and the core — so it has a suite of its own.
	node --test app/src/bridge.test.js
	# The Tauri macro embeds app/dist at compile time, and build.rs puts the
	# shell's own screen there — so this works without the Parcel bundles.
	cd app/src-tauri
	cargo check
	cargo fmt -- --check
	cargo test
}
