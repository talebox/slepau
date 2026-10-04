#!/bin/nu

# The dev lane: the whole box in one command, and the pieces when you want
# one on its own. Nothing is written outside `.tmp/`, no sudo (nginx on
# :8000), no `/etc/hosts` (`*.localhost` is loopback by RFC 6761).
#
#   dev up                 # web watch + nginx + the default slepau
#   dev up auth chunk      # just these, behind nginx
#   dev doc                # found the box (record + root key); `dev up` runs it
#   dev claim <user>       # the first account on a box with none (fresh .tmp)
#   dev logs / dev status / dev down

use env.nu *
use nginx.nu *
use stack.nu [spawn_service, pid_alive, pid_of, kill_pidfile, free_ports, assert_spawned, tail_logs, lanes, fed_req]
use lease.nu *
use build.nu *

# Where the dev lane keeps its pids and logs — the lane registry's row
# (stack.nu's `lanes`).
export def dev_run_dir []: nothing -> string { $env.PWD | path join (lanes).dev.run }

# Kills any running `yarn watch` / `parcel watch`, whether we started it
# (pidfile in the dev lane) or not (stray from a killed terminal, another
# lane). A stale parcel cache silently drops entry files after config changes,
# so callers follow this with `rm -rf .parcel-cache dist_watch`.
def kill_stray_watch [] {
	let run = (dev_run_dir)
	let pidfile = $"($run)/web.pid"
	if (pid_alive $pidfile) {
		kill_pidfile $pidfile --signal "-TERM" --group
		sleep 200ms
	}
	# Catch strays the pidfile doesn't cover (killed terminal, other lane).
	do -i { ^pkill -TERM -f 'parcel watch' out+err> /dev/null }
	do -i { ^pkill -TERM -f 'yarn watch' out+err> /dev/null }
	sleep 200ms
	rm -f $pidfile
}

# The services `dev up` starts when you don't name any.
#
# vreji is in here because the front door reads it: the home island's safety
# strip is `GET /vreji/safety`, so a lane without it opens on a member screen
# with its main answer missing.
const DEFAULT_SERVICES = [auth chunk kurji vreji tavla lanli]

# The one binary's dev-lane data dirs — `dev up --node` and `dev node` share
# them (docs/dedup_2026-08-30.md 3.4).
def node_dirs [] {
	# The two `media` folders are KURJI_MEDIA_FOLDER/KURJI_CACHE_FOLDER's
	# *values* (config/talebox/dev.toml), which the rename deliberately left
	# alone — the service renamed, its data at rest did not.
	mkdir .tmp/node .tmp/node/vreji_db .tmp/node/media .tmp/node/media_cache
}

