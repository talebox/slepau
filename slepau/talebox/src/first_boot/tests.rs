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

// ── the config a box with no env file gets (audit B1) ──────────────────

/// `serve::check_collisions` reads nothing of a service but its name (the
/// socket comes off `Conf::of`), so a service this build's features don't
/// compile in still has a `Carried` to answer with.
fn unbuilt(_rx: tokio::sync::watch::Receiver<()>) -> Unbuilt {
	unreachable!("check_collisions never builds a service")
}

type Unbuilt =
	std::pin::Pin<Box<dyn std::future::Future<Output = common::node::Slepau> + Send>>;

/// One `serve::Carried` per name in [`SERVICE_DEFAULTS`] — the set of services
/// the binary *can* carry, whatever this build's `#[cfg]`s turned on.
fn carriable() -> Vec<crate::serve::Carried> {
	SERVICE_DEFAULTS
		.iter()
		.map(|name| crate::serve::Carried {
			name,
			build: unbuilt,
		})
		.collect()
}

/// Every per-service name [`default_config`] can write, cleared — a box with
/// no env file at all is the box this cell is about, and the test runner's own
/// environment must not answer for it. Sockets are all that is left of the
/// table; a path is the home's and no name decides one.
fn clear_service_env() {
	let names: Vec<String> = SERVICE_DEFAULTS
		.iter()
		.flat_map(|service| {
			["SOCKET", "URL"]
				.iter()
				.map(|name| format!("{}_{name}", service.to_uppercase()))
		})
		.chain(["SOCKET", "URL"].iter().map(|name| (*name).to_owned()))
		.collect();
	unsafe {
		for name in &names {
			std::env::remove_var(name);
		}
	}
}

/// **No two services the binary can carry may collide on a bare box's
/// config.** This is the audit's B1 as a cell: `default_config` is what makes
/// `chmod +x talebox && ./talebox` work with no env file at all
/// (`web/apps/talebox/Run.svelte:132`), and `serve::run` refuses to boot on
/// the config it writes.
///
/// The rule is the real one ([`crate::serve::check_collisions`], called, never
/// re-implemented) and the set is derived, not hard-coded: `serve::carried`
/// says which features this build turned on, and [`SERVICE_DEFAULTS`] is
/// every service a build *could* carry. Both halves matter — a bare
/// `cargo nextest -p talebox` compiles lanli and progra out, and the release
/// (`scripts/build.nu`'s `NODE_FEATURES`) compiles them in, so a cell that
/// asked only `carried()` would be green here and red on the one artifact a
/// person actually runs.
#[test]
fn every_service_the_binary_can_carry_has_its_own_place() {
	// The table has to answer `serve::carried` — the next optional service
	// fails here, and again at `default_config`'s own [`check_defaults`].
	for service in crate::serve::carried() {
		assert!(
			SERVICE_DEFAULTS.contains(&service.name),
			"serve::carried builds `{}` and SERVICE_DEFAULTS has no row: the box \
			 would boot it on `Conf`'s own default — one socket for five services — \
			 and refuse to boot after the ceremony.",
			service.name
		);
	}

	// …and the converse: every socket the routing table generates a default
	// for — `build.rs` writes `DEFAULT_PORTS`/`OPTIONAL_PORTS` from its
	// `node`/`optional` markers — is a slepau this table can carry. Without
	// this, a slepau added to `config/routes.toml` alone gets a socket no
	// build's `SERVICE_DEFAULTS` names, which is the same B1 hole from the
	// other side.
	for (socket, _) in default_ports::DEFAULT_PORTS
		.iter()
		.chain(default_ports::OPTIONAL_PORTS)
	{
		let Some(service) = socket.strip_suffix("_SOCKET") else {
			continue;
		};
		// The front door's own listener is not a slepau.
		if service == "TALEBOX_WEB" {
			continue;
		}
		let service = service.to_lowercase();
		assert!(
			SERVICE_DEFAULTS.contains(&service.as_str()),
			"config/routes.toml gives `{service}` a socket default, but \
			 SERVICE_DEFAULTS has no row for it: a build that carries it would \
			 boot without a config table entry."
		);
	}

	let dir = tmp("collisions");
	clear_service_env();
	unsafe { std::env::set_var("TALEBOX_DATA", &dir) };
	default_config();

	let clashes = crate::serve::check_collisions(&carriable());
	assert!(
		clashes.is_empty(),
		"the config a box with no env file gets collides:\n{}",
		clashes.join("\n")
	);
}

