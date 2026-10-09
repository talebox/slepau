//! The first-boot gate, end to end: a fresh box with no keys, no pool, no
//! escrow — what `talebox` does on its very first run.
//!
//! The ceremony needs a TTY (the human writes down a passphrase), and a
//! test isn't one, so a fresh boot here refuses at the escrow step — but
//! not before minting the keys and opening the pool. That "everything
//! before the ceremony landed" is the claim this test pins.

use std::{
	fs,
	path::Path,
	process::{Command, Stdio},
};

use common::federation::Doc;
use pool::Pool;

// `free_port` is the harness's collision-proof counter, not a local
// bind-`:0` copy — docs/dedup_2026-08-30.md 1.4.
use crate::{
	node::{self, free_port},
	tmp::TmpDir,
};

fn p(path: &Path, name: &str) -> String { path.join(name).to_string_lossy().into_owned() }

/// A fresh boot, no TTY: the binary mints keys, opens the pool, then
/// refuses at the ceremony with instructions.
#[test]
fn a_fresh_boot_mints_keys_and_pool_then_asks_for_a_tty() {
	let dir = TmpDir::new("first_boot", "fresh");

	// A genuinely fresh box: `fresh_boot` clears the env and points the home
	// at `dir`, so first-boot mints the keys into this folder instead of
	// reading whatever box the dev shell's own `TALEBOX_DATA` names
	// (docs/dedup_2026-08-30.md 2.22).
	let out = node::fresh_boot(&dir);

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
	// 1. PASETO keys — `<home>/secret.k` and `public.k` (the legacy
	// `private.k` is gone, and so is every name that used to decide these)
	assert!(dir.join("secret.k").is_file(), "secret.k minted");
	assert!(dir.join("public.k").is_file(), "public.k minted");
	assert!(
		!dir.join("private.k").exists(),
		"private.k is not minted any more"
	);

	// 2. Pool keys + the pool itself
	assert!(
		dir.join("family.k").is_file(),
		"family.k minted by pool open"
	);
	assert!(dir.join("node.k").is_file(), "node.k minted by pool open");
	assert!(dir.join("pool").is_dir(), "pool folder created");

	// 3. The front door: announced, not installed. No nginx config is
	// written any more — the binary routes itself (src/web.rs), so there
	// is nothing beside the data dir to install or go stale.
	assert!(
		!dir.join("talebox.nginx.conf").exists(),
		"no nginx config: the box is its own front door"
	);

	// 4. The pool is openable and has no escrow yet (the ceremony didn't run)
	let pool =
		Pool::open_at(dir.join("pool"), &dir.join("family.k"), &dir.join("node.k")).unwrap();
	assert!(
		pool.escrow_get().unwrap().is_none(),
		"no escrow — the ceremony was refused"
	);

	// 5. And it did *not* hand out an address. That line is the last thing a
	// finished ceremony says (docs/tales/its_alive.md) — this boot never
	// finished one, and nothing is listening on that port anyway, since the
	// box refused to come up. The key/pool minting is silent on purpose: the
	// filesystem checks above are the real assertion, and the ports and paths
	// are noise a human skims past.
	assert!(!stdout.contains("Go here:"), "{stdout}");
}

/// A second run finds the keys and the pool, so it skips straight to the
/// ceremony — which still refuses without a TTY, but without regenerating
/// anything. "Idempotent before the ceremony" is the claim.
#[test]
fn a_second_run_finds_what_the_first_made() {
	let dir = TmpDir::new("first_boot", "second");

	// First run: mints everything, refuses at the ceremony
	let _ = node::fresh_boot(&dir);

	let secret_before = fs::read(dir.join("secret.k")).unwrap();

	// Second run: same refusal, same keys (not regenerated)
	let out = node::fresh_boot(&dir);

	assert!(!out.status.success(), "still refuses without a TTY");
	// The gate is silent on a second run: keys are found, so nothing is
	// printed. The filesystem check below is the real assertion — the
	// signing key must not be regenerated.
	let stdout = String::from_utf8_lossy(&out.stdout);
	assert!(
		!stdout.contains("Recovery ceremony"),
		"gate ran on a setup box: {stdout}"
	);

	let secret_after = fs::read(dir.join("secret.k")).unwrap();
	assert_eq!(
		secret_before, secret_after,
		"the signing key is not regenerated on a second run"
	);
}