# The runtime env for one service in the dev lane: the shared config, the
# service's own `config/<name>/dev.toml` on top, then the box's other knob
# aliases (the one binary's file read last, so it wins a tie) for whatever this
# env says nothing about — its own word is never overruled.
#
# A knob resolves out of the process's own env, and this lane is one process per
# service: the model urls live in tavla's and lanli's files, so auth — which
# answers the settings page — drew `default` over an address tavla was dialling.
# Only the aliases `config/knobs.toml` declares are read, so plumbing never
# rides along.
export def dev_env [name: string]: nothing -> record {
	let per = $"config/($name)/dev.toml"
	mut e = (open config/dev.toml)
	if ($per | path exists) { $e = ($e | merge (open $per)) }
	let aliases = (open config/knobs.toml | get knob | each {|k| $k | get -o env | default [] })
	let spoken = ($aliases | where {|as| $as | any {|a| not ($e | get -o $a | is-empty) } } | flatten)
	glob config/*/dev.toml | append config/talebox/dev.toml
	| each {|f| open $f | transpose k v } | flatten
	| where {|r| (($aliases | flatten) | any {|a| $a == $r.k }) and $r.k not-in $spoken }
	| reduce -f $e {|r, acc| $acc | upsert $r.k $r.v }
}

# Optional converters `kurji` picks up from PATH at boot. Printed on start
# because "why won't this pdf make a thumbnail" is otherwise a silent mystery.
def media_converters []: nothing -> record {
	{
		pdf: "pdftoppm"
		pdf_text: "pdftotext"
		svg: "rsvg-convert"
		heic: "heif-convert"
		raw: "dcraw_emu"
		magick: "magick"
		video: "ffmpeg"
	}
	| transpose kind bin
	| reduce -f {found: [], missing: []} {|it, acc|
		if (which $it.bin | is-not-empty) {
			$acc | update found ($acc.found | append $it.kind)
		} else {
			$acc | update missing ($acc.missing | append $it.kind)
		}
	}
}

# The `talebox` binary the founding ceremony runs through. The dev lane's
# own build (`target/debug/talebox`, what `dev up --node` and `dev node`
# run), not `build node`'s `out/bin_node/talebox`: a shipped release can
# predate the record format, and a stale `doc init` writes a record this
# tree then refuses — while a signed record is never re-signed. Built when
# missing; cargo alone is enough (docs/ram.md, T2).
export def talebox_path []: nothing -> string {
	let exe = ($env.PWD | path join "target/debug/talebox")
	if not ($exe | path exists) {
		print "[dev] building the talebox binary for the founding ceremony…"
		cargo build --bin talebox
	}
	$exe
}

# Found the box: the record every login needs.
#
# Sessions are box-key-signed and verified against the record in force — a
# box with no record names no key, and auth refuses to mint at all
# (`slepau/auth/src/session.rs`, `ends::mint`). `dev up` and `dev service`
# call this before anything serves.
#
# Both of the lane's pools get one — the per-service `POOL_FOLDER` and the
# one binary's `.tmp/node/pool` (config/talebox/dev.toml): one box, two data
# dirs, one family. `doc init` mints the root pair if there isn't one and
# signs epoch 1, naming this box at the dev front door.
#
# Idempotent by refusal, not overwrite: a record that exists is left exactly
# as it is. Re-signing on every boot would bump the epoch and fence every
# peer and every session — first boot's `Bootstrapped::Already` is the same
# promise.
export def "dev doc" [] {
	load_env_dev

	# The box's keys, whichever pool — one root signs, one family key seals,
	# one node key names this box. Named outright: `DocArgs::resolve` would
	# otherwise fall through the env and `node/` to a data-dir default, and a
	# ceremony that signed with the wrong key would be worse than a refusal.
	let keys = {
		family: ($env | get -o K_FAMILY | default ($env.PWD | path join "keys/family.k"))
		node: ($env | get -o K_NODE | default ($env.PWD | path join "keys/node.k"))
		root: ($env | get -o K_ROOT | default ($env.PWD | path join "keys/root.k"))
		root_pub: ($env | get -o K_ROOT_PUB | default ($env.PWD | path join "keys/root.pub"))
	}

	# The per-service pool, then the one binary's — read from its own config
	# rather than re-spelled here.
	let node_pool = (open config/talebox/dev.toml | get POOL_FOLDER)
	let pools = ([$env.POOL_FOLDER ($env.PWD | path join $node_pool)] | uniq)
	let missing = ($pools | where {|p| not ($"($p)/fed/doc.json" | path exists) })

	if ($missing | is-empty) {
		# A record with no public half to check it against serves nobody:
		# auth's reader won't open without it (`session::disk_doc`), so every
		# mint fails while `doc show` has nothing to blame. Say it here.
		if not ($keys.root_pub | path exists) {
			error make {msg: $"Placement records exist, but the root public half they verify against is missing at ($keys.root_pub). A box with no root key can't check a session — restore it, or remove the records deliberately."}
		}
		return
	}

	let exe = (talebox_path)
	# The one address the record may name: the node lanes bind `0.0.0.0`,
	# which names no host (`first_boot::my_addrs`), and a record needs a road.
	let addr = $"http://talebox.localhost:((route_ports 'dev').nginx)"

	for pool in $missing {
		print $"[dev] founding this box — no record at ($pool)"
		let flags = [
			doc init
			--household $env.POOL_HOUSEHOLD
			--pool $pool
			--k-family $keys.family
			--k-node $keys.node
			--k-root $keys.root
			--k-root-pub $keys.root_pub
		]
		let r = (with-env {TALEBOX_ADDR: $addr} { ^$exe ...$flags | complete })
		if $r.exit_code != 0 {
			error make {msg: $"`talebox doc init` failed \(($r.exit_code)\):\n($r.stdout)($r.stderr)"}
		}
	}
}

# Brings the whole dev stack up in the background and returns.
export def "dev up" [
	...services: string # which slepau to start (default: DEFAULT_SERVICES above)
	--node # one `talebox` process instead of per-service ones
	--release
	--no-web # don't start `yarn watch`
	--port: int # nginx port (default: routes.toml's lanes.dev.nginx)
	--features: string = $NODE_FEATURES # cargo features for --node; the front-routed pair rides by default
] {
	load_env_dev

	# Sessions are box-key-signed against the record in force, and a box with
	# no record refuses to mint (`slepau/auth/src/session.rs`) — so the record
	# goes down before any service opens. Idempotent, and quiet when it's
	# already there.
	dev doc

	let root = $env.PWD
	let run = (dev_run_dir)
	let ports = (route_ports "dev")
	let cargo = (cargo_profile $release)
	let names = if $node { [talebox] } else if ($services | is-empty) { $DEFAULT_SERVICES } else { $services }
	mkdir $run

	# Re-rendering is how a change to config/routes.toml reaches the box.
	let conf_dir = (nginx render dev --listen ($port | default $ports.nginx) --quiet)
	let listen = ($port | default $ports.nginx)
	print $"[dev] nginx config rendered to ($conf_dir)"

	# `parcel watch` does its own initial build into `web/dist_watch` (the
	# dev HMR lane); `web/dist` is the canonical prod build, kept separate.
	if not $no_web {
		kill_stray_watch
		rm -rf $"($root)/web/.parcel-cache" $"($root)/web/dist_watch"
		# `setsid` puts yarn + parcel in their own process group so `dev down`
		# can kill both with one `kill -$pgid`. The pidfile must hold that
		# group's leader — yarn, the session head — not the wrapper sh, which
		# `setsid` forks away from and then exits (leaving the pidfile stale
		# and `dev down` nothing to kill). So the setsid'd shell writes its
		# own `$$` (which `exec yarn` keeps as both PID and PGID), and `dev
		# down`'s `kill -$pid` reaches the whole group, parcel included.
		# The demo's store page is not in the default watch, so its feature asks
		# for the full target set (`web/targets.js`).
		let watch = (if ($features | str contains "zarci") { "yarn watch:all" } else { "yarn watch" })
		^sh -c $"cd '($root)/web' && setsid sh -c 'echo \$\$ > ($run)/web.pid; exec ($watch)' > '($run)/web.log' 2>&1 &"
		print "[dev] web watch started"
	}

	# `dev up --node` runs the one binary, which serves `web/dist` on :4000
	# (nginx serves `dist_watch` on :8000). Ensure the prod build is fresh —
	# with the store page only when its feature is asked for (`web/targets.js`).
	if $node {
		if ($features | str contains "zarci") { build web --all } else { build web }
	}

	# Built, then spawned — a background `cargo run` hides its compile
	# errors in a log file nobody reads. `--features` only ever applies to
	# the one binary: the per-service lanes build separate packages, whose
	# cargo features these are not.
	let feats = if $node and $features != "" { [--features $features] } else { [] }
	let carrying = if ($feats | is-empty) { "" } else { $" \(features ($features))" }
	print $"[dev] building ($names | str join ', ')($carrying)…"
	let bins = ($names | each {|n| [--bin $n] } | flatten)
	# The two service features are named here, not in a manifest: the tavla a
	# person runs keeps its 50-engine search (`searxng-rs`'s second HTTP/TLS
	# stack), and the samn a person runs is a radio (`samn/radio`, which
	# mounts `linux-embedded-hal` and the antenna modules) — while a bare
	# `cargo build --workspace` (every cold agent build) skips both. Both
	# names are package-qualified, so the one line serves every lane and
	# only takes effect when that package is the one selected.
	cargo build ...$cargo.args ...$bins ...$feats --features tavla/web-search,samn/radio

	for name in $names {
		if (pid_alive $"($run)/($name).pid") {
			print $"[dev] ($name) already running"
			continue
		}
		# The one binary's own first-boot gate is skipped, the stack lane's
		# shape (`node_env`): the record is already founded above, and a
		# backgrounded gate has no TTY for the account/escrow ceremony. The
		# first account is `dev claim`.
		let svc_env = if $name == "talebox" {
			(dev_env "talebox" | merge (open config/talebox/dev.toml) | merge {TALEBOX_FIRST_BOOT: "0"})
		} else {
			(dev_env $name)
		}
		if $name == "talebox" {
			node_dirs
		}
		spawn_service $name $run $svc_env --profile $cargo.profile
	}
	sleep 500ms
	# `--soft`: a dead service here is a line to read, not a lane to abort.
	assert_spawned ($names | each {|n|
		{name: $n, pidfile: $"($run)/($n).pid", log: $"($run)/($n).log"}
	}) --soft

	# A second `dev up` reloads the nginx already running rather than
	# failing to bind — which is how a routes.toml change lands.
	if (pid_alive $"($conf_dir)/logs/nginx.pid") {
		nginx start $"($root)/($conf_dir)" --reload
		print "[dev] nginx reloaded"
	} else {
		nginx start $"($root)/($conf_dir)"
		print "[dev] nginx started"
	}

	let conv = (media_converters)
	print ""
	print $"  Talebox is up  ->  http://talebox.localhost:($listen)"
	print $"  per-app doors  ->  (($names | where {|n| $n != 'talebox'} | each {|n| $'http://($n).localhost:($listen)'}) | str join '  ')"
	print $"  running        ->  ($names | str join ', ') \(pids in ($run)\)"
	print $"  media converters found: ($conv.found | str join ', ')"
	if ($conv.missing | is-not-empty) {
		print $"  …not found \(those source kinds won't convert\): ($conv.missing | str join ', ')"
	}
	print $"  logs           ->  dev logs \(or tail -f ($run)/chunk.log\)"
	print $"  down           ->  dev down"
	print ""
}

# The box's first account, the one auth makes its super.
#
# A wiped `.tmp` leaves an *unclaimed* box, and nothing in the browser can
# claim it: `dev up` runs the standalone auth binary, so the one binary's
# first-boot ceremony never runs, the user map comes up empty (`0 user(s)` in
# the log), and /login only signs in, forgets, or redeems an invite. The one
# arm that claims an empty box is `POST /auth/register` (auth's `ends::register`
# — "it exists for the standalone dev/e2e lanes"), and this is that call with
# the door, the rules and the next step filled in.
#
# It refuses a box that already has people, by design: everybody after the
# first arrives through an invite from the admin panel.
#
#   dev claim rubend                   # asks for the passphrase, twice
#   dev claim rubend --pass hunter2    # for a script — it lands in your history
#   dev claim rubend --door http://talebox.localhost:9000   # a lane on another port
export def "dev claim" [
	user: string
	--pass: string # skip the prompt (goes in your shell history)
	--door: string # default: the dev lane's front door
] {
	# The same two rules the server and the web forms read — never a second
	# copy of them here (config/regex.toml, as `nginx.nu`'s proquint does).
	let rules = (open config/regex.toml)
	if not ($user =~ $rules.USERNAME) {
		error make {msg: $"'($user)' won't do — ($rules.USERNAME_HUMAN)"}
	}

	let pass = if ($pass | is-not-empty) { $pass } else {
		let once = (input --suppress-output $"Passphrase for ($user): ")
		let again = (input --suppress-output "Again: ")
		if $once != $again { error make {msg: "Those don't match, nothing was sent."} }
		$once
	}
	if not ($pass =~ $rules.PASSWORD) {
		error make {msg: $"That passphrase won't do — ($rules.PASSWORD_HUMAN)"}
	}

	let door = ($door | default $"http://talebox.localhost:((route_ports "dev").nginx)")
	let r = (fed_req $"($door)/auth/register" --method POST --json {user: $user, pass: $pass})

	if not $r.up {
		error make {msg: $"($door) isn't answering — is `dev up` running?"}
	}
	if $r.status < 200 or $r.status >= 300 {
		# The box's own sentence, not a second one written here: a refusal
		# arrives either as plain text ("This box already has its people…")
		# or as one typed pair (`{"InvalidUsername": "…"}`).
		let why = (try { $r.body | from json | values | first } catch { $r.body })
		error make {msg: $"($door) said no: ($why)"}
	}

	print $r.body
	print $"Sign in at ($door)/login"
}

# Tails the dev lane's logs. `dev logs chunk` for one, no argument for all.
export def "dev logs" [name?: string] {
	let run = (dev_run_dir)
	let files = if ($name | is-empty) {
		(glob $"($run)/*.log")
	} else {
		[$"($run)/($name).log"]
	}
	tail_logs $files $"in ($run)"
}

# The pid files a lane writes. `--all` is every lane in the registry
# (stack.nu's `lanes`, docs/dedup_2026-08-30.md 1.2) plus every rendered
# nginx prefix and every leased run's home (lease.nu) — never a hand-kept
# list, which is how `.tmp/app_e2e` got lost.
def pidfiles [all: bool]: nothing -> list<string> {
	let globs = if $all {
		(lanes | values | get run | each {|d| $"($d)/*.pid" })
		| append (lane_leases | where live | get home | each {|h| $"($h)/**/*.pid" })
		| append ".tmp/nginx/*/logs/*.pid"
	} else {
		[$"((lanes).dev.run)/*.pid" ".tmp/nginx/dev/logs/*.pid"]
	}
	$globs | each {|g| glob $g } | flatten
}

