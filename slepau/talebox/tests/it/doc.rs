//! **M0's acceptance, against the real binary.**
//!
//! > *"first boot writes a signed epoch-1 doc; `talebox doc show` prints
//! > it; a lower-epoch doc is refused with a clear error"* —
//! > `docs/talebox_federation.md`
//!
//! `common::federation` already pins the mechanism (sign/verify, fencing,
//! the ownership rule). What is only provable from here is the **ceremony**:
//! that a box which has never been told anything ends up holding a doc it
//! can verify, that the box without the pen refuses to sign and says where
//! the pen is, and that the recovery kit carries the pen.
//!
//! Every test drives one process per command, exactly as a human would
//! type it, and mints its own keys — nothing here depends on the developer's
//! `keys/` folder, and nothing here writes to it.

use std::{fs, path::Path, process::Output};

use common::federation::{Doc, SignedDoc, Tier};
use pool::{Pool, escrow::Escrow, seal::read_key32};

use crate::{node, tmp::TmpDir};

fn tmp(name: &str) -> TmpDir { TmpDir::new("doc", name) }

/// The binary, with every key and the pool pointed inside `dir`.
///
/// `env_clear` (inside `node::cli`) because the dev shell exports `K_FAMILY`
/// and friends at the repo's own `keys/` — a test that signed a placement
/// doc there would be a test that federated the developer's laptop. This
/// used to be the only runner of four that cleared; now they all share one
/// (docs/dedup_2026-08-30.md 1.5).
fn talebox(dir: &Path, args: &[&str]) -> Output { node::cli(dir, args) }

fn stdout(out: &Output) -> String { String::from_utf8_lossy(&out.stdout).into_owned() }
fn both(out: &Output) -> String {
	format!(
		"{}{}",
		String::from_utf8_lossy(&out.stdout),
		String::from_utf8_lossy(&out.stderr)
	)
}

fn ok(out: &Output, what: &str) -> String {
	assert!(
		out.status.success(),
		"{what} should have worked:\n{}",
		both(out)
	);
	stdout(out)
}

fn doc_path(dir: &Path) -> std::path::PathBuf {
	dir.join("pool").join("fed").join("doc.json")
}

/// The envelope on disk, read the way a peer would.
fn envelope(dir: &Path) -> SignedDoc {
	let path = doc_path(dir);
	let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
	serde_json::from_str(&text).unwrap_or_else(|e| panic!("{path:?}: {e}"))
}

/// The doc, verified against the root public half this box actually holds —
/// which is the only check that means anything.
fn verified(dir: &Path) -> Doc {
	let root = read_key32(&dir.join("root.pub"))
		.unwrap()
		.expect("a root public half beside the secret");
	envelope(dir).verify(&root).expect("the doc to verify")
}

/// This box's node key, without minting anything: the keys are already
/// there by the time any test asks.
fn node_public(dir: &Path) -> [u8; 32] {
	Pool::open_at(dir.join("pool"), &dir.join("family.k"), &dir.join("node.k"))
		.unwrap()
		.node_public()
}

// ── first boot ─────────────────────────────────────────────────────────

/// A brand new box ends up federated with itself.
///
/// The ceremony needs a TTY and a test isn't one, so the boot stops at the
/// recovery passphrase — but the doc is written before that, and it is a
/// real signed doc: epoch 1, one node, this one, root tier.
#[test]
fn first_boot_signs_an_epoch_one_doc_naming_this_box_root() {
	let dir = tmp("first_boot");
	// docs/dedup_2026-08-30.md 2.22: the env-cleared fresh boot, shared.
	let out = node::fresh_boot(&dir);
	let printed = both(&out);

	assert!(
		dir.join("root.k").is_file(),
		"the family root key is minted like every other key:\n{printed}"
	);
	assert!(dir.join("root.pub").is_file(), "and its public half");

	let doc = verified(&dir);
	assert_eq!(doc.doc_epoch, 1, "a federation starts at epoch 1");
	assert_eq!(doc.nodes.len(), 1, "a federation of one");

	let me = node_public(&dir);
	let (name, entry) = doc
		.node_by_key(&me)
		.expect("the doc names the box that wrote it");
	assert_eq!(
		name,
		Doc::node_name(&me),
		"the node's name is derived from its key, not invented"
	);
	assert_eq!(
		entry.tier(),
		Tier::Root,
		"the founding box holds the pen: {printed}"
	);
	assert_eq!(entry.household, "home", "POOL_HOUSEHOLD's default");

	// And the human met the name, because it is the prefix of every id
	// this box will ever mint.
	assert!(
		printed.contains("Placement doc: signed, epoch 1"),
		"first boot says what it wrote:\n{printed}"
	);
	assert!(
		printed.contains(&format!("this box is '{name}'")),
		"first boot introduces the node by name:\n{printed}"
	);
}

