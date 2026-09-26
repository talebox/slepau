//! `dacru watch` — continuous mode (docs/anchor.md M7): the batch
//! ceremony becomes standing sync. New and changed files in registered
//! folders flow through the same pipeline as `ingest` — hash → have →
//! blobs → tree upsert — receipted per batch in one rolling, dated file.
//!
//! A poll watcher, on purpose: `notify`/inotify isn't a workspace dep,
//! and a poll is honestly fine at household scale — the manifest makes a
//! rescan cheap (unchanged `(size, mtime)` re-hashes nothing), so a pass
//! over a quiet folder is one stat walk. The poll interval *is* the
//! debounce: a file mid-copy is picked up whole next pass, and a partial
//! that slipped through heals itself — content addressing makes the next
//! upsert land on the finished hash. inotify is the named upgrade, when
//! the workspace grows the dep.
//!
//! **A pass over a quiet folder writes nothing.** It used to rewrite the
//! manifest and the receipt every minute forever, whether anything had
//! changed or not, and re-`du` every named skip dir to put the same number
//! back in the same line (P7). The manifest's fingerprint decides now: same
//! rows, no write; and the weight of a folder we go around is remembered by
//! `(dev, ino, mtime)` across passes.
//!
//! **A batch is sent until the node took it.** The manifest records
//! what's hashed; a mark beside it (`sent.txt`, the manifest's
//! fingerprint) records what the node last took whole, and it moves
//! only after the send answered. A pass sends while the two differ —
//! quiet folder or not — so a wire that failed on the pass that saw new
//! files comes back for them next pass, not at the next unrelated
//! change (robustness 2026-09-06 DACRU-6). A *refusal* holds the mark
//! still too: what stayed home is answered for again every pass — up
//! front through `send::SendGate` when the door's no was "too big",
//! never with another read of the bytes — so the receipts and `dacru
//! status` keep naming it, and `watch --once` exits nonzero over it.
//!
//! **Deletions are recorded, never propagated.** The attic keeps: a file
//! gone from a watched folder means "this machine no longer holds it",
//! not "erase it from my node" — the rolling receipt notes it, the tree
//! entry stays. An adopted folder needs no watcher at all: it is a
//! window into the mount, and the mount journals its writes live.
//!
//! **The walls are resolved every pass.** They used to be found once,
//! before the loop, so a mount started (or a folder adopted) an hour into
//! a run was not a wall — and the walk crossed into the live mount and
//! re-ingested the node's own render of the home until somebody restarted
//! it (R5).

use std::{
	collections::HashMap,
	fs,
	path::{Path, PathBuf},
	time::Duration,
};

use client::secret::TokenStore;
use serde::{Deserialize, Serialize};

use crate::{
	atomic, clock, fmt,
	ingest::{self, Outcome},
	manifest, paths, receipt,
	rules::House,
	send, session,
	walk::Ground,
};

/// The folders `dacru watch` remembers.
pub fn registered(data: &Path) -> Vec<PathBuf> {
	fs::read_to_string(paths::watch_registry(data))
		.ok()
		.and_then(|v| serde_json::from_str::<Vec<String>>(&v).ok())
		.unwrap_or_default()
		.into_iter()
		.map(PathBuf::from)
		.collect()
}

/// Remembers `dirs` for the next run — canonical, deduped.
///
/// Canonical, not merely absolute (C2): `ingest` canonicalizes, so a
/// symlinked route registered here used to give the same folder a second
/// `out_key` — a second manifest, a second set of hashes, everything filed
/// twice. A folder that isn't there yet keeps its absolute spelling, so
/// `dacru watch /media/usb/Photos` can be registered before the drive is
/// plugged in.
pub fn register(data: &Path, dirs: &[PathBuf]) -> std::io::Result<()> {
	let mut all: Vec<String> = registered(data)
		.iter()
		.map(|p| p.to_string_lossy().into_owned())
		.collect();
	for dir in dirs {
		let at = match dir.canonicalize() {
			Ok(at) => at,
			Err(_) => std::path::absolute(dir)?,
		};
		let at = at.to_string_lossy().into_owned();
		if !all.contains(&at) {
			all.push(at);
		}
	}
	fs::create_dir_all(data)?;
	atomic::write(
		&paths::watch_registry(data),
		serde_json::to_string_pretty(&all)?.as_bytes(),
	)
}

/// The one line `dacru status` reads: how many folders, when the last
/// sync was, how much flowed today — and what didn't.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq, Eq)]
pub struct WatchStatus {
	pub watching: usize,
	/// Unix seconds of the last completed pass
	pub last_sync: u64,
	/// Which civil day `files_today` counts for
	pub day: String,
	pub files_today: u64,
	/// Blobs the node refused on the last pass — still home, named in the
	/// receipts.
	pub left_home: usize,
}

pub fn status_of(data: &Path) -> Option<WatchStatus> {
	serde_json::from_str(&fs::read_to_string(paths::watch_status(data)).ok()?).ok()
}

fn bump_status(data: &Path, watching: usize, files: u64, left_home: usize, now: u64) {
	let today = clock::day(now);
	let mut s = status_of(data).unwrap_or_default();
	if s.day != today {
		s.day = today;
		s.files_today = 0;
	}
	s.watching = watching;
	s.last_sync = now;
	s.files_today += files;
	// The last pass's count, not a sum: what is left home right now
	s.left_home = left_home;
	if let Ok(text) = serde_json::to_string(&s) {
		fs::create_dir_all(data).ok();
		atomic::write(&paths::watch_status(data), text.as_bytes()).ok();
	}
}

/// What one look at one folder found and did.
#[derive(Debug)]
pub(crate) struct DirOutcome {
	/// Files whose content changed since the last pass (new or edited)
	pub(crate) changed: usize,
	/// Blobs that actually crossed the wire
	pub(crate) sent: usize,
	/// Paths gone since the last pass — receipted, never propagated
	pub(crate) deleted: Vec<String>,
	/// Blobs the node refused this pass — still home, named in the receipts
	pub(crate) refused: usize,
}

/// What the wire half of a pass answered for one folder — the seam
/// between [`pass_dir`] and `send::send`: the CLI's closure runs the
/// wire, a test's fakes it.
pub(crate) struct SendReport {
	/// Blobs the node acknowledged — what crossed, never the plan
	pub(crate) sent: usize,
	/// What stayed home: `(rel path, why)`, receipt-ready
	pub(crate) refused: Vec<(String, String)>,
}

