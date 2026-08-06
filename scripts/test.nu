#!/bin/nu

# The suites. `test e2e` is real nginx + real services on the stack lane,
# driven by a headless node client (web/e2e/*.test.js). See docs/testing.md.

use env.nu *
use stack.nu *

const E2E_DIR = ".tmp/e2e"

# `cargo test -p <package>`.
export def "test unit" [package: string] {
	load_env_dev

	cargo test --package $package
}

# `cargo bench -p <package>`.
export def "test bench" [package: string] {
	load_env_dev

	cargo bench --package $package -- --nocapture
}

# The full stack, then the suite against it. `--one-binary` runs the
# identical tests against one `talebox` process instead of three services.
export def "test e2e" [--release, --one-binary] {
	load_env_dev

	let profile = if $release { "release" } else { "debug" }
	let build_args = if $release { ["--release"] } else { [] }
	print "[e2e] building the headless client…"
	cargo build ...$build_args -p client --features conn --bin client_headless

	let stack = (stack up --dir $E2E_DIR --release=$release --one-binary=$one_binary --label "e2e")

	let e2e_env = {
		E2E_BASE: $stack.node
		E2E_BASE_WS: $stack.ws
		E2E_CORE_BIN: $"($env.PWD)/target/($profile)/client_headless"
	}

	let code = try {
		print "[e2e] running tests…"
		# One invocation per file, in this order, on purpose: the *first*
		# register on a fresh db bootstraps the super admin + Default site,
		# and auth's rate limiter is per-ip for the whole run. `node --test
		# <glob>` would sort the files and run them concurrently.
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

	stack down --dir $E2E_DIR

	if $code != 0 {
		print $"E2E failed, logs in ($stack.dir)/logs/"
		# error make (not exit): fails `nu -c` runs without killing an
		# interactive shell that sourced scripts/source.nu
		error make {msg: "e2e failed"}
	}
	print "E2E passed"
}
