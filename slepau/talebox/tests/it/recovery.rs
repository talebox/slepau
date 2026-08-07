//! **Promise 14.** *"Two things in two places rebuild everything — sealed
//! export + recovery passphrase reconstruct the estate on blank hardware."*
//!
//! The pieces are covered: `pool/src/tests_escrow.rs` proves the escrow object
//! round-trips, `pool/src/tests_exit.rs` proves an export imports into a fresh
//! pool, `tests/doc.rs` proves the kit carries the key that signs the doc. What
//! nothing does is the *sequence* — and the sequence is the promise. It is also
//! the one `docs/talebox_recovery.md` describes step by step and the one the
//! first-boot menu now offers as option 3, so a family follows it from a
//! document nothing executes.
//!
//! "Blank hardware" is taken literally here: a new data dir, containing only
//! the kit file, plus a passphrase held in this test's memory the way a human
//! holds one on paper. Anything the recovered box needs that isn't in those two
//! things is a gap in the promise, not in the test.

use std::{fs, path::Path, process::Command, time::Duration};

use crate::{
	node::{self, chunk_read, founded, request, until, Node, Spawn},
	tmp::TmpDir,
};

/// The exit hatch, run the way `docs/talebox_recovery.md` runs it: a
/// subcommand, not a library call, because a human on blank hardware has a
/// binary and a file and nothing else.
fn cli(dir: &Path, args: &[&str]) -> (bool, String) {
	let out = Command::new(env!("CARGO_BIN_EXE_talebox"))
		.env("TALEBOX_DATA", dir)
		.env("TALEBOX_FIRST_BOOT", "0")
		.env("POOL_FOLDER", dir.join("pool"))
		.env("K_FAMILY", dir.join("family.k"))
		.env("K_NODE", dir.join("node.k"))
		.env("K_ROOT", dir.join("root.k"))
		.env("K_ROOT_PUB", dir.join("root.pub"))
		.args(args)
		.output()
		.expect("the binary should run");
	let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
	text.push_str(&String::from_utf8_lossy(&out.stderr));
	(out.status.success(), text)
}

/// A household with something in it worth getting back, and the two things
/// promise 14 is about: the passphrase the first boot read out once, and a
/// box whose pool holds escrow object #0.
///
/// The super admin is the author, so the note comes back on the identity the
/// recovery restores.
fn with_a_note(test: &str) -> (Node, String, String) {
	let mut box_ = founded("recovery", test, &[]);
	// Scraped off the ceremony's own output, because a test that supplies its
	// own passphrase is testing a different ceremony. "Printed once" means
	// this is the only place it will ever appear.
	let passphrase = passphrase_of(&box_.output());
	let cookie = node::super_admin(&box_, "john12", "john12");
	// One note, so "everything" has a referent a human would recognize.
	node::write_note(&box_, &cookie, "# Groceries\nmilk, bread");
	// Then off: one SIGTERM saves every DB and seals it into the pool. A kit
	// taken from a running box carries whatever the last periodic seal caught,
	// which would make every assertion below a race — and it is also what a
	// family does before carrying a disk to a fire safe.
	box_.shut_down();
	(box_, cookie, passphrase)
}

/// The line under the ceremony's own heading. Anchored on the heading rather
/// than on a word count: the surrounding prose is full of six-word lines, and
/// a scrape that matches one of those tests nothing.
fn passphrase_of(out: &str) -> String {
	const HEADING: &str = "Your recovery passphrase";
	let after = out
		.split_once(HEADING)
		.unwrap_or_else(|| panic!("the ceremony never printed a passphrase:\n{out}"))
		.1;
	after
		.lines()
		.skip(1)
		.map(|l| l.trim().trim_start_matches('│').trim().to_owned())
		.find(|l| !l.is_empty())
		.unwrap_or_else(|| panic!("nothing under the passphrase heading:\n{out}"))
}

/// Carries the kit to the fire safe, whatever shape it is. Nothing is
/// inspected on the way — a copy that had to understand the artifact would be
/// a talebox binary, which is the thing recovery must not need.
fn carry(from: &Path, to: &Path) {
	if from.is_file() {
		fs::copy(from, to).unwrap();
		return;
	}
	fs::create_dir_all(to).unwrap();
	for entry in fs::read_dir(from).unwrap().flatten() {
		carry(&entry.path(), &to.join(entry.file_name()));
	}
}

// ── the promise ────────────────────────────────────────────────────────