impl SendReport {
	/// The wire's numbers with the hashes turned back into paths — the
	/// receipts speak paths, because people read them.
	///
	/// The path is the *first* one that carries the hash (C5), which is the
	/// one the send offered: two identical files are one upload, and naming
	/// the other copy in the refusal only puzzles the reader.
	fn of(rows: &[manifest::Row], stats: send::SendStats) -> Self {
		let rel = manifest::path_of(rows);
		SendReport {
			sent: stats.sent,
			refused: stats
				.refused
				.into_iter()
				.map(|r| {
					let path = rel.get(r.hash.as_str()).unwrap_or(&"?");
					((*path).to_string(), r.why)
				})
				.collect(),
		}
	}
}

/// One look at one folder: rescan, diff against the previous manifest,
/// send what the node hasn't taken, receipt the batch. `first` forces
/// one sync so a run always starts honest; past that a pass sends while
/// the manifest and the sent mark differ — a send that failed goes again
/// next pass, quiet folder or not. `run` is this cycle's id — one for
/// every folder of the pass, on the wire and in the receipt. `send` is
/// the seam — the wire in the CLI, a closure in the tests.
///
/// The folder's manifest is read (and parsed) exactly once per pass, by
/// the walk itself: the deletion diff and the send both come off the rows
/// it answers with. It used to be read four times, twice under two
/// different bad-line policies (P7, D6).
pub(crate) fn pass_dir(
	data: &Path,
	root: &Path,
	first: bool,
	run: &str,
	ground: &mut Ground,
	send: &mut dyn FnMut(&Outcome) -> Result<SendReport, String>,
) -> Result<DirOutcome, String> {
	let key = manifest::out_key(root);
	let outcome = ingest::ingest(root, &paths::ingest_dir(data, &key), false, None, ground)
		.map_err(|err| format!("couldn't read the folder: {err}"))?;
	let deleted = outcome.gone.clone();
	let changed = outcome.hashed;
	// The mark moves only once the node took a batch: while the manifest
	// and the mark differ, something hashed hasn't been sent, and this
	// pass sends it — a change, a deletion, or a send that failed
	let mark_at = paths::watch_sent(data, &key);
	let pending =
		fs::read_to_string(&mark_at).ok().as_deref() != Some(outcome.fingerprint.as_str());
	let mut sent = 0;
	let mut refused: Vec<(String, String)> = Vec::new();
	if first || pending {
		let report = send(&outcome)?;
		sent = report.sent;
		refused = report.refused;
		// The mark records what the node took *whole*: a refusal keeps the
		// folder pending, so every pass answers again for what stayed home
		// (the send gate keeps that cheap) and the receipts stay honest
		if refused.is_empty() {
			// Best-effort: a mark that didn't land costs one more send,
			// and the have-protocol makes that cheap
			atomic::write(&mark_at, outcome.fingerprint.as_bytes()).ok();
		}
	}
	if (changed > 0 || sent > 0 || !deleted.is_empty() || !refused.is_empty())
		&& let Err(err) = receipt(data, root, run, changed, sent, &deleted, &refused)
	{
		println!("Couldn't write down that pass ({err}) — the files still went.");
	}
	Ok(DirOutcome {
		changed,
		sent,
		deleted,
		refused: refused.len(),
	})
}

/// One dated batch in the rolling receipt: a `sync` line (ending in the
/// cycle's `run=` id), then one `deleted` line per path that left this
/// machine — the attic keeps — and one `refused` line per blob the node
/// wouldn't take, with its why. The lines themselves are
/// [`crate::receipt`]'s, so every path in them is escaped (R23).
fn receipt(
	data: &Path,
	root: &Path,
	run: &str,
	changed: usize,
	sent: usize,
	deleted: &[String],
	refused: &[(String, String)],
) -> std::io::Result<()> {
	let stamp = clock::date_time(clock::now_secs());
	let mut lines = vec![receipt::synced(
		&stamp,
		root,
		changed,
		sent,
		deleted.len(),
		refused.len(),
		run,
	)];
	lines.extend(
		deleted
			.iter()
			.map(|rel| receipt::deleted_pass(&stamp, root, rel)),
	);
	lines.extend(
		refused
			.iter()
			.map(|(rel, why)| receipt::refused_pass(&stamp, root, rel, why)),
	);
	receipt::append(&paths::watch_receipt(data), &lines)
}

/// What one pass over every folder amounted to — the numbers `run`'s
/// status bump and `--once` exit read.
pub(crate) struct PassSummary {
	/// Files that flowed, for the day's count
	pub(crate) flowed: u64,
	/// Blobs refused across the folders — what status calls left home
	pub(crate) left_home: usize,
	/// A folder that couldn't be looked at, or whose send never answered
	pub(crate) errored: bool,
}

impl PassSummary {
	/// `watch --once`'s answer, honest like `send::run`'s: nonzero when a
	/// folder errored or anything stayed home this pass.
	pub(crate) fn exit_code(&self) -> i32 { i32::from(self.errored || self.left_home > 0) }
}

/// One pass over every folder — the loop body of [`run`], factored out so
/// the exit rules can be tested with a closure for the wire. Prints the
/// per-folder lines; refused blobs aren't "up", their own line and the
/// receipts already say where they are.
pub(crate) fn pass_all(
	data: &Path,
	list: &[PathBuf],
	first: bool,
	run: &str,
	ground: &mut Ground,
	send: &mut dyn FnMut(&Path, &Outcome) -> Result<SendReport, String>,
) -> PassSummary {
	let mut pass = PassSummary {
		flowed: 0,
		left_home: 0,
		errored: false,
	};
	for root in list {
		match pass_dir(data, root, first, run, ground, &mut |o| send(root, o)) {
			Ok(d) => {
				let up = d.changed.saturating_sub(d.refused);
				pass.flowed += up.max(d.sent) as u64;
				pass.left_home += d.refused;
				if up > 0 {
					match up - d.sent.min(up) {
						0 => println!("{}: {} files up.", root.display(), fmt::count(up)),
						known => println!(
							"{}: {} files up — {} already there.",
							root.display(),
							fmt::count(up),
							fmt::count(known)
						),
					}
				} else if d.sent > 0 {
					// Nothing new this pass: these were hashed before and
					// held back by a send that failed (or a run that ended)
					println!(
						"{}: {} files up — the ones that were waiting.",
						root.display(),
						fmt::count(d.sent)
					);
				}
				if !d.deleted.is_empty() {
					println!(
						"{}: noted {} deletions — your node keeps its copies.",
						root.display(),
						fmt::count(d.deleted.len())
					);
				}
			},
			Err(why) => {
				pass.errored = true;
				println!(
					"Couldn't look at {}: {why} — next pass will try again.",
					root.display()
				);
			},
		}
	}
	pass
}

