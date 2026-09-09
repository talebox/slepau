//! `dacru status` — the one line, and the same truth as JSON.
//!
//! Two readers, one answer. A person at a terminal gets the sentence;
//! the app's honesty widget runs `dacru status --json` and gets the
//! sentence *and* the facts under it (`docs/dacru.md` §Shape — the app
//! may *read* dacru's status, "integration by observation, never
//! embedding"). Both come out of [`Status::of`], so the gear can never
//! show a different story than the terminal.
//!
//! There is deliberately no status *file*. A file a daemon keeps current
//! is a cache of a cache, and it lies exactly when it matters most: the
//! mount that died is the one whose file still says "mounted". That is
//! the `mountpoint` marker's own bug, and the reason the mount question
//! goes to the kernel ([`rules::mount_here`]) instead. A run that answers
//! is also its own proof that dacru is installed and can read its things.

use std::path::{Path, PathBuf};

use client::{
	cache::Cache,
	journal::Journal,
	secret::{FileToken, TokenStore},
};
use dacru::{
	node_url, rules,
	watch::{self, WatchStatus},
};
use serde::{Deserialize, Serialize};

use crate::{outbox, sync};

/// Where the session stands.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Session {
	/// Your node knows us — the mount is talking to it
	In,
	/// There's a token and your node stopped taking it anyway, or its day
	/// ran out. Edits keep queueing; nothing is lost
	Out,
	/// No token here at all: a fresh install, or `dacru logout`
	#[default]
	None,
}

/// Everything `status` read off the disk. The projection over it is pure,
/// so the line and the JSON are one function of these — no clock, no
/// token and no mount in the loop when it is tested.
#[derive(Default, Clone, Debug)]
pub struct Facts {
	pub now: u64,
	/// Is there a token file at all — one that won't parse is still one
	pub token: bool,
	/// Who it says you are
	pub user: Option<String>,
	/// When it stops being good, if it says
	pub expires: Option<u64>,
	/// The marker the mount leaves the moment your node stops knowing us
	pub marker: Option<u64>,
	/// This device's edits the owner hasn't taken yet
	pub waiting: usize,
	/// Notes this machine can serve with the wire down
	pub notes: usize,
	pub node: String,
	pub data: PathBuf,
	/// Where the mount stands right now — the kernel's answer, not a marker
	pub mounted_at: Option<PathBuf>,
	pub watching: Option<WatchStatus>,
}

/// What `dacru status --json` prints, and what the app's gear reads.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Status {
	pub session: Session,
	pub user: Option<String>,
	pub node: String,
	/// Unix seconds when your node stopped knowing us
	pub signed_out_since: Option<u64>,
	/// …and how long ago that is, so a reader needs no clock of its own
	pub signed_out_for: Option<u64>,
	/// Edits made here that the owner hasn't taken yet
	pub waiting: usize,
	pub notes: usize,
	/// Where your mount is, if one is up
	pub mounted_at: Option<String>,
	pub watching: Option<WatchStatus>,
	/// This machine's clock when the answer was made
	pub now: u64,
	/// The sentence the terminal prints — a widget shows this verbatim
	/// rather than writing its own
	pub line: String,
}

impl Status {
	/// The projection: what the disk said, turned into the fields and the
	/// sentence. Pure, and the only place either is decided.
	pub fn of(f: &Facts) -> Status {
		// Signed out is either your node saying no while the token looked
		// fine (the mount leaves the marker) or a token past its cliff.
		let since = f.marker.or_else(|| f.expires.filter(|exp| f.now >= *exp));
		let session = match (f.token, since) {
			(false, _) => Session::None,
			(true, Some(_)) => Session::Out,
			(true, None) => Session::In,
		};
		Status {
			session,
			user: f.user.clone().filter(|u| !u.is_empty()),
			node: f.node.clone(),
			signed_out_since: since,
			signed_out_for: since.map(|at| f.now.saturating_sub(at)),
			waiting: f.waiting,
			notes: f.notes,
			mounted_at: f.mounted_at.as_ref().map(|at| at.display().to_string()),
			watching: f.watching.clone(),
			now: f.now,
			line: line(f, session, since),
		}
	}

	/// What the terminal prints: the session, the mount, and the folders —
	/// one line each, and the folders only when there are any.
	pub fn lines(&self) -> Vec<String> {
		let mut out = vec![self.line.clone()];
		out.push(match &self.mounted_at {
			Some(at) => format!("Mounted at {at}."),
			None => {
				"Nothing mounted — `dacru mount ~/tale`, or `dacru daemon` to keep it up.".into()
			},
		});
		if let Some(w) = self.watching.as_ref().filter(|w| w.watching > 0) {
			// What stayed home is part of the truth, not a footnote — but
			// only when there is any
			let home = match w.left_home {
				0 => String::new(),
				n => format!(", {n} left home (too big)"),
			};
			out.push(format!(
				"Watching {} — last sync {}, {} files today{home}.",
				match w.watching {
					1 => "1 folder".to_string(),
					n => format!("{n} folders"),
				},
				watch::ago(self.now.saturating_sub(w.last_sync)),
				w.files_today
			));
		}
		out
	}
}