# Every port config/routes.toml names, in any lane it names — plus every
# port a live lease holds, so `--all` can see (and free) a shifted lane.
def all_ports []: nothing -> list<int> {
	let table = ((load_routes).lanes | columns)
	| each {|lane| route_ports $lane | values }
	| flatten
	let leased = (lane_leases | where live | each {|l|
		$l.lanes | each {|ln| route_ports $ln --shift $l.shift | values } | flatten
	} | flatten)
	$table | append $leased | uniq
}

# Is anything bound to this port? `fuser` exits non-zero when nothing is.
def port_taken [port: int]: nothing -> bool {
	(do -i { ^fuser $"($port)/tcp" } | complete | get exit_code) == 0
}

# Tears the dev lane down, from the pid files — never `ps | find cargo`,
# which kills every cargo on the box. `--all` also frees the table's ports,
# for the leftover a missing pid file hides.
export def "dev down" [--all, --force] {
	let signal = if $force { "-KILL" } else { "-TERM" }
	for pidfile in (pidfiles $all) {
		if (pid_alive $pidfile) {
			print $"[dev] stopping ($pidfile | path basename | str replace '.pid' '') \((pid_of $pidfile)\)"
			# `--group`: `yarn watch` is a shell that forks parcel, and killing
			# the shell alone leaves the watcher holding its port.
			kill_pidfile $pidfile --signal $signal --group
		}
		rm -f $pidfile
	}
	if $all { free_ports (all_ports) --signal $signal } else { sleep 300ms }
	if $all {
		# The kills above are the ground truth; the leases go with them, so
		# the ports are claimable the moment this returns.
		for l in (lane_leases) {
			lane_release ($l.home | path expand)
			lane_forget $l
		}
	}
	print "[dev] stopped"
}