/// A cycle's closing move: the rolling receipt converges — the cycle's own
/// account of what crossed and what stayed home — and then the run's end is
/// announced. `converge` is the wire's seam (the real call in [`run`], a
/// closure in the tests), and it goes first because the end must be the
/// run's last word: a later call carrying the run's id re-opens it
/// (`slepau/kurji/src/db/plans.rs`'s `note_run_call`).
///
/// Only a cycle that carried something *and* reached its end honestly
/// closes: a quiet cycle has no lines and nothing to file, and a cycle a
/// folder's error cut short did not reach its end — its lease converges to
/// `stopped`, which is the honest word. Like the one-shot verb's
/// convergence (`send::run`), this is best-effort: a receipt that couldn't
/// cross is said out loud and the end still goes — the bytes are safe on
/// this machine, and the next pass that carries something converges them
/// then.
///
/// Returns whether the cycle closed.
fn close_cycle(
	pass: &PassSummary,
	receipt: &Path,
	converge: &mut dyn FnMut(&Path) -> Result<(), String>,
	end: &mut dyn FnMut(),
) -> bool {
	if pass.flowed == 0 || pass.errored {
		return false;
	}
	if let Err(why) = converge(receipt) {
		println!(
			"Couldn't file the receipt on your node ({why}) — it's still at {}.",
			receipt.display()
		);
	}
	end();
	true
}

/// The rolling receipt's name in the node's audit trail
/// (`hosts/<host>/.receipts/<key>.txt`). No root names it — it spans every
/// folder the watcher walks — so it is keyed on its own file, in
/// [`manifest::out_key`]'s spelling: a name for humans, a path hash for
/// uniqueness, so two data dirs' receipts never share one pointer. The
/// name is fixed and the extension left off — the entry is already a
/// `.txt`, and `out_key` on the filename would read `watch-receipt.txt_…`.
pub(crate) fn receipt_key(data: &Path) -> String {
	let at = paths::watch_receipt(data);
	let hex = blake3::hash(at.to_string_lossy().as_bytes()).to_hex();
	format!("watch-receipt_{}", &hex.as_str()[..8])
}

/// Is this folder still one `watch` should look at?
///
/// A window (what `adopt` leaves behind) and a wall are permanent answers
/// — said once, then dropped from this run. A folder that merely isn't
/// there right now is dropped on the first look and *kept* after that: a
/// drive comes back, and the pass's own line says why it couldn't be read.
fn watchable(dir: &Path, house: &House, first: bool) -> bool {
	match fs::symlink_metadata(dir) {
		Ok(md) if md.file_type().is_symlink() => {
			println!(
				"{} is a window now — the mount keeps it synced.",
				dir.display()
			);
			false
		},
		Ok(md) if md.is_dir() => match house.wall_or_within(dir) {
			Some(wall) => {
				println!("{}", wall.itself());
				false
			},
			None => true,
		},
		_ => {
			if first {
				println!("{} isn't there right now — skipping it.", dir.display());
			}
			!first
		},
	}
}

/// `dacru watch [dirs...]` — registers `dirs`, then keeps every
/// registered folder flowing. `once` does one pass and leaves (the
/// scriptable shape); otherwise it stays until Ctrl-C.
pub fn run(data: &Path, dirs: Vec<PathBuf>, every: u64, once: bool) -> i32 {
	if !dirs.is_empty()
		&& let Err(err) = register(data, &dirs)
	{
		eprintln!("Couldn't remember those folders: {err}");
		return 1;
	}
	// The walls, and what we know about the folders we go around. Both are
	// per-pass: the walls are resolved again every time (R5), the folder
	// weights are kept (P7).
	let mut ground = Ground::here(data);
	let mut list = registered(data);
	list.retain(|dir| watchable(dir, ground.house(), true));
	if list.is_empty() {
		println!("Nothing to watch yet — `dacru watch <folder>` to start.");
		return 0;
	}
	let cfg = send::config(crate::door_url(data));
	let rt = session::runtime();
	let Some(mut token) = session_token(data, &cfg, &rt) else {
		eprintln!("{}", fmt::sign_in_line());
		return 1;
	};
	println!(
		"Watching {} — a look every {every}s. Ctrl-C to stop.",
		match list.len() {
			1 => "1 folder".to_string(),
			n => format!("{n} folders"),
		}
	);
	// The rolling receipt's name in the node's audit trail, once — the
	// cycle's closing move files it (see [`close_cycle`])
	let key = receipt_key(data);
	let mut first = true;
	// The door's "too big" is remembered across passes: a capped blob is
	// re-refused by name each pass — receipts and status stay honest —
	// without re-reading gigabytes every minute. A restart is the retry.
	let gate = send::SendGate::new();
	// One warm line per situation, not one per pass: the refusal count
	// last shouted, per folder — the RepoShelf latch, kept across passes
	let mut told: HashMap<PathBuf, usize> = HashMap::new();
	loop {
		// A look every minute for days: the session has to keep itself alive
		// here the way a mount's does, or the third morning refuses everything
		if !first {
			token = session_token(data, &cfg, &rt).unwrap_or(token);
			// A mount that came up, or a folder somebody adopted, since the
			// last look. Both are walls now, and neither was one before (R5).
			ground.reground(data);
			list.retain(|dir| watchable(dir, ground.house(), false));
			if list.is_empty() {
				println!("Nothing left to watch — `dacru watch <folder>` to start again.");
				return 0;
			}
		}
		// One run id per cycle: every folder's calls carry it
		let run = client::batch::run_id();
		// …and one machine identity per cycle, this install's own key
		// (`crate::machine`): the watcher files under the same tree
		// `dacru ingest` does.
		let machine = match crate::machine::identity(data, None, None) {
			Ok(machine) => machine,
			Err(why) => {
				log::warn!("{why} — this pass presents the hostname alone");
				client::batch::Machine::named(session::hostname())
			},
		};
		let mut sender = |root: &Path, o: &Outcome| -> Result<SendReport, String> {
			let stats = rt.block_on(send::send(
				&cfg,
				Some(&token),
				&run,
				root,
				&o.rows,
				false,
				// One run spans every folder and this send is one folder:
				// it cannot state the run's plan, so it states none
				false,
				&gate,
				send::slice_bytes(),
				&machine,
			))?;
			if stats.refused.is_empty() {
				told.remove(root);
			} else {
				if let Err(err) = send::receipt_refusals(&o.receipt, &o.rows, &stats.refused) {
					println!(
						"Couldn't write the refusals into {} ({err}).",
						o.receipt.display()
					);
				}
				if told.get(root) != Some(&stats.refused.len()) {
					println!(
						"Your node refused {} from {} — see {}.",
						fmt::count(stats.refused.len()),
						root.display(),
						o.receipt.display()
					);
					told.insert(root.to_path_buf(), stats.refused.len());
				}
			}
			Ok(SendReport::of(&o.rows, stats))
		};
		let pass = pass_all(data, &list, first, &run, &mut ground, &mut sender);
		// The cycle's end, when it really ended: its rolling receipt is filed
		// on the node and its end is announced — both only for a cycle that
		// carried something and nothing stopped the look (see [`close_cycle`]).
		close_cycle(
			&pass,
			&paths::watch_receipt(data),
			&mut |at| {
				rt.block_on(send::converge_receipt(
					&cfg,
					Some(&token),
					client::batch::Run::of(&run),
					&key,
					at,
					&machine,
				))
			},
			&mut || send::announce_end(&cfg, Some(&token), &run),
		);
		bump_status(
			data,
			list.len(),
			pass.flowed,
			pass.left_home,
			clock::now_secs(),
		);
		first = false;
		if once {
			return pass.exit_code();
		}
		std::thread::sleep(Duration::from_secs(every.max(1)));
	}
}

