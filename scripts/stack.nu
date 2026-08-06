#!/bin/nu

# One throwaway stack, for every caller that needs one.
#
# `scripts/e2e.nu` and `scripts/app.nu` used to carry near-identical copies of
# this: build, wipe a temp dir, mint throwaway keys, spawn services with a
# merged env record, `fuser -k` leftovers, pid files, liveness, `wait_up`,
# teardown. One copy templated the real nginx conf and the other hand-wrote a
# minimal one, which is exactly the drift docs/routing_plan.md is about.
#
# Everything lives under one directory — config, keys, dbs, pidfiles, logs —
# so `stack_down` can find it from a different shell than `stack_up`. Ports
# come from `config/routes.toml`'s `stack` lane (+120), nginx from the same
# table, and the conf is rendered by `scripts/nginx.nu` like every other.

use env.nu *
use nginx.nu *

# Where a stack lives unless told otherwise.
export def stack_dir []: nothing -> string { $env.PWD | path join ".tmp/app_stack" }

# The stack lane's ports: `{auth: 4121, …, web: 4120, nginx: 8123}`.
export def stack_ports []: nothing -> record { route_ports "stack" }

# The keys a throwaway stack seals into. All under `$t`: config/dev.toml
# points K_FAMILY and K_NODE at the repo's real keys/, and a stack that
# sealed into the family's actual sealing key would be neither throwaway
# nor a thing you'd want to `rm -rf`.
def stack_keys [t: string]: nothing -> record {
	{
		K_PRIVATE: $"($t)/private.k"
		K_PUBLIC: $"($t)/public.k"
		K_SECRET: $"($t)/secret.k"
		K_FAMILY: $"($t)/family.k"
		K_NODE: $"($t)/node.k"
	}
}

# One service, out of a temp dir. `RATE_LIMIT_FACTOR` is effectively off:
# a suite drives the stack far harder than a family does, and a token
# bucket firing mid-drain would test the limiter instead of the protocol.
def one_env [name: string, port: int, t: string, keys: record]: nothing -> record {
	$keys | merge {
		SOCKET: $"127.0.0.1:($port)"
		URL: $"http://localhost:($port)"
		DB_PATH: $"($t)/($name).db.json"
		CACHE_PATH: $"($t)/($name).cache.json"
		DB_BACKUP_FOLDER: $"($t)/($name)_back"
		DB_PATH_LOG: $"($t)/vreji_($name)"
		RATE_LIMIT_FACTOR: "1000"
	}
}

# The one binary carrying the same routers on the same ports. Every name
# that differs per service carries its prefix (common::conf resolves
# {SERVICE}_{NAME}, then {NAME}) — that is the whole of what the one
# binary asks of an operator.
def node_env [t: string, root: string, keys: record, ports: record]: nothing -> record {
	mut e = $keys | merge {
		POOL_FOLDER: $"($t)/pool"
		DB_PATH_LOG: $"($t)/vreji_node"
		TALEBOX_WEB_SOCKET: $"127.0.0.1:($ports.web)"
		TALEBOX_WEB_DIST: $"($root)/web/dist"
		TALEBOX_FIRST_BOOT: "0"
		RATE_LIMIT_FACTOR: "1000"
	}
	for name in [auth chunk media vreji] {
		let p = ($name | str uppercase)
		let port = ($ports | get $name)
		$e = ($e | merge {
			$"($p)_SOCKET": $"127.0.0.1:($port)"
			$"($p)_URL": $"http://localhost:($port)"
		})
		# vreji has no db of its own; its records are sonnerie's
		if $name != "vreji" {
			$e = ($e | merge {
				$"($p)_DB_PATH": $"($t)/($name).db.json"
				$"($p)_CACHE_PATH": $"($t)/($name).cache.json"
				$"($p)_DB_BACKUP_FOLDER": $"($t)/($name)_back"
			})
		}
	}
	$e | merge {
		MEDIA_MEDIA_FOLDER: $"($t)/media"
		MEDIA_CACHE_FOLDER: $"($t)/media_cache"
	}
}

# Spawns a built binary in the background: stdout+stderr to
# `<logs>/<bin>.log`, pid to `<logs>/<bin>.pid`. The one spawner — the dev
# loop (scripts/dev.nu) uses it too, with its own env and its own log dir.
export def spawn_service [
	bin: string # the binary under target/<profile>/
	logs: string # the directory to write <bin>.log and <bin>.pid into
	svc_env: record
	--profile: string = "debug"
] {
	let exe = ($env.PWD | path join $"target/($profile)/($bin)")
	with-env $svc_env {
		^sh -c $"nohup '($exe)' > '($logs)/($bin).log' 2>&1 & echo \$! > '($logs)/($bin).pid'"
	}
}

# Is the process a pid file names still alive?
#
# A pid file is often *empty* rather than absent — nginx truncates its own
# on `-s quit` — so an unparseable one means "not running", not an error.
export def pid_alive [pidfile: string]: nothing -> bool {
	let pid = (pid_of $pidfile)
	if $pid == null { return false }
	(do -i { ^kill -0 $pid } | complete | get exit_code) == 0
}

# The pid a pid file names, or null if there isn't a usable one.
export def pid_of [pidfile: string]: nothing -> any {
	if not ($pidfile | path exists) { return null }
	let raw = (open --raw $pidfile | str trim)
	if ($raw | is-empty) { return null }
	try { $raw | into int } catch { null }
}