/// Twice is the same as once. First boot runs on every boot, and a box
/// that already has a doc must keep it — re-bootstrapping would drop every
/// peer it had learned about.
#[test]
fn a_second_boot_keeps_the_doc_it_already_signed() {
	let dir = tmp("twice");
	let boot = || node::fresh_boot(&dir);
	boot();
	let first = fs::read(doc_path(&dir)).unwrap();
	let printed = both(&boot());
	assert_eq!(
		first,
		fs::read(doc_path(&dir)).unwrap(),
		"the doc is not re-signed on every boot:\n{printed}"
	);
	assert!(
		printed.contains("Placement doc: found (epoch 1"),
		"and it says so:\n{printed}"
	);
}

// ── show ───────────────────────────────────────────────────────────────

/// A box with no doc is the normal case, not a fault. `doc show` there
/// must read like an answer, because a scary error on a single-box family
/// is a support call about something that is working.
#[test]
fn show_on_an_unfederated_box_is_friendly() {
	let dir = tmp("unfederated");
	let out = talebox(&dir, &["doc", "show"]);
	let text = ok(&out, "doc show with no doc");
	assert!(
		text.contains("isn't federated yet"),
		"it says so plainly:\n{text}"
	);
	assert!(
		text.contains("doc init"),
		"and says how to get a doc:\n{text}"
	);
	assert!(
		!text.to_lowercase().contains("error"),
		"nothing went wrong:\n{text}"
	);
}

#[test]
fn show_prints_the_doc_the_epoch_and_that_it_verifies() {
	let dir = tmp("show");
	ok(&talebox(&dir, &["doc", "init"]), "doc init");
	let text = ok(&talebox(&dir, &["doc", "show"]), "doc show");
	let me = Doc::node_name(&node_public(&dir));

	assert!(text.contains("epoch      1"), "the epoch:\n{text}");
	assert!(text.contains("signature  verifies"), "the check:\n{text}");
	assert!(text.contains(&me), "which node this box is:\n{text}");
	assert!(
		text.contains("nodes own what they mint"),
		"who owns what:\n{text}"
	);
	assert!(
		text.contains("of new blobs"),
		"the placement share:\n{text}"
	);
	assert!(text.contains("[nodes."), "the body, as signed:\n{text}");

	// `--body` is the other half of the edit loop: it prints bytes, and
	// exactly the bytes that were signed.
	let body = ok(
		&talebox(&dir, &["doc", "show", "--body"]),
		"doc show --body",
	);
	assert_eq!(
		body,
		envelope(&dir).doc,
		"--body is the signed text, verbatim"
	);
}

// ── sign ───────────────────────────────────────────────────────────────

/// The refusal that is a feature. A box without the root key can't sign,
/// and saying only "not found" would send a human hunting for a bug
/// instead of walking to the box that holds the pen.
#[test]
fn sign_without_the_root_key_says_who_can() {
	let dir = tmp("norootkey");
	ok(&talebox(&dir, &["doc", "init"]), "doc init");
	let root = Doc::node_name(&node_public(&dir));

	// A member-tier box: it has the doc and the public half, never the
	// secret. That is the ordinary case for every node but one.
	fs::remove_file(dir.join("root.k")).unwrap();

	let out = talebox(&dir, &["doc", "sign"]);
	assert!(!out.status.success(), "it must refuse");
	let text = both(&out);
	assert!(
		text.contains(&format!("Sign it on {root}")),
		"the refusal names the box that can:\n{text}"
	);
	assert!(
		text.contains("exactly one box holds the pen"),
		"and says why the gap exists:\n{text}"
	);
}

/// Re-signing an unchanged doc is not a no-op: it is how a peer gets
/// fenced. Exactly one epoch, and the result still verifies.
#[test]
fn sign_bumps_the_epoch_by_one_and_still_verifies() {
	let dir = tmp("bump");
	ok(&talebox(&dir, &["doc", "init"]), "doc init");
	assert_eq!(verified(&dir).doc_epoch, 1);

	let text = ok(&talebox(&dir, &["doc", "sign"]), "doc sign");
	assert_eq!(verified(&dir).doc_epoch, 2, "exactly one epoch:\n{text}");
	assert!(
		text.contains("nothing changed"),
		"an empty diff is itself the report:\n{text}"
	);

	ok(&talebox(&dir, &["doc", "sign"]), "doc sign again");
	assert_eq!(verified(&dir).doc_epoch, 3, "and again, one at a time");
}

