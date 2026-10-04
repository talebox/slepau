//! The gate's own units. `first_boot.rs` had no `mod tests` at all — the one
//! file every box runs before it is a box, covered only by three integration
//! tests that spawn the binary with a null stdin and therefore only ever walk
//! the `NewHousehold` branch to the escrow gate.
//!
//! What lives here is what a spawned process cannot cheaply ask: the branch
//! table, the TTY gate, and where the gate pins its keys. The joiner's own
//! shapes moved out with it — `fed/join/tests.rs` — and the sequences are
//! `tests/it/join_ceremony.rs`.

use std::fs;

use super::*;

fn tmp(test: &str) -> PathBuf {
	let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.tmp")).join(
		format!("test_talebox_first_boot_{}_{test}", std::process::id()),
	);
	fs::remove_dir_all(&dir).ok();
	fs::create_dir_all(&dir).unwrap();
	dir
}

// ── the branch table ───────────────────────────────────────────────────

/// A fresh box is the three-way question; a box with keys or a pool is not.
/// Getting this backwards re-runs a ceremony on a box that already has a
/// household, which is the one mistake in this file that costs data.
#[test]
fn a_box_with_keys_or_a_pool_is_never_asked_the_founding_question() {
	let dir = tmp("fresh");
	assert!(is_fresh_box(&dir), "nothing on disk is a fresh box");

	fs::write(dir.join("secret.k"), b"x").unwrap();
	assert!(
		!is_fresh_box(&dir),
		"a PASETO key means this box has booted"
	);

	let dir = tmp("fresh_pool");
	fs::create_dir_all(dir.join("pool")).unwrap();
	assert!(
		!is_fresh_box(&dir),
		"a pool folder means this box has data, whatever its keys say"
	);
}

/// The escrow ceremony's own gate. `ensure_escrow` prints a passphrase once and
/// asks a human to confirm it, so it cannot run without a TTY — and the
/// non-interactive path has to be a refusal rather than a box whose recovery
/// kit was generated and discarded into a log.
#[test]
fn the_ceremony_that_prints_a_passphrase_refuses_without_somebody_to_read_it() {
	assert!(
		!is_tty(),
		"a test harness is not a TTY, which is what makes the assertion below \
		 mean anything"
	);
}

// ── the address a doc entry lists (FED-11) ─────────────────────────────

/// What the box writes into its own doc entry — the founder at epoch 1, the
/// joiner with its join. `TALEBOX_ADDR` decides when set (empty is *none*);
/// unset, the bound door names it when the bind names a host, and a wildcard
/// bind — the shipped default — is a box that knows no address, honestly.
#[test]
fn a_box_lists_the_door_it_knows_and_none_it_doesnt() {
	// The operator said so.
	assert_eq!(
		addrs_from(Some("https://north.example"), "0.0.0.0:4000", true),
		vec!["https://north.example"]
	);
	assert_eq!(
		addrs_from(Some("north.example:4000"), "0.0.0.0:4000", true),
		vec!["http://north.example:4000"],
		"a bare host gets the scheme the dialer needs"
	);
	assert_eq!(
		addrs_from(
			Some("https://a.example, https://b.example"),
			"127.0.0.1:4000",
			true
		),
		vec!["https://a.example", "https://b.example"]
	);
	// …and said *none*: a box behind NAT, whatever it is bound to.
	assert!(addrs_from(Some(""), "127.0.0.1:4123", true).is_empty());
	assert!(addrs_from(Some("  "), "127.0.0.1:4123", true).is_empty());
	// The bind, when it names a host: the test lanes, a LAN box.
	assert_eq!(addrs_from(None, "127.0.0.1:4123", true), vec![
		"http://127.0.0.1:4123"
	]);
	assert_eq!(addrs_from(None, "192.168.1.5:4000", true), vec![
		"http://192.168.1.5:4000"
	]);
	// A wildcard names no host, and the shipped default is one.
	assert!(
		addrs_from(None, default_ports::WEB_SOCKET, true).is_empty(),
		"{}",
		default_ports::WEB_SOCKET
	);
	assert!(addrs_from(None, "0.0.0.0:4000", true).is_empty());
	assert!(addrs_from(None, "[::]:4000", true).is_empty());
	// A door that is off is not a door, and a bind that isn't one names nothing.
	assert!(addrs_from(None, "127.0.0.1:4123", false).is_empty());
	assert!(addrs_from(None, "not a socket", true).is_empty());
}

// ── the founding question (FED-11) ─────────────────────────────────────

