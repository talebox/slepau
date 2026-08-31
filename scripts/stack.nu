#!/bin/nu

# One throwaway stack — nginx + services on the `stack` lane (+120) — for
# every caller that needs one: `app stack`, `test e2e`.
#
# Config, keys, dbs, pidfiles and logs all live under one directory, so
# `stack down` can find it from a different shell than `stack up`.

use env.nu *
use nginx.nu *
use build.nu *
use weather.nu [weather_spawn, weather_stop]

# Where a stack lives unless told otherwise.
export def stack_dir []: nothing -> string { $env.PWD | path join ".tmp/app_stack" }

# The stack lane's ports: `{auth: 4121, …, web: 4120, nginx: 8123}`.
export def stack_ports []: nothing -> record { route_ports "stack" }

# The keys a throwaway stack seals into — all under `$t`, never the repo's
# real `keys/`, which config/dev.toml would otherwise point them at.
def stack_keys [t: string]: nothing -> record {
	{
		K_PRIVATE: $"($t)/private.k"
		K_PUBLIC: $"($t)/public.k"
		K_SECRET: $"($t)/secret.k"
		K_FAMILY: $"($t)/family.k"
		K_NODE: $"($t)/node.k"
	}
}

# One service, out of a temp dir. `RATE_LIMIT_FACTOR` is effectively off: a
# suite drives a stack harder than a family does.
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

# The per-service half of the one binary's environment — sockets and urls
# for every carried slepau, db paths under `home` for the ones that keep
# one. **The one copy of this table in nu** (docs/dedup_2026-08-30.md,
# item 1.1): `node_env` below and fed.nu's `fed_env` both build on it, so
# a new slepau lands in every lane by being added here, once. The tavla
# hole this closes was real: three lanes missing `TAVLA_SOCKET` had two
# boxes fighting over the compiled-in `:4000`.
#
# vreji's records are sonnerie's, and tavla's savefiles are markdown under
# its own data folder — neither has a db of its own. tavla's debug default
# is the repo-wide .tmp/tavla, which no lane may share.
export def node_service_env [home: string, ports: record]: nothing -> record {
	mut e = {}
	for name in [auth chunk media vreji tavla lanli progra] {
		let p = ($name | str uppercase)
		let port = ($ports | get $name)
		$e = ($e | merge {
			$"($p)_SOCKET": $"127.0.0.1:($port)"
			$"($p)_URL": $"http://localhost:($port)"
		})
		if $name not-in [vreji tavla] {
			$e = ($e | merge {
				$"($p)_DB_PATH": $"($home)/($name).db.json"
				$"($p)_CACHE_PATH": $"($home)/($name).cache.json"
				$"($p)_DB_BACKUP_FOLDER": $"($home)/($name)_back"
			})
		}
	}
	$e | merge {
		TAVLA_DATA_FOLDER: $"($home)/tavla"
		MEDIA_MEDIA_FOLDER: $"($home)/media"
		MEDIA_CACHE_FOLDER: $"($home)/media_cache"
	}
}

# The one binary carrying the same routers on the same ports. Per-service
# names carry their prefix (common::conf resolves {SERVICE}_{NAME}, then
# {NAME}).
def node_env [t: string, root: string, keys: record, ports: record]: nothing -> record {
	$keys | merge {
		POOL_FOLDER: $"($t)/pool"
		DB_PATH_LOG: $"($t)/vreji_node"
		TALEBOX_WEB_SOCKET: $"127.0.0.1:($ports.web)"
		TALEBOX_WEB_DIST: $"($root)/web/dist"
		TALEBOX_FIRST_BOOT: "0"
		RATE_LIMIT_FACTOR: "1000"
	} | merge (node_service_env $t $ports)
}

# Spawns a built binary in the background: stdout+stderr to
# `<logs>/<bin>.log`, pid to `<logs>/<bin>.pid`.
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

