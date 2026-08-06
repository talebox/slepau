#!/bin/nu

# What's running, from our own pid files and the routing table's ports —
# not from grepping `ps` for "cargo", which reported every cargo on the box.

use nginx.nu *
use stack.nu [pid_alive, pid_of]

export def status_ps []: nothing -> table {
	let lanes = {
		dev: ".tmp/run"
		stack: ".tmp/app_stack/logs"
		e2e: ".tmp/e2e/logs"
	}
	let procs = ($lanes | transpose lane dir | each {|it|
		glob $"($it.dir)/*.pid" | each {|pidfile|
			{
				lane: $it.lane
				name: ($pidfile | path basename | str replace ".pid" "")
				pid: (pid_of $pidfile)
				up: (pid_alive $pidfile)
			}
		}
	} | flatten)

	let nginxes = (glob ".tmp/nginx/*/logs/nginx.pid" | each {|pidfile|
		{
			lane: ($pidfile | path dirname | path dirname | path basename)
			name: "nginx"
			pid: (pid_of $pidfile)
			up: (pid_alive $pidfile)
		}
	})

	$procs | append $nginxes
}

# Which of the table's ports are answering, per lane. Catches the leftover
# a missing pid file hides.
# Is anything bound to this port? `fuser` exits non-zero when nothing is.
def port_taken [port: int]: nothing -> bool {
	let r = (do -i { ^fuser $"($port)/tcp" } | complete)
	$r.exit_code == 0
}

export def status_ports []: nothing -> table {
	[dev stack docker] | each {|lane|
		route_ports $lane | transpose name port | each {|it|
			{
				lane: $lane
				name: $it.name
				port: $it.port
				listening: (port_taken $it.port)
			}
		}
	} | flatten | where listening
}