/// The edit loop, end to end: print the body, add a node, sign it back.
/// The diff is printed because a human about to sign should see what they
/// are signing.
#[test]
fn sign_from_a_file_takes_the_edit_and_reports_the_diff() {
	let dir = tmp("edit");
	ok(&talebox(&dir, &["doc", "init"]), "doc init");
	let peer = Doc::node_name(&[2u8; 32]);

	let edited = dir.join("edited.toml");
	fs::write(
		&edited,
		format!(
			"{}\n\
			 [nodes.{peer}]\n\
			 addrs = [\"https://south.example:4000\"]\n\
			 node_pk = \"{}\"\n\
			 household = \"south\"\n\
			 caps = [\"blind\"]\n\
			 weight = 1\n\
			 pin = []\n",
			envelope(&dir).doc,
			hex::encode([2u8; 32])
		),
	)
	.unwrap();

	let text = ok(
		&talebox(&dir, &["doc", "sign", "--file", edited.to_str().unwrap()]),
		"doc sign --file",
	);
	assert!(
		text.contains(&format!("+ node {peer}")),
		"the diff names what changed:\n{text}"
	);

	let doc = verified(&dir);
	assert_eq!(doc.doc_epoch, 2, "still one epoch at a time");
	assert_eq!(doc.nodes.len(), 2, "the peer landed");
	assert_eq!(doc.node(&peer).unwrap().tier(), Tier::Blind);
}

/// A doc that `Doc::check` refuses never reaches a signature, and never
/// reaches the disk. Half a doc on disk is worse than none: the box would
/// fence itself on something nobody can verify.
#[test]
fn a_doc_that_fails_its_own_check_is_refused_before_anything_is_written() {
	let dir = tmp("badedit");
	ok(&talebox(&dir, &["doc", "init"]), "doc init");
	let before = fs::read(doc_path(&dir)).unwrap();

	// A node name that isn't a proquint: the grammar is closed on both
	// ends, because this name is the first quint of every id it mints.
	let bad = dir.join("bad.toml");
	fs::write(
		&bad,
		format!(
			"{}\n\
			 [nodes.NOTAQUINT]\n\
			 node_pk = \"{}\"\n\
			 household = \"south\"\n\
			 caps = [\"blind\"]\n\
			 weight = 1\n",
			envelope(&dir).doc,
			hex::encode([3u8; 32])
		),
	)
	.unwrap();

	let out = talebox(&dir, &["doc", "sign", "--file", bad.to_str().unwrap()]);
	assert!(!out.status.success(), "it must refuse");
	let text = both(&out);
	assert!(
		text.contains("NOTAQUINT") && text.contains("proquint"),
		"the refusal names the thing that is wrong:\n{text}"
	);
	assert_eq!(
		before,
		fs::read(doc_path(&dir)).unwrap(),
		"the doc in force is untouched"
	);
	assert_eq!(verified(&dir).doc_epoch, 1, "and the epoch didn't move");
}

// ── push ───────────────────────────────────────────────────────────────

/// `doc push` on a federation of one has nobody to tell, and says so
/// without failing. With a peer it dials that peer over `/fed/stream` and
/// reports what it got back — per peer, because "delivered to 2 of 3" is
/// the fact a human acts on.
///
/// The peer here is deliberately unreachable, which is the case worth
/// pinning: a push that cannot land must say which address failed and must
/// **not** read as a lost doc. Every peer beacons its epoch and a node
/// behind is handed the doc on sight, so an unanswered push is the fast
/// path missing, not the only one.
#[test]
fn push_names_the_peers_it_would_reach() {
	let dir = tmp("push");
	ok(&talebox(&dir, &["doc", "init"]), "doc init");

	let alone = ok(&talebox(&dir, &["doc", "push"]), "doc push, alone");
	assert!(
		alone.contains("federation of one"),
		"nobody to tell:\n{alone}"
	);

	let peer = Doc::node_name(&[4u8; 32]);
	let edited = dir.join("edited.toml");
	fs::write(
		&edited,
		format!(
			"{}\n\
			 [nodes.{peer}]\n\
			 addrs = [\"https://south.example:4000\"]\n\
			 node_pk = \"{}\"\n\
			 household = \"south\"\n\
			 caps = [\"member\"]\n\
			 weight = 1\n\
			 pin = []\n",
			envelope(&dir).doc,
			hex::encode([4u8; 32])
		),
	)
	.unwrap();
	ok(
		&talebox(&dir, &["doc", "sign", "--file", edited.to_str().unwrap()]),
		"doc sign --file",
	);

	let text = ok(&talebox(&dir, &["doc", "push"]), "doc push, with a peer");
	assert!(text.contains(&peer), "it names the peer:\n{text}");
	assert!(
		text.contains("https://south.example:4000"),
		"and the address it dialed, as the doc spells it:\n{text}"
	);
	assert!(
		text.contains("0 of 1") && text.contains('\u{2717}'),
		"and does not pretend to have delivered anything:\n{text}"
	);
	assert!(
		text.contains("aren't stuck"),
		"and says the beacon catches that peer up anyway, so nobody sits \
		 re-running this:\n{text}"
	);
}

