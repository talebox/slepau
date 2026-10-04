//! The safety screen.
//!
//! One question — *is the family's data safe?* — answered from the
//! records the box writes about itself. Everything here is read out of
//! the local vreji DB (`pool_seal:<dataset>`, `pool_scrub`, `pool_gc`,
//! `pool_shortfall:<dataset>`, chunk's `chunk_conflict`, and the `fed/*`
//! family in [`crate::fed`]), plus one `df` for the disk row. No new source
//! of truth, no second query path.
//!
//! Three states, and the middle one is the point:
//!
//! - **green** — sealed recently, last scrub clean, policy satisfied,
//!   and a spare household to heal into.
//! - **amber** — a *visible state, never an error*. `blobs = 2` on a
//!   family of one is unsatisfiable, so the screen says "one household"
//!   and explains the shortfall in a sentence a family member understands.
//! - **red** — scrub found a blob that doesn't match its address, or a
//!   file in a real federation is down to its last copy. The remedy is
//!   stated and it is honest.
//!
//! ## The federation columns
//!
//! Chapter 2 named these and left them empty; the wire fills them:
//!
//! - **K-health** ([`KHealth`]) — blobs holding fewer copies than they
//!   should, and across how many households. Two households on
//!   `blobs = 2` is **amber**, not green: a fire leaves one copy and
//!   nowhere to heal it back to. This column makes that amber *accurate*;
//!   it never turns it green.
//! - **Replica currency** ([`crate::fed::Peer`]) — for each peer, how far
//!   behind **your log** it is, in seconds of this box's own seal history:
//!   "kilim is 2 hours behind your log". The beacon row keeps one highest
//!   head per peer and no author, so this box is the one author the
//!   sentence can name; per-author currency is Wave 2's.
//! - **Build skew** ([`BuildSkew`]) — which build each box beacons.
//!   Amber at worst and usually not even that: boxes update one at a
//!   time, so skew for an hour after a release is the wave working.
//!
//! All three are quiet on a pool of one. There are no beacons to read, and
//! a column that invented a green from no evidence would be worse than a
//! column that isn't there.

use std::{
	collections::BTreeMap,
	path::Path,
	process::Command,
	sync::{Arc, RwLock},
};

use auth::{CAP_STATUS_READ, UserClaims};
use axum::{Extension, Json, response::IntoResponse};
use common::{
	sonnerie::{log_dir, open_at},
	utils::{
		DbError, LockRecover, LockedAtomic, POOL_FOLDER, SECS_IN_DAY, SECS_IN_HOUR, get_secs,
	},
	vreji::{RecordValues, log_node},
};
use lazy_static::lazy_static;
use serde::Serialize;
use serde_json::Value;
use sonnerie::DatabaseReader;

use crate::fed::{self, BuildSkew, KHealth, Peer, REPLICA_STALE_SECS};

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

/// The node-record keys this screen reads.
///
/// The pen writes them (`common::init::backup`, `pool`); nothing here can
/// stop a producer renaming one out from under these — that seam is still
/// two crates wide. What they do buy is the half vreji owns: one spelling
/// per key, beside [`NODE_DISK`] and the `FED_*` set that already work this
/// way, so the day the producers get a shared registry there is one place
/// here to point at it.
///
/// The columns each one carries are on the struct it fills, below.
///
/// A key ending in `:` is a **family**: one row per dataset, the dataset as
/// the key's own suffix (`common::init::backup::dataset_key`), read through
/// [`crate::fed::Family`]. A seal is per dataset because every service on
/// the box seals its own (`conf.pool_dataset`), so there is no single
/// `pool_seal` lane to read — asking for one was three lanes interleaved,
/// 1,523 rows under 686 sequences on one box, and the newest row of them
/// was one lane by accident of sort order.
pub const POOL_SEAL: &str = "pool_seal:";
/// A scrub pass over the pool's blobs.
pub const POOL_SCRUB: &str = "pool_scrub";
/// A collection: what it kept, what it swept.
pub const POOL_GC: &str = "pool_gc";
/// A dataset whose seal could not place as many copies as the policy asks
/// for ([`POOL_SEAL`]'s family shape).
///
/// Written on the **transition**, not at every seal
/// (`common::init::backup::shortfall_turn`): the start, and the end — and the
/// end is the row whose own numbers say `have >= wanted`. [`read`] tells
/// the two apart by that arithmetic rather than by "a seal came after it",
/// which compared one dataset's sequence against another's.
pub const POOL_SHORTFALL: &str = "pool_shortfall:";
/// A conflict copy chunk made — an actor record, not a node one, counted
/// here because "did anything lose an edit" is a safety question.
pub const CHUNK_CONFLICT: &str = "chunk_conflict";

/// `pool_seal:<dataset>` — the dataset, seq, chunks, new chunks, sealed
/// bytes, seconds
///
/// The row is the newest seal **any** dataset took, and it names the
/// dataset: the box's seal is a question about the freshest lane, never a
/// lane chosen by sort order ([`POOL_SEAL`]).
#[derive(Serialize, Debug, PartialEq)]
pub struct Seal {
	pub dataset: String,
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

/// `pool_shortfall:<dataset>` — the dataset, seq, copies wanted, copies
/// had, copies, households
///
/// The newest **standing** shortfall, with the dataset named. Standing is
/// the row's own arithmetic — `have < wanted` — because the writer records
/// the end of the state as a row with `have >= wanted` ([`POOL_SHORTFALL`]).
#[derive(Serialize, Debug, PartialEq)]
pub struct Shortfall {
	pub dataset: String,
	pub at: u64,
	pub seq: u64,
	pub wanted: u64,
	pub have: u64,
	pub copies: u64,
	pub households: u64,
}

/// Conflicts as the *log* remembers them: every `chunk_conflict` record
/// this box ever wrote, box-wide — how often stale writes fork here, and
/// when the last one did. Caretaker telemetry, **not** a pendency count: an
/// append-only log never decrements, so a resolved copy still counts here.
/// The live, per-member "waiting on you" number is chunk's to answer
/// (`GET /chunk/conflicts`), which is what the home island's strip reads.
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
	/// datasets keep them apart), so this is the box's number: every
	/// slepau's sealed bytes, whichever process is asking.
	pub pool_bytes: Option<u64>,
	pub free_bytes: u64,
	pub total_bytes: u64,
}

