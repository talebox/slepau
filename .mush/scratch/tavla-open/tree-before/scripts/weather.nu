#!/bin/nu

# **Weather at the door** — the nu half of docs/net_testing.md's
# instrument 2. `tcima/` is a userspace TCP shim that sits in front of an
# nginx door and degrades the link *on purpose*: latency, loss, silence,
# refusal, flapping — the network's third state, up but bad, which
# `fed link down`'s clean refusal never rehearses.
#
# No sudo and no netem, by repo law: the shim is a tokio proxy on loopback,
# controlled over a tiny HTTP API the lanes drive with `http post`. One JSON
# line lands on stdout per state change, so a lane's weather.log reads like
# the forecast it is.
#
# The lanes wear it: `fed up --weather` + `fed weather` (fed.nu), and
# `stack up --weather` (stack.nu). This module only knows how to start,
# stop and turn the dial.

# The named profiles tcima speaks. The bin refuses an unknown name with a
# 400 too; the copy here is only for a friendlier message before the POST.
export const WEATHER_PROFILES = [clear rain storm silent refuse flap]

# The shim's ports, off the door it fronts: the weathered twin at +5, the
# control door at +9. **The one place the offsets live**
# (docs/dedup_2026-08-30.md 2.1) — derived from the door so a lane offset
# change carries them along, and so the leftover-port sweeps free the right
# ports.
export def weather_ports [base_nginx: int]: nothing -> record {
	{door: ($base_nginx + 5), control: ($base_nginx + 9)}
}

# Spawns the shim in the background, its whole life under `home`:
# config to tcima.toml, the weather report (stdout) to weather.log,
# stderr to tcima.log, pid to tcima.pid.
export def weather_spawn [
	home: string # the shim's corner of a lane (created if missing)
	control: int # loopback control port
	links: record # name -> {listen: int, upstream: int}, all loopback
	--profile: string = "debug"
] {
	mkdir $home
	let exe = ($env.PWD | path join $"target/($profile)/tcima")
	let config = ([$"control = ($control)"] | append (
		$links | transpose name l | each {|it| [
			""
			$"[links.($it.name)]"
			$"listen = \"127.0.0.1:($it.l.listen)\""
			$"upstream = \"127.0.0.1:($it.l.upstream)\""
		] } | flatten
	) | str join "\n")
	$config | save --force $"($home)/tcima.toml"
	^sh -c $"nohup '($exe)' --config '($home)/tcima.toml' > '($home)/weather.log' 2> '($home)/tcima.log' & echo \$! > '($home)/tcima.pid'"
}

# Best-effort, like every lane teardown: the pid is often already gone.
# (Reads the pid file itself rather than `stack.nu`'s `pid_of` — stack.nu
# uses this module, and a circular import helps nobody.)
export def weather_stop [home: string] {
	let pidfile = $"($home)/tcima.pid"
	if not ($pidfile | path exists) { return }
	let pid = (try { open --raw $pidfile | str trim | into int } catch { null })
	if $pid != null { do -i { ^kill $pid out+err> /dev/null } }
}

# Every link's weather, off the control door.
export def weather_read [control: int]: nothing -> record {
	http get $"http://127.0.0.1:($control)/links"
}

# Sets one link's weather and returns its new state. `body` is any subset
# of {both, to_upstream, to_client}, each a profile name or explicit
# fields — the shim's own contract, passed through untranslated.
export def weather_set [control: int, link: string, body: record]: nothing -> record {
	http post --content-type application/json $"http://127.0.0.1:($control)/link/($link)" $body
}
