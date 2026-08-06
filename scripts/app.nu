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
export def run_stack [
	--release
	--data: string = ".tmp/app"
	--bundled
] {
	let node = (stack_up --release=$release)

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

const STACK_PORTS = { auth: 4121, chunk: 4122, media: 4123, nginx: 8123 }

# Brings up nginx + auth + chunk + media in the background and returns the node
# URL. Wipes the previous stack's data: a fresh db every time is the point.
#
# Split out from `run_stack` so both doors can be driven against one stack:
#
#   stack_up                       # -> http://chunk.localhost:8123
#   run_app --node (stack_up)      # the app
#   xdg-open http://chunk.localhost:8123/chunk/app   # the *guest door*, same data
#   stack_down
export def stack_up [--release]: nothing -> string {
	load_env_dev

	let profile = if $release { "release" } else { "debug" }
	let build_args = if $release { ["--release"] } else { [] }
	print "[stack] building services…"
	cargo build ...$build_args --bin auth --bin chunk --bin media --bin gen_key

	let root = $env.PWD
	let t = (stack_dir)
	let auth_port = $STACK_PORTS.auth
	let chunk_port = $STACK_PORTS.chunk
	let media_port = $STACK_PORTS.media
	let nginx_port = $STACK_PORTS.nginx
	let node = $"http://chunk.localhost:($nginx_port)"

	rm -rf $t
	mkdir $"($t)/logs" $"($t)/sites" $"($t)/vreji_auth" $"($t)/vreji_chunk" $"($t)/vreji_media" $"($t)/media" $"($t)/media_cache"

	# PASETO keys, shared by auth + chunk (PASETO local is symmetric)
	let keys = {
		K_PRIVATE: $"($t)/private.k"
		K_PUBLIC:  $"($t)/public.k"
		K_SECRET:  $"($t)/secret.k"
	}
	with-env $keys { ^$"($root)/target/($profile)/gen_key" }
	print "[stack] keys + dirs ready"

	# Kill leftovers from a previous interrupted run
	do -i { ^fuser -k -TERM $"($auth_port)/tcp" $"($chunk_port)/tcp" $"($media_port)/tcp" $"($nginx_port)/tcp" out+err> /dev/null }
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
	do $spawn "auth" $auth_port {}
	do $spawn "chunk" $chunk_port {}
	# media's own two folders; converters are picked up from PATH at boot, and
	# MEDIA_XACCEL stays off so nothing depends on sites/media.internal
	do $spawn "media" $media_port {
		MEDIA_FOLDER: $"($t)/media"
		CACHE_FOLDER: $"($t)/media_cache"
	}
	print "[stack] services spawned"

	# The shipped nginx.conf names no `pid` — nginx.sh passes it, because the
	# compiled default is /run/nginx.pid and that needs root. Same here.
	^nginx -p $t -c nginx.conf -g "pid logs/nginx.pid;"
	print "[stack] nginx up, checking liveness…"
	sleep 500ms

	# Fail fast if anything died on startup
	for name in [auth chunk media] {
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
	for name in [auth chunk media nginx] {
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