# The rows a leased run contributes to `dev status --all`: its pid files,
# its suite's label, and the port the routing table says each name answers
# on — a fed box's path (`north/logs/talebox.pid`) says which lane it runs.
def leased_procs []: nothing -> list<record> {
	lane_leases | where live | each {|l|
		glob $"($l.home)/**/*.pid" | each {|f|
			let name = ($f | path basename | str replace ".pid" "")
			let rel = ($f | path relative-to $l.home | path split)
			# A shift-0 home's recursive glob also sees the runs *under* it
			# (`.tmp/fed/1000/...`); those belong to that run's own lease. A
			# lane's pid files are at most three deep (`box/logs/x.pid`).
			if ($rel | length) > 3 { null } else {
				let key = if $name == "talebox" { "web" } else { $name }
				let port = if ($rel | length) >= 3 {
					let box = ($rel | get (($rel | length) - 3))
					(route_ports $"fed_($box)" --shift $l.shift | get -o $key)
				} else {
					(route_ports $l.lane --shift $l.shift | get -o $key)
				}
				{lane: $l.suite, name: $name, pid: (pid_of $f), up: (pid_alive $f), port: $port}
			}
		} | compact
	} | flatten
}

# What's running, from the pid files and the routing table's ports. `--all`
# covers every lane — the registry's and every live lease's — and adds any
# port answering that no pid file explains.
export def "dev status" [--all]: nothing -> table {
	let known_lanes = if $all { lanes } else { {dev: (lanes).dev} }
	let procs = ($known_lanes | transpose lane info | each {|it|
		# Each lane names its routes.toml ports row in the registry (stack.nu's
		# `lanes`) — the campsite Pi's included, [lanes.fed_campsite].
		let ports = (route_ports $it.info.ports)
		glob $"($it.info.run)/*.pid" | each {|f|
			let name = ($f | path basename | str replace ".pid" "")
			{lane: $it.lane, name: $name, pid: (pid_of $f), up: (pid_alive $f), port: ($ports | get -o $name)}
		}
	} | flatten)

	let nginx_pids = if $all { (glob ".tmp/nginx/*/logs/nginx.pid") } else { [".tmp/nginx/dev/logs/nginx.pid"] }
	let route_lanes = ((load_routes).lanes | columns)
	let nginxes = ($nginx_pids | each {|f|
		let lane = ($f | path dirname | path dirname | path basename)
		{lane: $lane, name: "nginx", pid: (pid_of $f), up: (pid_alive $f), port: ((route_ports (if $lane in $route_lanes { $lane } else { "dev" })).nginx)}
	})

	let known = ($procs | append $nginxes | append (leased_procs))
	if not $all { return $known }

	let seen = ($known | where up | get port | compact)
	let strays = (all_ports | where {|p| ($p not-in $seen) and (port_taken $p) }
		| each {|p| {lane: "?", name: "stray", pid: null, up: true, port: $p} })
	$known | append $strays
}