// ── the flip, and the node running here ────────────────────────────────

/// **A checkout of this box's own dataset fences the node running here
/// before the command returns** (FED-4a).
///
/// The quiet case of the ceremony — checking your own notes out to another
/// box before a trip — used to fence the *CLI*: `Fed::accept` wrote the doc
/// and the fence file, and the node acking writes beside it re-read the doc
/// on its beacon cadence, twenty seconds of acked writes later. A real
/// process, a real CLI, and a write the instant the command comes back.
#[test]
fn checkout_fences_the_node_running_here_before_it_returns() {
	let mut box_ = node::founded("doc", "checkout_nudge", &[]);
	let me = verified(&box_.dir)
		.nodes
		.keys()
		.next()
		.cloned()
		.expect("first boot named this box");
	// chunk's dataset under this box's name — a pen the doc can move.
	let dataset = format!("{me}/chunk");
	box_.shut_down();
	let box_ = node::Spawn::again(&box_)
		.env("CHUNK_POOL_DATASET", &dataset)
		.start();
	box_.waits_up();
	let cookie = node::login_super(&box_);
	node::write_note(&box_, &cookie, "before the pen moves");

	// A peer to hand the pen to, signed into the doc by hand.
	let peer = Doc::node_name(&[4u8; 32]);
	let edited = box_.dir.join("edited.toml");
	fs::write(
		&edited,
		format!(
			"{}\n\
			 [nodes.{peer}]\n\
			 addrs = [\"https://south.example:4000\"]\n\
			 node_pk = \"{}\"\n\
			 household = \"south\"\n\
			 caps = [\"member\"]\n\
			 weight = 1\n\
			 pin = []\n",
			envelope(&box_.dir).doc,
			hex::encode([4u8; 32])
		),
	)
	.unwrap();
	ok(
		&talebox(&box_.dir, &[
			"doc",
			"sign",
			"--file",
			edited.to_str().unwrap(),
		]),
		"doc sign --file",
	);

	// The checkout, from a second process that knows where the node's door
	// is — exactly what a human at the terminal has.
	let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_talebox"));
	cmd
		.args(["doc", "checkout", &dataset, "--to", &peer])
		.env_clear();
	for (key, value) in node::cli_env(&box_.dir) {
		cmd.env(key, value);
	}
	let out = cmd
		.env(
			"TALEBOX_WEB_SOCKET",
			format!("127.0.0.1:{}", box_.ports.web),
		)
		.stdin(std::process::Stdio::null())
		.output()
		.expect("talebox to run");
	let text = ok(&out, "doc checkout");
	assert!(
		text.contains("took it"),
		"the node running here confirmed the doc:\n{text}"
	);

	// Not a beacon interval later: now. The pen left this box, and the
	// node acking writes here knows it.
	let (status, res) = node::request(
		box_.ports.chunk,
		"PUT",
		"/chunks",
		Some(&serde_json::json!({ "value": "after the pen moved" }).to_string()),
		Some(&cookie),
	);
	assert_eq!(
		status,
		409,
		"the node acked a write into a dataset whose pen just left:\n{res}\n— the box \
		 said —\n{}",
		box_.output()
	);
}

