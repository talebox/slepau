//! Resets a password by opening auth's spine directly.
//!
//! This is the admin's own help desk: whoever can run this already has the
//! box, its disk and its keys, so possession of the machine *is* the
//! credential. There is nothing to authenticate against here on purpose —
//! the alternative would be an admin who locked themselves out of the only
//! account that can unlock accounts.

use std::process::ExitCode;

use auth::{
	db::{DBAuth, spine},
	serve::conf,
};
use common::utils::LockRecover;

fn help() {
	println!(
		"\
	Resets a password straight in auth's spine, at '{}'.\n\
	\n\
	  reset_pass <user> <new-password>   anyone's — there is one list\n\
	  reset_pass --list                  who is in there\n\
	\n\
	Possession of the machine is the credential: this asks for no old\n\
	password and no token, because it is the door you walk through when\n\
	the browser one is shut. Stop the box first — it holds the spine\n\
	while it runs.\n\
	\n\
	Passwords go through the same argon2 hashing and the same rules the\n\
	HTTP endpoints use, and the reset lands as one durable commit.\n\
	",
		spine::path(conf()).display()
	);
}

/// The spine when it's the truth; the savefile on a box that hasn't
/// imported it yet — a fresh box, before the service's own first boot,
/// which does the same dance.
fn load() -> Result<DBAuth, String> {
	let conf = conf();
	let path = spine::path(conf);
	if path.is_file() {
		let opened = spine::Spine::open(&path).map_err(|err| {
			format!(
				"Couldn't open {} — stop the box first, it holds the spine while it \
				 runs.\n({err})",
				path.display()
			)
		})?;
		if opened.initialized() {
			return Ok(spine::load(opened));
		}
	}
	// Not imported yet: the savefile is still the truth.
	let db_path = conf.db_path.as_str();
	let data = std::fs::read_to_string(db_path)
		.map_err(|err| format!("Reading {db_path}: {err}"))?;
	serde_json::from_str(&data).map_err(|err| format!("Parsing {db_path}: {err}"))
}

/// The savefile write, for a box whose spine isn't the truth yet — through
/// the one atomic write `save_db` uses (`common::init::write_atomic_with`)
/// rather than a hand copy of it, and compact in every build now that
/// docs/ram.md's L3 retired the debug/release pretty split.
fn save(db: &DBAuth) -> Result<(), String> {
	let path = conf().db_path.as_str();
	common::init::write_atomic_with(std::path::Path::new(path), |out| {
		serde_json::to_writer(out, db).map_err(std::io::Error::other)
	})
	.map_err(|err| format!("Writing {path}: {err}"))
}

fn list(db: &DBAuth) {
	println!("People:");
	for user in db.users.values() {
		let user = user.rlock();
		println!("  {}{}", user.user, match user.role {
			auth::user::Role::Super => " (super)",
			auth::user::Role::Admin => " (admin)",
			auth::user::Role::Member => "",
		});
	}
}

fn run(args: Vec<String>) -> Result<String, String> {
	let mut db = load()?;

	if args.first().map(String::as_str) == Some("--list") {
		list(&db);
		return Ok(String::new());
	}

	let [user, pass] = args.as_slice() else {
		return Err("Expected a user and a password, see --help.".into());
	};

	// With the spine attached the reset (and its revocation) commits
	// durably right here; a box without a spine still needs the write below.
	db.reset(user, pass, None)
		.map_err(|err| format!("{err:?}"))?;
	if db.spine().is_none() {
		save(&db)?;
	}

	Ok(format!("Password of '{user}' reset."))
}

fn main() -> ExitCode {
	let args: Vec<String> = std::env::args().skip(1).collect();
	if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") {
		help();
		return ExitCode::SUCCESS;
	}

	match run(args) {
		Ok(msg) => {
			if !msg.is_empty() {
				println!("{msg}");
			}
			ExitCode::SUCCESS
		},
		Err(err) => {
			eprintln!("{err}");
			ExitCode::FAILURE
		},
	}
}