/// The token to send with, renewed at the home door when it is due
/// (`client::conn::due`) — the one-shot verbs' version of what a mount's
/// session does on its own. `None` when there is no token at all; a
/// renewal that fails leaves the old one, which the node then judges.
pub fn session_token(
	data: &Path,
	cfg: &client::conn::Config,
	rt: &tokio::runtime::Runtime,
) -> Option<String> {
	let (store, token) = session::signed_in(data).ok()?;
	let now = clock::now_secs();
	if !client::conn::due(&token, now) {
		return Some(token);
	}
	let user = client::secret::claims(&token)
		.map(|c| c.user)
		.filter(|u| !u.is_empty())?;
	let key = client::secret::DeviceKey::open(paths::device_key(data)).ok()?;
	match rt.block_on(client::conn::refresh(cfg, &key, &user)) {
		Ok(fresh) => {
			store.set(&fresh).ok();
			Some(fresh)
		},
		Err(reason) => {
			eprintln!(
				"Couldn't renew the session ({reason}) — `dacru login {user}` if sends fail."
			);
			Some(token)
		},
	}
}

#[cfg(test)]
mod tests {
	use std::os::unix::fs::MetadataExt;

	use common::test_env::TmpDir;

	use super::*;
	use crate::door::Door;

	/// The workspace's one guard (docs/dedup_2026-08-30.md 2.16) — this
	/// module's copy kept the folder on panic *silently*; the shared one
	/// announces the kept path for the post-mortem.
	fn tmp_dir(tag: &str) -> TmpDir { TmpDir::new("dacru_watch", tag) }

	/// A house with no walls — most passes here are about the sent mark
	fn nowhere() -> Ground { Ground::of(House::new(Path::new("/nonexistent/dacru"), &[])) }

	/// The Door's script wants `'static` bodies; the hashes are computed.
	/// Leaked, like the Door's own thread — gone with the test process.
	fn leak(s: String) -> &'static str { Box::leak(s.into_boxed_str()) }

	fn put(dir: &Path, rel: &str, contents: &str) {
		let path = dir.join(rel);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(path, contents).unwrap();
	}

	/// Everything crossed, nothing stayed home.
	fn crossed(sent: usize) -> SendReport {
		SendReport {
			sent,
			refused: Vec::new(),
		}
	}

	/// One blob the node wouldn't take, named like the wire would name it.
	fn stayed(sent: usize, rel: &str) -> SendReport {
		SendReport {
			sent,
			refused: vec![(
				rel.to_string(),
				"too big to send in one piece — it stayed home".into(),
			)],
		}
	}

	/// A sender that counts calls and pretends everything crosses.
	fn counting(
		calls: std::rc::Rc<std::cell::Cell<usize>>,
	) -> impl FnMut(&Outcome) -> Result<SendReport, String> {
		move |o: &Outcome| {
			calls.set(calls.get() + 1);
			Ok(crossed(o.hashed))
		}
	}

	/// A cycle's id, as `run` would mint it
	const RUN: &str = "ingest_t1h69s_test00";

	#[test]
	fn a_new_file_flows_and_the_receipt_is_dated() {
		let tmp = tmp_dir("flow");
		let data = tmp.path().join("data");
		let root = tmp.path().join("Inbox");
		put(&root, "one.txt", "one");
		let calls = std::rc::Rc::new(std::cell::Cell::new(0));
		let mut sender = counting(calls.clone());

		// The first pass syncs (and ships the one file)
		let d = pass_dir(&data, &root, true, RUN, &mut nowhere(), &mut sender).unwrap();
		assert_eq!((d.changed, d.sent, d.deleted.len()), (1, 1, 0));

		// A new file arrives: the next pass picks up exactly it
		put(&root, "two.txt", "two");
		let d = pass_dir(&data, &root, false, RUN, &mut nowhere(), &mut sender).unwrap();
		assert_eq!((d.changed, d.sent), (1, 1), "only the newcomer is hashed");
		assert_eq!(calls.get(), 2);

		let receipt = fs::read_to_string(paths::watch_receipt(&data)).unwrap();
		let syncs: Vec<&str> = receipt
			.lines()
			.filter(|l| l.starts_with("sync\t"))
			.collect();
		assert_eq!(syncs.len(), 2, "one dated line per batch");
		assert!(syncs[1].contains("changed=1\tsent=1\tdeleted=0"));
		// Named for its run, so the line matches what the librarian grouped
		assert!(syncs[1].ends_with(&format!("\trun={RUN}")), "{}", syncs[1]);
		// Dated: the second field reads as a civil timestamp
		let stamp = syncs[0].split('\t').nth(1).unwrap();
		assert_eq!(stamp.len(), "2026-08-30 11:42:33".len());
	}