/// **A checkout raced by an approval is refused, and nothing is forked**
/// (FED-9 × FED-4b, the CLI's half). The checkout mints epoch+1 from the doc
/// it planned on, tells the old owner, and only then accepts — and an
/// approval that signed the same epoch meanwhile used to meet it at the
/// tiebreak: either the checkout won by digest and the enrollment vanished,
/// or it was refused after the old owner had taken it. Accepted from the
/// base it was planned on, it is refused instead, the approval stands, and
/// the refusal says so.
///
/// The window is the nudge: the old owner is this box, so the CLI hands the
/// doc to "the node running here" over loopback — a door this test holds,
/// which answers only once it has signed a join into the same `fed/`.
#[test]
fn a_checkout_raced_by_an_approval_is_refused_and_nothing_is_forked() {
	let dir = tmp("checkout_raced");
	ok(&talebox(&dir, &["doc", "init"]), "doc init");
	let me = Doc::node_name(&node_public(&dir));
	let dataset = format!("{me}/chunk");

	// A peer to hand the pen to, signed in by hand — epoch 2.
	let peer = Doc::node_name(&[4u8; 32]);
	let edited = dir.join("peer.toml");
	fs::write(
		&edited,
		format!(
			"{}\n\
			 [nodes.{peer}]\n\
			 addrs = [\"https://south.example:4000\"]\n\
			 node_pk = \"{}\"\n\
			 household = \"south\"\n\
			 caps = [\"member\"]\n\
			 weight = 1\n\
			 pin = []\n",
			envelope(&dir).doc,
			hex::encode([4u8; 32])
		),
	)
	.unwrap();
	ok(
		&talebox(&dir, &["doc", "sign", "--file", edited.to_str().unwrap()]),
		"doc sign --file",
	);
	assert_eq!(verified(&dir).doc_epoch, 2);

	// The approval that lands mid-checkout: a third box, from the doc in
	// force — what a click in auth signs.
	let east = Doc::node_name(&[5u8; 32]);
	let approval = dir.join("approval.toml");
	fs::write(
		&approval,
		format!(
			"{}\n\
			 [nodes.{east}]\n\
			 addrs = []\n\
			 node_pk = \"{}\"\n\
			 household = \"east\"\n\
			 caps = [\"member\"]\n\
			 weight = 1\n\
			 pin = []\n",
			envelope(&dir).doc,
			hex::encode([5u8; 32])
		),
	)
	.unwrap();

	// The door "the node running here" would answer at. It answers once —
	// after signing the approval — with a 404, which the CLI reads as
	// "nothing is running here" and carries on to accept.
	let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
	let port = listener.local_addr().unwrap().port();
	let signer = {
		let dir = dir.to_path_buf();
		let approval = approval.clone();
		std::thread::spawn(move || {
			let (mut conn, _) = listener.accept().unwrap();
			ok(
				&talebox(&dir, &["doc", "sign", "--file", approval.to_str().unwrap()]),
				"the racing approval",
			);
			use std::io::Write;
			conn
				.write_all(
					b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
				)
				.ok();
		})
	};

	let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_talebox"));
	cmd
		.args(["doc", "checkout", &dataset, "--to", &peer])
		.env_clear();
	for (key, value) in node::cli_env(&dir) {
		cmd.env(key, value);
	}
	let out = cmd
		.env("TALEBOX_WEB_SOCKET", format!("127.0.0.1:{port}"))
		.stdin(std::process::Stdio::null())
		.output()
		.expect("talebox to run");
	signer.join().unwrap();

	let text = both(&out);
	assert!(
		!out.status.success(),
		"a checkout whose base moved must be refused, not tiebroken:\n{text}"
	);
	assert!(
		text.contains("moved") && text.contains("epoch 3") && text.contains("epoch 2"),
		"both epochs, so the human knows what happened: {text}"
	);
	assert!(
		text.contains("again"),
		"and the way on \u{2014} the same checkout from the doc in force: {text}"
	);
	let doc = verified(&dir);
	assert_eq!(doc.doc_epoch, 3, "one epoch was spent: the approval's");
	assert!(
		doc.nodes.contains_key(&east),
		"the approval stands, whichever digest is lower"
	);
	assert_eq!(
		doc.owner_of(&dataset),
		Some(me.as_str()),
		"the checkout signed nothing into force"
	);
}

// ── the kit ────────────────────────────────────────────────────────────

/// **A kit that can't sign a doc is not a kit.**
///
/// Restore a family from escrow and you get every photo back — and, without
/// `root.k`, no way to say who is in the family ever again. So the root
/// key is in the default keyring, beside the pool's own.
#[test]
fn the_recovery_kit_carries_the_key_that_signs_the_doc() {
	let dir = tmp("escrow");
	ok(&talebox(&dir, &["doc", "init"]), "doc init");

	let kit = dir.join("escrow.json");
	ok(
		&talebox(&dir, &["escrow", "seal", "--out", kit.to_str().unwrap()]),
		"escrow seal",
	);

	let escrow = Escrow::read(&kit).unwrap();
	for name in ["family.k", "node.k", "root.k", "root.pub"] {
		assert!(
			escrow.names.iter().any(|held| held == name),
			"the keyring holds {name}: {:?}",
			escrow.names
		);
	}
}
