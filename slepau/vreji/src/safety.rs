//! The safety screen, single-node.
//!
//! One question — *is the family's data safe?* — answered from the
//! records the node writes about itself. Everything here is read out of
//! the local vreji DB (`pool_seal`, `pool_scrub`, `pool_gc`,
//! `pool_shortfall`, and chunk's `chunk_conflict`), plus one `df` for
//! the disk row. No new source of truth, no second query path.
//!
//! Three states, and the middle one is the point:
//!
//! - **green** — sealed recently, last scrub clean, policy satisfied.
//! - **amber** — a *visible state, never an error*. `copies: 2` ×
//!   `spread: "households"` is unsatisfiable on one box, so the screen
//!   says "one household" and explains the shortfall in a sentence a
//!   family member understands.
//! - **red** — scrub found a blob that doesn't match its address. The
//!   remedy is stated and it is honest: restore from a sealed export.
//!   Healing needs a second household; this node cannot repair itself
//!   and the screen must not imply that it can.
//!
//! ## Deliberately absent
//!
//! K-health, replica currency and build skew are chapter-3 columns
//! (federation). They are missing because there is nothing to put in
//! them on a pool of one, not because they were forgotten — the screen
//! says so in [`Deferred`] rather than leaving a reader to wonder.

use std::{path::Path, process::Command};

use auth::{UserClaims, CAP_STATUS_READ};
use axum::{response::IntoResponse, Extension, Json};
use common::{
	sonnerie::db,
	utils::{get_secs, DbError, POOL_FOLDER, SECS_IN_DAY, SECS_IN_HOUR},
	vreji::RecordValues,
};
use serde::Serialize;
use sonnerie::{DatabaseReader, Record};

/// How stale a seal may be before the screen stops calling it recent.
///
/// The pool seals five seconds after a burst of saves settles, and on a
/// 2-hourly tick regardless. Three hours means the loop isn't running.
const SEAL_STALE_SECS: u64 = SECS_IN_HOUR * 3;
/// The scrub runs daily. Two days late is a scrub that isn't running,
/// which is the same as not knowing whether the blobs are intact.
const SCRUB_STALE_SECS: u64 = SECS_IN_DAY * 2;

#[derive(Serialize, PartialEq, Eq, PartialOrd, Ord, Debug, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum State {
	Green,
	Amber,
	Red,
}

/// `pool_seal` — seq, chunks, new chunks, sealed bytes, seconds
#[derive(Serialize, Debug, PartialEq)]
pub struct Seal {
	pub at: u64,
	pub age_secs: u64,
	pub seq: u64,
	pub chunks: u64,
	pub new_chunks: u64,
	pub bytes: u64,
	pub took_secs: u64,
}

/// `pool_scrub` — blobs checked, bytes, corrupt, seconds, —
#[derive(Serialize, Debug, PartialEq)]
pub struct Scrub {
	pub at: u64,
	pub age_secs: u64,
	pub checked: u64,
	pub bytes: u64,
	pub corrupt: u64,
	pub took_secs: u64,
}

/// `pool_gc` — heads kept, heads dropped, marked, swept, bytes freed
#[derive(Serialize, Debug, PartialEq)]
pub struct Gc {
	pub at: u64,
	pub age_secs: u64,
	pub heads_kept: u64,
	pub heads_dropped: u64,
	pub marked: u64,
	pub swept: u64,
	pub bytes_freed: u64,
}

/// `pool_shortfall` — seq, copies wanted, copies had, copies, households
#[derive(Serialize, Debug, PartialEq)]
pub struct Shortfall {
	pub at: u64,
	pub seq: u64,
	pub wanted: u64,
	pub have: u64,
	pub copies: u64,
	pub households: u64,
}