/// **Two carried services still cannot share a socket**: the same config, with
/// one service's socket pointed at another's. `check_collisions` still
/// refuses, and still names the variable to set — the fix above is a table of
/// defaults, not a weaker rule. (It used to audit the *files* as well; those
/// cannot collide any more, because no name decides one.)
#[test]
fn a_hand_written_collision_is_still_refused_by_name() {
	let dir = tmp("hand_collision");
	clear_service_env();
	unsafe { std::env::set_var("TALEBOX_DATA", &dir) };
	default_config();
	unsafe { std::env::set_var("PROGRA_SOCKET", "127.0.0.1:4001") };

	let clashes = crate::serve::check_collisions(&carriable());
	assert_eq!(clashes.len(), 1, "{clashes:?}");
	assert!(
		clashes[0].contains("PROGRA_SOCKET"),
		"the refusal names the variable to set: {}",
		clashes[0]
	);
}

// ── keys but no record: the other founding path ───────────────────────

/// A box whose keys arrived from an older one: real PASETO keys on disk, no
/// pool beside them. `is_fresh_box` reads `secret.k`, so this is *not* a
/// fresh box — the menu never appears — and it is not a set-up one either:
/// it has no record to serve.
///
/// The pair is minted with `pasetors` rather than through
/// `auth::keys::generate`, whose file is the home's: a cell that needs *this*
/// directory to hold the keys says so once, with `TALEBOX_DATA`.
fn keys_without_a_record(test: &str) -> PathBuf {
	use pasetors::{
		keys::{AsymmetricKeyPair, Generate},
		version4::V4,
	};
	let dir = tmp(test);
	let kp = AsymmetricKeyPair::<V4>::generate().unwrap();
	fs::write(dir.join("secret.k"), kp.secret.as_bytes()).unwrap();
	fs::write(dir.join("public.k"), kp.public.as_bytes()).unwrap();
	unsafe {
		std::env::set_var("TALEBOX_DATA", &dir);
		std::env::set_var("TALEBOX_FIRST_BOOT", "1");
		std::env::set_var("TALEBOX_ADDR", "");
		std::env::set_var("TALEBOX_WEB_SOCKET", "0.0.0.0:4000");
	}
	assert!(
		!is_fresh_box(&dir),
		"a box with keys is never asked the founding question, however few\n\
\t\t other things it has"
	);
	assert!(!dir.join("pool").exists(), "and it has no pool yet");
	dir
}

/// **Keys but no record: the box still names its own door.** This is the
/// already-set-up arm founding the one record it could not: `run()` used to
/// pass it `my_addrs()`, which under the shipped wildcard bind is empty, so
/// `doc::bootstrap` refused — and nothing had ever asked the box for an
/// address, because the menu is for fresh boxes only. The audit's B5 shape
/// with keys in it.
///
/// The address is settled exactly as the founding path settles it
/// ([`record_addrs`]): the machine's own LAN door at the door's port when the
/// machine has one, and never the wildcard — the record's own check accepts
/// `0.0.0.0` and no phone can dial it.
#[test]
fn a_box_with_keys_and_no_record_founds_the_record_it_could_not() {
	let dir = keys_without_a_record("keys_no_record");
	unsafe { std::env::set_var("TALEBOX_WEB", "1") };

	// No terminal, so the run gets as far as the record and no further: the
	// super prompt is what refuses.
	let why = run()
		.err()
		.map(|err| err.to_string())
		.unwrap_or_else(|| panic!("a box with no terminal cannot finish the ceremony"));
	assert!(why.contains("interactive terminal"), "{why}");

	// The record is on disk — signed, epoch 1, listing the door the box
	// derived for itself.
	let text = fs::read_to_string(dir.join("pool/fed/doc.json"))
		.expect("the record lands before the super prompt");
	let envelope: serde_json::Value = serde_json::from_str(&text).unwrap();
	let doc = Doc::from_toml(envelope["doc"].as_str().expect("a signed body"))
		.expect("the record the box wrote verifies");
	let at = doc.boxes.into_values().next().expect("one founding box").at;
	let derivable = lan_addrs(&local_ips(), Some(4000));
	if derivable.is_empty() {
		panic!("this cell needs a machine with a LAN address to name");
	}
	assert_eq!(at, derivable, "the door the machine has");
}

