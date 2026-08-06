#!/bin/nu

# Stopping only what we started.
#
# These used to `ps | find cargo` — which kills every cargo process on the
# machine, ours or not, including the one building something unrelated in
# another terminal. Now: pid files first (`.tmp/run/`, `.tmp/*_stack/logs/`),
# then a fallback that frees exactly the ports `config/routes.toml` names.

use nginx.nu *
use stack.nu [pid_alive, pid_of]

# Every pid file the repo's own lanes write.
def pidfiles []: nothing -> list<string> {
	[
		".tmp/run/*.pid" # the dev loop (scripts/dev.nu)
		".tmp/app_stack/logs/*.pid" # run_stack
		".tmp/e2e/logs/*.pid" # test_e2e
		".tmp/nginx/*/logs/*.pid" # rendered nginx prefixes
	]
	| each {|g| glob $g } | flatten
}

def kill_pidfiles [force: bool] {
	let signal = if $force { "-KILL" } else { "-TERM" }
	for pidfile in (pidfiles) {
		if (pid_alive $pidfile) {
			let pid = (pid_of $pidfile)
			print $"Stopping ($pidfile | path basename | str replace '.pid' '') \(($pid)\)"
			# The negative pid takes the process group with it: `yarn watch`
			# is a shell that forks parcel, and killing the shell alone
			# leaves the watcher holding its port.
			do -i { ^kill $signal $"-($pid)" out+err> /dev/null }
			do -i { ^kill $signal $pid out+err> /dev/null }
		}
		rm -f $pidfile
	}
}

# Anything still sitting on one of the table's ports, in any lane. This is
# the "a run was interrupted and its pid file is gone" case.
def free_ports [force: bool] {
	let signal = if $force { "-KILL" } else { "-TERM" }
	let ports = ([dev stack docker] | each {|lane| route_ports $lane | values } | flatten | uniq)
	let specs = ($ports | each {|p| $"($p)/tcp" })
	do -i { ^fuser -k $signal ...$specs out+err> /dev/null }
}

export def stop_graceful [] {
	kill_pidfiles false
	free_ports false
	sleep 500ms
}

export def stop_force [] {
	kill_pidfiles true
	free_ports true
	sleep 500ms
}
