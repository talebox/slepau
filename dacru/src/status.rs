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
//!
//! The one number that *is* read off a sidecar is `notes` — how much of
//! your tale this machine could serve with the wire down ([`note_count`]).
//! It is a summary of the cache, which is itself a cache: nothing in it
//! can be a lie about the session, the mount or what's waiting, and when
//! it isn't there the cache gets counted the slow way. Everything an
//! honesty widget shows red still comes from the walls.

use std::{
	collections::{HashMap, HashSet},
	fs,
	io::{BufRead, BufReader},
	path::{Path, PathBuf},
};

use client::{
	cache::Cache,
	secret::{FileToken, TokenStore},
};
use serde::{Deserialize, Serialize};

use crate::{
	atomic, clock, fmt, node_url, paths, rules, sync,
	watch::{self, WatchStatus},
	world::Action,
};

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
				fmt::ago(self.now.saturating_sub(w.last_sync)),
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
			fmt::ago(f.now.saturating_sub(since.unwrap_or(f.now))),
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
	let token = FileToken::new(paths::token(data)).get();
	let claims = token.as_deref().and_then(client::secret::claims);
	Facts {
		now: clock::now_secs(),
		token: token.is_some(),
		user: claims.as_ref().map(|c| c.user.clone()),
		expires: claims.as_ref().map(|c| c.exp),
		marker: fs::read_to_string(paths::signed_out(data))
			.ok()
			.and_then(|v| v.trim().parse::<u64>().ok()),
		waiting: waiting_in(data),
		notes: notes_in(data),
		node: node_url(data, None),
		data: data.to_owned(),
		mounted_at: rules::mount_here(data),
		watching: watch::status_of(data),
	}
}

/// Where the notes count lives: beside the cache it counts, named after it
/// so the two can't drift apart on disk.
fn notes_at(data: &Path) -> PathBuf { paths::cache(data).with_extension("count") }

/// The syncer, saying how many notes the cache now holds (P12).
///
/// `status --json` is polled — by the app's honesty widget, by whatever a
/// person wires up — and counting the ids meant parsing the whole cache:
/// every note's view *and* its text, to answer a number. So the one place
/// the list's length changes writes it down. A few notes out of date after
/// a hard kill costs a slightly wrong count in a sentence; the numbers a
/// reader acts on are read off the walls in [`gather`].
pub fn note_count(data: &Path, notes: usize) {
	if let Err(err) = atomic::write(&notes_at(data), notes.to_string().as_bytes()) {
		log::debug!("Couldn't write the notes count ({err}); status will count them.");
	}
}

/// How many notes this machine could serve with the wire down.
///
/// The sidecar when it's there, the whole cache when it isn't — a mount
/// from before this file existed, or one that has never finished a sync,
/// must not read as an empty machine.
fn notes_in(data: &Path) -> usize {
	let counted = fs::read_to_string(notes_at(data))
		.ok()
		.and_then(|v| v.trim().parse::<usize>().ok());
	if let Some(notes) = counted {
		return notes;
	}
	Cache::open(paths::cache(data))
		.ok()
		.and_then(|c| {
			c.get(sync::IDS)
				.and_then(|v| serde_json::from_str::<Vec<String>>(v).ok())
		})
		.map(|v| v.len())
		.unwrap_or(0)
}

/// What this device still owes the owner, counted **once per thing
/// waiting** — the notes' journal, the tree room's, the dock's photos, and
/// the saves the mount hadn't handed the wire half yet.
///
/// One save really is in two queues for a moment: the outbox holds its line
/// until the syncer has carried it out, and the core's journal holds the
/// write from the moment it took it (that overlap is the point — the ack
/// never outruns the disk). Summing the four counts said "2 edits waiting"
/// for one edit, which is a reader's artifact of a shape that is right, so
/// the fix is the reader's: nothing in `outbox.rs` can see the other queue.
/// Naming each waiting thing once answers it, and reads better besides.
fn waiting_in(data: &Path) -> usize {
	let outbox = paths::outbox(data);
	let mut waiting: HashSet<String> = HashSet::new();
	for (_, at) in paths::journal_dirs(data) {
		// An outbox line is a wrapper minted per save; what waits is the
		// action inside it, under the very resource the core's journal
		// queues it as
		let wraps_actions = at == outbox;
		for (resource, value) in queued_in(&at, wraps_actions) {
			waiting.insert(match wraps_actions {
				true => action_target(&value).unwrap_or(resource),
				false => resource,
			});
		}
	}
	waiting.len()
}