/// One check, by name, at the worst state its evidence earned.
///
/// The screen's checklist reads these; `reasons` stays the prose. Only
/// evidenced checks appear — a pool of one has no "peers" row to be
/// green about (the module's rule: never a green invented from absence).
#[derive(Serialize, Debug, PartialEq)]
pub struct Check {
	pub id: &'static str,
	pub state: State,
}

#[derive(Serialize, Debug)]
pub struct Safety {
	pub state: State,
	/// One line, for the top of the screen
	pub headline: String,
	/// Why it isn't green, and what to do — sentences, not codes
	pub reasons: Vec<String>,
	/// The checklist: every check taken, each at its own worst state.
	pub checks: Vec<Check>,
	pub seal: Option<Seal>,
	pub scrub: Option<Scrub>,
	pub gc: Option<Gc>,
	pub shortfall: Option<Shortfall>,
	pub disk: Option<Disk>,
	pub conflicts: Conflicts,
	/// K-health: the placement policy, actually met or not.
	pub k_health: Option<KHealth>,
	/// Replica currency: one row per peer, empty on a pool of one.
	pub replicas: Vec<Peer>,
	/// Build skew, informational.
	pub builds: Option<BuildSkew>,
}

/// The newest `log_node` record under `key`: (seconds, five columns).
///
/// Node records are five `u64` columns (`UUUUU`); anything else under
/// the same key is somebody else's schema and is skipped rather than
/// read as a number it isn't.
fn newest_node(db: &DatabaseReader, key: &str) -> Option<(u64, [u64; 5])> {
	fed::newest_node(db, key)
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
/// a box on its first boot), and "this directory doesn't exist" is not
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

	let seal = fed::Family::of(POOL_SEAL)
		.newest(db)
		.map(|(dataset, at, v)| Seal {
			dataset,
			at,
			age_secs: age(at),
			seq: v[0],
			chunks: v[1],
			new_chunks: v[2],
			bytes: v[3],
			took_secs: v[4],
		});
	let scrub = newest_node(db, POOL_SCRUB).map(|(at, v)| Scrub {
		at,
		age_secs: age(at),
		checked: v[0],
		bytes: v[1],
		corrupt: v[2],
		took_secs: v[3],
	});
	let gc = newest_node(db, POOL_GC).map(|(at, v)| Gc {
		at,
		age_secs: age(at),
		heads_kept: v[0],
		heads_dropped: v[1],
		marked: v[2],
		swept: v[3],
		bytes_freed: v[4],
	});
	// One shortfall per dataset, and only a *standing* one is state: the
	// newest row for a dataset whose own numbers say `have < wanted`. The
	// writer records the end of the state as a row with `have >= wanted`
	// (`common::init::backup::shortfall_turn`), which is what lets it write
	// one row per state instead of one per seal — and what replaces the old
	// "a seal came after it" filter, which compared sequences across
	// datasets the moment the keys got a dataset on them.
	let mut newest: BTreeMap<String, (u64, [u64; 5])> = BTreeMap::new();
	for (dataset, at, v) in fed::Family::of(POOL_SHORTFALL).rows(db) {
		let seen = newest.entry(dataset).or_insert((at, v));
		if at >= seen.0 {
			*seen = (at, v);
		}
	}
	let shortfall = newest
		.into_iter()
		.filter(|(_, (_, v))| v[2] < v[1])
		.max_by_key(|(_, (at, _))| *at)
		.map(|(dataset, (at, v))| Shortfall {
			dataset,
			at,
			seq: v[0],
			wanted: v[1],
			have: v[2],
			copies: v[3],
			households: v[4],
		});

	let conflicts = db
		.get(CHUNK_CONFLICT)
		.into_iter()
		.filter_map(|r| RecordValues::parse(&r))
		.fold(Conflicts::default(), |mut acc, r| {
			acc.copies += 1;
			acc.last_at = Some(acc.last_at.map_or(r.time, |v: u64| v.max(r.time)));
			acc
		});

	let mut state = State::Green;
	let mut reasons: Vec<String> = vec![];
	// Each worry names the check it belongs to, so the checklist can carry
	// per-check states without judging anything a second time.
	let mut worries: Vec<(&'static str, State)> = vec![];
	let mut worry = |check: &'static str, s: State, reason: String| {
		state = state.max(s);
		worries.push((check, s));
		reasons.push(reason);
	};

	/// "1 copy" / "3 copies" — a reason never says "copy(ies)".
	fn n(count: u64, one: &str, many: &str) -> String {
		format!("{count} {}", if count == 1 { one } else { many })
	}

	// Red first: a blob that doesn't match its address is the only thing
	// here that means data is already gone.
	match &scrub {
		Some(s) if s.corrupt > 0 => worry(
			"scrub",
			State::Red,
			format!(
				"{} of {} sealed files failed checksum verification. \
				Restore those from a sealed export — healing needs a second \
				household, and there is none to heal from.",
				s.corrupt, s.checked
			),
		),
		Some(s) if s.age_secs > SCRUB_STALE_SECS => worry(
			"scrub",
			State::Amber,
			"Nothing has been re-verified in over two days, so nobody \
			knows whether the sealed files are still intact."
				.into(),
		),
		Some(_) => {},
		None => worry(
			"scrub",
			State::Amber,
			"Nothing has been verified yet — the first scrub runs a day \
			after this box starts."
				.into(),
		),
	}

	match &seal {
		Some(s) if s.age_secs > SEAL_STALE_SECS => worry(
			"seal",
			State::Amber,
			format!(
				"The last backup was sealed {} ago; they normally happen \
				within seconds of a change.",
				pretty_secs(s.age_secs)
			),
		),
		Some(_) => {},
		None => worry(
			"seal",
			State::Amber,
			"Nothing has been sealed yet. Either this box has no pool, or \
			it hasn't finished its first backup."
				.into(),
		),
	}

	if let Some(s) = &shortfall {
		worry(
			"spread",
			State::Amber,
			format!(
				"One household. Your backups are sealed and verified, but {} \
				in this one home; the policy asks for {} across separate \
				households. That is fire safety, not data safety — until a \
				second household joins, keep a sealed export somewhere else.",
				if s.have == 1 {
					"the only copy lives".to_string()
				} else {
					format!("all {} copies live", s.have)
				},
				s.wanted
			),
		);
	}

	// ── the federation columns ──────────────────────────────────────────

	let fed = fed::status(db, now);
	let k_health = fed::k_health(db);
	let builds = fed.builds();

	// K-health. `pool_shortfall` above is this box's account of one seal;
	// this is where the federation actually stands.
	let last_copy = k_health.as_ref().is_some_and(one_copy);
	// Only true when it is the *whole* story: a pool that is also short has
	// a louder thing to say, and a headline must not name the quieter one.
	let mut no_spare_household = false;
	if let Some(k) = &k_health {
		if last_copy {
			worry(
				"copies",
				State::Red,
				format!(
					"A sealed file is down to a single copy, in a federation with \
					{} households to spread across ({} of {} files below the {} \
					copies asked for). Healing hasn't caught up: check that every \
					household is switched on and reachable, and keep a sealed \
					export until it does.",
					k.households, k.short, k.checked, k.wanted
				),
			);
		} else if k.short > 0 {
			worry(
				"copies",
				State::Amber,
				format!(
					"Copies are short on {} of {} sealed files.{} \
					The pool copies these across on its own once the households \
					that should hold them are reachable.",
					k.short,
					k.checked,
					k.heal
						.as_ref()
						.map(|h| format!(
							" The last pass placed {} and is still waiting on {}.",
							n(h.repaired, "copy", "copies"),
							h.deferred
						))
						.unwrap_or_default()
				),
			);
		} else if nowhere_to_heal(k) {
			// The chapter's honesty line, said out loud. Two households
			// survive the fire, not the failure after it.
			no_spare_household = true;
			worry(
				"copies",
				State::Amber,
				format!(
					"Every sealed file has its {} copies, one per household — but \
					{} households is all there is. A fire in one leaves a single \
					copy and nowhere to heal it back to. A third household, or a \
					third copy, is what turns this green.",
					k.wanted, k.households
				),
			);
		}
	}

	// Replica currency, one peer at a time. Never red: the data is here, a
	// second copy of it is merely old or briefly unreachable — K-health
	// above is where "down to one copy" becomes red, and it says so.
	for p in &fed.peers {
		if p.down {
			worry(
				"peers",
				State::Amber,
				format!(
					"{} hasn't checked in for {}. Its copy of your files is still \
					there; the household it lives in probably isn't online.",
					p.node,
					pretty_secs(p.silent_secs)
				),
			);
		} else if p.behind_secs > REPLICA_STALE_SECS {
			worry(
				"peers",
				State::Amber,
				format!(
					"{} is {} behind your log, so anything changed since \
					then is only saved here so far.",
					p.node,
					pretty_secs(p.behind_secs)
				),
			);
		}
	}

	// Build skew. Amber at worst, on purpose: the release wave promotes one
	// box at a time, so a version apart is what a working update looks
	// like from the middle. Worth knowing, never worth alarming.
	if let Some(b) = &builds
		&& b.skewed()
	{
		worry(
			"builds",
			State::Amber,
			format!(
				"The boxes aren't all on the same version yet ({}). They update \
					one after another, so this is normal for an hour after a \
					release — and worth a look if it lasts a day.",
				b.listed()
			),
		);
	}

	// The checklist: one row per check there is evidence for, at the worst
	// state its worries earned. A check nobody worried about is a finding
	// ("this passed"), not an absence — which is why the evidenced gates
	// below matter: no beacons, no peers row.
	let at = |id: &str| {
		worries
			.iter()
			.filter(|(c, _)| *c == id)
			.map(|(_, s)| *s)
			.max()
			.unwrap_or(State::Green)
	};
	let mut checks = vec![
		Check {
			id: "seal",
			state: at("seal"),
		},
		Check {
			id: "scrub",
			state: at("scrub"),
		},
	];
	if seal.is_some() {
		checks.push(Check {
			id: "spread",
			state: at("spread"),
		});
	}
	if k_health.is_some() {
		checks.push(Check {
			id: "copies",
			state: at("copies"),
		});
	}
	if !fed.peers.is_empty() {
		checks.push(Check {
			id: "peers",
			state: at("peers"),
		});
	}
	if builds.is_some() {
		checks.push(Check {
			id: "builds",
			state: at("builds"),
		});
	}

	let corrupt = scrub.as_ref().map(|s| s.corrupt > 0).unwrap_or(false);
	let headline = match state {
		State::Green => "Your family's data is safe.".to_string(),
		State::Amber if shortfall.is_some() => "One household.".to_string(),
		State::Amber if no_spare_household => "Nowhere to heal.".to_string(),
		State::Amber => "Worth a look.".to_string(),
		State::Red if corrupt => "Something in the pool is damaged.".to_string(),
		State::Red => "A file is down to its last copy.".to_string(),
	};

	Safety {
		state,
		headline,
		reasons,
		checks,
		seal,
		scrub,
		gc,
		shortfall,
		disk,
		conflicts,
		k_health,
		replicas: fed.peers,
		builds,
	}
}

