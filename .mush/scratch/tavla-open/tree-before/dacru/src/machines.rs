//! `dacru machines` — this box's machine registry (`docs/dacru.md`): the
//! list of *your* machines and the relabel.
//!
//! Deliberately small. The registry is kurji's (`hosts/<device id>` plus
//! the label on the machine root), the list is asker-scoped there, and
//! **a rename is a relabel**: nothing moves, no entry is rewritten. The
//! adoption road is not a verb of its own — it is the owner's explicit
//! `dacru ingest --adopt <name>`, because claiming a tree is an ingest.
//!
//! The wire is the client core's ([`client::machines`]); this file is the
//! one-shot verb over it, sharing `session::signed_in` with the history
//! verbs so a session renewed here is renewed the same way.

use std::path::Path;

use client::{conn::Config, machines as wire};

use crate::{clock, fmt, session};

/// What `dacru machines` was asked to do, beyond listing.
pub enum Cmd {
	/// `rename <name> <to>` — relabel one of your machines.
	Rename { name: String, to: String },
}

/// `dacru machines [--json] [rename <name> <to>]`
pub fn run(data: &Path, json: bool, cmd: Option<Cmd>) -> i32 {
	session::block_on(async move {
		let (cfg, token) = match session::renewed(data).await {
			Ok(v) => v,
			Err(code) => return code,
		};
		match cmd {
			Some(Cmd::Rename { name, to }) => rename(&cfg, &token, &name, &to).await,
			None => list(&cfg, &token, json).await,
		}
	})
}

async fn list(cfg: &Config, token: &str, json: bool) -> i32 {
	let rows = match wire::list(cfg, token).await {
		Ok(rows) => rows,
		Err(why) => {
			eprintln!("Couldn't ask your node: {why}");
			return 1;
		},
	};
	if json {
		match serde_json::to_string_pretty(&rows) {
			Ok(text) => println!("{text}"),
			Err(_) => return 1,
		}
		return 0;
	}
	if rows.is_empty() {
		println!("No machines yet — `dacru ingest <dir>` files the first one.");
		return 0;
	}
	let now = clock::now_secs();
	for m in &rows {
		println!("{}", line(m, now));
	}
	println!(
		"`dacru machines rename <name> <to>` relabels one; \
		 `dacru ingest --adopt <name>` claims a tree for this install."
	);
	0
}

async fn rename(cfg: &Config, token: &str, name: &str, to: &str) -> i32 {
	match wire::rename(cfg, token, name, to).await {
		Ok(m) => {
			println!("`{}` is now `{}` — the tree didn't move.", m.id, m.name);
			0
		},
		Err(why) => {
			eprintln!("{why}");
			1
		},
	}
}

/// One machine's line: the nice name first (a person reads names), the id
/// the tree is keyed by, and when this box last heard from it.
fn line(m: &wire::Machine, now: u64) -> String {
	let seen = if m.seen == 0 {
		"never heard from".to_string()
	} else {
		format!("last seen {}", fmt::ago(now.saturating_sub(m.seen)))
	};
	format!("{:<20} {:<14} {seen}", m.name, m.id)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_line_names_the_machine_and_when_it_was_last_heard_from() {
		let m = wire::Machine {
			id: "babab_dabab".into(),
			name: "laptop".into(),
			seen: 0,
		};
		assert_eq!(
			line(&m, 1_000).split_whitespace().collect::<Vec<_>>(),
			["laptop", "babab_dabab", "never", "heard", "from"],
			"the name, the id, and the honest never"
		);
		let m = wire::Machine { seen: 400, ..m };
		assert!(
			line(&m, 1_000).split_whitespace().collect::<Vec<_>>()
				== ["laptop", "babab_dabab", "last", "seen", "10m", "ago"],
			"{}",
			line(&m, 1_000)
		);
	}
}