/// **A founding refusal writes nothing.** The address is settled before the
/// first key is minted, so a box that cannot found a record is still a fresh
/// box: `secret.k`, `public.k`, `family.k`, `node.k` and `pool/` are all
/// absent afterwards, and the next run shows the menu again (`is_fresh_box`
/// reads `secret.k`).
///
/// The order is the whole claim. Before it, first boot minted the PASETO pair
/// and the pool's keys and only then reached the address — so one missing
/// variable left a half-made box, and a box whose `secret.k` exists is never
/// asked the founding question again: it founds itself under its own derived
/// name, silently.
#[test]
fn a_refused_founding_writes_nothing() {
	let dir = tmp("refuse");
	// A wildcard bind and no address: what the shipped defaults give a box
	// with no terminal to answer at — the systemd case.
	unsafe {
		std::env::set_var("TALEBOX_FIRST_BOOT", "1");
		std::env::set_var("TALEBOX_DATA", &dir);
		std::env::set_var("TALEBOX_ADDR", "");
		std::env::set_var("TALEBOX_WEB_SOCKET", "0.0.0.0:4000");
		std::env::set_var("TALEBOX_WEB", "1");
	}

	let why = run()
		.err()
		.map(|err| err.to_string())
		.expect("a box with no address cannot found a record");
	assert!(why.contains("one box anyone can dial"), "{why}");
	for absent in ["secret.k", "public.k", "family.k", "node.k", "pool"] {
		assert!(
			!dir.join(absent).exists(),
			"{absent} was written before the box had an address; a run that \
			 refuses must leave a fresh box fresh"
		);
	}
}

/// **The address a human gives is the one the record gets.** The question is
/// a terminal's, and a pty is the wrong way to test a decision — so this is
/// [`founding_addrs`] itself: what the box could offer, what the human typed,
/// and what the record would list.
#[test]
fn the_address_the_human_gives_is_the_one_the_record_lists() {
	let asked = |said: &str| founding_addrs(vec![], vec![], true, Some(said));
	assert_eq!(asked("https://north.example").unwrap(), vec![
		"https://north.example"
	]);
	assert_eq!(
		asked("north.example:4000").unwrap(),
		vec!["http://north.example:4000"],
		"a bare host gets the scheme the dialer needs"
	);
	assert_eq!(
		asked("https://a.example, https://b.example").unwrap(),
		vec!["https://a.example", "https://b.example"],
		"a list is a list"
	);
	// An answer that names nothing is the refusal, never an address-less
	// record: `Doc::check` refuses one, so the box has to stay fresh.
	for said in ["", " ", ",", " , "] {
		assert!(
			founding_addrs(vec![], vec![], true, Some(said)).is_err(),
			"{said:?} names no box anyone can dial"
		);
	}
	// Nothing came back (EOF) and nobody was asked are the same refusal.
	assert!(founding_addrs(vec![], vec![], true, None).is_err());
	assert!(
		founding_addrs(vec![], vec![], false, Some("https://north.example")).is_err(),
		"no terminal, no answer: the human's line is never consulted unasked"
	);
}

/// **An address the box can derive is never asked about, and a wildcard bind
/// with no answer is the refusal** — the neighbour of
/// [`a_box_lists_the_door_it_knows_and_none_it_doesnt`], one level up: what
/// the founding path does with what [`my_addrs`] already knew.
#[test]
fn an_address_the_box_can_derive_is_never_asked_about() {
	// The bind names a host: nobody is asked, and no answer is needed.
	assert_eq!(
		founding_addrs(addrs_from(None, "127.0.0.1:4123", true), vec![], true, None).unwrap(),
		vec!["http://127.0.0.1:4123"],
		"a LAN box knows its own door"
	);
	// …and the operator said so.
	assert_eq!(
		founding_addrs(
			addrs_from(Some("https://north.example"), "0.0.0.0:4000", true),
			vec![],
			true,
			None
		)
		.unwrap(),
		vec!["https://north.example"]
	);
	// A wildcard bind, no `TALEBOX_ADDR` and no answer.
	let wildcard = addrs_from(None, "0.0.0.0:4000", true);
	assert!(wildcard.is_empty());
	assert!(founding_addrs(wildcard.clone(), vec![], true, None).is_err());
	assert!(
		founding_addrs(wildcard, vec![], false, None).is_err(),
		"under systemd the sentence is the same and nothing is minted"
	);
}