/// The MVP's conflict inbox, seen from the node instead of from a user:
/// how many copies a stale write has made, and when the last one was.
#[derive(Serialize, Debug, Default, PartialEq)]
pub struct Conflicts {
	pub copies: u64,
	pub last_at: Option<u64>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Disk {
	pub path: String,
	/// What the pool folder itself holds, or `None` when there is no such
	/// folder yet.
	///
	/// One `POOL_FOLDER` per box (M3 collapsed the per-service ones; the
	/// datasets keep them apart), so this is the node's number: every
	/// slepau's sealed bytes, whichever process is asking.
	pub pool_bytes: Option<u64>,
	pub free_bytes: u64,
	pub total_bytes: u64,
}

/// The columns chapter 3 adds, named so their absence reads as a
/// decision rather than an oversight.
#[derive(Serialize, Debug, PartialEq)]
pub struct Deferred {
	pub columns: [&'static str; 3],
	pub why: &'static str,
}
impl Default for Deferred {
	fn default() -> Self {
		Self {
			columns: ["K-health", "replica currency", "build skew"],
			why: "one household — federation columns arrive with the second",
		}
	}
}

#[derive(Serialize, Debug)]
pub struct Safety {
	pub state: State,
	/// One line, for the top of the screen
	pub headline: String,
	/// Why it isn't green, and what to do — sentences, not codes
	pub reasons: Vec<String>,
	pub seal: Option<Seal>,
	pub scrub: Option<Scrub>,
	pub gc: Option<Gc>,
	pub shortfall: Option<Shortfall>,
	pub disk: Option<Disk>,
	pub conflicts: Conflicts,
	pub deferred: Deferred,
}

/// The newest `log_node` record under `key`: (seconds, five columns).
///
/// Node records are five `u64` columns (`UUUUU`); anything else under
/// the same key is somebody else's schema and is skipped rather than
/// read as a number it isn't.
fn newest_node(db: &DatabaseReader, key: &str) -> Option<(u64, [u64; 5])> {
	let last: Option<Record> = db.get(key).into_iter().last();
	let r = last?;
	if r.format() != "UUUUU" {
		return None;
	}
	Some((r.timestamp_nanos() / 1_000_000_000, [
		r.get::<u64>(0),
		r.get::<u64>(1),
		r.get::<u64>(2),
		r.get::<u64>(3),
		r.get::<u64>(4),
	]))
}

/// Bytes held under `path`, walked. A pool folder is heads plus blobs in
/// a handful of directories; this is not a filesystem crawl.
fn folder_bytes(path: &Path) -> u64 {
	let Ok(entries) = std::fs::read_dir(path) else {
		return 0;
	};
	entries
		.flatten()
		.map(|e| match e.file_type() {
			Ok(t) if t.is_dir() => folder_bytes(&e.path()),
			_ => e.metadata().map(|m| m.len()).unwrap_or(0),
		})
		.sum()
}

/// The nearest ancestor of `path` that exists.
///
/// The pool folder may not be there yet (a service that seals nothing,
/// a node on its first boot), and "this directory doesn't exist" is not
/// an answer to "how full is the disk" — the filesystem it *would* live
/// on is.
fn nearest_existing(path: &Path) -> Option<&Path> {
	let mut p = Some(path);
	while let Some(candidate) = p {
		if candidate.exists() {
			return Some(candidate);
		}
		p = candidate.parent();
	}
	None
}

/// Free/total bytes of the filesystem the pool sits on.
///
/// `df` and not a `statvfs` binding: one row on one screen isn't worth a
/// new crate in every service's tree, and a box with no `df` gets an
/// honest "unknown" instead of a wrong number.
fn disk(path: &str) -> Option<Disk> {
	let folder = Path::new(path);
	let target = nearest_existing(folder).unwrap_or(Path::new("."));
	let out = Command::new("df").arg("-Pk").arg(target).output().ok()?;
	let text = String::from_utf8(out.stdout).ok()?;
	let row = text.lines().nth(1)?;
	let cols = row.split_whitespace().collect::<Vec<_>>();
	// Filesystem, 1024-blocks, Used, Available, Capacity, Mounted on
	let kib = |i: usize| cols.get(i).and_then(|v| v.parse::<u64>().ok());
	Some(Disk {
		path: path.to_owned(),
		pool_bytes: folder.is_dir().then(|| folder_bytes(folder)),
		free_bytes: kib(3)? * 1024,
		total_bytes: kib(1)? * 1024,
	})
}

/// The screen, from a set of records. Pure, so the states are testable
/// without a running pool.
pub fn read(db: &DatabaseReader, now: u64, disk: Option<Disk>) -> Safety {
	let age = |at: u64| now.saturating_sub(at);

	let seal = newest_node(db, "pool_seal").map(|(at, v)| Seal {
		at,
		age_secs: age(at),
		seq: v[0],
		chunks: v[1],
		new_chunks: v[2],
		bytes: v[3],
		took_secs: v[4],
	});
	let scrub = newest_node(db, "pool_scrub").map(|(at, v)| Scrub {
		at,
		age_secs: age(at),
		checked: v[0],
		bytes: v[1],
		corrupt: v[2],
		took_secs: v[3],
	});
	let gc = newest_node(db, "pool_gc").map(|(at, v)| Gc {
		at,
		age_secs: age(at),
		heads_kept: v[0],
		heads_dropped: v[1],
		marked: v[2],
		swept: v[3],
		bytes_freed: v[4],
	});
	let shortfall = newest_node(db, "pool_shortfall")
		.map(|(at, v)| Shortfall {
			at,
			seq: v[0],
			wanted: v[1],
			have: v[2],
			copies: v[3],
			households: v[4],
		})
		// A shortfall record older than the newest seal has been answered:
		// the seal after it either recorded a new one or didn't.
		.filter(|s| seal.as_ref().map(|v| s.seq >= v.seq).unwrap_or(true));

	let conflicts = db
		.get("chunk_conflict")
		.into_iter()
		.filter_map(|r| RecordValues::parse(&r))
		.fold(Conflicts::default(), |mut acc, r| {
			acc.copies += 1;
			acc.last_at = Some(acc.last_at.map_or(r.time, |v: u64| v.max(r.time)));
			acc
		});

	let mut state = State::Green;
	let mut reasons: Vec<String> = vec![];
	let mut worry = |s: State, reason: String| {
		state = state.max(s);
		reasons.push(reason);
	};

	// Red first: a blob that doesn't match its address is the only thing
	// here that means data is already gone.
	match &scrub {
		Some(s) if s.corrupt > 0 => worry(
			State::Red,
			format!(
				"{} of {} sealed file(s) no longer match their checksum. \
				Restore those from a sealed export — healing needs a second \
				household, and this node has none to heal from.",
				s.corrupt, s.checked
			),
		),
		Some(s) if s.age_secs > SCRUB_STALE_SECS => worry(
			State::Amber,
			"Nothing has been re-verified in over two days, so nobody \
			knows whether the sealed files are still intact."
				.into(),
		),
		Some(_) => {},
		None => worry(
			State::Amber,
			"Nothing has been verified yet — the first scrub runs a day \
			after the node starts."
				.into(),
		),
	}

	match &seal {
		Some(s) if s.age_secs > SEAL_STALE_SECS => worry(
			State::Amber,
			format!(
				"The last backup was sealed {} ago; they normally happen \
				within seconds of a change.",
				pretty_secs(s.age_secs)
			),
		),
		Some(_) => {},
		None => worry(
			State::Amber,
			"Nothing has been sealed yet. Either this node has no pool, or \
			it hasn't finished its first backup."
				.into(),
		),
	}

	if let Some(s) = &shortfall {
		worry(
			State::Amber,
			format!(
				"One household. Your backups are sealed and verified, but all \
				{} copy(ies) live in this one home; the policy asks for {} \
				across separate households. That is fire safety, not data \
				safety — until a second household joins, keep a sealed export \
				somewhere else.",
				s.have, s.wanted
			),
		);
	}

	let headline = match state {
		State::Green => "Your family's data is safe.".to_string(),
		State::Amber if shortfall.is_some() => "One household.".to_string(),
		State::Amber => "Worth a look.".to_string(),
		State::Red => "Something in the pool is damaged.".to_string(),
	};

	Safety {
		state,
		headline,
		reasons,
		seal,
		scrub,
		gc,
		shortfall,
		disk,
		conflicts,
		deferred: Default::default(),
	}
}

/// Seconds as something a person reads, for the sentences above.
fn pretty_secs(secs: u64) -> String {
	if secs >= SECS_IN_DAY {
		format!("{} day(s)", secs / SECS_IN_DAY)
	} else if secs >= SECS_IN_HOUR {
		format!("{} hour(s)", secs / SECS_IN_HOUR)
	} else if secs >= 60 {
		format!("{} minute(s)", secs / 60)
	} else {
		format!("{secs}s")
	}
}

/// `GET /safety` — the whole screen, behind [`CAP_STATUS_READ`].
///
/// Gated on a capability and not on `only_supers` (which every other
/// route here uses) on purpose: the read-only status account is the one
/// real in-repo consumer of the `caps` claim, and it exists precisely so
/// this screen doesn't need an admin's token to render. `can()` short
/// circuits for admins and supers, so an admin browsing the front door
/// still sees it.
pub async fn safety(
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	if !user_claims.can(CAP_STATUS_READ) {
		return Err(DbError::AuthError);
	}
	let disk = disk(POOL_FOLDER.as_str());
	Ok(Json(read(&db(), get_secs(), disk)))
}

#[cfg(test)]
mod tests {
	use std::sync::atomic::{AtomicU64, Ordering};