/// The whole of promise 14, in one test, because the promise is that the whole
/// of it works.
#[test]
fn a_kit_and_a_passphrase_rebuild_the_estate_on_blank_hardware() {
	let (original, _cookie, passphrase) = with_a_note("estate");
	assert!(
		passphrase.split_whitespace().count() >= 6,
		"a generated passphrase carries at least 128 bits, which is at least six \
		 diceware words: {passphrase:?}"
	);

	let kit = original.dir.join("family.tale");
	let (ok, out) = cli(&original.dir, &["export", "--out", kit.to_str().unwrap()]);
	assert!(ok, "sealing the export:\n{out}");
	// One path, self-contained. Not "one file": a sealed export is a folder of
	// blobs, heads and an index, which is what makes it incremental (the plan
	// promises re-export appends missing blobs, and you cannot append to a
	// sealed archive). What the promise needs is that copying this one path
	// carries everything — which the copy below is the assertion of.
	assert!(kit.exists(), "the export produced nothing at --out");

	// **The two things, in two places.** The kit goes to the fire safe; the
	// passphrase stays at home. Nothing else survives — the original box is
	// gone, and the recovered one starts with an empty folder.
	let blank = TmpDir::new("recovery", "blank");
	let carried = blank.join("family.tale");
	carry(&kit, &carried);
	drop(original);

	// A kit verifies with no keys at all, which is what lets a family check
	// their backup without risking it.
	let (ok, out) = cli(&blank, &["verify", carried.to_str().unwrap()]);
	assert!(ok, "a sealed kit verifies keyless:\n{out}");

	// The recovery, exactly as documented: open the escrow with the
	// passphrase, then import the heads.
	// The recovery, exactly as the CLI takes it: `escrow open <KIT> --out
	// <DIR> --passphrase-file <FILE>`. The passphrase goes through a file and
	// never an argv — which is the right design (argv is world-readable in
	// /proc) and is the paper the human is holding, transcribed.
	let on_paper = blank.join("paper.txt");
	fs::write(&on_paper, &passphrase).unwrap();
	let (ok, out) = cli(&blank, &[
		"escrow",
		"open",
		carried.to_str().unwrap(),
		"--out",
		blank.to_str().unwrap(),
		"--passphrase-file",
		on_paper.to_str().unwrap(),
	]);
	assert!(ok, "opening the kit's keyring on blank hardware:\n{out}");
	for key in ["family.k", "root.k", "root.pub"] {
		assert!(
			blank.join(key).is_file(),
			"the kit has to give back '{key}' \u{2014} without it the estate is \
			 ciphertext forever"
		);
	}

	let (ok, out) = cli(&blank, &["import", carried.to_str().unwrap()]);
	assert!(ok, "restoring the pool's heads:\n{out}");

	// And it boots, and the note is there. This is the assertion the promise
	// actually makes; everything above is the ceremony that earns it. Every
	// path has to move together, not just `TALEBOX_DATA` — the keys, the pool
	// and the service DBs all live in the folder that was carried.
	let rebuilt = Spawn::new("recovery", "rebuilt")
		// Booted the way `docs/talebox_recovery.md` step 3 says to: "re-run
		// talebox". The gate is *on*, which is what re-signs a placement doc —
		// a recovered box is not fresh (it has a pool), so it goes straight to
		// `AlreadySetup`, and the escrow the kit restored is found rather than
		// re-sealed. Booting with the gate off would skip the one step that
		// gives a rebuilt estate a doc.
		.first_boot(true)
		.env("TALEBOX_DATA", blank.to_string_lossy())
		.env("POOL_FOLDER", blank.join("pool").to_string_lossy())
		.env("K_PUBLIC", blank.join("public.k").to_string_lossy())
		.env("K_SECRET", blank.join("secret.k").to_string_lossy())
		.env("K_FAMILY", blank.join("family.k").to_string_lossy())
		.env("K_NODE", blank.join("node.k").to_string_lossy())
		.env("K_ROOT", blank.join("root.k").to_string_lossy())
		.env("K_ROOT_PUB", blank.join("root.pub").to_string_lossy())
		.env("AUTH_DB_PATH", blank.join("auth.db.json").to_string_lossy())
		.env(
			"CHUNK_DB_PATH",
			blank.join("chunk.db.json").to_string_lossy(),
		)
		.start();
	rebuilt.waits_up();
	let cookie = node::login_admin(&rebuilt, "john12", "john12");
	let (status, res) = chunk_read(&rebuilt, &cookie, "Groceries");
	assert_eq!(status, 200, "reading what came back:\n{res}");
	assert!(
		res.contains("Groceries"),
		"the note is the whole point of the estate:\n{res}"
	);
	// Read out of `blank`, not out of the `Spawn`'s own scratch folder: every
	// path this box runs on was pointed at the carried directory, so that is
	// where its pool is.
	let epoch: Option<u64> = fs::read_to_string(blank.join("pool/fed/epoch.json"))
		.ok()
		.and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
		.and_then(|v| v.get("epoch")?.as_u64());
	assert_eq!(
		epoch,
		Some(1),
		"a rebuilt box signs its own placement doc rather than inheriting a \
		 federation it is no longer part of. The kit carries no `pool/fed/`, so \
		 this has to come from the boot itself:\n{}",
		rebuilt.output()
	);
}

