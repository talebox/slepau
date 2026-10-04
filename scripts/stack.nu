#!/bin/nu

# One throwaway stack — nginx + services on the `stack` lane (+120) — for
# every caller that needs one: `app stack`, `test e2e`.
#
# Config, keys, dbs, pidfiles and logs all live under one directory, so
# `stack down` can find it from a different shell than `stack up`.

use env.nu *
use nginx.nu *
use build.nu *
use lease.nu *
use weather.nu [weather_spawn, weather_stop, weather_ports]

# Every lane the repo can raise: the lane home a suite passes as `--dir`
# (`home`), where its pids and logs land (`run`), and which ports row of
# config/routes.toml it answers on. **The one lane registry**
# (docs/dedup_2026-08-30.md 1.2): `dev status --all`/`dev down --all`,
# test.nu's suites and fed.nu all read it — a lane not listed here is a
# lane whose leftovers nothing can find (the `.tmp/app_e2e` hole was real).
export def lanes []: nothing -> record {
	{
		dev: {home: ".tmp/run", run: ".tmp/run", ports: "dev"}
		stack: {home: ".tmp/app_stack", run: ".tmp/app_stack/logs", ports: "stack"}
		# The pixels lane (`web/e2e/pixels/shoot.mjs`) raises its stack at the
		# **main checkout's** `.tmp/pixels/stack` — resolved from git, so the
		# evidence and a reaped worktree's stack both outlive the worktree
		# that ran it. Registered here for the second half of that: a stack a
		# `.mush/wt/N` left behind is `dev status --all`/`dev down --all`
		# from the main checkout, and nothing else would know its pidfiles.
		pixels: {home: ".tmp/pixels/stack", run: ".tmp/pixels/stack/logs", ports: "stack"}
		# `test e2e` and `test app` run on the stack lane's ports, each in its
		# own directory so an interrupted suite can't poison `app stack`.
		e2e: {home: ".tmp/e2e", run: ".tmp/e2e/logs", ports: "stack"}
		app_e2e: {home: ".tmp/app_e2e", run: ".tmp/app_e2e/logs", ports: "stack"}
		drill: {home: ".tmp/drill", run: ".tmp/drill/logs", ports: "stack"}
		fed_north: {home: ".tmp/fed", run: ".tmp/fed/north/logs", ports: "fed_north"}
		fed_south: {home: ".tmp/fed", run: ".tmp/fed/south/logs", ports: "fed_south"}
		fed_campsite: {home: ".tmp/fed", run: ".tmp/fed/campsite/logs", ports: "fed_campsite"}
	}
}

# **A second signed record: the same family, its one box at a dead address.**
#
# The key-first client boots from a record, not an address, so a suite
# that wants "nobody home" has to hand it a record whose box is
# unreachable — and only the root key can sign one. Signed in a scratch
# copy of `fed/`, so the stack's own
# record in force is never touched.
def stack_dead_record [
	t: string
	root: string
	profile: string
	node: string
]: nothing -> string {
	let exe = $"($root)/target/($profile)/talebox"
	let scratch = $"($t)/deadpool"
	rm -rf $scratch
	mkdir $"($scratch)/fed"
	# The scratch pool starts with **no record in force**, so `Fed::sign` cuts
	# the dead record at epoch 1 — the same epoch the live record is on, and
	# the live one is then re-signed to epoch 2 below. That ordering is the
	# point: a cached dead record must be *older* than the live one, or the
	# family cell's rollback fence would rightly keep the dead box at reunion
	# and the suite would prove nothing. (`Fed::sign` bumps past whatever is
	# in force, so copying the live record here would land both on epoch 2.)
	let body = (open $"($t)/pool/fed/doc.json" | get doc | str replace --all $node "http://127.0.0.1:1")
	# If the spelling ever drifts, the "nobody home" record would still name
	# the live box and the offline halves would pass for the wrong reason.
	if not ($body | str contains "http://127.0.0.1:1") {
		error make {msg: $"the dead record never replaced '($node)' — the doc spelling drifted"}
	}
	$body | save --force $"($t)/dead.doc.toml"
	let args = [
		doc sign --file $"($t)/dead.doc.toml"
		--pool $scratch
		--k-family $"($t)/family.k"
		--k-node $"($t)/node.k"
		--k-root $"($t)/root.k"
		--k-root-pub $"($t)/root.pub"
	]
	let r = (^$exe ...$args | complete)
	if $r.exit_code != 0 {
		error make {msg: $"`talebox doc sign --file` (the dead record) failed \(($r.exit_code)\):\n($r.stdout)($r.stderr)"}
	}
	# …and the live record moves one epoch ahead of it, so a client that
	# cached the dead one moves forward at reunion instead of holding still.
	let grew = (^$exe doc sign
		--pool $"($t)/pool"
		--k-family $"($t)/family.k"
		--k-node $"($t)/node.k"
		--k-root $"($t)/root.k"
		--k-root-pub $"($t)/root.pub"
		| complete)
	if $grew.exit_code != 0 {
		error make {msg: $"`talebox doc sign` (the live record) failed \(($grew.exit_code)\):\n($grew.stdout)($grew.stderr)"}
	}
	$"($scratch)/fed/doc.json"
}

