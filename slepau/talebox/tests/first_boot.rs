//! The first-boot gate, end to end: a fresh box with no keys, no pool, no
//! nginx config, no escrow — what `talebox` does on its very first run.
//!
//! The ceremony needs a TTY (the human writes down a passphrase), and a
//! test isn't one, so a fresh boot here refuses at the escrow step — but
//! not before minting the keys, opening the pool, and writing the nginx
//! config. That "everything before the ceremony landed" is the claim this
//! test pins.

use std::{
	fs,
	path::Path,
	process::{Command, Stdio},
};

use pool::Pool;

#[path = "tmp/mod.rs"]
mod tmp;

use tmp::TmpDir;

fn p(path: &Path, name: &str) -> String { path.join(name).to_string_lossy().into_owned() }

fn free_port() -> u16 {
	std::net::TcpListener::bind("127.0.0.1:0")
		.unwrap()
		.local_addr()
		.unwrap()
		.port()
}

/// A fresh boot, no TTY: the binary mints keys, opens the pool, writes the
/// nginx config, then refuses at the ceremony with instructions.
#[test]
fn a_fresh_boot_mints_keys_pool_and_nginx_then_asks_for_a_tty() {
	let dir = TmpDir::new("first_boot", "fresh");
	let web = free_port();

	// A genuinely fresh box: clear the key env vars the dev shell sets, so
	// first-boot defaults them into the data dir rather than inheriting
	// `keys/family.k` from config/dev.toml.
	let out = Command::new(env!("CARGO_BIN_EXE_talebox"))
		.env_clear()
		.env("PATH", std::env::var("PATH").unwrap_or_default())
		.env("TALEBOX_DATA", dir.to_string_lossy().as_ref())
		.env("TALEBOX_WEB_SOCKET", format!("127.0.0.1:{web}"))
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.output()
		.expect("talebox to run");

	// It must not come up — the ceremony is mandatory and there's no TTY
	assert!(
		!out.status.success(),
		"a fresh boot without a TTY must not proceed past the ceremony"
	);

	let stdout = String::from_utf8_lossy(&out.stdout);
	let stderr = String::from_utf8_lossy(&out.stderr);
	let all = format!("{stdout}\n{stderr}");

	// …and it must say why
	assert!(
		all.contains("interactive terminal") || all.contains("TALEBOX_FIRST_BOOT"),
		"it should explain the refusal: {all}"
	);

	// But everything before the ceremony landed:
	// 1. PASETO keys (K_SECRET/K_PUBLIC, K_PRIVATE is legacy)
	assert!(dir.join("secret.k").is_file(), "secret.k minted");
	assert!(dir.join("public.k").is_file(), "public.k minted");

	// 2. Pool keys + the pool itself
	assert!(
		dir.join("family.k").is_file(),
		"family.k minted by pool open"
	);
	assert!(dir.join("node.k").is_file(), "node.k minted by pool open");
	assert!(dir.join("pool").is_dir(), "pool folder created");

	// 3. The nginx config, self-contained, pointing at the right ports
	let nginx = dir.join("talebox.nginx.conf");
	assert!(nginx.is_file(), "nginx config written");
	let conf = fs::read_to_string(&nginx).unwrap();
	assert!(conf.contains("127.0.0.1:4001"), "proxies to auth: {conf}");
	assert!(conf.contains("127.0.0.1:4002"), "proxies to chunk: {conf}");
	assert!(
		conf.contains("127.0.0.1:4000"),
		"proxies to the web listener: {conf}"
	);
	assert!(
		!conf.contains("include sites/"),
		"self-contained, no includes a fresh box doesn't have: {conf}"
	);

	// 4. The pool is openable and has no escrow yet (the ceremony didn't run)
	let pool =
		Pool::open_at(dir.join("pool"), &dir.join("family.k"), &dir.join("node.k")).unwrap();
	assert!(
		pool.escrow_get().unwrap().is_none(),
		"no escrow — the ceremony was refused"
	);

	// 5. The stdout reported what it did
	assert!(stdout.contains("PASETO keys: generated"), "{stdout}");
	assert!(stdout.contains("Pool keys: generated"), "{stdout}");
	assert!(stdout.contains("nginx config:"), "{stdout}");
}