# `cargo check` over the workspace. Bare cargo builds this repo fine now —
# `common/build.rs` and friends bake the grammar (docs/ram.md, T2) — the
# env is loaded because the other `dev` lanes want config/dev.toml.
export def check [] {
	load_env_dev

	cargo check
}

# Sets up a new clone: the keys and dirs a dev box needs.
export def "dev setup" [] {
	load_env_dev

	mkdir keys
	mkdir .tmp/vreji_db
	cargo run --bin gen_key
	print $"Ready. `dev up` brings the whole box up at http://talebox.localhost:((route_ports 'dev').nginx)."
}

# A yarn script in web/: `watch`, `build`, `clean`.
export def "dev web" [script: string] {
	load_env_dev

	if $script == 'watch' {
		kill_stray_watch
	}

	enter web
		if $script == 'clean' {
			rm -rf .parcel-cache dist dist_watch
		} else if $script == 'watch' {
			rm -rf .parcel-cache dist_watch
			yarn $script
		} else {
			yarn $script
		}
	dexit
}

# One slepau, in the foreground, for focused work on it, on the same env
# `dev up` would have given it.
export def "dev service" [name: string, --release] {
	load_env_dev
	# The record a login needs, same as `dev up` — a single service is still a
	# box that must be founded before it can mint a session.
	dev doc
	let args = if $release { [--release --bin $name] } else { [--bin $name] }
	# The same spelling as `dev up`'s build line, for the same reason:
	# tavla's search and samn's radio are not manifest defaults, so the
	# service a person works on in the foreground names them. A no-op flag
	# for the other slepau.
	let feats = match $name {
		"tavla" => [--features tavla/web-search]
		"samn" => [--features samn/radio]
		_ => []
	}
	with-env (dev_env $name) { cargo run ...$args ...$feats }
}