/// **One `root.pub`, three resolvers.** The gate resolves it with `env_or`,
/// `pool` resolves it with a lazy_static, and `doc::resolve` resolves it
/// again; they agree only because `default_config` runs before any of them
/// touches it. A joiner that pins one path and boots against another comes up
/// unfederated *with no error* — the quietest possible failure.
///
/// This has to be a process, not a unit test: a lazy_static resolves once per
/// process, so in-process the answer depends on which test ran first. Here the
/// ordering is the real one.
#[test]
fn the_key_the_gate_pins_is_the_key_the_node_reads() {
	let box_ = node::founded("first_boot", "resolve", &[]);

	// The gate wrote it where it said it would.
	assert!(
		box_.file("root.pub").is_file(),
		"the founding ceremony mints the family root and pins its public half"
	);

	// …and the node that came up behind it found that same file. `serve`
	// refuses to bring the federation wire up when it can't resolve the root
	// key, and says so by name — which is the symptom of the three resolvers
	// disagreeing, and the only visible one.
	let said = box_.output();
	assert!(
		!said.contains("No federation wire"),
		"the gate pinned a root key and the node still couldn't find one, so \
		 the two resolved different paths:\n{said}"
	);
	assert_eq!(
		box_.epoch(),
		Some(1),
		"a founded box is federated with itself at epoch 1; anything else means \
		 the doc was signed against a key the node then couldn't read"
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

	// The home and the sockets: everything else — the keys, the pool, the
	// log, the registries — is that home plus a name (`common::home`).
	let out = Command::new(env!("CARGO_BIN_EXE_talebox"))
		.env("TALEBOX_FIRST_BOOT", "0")
		.env("TALEBOX_DATA", dir.to_string_lossy().as_ref())
		.env("TALEBOX_WEB_SOCKET", format!("127.0.0.1:{web}"))
		.env("AUTH_SOCKET", format!("127.0.0.1:{auth_port}"))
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

// ── the founding ceremony, one question longer ─────────────────────────

/// **The founding ceremony lands the super in auth's spine.** The first
/// account is committed through auth's own mutation path into
/// `<home>/auth.spine.redb`; the pre-spine `<home>/auth.db.json` is never
/// written, and nothing is ever set aside as `.imported`. The account
/// survives a reboot — the spine, not a savefile, is the truth.
#[test]
fn the_founding_ceremony_lands_the_super_in_auths_spine() {
	let mut box_ = node::founded("first_boot", "spine_super", &[]);

	assert!(
		box_.file("auth.spine.redb").is_file(),
		"the ceremony writes into auth's spine"
	);
	assert!(
		!box_.file("auth.db.json").exists(),
		"no pre-spine savefile is written any more"
	);
	assert!(
		!box_.file("auth.db.json.imported").exists(),
		"and none is set aside: there is no rung left to read one"
	);
	// The account the ceremony minted is the truth the box serves.
	let cookie = node::login_super(&box_);
	node::write_note(&box_, &cookie, "# Landed\nin the spine\n");
	box_.shut_down();

	// A reboot reads the spine — the file, not a savefile — back.
	let mut again = node::Spawn::again(&box_).start();
	again.waits_up();
	let cookie = node::login_super(&again);
	let (status, res) = node::chunk_read(&again, &cookie, "Landed");
	assert_eq!(
		status, 200,
		"the super and their write survive a reboot:\n{res}"
	);
	again.shut_down();
}

/// **Where does this box live?** The household is the fire a number on
/// `facts` or `blobs` counts, so first boot asks before it signs — with the
/// box's own derived name offered, because a box that says nothing is a
/// household of its own. A typed word wins; a bare Enter keeps the default.
///
/// No TTY means no question and the same default, asserted in
/// `doc::first_boot_signs_an_epoch_one_doc_naming_this_box_root`.
#[test]
fn a_founding_human_is_asked_where_the_box_lives() {
	// `POOL_HOUSEHOLD` empty rather than inherited: the house rule is that
	// a configured household is not asked about, and the dev env this test
	// lane loads carries `home`. This is the unconfigured box.
	let mut own = node::Spawn::new("first_boot", "household_own")
		.first_boot(true)
		.interactive()
		.env("POOL_HOUSEHOLD", "")
		.start();
	own.wait_for_line("What do we do?", node::CEREMONY);
	own.say("1");
	own.wait_for_line("Where does this box live?", node::CEREMONY);
	own.say("");
	own.wait_for_line("Record: signed, epoch 1", node::CEREMONY);
	let doc = founding_doc(&own);
	let name = doc.boxes.keys().next().expect("one founding box").clone();
	assert_eq!(
		doc.boxes[&name].household,
		name,
		"a bare Enter is a household of its own:\n{}",
		own.output()
	);
	own.stop();

	let mut named = node::Spawn::new("first_boot", "household_named")
		.first_boot(true)
		.interactive()
		.env("POOL_HOUSEHOLD", "")
		.start();
	named.wait_for_line("What do we do?", node::CEREMONY);
	named.say("1");
	named.wait_for_line("Where does this box live?", node::CEREMONY);
	named.say("north");
	named.wait_for_line("Record: signed, epoch 1", node::CEREMONY);
	assert_eq!(
		founding_doc(&named)
			.boxes
			.values()
			.next()
			.unwrap()
			.household,
		"north",
		"the human's word is the household:\n{}",
		named.output()
	);
	named.stop();
}

/// **A founding box with no terminal still founds** (audit D4(c)): a box
/// whose door is bound to the wildcard and whose `TALEBOX_ADDR` says nothing
/// used to refuse a record it could sign itself, because the machine's own LAN
/// fallback was tied to `is_tty()`. Now the address a systemd-first box writes
/// is the one its terminal would have written — the machine's own LAN address
/// at its own door's port, and never `0.0.0.0`, which `Doc::check` accepts and
/// no phone can dial.
///
/// This is a real process because the claim is about a record on disk after a
/// real boot. What the machine has is not ours to choose, so the cell asserts
/// the arm it is in: an address to derive (the usual case, and this box) signs
/// epoch 1 and records it; a machine with nothing to derive (only the
/// loopback) refuses before it mints, which is
/// `a_refused_founding_writes_nothing`'s arm, one directory over.
#[test]
fn a_founding_with_no_terminal_records_the_door_the_machine_has() {
	let dir = TmpDir::new("first_boot", "derived");
	let port = free_port();
	let out = Command::new(env!("CARGO_BIN_EXE_talebox"))
		.env_clear()
		.env("PATH", std::env::var("PATH").unwrap_or_default())
		.env("TALEBOX_DATA", dir.to_string_lossy().as_ref())
		// The shipped default: the wildcard, and nobody saying the address.
		.env("TALEBOX_ADDR", "")
		.env("TALEBOX_WEB_SOCKET", format!("0.0.0.0:{port}"))
		.stdin(Stdio::null())
		.output()
		.expect("talebox to run");
	let said = format!(
		"{}{}",
		String::from_utf8_lossy(&out.stdout),
		String::from_utf8_lossy(&out.stderr)
	);
	assert!(!out.status.success(), "no terminal, no ceremony: {said}");

	match machine_lan() {
		Some(ip) => {
			// The record landed before the ceremony refused (the super prompt
			// is the next thing after it), and it names this machine.
			assert!(said.contains("Record: signed, epoch 1"), "{said}");
			assert!(
				!said.contains("one box anyone can dial"),
				"a box that can name itself must not refuse: {said}"
			);
			let at = founding_at(&dir);
			assert_eq!(
				at,
				vec![format!("http://{ip}:{port}")],
				"the door the machine has, at the port it bound"
			);
		},
		None => {
			assert!(
				said.contains("one box anyone can dial"),
				"nothing to derive is the refusal: {said}"
			);
			assert!(
				!dir.join("secret.k").exists(),
				"a refusal writes nothing, so the box stays fresh"
			);
		},
	}
}

/// The address this machine would leave by, asked the way the gate asks it
/// (`first_boot::local_ips`): a UDP socket pointed into the documentation
/// range, so the kernel picks the route and nothing is sent. `None` on a
/// machine with no non-loopback IPv4 to name.
fn machine_lan() -> Option<std::net::IpAddr> {
	let sock = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
	sock.connect("192.0.2.1:9").ok()?;
	let ip = sock.local_addr().ok()?.ip();
	(ip.is_ipv4() && !ip.is_loopback()).then_some(ip)
}

/// The `at` of the one box in the record a founding boot wrote under `dir`.
fn founding_at(dir: &Path) -> Vec<String> {
	founding_doc_at(&dir.join("pool/fed/doc.json"))
		.boxes
		.into_values()
		.next()
		.expect("one founding box")
		.at
}

/// The founding record, read off disk while the ceremony is still asking its
/// first admin for a password.
fn founding_doc(box_: &node::Node) -> Doc {
	founding_doc_at(Path::new(&box_.file("pool/fed/doc.json")))
}

/// That same record, off the path it lands at.
fn founding_doc_at(path: &Path) -> Doc {
	let text =
		fs::read_to_string(path).expect("the record lands before the rest of the ceremony");
	let envelope: serde_json::Value = serde_json::from_str(&text).unwrap();
	Doc::from_toml(envelope["doc"].as_str().expect("a signed body")).unwrap()
}