/// Is some blob down to its last copy, in a federation that has somewhere
/// else to put one?
///
/// The `households > 1` guard is the whole difference between red and the
/// chapter-2 amber. On a pool of one *everything* is at one copy, and that
/// is the known, explained, sealed-export-your-way-out amber the shortfall
/// row already carries. Red is reserved for the case where the federation
/// was supposed to have spread this and didn't.
fn one_copy(k: &KHealth) -> bool {
	k.wanted > 1 && k.households > 1 && k.worst_copies == 1
}

/// Enough households to hold the copies, and not one to spare.
///
/// `copies: 2` across two households survives the fire and not the failure
/// after it: the surviving house holds the only copy and there is no third
/// roof to heal onto. A spare household — `households > wanted` — is what
/// makes recovery possible rather than merely survival.
fn nowhere_to_heal(k: &KHealth) -> bool {
	k.wanted > 0 && k.households > 0 && k.households <= k.wanted
}

/// Seconds as something a person reads, for the sentences above.
pub(crate) fn pretty_secs(secs: u64) -> String {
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

/// `node_disk` — free bytes, total bytes, pool bytes.
///
/// The screen's disk row answers *how full is it now*; the family's
/// question is *am I running out*, and that one needs yesterday's number
/// too. So the row is sampled as well as rendered — the one vital vreji
/// keeps, because "will the photos stop fitting" is a household question
/// and a load average isn't.
pub const NODE_DISK: &str = "node_disk";

/// How often the disk is sampled.
///
/// A disk fills over weeks; an hour is 24 points a day, which draws the
/// trend a family reads and costs one `df` and one walk of the pool folder.
const DISK_SAMPLE_SECS: u64 = SECS_IN_HOUR;

/// One sample, written down. Absent when `df` had no answer — an unknown
/// beats a zero that reads as "the disk is full".
pub fn sample_disk() {
	let Some(d) = disk(POOL_FOLDER.as_str()) else {
		return;
	};
	log_node(NODE_DISK, [
		d.free_bytes,
		d.total_bytes,
		// No pool folder yet is a pool holding nothing, which is what a
		// trend starting at zero should say.
		d.pool_bytes.unwrap_or(0),
		0,
		0,
	]);
}

/// The sampler, as a task — one line in [`crate::serve::build`].
///
/// Samples first and sleeps second, unlike the compactor: a box that just
/// came up has nothing to race with here, and a restart that lost an hour
/// of trend would be the one gap a human notices.
pub async fn disk_service(mut shutdown_rx: tokio::sync::watch::Receiver<()>) {
	let wait = std::time::Duration::from_secs(DISK_SAMPLE_SECS);
	loop {
		sample_disk();
		tokio::select! {
			_ = tokio::time::sleep(wait) => {}
			_ = shutdown_rx.changed() => break,
		}
	}
}

/// `GET /safety` — the whole screen, behind [`CAP_STATUS_READ`].
///
/// Gated on a capability and not on `only_supers` (which every other
/// route here uses) on purpose: the read-only status account is the one
/// real in-repo consumer of the `caps` claim, and it exists precisely so
/// this screen doesn't need a person's token to render at all.
///
/// `can()` short-circuits for a super and no longer for an admin
/// (docs/auth_super.md, Decision 2), so the screen is the keeper's and the
/// account's. The safety strip renders nothing on a refusal, so an admin
/// simply stops seeing it — which is the rule: admins see nothing they
/// cannot act on.
pub async fn safety(
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	if !user_claims.can(CAP_STATUS_READ) {
		return Err(DbError::AuthError);
	}
	// Off the runtime, like `/query` and its siblings: a `df`, a walk of
	// the pool folder and a pass over the log are nothing a worker thread
	// should sit on (VREJI-1)
	tokio::task::spawn_blocking(|| {
		let log = log_dir().ok_or("DB_PATH_LOG isn't set")?;
		cached(&SCREEN, get_secs(), || {
			serde_json::to_value(screen(&log, get_secs())?)
				.map_err(|err| DbError::from(err.to_string()))
		})
	})
	.await
	.map_err(|err| DbError::from(format!("The safety screen's task failed: {err}")))?
	.map(Json)
}

/// The whole screen from the log at `log`, blocking: `df`, the pool
/// folder walk, the records. A log that can't be opened — deleted from
/// under a running box — is an error to answer, not a panic that takes
/// the connection's task with it.
pub fn screen(log: &Path, now: u64) -> Result<Safety, DbError> {
	let db = open_at(log).map_err(|err| {
		DbError::from(format!("Can't open the log at {}: {err}", log.display()))
	})?;
	Ok(read(&db, now, disk(POOL_FOLDER.as_str())))
}

/// How long a rendered screen is served before it's computed again.
///
/// The screen is the one endpoint the read-only status account polls,
/// and nothing on it moves faster than this — the freshest number, the
/// seal's age, goes stale at three hours — so the poll rate stops
/// costing anything.
const SCREEN_TTL_SECS: u64 = 30;

lazy_static! {
	/// The rendered screen and when it was: one entry, since the screen
	/// takes no parameters.
	static ref SCREEN: LockedAtomic<Option<(u64, Value)>> = Arc::new(RwLock::new(None));
}

/// `compute`, or its last answer when that is younger than the TTL.
///
/// Takes its cache and its clock so the rule is testable without a
/// wall-clock wait. An error is not remembered: the next poll tries again.
fn cached(
	cache: &LockedAtomic<Option<(u64, Value)>>,
	now: u64,
	compute: impl FnOnce() -> Result<Value, DbError>,
) -> Result<Value, DbError> {
	if let Some((at, value)) = cache.rlock().as_ref()
		&& now.saturating_sub(*at) < SCREEN_TTL_SECS
	{
		return Ok(value.clone());
	}
	let value = compute()?;
	*cache.wlock() = Some((now, value.clone()));
	Ok(value)
}

#[cfg(test)]
mod tests {
	use chrono::NaiveDateTime;
	use common::test_env::TmpDir;
	use pool::release::version_number;
	use sonnerie::{CreateTx, record};

	use super::*;

	/// Where vreji's tests log: the workspace's one test log,
	/// [`common::test_env::log_db`] — emptied per run, so this test never
	/// reads whatever a previous one left.
	fn log_db() { common::test_env::log_db(); }

	/// A fresh sonnerie DB in a scratch dir of its own — the guard is the
	/// workspace's one (docs/dedup_2026-08-30.md 2.16): kept on panic with
	/// its path announced, gone otherwise.
	fn test_db() -> TmpDir {
		let dir = TmpDir::new("vreji_safety", "db");
		std::fs::write(dir.join("main"), "").unwrap();
		dir
	}

	fn time(secs: u64) -> NaiveDateTime {
		chrono::DateTime::from_timestamp(secs as i64, 0)
			.unwrap()
			.naive_utc()
	}

	/// Writes the node records a test needs, in key then time order — what
	/// sonnerie wants inside one transaction, so a test can list its rows in
	/// whatever order reads best.
	fn write(dir: &Path, records: &[(&str, u64, [u64; 5])]) {
		let mut sorted = records.to_vec();
		sorted.sort_by(|a, b| a.0.cmp(b.0).then(a.1.cmp(&b.1)));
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
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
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

	/// The drawer's checklist: greens are findings, and a check with no
	/// evidence isn't in the list at all.
	#[test]
	fn the_checklist_carries_per_check_states() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			("pool_shortfall:auth", NOW - 30, [12, 2, 1, 1, 1]),
		]);

		let s = read_at(&dir);
		let at = |id: &str| s.checks.iter().find(|c| c.id == id).map(|c| c.state);
		assert_eq!(at("seal"), Some(State::Green), "{:?}", s.checks);
		assert_eq!(at("scrub"), Some(State::Green));
		assert_eq!(
			at("spread"),
			Some(State::Amber),
			"the one worry lands on its own check, not on the others"
		);
		assert_eq!(
			at("copies"),
			None,
			"no federation — no copies row to be green about"
		);
		assert_eq!(at("peers"), None);
		assert_eq!(at("builds"), None);
	}

	/// A box that never sealed: the check is in the list — there is always
	/// an answer to "when was the last backup" — and it isn't green.
	#[test]
	fn never_sealed_is_an_amber_check_not_a_missing_one() {
		let dir = test_db();
		let s = read_at(&dir);
		let at = |id: &str| s.checks.iter().find(|c| c.id == id).map(|c| c.state);
		assert_eq!(at("seal"), Some(State::Amber), "{:?}", s.checks);
		assert_eq!(at("scrub"), Some(State::Amber));
		assert_eq!(at("spread"), None, "nothing sealed — nothing to spread");
	}

	/// The state this chapter actually ships in, and it has to say why.
	#[test]
	fn amber_is_one_household_and_says_so() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			("pool_shortfall:auth", NOW - 30, [12, 2, 1, 1, 1]),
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

	/// **Every dataset's seals, and the row says which.** Three services seal
	/// their own dataset, so a `get` on `pool_seal` was three lanes
	/// interleaved and its newest row was one lane by accident of sort order
	/// — and the lanes' sequences are not comparable (`auth` at 40, `chunk`
	/// at 12).
	#[test]
	fn the_boxs_seal_is_the_newest_lane_and_names_it() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal:auth", NOW - 7200, [40, 900, 3, 40_000, 1]),
			("pool_seal:chunk", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_seal:kurji", NOW - 3600, [9, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
		]);

		let seal = read_at(&dir).seal.unwrap();
		assert_eq!(seal.dataset, "chunk", "the freshest lane, whatever its seq");
		assert_eq!(seal.seq, 12);
	}

	/// A shortfall row the pool has since grown past is history, not state:
	/// its own numbers say so (`have >= wanted`), which is what lets
	/// `common::init::backup` write one row per state instead of one per seal.
	#[test]
	fn a_shortfall_the_numbers_have_cleared_is_history() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal:auth", NOW - 30, [13, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			("pool_shortfall:auth", NOW - 30, [13, 2, 2, 2, 2]),
		]);

		let s = read_at(&dir);
		assert!(s.shortfall.is_none());
		assert_eq!(s.state, State::Green);
	}

	/// A shortfall is per dataset too, and the answer says which one — the
	/// newest *standing* one, never a lane's row read as the box's.
	#[test]
	fn a_shortfall_names_its_dataset() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			// auth grew a second household; kurji is still one home
			("pool_shortfall:auth", NOW - 60, [12, 2, 2, 2, 2]),
			("pool_shortfall:kurji", NOW - 30, [9, 2, 1, 1, 1]),
		]);

		let s = read_at(&dir);
		let short = s.shortfall.unwrap();
		assert_eq!(short.dataset, "kurji");
		assert_eq!((short.wanted, short.have), (2, 1));
		assert_eq!(s.headline, "One household.");
	}

	/// Acceptance 7: the screen goes red, and the honest remedy is stated.
	#[test]
	fn red_is_a_corrupt_blob_with_an_honest_remedy() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 60, [900, 5_000_000, 1, 4, 0]),
			("pool_shortfall:auth", NOW - 30, [12, 2, 1, 1, 1]),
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
			"and it must not imply this box can heal itself: {why}"
		);
		assert_eq!(s.scrub.unwrap().corrupt, 1);
	}

	/// A box with no records at all is honest about knowing nothing.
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
			("pool_seal:auth", NOW - SECS_IN_HOUR * 5, [
				12, 900, 3, 40_000, 1,
			]),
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
				record("1.2.3.4").add("nina").add(42u64),
			)
			.unwrap();
		}
		t.add_record(
			"pool_seal:auth",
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

	// ── the federation columns ──────────────────────────────────────────
	//
	// These replace `the_federation_columns_are_named_not_forgotten`, which
	// pinned their deliberate absence. The absence is cashed in; what is
	// pinned now is what they say.

	/// A pool of one has no beacons and no placement passes, so the three
	/// federation columns are empty — and, crucially, silent. A column that
	/// invented a green from no evidence would be worse than no column.
	#[test]
	fn the_federation_columns_are_quiet_on_a_pool_of_one() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
		]);

		let s = read_at(&dir);
		assert_eq!(s.state, State::Green);
		assert!(s.k_health.is_none());
		assert!(s.replicas.is_empty());
		assert!(s.builds.is_none(), "a federation of one cannot skew");
	}

	/// K-health green: every file at policy, *and* a household to spare.
	///
	/// The pre-rename `fed_khealth` spelling (no underscore, until 2026-08) is
	/// **not** read (the compatibility rule, `docs/timeline.md`): the row
	/// under today's name is the one that answers, and the retired spelling
	/// earns nothing — the pin that keeps the alias dead.
	#[test]
	fn k_health_is_green_with_a_household_to_spare() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			// checked, below policy, worst copies, wanted, households
			("fed_k_health", NOW - 60, [900, 0, 2, 2, 3]),
		]);

		let s = read_at(&dir);
		assert_eq!(s.state, State::Green, "{:?}", s.reasons);
		let k = s.k_health.unwrap();
		assert_eq!((k.wanted, k.worst_copies, k.households), (2, 2, 3));

		// The retired spelling is a different key and says nothing.
		let old = test_db();
		write(&old, &[("fed_khealth", NOW - 60, [900, 0, 2, 2, 3])]);
		assert!(
			read_at(&old).k_health.is_none(),
			"the pre-rename spelling is not read"
		);
	}

	/// **Pinned.** Two households on `copies: 2` is amber, and stays amber.
	///
	/// The plan says this out loud, so the test does too: two households
	/// survive the fire, not the failure after it. Everything is at policy
	/// here — nothing is short, nothing is corrupt — and it is still not
	/// green, because a fire in one house leaves the last copy with nowhere
	/// to heal to. Only a third household or a third copy clears it.
	#[test]
	fn two_households_on_copies_two_stays_amber() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			("fed_k_health", NOW - 60, [900, 0, 2, 2, 2]),
		]);

		let s = read_at(&dir);
		assert_eq!(s.state, State::Amber, "{:?}", s.reasons);
		assert_eq!(s.headline, "Nowhere to heal.");
		let why = s.reasons.join(" ");
		assert!(why.contains("nowhere to heal it back to"), "{why}");
		assert!(
			why.contains("third household"),
			"and it says what clears it: {why}"
		);
	}

	/// Short of policy is amber, and the heal pass is quoted so the sentence
	/// says "the machine is already on it".
	#[test]
	fn k_health_is_amber_while_blobs_are_short() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			("fed_k_health", NOW - 60, [900, 7, 2, 2, 3]),
			// checked, short, copies placed, deferred, bytes copied
			("fed_heal", NOW - 60, [900, 7, 4, 3, 1_000_000]),
		]);

		let s = read_at(&dir);
		assert_eq!(s.state, State::Amber, "{:?}", s.reasons);
		let why = s.reasons.join(" ");
		assert!(why.contains("7 of 900"), "{why}");
		assert!(
			why.contains("placed 4") && why.contains("waiting on 3"),
			"{why}"
		);
		assert_eq!(s.k_health.unwrap().heal.unwrap().bytes_copied, 1_000_000);
	}

	/// K-health red: a file down to one copy in a federation that had
	/// somewhere else to put it.
	#[test]
	fn k_health_is_red_when_a_file_is_down_to_one_copy() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			("fed_k_health", NOW - 60, [900, 5, 1, 2, 2]),
		]);

		let s = read_at(&dir);
		assert_eq!(s.state, State::Red, "{:?}", s.reasons);
		assert_eq!(s.headline, "A file is down to its last copy.");
		let why = s.reasons.join(" ");
		assert!(why.contains("single copy"), "{why}");
		assert!(
			why.contains("sealed export"),
			"the remedy has to be stated: {why}"
		);
	}

	/// The chapter-2 amber must not become the chapter-3 red. On a pool of
	/// one every file is at one copy and that is the *known* state, already
	/// explained by the shortfall row — red is for a federation that was
	/// supposed to spread this and didn't.
	#[test]
	fn one_household_at_one_copy_is_still_only_amber() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			("pool_shortfall:auth", NOW - 30, [12, 2, 1, 1, 1]),
			("fed_k_health", NOW - 60, [900, 900, 1, 2, 1]),
		]);

		let s = read_at(&dir);
		assert_eq!(s.state, State::Amber, "{:?}", s.reasons);
		assert_eq!(s.headline, "One household.");
	}

	/// Replica currency, the whole question: is my replica current, and if
	/// not, how far back does it stop — in seconds, on whose log, from
	/// records alone.
	#[test]
	fn replica_currency_answers_current_and_how_far_behind() {
		let dir = test_db();
		let build = version_number(env!("CARGO_PKG_VERSION"));
		write(&dir, &[
			// The ruler: this pool's own seal history, seq → when.
			("pool_seal:auth", NOW - 7200, [10, 800, 3, 30_000, 1]),
			("pool_seal:auth", NOW - 3600, [11, 850, 3, 35_000, 1]),
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			// peer, epoch, build, head high-water, free bytes
			("fed_beacon", NOW - 31, [
				fed::node_id("kilim"),
				48,
				build,
				12,
				8,
			]),
			("fed_beacon", NOW - 30, [
				fed::node_id("ravok"),
				48,
				build,
				10,
				9,
			]),
		]);

		let s = read_at(&dir);
		let kilim = &s.replicas[0];
		assert_eq!(kilim.node, "kilim");
		assert!(kilim.current, "it holds our newest seal");
		assert_eq!(kilim.behind_secs, 0);

		let ravok = &s.replicas[1];
		assert_eq!(ravok.node, "ravok");
		assert!(!ravok.current);
		assert_eq!(
			ravok.behind_secs, 7200,
			"it stops at seq 10, which this pool sealed two hours ago"
		);
		assert!(!ravok.down, "behind is not the same as gone");

		assert_eq!(s.state, State::Amber, "{:?}", s.reasons);
		let why = s.reasons.join(" ");
		assert!(why.contains("ravok is 2 hour(s) behind your log"), "{why}");
		assert!(
			!why.contains("kilim"),
			"a current replica says nothing: {why}"
		);
	}

	/// The currency sentence names the log the gap is on — this box's, the
	/// one author the beacon row can name. Per-author marks are Wave 2's;
	/// until then the screen says "your log", never a bare "behind".
	#[test]
	fn replica_currency_names_the_log_the_gap_is_on() {
		let dir = test_db();
		let build = version_number(env!("CARGO_PKG_VERSION"));
		write(&dir, &[
			// The ruler: this pool's own seal history, seq → when.
			("pool_seal:auth", NOW - 7200, [10, 800, 3, 30_000, 1]),
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			// peer, epoch, build, head high-water, free bytes
			("fed_beacon", NOW - 30, [
				fed::node_id("tuvok"),
				48,
				build,
				10,
				8,
			]),
		]);

		let s = read_at(&dir);
		let why = s.reasons.join(" ");
		assert!(
			why.contains("tuvok is 2 hour(s) behind your log"),
			"the gap says whose log it is on: {why}"
		);
		assert!(
			!why.contains("tuvok is behind"),
			"'behind' is never left bare: {why}"
		);
	}

	/// K-health counts **households**, never boxes and never "nodes": the
	/// count is households enrolled to spread across, which is the whole
	/// two-households honesty line.
	#[test]
	fn k_health_says_households_never_nodes() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			// checked, below policy, worst copies, wanted, households
			("fed_k_health", NOW - 60, [900, 700, 2, 2, 3]),
		]);

		let s = read_at(&dir);
		let k = s.k_health.as_ref().expect("a standing pass");
		assert_eq!(k.households, 3, "the column is households, not boxes");
		let why = s.reasons.join(" ");
		assert!(
			why.contains("households that should hold them"),
			"the sentence counts households: {why}"
		);
		assert!(
			!why.contains("node"),
			"no reason calls a box or a household a node: {why}"
		);
	}

	/// A peer whose copy is current says nothing at all.
	#[test]
	fn a_current_replica_is_green() {
		let dir = test_db();
		let build = version_number(env!("CARGO_PKG_VERSION"));
		write(&dir, &[
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			("fed_beacon", NOW - 30, [
				fed::node_id("kilim"),
				48,
				build,
				12,
				8,
			]),
		]);

		let s = read_at(&dir);
		assert_eq!(s.state, State::Green, "{:?}", s.reasons);
		assert!(s.replicas[0].current);
	}

	/// Silence past the liveness window is a peer that is down — whether or
	/// not anybody got to write the record saying so.
	#[test]
	fn a_peer_that_stopped_beaconing_is_down_after_the_window() {
		let dir = test_db();
		let build = version_number(env!("CARGO_PKG_VERSION"));
		let silent = fed::PEER_DOWN_SECS + 480;
		write(&dir, &[
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			("fed_beacon", NOW - silent, [
				fed::node_id("tuvok"),
				48,
				build,
				12,
				8,
			]),
		]);

		let s = read_at(&dir);
		let tuvok = &s.replicas[0];
		assert!(tuvok.down, "silent for {silent}s");
		assert_eq!(tuvok.silent_secs, silent);
		assert_eq!(s.state, State::Amber, "{:?}", s.reasons);
		let why = s.reasons.join(" ");
		assert!(
			why.contains("tuvok hasn't checked in for 10 minute(s)"),
			"{why}"
		);
		assert!(
			why.contains("isn't online"),
			"down is a household off, not data lost: {why}"
		);
	}

	/// One beacon inside the window is not down, so the window is a window
	/// and not "anything older than the last one".
	#[test]
	fn a_peer_inside_the_liveness_window_is_not_down() {
		let dir = test_db();
		let build = version_number(env!("CARGO_PKG_VERSION"));
		write(&dir, &[
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			("fed_beacon", NOW - (fed::PEER_DOWN_SECS - 1), [
				fed::node_id("tuvok"),
				48,
				build,
				12,
				8,
			]),
		]);

		assert!(!read_at(&dir).replicas[0].down);
	}

	/// A peer nobody has heard from since before this log started is still a
	/// row: `fed_peer_down` is the account that survives into a merged log.
	#[test]
	fn a_peer_known_only_from_its_down_record_still_shows() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			// peer, last beacon heard, seconds silent, its epoch, its build
			("fed_peer_down", NOW - 60, [
				fed::node_id("tuvok"),
				NOW - 7200,
				7140,
				47,
				4002,
			]),
		]);

		let s = read_at(&dir);
		let tuvok = &s.replicas[0];
		assert_eq!(tuvok.node, "tuvok");
		assert!(tuvok.down);
		assert_eq!(tuvok.silent_secs, 7200);
		assert_eq!(tuvok.build, "0.4.2");
		assert_eq!(s.state, State::Amber, "{:?}", s.reasons);
	}

	/// Build skew is visible, sayable, and never red — the release wave
	/// promotes one box at a time, so a version apart is what a working
	/// update looks like from the middle.
	#[test]
	fn build_skew_is_visible_and_never_red() {
		let dir = test_db();
		write(&dir, &[
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			// One ahead of us, one behind: both directions, one column.
			("fed_beacon", NOW - 31, [
				fed::node_id("kilim"),
				48,
				version_number("999.0.0"),
				12,
				8,
			]),
			("fed_beacon", NOW - 30, [
				fed::node_id("ravok"),
				48,
				version_number("0.0.1"),
				12,
				9,
			]),
		]);

		let s = read_at(&dir);
		assert_eq!(s.state, State::Amber, "never red: {:?}", s.reasons);
		let b = s.builds.unwrap();
		assert_eq!(b.newest, "999.0.0");
		assert_eq!(b.behind, vec!["ravok".to_string()]);
		assert!(b.local_behind, "this process is behind kilim too");
		assert_eq!(b.peers.get("kilim").unwrap(), "999.0.0");
		let why = s.reasons.join(" ");
		assert!(why.contains("aren't all on the same version"), "{why}");
		assert!(
			why.contains("normal for an hour after a release"),
			"informational, not alarming: {why}"
		);
	}

	/// Every box on the same build says nothing.
	#[test]
	fn no_build_skew_is_green() {
		let dir = test_db();
		let build = version_number(env!("CARGO_PKG_VERSION"));
		write(&dir, &[
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("pool_scrub", NOW - 3600, [900, 5_000_000, 0, 4, 0]),
			("fed_beacon", NOW - 30, [
				fed::node_id("kilim"),
				48,
				build,
				12,
				8,
			]),
		]);

		let s = read_at(&dir);
		assert_eq!(s.state, State::Green, "{:?}", s.reasons);
		assert!(!s.builds.unwrap().skewed());
	}

	/// What `talebox status` prints, from the same merged records the screen
	/// reads — one view, not two.
	#[test]
	fn the_status_block_answers_is_my_replica_current() {
		let dir = test_db();
		let build = version_number(env!("CARGO_PKG_VERSION"));
		write(&dir, &[
			("pool_seal:auth", NOW - 7200, [10, 800, 3, 30_000, 1]),
			("pool_seal:auth", NOW - 30, [12, 900, 3, 40_000, 1]),
			("fed_epoch", NOW - 600, [
				fed::node_id("kilim"),
				48,
				47,
				1,
				0,
			]),
			("fed_sync", NOW - 25, [fed::node_id("kilim"), 48, 3, 2, 900]),
			("fed_beacon", NOW - 30, [
				fed::node_id("kilim"),
				48,
				build,
				10,
				812_000_000_000,
			]),
			("fed_fence", NOW - 90, [fed::node_id("ravok"), 48, 4, 0, 0]),
		]);

		let status = fed::status(&DatabaseReader::new(&dir).unwrap(), NOW);
		assert_eq!(status.seq, 12);
		assert_eq!(status.epoch, 48);
		assert_eq!(status.stale().len(), 1);
		assert_eq!(status.peers[0].synced_at, Some(NOW - 25));
		assert_eq!(status.fence.as_ref().unwrap().owner, "ravok");

		let printed = status.to_string();
		assert!(printed.contains("doc epoch 48"), "{printed}");
		assert!(printed.contains("local head 12"), "{printed}");
		assert!(printed.contains("kilim"), "{printed}");
		assert!(printed.contains("2 hour(s) behind"), "{printed}");
		assert!(printed.contains("812.0 GB free"), "{printed}");
		assert!(printed.contains("ravok holds the pen"), "{printed}");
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

	/// The disk row is the one vital vreji keeps, and "am I running out"
	/// needs yesterday's number — so it is sampled as well as rendered.
	#[test]
	fn the_sampler_writes_the_disk_down() {
		let since = common::test_env::log_db_since();
		common::sonnerie::init();
		sample_disk();

		let v = common::test_env::node_logged_since(NODE_DISK, since);
		let Some(sample) = v.last() else {
			// A box with no `df` gets an honest nothing, here as on the screen.
			assert!(
				disk(POOL_FOLDER.as_str()).is_none(),
				"df answered, the sampler didn't"
			);
			return;
		};
		assert!(sample[1] > 0, "a total of zero is not a filesystem");
		assert!(
			sample[0] <= sample[1],
			"free never exceeds total: {sample:?}"
		);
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

		let keeper = claims(|c| {
			c.user = "john".into();
			c.role = auth::user::Role::Super;
		});
		assert!(
			safety(Extension(keeper)).await.is_ok(),
			"the keeper of the box browsing the front door still sees it"
		);

		// The half that changed: a grant is a grant, and an admin holds
		// exactly the ones somebody wrote down (docs/auth_super.md,
		// Decision 2). The box's health is the box's business.
		let admin = claims(|c| {
			c.user = "anna".into();
			c.role = auth::user::Role::Admin;
		});
		assert!(
			safety(Extension(admin)).await.is_err(),
			"an admin has no ambient status:read"
		);
	}

	// VREJI-1: the screen's one history read is bounded, its work is
	// off the runtime, and a poll inside the TTL costs nothing.

	/// The seal ruler is the one history the screen holds: a window's
	/// worth (`fed::HISTORY_WINDOW_SECS`), not everything ever sealed.
	/// The newest record under a key is found without holding any.
	#[test]
	fn the_history_read_is_bounded_to_the_window() {
		let dir = test_db();
		let now = SECS_IN_DAY * 400;
		let since = now - fed::HISTORY_WINDOW_SECS;
		write(&dir, &[
			("pool_seal:auth", since - SECS_IN_DAY * 200, [
				1, 100, 1, 1000, 1,
			]),
			("pool_seal:auth", since - SECS_IN_DAY, [2, 100, 1, 1000, 1]),
			("pool_seal:auth", since - 1, [3, 100, 1, 1000, 1]),
			("pool_seal:auth", since, [4, 100, 1, 1000, 1]),
			("pool_seal:auth", now - 3600, [5, 100, 1, 1000, 1]),
		]);
		let db = DatabaseReader::new(&dir).unwrap();
		let seals = fed::Family::of("pool_seal:");
		let window = seals.since(&db, since);
		assert_eq!(
			window.iter().map(|(_, _, v)| v[0]).collect::<Vec<_>>(),
			vec![4, 5],
			"only the window, oldest first"
		);
		assert_eq!(seals.newest(&db).map(|(_, _, v)| v[0]), Some(5));
	}

	/// …and a box that hasn't sealed inside the window still has its
	/// head, and a peer behind that head is still behind — by at least
	/// the head's age.
	#[test]
	fn a_head_older_than_the_window_still_counts() {
		let dir = test_db();
		let now = SECS_IN_DAY * 400;
		let sealed = now - fed::HISTORY_WINDOW_SECS - SECS_IN_DAY;
		let build = version_number(env!("CARGO_PKG_VERSION"));
		write(&dir, &[
			("pool_seal:auth", sealed - 3600, [11, 100, 1, 1000, 1]),
			("pool_seal:auth", sealed, [12, 100, 1, 1000, 1]),
			("fed_beacon", now - 30, [
				fed::node_id("kilim"),
				48,
				build,
				10,
				8,
			]),
		]);
		let status = fed::status(&DatabaseReader::new(&dir).unwrap(), now);
		assert_eq!(status.seq, 12, "the head is the head, whatever its age");
		let kilim = &status.peers[0];
		assert!(!kilim.current);
		assert!(
			kilim.behind_secs >= now - sealed,
			"behind by at least our newest seal's age: {}",
			kilim.behind_secs
		);
	}

	/// A log folder that isn't there — deleted from under a running box —
	/// answers an error, where the handler used to panic its task.
	#[test]
	fn a_missing_log_is_an_error_not_a_panic() {
		let dir = test_db();
		let missing = dir.join("gone");
		let err = screen(&missing, NOW).expect_err("no log, no screen");
		assert!(
			matches!(err, DbError::Custom(_)),
			"a 500, not a 403: {err:?}"
		);
	}

	/// Two polls inside the TTL do the work once; a failed one is retried.
	#[test]
	fn the_screen_is_computed_once_per_ttl() {
		let cache: LockedAtomic<Option<(u64, Value)>> = Arc::new(RwLock::new(None));
		let computed = std::cell::Cell::new(0u32);
		let ask = |now: u64| {
			cached(&cache, now, || {
				computed.set(computed.get() + 1);
				Ok(serde_json::json!({ "n": computed.get() }))
			})
		};
		assert_eq!(ask(100).unwrap()["n"], 1);
		assert_eq!(
			ask(100 + SCREEN_TTL_SECS - 1).unwrap()["n"],
			1,
			"inside the TTL the first answer is served again"
		);
		assert_eq!(computed.get(), 1);
		assert_eq!(
			ask(100 + SCREEN_TTL_SECS).unwrap()["n"],
			2,
			"past it, computed again"
		);

		// An error isn't remembered: the next poll gets to try
		assert!(cached(&cache, 1000, || Err(DbError::from("no log"))).is_err());
		assert_eq!(ask(1000).unwrap()["n"], 3);
		assert_eq!(ask(1001).unwrap()["n"], 3, "…and its answer is kept");
	}
}