# The one binary in the foreground: every carried slepau in one process, on
# the ports nginx already proxies to, plus the web dist on :4000. Its data
# lives under .tmp/node, so the two lanes can't fight over a file.
#
#   dev node                          # NODE_FEATURES ride by default (front-routed)
#   dev node --features samn,zarci    # add the radio and the store (the
#                                     # radio rides samn's own `samn/radio`,
#                                     # forwarded by `slepau/talebox/Cargo.toml`;
#                                     # the store's page rides `build web --all`)
#   dev node --features ''            # the bare build, for a feature-off check
export def "dev node" [--release, --features: string = $NODE_FEATURES] {
	load_env_dev
	# Founding first: `dev doc` loads the shared env itself, before the node's
	# own config lands on top of it (and overwrites `POOL_FOLDER`).
	dev doc
	open "config/talebox/dev.toml" | load-env

	# Same skipped gate as `dev up --node` — the two share `.tmp/node`, so
	# whether the ceremony ran would depend on which one you used first. The
	# dev lane's account path is `dev claim`.
	$env.TALEBOX_FIRST_BOOT = "0"

	# The binary serves `web/dist` on :4000 (nginx serves `dist_watch` on
	# :8000); ensure the prod build is fresh. The store page is not in the
	# default dist, so asking for its feature asks for the full target set.
	if ($features | str contains "zarci") { build web --all } else { build web }

	node_dirs

	mut args = [--bin talebox]
	if $release { $args = ($args | append "--release") }
	if $features != "" { $args = ($args | append [--features $features]) }

	cargo run ...$args
}