/// The honesty line — the one `docs/dacru.md` §Shape writes out.
fn line(f: &Facts, session: Session, since: Option<u64>) -> String {
	let who = || {
		f.user
			.as_deref()
			.filter(|u| !u.is_empty())
			.unwrap_or("<user>")
			.to_string()
	};
	match session {
		Session::None if f.waiting > 0 => format!(
			"Not signed in, {} — `dacru login <user>` to send it.",
			sync::waiting(f.waiting)
		),
		Session::None => "Not signed in — `dacru login <user>` first.".into(),
		Session::Out => format!(
			"Signed out since {}, {}. `dacru login {}` to reconnect.",
			watch::ago(f.now.saturating_sub(since.unwrap_or(f.now))),
			sync::waiting(f.waiting),
			who()
		),
		Session::In => {
			let name = f
				.user
				.as_deref()
				.filter(|u| !u.is_empty())
				.map(|u| format!(" as {u}"))
				.unwrap_or_default();
			let tail = match f.waiting {
				0 => String::new(),
				n => format!(" {}.", sync::waiting(n)),
			};
			format!(
				"Signed in to {}{name}. {} notes cached at {}.{tail}",
				f.node,
				f.notes,
				f.data.display()
			)
		},
	}
}

/// Reads the walls: the token, the marker, the journals, the cache, the
/// kernel's mount table and the watch's own record. Everything the mount
/// already keeps — nothing written for the sake of being read.
fn gather(data: &Path) -> Facts {
	let token = FileToken::new(data.join("token")).get();
	let claims = token.as_deref().and_then(client::secret::claims);
	let notes = Cache::open(data.join("cache.json"))
		.ok()
		.and_then(|c| {
			c.get(sync::IDS)
				.and_then(|v| serde_json::from_str::<Vec<String>>(v).ok())
		})
		.map(|v| v.len())
		.unwrap_or(0);
	// This device's own edits still waiting for the owner: the notes'
	// journal, the tree room's, the dock's photos, and the saves the mount
	// hadn't handed the wire half yet — read the way the mount reads them
	let waiting: usize = ["journal", "tree-journal", "dock-journal", outbox::DIR]
		.iter()
		.filter(|dir| data.join(dir).is_dir())
		.filter_map(|dir| Journal::open(data.join(dir)).ok())
		.map(|j| j.pending_count())
		.sum();
	Facts {
		now: std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.map(|d| d.as_secs())
			.unwrap_or(0),
		token: token.is_some(),
		user: claims.as_ref().map(|c| c.user.clone()),
		expires: claims.as_ref().map(|c| c.exp),
		marker: std::fs::read_to_string(data.join(sync::SIGNED_OUT))
			.ok()
			.and_then(|v| v.trim().parse::<u64>().ok()),
		waiting,
		notes,
		node: node_url(data, None),
		data: data.to_owned(),
		mounted_at: rules::mount_here(data),
		watching: watch::status_of(data),
	}
}