	#[test]
	fn deletions_are_receipted_never_sent() {
		let tmp = tmp_dir("keep");
		let data = tmp.path().join("data");
		let root = tmp.path().join("Docs");
		put(&root, "keep.txt", "keep");
		put(&root, "gone.txt", "gone");
		let calls = std::rc::Rc::new(std::cell::Cell::new(0));
		let mut sender = counting(calls.clone());
		pass_dir(&data, &root, true, RUN, &mut nowhere(), &mut sender).unwrap();

		fs::remove_file(root.join("gone.txt")).unwrap();
		let d = pass_dir(&data, &root, false, RUN, &mut nowhere(), &mut sender).unwrap();
		assert_eq!(d.deleted, vec!["gone.txt".to_string()]);
		assert_eq!(d.changed, 0, "a deletion changes no content");

		let receipt = fs::read_to_string(paths::watch_receipt(&data)).unwrap();
		assert!(
			receipt
				.lines()
				.any(|l| l.starts_with("deleted\t") && l.ends_with("\tgone.txt")),
			"the receipt names what left this machine"
		);
	}

	#[test]
	fn a_quiet_pass_sends_nothing() {
		let tmp = tmp_dir("quiet");
		let data = tmp.path().join("data");
		let root = tmp.path().join("Still");
		put(&root, "same.txt", "same");
		let calls = std::rc::Rc::new(std::cell::Cell::new(0));
		let mut sender = counting(calls.clone());
		pass_dir(&data, &root, true, RUN, &mut nowhere(), &mut sender).unwrap();
		assert_eq!(calls.get(), 1);
		// Nothing moved: the wire stays quiet and the receipt grows nothing
		let before = fs::read_to_string(paths::watch_receipt(&data)).unwrap();
		let d = pass_dir(&data, &root, false, RUN, &mut nowhere(), &mut sender).unwrap();
		assert_eq!((d.changed, d.sent), (0, 0));
		assert_eq!(calls.get(), 1, "no changes, no send");
		assert_eq!(
			fs::read_to_string(paths::watch_receipt(&data)).unwrap(),
			before
		);
	}

	/// P7: a pass over a quiet folder used to rewrite the manifest *and*
	/// the folder receipt, every minute, forever — and re-`du` every named
	/// skip dir to put the same number back in the same line. Nothing is
	/// touched now, which the inodes prove: an atomic write always lands a
	/// new one.
	#[test]
	fn a_quiet_pass_writes_nothing_at_all() {
		let tmp = tmp_dir("untouched");
		let data = tmp.path().join("data");
		let root = tmp.path().join("Home");
		put(&root, "notes.txt", "mine");
		put(&root, "site/node_modules/x.js", "rebuildable");
		let mut ground = nowhere();
		let mut sender = |o: &Outcome| Ok::<SendReport, String>(crossed(o.hashed));
		let d = pass_dir(&data, &root, true, RUN, &mut ground, &mut sender).unwrap();
		assert_eq!(d.changed, 1);

		let key = manifest::out_key(&root);
		let files = [
			paths::ingest_manifest(&data, &key),
			paths::ingest_receipt(&data, &key),
			paths::watch_sent(&data, &key),
		];
		let stamps = |files: &[PathBuf]| -> Vec<(u64, u64)> {
			files
				.iter()
				.map(|at| {
					let md = fs::metadata(at).unwrap();
					(md.ino(), crate::hashing::mtime_ns(&md))
				})
				.collect()
		};
		let before = stamps(&files);

		// Two more passes, nothing changed in the folder
		for _ in 0..2 {
			let d = pass_dir(&data, &root, false, RUN, &mut ground, &mut sender).unwrap();
			assert_eq!((d.changed, d.sent), (0, 0));
		}
		assert_eq!(stamps(&files), before, "a quiet pass rewrote something");

		// And a real change still lands, so this isn't a cache that lies
		put(&root, "notes.txt", "mine, edited");
		let d = pass_dir(&data, &root, false, RUN, &mut ground, &mut sender).unwrap();
		assert_eq!((d.changed, d.sent), (1, 1));
		assert_ne!(stamps(&files), before);
	}

	#[test]
	fn a_send_that_failed_goes_again_on_the_next_quiet_pass() {
		let tmp = tmp_dir("retry");
		let data = tmp.path().join("data");
		let root = tmp.path().join("Inbox");
		put(&root, "one.txt", "one");
		let calls = std::rc::Rc::new(std::cell::Cell::new(0));
		pass_dir(
			&data,
			&root,
			true,
			RUN,
			&mut nowhere(),
			&mut counting(calls.clone()),
		)
		.unwrap();
		assert_eq!(calls.get(), 1);

		// A newcomer, and the wire is down for the very pass that saw it
		put(&root, "two.txt", "two");
		let mut down =
			|_: &Outcome| Err::<SendReport, String>("your node didn't answer".into());
		let why = pass_dir(&data, &root, false, RUN, &mut nowhere(), &mut down).unwrap_err();
		assert_eq!(why, "your node didn't answer");

		// The folder stays quiet — the newcomer still has to go
		let mut wire = |_: &Outcome| Ok::<SendReport, String>(crossed(1));
		let d = pass_dir(&data, &root, false, RUN, &mut nowhere(), &mut wire).unwrap();
		assert_eq!(
			(d.changed, d.sent),
			(0, 1),
			"nothing new to hash, and the held file crosses"
		);
		let receipt = fs::read_to_string(paths::watch_receipt(&data)).unwrap();
		assert!(
			receipt
				.lines()
				.any(|l| l.starts_with("sync\t") && l.contains("\tchanged=0\tsent=1\t")),
			"the batch that finally went is receipted: {receipt}"
		);

		// Once it went, a quiet pass is quiet again
		let again = std::rc::Rc::new(std::cell::Cell::new(0));
		pass_dir(
			&data,
			&root,
			false,
			RUN,
			&mut nowhere(),
			&mut counting(again.clone()),
		)
		.unwrap();
		assert_eq!(again.get(), 0, "sent up to here — nothing left to retry");
	}

