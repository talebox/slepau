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

/// auth's spine when it holds a world. A box whose first boot never ran has
/// no world to open — nobody to list and nobody to reset — and says so
/// rather than inventing an empty one.
fn load() -> Result<DBAuth, String> {
	let path = spine::path(conf());
	if !common::spine::initialized_at(&path) {
		return Err(format!(
			"auth's spine at {} has no world yet — nothing to reset. Run `talebox` \
			 once to set the box up.",
			path.display()
		));
	}
	let opened = spine::Spine::open(&path).map_err(|err| {
		format!(
			"Couldn't open {} — stop the box first, it holds the spine while it \
			 runs.\n({err})",
			path.display()
		)
	})?;
	Ok(spine::load(opened))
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

	// The spine is the truth, so the reset (and its revocation) commits
	// durably right here.
	db.reset(user, pass, None)
		.map_err(|err| format!("{err:?}"))?;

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