	use chrono::NaiveDateTime;
	use sonnerie::{record, CreateTx};

	use super::*;

	static N: AtomicU64 = AtomicU64::new(0);
	static LOG_ONCE: std::sync::Once = std::sync::Once::new();

	/// Points `DB_PATH_LOG` at a throwaway sonnerie DB, so this test neither
	/// touches the dev database nor reads whatever a previous run left.
	///
	/// Guarded by `Once` for two reasons: `DB_PATH_LOG` is read once into a
	/// `lazy_static`, and the folder is *emptied* here — every logged event
	/// is a new sonnerie transaction file, so appending run after run grew
	/// it without bound. It is vreji's own rather than shared with chunk and
	/// media, so the wipe can't collide with another crate's suite.
	fn log_db() {
		LOG_ONCE.call_once(|| {
			let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.tmp/test_vreji_log");
			std::fs::remove_dir_all(dir).ok();
			std::fs::create_dir_all(dir).ok();
			std::env::set_var("DB_PATH_LOG", dir);
		});
	}

	/// A scratch folder that takes itself away again — `/tmp` here is tmpfs,
	/// so anything left behind is RAM held for the rest of the boot.
	///
	/// A *failing* test keeps its folder: `Drop` bails out while the thread
	/// is panicking, because the DB on disk at the moment of the assertion
	/// is exactly what a human needs for the post-mortem.
	struct TmpDir(std::path::PathBuf);