	/// A refused blob keeps the folder pending: the next pass answers for
	/// it again (quiet folder or not), the rolling receipt says `refused=`
	/// and names the path like a deletion, and the mark moves only once the
	/// node takes the batch whole.
	#[test]
	fn a_refusal_keeps_the_folder_pending_and_the_receipt_names_it() {
		let tmp = tmp_dir("refused");
		let data = tmp.path().join("data");
		let root = tmp.path().join("Movies");
		put(&root, "big.mkv", "MOVIE");
		put(&root, "notes.txt", "words");
		let why = "too big to send in one piece — it stayed home";

		let mut refusing = |_: &Outcome| Ok::<SendReport, String>(stayed(1, "big.mkv"));
		let d = pass_dir(&data, &root, true, RUN, &mut nowhere(), &mut refusing).unwrap();
		assert_eq!((d.changed, d.sent, d.refused), (2, 1, 1));
		let receipt = fs::read_to_string(paths::watch_receipt(&data)).unwrap();
		assert!(
			receipt.lines().any(|l| l.starts_with("sync\t")
				&& l.contains("\tchanged=2\tsent=1\tdeleted=0\trefused=1\t")),
			"the sync line confesses what stayed home: {receipt}"
		);
		assert!(
			receipt
				.lines()
				.any(|l| l.starts_with("refused\t") && l.ends_with(&format!("\tbig.mkv\t{why}"))),
			"…and names it, like a deletion: {receipt}"
		);

		// The folder is quiet, but the mark didn't move: the next pass
		// answers again for the one still home — receipted again, too
		let mut still = |_: &Outcome| Ok::<SendReport, String>(stayed(0, "big.mkv"));
		let d = pass_dir(&data, &root, false, RUN, &mut nowhere(), &mut still).unwrap();
		assert_eq!(
			(d.changed, d.sent, d.refused),
			(0, 0, 1),
			"re-refused, not forgotten"
		);
		let receipt = fs::read_to_string(paths::watch_receipt(&data)).unwrap();
		assert!(
			receipt.lines().any(|l| l.starts_with("sync\t")
				&& l.contains("\tchanged=0\tsent=0\tdeleted=0\trefused=1\t")),
			"a gated pass still writes its line: {receipt}"
		);

		// The node finally takes it whole: the mark moves…
		let mut taken = |_: &Outcome| Ok::<SendReport, String>(crossed(1));
		let d = pass_dir(&data, &root, false, RUN, &mut nowhere(), &mut taken).unwrap();
		assert_eq!((d.sent, d.refused), (1, 0));

		// …and the next quiet pass is truly quiet
		let calls = std::rc::Rc::new(std::cell::Cell::new(0));
		pass_dir(
			&data,
			&root,
			false,
			RUN,
			&mut nowhere(),
			&mut counting(calls.clone()),
		)
		.unwrap();
		assert_eq!(calls.get(), 0, "taken whole — nothing left to answer for");
	}

	/// `receipt.txt` converges: a rescan that finds anything different
	/// rewrites it whole, which wipes appended refusal lines — and the
	/// re-refusal re-appends them, every pass. One line, not a growing
	/// pile, and never a silent absence.
	#[test]
	fn the_folder_receipt_regains_its_refusal_lines_each_pass() {
		let tmp = tmp_dir("receipt_cycle");
		let data = tmp.path().join("data");
		let root = tmp.path().join("Movies");
		put(&root, "big.mkv", "MOVIE");
		let hash = blake3::hash(b"MOVIE").to_hex().to_string();
		let why = "too big to send in one piece — it stayed home";
		// The real sender's moves: append the refusals to the folder's
		// receipt, then report — what `run`'s closure does over the wire
		let mut sender = |o: &Outcome| -> Result<SendReport, String> {
			let refused = vec![client::batch::Refusal {
				hash: hash.clone(),
				why: why.into(),
			}];
			send::receipt_refusals(&o.receipt, &o.rows, &refused).unwrap();
			Ok(stayed(0, "big.mkv"))
		};
		let receipt = paths::ingest_receipt(&data, &manifest::out_key(&root));
		let refusal_lines = |receipt: &PathBuf| {
			fs::read_to_string(receipt)
				.unwrap()
				.lines()
				.filter(|l| l.starts_with("refused\t"))
				.count()
		};

		pass_dir(&data, &root, true, RUN, &mut nowhere(), &mut sender).unwrap();
		assert_eq!(refusal_lines(&receipt), 1, "pass 1 wrote the refusal");
		pass_dir(&data, &root, false, RUN, &mut nowhere(), &mut sender).unwrap();
		assert_eq!(
			refusal_lines(&receipt),
			1,
			"wiped by the rescan, re-earned by the re-refusal — never doubled"
		);
		assert!(
			fs::read_to_string(&receipt)
				.unwrap()
				.contains(&format!("refused\tbig.mkv\t{hash}\t{why}")),
			"the line still names path, hash and why"
		);
	}

	/// The cycle's closing rule: a pass that carried something converges the
	/// rolling receipt — the cycle's own account, the only place a refusal's
	/// `why` lives — and then announces its end. A quiet cycle files nothing
	/// and says no end; a cycle an error cut short did not reach its end, and
	/// its lease converges to `stopped` instead. A convergence that failed is
	/// said and the end still goes: a lost receipt costs the card its link,
	/// never the run's word.
	#[test]
	fn a_carried_cycle_converges_its_rolling_receipt_and_ends() {
		let tmp = tmp_dir("close");
		let data = tmp.path().join("data");
		let at = paths::watch_receipt(&data);
		let carried = PassSummary {
			flowed: 3,
			left_home: 0,
			errored: false,
		};

		let mut filed: Vec<PathBuf> = Vec::new();
		let mut ended = 0;
		assert!(close_cycle(
			&carried,
			&at,
			&mut |p| {
				filed.push(p.to_path_buf());
				Ok(())
			},
			&mut || ended += 1,
		));
		assert_eq!(
			filed,
			vec![at.clone()],
			"the rolling receipt is what converges"
		);
		assert_eq!(ended, 1, "and the end is said after it");

		// A quiet cycle: no records, nothing to file, no end to say
		let mut filed: Vec<PathBuf> = Vec::new();
		let mut ended = 0;
		assert!(!close_cycle(
			&PassSummary {
				flowed: 0,
				left_home: 0,
				errored: false,
			},
			&at,
			&mut |p| {
				filed.push(p.to_path_buf());
				Ok(())
			},
			&mut || ended += 1,
		));
		assert!(filed.is_empty() && ended == 0);

		// Cut short: a folder crossed, another errored — the run did not
		// reach its end, and no receipt claims it did
		let mut filed: Vec<PathBuf> = Vec::new();
		let mut ended = 0;
		assert!(!close_cycle(
			&PassSummary {
				flowed: 2,
				left_home: 1,
				errored: true,
			},
			&at,
			&mut |p| {
				filed.push(p.to_path_buf());
				Ok(())
			},
			&mut || ended += 1,
		));
		assert!(filed.is_empty() && ended == 0, "no end, no receipt");

		// The receipt couldn't cross: the end is not its hostage
		let mut ended = 0;
		assert!(close_cycle(
			&carried,
			&at,
			&mut |_| Err("no wire".into()),
			&mut || ended += 1,
		));
		assert_eq!(ended, 1);
	}

