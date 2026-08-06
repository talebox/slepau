# End-to-end tests: real nginx + real auth/chunk/media services bound to
# test ports, driven by a headless Node client (web/e2e/*.test.js).
#
# The stack itself is `scripts/stack.nu` — the same harness `run_stack`
# uses, in front of the same rendered nginx (`render_nginx stack`), so the
# suite exercises the routing the app and the guest door actually get.
# What's left here is test selection and ordering.
#
# Everything lives under .tmp/e2e (dbs, keys, logs, nginx prefix) so the
# dev stack and its data are never touched. No sudo: nginx binds 8123.
#
# Usage: nu -c 'source scripts/source.nu; test_e2e'        (debug build)
#        nu -c 'source scripts/source.nu; test_e2e --release'
#        nu -c 'source scripts/source.nu; test_e2e --one-binary'
#
# `--one-binary` runs the identical suite against one `talebox` process
# carrying the same routers on the same ports, instead of three service
# processes. Same nginx, same tests, same expectations — which is M3's
# claim ("a packaging change, not an architecture change") stated as a
# thing that either passes or doesn't.

use env.nu *
use stack.nu *

const E2E_DIR = ".tmp/e2e"

export def test_e2e [--release, --one-binary] {
	load_env_dev

	let profile = if $release { "release" } else { "debug" }
	let build_args = if $release { ["--release"] } else { [] }
	# client_headless is the core with no webview attached: it drives the
	# journal/replay/conflict flows the acceptance walkthrough describes
	print "[e2e] building the headless client…"
	cargo build ...$build_args -p client --features conn --bin client_headless

	let stack = (stack_up --dir $E2E_DIR --release=$release --one-binary=$one_binary --label "e2e")

	let e2e_env = {
		E2E_BASE: $stack.node
		E2E_BASE_WS: $stack.ws
		E2E_CORE_BIN: $"($env.PWD)/target/($profile)/client_headless"
	}

	let code = try {
		print "[e2e] running tests…"
		# One invocation per file, in this order, on purpose: the *first*
		# register on a fresh db bootstraps the super admin + Default site
		# (stack.test.js's alice), and auth's rate limiter is per-ip for
		# the whole run. `node --test <glob>` would sort the files and run
		# them concurrently.
		with-env $e2e_env { ^node --test web/e2e/stack.test.js }
		sleep 1sec
		with-env $e2e_env { ^node --test web/e2e/core.test.js }
		sleep 1sec
		with-env $e2e_env { ^node --test web/e2e/media_offline.test.js }
		0
	} catch {|e|
		print $e
		1
	}

	stack_down --dir $E2E_DIR

	if $code != 0 {
		print $"E2E failed, logs in ($stack.dir)/logs/"
		# error make (not exit): fails `nu -c` runs without killing an
		# interactive shell that sourced scripts/source.nu
		error make {msg: "e2e failed"}
	}
	print "E2E passed"
}
