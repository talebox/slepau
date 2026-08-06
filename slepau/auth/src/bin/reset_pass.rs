//! Resets a password by opening auth's DB file directly.
//!
//! This is the admin's own help desk: whoever can run this already has the
//! box, its disk and its keys, so possession of the machine *is* the
//! credential. There is nothing to authenticate against here on purpose —
//! the alternative would be an admin who locked themselves out of the only
//! account that can unlock accounts.

use std::process::ExitCode;

use auth::{db::DBAuth, serve::conf};

/// auth's own `AUTH_DB_PATH`, else the shared `DB_PATH` — the same
/// resolution the service uses, so this always opens the file auth wrote.
fn db_path() -> &'static str { conf().db_path.as_str() }

fn help() {
	println!(
		"\
	Resets a password straight in auth's DB, at DB_PATH:'{}'.\n\
	\n\
	  reset_pass <user> <new-password>            an admin's own password\n\
	  reset_pass --site <site-id> <user> <pass>   a member of that site\n\
	  reset_pass --list                           who is in there\n\
	\n\
	Possession of the machine is the credential: this asks for no old\n\
	password and no token, because it is the door you walk through when\n\
	the browser one is shut. Stop auth first, it writes the same file on\n\
	shutdown and would overwrite this.\n\
	\n\
	Passwords go through the same argon2 hashing and the same rules the\n\
	HTTP endpoints use, and the DB is written tmp-then-rename.\n\
	",
		db_path()
	);
}

fn load() -> Result<DBAuth, String> {
	let path = db_path();
	let data =
		std::fs::read_to_string(path).map_err(|err| format!("Reading {path}: {err}"))?;
	serde_json::from_str(&data).map_err(|err| format!("Parsing {path}: {err}"))
}

/// Same tmp-then-rename `common::init::save_db` does, so an interrupted
/// write can't leave a truncated DB behind.
fn save(db: &DBAuth) -> Result<(), String> {
	let path = db_path();

	#[cfg(debug_assertions)]
	let data = serde_json::to_string_pretty(db).unwrap();

	#[cfg(not(debug_assertions))]
	let data = serde_json::to_string(db).unwrap();

	let tmp = format!("{path}.tmp");
	std::fs::write(&tmp, &data)
		.and_then(|()| std::fs::rename(&tmp, path))
		.map_err(|err| format!("Writing {path}: {err}"))
}

fn list(db: &DBAuth) {
	println!("Admins:");
	for admin in db.admins.values() {
		let admin = admin.read().unwrap();
		println!(
			"  {}{}",
			admin.user.user,
			if admin._super { " (super)" } else { "" }
		);
	}
	for site in db.sites.values() {
		let site = site.read().unwrap();
		println!("Site {} '{}':", site.id, site.name);
		for user in site.users.keys() {
			println!("  {user}");
		}
	}
}

fn run(args: Vec<String>) -> Result<String, String> {
	let mut db = load()?;

	if args.first().map(String::as_str) == Some("--list") {
		list(&db);
		return Ok(String::new());
	}

	let (site, rest) = match args.split_first() {
		Some((flag, rest)) if flag == "--site" => {
			let (site, rest) = rest.split_first().ok_or("--site needs a site id.")?;
			(
				Some(
					site
						.parse()
						.map_err(|_| format!("'{site}' isn't a proquint site id, try --list."))?,
				),
				rest,
			)
		},
		_ => (None, args.as_slice()),
	};

	let [user, pass] = rest else {
		return Err("Expected a user and a password, see --help.".into());
	};

	db.reset(user, pass, None, site)
		.map_err(|err| format!("{err:?}"))?;
	save(&db)?;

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