# The lanes the stack's family lives on — see `stack_family`.
#
# The stack's door, the one address its epoch-1 record names: the same
# origin every lane and suite dials.
def stack_node [ports: record]: nothing -> string {
	$"http://chunk.localhost:($ports.nginx)"
}

# **Mints the stack's family and signs its epoch-1 record** — `root.k`,
# `root.pub` and the family/node keys under `$t`, the signed record under
# `$t/pool/fed/doc.json`. Returns the root key in hex and the record file,
# which is exactly `TALEBOX_ROOT` + `TALEBOX_RECORD`.
#
# Through the real CLI (`talebox doc init`), like `fed up`'s ceremony: a
# forged record would prove nothing about key-first boot. The services stay
# unfederated — the record is the *client's* road, and a stack that also
# spoke the wire would be a different lane.
def stack_family [
	t: string
	root: string
	profile: string
	node: string
]: nothing -> record {
	let exe = $"($root)/target/($profile)/talebox"
	# The flags name the pool and every key explicitly, so no dev-shell
	# default can leak in; `TALEBOX_ADDR` is the one dialable address.
	let args = [
		doc init --household stack
		--pool $"($t)/pool"
		--k-family $"($t)/family.k"
		--k-node $"($t)/node.k"
		--k-root $"($t)/root.k"
		--k-root-pub $"($t)/root.pub"
	]
	let r = (with-env {TALEBOX_ADDR: $node} { ^$exe ...$args | complete })
	if $r.exit_code != 0 {
		error make {msg: $"`talebox doc init` failed \(($r.exit_code)\):\n($r.stdout)($r.stderr)"}
	}
	{
		# The record's own spelling for a key: 64 lowercase hex.
		root: (open --raw $"($t)/root.pub" | encode hex | str lowercase)
		record: $"($t)/pool/fed/doc.json"
	}
}

# The services the per-service stack raises — the lane's *intent*, hoisted
# to one list (docs/dedup_2026-08-30.md 2.8). The universe the one binary
# carries is a different thing: routes.toml's `node` marker (`node_slepau`).
#
# lanli is deliberately **not** here, though `[front]` routes `/lanli/*` on
# every box: it is `optional = true` in routes.toml, and the 502 a box
# without it answers is documented as the honest one ("not here") — every
# caller already degrades to it. `test e2e` and `test app` never dial the
# librarian, so a default that carried it would make those lanes heavier (a
# build and a process they pay for and never use) and would quietly change
# the box they describe. A lane that *does* dial it asks, once, with
# `--services` — the pixels lane does (`web/e2e/pixels/`).
const STACK_SERVICES = [auth chunk kurji]

# What `--services` may name: the slepau this per-service stack knows how to
# raise, env and all. The rest of routes.toml's table is still reachable —
# `--one-binary` raises the whole family in one process — but the per-service
# road has no env wired for vreji's records yet.
const STACK_RAISABLE = [auth chunk kurji lanli tavla]