# nginx alone, in the foreground, against a freshly rendered dev config.
#
#   dev nginx --port 80 --sudo   # the real front door
export def "dev nginx" [--port: int, --sudo] {
	let listen = ($port | default (route_ports "dev").nginx)
	let dir = (nginx render dev --listen $listen)
	let prefix = $"($env.PWD)/($dir)"
	print $"\nTalebox -> http://talebox.localhost:($listen)\n"
	if $sudo {
		^sudo nginx -g $"daemon off;pid /tmp/nginx.pid;user (whoami);" -p $prefix -c nginx.conf
	} else {
		nginx start $prefix --foreground
	}
}

# --- dacru: the filesystem door, against the dev lane ---------------------
#
#   dev up                          # first, so a node answers
#   dev dacru login <user>          # dacru's own dev fallback is chunk.localhost:8000
#   mkdir .tmp/dacru_mount; dev dacru mount .tmp/dacru_mount   # Ctrl-C unmounts
#   dev dacru status / logout / ingest / adopt / trash / watch / pin / rm
#   dev dacru -- watch ~/notes --every 30   # a bare `--` before any dacru flag

# Runs dacru against the dev lane: everything after `dev dacru` goes to the
# binary as-is, env loaded (config/dev.toml, at runtime), with its own data dir
# (.tmp/dacru) so it never touches a real ~/.local/share/dacru install.
export def "dev dacru" [...args: string] {
	load_env_dev
	let data = ($env.PWD | path join ".tmp/dacru")
	mkdir $data
	# Expanding `~` is the shell's job, and a `string` parameter is where it
	# stops being done: nushell expands a tilde for a `path` argument, and
	# these have to be strings — most of them are verbs and flags, and
	# `rehearse` resolved as a path is an absolute path to nowhere. So the
	# ones that plainly are paths get it back, and `dacru rehearse ~/screens`
	# reaches the binary as the folder the human meant.
	let args = ($args | each {|a|
		if ($a | str starts-with "~") { $a | path expand --no-symlink } else { $a }
	})
	cargo run --bin dacru -- --data $data ...$args
}