	/// The rolling receipt's name in the node's audit trail: its own file,
	/// not a folder's. One watcher per data dir gets a stable
	/// `watch-receipt_….txt`, and two data dirs never share one pointer.
	#[test]
	fn the_rolling_receipt_is_keyed_on_itself() {
		let tmp = tmp_dir("key");
		let key = receipt_key(&tmp.path().join("one"));
		assert!(key.starts_with("watch-receipt_"), "{key}");
		assert_eq!(
			key,
			receipt_key(&tmp.path().join("one")),
			"stable pass after pass"
		);
		assert_ne!(
			key,
			receipt_key(&tmp.path().join("two")),
			"one pointer per data dir"
		);
	}

	/// The convergence is the one-shot lane's own (`send::converge_receipt`):
	/// the rolling receipt's bytes are asked about, cross once, and are filed
	/// as one tree entry under `.receipts/` — named by the watcher's key and
	/// stamped with the cycle's run, so the box files it with the run
	/// (`slepau/kurji/src/ingest.rs`'s `.receipts` leg) and the card can read
	/// `done`.
	#[test]
	fn the_rolling_receipt_crosses_the_same_doors_a_one_shot_does() {
		let tmp = tmp_dir("crosses");
		let data = tmp.path().join("data");
		fs::create_dir_all(&data).unwrap();
		let at = paths::watch_receipt(&data);
		let root = Path::new("/home/anna/Photos");
		let lines = format!(
			"{}\n{}\n",
			receipt::synced("2026-09-23 19:00:00", root, 2, 1, 0, 1, RUN),
			receipt::refused_pass(
				"2026-09-23 19:00:00",
				root,
				"big.mkv",
				"too big to send in one piece — it stayed home"
			)
		);
		fs::write(&at, &lines).unwrap();
		let hash = blake3::hash(lines.as_bytes()).to_hex().to_string();
		let door = Door::open(vec![
			(200, leak(format!(r#"{{"missing":["{hash}"]}}"#))),
			(200, leak(format!(r#"{{"landed":["{hash}"]}}"#))),
			(200, r#"{"created":1,"updated":0}"#),
		]);
		let rt = tokio::runtime::Runtime::new().unwrap();
		rt.block_on(send::converge_receipt(
			&door.config(),
			Some("t"),
			client::batch::Run::of(RUN),
			&receipt_key(&data),
			&at,
			&client::batch::Machine::named("laptop"),
		))
		.unwrap();
		assert_eq!(door.asked(), vec![
			client::batch::HAVE,
			client::batch::BLOBS,
			client::batch::TREE
		]);

		// The tree call files it where the mount browses receipts, under the
		// watcher's own key
		let entry = format!("{}.txt", receipt_key(&data));
		assert!(entry.starts_with("watch-receipt_"), "{entry}");
		let tree = door
			.asked_bodies()
			.into_iter()
			.find(|(path, _)| path == client::batch::TREE)
			.expect("the tree leg went");
		let body: serde_json::Value = serde_json::from_slice(&tree.1).unwrap();
		assert_eq!(body["root"], ".receipts");
		assert_eq!(body["entries"][0]["path"], entry);
	}

	/// `watch --once` answers like `ingest` does: nonzero when a folder
	/// errored or anything stayed home — and zero for a pass that's whole.
	#[test]
	fn a_pass_sums_what_stayed_home_and_once_reads_it_as_an_exit() {
		let tmp = tmp_dir("once");
		let data = tmp.path().join("data");
		let a = tmp.path().join("A");
		let b = tmp.path().join("B");
		put(&a, "one.txt", "one");
		put(&b, "two.txt", "two");
		let list = vec![a.clone(), b.clone()];

		// One folder's blob stays home, the other's crosses clean
		let mut send = |root: &Path, o: &Outcome| -> Result<SendReport, String> {
			if root == a.as_path() {
				Ok(stayed(0, "one.txt"))
			} else {
				Ok(crossed(o.hashed))
			}
		};
		let pass = pass_all(&data, &list, true, RUN, &mut nowhere(), &mut send);
		assert_eq!((pass.left_home, pass.errored), (1, false));
		assert_eq!(pass.flowed, 1, "what stayed home didn't flow");
		assert_eq!(pass.exit_code(), 1, "a refusal is not a clean once");

		// A folder that can't even be sent for is nonzero too
		let mut down =
			|_: &Path, _: &Outcome| Err::<SendReport, String>("your node didn't answer".into());
		let pass = pass_all(&data, &list, false, RUN, &mut nowhere(), &mut down);
		assert!(
			pass.errored,
			"folder A was still pending, and the wire died"
		);
		assert_eq!(pass.exit_code(), 1);

		// Everything crosses: a clean exit, and nothing left home
		let mut fine = |_: &Path, o: &Outcome| Ok::<SendReport, String>(crossed(o.hashed));
		let pass = pass_all(&data, &list, false, RUN, &mut nowhere(), &mut fine);
		assert_eq!((pass.left_home, pass.errored), (0, false));
		assert_eq!(pass.exit_code(), 0, "quiet and whole — a clean once");
	}

	/// `watch ~` beside a mount at `~/tale` mirrors the home, never the
	/// box's own render of it — and the token stays put, pass after pass.
	#[test]
	fn a_pass_over_a_home_walks_around_the_mount_and_the_data_dir() {
		let tmp = tmp_dir("house");
		let root = tmp.path().join("home");
		put(&root, "Photos/lake.jpg", "water");
		let mount = root.join("tale");
		put(&mount, "hosts/anna-laptop/Photos/lake.jpg", "water");
		let data = root.join(".local/share/dacru");
		put(&data, "token", "v4.local.THE-TOKEN-ITSELF");
		put(&data, "trash/Photos_20260907-120000/lake.jpg", "water");
		let mut ground = Ground::of(House::new(&data, std::slice::from_ref(&mount)));

		let shipped = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
		let seen = shipped.clone();
		let mut sender = |o: &Outcome| -> Result<SendReport, String> {
			*seen.borrow_mut() = o.rows.iter().map(|r| r.path.clone()).collect();
			Ok(crossed(o.hashed))
		};

		let d = pass_dir(&data, &root, true, RUN, &mut ground, &mut sender).unwrap();

		assert_eq!(
			shipped.borrow().as_slice(),
			&["Photos/lake.jpg".to_string()],
			"one file of hers, and nothing of ours"
		);
		assert_eq!(d.changed, 1);
		// Receipted, both walls, every pass
		let receipt =
			fs::read_to_string(paths::ingest_receipt(&data, &manifest::out_key(&root)))
				.unwrap();
		assert!(receipt.contains("house\tmount\ttale\n"), "{receipt}");
		assert!(
			receipt.contains("house\tdata\t.local/share/dacru\n"),
			"{receipt}"
		);

		// A second pass is quiet: the walls didn't move, and nothing of hers
		// changed — the walk around them is not itself a change
		let mut again = |o: &Outcome| Ok::<SendReport, String>(crossed(o.hashed));
		let d = pass_dir(&data, &root, false, RUN, &mut ground, &mut again).unwrap();
		assert_eq!((d.changed, d.sent, d.deleted.len()), (0, 0, 0));

		// R5/R6: a folder *inside* the mount is refused, pass after pass —
		// it used to be walked, and the node's own render re-ingested
		let inside = mount.join("hosts/anna-laptop");
		let why = pass_dir(&data, &inside, true, RUN, &mut ground, &mut again).unwrap_err();
		assert!(why.contains("is your mount"), "{why}");
		// And such a folder is dropped from a running watch, with its line
		assert!(!watchable(&inside, ground.house(), false));
		assert!(watchable(&root, ground.house(), false), "the home stays");
	}

	/// R5: the walls used to be resolved once, before the loop — so a
	/// folder adopted (or a mount started) an hour in was not a wall, and
	/// the walk crossed into it until somebody restarted the watcher.
	#[test]
	fn the_walls_are_found_again_every_pass() {
		let tmp = tmp_dir("reground");
		let home = tmp.path().join("home");
		let data = home.join(".local/share/dacru");
		put(&home, "Photos/lake.jpg", "water");
		fs::create_dir_all(&data).unwrap();
		// A run that began before the data dir existed saw no walls at all
		let mut ground = Ground::of(House::new(Path::new("/nonexistent/dacru"), &[]));
		assert!(ground.house().wall_or_within(&data).is_none());

		// One `reground` later, the folder dacru keeps its token in is a
		// wall — and so is everything under it
		ground.reground(&data);
		assert!(ground.house().wall_or_within(&data).is_some());
		let trash = data.join("trash/Photos_1");
		fs::create_dir_all(&trash).unwrap();
		assert!(ground.house().wall_or_within(&trash).is_some());
		assert!(
			ground
				.house()
				.wall_or_within(&home.join("Photos"))
				.is_none()
		);
	}

	#[test]
	fn the_status_line_accumulates_today_and_resets_tomorrow() {
		let tmp = tmp_dir("status");
		let data = tmp.path().to_owned();
		let noon = 1_562_241_600; // 2019-07-04 12:00
		bump_status(&data, 2, 3, 0, noon);
		bump_status(&data, 2, 4, 5, noon + 60);
		let s = status_of(&data).unwrap();
		assert_eq!((s.watching, s.files_today), (2, 7));
		assert_eq!(s.day, "2019-07-04");
		assert_eq!(s.last_sync, noon + 60);
		assert_eq!(s.left_home, 5, "the last pass's count, never a sum");
		// A new day starts its own count — and a clean pass clears left_home
		bump_status(&data, 2, 5, 0, noon + 86_400);
		let s = status_of(&data).unwrap();
		assert_eq!((s.day.as_str(), s.files_today), ("2019-07-05", 5));
		assert_eq!(s.left_home, 0);
	}

	/// The status file is written whole, and read whole: a file that doesn't
	/// carry `left_home` is not a status file, and the next pass writes one.
	#[test]
	fn a_status_file_that_is_not_whole_is_not_a_status_file() {
		let old = r#"{"watching":1,"last_sync":9,"day":"2019-07-04","files_today":2}"#;
		assert!(serde_json::from_str::<WatchStatus>(old).is_err());
	}

	/// C2: the registry keeps the same spelling `ingest` does, so one
	/// folder reached two ways is one folder — it used to grow a second
	/// `out_key`, a second manifest, and be hashed and filed twice.
	#[test]
	fn the_registry_remembers_dedupes_and_agrees_with_ingest() {
		let tmp = tmp_dir("registry");
		let data = tmp.path().join("data");
		let a = tmp.path().join("A");
		let b = tmp.path().join("B");
		fs::create_dir_all(&a).unwrap();
		fs::create_dir_all(&b).unwrap();
		register(&data, &[a.clone(), b.clone()]).unwrap();
		register(&data, std::slice::from_ref(&a)).unwrap();
		assert_eq!(registered(&data), vec![
			a.canonicalize().unwrap(),
			b.canonicalize().unwrap()
		]);

		// The same folder by a symlinked route is the same folder
		let side = tmp.path().join("A-again");
		std::os::unix::fs::symlink(&a, &side).unwrap();
		register(&data, &[side]).unwrap();
		assert_eq!(registered(&data).len(), 2, "no second entry for one folder");
		assert_eq!(
			manifest::out_key(&registered(&data)[0]),
			manifest::out_key(&a.canonicalize().unwrap()),
			"and its working dir is the one `ingest` would use"
		);

		// A folder that isn't there yet is remembered by its absolute name —
		// a drive can be registered before it is plugged in
		let later = tmp.path().join("usb/Photos");
		register(&data, std::slice::from_ref(&later)).unwrap();
		assert!(registered(&data).contains(&later));
	}
}
