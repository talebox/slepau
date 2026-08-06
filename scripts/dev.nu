#!/bin/nu

# The dev loop, in one terminal.
#
#   run_dev                  # web watch + nginx + auth + chunk + media
#   run_dev auth chunk       # just these, behind nginx
#   run_dev --node           # the one binary instead of per-service processes
#   dev_logs [name]          # tail .tmp/run/*.log
#   stop_dev                 # reads the pid files, kills only ours
#
# No sudo (nginx on :8000, not :80), no `/etc/hosts` (`*.localhost` is
# loopback by RFC 6761), and nothing written outside `.tmp/` — the tracked
# tree stays clean, which is the point of docs/routing_plan.md.
#
# `run_auth` & friends still exist for focused work on one service; this is
# composition, not replacement.

use env.nu *
use nginx.nu *
use stack.nu [spawn_service, pid_alive, pid_of]

# Where the dev loop keeps its pids and logs.
export def dev_run_dir []: nothing -> string { $env.PWD | path join ".tmp/run" }

# The services `run_dev` starts when you don't name any.
const DEFAULT_SERVICES = [auth chunk media]

# The runtime env for one service in the dev lane: the shared config, then
# the service's own on top. `run_lasna` used to load vreji's config here;
# reading `config/<name>/dev.toml` by name is what fixes that.
export def dev_env [name: string]: nothing -> record {
	mut e = (open config/dev.toml)
	let per = $"config/($name)/dev.toml"
	if ($per | path exists) { $e = ($e | merge (open $per)) }
	$e
}

# Optional converters `media` picks up from PATH at boot. Printed on start
# because "why won't this pdf make a thumbnail" is otherwise a silent
# mystery (docs/media-planner.md).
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
export def run_dev [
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

	# 1. The nginx config, always: it's cheap, and re-rendering is how a
	#    change to config/routes.toml reaches the running box.
	let conf_dir = (render_nginx dev --listen ($port | default $ports.nginx) --quiet)
	let listen = ($port | default $ports.nginx)
	print $"[dev] nginx config rendered to ($conf_dir)"

	# 2. The web bundles. Missing dist means every page is a 404, and the
	#    error you'd get instead is a puzzle, so build once, then watch.
	if not $no_web {
		if not ("web/dist" | path exists) {
			print "[dev] no web/dist yet — building it once \(this takes a minute\)…"
			do { cd web; ^yarn build }
		}
		if (pid_alive $"($run)/web.pid") {
			print "[dev] web watch already running"
		} else {
			^sh -c $"cd '($root)/web' && nohup yarn watch > '($run)/web.log' 2>&1 & echo $! > '($run)/web.pid'"
			print "[dev] web watch started"
		}
	}

	# 3. The services. Built, then spawned — a background `cargo run` hides
	#    its compile errors in a log file nobody reads.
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

	# 4. nginx, unprivileged. The rendered nginx.conf names no `pid`
	#    because the compiled default is /run/nginx.pid, which needs root.
	#    A second `run_dev` reloads the one already running rather than
	#    failing to bind — which is how a routes.toml change lands.
	if (pid_alive $"($conf_dir)/logs/nginx.pid") {
		^nginx -p $"($root)/($conf_dir)" -c nginx.conf -g "pid logs/nginx.pid;" -s reload
		print "[dev] nginx reloaded"
	} else {
		^nginx -p $"($root)/($conf_dir)" -c nginx.conf -g "pid logs/nginx.pid;"
		print "[dev] nginx started"
	}

	# 5. Say where the door is, and what's behind it.
	let conv = (media_converters)
	print ""
	print $"  Talebox is up  ->  http://talebox.localhost:($listen)"
	print $"  per-app doors  ->  (($names | where {|n| $n != 'talebox'} | each {|n| $'http://($n).localhost:($listen)'}) | str join '  ')"
	print $"  running        ->  ($names | str join ', ') \(pids in ($run)\)"
	print $"  media converters found: ($conv.found | str join ', ')"
	if ($conv.missing | is-not-empty) {
		print $"  …not found \(those source kinds won't convert\): ($conv.missing | str join ', ')"
	}
	print $"  logs           ->  dev_logs \(or tail -f ($run)/chunk.log\)"
	print $"  stop           ->  stop_dev"
	print ""
}

# Tails the dev loop's logs. `dev_logs chunk` for one, no argument for all.
export def dev_logs [name?: string] {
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

# Stops exactly what `run_dev` started: the pid files, then nginx's.
export def stop_dev [] {
	let run = (dev_run_dir)
	for pidfile in (glob $"($run)/*.pid") {
		let name = ($pidfile | path basename | str replace ".pid" "")
		if (pid_alive $pidfile) {
			let pid = (pid_of $pidfile)
			print $"[dev] stopping ($name) \(($pid)\)"
			# Negative pid: `yarn watch` is a shell that forks parcel, and
			# killing only the shell leaves the watcher holding the port.
			do -i { ^kill -TERM $"-($pid)" out+err> /dev/null }
			do -i { ^kill -TERM $pid out+err> /dev/null }
		}
		rm -f $pidfile
	}
	let nginx_pid = ".tmp/nginx/dev/logs/nginx.pid"
	if (pid_alive $nginx_pid) {
		print "[dev] stopping nginx"
		do -i { ^nginx -p $"($env.PWD)/.tmp/nginx/dev" -c nginx.conf -g "pid logs/nginx.pid;" -s quit out+err> /dev/null }
		sleep 300ms
	}
	rm -f $nginx_pid
	print "[dev] stopped"
}

# What the dev loop is running right now, from the pid files — never from
# `ps | find cargo`, which used to report (and kill) every cargo on the box.
export def dev_status []: nothing -> table {
	let run = (dev_run_dir)
	let ports = (route_ports "dev")
	let procs = (glob $"($run)/*.pid" | each {|pidfile|
		let name = ($pidfile | path basename | str replace ".pid" "")
		{
			name: $name
			pid: (pid_of $pidfile)
			up: (pid_alive $pidfile)
			port: ($ports | get -o $name)
		}
	})
	let nginx_pid = ".tmp/nginx/dev/logs/nginx.pid"
	$procs | append {
		name: "nginx"
		pid: (pid_of $nginx_pid)
		up: (pid_alive $nginx_pid)
		port: $ports.nginx
	}
}