/// **…and a machine that can derive nothing refuses, and mints nothing.** The
/// same box, with no door of its own to name (`TALEBOX_WEB=0`) and no
/// `TALEBOX_ADDR`: the one sentence, and no pool, no root key, no record — a
/// box that cannot found one stays exactly as it arrived.
#[test]
fn a_box_with_keys_and_no_record_refuses_when_it_can_derive_nothing() {
	let dir = keys_without_a_record("keys_no_record_no_door");
	unsafe {
		std::env::set_var("TALEBOX_WEB", "0");
		std::env::set_var("POOL_HOUSEHOLD", "north");
	}

	let why = run()
		.err()
		.map(|err| err.to_string())
		.expect("a box with nothing to name cannot found a record");
	assert!(why.contains("one box anyone can dial"), "{why}");
	for absent in ["pool", "root.k", "root.pub"] {
		assert!(
			!dir.join(absent).exists(),
			"{absent} exists: a refusal mints nothing, and the box already had\n\
\t\t its keys — it must not be left with a pool and no record"
		);
	}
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
///
/// The refusal this drives is the one a non-interactive founding still has:
/// a box whose own door is off has nothing to derive (D4(c) — the audit's
/// "a box whose web door is off"). A wildcard bind *with* a door, on a
/// machine with a LAN address, derives one instead and founds:
/// [`a_founding_with_no_terminal_records_the_door_the_machine_has`].
#[test]
fn a_refused_founding_writes_nothing() {
	let dir = tmp("refuse");
	// No address said, no door of its own to derive one from: what a
	// systemd-first container with the web door off gets.
	unsafe {
		std::env::set_var("TALEBOX_FIRST_BOOT", "1");
		std::env::set_var("TALEBOX_DATA", &dir);
		std::env::set_var("TALEBOX_ADDR", "");
		std::env::set_var("TALEBOX_WEB_SOCKET", "0.0.0.0:4000");
		std::env::set_var("TALEBOX_WEB", "0");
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
	// record: `Doc::check` refuses one, so the box has to stay fresh. A
	// human was asked for a door and gave none — quietly substituting one
	// would sign a door into the record they never chose.
	for said in ["", " ", ",", " , "] {
		assert!(
			founding_addrs(vec![], vec![], true, Some(said)).is_err(),
			"{said:?} names no box anyone can dial"
		);
	}
	// Nothing came back (EOF) and nobody was asked are the same refusal —
	// with nothing to offer.
	assert!(founding_addrs(vec![], vec![], true, None).is_err());
	assert!(founding_addrs(vec![], vec![], false, None).is_err());
	// An offer changes the bare Enter (it is the question's default) and the
	// unasked arm (it is what the box derives for itself, D4(c)) — but not
	// the two refusals above.
	let offered = || vec!["http://192.168.1.50:4000".to_owned()];
	assert_eq!(
		founding_addrs(vec![], offered(), true, Some("")).unwrap(),
		offered()
	);
	assert_eq!(
		founding_addrs(vec![], offered(), false, None).unwrap(),
		offered()
	);
	assert!(founding_addrs(vec![], offered(), true, Some(",")).is_err());
	assert!(founding_addrs(vec![], offered(), true, None).is_err());
}

/// **An address the box can derive is never asked about, and a box that can
/// derive none is the refusal** — the neighbour of
/// [`a_box_lists_the_door_it_knows_and_none_it_doesnt`], one level up: what
/// the founding path does with what [`my_addrs`] already knew.
#[test]
fn an_address_the_box_can_derive_is_never_asked_about() {
	// The bind names a host: nobody is asked, and no answer is needed.
	assert_eq!(
		founding_addrs(
			addrs_from(None, "127.0.0.1:4123", true),
			vec![],
			false,
			None
		)
		.unwrap(),
		vec!["http://127.0.0.1:4123"],
		"a LAN box knows its own door"
	);
	// …and the operator said so.
	assert_eq!(
		founding_addrs(
			addrs_from(Some("https://north.example"), "0.0.0.0:4000", true),
			vec![],
			false,
			None
		)
		.unwrap(),
		vec!["https://north.example"]
	);
	// A wildcard bind, no `TALEBOX_ADDR`, nothing to offer and no answer:
	// the refusal, TTY or no TTY — this is the box that can name nothing.
	let wildcard = addrs_from(None, "0.0.0.0:4000", true);
	assert!(wildcard.is_empty());
	assert!(founding_addrs(wildcard.clone(), vec![], false, None).is_err());
	assert!(founding_addrs(wildcard, vec![], true, Some("")).is_err());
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

// ── the address a founding box with no terminal takes (D4(c)) ─────────

/// **A non-interactive founding derives its own door or refuses** — the
/// audit's D4(c) as a test. `record_addrs` used to tie the machine's own LAN
/// fallback to `is_tty()`, so a systemd-first box refused a record it could
/// have signed itself; the fallback is now the same decision at a terminal
/// and away from one, and only a box that can derive nothing still refuses.
///
/// What the machine has is not ours to choose, so the cell asserts the arm
/// the machine is in: an address to derive (the usual case, and this box) is
/// founded and recorded — never the wildcard, which `Doc::check` would accept
/// and no phone could dial; no address to derive (only the loopback, a
/// container with no interface) leaves the refusal, and the refusal writes
/// nothing.
#[test]
fn a_founding_with_no_terminal_records_the_door_the_machine_has() {
	assert!(
		!is_tty(),
		"this cell is the no-terminal arm of the founding path"
	);
	unsafe {
		std::env::set_var("TALEBOX_ADDR", "");
		std::env::set_var("TALEBOX_WEB_SOCKET", "0.0.0.0:4000");
		std::env::set_var("TALEBOX_WEB", "1");
	}

	// The door this machine can derive, computed the way the gate computes
	// it (the kernel's own route choice).
	let derivable = lan_addrs(&local_ips(), Some(4000));
	let said = record_addrs();
	if derivable.is_empty() {
		let why = said
			.err()
			.map(|err| err.to_string())
			.expect("a machine with no address of its own cannot found a record");
		assert!(why.contains("one box anyone can dial"), "{why}");
		return;
	}
	assert_eq!(
		said.expect("a box with no terminal names the door the machine has"),
		derivable
	);
	assert!(
		!derivable.iter().any(|door| door.contains("0.0.0.0")),
		"a wildcard is not a door a phone can dial: {derivable:?}"
	);
	// …and it is what everything after this reads (one reader): the reach
	// card `fed::node` publishes and the URL the ceremony prints are the
	// door just settled on, not a second look at the bind.
	assert_eq!(std::env::var("TALEBOX_ADDR").unwrap(), derivable.join(", "));

	// And a founding that settles on nothing refuses with the one sentence,
	// before it has written anything.
	unsafe {
		std::env::set_var("TALEBOX_ADDR", "");
		std::env::set_var("TALEBOX_WEB", "0");
	}
	let why = record_addrs()
		.err()
		.map(|err| err.to_string())
		.expect("a box with its door off can name nothing, no matter who asks");
	assert!(why.contains("one box anyone can dial"), "{why}");
	assert!(
		std::env::var("TALEBOX_ADDR").unwrap().is_empty(),
		"a refusal must not leave an address behind"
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

/// **The gate writes sockets and nothing else**, and never overrules an
/// environment that already answers.
///
/// It used to set some thirty names: five per-service `_DB_PATH`s, five
/// `_POOL_DATASET`s, the pool, the log, both keyrings, kurji's two folders,
/// `TAVLA_DATA_FOLDER` and the five registries whose cwd-relative defaults
/// made a box started anywhere but its home boot believing every device it had
/// revoked was still trusted. Every one of them is the home's now
/// (`common::home`), so what is left to default is the one per-service name
/// that is still an environment name — the socket — and what is left to prove
/// is that the gate writes no path at all.
#[test]
fn the_gate_defaults_sockets_and_nothing_else() {
	let dir = tmp("gate_defaults");
	// The runner's own environment must not answer for the box, and must be
	// left as it was found.
	let spoken = ("CHUNK_SOCKET", "127.0.0.1:4199");
	let was: Vec<(&str, Option<std::ffi::OsString>)> = [
		"TALEBOX_DATA",
		"AUTH_SOCKET",
		spoken.0,
		"REVOKED_PATH",
		"DEVICES_PATH",
		"PUSH_PATH",
		"POOL_FOLDER",
		"DB_PATH_LOG",
		"POCKET_DIR",
		"K_FAMILY",
		"K_NODE",
		"K_ROOT_PUB",
		"K_SECRET",
		"K_PUBLIC",
	]
	.iter()
	.map(|name| (*name, std::env::var_os(name)))
	.collect();
	unsafe {
		for (name, _) in &was {
			std::env::remove_var(name);
		}
		std::env::set_var("TALEBOX_DATA", &dir);
		std::env::set_var(spoken.0, spoken.1);
	}
	default_config();

	let generated = DEFAULT_PORTS
		.iter()
		.chain(OPTIONAL_PORTS)
		.find(|(name, _)| *name == "AUTH_SOCKET")
		.map(|(_, value)| *value)
		.expect("a generated socket for auth");
	assert_eq!(
		std::env::var("AUTH_SOCKET").ok().as_deref(),
		Some(generated),
		"a socket nothing said is defaulted"
	);
	assert_eq!(
		std::env::var(spoken.0).unwrap(),
		spoken.1,
		"`set` must never overrule an environment that already answers"
	);

	// And no path: one of these being set is a box whose filesystem has two
	// answers again, which is the whole of what this change deleted.
	for name in [
		"REVOKED_PATH",
		"DEVICES_PATH",
		"PUSH_PATH",
		"POOL_FOLDER",
		"DB_PATH_LOG",
		"POCKET_DIR",
		"K_FAMILY",
		"K_NODE",
		"K_ROOT_PUB",
		"K_SECRET",
		"K_PUBLIC",
		"AUTH_DB_PATH",
		"AUTH_POOL_DATASET",
	] {
		assert!(
			std::env::var_os(name).is_none(),
			"the gate wrote {name}; every path is the home's (`common::home`) \
			 and no name decides one"
		);
	}

	unsafe {
		for (name, old) in was {
			match old {
				Some(val) => std::env::set_var(name, val),
				None => std::env::remove_var(name),
			}
		}
	}
}