	impl std::ops::Deref for TmpDir {
		type Target = Path;
		fn deref(&self) -> &Path { &self.0 }
	}

	impl Drop for TmpDir {
		fn drop(&mut self) {
			if std::thread::panicking() {
				eprintln!(
					"test failed, keeping {} for the post-mortem",
					self.0.display()
				);
				return;
			}
			std::fs::remove_dir_all(&self.0).ok();
		}
	}

	/// A fresh sonnerie DB in a unique temp dir
	fn test_db() -> TmpDir {
		let dir = std::env::temp_dir().join(format!(
			"vreji-safety-{}-{}",
			std::process::id(),
			N.fetch_add(1, Ordering::Relaxed)
		));
		std::fs::create_dir_all(&dir).unwrap();
		std::fs::write(dir.join("main"), "").unwrap();
		TmpDir(dir)
	}

	fn time(secs: u64) -> NaiveDateTime {
		chrono::DateTime::from_timestamp(secs as i64, 0)
			.unwrap()
			.naive_utc()
	}

	/// Writes the node records a test needs, in key order
	fn write(dir: &Path, records: &[(&str, u64, [u64; 5])]) {
		let mut sorted = records.to_vec();
		sorted.sort_by(|a, b| a.0.cmp(b.0));
		let mut t = CreateTx::new(dir).unwrap();
		for (key, at, v) in sorted {
			t.add_record(
				key,
				time(at),
				record(v[0]).add(v[1]).add(v[2]).add(v[3]).add(v[4]),
			)
			.unwrap();
		}
		t.commit().unwrap();
	}