/// What an outbox line is about: `chunks/<id>/value` for a save,
/// `chunks/<id>` for the one true delete.
fn action_target(value: &str) -> Option<String> {
	match serde_json::from_str::<Action>(value).ok()? {
		Action::Write { resource, .. } => Some(resource),
		Action::Delete { id } => Some(format!("chunks/{id}")),
	}
}

/// Every op still queued in a journal directory, as `(resource, value)` —
/// read **shallowly**, and **without touching a byte of it**.
///
/// Two reasons this isn't `Journal::open` (P12):
///
/// - *opening a journal is a write.* It makes the directory, and it may
///   compact the log — rename a fresh file over one the mount is holding
///   open and appending to, whose fd would then be writing to an inode
///   nothing will ever read again. The writer's own compaction policy
///   makes that hard to reach in practice (it leaves the file in a state
///   its own rule declines to compact), but "a reader rewrites a writer's
///   file" is a shape to not have, not a race to keep reasoning about.
/// - *it is a poll.* Building every queued `Entry` — signatures, note text
///   and all — four times over to answer one number is the cost P12 names.
///
/// So this reads the lines the way the journal writes them — one JSON
/// record each — and only counts ops: a `Put` queues one, an `Ack` or a
/// `Durable` takes it out again (a durable-acked write left the queue for
/// the tail; it isn't waiting for anybody). `values` is the caller's choice
/// because the notes journal's values are the notes themselves, and nobody
/// counting them needs the text.
///
/// That format is `client::journal`'s, which is where this belongs the day
/// it grows a read-only `pending_in(dir)`. Until then
/// `the_shallow_count_is_the_journals_own` pins the two together.
fn queued_in(at: &Path, values: bool) -> Vec<(String, String)> {
	let Ok(dir) = fs::read_dir(at) else {
		return Vec::new();
	};
	let mut queued: HashMap<String, (String, String)> = HashMap::new();
	for entry in dir.flatten() {
		let name = entry.file_name();
		let Some(name) = name.to_str() else { continue };
		// This device's own queue is the dot-file; anything else in here is a
		// log the journal carries *for* somebody else, and those are not our
		// promises (`Journal::pending_count` counts the same one).
		if !name.starts_with('.') || !name.ends_with(".journal") {
			continue;
		}
		let Ok(file) = fs::File::open(entry.path()) else {
			continue;
		};
		for line in BufReader::new(file).lines().map_while(Result::ok) {
			let Ok(record) = serde_json::from_str::<serde_json::Value>(&line) else {
				continue;
			};
			let Some((kind, body)) = record.as_object().and_then(|o| o.iter().next()) else {
				continue;
			};
			let op = body.get("op").and_then(|v| v.as_str()).unwrap_or_default();
			match kind.as_str() {
				"Put" => {
					let text = |key| {
						body
							.get(key)
							.and_then(|v| v.as_str())
							.unwrap_or_default()
							.to_owned()
					};
					queued.insert(
						op.to_owned(),
						(text("resource"), match values {
							true => text("value"),
							false => String::new(),
						}),
					);
				},
				// Acked for good, or acked and waiting to be sealed — either
				// way the owner has spoken and it isn't queued anymore
				"Ack" | "Durable" => {
					queued.remove(op);
				},
				_ => {},
			}
		}
	}
	queued.into_values().collect()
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
	use client::journal::{Journal, Outcome};
	use common::test_env::TmpDir;

	use super::*;

	const HOUR: u64 = 3_600;

	/// A save, the way the mount's outbox wraps one.
	fn queued_save(id: &str) -> String {
		serde_json::to_string(&Action::Write {
			resource: format!("chunks/{id}/value"),
			value: "# Hi\n".into(),
			base: None,
		})
		.unwrap()
	}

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

	// ── what the disk said (P12) ─────────────────────────────────────────

	/// The shallow reader answers what the journal itself would: the same
	/// ops, the same resources, and nothing that belongs to somebody else.
	/// This is the pin that lets `status` read a journal without opening one
	/// — the day `client::journal` grows a read-only count, this test is how
	/// you know the two agree before deleting ours.
	#[test]
	fn the_shallow_count_is_the_journals_own() {
		let t = TmpDir::new("dacru_status", "shallow");
		let at = paths::journal(t.path());
		let mut journal = Journal::open(&at).unwrap();
		let a = journal.push("chunks/babab/value", "# one\n", None).unwrap();
		let b = journal.push("chunks/dabab/value", "# two\n", None).unwrap();
		let c = journal
			.push("chunks/fabab/value", "# three\n", None)
			.unwrap();
		// One answered for good, one acked under a sequence and waiting to be
		// sealed — neither is waiting for the owner anymore
		journal.ack(&a, Outcome::Applied, None).unwrap();
		journal.ack(&b, Outcome::Applied, Some(7)).unwrap();
		// …and a write this device is only carrying for somebody else, which
		// is never our promise
		journal
			.accept("john", &client::journal::Entry {
				op: "carried".into(),
				resource: "chunks/gabab/value".into(),
				value: "# john's\n".into(),
				..Default::default()
			})
			.unwrap();
		let pending = journal.pending_count();
		let resources = journal.pending_resources();
		drop(journal);

		let shallow = queued_in(&at, true);
		assert_eq!(shallow.len(), pending, "{shallow:?} vs {pending} pending");
		let mut got: Vec<&str> = shallow.iter().map(|(r, _)| r.as_str()).collect();
		got.sort_unstable();
		assert_eq!(got, ["chunks/fabab/value"], "and it names the same one");
		assert_eq!(resources, ["chunks/fabab/value"]);
		assert_eq!(shallow[0].1, "# three\n", "with its value when asked");
		assert_eq!(queued_in(&at, false)[0].1, "", "…and not when not");
		let _ = c;

		// A directory that was never made is nothing waiting, not an error —
		// and reading it doesn't make one
		let never = paths::tree_journal(t.path());
		assert!(queued_in(&never, false).is_empty());
		assert!(!never.exists(), "a reader creates nothing");
	}

	/// **A poll must not rewrite what it reads.** `Journal::open` is a
	/// writer's door: it makes the directory, and it compacts a log whose
	/// records have gone mostly dead — while the mount that owns the file
	/// holds it open and appends to it. `dacru status --json` is polled, by
	/// the app's widget and by whatever a person wires up, so it reads the
	/// walls and leaves them exactly as it found them — dead records and
	/// all.
	#[test]
	fn a_status_poll_leaves_every_journal_exactly_as_it_found_it() {
		let t = TmpDir::new("dacru_status", "read_only");
		let data = t.path();
		let at = paths::journal(data);
		let mut journal = Journal::open(&at).unwrap();
		let ops: Vec<String> = (0..3)
			.map(|i| {
				journal
					.push(&format!("chunks/note{i}/value"), "# hi\n", None)
					.unwrap()
			})
			.collect();
		// Two answered, one still waiting: the file now holds more dead
		// records than live ones, which is the state a compaction is for
		for op in &ops[..2] {
			journal.ack(op, Outcome::Applied, None).unwrap();
		}
		let log = fs::read_dir(&at)
			.unwrap()
			.flatten()
			.map(|e| e.path())
			.find(|p| p.extension().is_some_and(|x| x == "journal"))
			.expect("the journal wrote a log");
		let before = fs::read(&log).unwrap();
		let stamp = fs::metadata(&log).unwrap().modified().unwrap();
		let records = |bytes: &[u8]| bytes.iter().filter(|b| **b == b'\n').count();
		assert_eq!(records(&before), 5, "3 saves and 2 acks are on disk");
		drop(journal);

		let facts = gather(data);
		assert_eq!(facts.waiting, 1, "one save is still waiting");
		assert_eq!(fs::read(&log).unwrap(), before, "byte for byte");
		assert_eq!(fs::metadata(&log).unwrap().modified().unwrap(), stamp);
		// …and it invented none of the other three either
		for (_, dir) in paths::journal_dirs(data) {
			assert_eq!(
				dir.is_dir(),
				dir == at,
				"{dir:?} — status makes no directories"
			);
		}
	}

	/// The double-count: one save is briefly in the outbox *and* in the
	/// core's journal, which is the design working (the ack never outruns
	/// the disk) — but a person reading "2 edits waiting" for one edit is
	/// being told something false. Each waiting thing counts once.
	#[test]
	fn one_save_riding_two_queues_is_one_edit_waiting() {
		let t = TmpDir::new("dacru_status", "double");
		let data = t.path();
		let mut notes = Journal::open(paths::journal(data)).unwrap();
		notes.push("chunks/babab/value", "# one\n", None).unwrap();
		let mut outbox = Journal::open(paths::outbox(data)).unwrap();
		// Mid-carry_out: the line is still in the outbox, and the write is
		// already in the journal above
		outbox
			.push("dacru/outbox/aaaaa_bbbbb", &queued_save("babab"), None)
			.unwrap();
		drop((notes, outbox));
		assert_eq!(waiting_in(data), 1, "one edit, said once");

		// A save the syncer hasn't carried out yet is its own edit, though
		let mut outbox = Journal::open(paths::outbox(data)).unwrap();
		outbox
			.push("dacru/outbox/ccccc_ddddd", &queued_save("dabab"), None)
			.unwrap();
		// …and so is the one true delete
		outbox
			.push(
				"dacru/outbox/eeeee_fffff",
				&serde_json::to_string(&Action::Delete { id: "fabab".into() }).unwrap(),
				None,
			)
			.unwrap();
		drop(outbox);
		assert_eq!(waiting_in(data), 3);

		// The other two journals are their own namespaces — a tree op and a
		// dropped photo are things waiting too
		let mut tree = Journal::open(paths::tree_journal(data)).unwrap();
		tree.push("tree/mkdir/docs", "{}", None).unwrap();
		let mut dock = Journal::open(paths::dock_journal(data)).unwrap();
		dock.push("kurji/records/img_0001", "{}", None).unwrap();
		drop((tree, dock));
		assert_eq!(waiting_in(data), 5);
	}

	/// The notes count comes off the sidecar the syncer keeps, and off the
	/// cache itself when there is none — a mount from before that file
	/// existed must not read as an empty machine.
	#[test]
	fn the_notes_count_reads_the_sidecar_and_falls_back_to_the_cache() {
		let t = TmpDir::new("dacru_status", "notes");
		let data = t.path();
		assert_eq!(notes_in(data), 0, "nothing here yet");

		let ids = ["babab", "dabab", "fabab"];
		let mut cache = client::cache::Cache::open(paths::cache(data)).unwrap();
		cache.set(sync::IDS, &serde_json::to_string(&ids).unwrap());
		cache.flush().unwrap();
		assert_eq!(notes_in(data), 3, "counted the slow way");

		note_count(data, 3);
		assert_eq!(notes_in(data), 3, "…and the same off the sidecar");
		assert!(
			notes_at(data).starts_with(data),
			"the count lives beside the cache it counts"
		);
	}
}