# The per-service set for one `stack up`: the lane's own trio unless
# `--services` names its own. Validated here, so a typo (or a service this
# stack can't raise) is a refusal at `up` — not a stack that comes up
# missing a box its caller needs.
export def stack_names [services: string]: nothing -> list<string> {
	if ($services | is-empty) { return $STACK_SERVICES }
	let names = (
		$services | split row "," | each {|s| $s | str trim } | where {|s| $s != "" }
	)
	if ($names | is-empty) {
		error make {msg: "--services named nothing: it wants a comma-separated list, e.g. auth,chunk,kurji,lanli"}
	}
	let unknown = ($names | where {|n| $n not-in $STACK_RAISABLE })
	if not ($unknown | is-empty) {
		error make {msg: $"--services doesn't know ($unknown | str join ', '): the per-service stack raises ($STACK_RAISABLE | str join ', ') \(the one binary raises the whole family\)"}
	}
	$names
}

# Where a stack lives unless told otherwise.
export def stack_dir []: nothing -> string { $env.PWD | path join (lanes).stack.home }

# The stack lane's ports: `{auth: 4121, …, web: 4120, nginx: 8123}`.
export def stack_ports []: nothing -> record { route_ports "stack" }

# The keys a throwaway stack seals into — all under `$t`, never the repo's
# real `keys/`, which config/dev.toml would otherwise point them at.
#
# The files beside the keys go with them: auth *writes* `devices.json` and
# `revoked.json` (its DB projected, at boot and on every login), and every
# slepau re-reads them by mtime. Left at their `keys/` defaults, a lane's
# auth would overwrite the dev lane's registry with its own seed users, and
# the dev box would forget every device it had enrolled until its next
# restart — a mount then gets "the device isn't enrolled here" every quarter
# hour. Same list as the `tests/it` node harness (`node/mod.rs`).
def stack_keys [t: string]: nothing -> record {
	{
		K_PUBLIC: $"($t)/public.k"
		K_SECRET: $"($t)/secret.k"
		K_FAMILY: $"($t)/family.k"
		K_NODE: $"($t)/node.k"
		# Sessions are box-key-signed against the record in force, and every
		# service verifies against the root public half — a lane that signed
		# its own record but handed the services no root refused every
		# session (and auth panicked minting the first).
		K_ROOT: $"($t)/root.k"
		K_ROOT_PUB: $"($t)/root.pub"
		REVOKED_PATH: $"($t)/revoked.json"
		REVOKED_CARRY_PATH: $"($t)/revoked.carry.json"
		DEVICES_PATH: $"($t)/devices.json"
		PUSH_PATH: $"($t)/push.json"
		# Unset, the default is a bare relative `pocket`, and the dev shell's
		# own `.tmp/pocket` would be inherited.
		POCKET_DIR: $"($t)/pocket"
	}
}

# **The household's clock** (`common::household`, config/knobs.toml
# `household.zone`). `TALEBOX_ZONE` is that knob's env spelling, and this is the
# lane's half of the fact: a spawned service can be told the zone the house
# lives in without anyone turning the knob on a phone. Empty is the knob's own
# default — **the machine's own zone** (`TZ`, then `/etc/localtime`) — and
# nothing here names one: a lane on a host in the house already reads the
# house's, and a container (which has neither `TZ` nor `/etc/localtime`) is the
# one an installer has to tell.
def house_env []: nothing -> record {
	{TALEBOX_ZONE: ($env.TALEBOX_ZONE? | default "")}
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
		# The per-service stack must seal and read the record in *its own*
		# pool: sessions are box-key-signed against the record in force, and
		# without this the caller's ambient `POOL_FOLDER` (the dev shell's
		# `.tmp/pool`) leaks in — the lane's auth then verifies against the
		# dev family and the stack's own record goes unread.
		POOL_FOLDER: $"($t)/pool"
		POOL_HOUSEHOLD: "stack"
	} | merge (house_env)
}

# The slepau the one binary carries: config/routes.toml's `node = true`
# marker, so the universe lives in the routing table
# (docs/dedup_2026-08-30.md 2.8) and a new slepau lands in every lane by
# being marked there, once.
export def node_slepau []: nothing -> list<string> {
	load_routes | get slepau | transpose name svc
	| where {|it| $it.svc | get -o node | default false }
	| get name
}

