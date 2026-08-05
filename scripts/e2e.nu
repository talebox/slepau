# End-to-end tests: real nginx + real auth/chunk services bound to test
# ports, driven by a headless Node client (web/e2e/*.test.js).
#
# Everything lives under .tmp/e2e (dbs, keys, logs, nginx prefix) so the
# dev stack and its data are never touched. No sudo: nginx binds 8123.
#
# Usage: nu -c 'source scripts/source.nu; test_e2e'        (debug build)
#        nu -c 'source scripts/source.nu; test_e2e --release'

use env.nu *

const E2E_DIR = ".tmp/e2e"
const AUTH_PORT = 4121
const CHUNK_PORT = 4122
const NGINX_PORT = 8123

export def test_e2e [--release] {
	load_env_dev

	let profile = if $release { "release" } else { "debug" }
	let build_args = if $release { ["--release"] } else { [] }
	print "[e2e] building…"
	# client_headless is the core with no webview attached: it drives the
	# journal/replay/conflict flows the acceptance walkthrough describes
	cargo build ...$build_args --bin auth --bin chunk --bin gen_key
	cargo build ...$build_args -p client --features conn --bin client_headless

	let root = $env.PWD
	let t = ($root | path join $E2E_DIR)
	rm -rf $t
	mkdir $"($t)/logs" $"($t)/sites" $"($t)/vreji_auth" $"($t)/vreji_chunk"

	# PASETO keys, shared by auth + chunk (PASETO local is symmetric)
	let keys = {
		K_PRIVATE: $"($t)/private.k"
		K_PUBLIC: $"($t)/public.k"
		K_SECRET: $"($t)/secret.k"
	}
	with-env $keys { ^$"($root)/target/($profile)/gen_key" }
	print "[e2e] keys + dirs ready"

	# Kill leftovers from a previous interrupted run (they'd hold our
	# ports and make the fresh services die on bind)
	do -i { ^fuser -k -TERM $"($AUTH_PORT)/tcp" $"($CHUNK_PORT)/tcp" $"($NGINX_PORT)/tcp" out+err> /dev/null }
	sleep 300ms

	# The real proxy parts, copied so their nested relative includes
	# resolve under the test prefix
	cp config/nginx/sites/slepau.part config/nginx/sites/stream.part $"($t)/sites/"

	# Minimal test nginx: only what the headless client needs
	$"
worker_processes 1;
pid logs/nginx.pid;
error_log logs/error.log warn;
events { worker_connections 256; }
http {
	access_log logs/access.log;
	client_body_temp_path logs/body;
	proxy_temp_path logs/proxy;
	fastcgi_temp_path logs/fastcgi;
	uwsgi_temp_path logs/uwsgi;
	scgi_temp_path logs/scgi;

	server {
		listen ($NGINX_PORT);
		listen [::]:($NGINX_PORT);
		server_name chunk.localhost;

		location /chunk/stream {
			rewrite ^ /stream break;
			proxy_pass http://127.0.0.1:($CHUNK_PORT);
			include sites/stream.part;
		}
		location /auth/ {
			proxy_pass http://127.0.0.1:($AUTH_PORT)/;
			include sites/slepau.part;
		}
		location /login {
			proxy_pass http://127.0.0.1:($AUTH_PORT);
			include sites/slepau.part;
		}
		location / {
			proxy_pass http://127.0.0.1:($CHUNK_PORT)/;
			include sites/slepau.part;
		}
	}
}
" | save $"($t)/nginx.conf"

	# Spawn a service binary in the background, pid goes to logs/<name>.pid
	let spawn = {|name: string, port: int|
		let svc_env = $keys | merge {
			SOCKET: $"127.0.0.1:($port)"
			URL: $"http://localhost:($port)"
			DB_PATH: $"($t)/($name).db.json"
			CACHE_PATH: $"($t)/($name).cache.json"
			DB_BACKUP_FOLDER: $"($t)/($name)_back"
			DB_PATH_LOG: $"($t)/vreji_($name)"
			WEB_DIST: $"web/dist/($name)"
			# Effectively off: the suite drives the stack far harder than a
			# family does, and a token bucket firing mid-drain would test
			# the limiter instead of the protocol
			RATE_LIMIT_FACTOR: "1000"
		}
		with-env $svc_env {
			^sh -c $"nohup '($root)/target/($profile)/($name)' > '($t)/logs/($name).log' 2>&1 & echo \$! > '($t)/logs/($name).pid'"
		}
	}
	do $spawn "auth" $AUTH_PORT
	do $spawn "chunk" $CHUNK_PORT
	print "[e2e] services spawned"

	let e2e_env = {
		E2E_BASE: $"http://chunk.localhost:($NGINX_PORT)"
		E2E_BASE_WS: $"ws://chunk.localhost:($NGINX_PORT)"
		E2E_CORE_BIN: $"($root)/target/($profile)/client_headless"
	}

	let code = try {
		^nginx -p $t -c nginx.conf
		print "[e2e] nginx up, checking liveness…"

		# Fail fast with a clear message if anything died on startup
		# (e.g. ports taken by a leftover process)
		sleep 500ms
		mut dead = ""
		for name in [auth chunk nginx] {
			let pid = (open $"($t)/logs/($name).pid" | into int)
			let alive = (try { ^kill -0 $pid; true } catch { false })
			if not $alive {
				$dead = $name
				break
			}
		}
		if $dead != "" {
			print $"($dead) died on startup, see ($t)/logs/($dead).log"
			1
		} else {
			# Wait until nginx + both services answer
			print "[e2e] waiting for stack…"
			let up = (try { with-env $e2e_env { ^node web/e2e/wait_up.mjs }; true } catch { false })
			if not $up {
				print $"Stack didn't come up, see ($t)/logs/"
				1
			} else {
				print "[e2e] running tests…"
				# One invocation per file, in this order, on purpose: the
				# *first* register on a fresh db bootstraps the super admin +
				# Default site (stack.test.js's alice), and auth's rate
				# limiter is per-ip for the whole run. `node --test <glob>`
				# would sort the files and run them concurrently.
				try {
					with-env $e2e_env { ^node --test web/e2e/stack.test.js }
					sleep 1sec
					with-env $e2e_env { ^node --test web/e2e/core.test.js }
					0
				} catch { 1 }
			}
		}
	} catch {|e|
		print $e
		1
	}

	# Always tear down
	print "[e2e] cleaning up…"
	do -i { ^kill (
		open $"($t)/logs/auth.pid" | into int
	) (
		open $"($t)/logs/chunk.pid" | into int
	) (
		open $"($t)/logs/nginx.pid" | into int
	) }

	if $code != 0 {
		print $"E2E failed, logs in ($t)/logs/"
		# error make (not exit): fails `nu -c` runs without killing an
		# interactive shell that sourced scripts/source.nu
		error make {msg: "e2e failed"}
	}
	print "E2E passed"
}