/// `dacru status` / `dacru status --json`.
pub fn run(data: &Path, json: bool) -> i32 {
	let status = Status::of(&gather(data));
	if !json {
		for line in status.lines() {
			println!("{line}");
		}
		return 0;
	}
	match serde_json::to_string_pretty(&status) {
		Ok(text) => {
			println!("{text}");
			0
		},
		Err(err) => {
			eprintln!("Couldn't write your status: {err}");
			1
		},
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const HOUR: u64 = 3_600;

	fn facts() -> Facts {
		Facts {
			now: 1_000 * HOUR,
			token: true,
			user: Some("anna".into()),
			expires: Some(1_010 * HOUR),
			node: "https://tale.example".into(),
			data: PathBuf::from("/home/anna/.local/share/dacru"),
			..Facts::default()
		}
	}

	/// The line `docs/dacru.md` §Shape promises, word for word in shape:
	/// how long, how much is waiting, and the one thing to type.
	#[test]
	fn signed_out_says_how_long_how_much_and_what_to_type() {
		let s = Status::of(&Facts {
			marker: Some(998 * HOUR),
			waiting: 4,
			..facts()
		});
		assert_eq!(s.session, Session::Out);
		assert_eq!(
			s.line,
			"Signed out since 2h ago, 4 edits waiting. `dacru login anna` to reconnect."
		);
		assert_eq!(s.signed_out_since, Some(998 * HOUR));
		assert_eq!(s.signed_out_for, Some(2 * HOUR), "a reader needs no clock");
		assert_eq!(s.waiting, 4);
	}

	/// A token past its day is signed out even though nothing wrote a
	/// marker — the mount may never have been up to write one.
	#[test]
	fn a_token_past_its_day_is_signed_out_with_no_marker() {
		let s = Status::of(&Facts {
			expires: Some(999 * HOUR),
			waiting: 1,
			..facts()
		});
		assert_eq!(s.session, Session::Out);
		assert_eq!(
			s.line,
			"Signed out since 1h ago, 1 edit waiting. `dacru login anna` to reconnect."
		);
	}

	/// `dacru logout` keeps the journal, so the count has to survive the
	/// token — and the line has to say what it's for.
	#[test]
	fn no_token_still_counts_what_is_waiting() {
		let s = Status::of(&Facts {
			token: false,
			user: None,
			expires: None,
			waiting: 3,
			..facts()
		});
		assert_eq!(s.session, Session::None);
		assert_eq!(
			s.line,
			"Not signed in, 3 edits waiting — `dacru login <user>` to send it."
		);
		let quiet = Status::of(&Facts {
			token: false,
			user: None,
			expires: None,
			..facts()
		});
		assert_eq!(quiet.line, "Not signed in — `dacru login <user>` first.");
	}

	#[test]
	fn signed_in_names_the_node_the_person_and_what_is_cached() {
		let s = Status::of(&Facts {
			notes: 812,
			..facts()
		});
		assert_eq!(s.session, Session::In);
		assert_eq!(s.signed_out_since, None);
		assert_eq!(
			s.line,
			"Signed in to https://tale.example as anna. 812 notes cached at \
			 /home/anna/.local/share/dacru."
		);
	}

	/// The mount was the one thing `status` never said. It says it now,
	/// both ways — and when there is none, it says how to get one.
	#[test]
	fn the_mount_is_in_the_lines_and_in_the_json() {
		let up = Status::of(&Facts {
			mounted_at: Some(PathBuf::from("/home/anna/tale")),
			..facts()
		});
		assert_eq!(up.mounted_at.as_deref(), Some("/home/anna/tale"));
		assert!(
			up.lines()
				.contains(&"Mounted at /home/anna/tale.".to_string()),
			"{:?}",
			up.lines()
		);

		let down = Status::of(&facts());
		assert_eq!(down.mounted_at, None);
		assert!(
			down.lines()[1].starts_with("Nothing mounted"),
			"{:?}",
			down.lines()
		);
	}

	#[test]
	fn watched_folders_are_a_line_of_their_own_and_only_when_there_are_any() {
		let none = Status::of(&facts());
		assert_eq!(none.lines().len(), 2, "{:?}", none.lines());
		let watching = WatchStatus {
			watching: 2,
			last_sync: 1_000 * HOUR - 300,
			day: "2026-09-07".into(),
			files_today: 31,
			left_home: 0,
		};
		let s = Status::of(&Facts {
			watching: Some(watching.clone()),
			..facts()
		});
		assert_eq!(
			s.lines()[2],
			"Watching 2 folders — last sync 5m ago, 31 files today."
		);
		// What stayed home is on the line — the status must not say "just
		// synced" while a folder is stuck
		let s = Status::of(&Facts {
			watching: Some(WatchStatus {
				left_home: 3,
				..watching
			}),
			..facts()
		});
		assert_eq!(
			s.lines()[2],
			"Watching 2 folders — last sync 5m ago, 31 files today, 3 left home (too big)."
		);
	}

	/// The shape the gear reads. Field names are an interface: an app that
	/// reads `session`, `waiting`, `mounted_at` and `line` must keep
	/// working, and the whole thing must come back the way it went out.
	#[test]
	fn the_json_is_a_shape_a_reader_can_rely_on() {
		let s = Status::of(&Facts {
			marker: Some(998 * HOUR),
			waiting: 4,
			notes: 812,
			mounted_at: Some(PathBuf::from("/home/anna/tale")),
			..facts()
		});
		let text = serde_json::to_string(&s).unwrap();
		let json: serde_json::Value = serde_json::from_str(&text).unwrap();
		assert_eq!(json["session"], "out", "in / out / none, lowercase");
		assert_eq!(json["user"], "anna");
		assert_eq!(json["node"], "https://tale.example");
		assert_eq!(json["waiting"], 4);
		assert_eq!(json["notes"], 812);
		assert_eq!(json["signed_out_for"], 2 * HOUR);
		assert_eq!(json["mounted_at"], "/home/anna/tale");
		assert_eq!(json["line"], s.line, "the widget shows this verbatim");
		assert_eq!(
			serde_json::from_str::<Status>(&text).unwrap(),
			s,
			"what goes out comes back"
		);
		// Signed in, the two absences are explicit nulls, not missing keys
		let good = serde_json::to_value(Status::of(&facts())).unwrap();
		assert!(good["signed_out_since"].is_null());
		assert!(good["mounted_at"].is_null());
		assert_eq!(good["session"], "in");
	}
}
