#!/bin/nu

# The dev lane: the whole box in one command, and the pieces when you want
# one on its own. Nothing is written outside `.tmp/`, no sudo (nginx on
# :8000), no `/etc/hosts` (`*.localhost` is loopback by RFC 6761).
#
#   dev up                 # web watch + nginx + auth + chunk + media
#   dev up auth chunk      # just these, behind nginx
#   dev logs / dev status / dev down

use env.nu *
use nginx.nu *
use stack.nu [spawn_service, pid_alive, pid_of]
use build.nu *

# Where the dev lane keeps its pids and logs.
export def dev_run_dir []: nothing -> string { $env.PWD | path join ".tmp/run" }

# Kills any running `yarn watch` / `parcel watch`, whether we started it
# (pidfile in the dev lane) or not (stray from a killed terminal, another
# lane). A stale parcel cache silently drops entry files after config changes,
# so callers follow this with `rm -rf .parcel-cache dist_watch`.
def kill_stray_watch [] {
	let run = (dev_run_dir)
	let pidfile = $"($run)/web.pid"
	if (pid_alive $pidfile) {
		let pid = (pid_of $pidfile)
		do -i { ^kill -TERM $"-($pid)" out+err> /dev/null }
		do -i { ^kill -TERM $pid out+err> /dev/null }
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
const DEFAULT_SERVICES = [auth chunk media vreji tavla]

# The runtime env for one service in the dev lane: the shared config, then
# the service's own `config/<name>/dev.toml` on top if it has one.
export def dev_env [name: string]: nothing -> record {
	mut e = (open config/dev.toml)
	let per = $"config/($name)/dev.toml"
	if ($per | path exists) { $e = ($e | merge (open $per)) }
	$e
}

# Optional converters `media` picks up from PATH at boot. Printed on start
# because "why won't this pdf make a thumbnail" is otherwise a silent mystery.
def media_converters []: nothing -> record {
	{
		pdf: "pdftoppm"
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

# Brings the whole dev stack up in the background and returns.
export def "dev up" [
	...services: string # which slepau to start (default: auth chunk media)
	--node # one `talebox` process instead of per-service ones
	--release
	--no-web # don't start `yarn watch`
	--port: int # nginx port (default: routes.toml's lanes.dev.nginx)
] {
	load_env_dev

	let root = $env.PWD
	let run = (dev_run_dir)
	let ports = (route_ports "dev")
	let profile = if $release { "release" } else { "debug" }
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
		^sh -c $"cd '($root)/web' && setsid sh -c 'echo \$\$ > ($run)/web.pid; exec yarn watch' > '($run)/web.log' 2>&1 &"
		print "[dev] web watch started"
	}

	# `dev up --node` runs the one binary, which serves `web/dist` on :4000
	# (nginx serves `dist_watch` on :8000). Ensure the prod build is fresh.
	if $node {
		build web
	}

	# Built, then spawned — a background `cargo run` hides its compile
	# errors in a log file nobody reads.
	print $"[dev] building ($names | str join ', ')…"
	let build_args = if $release { ["--release"] } else { [] }
	let bins = ($names | each {|n| [--bin $n] } | flatten)
	cargo build ...$build_args ...$bins

	for name in $names {
		if (pid_alive $"($run)/($name).pid") {
			print $"[dev] ($name) already running"
			continue
		}
		let svc_env = if $name == "talebox" {
			(dev_env "talebox" | merge (open config/talebox/dev.toml))
		} else {
			(dev_env $name)
		}
		if $name == "talebox" {
			mkdir .tmp/node .tmp/node/vreji_db .tmp/node/media .tmp/node/media_cache
		}
		spawn_service $name $run $svc_env --profile $profile
	}
	sleep 500ms
	for name in $names {
		if not (pid_alive $"($run)/($name).pid") {
			print $"[dev] ($name) died on startup — see ($run)/($name).log"
		}
	}

	# A second `dev up` reloads the nginx already running rather than
	# failing to bind — which is how a routes.toml change lands.
	if (pid_alive $"($conf_dir)/logs/nginx.pid") {
		^nginx -p $"($root)/($conf_dir)" -c nginx.conf -g "pid logs/nginx.pid;" -s reload
		print "[dev] nginx reloaded"
	} else {
		^nginx -p $"($root)/($conf_dir)" -c nginx.conf -g "pid logs/nginx.pid;"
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

# Tails the dev lane's logs. `dev logs chunk` for one, no argument for all.
export def "dev logs" [name?: string] {
	let run = (dev_run_dir)
	let files = if ($name | is-empty) {
		(glob $"($run)/*.log")
	} else {
		[$"($run)/($name).log"]
	}
	if ($files | is-empty) {
		print $"nothing running \(no logs in ($run)\)"
		return
	}
	^tail -n 40 -f ...$files
}

# The pid files a lane writes. `--all` is every lane the repo has.
def pidfiles [all: bool]: nothing -> list<string> {
	let globs = if $all {
		[
			".tmp/run/*.pid" # this lane
			".tmp/app_stack/logs/*.pid" # app stack
			".tmp/e2e/logs/*.pid" # test e2e
			".tmp/fed/*/logs/*.pid" # the two-node lane's boxes, nginx included
			".tmp/nginx/*/logs/*.pid" # every rendered nginx prefix
		]
	} else {
		[".tmp/run/*.pid" ".tmp/nginx/dev/logs/*.pid"]
	}
	$globs | each {|g| glob $g } | flatten
}

# Every port config/routes.toml names, in any lane.
def all_ports []: nothing -> list<int> {
	[dev stack docker fed_north fed_south]
	| each {|lane| route_ports $lane | values }
	| flatten
	| uniq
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
			let pid = (pid_of $pidfile)
			print $"[dev] stopping ($pidfile | path basename | str replace '.pid' '') \(($pid)\)"
			# The negative pid takes the process group with it: `yarn watch`
			# is a shell that forks parcel, and killing the shell alone
			# leaves the watcher holding its port.
			do -i { ^kill $signal $"-($pid)" out+err> /dev/null }
			do -i { ^kill $signal $pid out+err> /dev/null }
		}
		rm -f $pidfile
	}
	if $all {
		let specs = (all_ports | each {|p| $"($p)/tcp" })
		do -i { ^fuser -k $signal ...$specs out+err> /dev/null }
	}
	sleep 300ms
	print "[dev] stopped"
}

# What's running, from the pid files and the routing table's ports. `--all`
# covers every lane, and adds any port answering that no pid file explains.
export def "dev status" [--all]: nothing -> table {
	let lanes = if $all {
		{
			dev: ".tmp/run"
			stack: ".tmp/app_stack/logs"
			e2e: ".tmp/e2e/logs"
			fed_north: ".tmp/fed/north/logs"
			fed_south: ".tmp/fed/south/logs"
		}
	} else {
		{dev: ".tmp/run"}
	}
	let procs = ($lanes | transpose lane dir | each {|it|
		# e2e runs on the stack lane's ports; the fed lanes are their own
		let ports = (route_ports (if $it.lane == "e2e" { "stack" } else { $it.lane }))
		glob $"($it.dir)/*.pid" | each {|f|
			let name = ($f | path basename | str replace ".pid" "")
			{lane: $it.lane, name: $name, pid: (pid_of $f), up: (pid_alive $f), port: ($ports | get -o $name)}
		}
	} | flatten)

	let nginx_pids = if $all { (glob ".tmp/nginx/*/logs/nginx.pid") } else { [".tmp/nginx/dev/logs/nginx.pid"] }
	let nginxes = ($nginx_pids | each {|f|
		let lane = ($f | path dirname | path dirname | path basename)
		{lane: $lane, name: "nginx", pid: (pid_of $f), up: (pid_alive $f), port: ((route_ports (if $lane in [dev stack docker fed_north fed_south] { $lane } else { "dev" })).nginx)}
	})

	let known = ($procs | append $nginxes)
	if not $all { return $known }

	let seen = ($known | where up | get port | compact)
	let strays = (all_ports | where {|p| ($p not-in $seen) and (port_taken $p) }
		| each {|p| {lane: "?", name: "stray", pid: null, up: true, port: $p} })
	$known | append $strays
}

# `cargo check` over the workspace. The REGEX_* vars are read at compile
# time, which is why bare cargo can't build this repo without the env.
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
	print "Ready. `dev up` brings the whole box up at http://talebox.localhost:8000."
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

# One slepau, in the foreground, for focused work on it. Its own config is
# loaded if it has one.
export def "dev service" [name: string, --release] {
	load_env_dev
	let conf = $"config/($name)/dev.toml"
	if ($conf | path exists) { open $conf | load-env }

	mut args = [--bin $name]
	if $release { $args = ($args | prepend "--release") }
	cargo run ...$args
}

# The one binary in the foreground: every carried slepau in one process, on
# the ports nginx already proxies to, plus the web dist on :4000. Its data
# lives under .tmp/node, so the two lanes can't fight over a file.
#
#   dev node --features samn,zarci   # the two behind cargo features
export def "dev node" [--release, --features: string = ""] {
	load_env_dev
	open "config/talebox/dev.toml" | load-env

	# The binary serves `web/dist` on :4000 (nginx serves `dist_watch` on
	# :8000); ensure the prod build is fresh.
	build web

	mkdir .tmp/node .tmp/node/vreji_db .tmp/node/media .tmp/node/media_cache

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
		^nginx -g "daemon off;pid logs/nginx.pid;" -p $prefix -c nginx.conf
	}
}