# Brings up nginx + the services in the background and returns
# `{node, ws, dir, ports, profile, names}`.
#
# Wipes the previous stack's data: a fresh db every time is the point.
#
#   stack_up                                 # -> http://chunk.localhost:8123
#   stack_up --one-binary                    # the M3 release artifact instead
#   stack_up --dir .tmp/e2e --label e2e      # the suite's own corner
#
# `--one-binary` swaps the three service processes for one `talebox`
# process carrying the same three routers on the same three ports. Nothing
# else changes — not the nginx config, not the app, not the ports — which
# is exactly the claim M3 makes and the cheapest way to check it.
export def stack_up [
	--dir: string # the stack's home (default .tmp/app_stack)
	--release
	--one-binary
	--label: string = "stack" # what it calls itself in the log
	--seed: string # "user:pass" to register as the box's first (super) user
	--extra-bins: list<string> = [] # also build these (e2e wants client_headless)
]: nothing -> record {
	load_env_dev

	let root = $env.PWD
	let t = ($dir | default (stack_dir) | path expand)
	let ports = (stack_ports)
	let profile = if $release { "release" } else { "debug" }
	let build_args = if $release { ["--release"] } else { [] }
	let names = if $one_binary { [talebox] } else { [auth chunk media] }

	print $"[($label)] building services…"
	if $one_binary {
		cargo build ...$build_args --bin talebox --bin gen_key
	} else {
		cargo build ...$build_args --bin auth --bin chunk --bin media --bin gen_key
	}

	# The rendered nginx owns the directory, so it goes first: `render_nginx`
	# wipes what it writes into, which is also how the stack's data is wiped.
	rm -rf $t
	render_nginx stack --out $t --web $"($root)/web/dist" --media-dir $"($t)/media" --media-cache-dir $"($t)/media_cache" --quiet
	mkdir $"($t)/vreji_auth" $"($t)/vreji_chunk" $"($t)/vreji_media" $"($t)/vreji_node" $"($t)/media" $"($t)/media_cache"

	let keys = (stack_keys $t)
	with-env $keys { ^$"($root)/target/($profile)/gen_key" }
	print $"[($label)] keys + dirs ready"

	# Kill leftovers from a previous interrupted run: they'd hold our ports
	# and the fresh services would die on bind.
	let taken = ($ports | values | each {|p| $"($p)/tcp" })
	do -i { ^fuser -k -TERM ...$taken out+err> /dev/null }
	sleep 300ms

	let logs = $"($t)/logs"
	if $one_binary {
		spawn_service "talebox" $logs (node_env $t $root $keys $ports) --profile $profile
		print $"[($label)] one binary spawned \(web on :($ports.web)\)"
	} else {
		spawn_service "auth" $logs (one_env "auth" $ports.auth $t $keys) --profile $profile
		spawn_service "chunk" $logs (one_env "chunk" $ports.chunk $t $keys) --profile $profile
		# media's own two folders; converters are picked up from PATH at
		# boot, and MEDIA_XACCEL stays off so nothing depends on
		# sites/media.internal
		spawn_service "media" $logs (
			one_env "media" $ports.media $t $keys
			| merge {MEDIA_FOLDER: $"($t)/media", CACHE_FOLDER: $"($t)/media_cache"}
		) --profile $profile
		print $"[($label)] services spawned"
	}

	# The rendered nginx.conf names no `pid`, because the compiled default
	# is /run/nginx.pid and that needs root.
	^nginx -p $t -c nginx.conf -g "pid logs/nginx.pid;"
	print $"[($label)] nginx up on :($ports.nginx), checking liveness…"
	sleep 500ms

	# Fail fast if anything died on startup
	for name in ($names | append "nginx") {
		if not (pid_alive $"($t)/logs/($name).pid") {
			stack_down --dir $t
			error make {msg: $"($name) died on startup, see ($t)/logs/($name).log"}
		}
	}

	let node = $"http://chunk.localhost:($ports.nginx)"
	print $"[($label)] waiting for stack…"
	let up = (try { with-env {E2E_BASE: $node} { ^node web/e2e/wait_up.mjs }; true } catch { false })
	if not $up {
		stack_down --dir $t
		error make {msg: $"Stack didn't come up, see ($t)/logs/"}
	}
	print $"[($label)] up at ($node)"

	if ($seed | is-not-empty) {
		# The auth service promotes the first registered user to super
		# admin (slepau/auth/src/ends/mod.rs::register), and `stack_up`
		# always runs against an empty db, so this is the box's owner.
		let parts = ($seed | split row ":")
		let body = ({user: $parts.0, pass: $parts.1} | to json -r)
		print $"[($label)] seeding default super user '($parts.0)'…"
		let ok = (try {
			with-env {E2E_BASE: $node} {
				^node -e "const b=process.argv[1];fetch(process.env.E2E_BASE+'/auth/register',{method:'POST',headers:{'content-type':'application/json'},body:b}).then(r=>process.exit(r.ok?0:1)).catch(()=>process.exit(1))" $body
			}
			true
		} catch { false })
		if $ok {
			print $"[($label)] default super user ready: ($parts.0) / ($parts.1)"
		} else {
			print $"[($label)] WARNING: seeding failed; register manually at /login"
		}
	}

	print $"[($label)] logs: ($t)/logs/"
	{
		node: $node
		ws: $"ws://chunk.localhost:($ports.nginx)"
		dir: $t
		ports: $ports
		profile: $profile
		names: $names
	}
}

# Tears a stack down. Best-effort and silent by design: SIGINT propagates to
# the process group, so the pids are often already gone by the time we look.
export def stack_down [--dir: string] {
	let t = ($dir | default (stack_dir) | path expand)
	print "[stack] cleaning up…"
	for name in [auth chunk media talebox nginx] {
		let pidfile = ($t | path join $"logs/($name).pid")
		if ($pidfile | path exists) {
			do -i { ^kill (open $pidfile | into int) out+err> /dev/null }
		}
	}
}