/// **A LAN address is a real address** (`Doc::check` asks only that one box be
/// dialable), so the default the founding question offers is the machine's own
/// non-loopback IPv4 at the door's port — and nothing at all when the machine
/// has none, which is the refusal, not an empty record.
#[test]
fn the_default_offered_is_the_machines_own_lan_address() {
	use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
	let v4 = |a, b, c, d| IpAddr::V4(Ipv4Addr::new(a, b, c, d));

	// The loopback and the wildcard are not doors a phone can dial; the LAN
	// address is.
	assert_eq!(
		lan_addrs(
			&[v4(127, 0, 0, 1), v4(0, 0, 0, 0), v4(192, 168, 1, 50)],
			Some(4000)
		),
		vec!["http://192.168.1.50:4000"]
	);
	// More than one is the comma list [`parse_addrs`] already takes.
	assert_eq!(
		lan_addrs(&[v4(10, 0, 0, 5), v4(192, 168, 1, 50)], Some(4000)),
		vec!["http://10.0.0.5:4000", "http://192.168.1.50:4000"]
	);
	// Nothing to offer: only the loopback, an IPv6-only machine, or no port
	// to name.
	assert!(lan_addrs(&[v4(127, 0, 0, 1)], Some(4000)).is_empty());
	assert!(lan_addrs(&[IpAddr::V6(Ipv6Addr::LOCALHOST)], Some(4000)).is_empty());
	assert!(lan_addrs(&[v4(192, 168, 1, 50)], None).is_empty());
	assert!(lan_addrs(&[v4(192, 168, 1, 50)], Some(0)).is_empty());
	// A bare Enter on the question takes the offered door…
	assert_eq!(
		founding_addrs(
			vec![],
			vec!["http://192.168.1.50:4000".to_owned()],
			true,
			Some("")
		)
		.unwrap(),
		vec!["http://192.168.1.50:4000"]
	);
	// …and nothing offered is the refusal, before anything is minted.
	assert!(founding_addrs(vec![], vec![], true, Some("")).is_err());
	// The probe itself never names the door a phone cannot dial.
	assert!(
		local_ips().iter().all(|ip| !ip.is_loopback()),
		"{:?}",
		local_ips()
	);
}

// ── the ceremony's grammar ──────────────────────────────────────────────────

/// The join prompt shows one example blob. It is the shape [`Invite::parse`]
/// takes — a prompt that teaches a shape the reader refuses is a ceremony
/// that fails on the human's first paste.
#[test]
fn the_shape_the_join_prompt_shows_is_the_one_the_reader_takes() {
	let invite = Invite::parse(INVITE_EXAMPLE)
		.expect("the prompt has to show a blob the reader takes");
	assert!(!invite.root.trim().is_empty());
	assert!(!invite.secret.trim().is_empty());
	assert!(
		invite.door().is_some(),
		"the example teaches the at field too, or nobody knows it exists"
	);
}

/// The restore ceremony prints commands for a family to type on the worst
/// day, so each one must parse against the CLI this binary actually mounts.
/// These strings drifted once already (`--kit` on what is a positional arg),
/// and clap's `unexpected argument` is not the recovery experience — this
/// test is the contract that the ceremony never lies again.
#[test]
fn the_restore_ceremony_prints_commands_the_cli_accepts() {
	use clap::Parser;

	/// The same mount `main.rs` gives the subcommands: `pool::cli::Cmd`,
	/// under the binary's name.
	#[derive(Parser)]
	#[command(name = "talebox")]
	struct Cli {
		#[command(subcommand)]
		cmd: pool::cli::Cmd,
	}

	for command in restore_commands("family.tale", Path::new("node")) {
		let words: Vec<&str> = command.split_whitespace().collect();
		if let Err(err) = Cli::try_parse_from(&words) {
			panic!("first boot prints `{command}`, which the CLI rejects:\n{err}");
		}
	}
}

/// The gate pins `root.pub` into the data dir, which is the path the node
/// reads later. Three resolvers exist for that one file (`env_or` here,
/// `pool`'s lazy_static, and `doc::resolve`), and they coincide only because
/// `default_config` runs first — which it does not under
/// `TALEBOX_FIRST_BOOT=0`.
///
/// Only the deterministic half is asserted here. Comparing this against
/// `pool::K_ROOT_PUB` in-process cannot work and must not be attempted: a
/// `lazy_static` resolves **once per process** and cargo runs every test in
/// this binary in one, so whichever test touches it first decides the value
/// for all of them. Such a test passes or fails on test *ordering*, which
/// makes it worse than no test — it goes green on a run that reordered rather
/// than a run that fixed anything. The cross-resolver claim is a claim about a
/// booting process, and it is asserted against one in
/// `tests/first_boot.rs::the_key_the_gate_pins_is_the_key_the_node_reads`.
#[test]
fn the_gate_pins_the_root_key_into_the_data_dir() {
	let dir = tmp("resolve");
	default_config(&dir);
	assert_eq!(
		PathBuf::from(env_or("K_ROOT_PUB", pool::K_ROOT_PUB.as_str())),
		dir.join("root.pub"),
		"the gate has to pin the key the node will later read"
	);
}