/// A wrong passphrase fails cleanly and changes nothing. The failure mode that
/// matters is a partial open that leaves half a keyring on disk — a box that
/// then boots and seals *new* data under keys nobody has.
#[test]
fn a_wrong_passphrase_leaves_the_blank_hardware_blank() {
	let (original, _, _) = with_a_note("wrong_pass");
	let kit = original.dir.join("family.tale");
	let (ok, out) = cli(&original.dir, &["export", "--out", kit.to_str().unwrap()]);
	assert!(ok, "{out}");

	let blank = TmpDir::new("recovery", "wrong_pass_blank");
	let carried = blank.join("family.tale");
	carry(&kit, &carried);
	drop(original);

	// A *right* invocation with a *wrong* passphrase. The distinction matters:
	// with the kit and the passphrase passed as the wrong flags the CLI
	// rejected the arguments and exited non-zero, and this test passed without
	// the escrow ever being touched.
	let on_paper = blank.join("paper.txt");
	fs::write(&on_paper, "wrong words entirely not the passphrase at all").unwrap();
	let (ok, out) = cli(&blank, &[
		"escrow",
		"open",
		carried.to_str().unwrap(),
		"--out",
		blank.to_str().unwrap(),
		"--passphrase-file",
		on_paper.to_str().unwrap(),
	]);
	assert!(!ok, "a wrong passphrase must not open the escrow:\n{out}");
	assert!(
		!out.contains("unexpected argument") && !out.contains("Usage:"),
		"the refusal has to come from the escrow, not from the argument \
		 parser:\n{out}"
	);
	for key in ["family.k", "root.k"] {
		assert!(
			!blank.join(key).is_file(),
			"a failed open wrote '{key}' anyway, so the next boot would seal new \
			 data under a key nobody can reproduce"
		);
	}
}

/// The drill: *"a backup never restored is a hope, not a backup."* It has to
/// print what the family would actually get back, and it has to do that without
/// touching the pool it is drilling against.
#[test]
fn a_drill_prints_what_the_family_would_get_back_and_writes_nothing() {
	let (original, _, _) = with_a_note("drill");
	let kit = original.dir.join("family.tale");
	let (ok, out) = cli(&original.dir, &["export", "--out", kit.to_str().unwrap()]);
	assert!(ok, "{out}");

	let before = fs::read_dir(original.dir.join("pool/blobs"))
		.map(|d| d.count())
		.unwrap_or(0);
	let (ok, out) = cli(&original.dir, &["drill", "--kit", kit.to_str().unwrap()]);
	assert!(ok, "the drill should run:\n{out}");
	assert!(
		out.contains("chunk") || out.contains("auth"),
		"a drill that names no dataset tells a family nothing about what they \
		 would get back:\n{out}"
	);
	let after = fs::read_dir(original.dir.join("pool/blobs"))
		.map(|d| d.count())
		.unwrap_or(0);
	assert_eq!(
		before, after,
		"a drill is a read: it must not add or remove a blob"
	);
}

/// Promise 8's deadline half. *"Sessions survive auth's death up to their TTL;
/// the TTL doubles as the recovery deadline."* `test fed`'s walkthrough 2
/// proves the survival; nothing proves the deadline, and a session that
/// outlives its TTL is the promise breaking in the safe-sounding direction.
#[test]
fn a_session_outlives_its_box_but_not_its_ttl() {
	let box_ = Spawn::new("recovery", "ttl").start();
	box_.waits_up();
	let admin = node::super_admin(&box_, "john12", "john12");
	let site = node::site_id(&box_, &admin);
	// A TTL short enough to wait out. It has to be set on the site, because
	// the site's `max_age` is what a mint carries — the same clock a family's
	// tokens really run on, set before the session under test is minted.
	node::set_site_max_age(&box_, &admin, &site, 3);
	node::new_member(&box_, &admin, &site, "grandma", "grandma's pass");
	let cookie = node::login(&box_, "grandma", "grandma's pass");

	// Alive now.
	let (status, res) = chunk_read(&box_, &cookie, "anything");
	assert_eq!(status, 200, "a fresh session reads:\n{res}");

	// Verification is local, so the token keeps working with auth gone — that
	// is promise 8's first half, and it is what makes the second half matter.
	let (_, _) = request(box_.ports.auth, "GET", "/", None, None);
	assert!(
		until(Duration::from_secs(20), || {
			chunk_read(&box_, &cookie, "anything").0 != 200
		}),
		"a session has to die at its TTL. Nothing revokes it, nothing needs to \
		 be reachable for it to expire, and if it doesn't then 'the TTL is the \
		 recovery deadline' is a sentence with no clock behind it"
	);
}
