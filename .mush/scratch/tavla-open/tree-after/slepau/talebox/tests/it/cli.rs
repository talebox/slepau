//! The exit hatch, through the node binary.
//!
//! `docs/talebox_recovery.md`'s exit hatch is typed as `talebox
//! export …`, `talebox verify …` — not `pool export …`. That is a promise
//! about *this* binary, so it is checked against this binary: the
//! subcommands are `pool::cli::Cmd` flattened, and a round trip through
//! them is one process invocation each, exactly as a human would type it.

use std::{
	fs,
	path::Path,
	process::{Command, Output},
};

use crate::tmp::TmpDir;

/// The harness's env-cleared runner (docs/dedup_2026-08-30.md 1.5): the
/// old copy here kept only the pool's keyring out of the repo's real
/// `keys/`, and was one inherited env var away from signing with the rest.
fn talebox(dir: &Path, args: &[&str]) -> Output { crate::node::cli(dir, args) }

fn stdout(out: &Output) -> String { String::from_utf8_lossy(&out.stdout).into_owned() }

fn tmp(name: &str) -> TmpDir { TmpDir::new("cli", name) }

#[test]
fn help_lists_the_exit_hatch() {
	let dir = tmp("help");
	let out = talebox(&dir, &["--help"]);
	assert!(out.status.success(), "--help exits 0");
	let text = stdout(&out);

	// Workstream D's four, plus the three `pool::cli::Cmd` also carries,
	// plus the spine's inspection door (docs/persistence.md, "The CLI door")
	for cmd in [
		"export", "verify", "import", "drill", "seal", "escrow", "release", "serve", "spine",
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
	assert!(
		text.contains("<KIT>"),
		"`talebox drill <kit>` — the kit is positional, like `escrow open` and \
		 `import`:\n{text}"
	);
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

	// The cheap one, and the one that matters: offline, no keys at all — a
	// cleared environment and an empty home, so nothing about this box can be
	// what makes the kit verify. (The four `K_*` removals that used to be
	// here were the same claim made one name at a time.)
	let out = Command::new(env!("CARGO_BIN_EXE_talebox"))
		.args(["verify", kit.to_str().unwrap()])
		.env_clear()
		.env("PATH", std::env::var("PATH").unwrap_or_default())
		.env("TALEBOX_DATA", dir.join("no_keys"))
		.output()
		.expect("talebox to run");
	assert!(
		out.status.success(),
		"verify needs no keys: {}",
		String::from_utf8_lossy(&out.stderr)
	);
}

/// **There is no nginx config to hand over, and that is the feature.**
///
/// `print-nginx` existed because the box was unreachable without nginx;
/// the front door (`src/web.rs`) made it a routing table nobody installs.
/// A deployment that wants nginx in front proxies everything to
/// `TALEBOX_WEB_SOCKET` — one line, no generated block to go stale.
#[test]
fn print_nginx_is_gone_because_the_door_is_built_in() {
	let out = Command::new(env!("CARGO_BIN_EXE_talebox"))
		.arg("print-nginx")
		.output()
		.expect("talebox to run");
	assert!(
		!out.status.success(),
		"print-nginx should no longer be a subcommand"
	);
}

#[test]
fn spine_help_lists_the_six_verbs() {
	let dir = tmp("spine_help");
	let text = stdout(&talebox(&dir, &["spine", "--help"]));
	for verb in ["ls", "cat", "oplog", "export", "verify", "compact"] {
		assert!(
			text.contains(verb),
			"`talebox spine --help` should list {verb}:\n{text}"
		);
	}
}

/// The six verbs against a real auth spine, exactly where a stopped box
/// keeps it: `TALEBOX_DATA` is the scratch dir, so the spine is
/// `<scratch>/auth.spine.redb` and every other path the verbs resolve comes
/// off the same one name.
#[test]
fn spine_reads_verifies_and_compacts_a_stopped_auth_box() {
	let dir = tmp("spine");
	let spine_path = dir.join("auth.spine.redb");
	{
		// A box's worth of auth truth, built the way first boot builds it
		let mut db = auth::db::DBAuth::default();
		auth::db::spine::adopt(&mut db, auth::db::spine::Spine::open(&spine_path).unwrap());
		db.new_user("john12", "john12", auth::user::Role::Super)
			.unwrap();
	} // dropped: redb frees the lock for the CLI

	// ls: tables + row counts
	let out = talebox(&dir, &["spine", "auth", "ls"]);
	assert!(
		out.status.success(),
		"ls: {}",
		String::from_utf8_lossy(&out.stderr)
	);
	let text = stdout(&out);
	assert!(text.contains("users\t1"), "{text}");
	assert!(
		text.contains("oplog\t1"),
		"new_user journaled one op:\n{text}"
	);

	// cat: one record by the id a human knows; a miss exits nonzero, like grep
	let out = talebox(&dir, &["spine", "auth", "cat", "john12"]);
	assert!(out.status.success());
	assert!(stdout(&out).contains("john12"));
	assert!(
		!talebox(&dir, &["spine", "auth", "cat", "nobody"])
			.status
			.success()
	);

	// oplog: one JSON line per entry
	let out = talebox(&dir, &["spine", "auth", "oplog"]);
	assert!(out.status.success());
	let text = stdout(&out);
	let lines: Vec<&str> = text.lines().collect();
	assert_eq!(lines.len(), 1, "{text}");
	let entry: serde_json::Value = serde_json::from_str(lines[0]).expect("a JSON line");
	assert_eq!(entry["seq"], 1);

	// export: the break-glass dump, with its eyes-open warning on stderr
	let dump = dir.join("auth.json");
	let out = talebox(&dir, &["spine", "auth", "export", dump.to_str().unwrap()]);
	assert!(out.status.success());
	assert!(
		String::from_utf8_lossy(&out.stderr).contains("in the clear"),
		"a plaintext dump warns before it lands"
	);
	let data: serde_json::Value =
		serde_json::from_str(&fs::read_to_string(&dump).unwrap()).unwrap();
	assert_eq!(data["users"].as_array().unwrap().len(), 1);

	// verify: agree when the head is exactly this state. Sealed through the
	// real spine-seal lane, because that envelope is the only head shape
	// this build reads — a pre-`family.md` plain-Data head (what a hand-fed
	// `snapshot` used to make) is refused by name (C0.4).
	let envelope = {
		let spine = auth::db::spine::Spine::open(&spine_path).unwrap();
		let mut sealer = common::spine::seal::Sealer::new(std::sync::Arc::new(spine));
		sealer
			.checkpoint(common::utils::get_secs())
			.expect("a checkpoint");
		sealer
			.envelope(common::utils::get_secs())
			.expect("an envelope")
	};
	let pool =
		pool::Pool::open_at(dir.join("pool"), &dir.join("family.k"), &dir.join("node.k"))
			.unwrap();
	pool
		.snapshot("auth", &envelope, &pool::Budget::default())
		.unwrap();
	drop(pool);
	let out = talebox(&dir, &["spine", "auth", "verify"]);
	assert!(
		out.status.success(),
		"verify agrees: {}{}",
		stdout(&out),
		String::from_utf8_lossy(&out.stderr)
	);
	assert!(stdout(&out).contains("Everything agrees."));

	// …and a nonzero exit once the spine moves past the head
	{
		let mut db =
			auth::db::spine::load(auth::db::spine::Spine::open(&spine_path).unwrap());
		db.new_user("grandma", "grandma's pass", auth::user::Role::Member)
			.unwrap();
	}
	let out = talebox(&dir, &["spine", "auth", "verify"]);
	assert!(
		!out.status.success(),
		"a spine ahead of the head is a mismatch:\n{}",
		stdout(&out)
	);
	assert!(stdout(&out).contains("DIFFER"), "{}", stdout(&out));

	// compact: before/after sizes, exit 0 either way
	let out = talebox(&dir, &["spine", "auth", "compact"]);
	assert!(
		out.status.success(),
		"compact: {}",
		String::from_utf8_lossy(&out.stderr)
	);

	// …and the one friendly line while something holds the file
	let held = auth::db::spine::Spine::open(&spine_path).unwrap();
	let out = talebox(&dir, &["spine", "auth", "ls"]);
	assert!(!out.status.success());
	assert!(
		String::from_utf8_lossy(&out.stderr).contains("stop it first"),
		"{}",
		String::from_utf8_lossy(&out.stderr)
	);
	drop(held);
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

/// **The stopped box's transcripts have a door** (`docs/tavla.md` §2;
/// `slepau/talebox/src/spine.rs::tavla_arm`): a transcript is the markdown
/// under `conversations/**`, not a redb row, so the `tavla` arm reads the
/// files and answers on a down box. It is also the one surface a file this box
/// **cannot read** is named on — with the reason — instead of being skipped in
/// silence: `ls` exits nonzero and counts it, `cat` refuses it by name, and an
/// `export` leaves it out loud rather than dropping it.
#[test]
fn spine_tavla_lists_exports_and_names_what_the_reader_refuses() {
	let dir = tmp("spine_tavla");
	let conversations = dir.join("tavla").join("conversations").join("rubend");
	fs::create_dir_all(&conversations).unwrap();

	// The one an audit found in the field: a person's line that carries a node
	// key and no speaker (`conversation::markdown::parse_message_line`).
	let broken = conversations.join("ginad_mijij.md");
	fs::write(
		&broken,
		"# Conversation ginad_mijij\n\ncreated: 1788876780\nupdated: 1788876787\n\
		 turns: 1\nbranches: 1\nseq: 2\n\n## Main\n\
		 user      [1788876787 babab]: Hi\n\
		 assistant [1788876788 babac]: Hello.\n",
	)
	.unwrap();

	// And one the reader takes, so the door is proven both ways.
	let sound = conversations.join("babab_babab.md");
	let markdown = "# Conversation babab_babab\n\ncreated: 1\nupdated: 2\nturns: 1\n\
		branches: 1\nseq: 2\n\n## Main\n\
		user      [1 babab anna]: Hello\n\
		assistant [2 babac]: Hi there.\n";
	fs::write(&sound, markdown).unwrap();

	// ls: every file, the refused one named with its reason, a count, exit 1.
	let out = talebox(&dir, &["spine", "tavla", "ls"]);
	let text = stdout(&out);
	assert!(
		!out.status.success(),
		"a file this box cannot read is a failure, not a listing: {text}"
	);
	assert!(
		text.contains("rubend\tbabab_babab") && text.contains("\tok"),
		"the readable transcript is listed:\n{text}"
	);
	assert!(
		text.contains("rubend\tginad_mijij") && text.contains("UNREADABLE:"),
		"the unreadable one is named, not skipped:\n{text}"
	);
	assert!(
		text.contains("line 10") && text.contains("is not a line this build reads"),
		"and it says why — the line:\n{text}"
	);
	assert!(
		text.contains("2 conversation file(s), 1 this box cannot read."),
		"the count is the inventory's:\n{text}"
	);

	// cat: the file's own bytes when the reader takes it; refused by name when
	// it will not.
	let out = talebox(&dir, &["spine", "tavla", "cat", "babab_babab"]);
	assert!(out.status.success());
	assert_eq!(
		stdout(&out),
		markdown,
		"cat hands back the transcript itself"
	);
	let out = talebox(&dir, &["spine", "tavla", "cat", "ginad_mijij"]);
	assert!(
		!out.status.success(),
		"a file nothing reads is not exported"
	);
	assert!(
		String::from_utf8_lossy(&out.stderr).contains("cannot read it"),
		"{}",
		String::from_utf8_lossy(&out.stderr)
	);

	// export: the readable transcript in the dump, the refused one on stderr.
	let dump = dir.join("chats.json");
	let out = talebox(&dir, &["spine", "tavla", "export", dump.to_str().unwrap()]);
	assert!(
		!out.status.success(),
		"one file was left out, and it says so"
	);
	assert!(
		String::from_utf8_lossy(&out.stderr).contains("ginad_mijij"),
		"{}",
		String::from_utf8_lossy(&out.stderr)
	);
	let data: serde_json::Value =
		serde_json::from_str(&fs::read_to_string(&dump).unwrap()).unwrap();
	assert_eq!(data["rubend/babab_babab"], markdown);
	assert!(data.get("rubend/ginad_mijij").is_none());

	// The redb services' verbs have nothing to say about transcripts.
	let out = talebox(&dir, &["spine", "tavla", "oplog"]);
	assert!(!out.status.success());
	assert!(
		String::from_utf8_lossy(&out.stderr).contains("markdown files"),
		"{}",
		String::from_utf8_lossy(&out.stderr)
	);

	// A root that is there and will not list is the same hole one level up:
	// the arm says so rather than answering a quiet zero.
	let blocked = tmp("spine_tavla_blocked");
	fs::create_dir_all(blocked.join("tavla")).unwrap();
	fs::write(blocked.join("tavla").join("conversations"), "not a folder").unwrap();
	let out = talebox(&blocked, &["spine", "tavla", "ls"]);
	assert!(
		!out.status.success(),
		"an unlistable root is not an empty box"
	);
	assert!(
		String::from_utf8_lossy(&out.stderr).contains("Couldn't read"),
		"{}",
		String::from_utf8_lossy(&out.stderr)
	);
}