# Is the process a pid file names still alive? An unparseable file means
# "not running", not an error: nginx truncates its own on `-s quit`.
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
# `{node, ws, dir, ports, profile, names}`. Wipes the previous stack's data:
# a fresh db every time is the point.
#
#   stack up                              # -> http://chunk.localhost:8123
#   stack up --one-binary                 # one `talebox` process instead
#   stack up --dir .tmp/e2e --label e2e   # the suite's own corner
export def "stack up" [
	--dir: string # the stack's home (default .tmp/app_stack)
	--release
	--one-binary
	--label: string = "stack" # what it calls itself in the log
	--seed: string # "user:pass" to register as the box's first (super) user
	--extra-bins: list<string> = [] # also build these (e2e wants client_headless)
	--weather # a tcima shim in front of the door, for suites that want it bad
]: nothing -> record {
	load_env_dev

	# The stack's nginx serves `web/dist`; ensure it's fresh (skip-if-newer
	# no-ops when nothing changed).
	build web

	let root = $env.PWD
	let t = ($dir | default (stack_dir) | path expand)
	let ports = (stack_ports)
	let profile = if $release { "release" } else { "debug" }
	let build_args = if $release { ["--release"] } else { [] }
	let names = if $one_binary { [talebox] } else { [auth chunk media] }

	print $"[($label)] building services…"
	let weather_bins = if $weather { ["--bin" "tcima"] } else { [] }
	if $one_binary {
		cargo build ...$build_args --bin talebox --bin gen_key ...$weather_bins
	} else {
		cargo build ...$build_args --bin auth --bin chunk --bin media --bin gen_key ...$weather_bins
	}

	# The renderer owns the directory and wipes what it writes into, which is
	# also how the stack's data is wiped — so it goes first.
	rm -rf $t
	nginx render stack --out $t --web $"($root)/web/dist" --media-dir $"($t)/media" --media-cache-dir $"($t)/media_cache" --quiet
	mkdir $"($t)/vreji_auth" $"($t)/vreji_chunk" $"($t)/vreji_media" $"($t)/vreji_node" $"($t)/media" $"($t)/media_cache"

	let keys = (stack_keys $t)
	with-env $keys { ^$"($root)/target/($profile)/gen_key" }
	print $"[($label)] keys + dirs ready"

	# Leftovers from an interrupted run would hold our ports — the weather
	# shim's too, which a previous `--weather` run may hold.
	let taken = ($ports | values
		| append [($ports.nginx + 5) ($ports.nginx + 9)]
		| each {|p| $"($p)/tcp" })
	do -i { ^fuser -k -TERM ...$taken out+err> /dev/null }
	sleep 300ms

	let logs = $"($t)/logs"
	if $one_binary {
		spawn_service "talebox" $logs (node_env $t $root $keys $ports) --profile $profile
		print $"[($label)] one binary spawned \(web on :($ports.web)\)"
	} else {
		spawn_service "auth" $logs (one_env "auth" $ports.auth $t $keys) --profile $profile
		spawn_service "chunk" $logs (one_env "chunk" $ports.chunk $t $keys) --profile $profile
		# MEDIA_XACCEL stays off, so nothing depends on sites/media.internal
		spawn_service "media" $logs (
			one_env "media" $ports.media $t $keys
			| merge {MEDIA_FOLDER: $"($t)/media", CACHE_FOLDER: $"($t)/media_cache"}
		) --profile $profile
		print $"[($label)] services spawned"
	}

	# The rendered nginx.conf names no `pid`: the compiled default is
	# /run/nginx.pid, which needs root.
	^nginx -p $t -c nginx.conf -g "pid logs/nginx.pid;"
	print $"[($label)] nginx up on :($ports.nginx), checking liveness…"
	sleep 500ms

	# Fail fast if anything died on startup
	for name in ($names | append "nginx") {
		if not (pid_alive $"($t)/logs/($name).pid") {
			stack down --dir $t
			error make {msg: $"($name) died on startup, see ($t)/logs/($name).log"}
		}
	}

	let node = $"http://chunk.localhost:($ports.nginx)"
	print $"[($label)] waiting for stack…"
	let up = (try { with-env {E2E_BASE: $node} { ^node web/e2e/wait_up.mjs }; true } catch { false })
	if not $up {
		stack down --dir $t
		error make {msg: $"Stack didn't come up, see ($t)/logs/"}
	}
	print $"[($label)] up at ($node)"

	if ($seed | is-not-empty) {
		# auth promotes the first registered user to super admin, and a
		# stack always starts empty — so this is the box's owner.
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

	# The weathered door: the same nginx, one shim in front. `E2E_BASE`
	# through it is the one env var a suite needs to run under weather
	# (docs/net_testing.md, instrument 2). The direct door stays what this
	# command reports and waits on — the stack's own health is a different
	# question from the weather it is wearing.
	let weathered = if $weather {
		let listen = ($ports.nginx + 5)
		let control = ($ports.nginx + 9)
		weather_spawn $"($t)/weather" $control {
			door: {listen: $listen, upstream: $ports.nginx}
		} --profile $profile
		sleep 200ms
		if not (pid_alive $"($t)/weather/tcima.pid") {
			stack down --dir $t
			error make {msg: $"the weather shim died on startup, see ($t)/weather/tcima.log"}
		}
		print $"[($label)] weather on the door: http://chunk.localhost:($listen) \(control :($control), clear for now\)"
		{
			door: $"http://chunk.localhost:($listen)"
			control: $control
			links: {door: $"http://127.0.0.1:($listen)"}
		}
	} else { null }

	print $"[($label)] logs: ($t)/logs/"
	{
		node: $node
		ws: $"ws://chunk.localhost:($ports.nginx)"
		dir: $t
		ports: $ports
		profile: $profile
		names: $names
		weather: $weathered
	}
}

# The door goes dark: nginx stops, the services stay warm. What a phone
# leaving wifi sees (connection refused) — the airplane-mode step of the
# app lane (docs/app_testing.md).
export def "stack pause-door" [--dir: string] {
	let t = ($dir | default (stack_dir) | path expand)
	let pid = (pid_of $"($t)/logs/nginx.pid")
	if $pid != null { do -i { ^kill $pid } }
}

# …and the door returns.
export def "stack resume-door" [--dir: string] {
	let t = ($dir | default (stack_dir) | path expand)
	^nginx -p $t -c nginx.conf -g "pid logs/nginx.pid;"
}

# Tears a stack down. Best-effort: SIGINT propagates to the process group, so
# the pids are often already gone by the time we look.
export def "stack down" [--dir: string] {
	let t = ($dir | default (stack_dir) | path expand)
	print "[stack] cleaning up…"
	for name in [auth chunk media talebox nginx] {
		let pidfile = ($t | path join $"logs/($name).pid")
		if ($pidfile | path exists) {
			do -i { ^kill (open $pidfile | into int) out+err> /dev/null }
		}
	}
	weather_stop $"($t)/weather"
}
