#!/bin/nu

# Commands for coding agents. Same work as the dev wrappers, but the output
# is plain — no color, no progress bars — and shaped to stay small while
# keeping compile errors and failure details. Warnings are dropped unless
# asked for (`--warnings`). Deliberately absent from `commands`' index
# (help.nu's FAMILIES): a dev types the dev wrappers.

use env.nu *
use nginx.nu *
use build.nu *

# The dev env plus plain output, whatever the shell looks like. Agents hold
# a pty, so tty detection (cargo's, libtest's, chalk's) colors for them.
def --env agent_env [] {
	load_env_dev
	no_incremental
	$env.CARGO_TERM_COLOR = "never"
	$env.CARGO_TERM_PROGRESS_WHEN = "never"
	$env.NO_COLOR = "1"
	$env.FORCE_COLOR = "0"
}

# Runs cargo with JSON diagnostics and re-renders only what matters: rustc
# *errors*, cargo's own errors, and any raw (test) output. Warnings never
# reach the transcript — filtering here is what keeps the build cache shared
# with the dev's (`RUSTFLAGS=-Awarnings` would refingerprint every crate).
# Exits the shell with cargo's own code on failure — these run in `nu -c`,
# where that is the shell's last act anyway.
def cargo_errors [args: list<string>] {
	let run = (cargo ...$args out+err>| complete)
	let out = ($run.stdout | lines | each {|line|
		let msg = (try { $line | from json } catch { null })
		if ($msg | describe | str starts-with "record") and $msg.reason? != null {
			# A cargo message. Only failed diagnostics are worth the space.
			if $msg.reason == "compiler-message" and ($msg.message.level | str contains "error") {
				$msg.message.rendered | str trim --right --char "\n"
			}
		} else if $line =~ '^(warning|note: to see what the problems were)' {
			# cargo's stderr summaries ("`common` (lib) generated 2 warnings",
			# the future-incompat note) — noise without the diagnostics above.
		} else {
			$line
		}
	} | compact | str join "\n" | str trim)
	if ($out | is-not-empty) { print $out }
	if $run.exit_code != 0 { exit $run.exit_code }
}

# `cargo check` — the workspace, or one package. Silent when clean;
# `--warnings` shows the full cargo output, warnings included.
export def "agent check" [package?: string, --warnings] {
	agent_env
	let pkg = if ($package | is-empty) { ["--workspace"] } else { ["-p" $package] }
	if $warnings {
		cargo check ...$pkg
	} else {
		cargo_errors [check ...$pkg --quiet --message-format json]
	}
}

# `cargo test` — the workspace, or one package, or one module of it:
# `agent test`, `agent test common`, `agent test talebox first_boot::`.
# Per-test lines and warnings are dropped; failures keep their full detail.
# `--warnings` shows the full cargo output, warnings included.
export def "agent test" [package?: string, filter?: string, --warnings] {
	agent_env
	let pkg = if ($package | is-empty) { ["--workspace"] } else { ["-p" $package] }
	let filter = if ($filter | is-empty) { [] } else { [$filter] }
	if $warnings {
		cargo test ...$pkg --quiet ...$filter -- --color never
	} else {
		cargo_errors [
			test ...$pkg --quiet --message-format json ...$filter -- --color never
		]
	}
}

# `cargo fmt --check` — prints the offending diffs, changes nothing.
export def "agent fmt" [] {
	agent_env
	cargo fmt --check
}

# The production web bundles (`build web`): skip-if-newer, into `web/dist`.
# The island lint runs first (web/lint_islands.js, inside `build web`): a
# cross-island <Link>/navigate() prints `file:line: what — rule` and there is
# no build.
export def "agent web" [] {
	agent_env
	build web
}

# `nginx -t` on every rendered flavor (`nginx check`).
export def "agent nginx" [] {
	agent_env
	nginx check
}

# Every guard recovers (AGENTS.md; `common::utils::LockRecover`).
#
# Refuses `.read()`/`.write()`/`.lock()` followed by `.unwrap()`/`.expect()`
# — the one shape that is always wrong, because `std` poisons a lock forever
# and a `.lock().unwrap()` in a `Drop` that is already unwinding aborts the
# process. Clippy's `disallowed-methods` was measured for this job and
# refused: it bans the *method*, so it cannot tell the bug from the fix, and
# it wanted 54 `#[allow]`s (docs/ram.md, G2).
#
# Two escape hatches, each demanding a reason: `// raw guard: …` above one
# site, `//! raw guards: …` for a whole file. Clean prints nothing.
export def "agent guards" [] {
	python3 scripts/gates/guard_scan.py .
}