# The per-service half of the one binary's environment — sockets and urls
# for every carried slepau, db paths under `home` for the ones that keep
# one. **The one copy of this table in nu** (docs/dedup_2026-08-30.md,
# item 1.1): `node_env` below and fed.nu's `fed_env` both build on it, so
# a new slepau lands in every lane by being marked in routes.toml, once.
# The tavla hole this closes was real: three lanes missing `TAVLA_SOCKET`
# had two boxes fighting over the compiled-in `:4000`.
#
# vreji's records are sonnerie's, and tavla's savefiles are markdown under
# its own data folder — neither has a db of its own. tavla's debug default
# is the repo-wide .tmp/tavla, which no lane may share.
export def node_service_env [home: string, ports: record]: nothing -> record {
	mut e = {}
	for name in (node_slepau) {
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
	# kurji's two folders keep their `media` *values* — the rename moved the
	# prefix, never a path (config/talebox/*.toml says why at length).
	$e | merge {
		TAVLA_DATA_FOLDER: $"($home)/tavla"
		KURJI_MEDIA_FOLDER: $"($home)/media"
		KURJI_CACHE_FOLDER: $"($home)/media_cache"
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
	} | merge (node_service_env $t $ports) | merge (house_env)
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

# Kills whatever a pid file names, best-effort, through `pid_of` — which is
# the point (docs/dedup_2026-08-30.md 1.8): nginx truncates its own pid
# file on `-s quit`, and the inline `open | into int` teardowns this
# replaces threw on that instead of killing. `--group` also signals the
# process group: `yarn watch` is a shell that forks parcel, and killing the
# shell alone leaves the watcher holding its port.
# Signals the process a pid file names, then *waits for it to go*: up to
# `--grace` for the polite signal, and SIGKILL if it's still there after.
# A service wedged on a lock never finishes its graceful shutdown, so a
# TERM alone left it running and `down` said "stopped" over a live pid.
export def kill_pidfile [pidfile: string, --signal: string = "", --group, --grace: duration = 5sec] {
	let pid = (pid_of $pidfile)
	if $pid == null { return }
	let args = (if ($signal | is-empty) { [] } else { [$signal] })
	if $group {
		do -i { ^kill ...$args $"-($pid)" out+err> /dev/null }
	}
	do -i { ^kill ...$args $pid out+err> /dev/null }
	if $signal == "-KILL" or $signal == "-9" { return }

	# Poll, rather than sleep the whole grace: a healthy service is gone in
	# well under a second and the lane shouldn't wait on it.
	let step = 100ms
	mut waited = 0sec
	while $waited < $grace {
		if not (alive $pid) { return }
		sleep $step
		$waited = $waited + $step
	}
	if (alive $pid) {
		print $"  ($pidfile | path basename | str replace '.pid' '') \(($pid)\) didn't exit in ($grace) — SIGKILL"
		if $group {
			do -i { ^kill -KILL $"-($pid)" out+err> /dev/null }
		}
		do -i { ^kill -KILL $pid out+err> /dev/null }
		sleep 200ms
	}
}

# `kill -0`: is this pid still around?
def alive [pid: int]: nothing -> bool {
	(do -i { ^kill -0 $pid } | complete | get exit_code) == 0
}

# Frees TCP ports an interrupted run may still hold — the fuser preamble
# every lane runs before binding (docs/dedup_2026-08-30.md 2.4).
# Best-effort by design; the sleep gives the sockets time to actually close.
export def free_ports [ports: list<int>, --signal: string = "-TERM"] {
	let specs = ($ports | uniq | each {|p| $"($p)/tcp" })
	do -i { ^fuser -k $signal ...$specs out+err> /dev/null }
	sleep 300ms
}

# Did anything die on startup? The fail-fast sweep every lane runs right
# after spawning (docs/dedup_2026-08-30.md 2.3). Each entry is
# `{name, pidfile, log}`; `on_fail` is the lane's own teardown, run once
# before the error. `--soft` prints instead of erroring — the dev lane's
# choice: one dead service there is a line to read, not a lane to abort.
export def assert_spawned [procs: list, on_fail?: closure, --soft] {
	for p in $procs {
		if (pid_alive $p.pidfile) { continue }
		if $soft {
			print $"($p.name) died on startup — see ($p.log)"
		} else {
			if $on_fail != null { do $on_fail }
			error make {msg: $"($p.name) died on startup, see ($p.log)"}
		}
	}
}

# Tails a set of log files — the last 40 lines each, then follow. The one
# home of that magic number (docs/dedup_2026-08-30.md 3.2).
export def tail_logs [files: list<string>, where_hint: string] {
	if ($files | is-empty) {
		print $"nothing running \(no logs ($where_hint)\)"
		return
	}
	^tail -n 40 -f ...$files
}

# ── asking a door a question and keeping the answer ────────────────────
#
# Door primitives, not fed-specific (docs/dedup_2026-08-30.md 2.9): they
# live here — the primitives home — so `stack up --seed` and fed.nu's
# walkthroughs share one HTTP shape instead of a nushell one and a
# `node -e "fetch(...)"` one.

# One request, one record: `{up, status, body, location, cookie}`.
#
# Errors are answers here, not exceptions — the whole point of most of these
# is which status came back, and a 409 that raised would be a check that
# couldn't be written. A door that isn't listening at all comes back
# `up: false`, which is itself walkthrough 2's question.
export def fed_req [
	url: string
	--method: string = "GET"
	--json: any # a record, sent as the body
	--cookie: string
	--timeout: duration = 5sec
]: nothing -> record {
	let headers = if ($cookie | is-empty) { {} } else { {cookie: $cookie} }
	try {
		let r = match $method {
			"GET" => (http get --full --allow-errors --redirect-mode manual --max-time $timeout --headers $headers $url)
			"POST" => (http post --full --allow-errors --redirect-mode manual --max-time $timeout --headers $headers --content-type "application/json" $url ($json | default {} | to json -r))
			"PUT" => (http put --full --allow-errors --redirect-mode manual --max-time $timeout --headers $headers --content-type "application/json" $url ($json | default {} | to json -r))
			_ => { error make {msg: $"fed_req doesn't know the method '($method)'"} }
		}
		let hdrs = ($r.headers.response | each {|h| {name: ($h.name | str lowercase), value: $h.value} })
		{
			up: true
			status: $r.status
			# Always a string: nushell parses a json body into a record, and
			# an assertion that wants to say "the refusal named the new owner"
			# should not have to care which one it got.
			body: (fed_text $r.body)
			location: ($hdrs | where name == "location" | get -o 0.value | default "")
			cookie: ($hdrs | where name == "set-cookie" | get -o 0.value | default "")
		}
	} catch {|e|
		{up: false, status: 0, body: ($e.msg? | default ""), location: "", cookie: ""}
	}
}

def fed_text [body: any]: nothing -> string {
	if ($body | describe | str starts-with "string") { return $body }
	try { $body | to json -r } catch { "" }
}

# Registers the box's first user — which auth promotes to super admin and
# gives a Default site with `hosts = ["any"]` — and logs it in. Returns the
# `auth=…` cookie, or "" if either step refused.
export def fed_session [door: string, user: string, pass: string]: nothing -> string {
	fed_req $"($door)/auth/register" --method POST --json {user: $user, pass: $pass} | ignore
	let login = (fed_req $"($door)/login?admin=true" --method POST --json {user: $user, pass: $pass})
	if not $login.up or $login.status != 200 { return "" }
	# Just the `name=value` pair; the Domain the mint stamped is the door's ip
	# and would keep the cookie from ever being sent to the other household —
	# which is the whole thing under test.
	$login.cookie | split row ";" | first | str trim
}

# Brings up nginx + the services in the background and returns
# `{node, root, record, dead_record, ws, dir, ports, profile, names}`. Wipes the previous
# stack's data: a fresh db every time is the point. `root`/`record` are the
# stack's family — the key-first env a client boots from.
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
	--services: string # comma-separated slepau to raise (default auth,chunk,kurji)
	--weather # a tcima shim in front of the door, for suites that want it bad
]: nothing -> record {
	load_env_dev

	# The stack's nginx serves `web/dist`; ensure it's fresh (skip-if-newer
	# no-ops when nothing changed).
	build web

	let root = $env.PWD
	let base = ($dir | default (stack_dir) | path expand)
	# A shift of our own, or the one an outer suite already holds. Set before
	# anything derives a port, so every reader below — the env tables, the
	# nginx render, the weather twins — moves together.
	let lease = (lane_lease $label $base ["stack"] --weather=$weather)
	$env.TALEBOX_LANE_SHIFT = ($lease.shift | into string)
	let t = ($lease.home | path expand)
	let ports = (stack_ports)
	let cargo = (cargo_profile $release)
	let profile = $cargo.profile
	let names = if $one_binary { [talebox] } else { (stack_names ($services | default "")) }

	print $"[(($label))] building services…"
	let weather_bins = if $weather { ["--bin" "tcima"] } else { [] }
	let svc_bins = ($names | each {|n| [--bin $n] } | flatten)
	# `talebox` is here for one thing on a stack that isn't `--one-binary`:
	# the app lanes' key-first env needs a signed family record, and
	# `talebox doc init` is the only tool that mints one honestly. (When the
	# one binary *is* the stack, it's already in `$svc_bins`.)
	let doc_bin = if "talebox" in $names { [] } else { [--bin talebox] }
	cargo build ...$cargo.args ...$svc_bins --bin gen_key ...$doc_bin ...$weather_bins

	# The renderer owns the directory and wipes what it writes into, which is
	# also how the stack's data is wiped — so it goes first. The lease marker
	# lands before anything that can fail, so a bring-up that dies half-way
	# still releases its shift from the lane's own home.
	rm -rf $t
	mkdir $t
	lease_mark $t $lease
	nginx render stack --out $t --web $"($root)/web/dist" --media-dir $"($t)/media" --media-cache-dir $"($t)/media_cache" --quiet
	mkdir ...($names | each {|n| $"($t)/vreji_($n)" }) $"($t)/vreji_node" $"($t)/media" $"($t)/media_cache"

	let keys = (stack_keys $t)
	with-env $keys { ^$"($root)/target/($profile)/gen_key" }
	print $"[(($label))] keys + dirs ready"

	# The stack's family: a real root key and a signed record naming this
	# door, so key-first clients boot from `TALEBOX_ROOT` + `TALEBOX_RECORD`
	# and never from an address (docs/family_client.md, F5).
	let node = (stack_node $ports)
	let family = (stack_family $t $root $profile $node)
	# A key-first client with nobody home: the same family, its box moved to a
	# dead address (the core suite's offline halves).
	let dead_record = (stack_dead_record $t $root $profile $node)
	print $"[(($label))] family ready \(root ($family.root | str substring 0..8)…, record ($family.record))\(, dead record ($dead_record))…"

	# Leftovers from an interrupted run would hold our ports — the weather
	# shim's too, which a previous `--weather` run may hold.
	free_ports ($ports | values | append (weather_ports $ports.nginx | values))

	let logs = $"($t)/logs"
	if $one_binary {
		spawn_service "talebox" $logs (node_env $t $root $keys $ports) --profile $profile
		print $"[($label)] one binary spawned \(web on :($ports.web)\)"
	} else {
		for name in $names {
			# Per-service extras, the things no `{NAME}_{VAR}` convention can
			# guess: kurji's two folders (MEDIA_XACCEL stays off, so nothing
			# depends on sites/media.internal), and the librarian's one address —
			# the per-service lane has no `*_URL` table (`node_service_env` is
			# the one binary's), and a lanli with no `KURJI_URL` idles ("no facts
			# to read") instead of erroring: the island would still be empty and
			# nothing would say why.
			let extra = match $name {
				"kurji" => { {MEDIA_FOLDER: $"($t)/media", CACHE_FOLDER: $"($t)/media_cache"} }
				"lanli" => { {KURJI_URL: $"http://localhost:($ports.kurji)"} }
				# tavla's savefiles are markdown under its own data folder, which no
				# `*_DB_PATH` convention can name; without it the debug build falls
				# back to the repo's `.tmp/tavla`, which every lane would share.
				# `KURJI_URL` is the other half: a tavla with no address for kurji
				# can't hand it the conversations' media references (`claims.rs`).
				"tavla" => { {DATA_FOLDER: $"($t)/tavla", KURJI_URL: $"http://localhost:($ports.kurji)"} }
				_ => { {} }
			}
			spawn_service $name $logs (
				one_env $name ($ports | get $name) $t $keys | merge $extra
			) --profile $profile
		}
		print $"[($label)] services spawned \(($names | str join ', ')\)"
	}

	nginx start $t
	print $"[($label)] nginx up on :($ports.nginx), checking liveness…"
	sleep 500ms

	# Fail fast if anything died on startup
	assert_spawned (($names | append "nginx") | each {|n|
		{name: $n, pidfile: $"($t)/logs/($n).pid", log: $"($t)/logs/($n).log"}
	}) {|| stack down --dir $t }

	print $"[(($label))] waiting for stack…"
	# The JS readiness probe; fed.nu's `fed_alive` asks the same question of a
	# bare box (docs/dedup_2026-08-30.md 3.9 — two protocols, e2e owns this one).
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
		print $"[($label)] seeding default super user '($parts.0)'…"
		let reg = (fed_req $"($node)/auth/register" --method POST --json {user: $parts.0, pass: $parts.1})
		if $reg.up and $reg.status >= 200 and $reg.status < 300 {
			print $"[($label)] default super user ready: ($parts.0) / ($parts.1)"
		} else {
			print $"[($label)] WARNING: seeding failed \(($reg.status): ($reg.body)\); register manually at /login"
		}
	}

	# The weathered door: the same nginx, one shim in front. `E2E_BASE`
	# through it is the one env var a suite needs to run under weather
	# (docs/net_testing.md, instrument 2). The direct door stays what this
	# command reports and waits on — the stack's own health is a different
	# question from the weather it is wearing.
	let weathered = if $weather {
		let w = (weather_ports $ports.nginx)
		weather_spawn $"($t)/weather" $w.control {
			door: {listen: $w.door, upstream: $ports.nginx}
		} --profile $profile
		sleep 200ms
		assert_spawned [{name: "the weather shim", pidfile: $"($t)/weather/tcima.pid", log: $"($t)/weather/tcima.log"}] {|| stack down --dir $t }
		print $"[($label)] weather on the door: http://chunk.localhost:($w.door) \(control :($w.control), clear for now\)"
		{
			door: $"http://chunk.localhost:($w.door)"
			control: $w.control
			links: {door: $"http://127.0.0.1:($w.door)"}
		}
	} else { null }

	print $"[($label)] logs: ($t)/logs/"
	{
		node: $node
		root: $family.root
		record: $family.record
		dead_record: $dead_record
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
# Where a stack lives. The base is the registry's home; a *leased* run's
# home may be a shift subdirectory beside it (lease.nu's `lease_home`), so
# every command that takes `--dir` resolves through here: explicit dir
# first, then the newest live `stack` lease, then the base.
def stack_home [dir: any]: nothing -> string {
	if ($dir | is-not-empty) { return (lease_resolve $dir) }
	let live = (lane_leases | where {|l| ($l | get -o suite) == "stack" and $l.live })
	if ($live | is-empty) { return (stack_dir) }
	($live | sort-by started | last | get home | path expand)
}

export def "stack pause-door" [--dir: string] {
	let t = (stack_home $dir)
	kill_pidfile $"($t)/logs/nginx.pid"
}

# …and the door returns.
export def "stack resume-door" [--dir: string] {
	let t = (stack_home $dir)
	nginx start $t
}

# Tears a stack down. Best-effort: SIGINT propagates to the process group, so
# the pids are often already gone by the time we look. Releases the lane's
# lease, so the ports are free the moment `down` returns.
export def "stack down" [--dir: string] {
	let t = (stack_home $dir)
	print "[stack] cleaning up…"
	# **What the lane raised, not a list we hope matches.** `--one-binary` and
	# `--services` both change the set, and a `down` that killed a fixed trio
	# would leave a lanli holding its port (a later `up` then refuses to
	# start): the lane's own logs directory is the register — every service
	# writes `<logs>/<name>.pid` on the way up. nginx goes last, after the
	# boxes it fronts, so nothing answers a door that is already closed.
	let logs = ($t | path join logs)
	if ($logs | path exists) {
		let pids = (glob $"($logs)/*.pid")
		for f in ($pids | where {|f| ($f | path basename) != "nginx.pid" }) {
			kill_pidfile $f
		}
		for f in ($pids | where {|f| ($f | path basename) == "nginx.pid" }) {
			kill_pidfile $f
		}
	}
	weather_stop $"($t)/weather"
	lane_release $t
}