/// A second run finds the keys and the pool, so it skips straight to the
/// ceremony — which still refuses without a TTY, but without regenerating
/// anything. "Idempotent before the ceremony" is the claim.
#[test]
fn a_second_run_finds_what_the_first_made() {
	let dir = TmpDir::new("first_boot", "second");
	let web = free_port();

	// First run: mints everything, refuses at the ceremony
	let _ = Command::new(env!("CARGO_BIN_EXE_talebox"))
		.env_clear()
		.env("PATH", std::env::var("PATH").unwrap_or_default())
		.env("TALEBOX_DATA", dir.to_string_lossy().as_ref())
		.env("TALEBOX_WEB_SOCKET", format!("127.0.0.1:{web}"))
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.output()
		.unwrap();

	let secret_before = fs::read(&dir.join("secret.k")).unwrap();

	// Second run: same refusal, same keys (not regenerated)
	let out = Command::new(env!("CARGO_BIN_EXE_talebox"))
		.env_clear()
		.env("PATH", std::env::var("PATH").unwrap_or_default())
		.env("TALEBOX_DATA", dir.to_string_lossy().as_ref())
		.env("TALEBOX_WEB_SOCKET", format!("127.0.0.1:{web}"))
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.output()
		.unwrap();

	assert!(!out.status.success(), "still refuses without a TTY");
	let stdout = String::from_utf8_lossy(&out.stdout);
	assert!(
		stdout.contains("PASETO keys: found"),
		"second run finds the keys: {stdout}"
	);
	assert!(
		stdout.contains("Pool keys: found"),
		"second run finds the pool keys: {stdout}"
	);

	let secret_after = fs::read(&dir.join("secret.k")).unwrap();
	assert_eq!(
		secret_before, secret_after,
		"the signing key is not regenerated on a second run"
	);
}

/// `TALEBOX_FIRST_BOOT=0` skips the gate entirely — the escape hatch for a
/// test, a systemd unit, or an operator who set up keys and a pool by hand.
#[test]
fn the_first_boot_gate_can_be_skipped() {
	// This is what every other test in this crate already does; this test
	// pins it as a contract of the gate, not a coincidence of the env.
	let dir = TmpDir::new("first_boot", "skip");
	let web = free_port();
	let auth_port = free_port();

	let out = Command::new(env!("CARGO_BIN_EXE_talebox"))
		.env("TALEBOX_FIRST_BOOT", "0")
		.env("TALEBOX_DATA", dir.to_string_lossy().as_ref())
		.env("TALEBOX_WEB_SOCKET", format!("127.0.0.1:{web}"))
		.env("AUTH_SOCKET", format!("127.0.0.1:{auth_port}"))
		.env("K_PUBLIC", p(&dir, "public.k"))
		.env("K_SECRET", p(&dir, "secret.k"))
		.env("K_FAMILY", p(&dir, "family.k"))
		.env("K_NODE", p(&dir, "node.k"))
		.env("POOL_FOLDER", p(&dir, "pool"))
		.env("DB_PATH_LOG", p(&dir, "vreji_db"))
		.env("TALEBOX_BINARY", p(&dir, "talebox"))
		.env("TALEBOX_WEB", "0")
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.output()
		.unwrap();

	// It got past first boot (the "Hi, I'm Talebox" banner) — the collision
	// check or a missing service port may still stop it, but not the gate.
	let stdout = String::from_utf8_lossy(&out.stdout);
	assert!(
		stdout.contains("Hi, I'm Talebox") || stdout.contains("collision"),
		"first boot was skipped, not the gate: {stdout}"
	);
	assert!(
		!stdout.contains("Recovery ceremony"),
		"the gate didn't run: {stdout}"
	);
}