	const NOW: u64 = 1_000_000;

	fn read_at(dir: &Path) -> Safety { read(&DatabaseReader::new(dir).unwrap(), NOW, None) }

	/// A healthy pool that *can* satisfy its policy: nothing to say.
	#[test]
	fn green_is_sealed_recently_scrubbed_clean_and_satisfied() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			("pool_gc", NOW - 3600, [8, 2, 900, 11, 90_000]),
		]);

		let s = read_at(&dir);
		assert_eq!(s.state, State::Green);
		assert!(s.reasons.is_empty(), "{:?}", s.reasons);
		assert_eq!(s.seal.unwrap().age_secs, 30);
		assert_eq!(s.scrub.unwrap().corrupt, 0);
		assert_eq!(s.gc.unwrap().bytes_freed, 90_000);
	}

	/// The state this chapter actually ships in, and it has to say why.
	#[test]
	fn amber_is_one_household_and_says_so() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			("pool_shortfall", NOW - 30, [12, 2, 1, 1, 1]),
		]);

		let s = read_at(&dir);
		assert_eq!(s.state, State::Amber);
		assert_eq!(s.headline, "One household.");
		let why = s.reasons.join(" ");
		assert!(why.contains("One household"), "{why}");
		assert!(
			why.contains("sealed and verified"),
			"amber is a state, not a failure: {why}"
		);
		assert!(
			why.contains("sealed export"),
			"and it says what to do about it: {why}"
		);
		let short = s.shortfall.unwrap();
		assert_eq!((short.wanted, short.have, short.households), (2, 1, 1));
	}

	/// A shortfall the next seal didn't repeat is history, not state.
	#[test]
	fn a_shortfall_older_than_the_newest_seal_is_answered() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal", NOW - 30, [13, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			("pool_shortfall", NOW - 9000, [12, 2, 1, 1, 1]),
		]);

		let s = read_at(&dir);
		assert!(s.shortfall.is_none());
		assert_eq!(s.state, State::Green);
	}

	/// Acceptance 7: the screen goes red, and the honest remedy is stated.
	#[test]
	fn red_is_a_corrupt_blob_with_an_honest_remedy() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 60, [900, 5_000_000, 1, 4, 0]),
			("pool_shortfall", NOW - 30, [12, 2, 1, 1, 1]),
		]);

		let s = read_at(&dir);
		assert_eq!(s.state, State::Red, "corruption outranks the amber");
		let why = s.reasons.join(" ");
		assert!(why.contains("checksum"), "{why}");
		assert!(
			why.contains("Restore") && why.contains("sealed export"),
			"the remedy has to be stated: {why}"
		);
		assert!(
			why.contains("second household"),
			"and it must not imply this node can heal itself: {why}"
		);
		assert_eq!(s.scrub.unwrap().corrupt, 1);
	}

	/// A node with no records at all is honest about knowing nothing.
	#[test]
	fn a_node_with_no_records_is_amber_not_green() {
		let dir = test_db();
		// sonnerie needs at least one record to have a readable db
		write(&dir, &[("other_key", NOW, [0, 0, 0, 0, 0])]);

		let s = read_at(&dir);
		assert_eq!(s.state, State::Amber);
		assert!(s.seal.is_none());
		assert!(s.scrub.is_none());
		assert_eq!(s.reasons.len(), 2, "{:?}", s.reasons);
	}

	#[test]
	fn a_stale_seal_is_amber() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal", NOW - SECS_IN_HOUR * 5, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
		]);

		let s = read_at(&dir);
		assert_eq!(s.state, State::Amber);
		assert!(s.reasons.join(" ").contains("5 hour(s)"));
	}

	/// The conflict inbox's count, from the records chunk already writes.
	#[test]
	fn conflicts_are_counted_from_chunks_records() {
		let dir = test_db();
		let mut t = CreateTx::new(&dir).unwrap();
		for at in [NOW - 500, NOW - 100] {
			t.add_record(
				"chunk_conflict",
				time(at),
				record(0u32).add("nina").add(42u64),
			)
			.unwrap();
		}
		t.add_record(
			"pool_seal",
			time(NOW - 30),
			record(12u64).add(900u64).add(3u64).add(40_000u64).add(1u64),
		)
		.unwrap();
		t.commit().unwrap();

		let s = read_at(&dir);
		assert_eq!(s.conflicts.copies, 2);
		assert_eq!(s.conflicts.last_at, Some(NOW - 100));
	}

	/// A pool folder that doesn't exist yet still has a disk under it.
	#[test]
	fn the_disk_row_survives_a_pool_that_hasnt_been_written_yet() {
		let missing = std::env::temp_dir().join("vreji-safety-no-such-pool/deeper");
		assert!(!missing.exists());
		let d = disk(missing.to_str().unwrap()).expect("df should still answer");
		assert_eq!(d.pool_bytes, None, "no pool here, rather than '0 B'");
		assert!(d.total_bytes > 0);
		assert_eq!(
			d.path,
			missing.to_str().unwrap(),
			"and it says which folder"
		);
	}

	/// The chapter-3 columns are absent on purpose, and say so.
	#[test]
	fn the_federation_columns_are_named_not_forgotten() {
		let dir = test_db();
		write(&dir, &[("pool_seal", NOW - 30, [1, 1, 1, 1, 1])]);
		let s = read_at(&dir);
		assert!(s.deferred.columns.contains(&"K-health"));
		assert!(s.deferred.why.contains("one household"));
	}

	// The gate. `can()` is auth's; what's pinned here is that this route
	// asks it, and asks it for `status:read`.

	fn claims(f: impl FnOnce(&mut UserClaims)) -> UserClaims {
		let mut c = UserClaims::default();
		f(&mut c);
		c
	}

	#[tokio::test]
	async fn a_capless_user_is_refused() {
		let public = claims(|c| c.user = "public".into());
		assert!(matches!(
			safety(Extension(public)).await.err(),
			Some(DbError::AuthError)
		));

		let member = claims(|c| c.user = "nina".into());
		assert!(matches!(
			safety(Extension(member)).await.err(),
			Some(DbError::AuthError)
		));
	}

	#[tokio::test]
	async fn the_status_account_and_an_admin_are_served() {
		// The endpoint reads the process-global log DB; point it at a
		// scratch one so the dev database isn't touched
		log_db();
		common::sonnerie::init();

		let screen = claims(|c| {
			c.user = "screen".into();
			c.caps = [CAP_STATUS_READ.to_string()].into();
		});
		assert!(safety(Extension(screen)).await.is_ok());

		let admin = claims(|c| {
			c.user = "john".into();
			c.admin = true;
		});
		assert!(
			safety(Extension(admin)).await.is_ok(),
			"an admin browsing the front door still sees it"
		);
	}
}
