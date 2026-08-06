//! The exit hatch, through the node binary.
//!
//! `docs/talebox_family.md` workstream D writes the commands as `talebox
//! export …`, `talebox verify …` — not `pool export …`. That is a promise
//! about *this* binary, so it is checked against this binary: the
//! subcommands are `pool::cli::Cmd` flattened, and a round trip through
//! them is one process invocation each, exactly as a human would type it.

use std::{
	fs,
	path::Path,
	process::{Command, Output},
};

use tmp::TmpDir;

mod tmp;

fn talebox(dir: &Path, args: &[&str]) -> Output {
	Command::new(env!("CARGO_BIN_EXE_talebox"))
		.args(args)
		// The pool's keyring defaults live under keys/; keep every test
		// out of the repo's real one
		.env("K_FAMILY", dir.join("family.k"))
		.env("K_NODE", dir.join("node.k"))
		.env("POOL_FOLDER", dir.join("pool"))
		.output()
		.expect("talebox to run")
}

fn stdout(out: &Output) -> String { String::from_utf8_lossy(&out.stdout).into_owned() }

fn tmp(name: &str) -> TmpDir { TmpDir::new("cli", name) }

#[test]
fn help_lists_the_exit_hatch() {
	let dir = tmp("help");
	let out = talebox(&dir, &["--help"]);
	assert!(out.status.success(), "--help exits 0");
	let text = stdout(&out);

	// Workstream D's four, plus the three `pool::cli::Cmd` also carries,
	// plus the operator's nginx escape hatch
	for cmd in [
		"export",
		"verify",
		"import",
		"drill",
		"seal",
		"escrow",
		"release",
		"serve",
		"print-nginx",
	] {
		assert!(
			text.contains(cmd),
			"`talebox --help` should list {cmd}:\n{text}"
		);
	}
}

#[test]
fn the_subcommands_are_pools_own_arg_shapes() {
	let dir = tmp("shapes");
	// `talebox export --out family.tale` (doc line ~227), not a second
	// hand-written CLI that drifts from `pool`'s
	let text = stdout(&talebox(&dir, &["export", "--help"]));
	for flag in ["--out", "--dataset", "--as-of", "--decrypt", "--pool"] {
		assert!(text.contains(flag), "export should take {flag}:\n{text}");
	}
	let text = stdout(&talebox(&dir, &["drill", "--help"]));
	assert!(text.contains("--kit"), "`talebox drill --kit …`:\n{text}");
}

#[test]
fn seal_export_verify_runs_through_the_bin() {
	let dir = tmp("hatch");
	let note = dir.join("note.md");
	fs::write(&note, "# a note that has to survive the house\n").unwrap();
	let kit = dir.join("family.tale");

	// The keyring is minted on the first pool open, so this is a cold node
	let out = talebox(&dir, &[
		"seal",
		"--dataset",
		"chunk",
		note.to_str().unwrap(),
	]);
	assert!(
		out.status.success(),
		"seal: {}",
		String::from_utf8_lossy(&out.stderr)
	);
	assert!(stdout(&out).contains("chunk"), "{}", stdout(&out));

	let out = talebox(&dir, &["export", "--out", kit.to_str().unwrap()]);
	assert!(
		out.status.success(),
		"export: {}",
		String::from_utf8_lossy(&out.stderr)
	);

	// The cheap one, and the one that matters: offline, no keys at all
	let out = Command::new(env!("CARGO_BIN_EXE_talebox"))
		.args(["verify", kit.to_str().unwrap()])
		.env_remove("K_FAMILY")
		.env_remove("K_NODE")
		.env_remove("POOL_FOLDER")
		.output()
		.expect("talebox to run");
	assert!(
		out.status.success(),
		"verify needs no keys: {}",
		String::from_utf8_lossy(&out.stderr)
	);
}

/// **The conf is a function of the build, not a file in the data dir.**
///
/// First boot writes it once; after that the box moves, the file gets
/// lost, or an upgrade changes a port — and digging the old copy out of
/// the data dir is how an operator ends up serving a stale one. Printing
/// it needs no keys, no pool and no data dir, so it works on a box that
/// isn't up yet.
#[test]
fn print_nginx_hands_over_the_config_without_a_box_to_dig_it_out_of() {
	let out = Command::new(env!("CARGO_BIN_EXE_talebox"))
		.arg("print-nginx")
		.env_remove("K_FAMILY")
		.env_remove("K_NODE")
		.env_remove("POOL_FOLDER")
		.output()
		.expect("talebox to run");
	assert!(
		out.status.success(),
		"print-nginx: {}",
		String::from_utf8_lossy(&out.stderr)
	);
	let text = stdout(&out);

	// Pipeable: the whole of stdout is the config, nothing else
	// (`talebox print-nginx | sudo tee /etc/nginx/sites-enabled/…`)
	assert!(
		text.starts_with("# Talebox"),
		"stdout is the config and only the config:\n{text}"
	);
	assert!(text.contains("server {"), "{text}");
	assert!(
		!text.contains("include sites/"),
		"self-contained: a fresh box has no sites/ to include:\n{text}"
	);
	// And it is the same text first boot writes, from the same table
	for port in ["4000", "4001", "4002", "4003", "4004"] {
		assert!(
			text.contains(&format!("127.0.0.1:{port}")),
			"proxies to :{port}:\n{text}"
		);
	}
}

#[test]
fn verify_refuses_something_that_isnt_an_archive() {
	// Proves the subcommand reaches `pool`'s code rather than clap's
	// "unrecognized subcommand", and that a bad archive is a non-zero exit
	// — `talebox verify` is what a cron job checks the exit code of.
	let dir = tmp("notakit");
	let out = talebox(&dir, &["verify", dir.to_str().unwrap()]);
	assert!(!out.status.success(), "an empty folder does not verify");
}
