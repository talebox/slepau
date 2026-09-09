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

use std::{
	collections::{HashMap, HashSet},
	fs,
	io::Write,
	path::{Path, PathBuf},
	time::Duration,
};

use client::secret::TokenStore;
use serde::{Deserialize, Serialize};

use crate::{
	clock,
	ingest::{self, Outcome, fmt_count},
	send,
};

fn registry_path(data: &Path) -> PathBuf { data.join("watch.json") }

fn receipt_path(data: &Path) -> PathBuf { data.join("watch-receipt.txt") }

fn status_path(data: &Path) -> PathBuf { data.join("watch-status.json") }

/// Where a root's "sent up to" mark lives, beside its manifest
fn sent_path(out_dir: &Path) -> PathBuf { out_dir.join("sent.txt") }

/// The manifest's fingerprint: re-runs write it byte-identical, so this
/// names "what's hashed" — and, once the node took it, "what's sent"
fn fingerprint(manifest: &Path) -> Option<String> {
	fs::read(manifest)
		.ok()
		.map(|bytes| blake3::hash(&bytes).to_hex().to_string())
}

/// Whole, then renamed into place: a crash mid-write leaves the old file
fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
	let tmp = path.with_extension("tmp");
	fs::write(&tmp, text)?;
	fs::rename(&tmp, path)
}

/// The folders `dacru watch` remembers.
pub fn registered(data: &Path) -> Vec<PathBuf> {
	fs::read_to_string(registry_path(data))
		.ok()
		.and_then(|v| serde_json::from_str::<Vec<String>>(&v).ok())
		.unwrap_or_default()
		.into_iter()
		.map(PathBuf::from)
		.collect()
}

/// Remembers `dirs` for the next run — absolute, deduped.
pub fn register(data: &Path, dirs: &[PathBuf]) -> std::io::Result<()> {
	let mut all: Vec<String> = registered(data)
		.iter()
		.map(|p| p.to_string_lossy().into_owned())
		.collect();
	for dir in dirs {
		let abs = std::path::absolute(dir)?.to_string_lossy().into_owned();
		if !all.contains(&abs) {
			all.push(abs);
		}
	}
	fs::create_dir_all(data)?;
	write_atomic(&registry_path(data), &serde_json::to_string_pretty(&all)?)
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
	/// receipts. A status file from before this field reads as 0.
	#[serde(default)]
	pub left_home: usize,
}

pub fn status_of(data: &Path) -> Option<WatchStatus> {
	serde_json::from_str(&fs::read_to_string(status_path(data)).ok()?).ok()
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
		write_atomic(&status_path(data), &text).ok();
	}
}

/// "just now" / "2m ago" / "3h ago" / "2d ago".
pub fn ago(secs: u64) -> String {
	match secs {
		0..60 => "just now".into(),
		60..3_600 => format!("{}m ago", secs / 60),
		3_600..86_400 => format!("{}h ago", secs / 3_600),
		_ => format!("{}d ago", secs / 86_400),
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
	fn of(entries: &[ingest::Entry], stats: send::SendStats) -> Self {
		let rel: HashMap<&str, &str> = entries
			.iter()
			.filter_map(|e| e.blake3.as_deref().map(|h| (h, e.path.as_str())))
			.collect();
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
pub(crate) fn pass_dir(
	data: &Path,
	root: &Path,
	first: bool,
	run: &str,
	house: &crate::rules::House,
	send: &mut dyn FnMut(&Outcome) -> Result<SendReport, String>,
) -> Result<DirOutcome, String> {
	let out_dir = data.join("ingest").join(ingest::out_key(root));
	let manifest = out_dir.join("manifest.jsonl");
	let prev: HashSet<String> = ingest::load_manifest(&manifest).into_keys().collect();
	let outcome = ingest::ingest(root, &out_dir, false, None, house)
		.map_err(|err| format!("couldn't read the folder: {err}"))?;
	let now_paths: HashSet<String> = ingest::load_manifest(&outcome.manifest)
		.into_keys()
		.collect();
	let mut deleted: Vec<String> = if prev.is_empty() {
		// The first manifest ever — nothing to have deleted from
		Vec::new()
	} else {
		prev.difference(&now_paths).cloned().collect()
	};
	deleted.sort();
	let changed = outcome.hashed;
	// The mark moves only once the node took a batch: while the manifest
	// and the mark differ, something hashed hasn't been sent, and this
	// pass sends it — a change, a deletion, or a send that failed
	let hashed_now = fingerprint(&outcome.manifest);
	let pending = hashed_now != fs::read_to_string(sent_path(&out_dir)).ok();
	let mut sent = 0;
	let mut refused: Vec<(String, String)> = Vec::new();
	if first || pending {
		let report = send(&outcome)?;
		sent = report.sent;
		refused = report.refused;
		// The mark records what the node took *whole*: a refusal keeps the
		// folder pending, so every pass answers again for what stayed home
		// (the send gate keeps that cheap) and the receipts stay honest
		if refused.is_empty()
			&& let Some(mark) = &hashed_now
		{
			// Best-effort: a mark that didn't land costs one more send,
			// and the have-protocol makes that cheap
			write_atomic(&sent_path(&out_dir), mark).ok();
		}
	}
	if changed > 0 || sent > 0 || !deleted.is_empty() || !refused.is_empty() {
		receipt(data, root, run, changed, sent, &deleted, &refused).ok();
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
/// wouldn't take, with its why.
fn receipt(
	data: &Path,
	root: &Path,
	run: &str,
	changed: usize,
	sent: usize,
	deleted: &[String],
	refused: &[(String, String)],
) -> std::io::Result<()> {
	fs::create_dir_all(data)?;
	let mut w = fs::OpenOptions::new()
		.create(true)
		.append(true)
		.open(receipt_path(data))?;
	let stamp = clock::date_time(clock::now_secs());
	// `refused=` only when there is anything to confess — the line keeps
	// its old shape on every clean pass
	let held = match refused.len() {
		0 => String::new(),
		n => format!("\trefused={n}"),
	};
	writeln!(
		w,
		"sync\t{stamp}\t{}\tchanged={changed}\tsent={sent}\tdeleted={}{held}\trun={run}",
		root.display(),
		deleted.len()
	)?;
	for rel in deleted {
		writeln!(w, "deleted\t{stamp}\t{}\t{rel}", root.display())?;
	}
	for (rel, why) in refused {
		writeln!(w, "refused\t{stamp}\t{}\t{rel}\t{why}", root.display())?;
	}
	Ok(())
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
	house: &crate::rules::House,
	send: &mut dyn FnMut(&Path, &Outcome) -> Result<SendReport, String>,
) -> PassSummary {
	let mut pass = PassSummary {
		flowed: 0,
		left_home: 0,
		errored: false,
	};
	for root in list {
		match pass_dir(data, root, first, run, house, &mut |o| send(root, o)) {
			Ok(d) => {
				let up = d.changed.saturating_sub(d.refused);
				pass.flowed += up.max(d.sent) as u64;
				pass.left_home += d.refused;
				if up > 0 {
					match up - d.sent.min(up) {
						0 => println!("{}: {} files up.", root.display(), fmt_count(up)),
						known => println!(
							"{}: {} files up — {} already there.",
							root.display(),
							fmt_count(up),
							fmt_count(known)
						),
					}
				} else if d.sent > 0 {
					// Nothing new this pass: these were hashed before and
					// held back by a send that failed (or a run that ended)
					println!(
						"{}: {} files up — the ones that were waiting.",
						root.display(),
						fmt_count(d.sent)
					);
				}
				if !d.deleted.is_empty() {
					println!(
						"{}: noted {} deletions — your node keeps its copies.",
						root.display(),
						fmt_count(d.deleted.len())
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
	// The house is resolved once per run: the walls every pass goes around,
	// and the folders a person may have registered by mistake
	let house = crate::rules::House::here(data);
	let mut list = registered(data);
	list.retain(|dir| match fs::symlink_metadata(dir) {
		Ok(md) if md.file_type().is_symlink() => {
			println!(
				"{} is a window now — the mount keeps it synced.",
				dir.display()
			);
			false
		},
		Ok(md) if md.is_dir() => match house.wall(dir) {
			Some(wall) => {
				println!("{}", wall.itself());
				false
			},
			None => true,
		},
		_ => {
			println!("{} isn't there right now — skipping it.", dir.display());
			false
		},
	});
	if list.is_empty() {
		println!("Nothing to watch yet — `dacru watch <folder>` to start.");
		return 0;
	}
	let cfg = send::config(crate::node_url(data, None));
	let rt = tokio::runtime::Runtime::new().expect("a tokio runtime");
	let Some(mut token) = session_token(data, &cfg, &rt) else {
		eprintln!("Sign in first: `dacru login <user> --node <url>`.");
		return 1;
	};
	println!(
		"Watching {} — a look every {every}s. Ctrl-C to stop.",
		match list.len() {
			1 => "1 folder".to_string(),
			n => format!("{n} folders"),
		}
	);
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
		}
		// One run id per cycle: every folder's calls carry it
		let run = client::batch::run_id();
		let mut sender = |root: &Path, o: &Outcome| -> Result<SendReport, String> {
			let entries = send::entries_of(&o.manifest).map_err(|err| err.to_string())?;
			let stats = rt.block_on(send::send(
				&cfg,
				Some(&token),
				&run,
				root,
				&entries,
				false,
				&gate,
				send::slice_bytes(),
			))?;
			if stats.refused.is_empty() {
				told.remove(root);
			} else {
				send::receipt_refusals(&o.receipt, &entries, &stats.refused).ok();
				if told.get(root) != Some(&stats.refused.len()) {
					println!(
						"Your node refused {} from {} — see {}.",
						fmt_count(stats.refused.len()),
						root.display(),
						o.receipt.display()
					);
					told.insert(root.to_path_buf(), stats.refused.len());
				}
			}
			Ok(SendReport::of(&entries, stats))
		};
		let pass = pass_all(data, &list, first, &run, &house, &mut sender);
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
	let store = client::secret::FileToken::new(data.join("token"));
	let token = store.get()?;
	let now = clock::now_secs();
	if !client::conn::due(&token, now) {
		return Some(token);
	}
	let user = client::secret::claims(&token)
		.map(|c| c.user)
		.filter(|u| !u.is_empty())?;
	let key = client::secret::DeviceKey::open(data.join("device.key")).ok()?;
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
	use common::test_env::TmpDir;

	use super::*;

	/// The workspace's one guard (docs/dedup_2026-08-30.md 2.16) — this
	/// module's copy kept the folder on panic *silently*; the shared one
	/// announces the kept path for the post-mortem.
	fn tmp_dir(tag: &str) -> TmpDir { TmpDir::new("dacru_watch", tag) }

	/// A house with no walls — most passes here are about the sent mark
	fn nowhere() -> crate::rules::House {
		crate::rules::House::new(Path::new("/nonexistent/dacru"), &[])
	}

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
		let d = pass_dir(&data, &root, true, RUN, &nowhere(), &mut sender).unwrap();
		assert_eq!((d.changed, d.sent, d.deleted.len()), (1, 1, 0));

		// A new file arrives: the next pass picks up exactly it
		put(&root, "two.txt", "two");
		let d = pass_dir(&data, &root, false, RUN, &nowhere(), &mut sender).unwrap();
		assert_eq!((d.changed, d.sent), (1, 1), "only the newcomer is hashed");
		assert_eq!(calls.get(), 2);

		let receipt = fs::read_to_string(receipt_path(&data)).unwrap();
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
		pass_dir(&data, &root, true, RUN, &nowhere(), &mut sender).unwrap();

		fs::remove_file(root.join("gone.txt")).unwrap();
		let d = pass_dir(&data, &root, false, RUN, &nowhere(), &mut sender).unwrap();
		assert_eq!(d.deleted, vec!["gone.txt".to_string()]);
		assert_eq!(d.changed, 0, "a deletion changes no content");

		let receipt = fs::read_to_string(receipt_path(&data)).unwrap();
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
		pass_dir(&data, &root, true, RUN, &nowhere(), &mut sender).unwrap();
		assert_eq!(calls.get(), 1);
		// Nothing moved: the wire stays quiet and the receipt grows nothing
		let before = fs::read_to_string(receipt_path(&data)).unwrap();
		let d = pass_dir(&data, &root, false, RUN, &nowhere(), &mut sender).unwrap();
		assert_eq!((d.changed, d.sent), (0, 0));
		assert_eq!(calls.get(), 1, "no changes, no send");
		assert_eq!(fs::read_to_string(receipt_path(&data)).unwrap(), before);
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
			&nowhere(),
			&mut counting(calls.clone()),
		)
		.unwrap();
		assert_eq!(calls.get(), 1);

		// A newcomer, and the wire is down for the very pass that saw it
		put(&root, "two.txt", "two");
		let mut down =
			|_: &Outcome| Err::<SendReport, String>("your node didn't answer".into());
		let why = pass_dir(&data, &root, false, RUN, &nowhere(), &mut down).unwrap_err();
		assert_eq!(why, "your node didn't answer");

		// The folder stays quiet — the newcomer still has to go
		let mut wire = |_: &Outcome| Ok::<SendReport, String>(crossed(1));
		let d = pass_dir(&data, &root, false, RUN, &nowhere(), &mut wire).unwrap();
		assert_eq!(
			(d.changed, d.sent),
			(0, 1),
			"nothing new to hash, and the held file crosses"
		);
		let receipt = fs::read_to_string(receipt_path(&data)).unwrap();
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
			&nowhere(),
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
		let d = pass_dir(&data, &root, true, RUN, &nowhere(), &mut refusing).unwrap();
		assert_eq!((d.changed, d.sent, d.refused), (2, 1, 1));
		let receipt = fs::read_to_string(receipt_path(&data)).unwrap();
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
		let d = pass_dir(&data, &root, false, RUN, &nowhere(), &mut still).unwrap();
		assert_eq!(
			(d.changed, d.sent, d.refused),
			(0, 0, 1),
			"re-refused, not forgotten"
		);
		let receipt = fs::read_to_string(receipt_path(&data)).unwrap();
		assert!(
			receipt.lines().any(|l| l.starts_with("sync\t")
				&& l.contains("\tchanged=0\tsent=0\tdeleted=0\trefused=1\t")),
			"a gated pass still writes its line: {receipt}"
		);

		// The node finally takes it whole: the mark moves…
		let mut taken = |_: &Outcome| Ok::<SendReport, String>(crossed(1));
		let d = pass_dir(&data, &root, false, RUN, &nowhere(), &mut taken).unwrap();
		assert_eq!((d.sent, d.refused), (1, 0));

		// …and the next quiet pass is truly quiet
		let calls = std::rc::Rc::new(std::cell::Cell::new(0));
		pass_dir(
			&data,
			&root,
			false,
			RUN,
			&nowhere(),
			&mut counting(calls.clone()),
		)
		.unwrap();
		assert_eq!(calls.get(), 0, "taken whole — nothing left to answer for");
	}

	/// `receipt.txt` converges: every rescan rewrites it whole, which wipes
	/// appended refusal lines — and the re-refusal re-appends them, every
	/// pass. One line, not a growing pile, and never a silent absence.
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
			let entries = send::entries_of(&o.manifest).map_err(|e| e.to_string())?;
			let refused = vec![client::batch::Refusal {
				hash: hash.clone(),
				why: why.into(),
			}];
			send::receipt_refusals(&o.receipt, &entries, &refused).ok();
			Ok(stayed(0, "big.mkv"))
		};
		let receipt = data
			.join("ingest")
			.join(ingest::out_key(&root))
			.join("receipt.txt");
		let refusal_lines = |receipt: &PathBuf| {
			fs::read_to_string(receipt)
				.unwrap()
				.lines()
				.filter(|l| l.starts_with("refused\t"))
				.count()
		};

		pass_dir(&data, &root, true, RUN, &nowhere(), &mut sender).unwrap();
		assert_eq!(refusal_lines(&receipt), 1, "pass 1 wrote the refusal");
		pass_dir(&data, &root, false, RUN, &nowhere(), &mut sender).unwrap();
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
		let pass = pass_all(&data, &list, true, RUN, &nowhere(), &mut send);
		assert_eq!((pass.left_home, pass.errored), (1, false));
		assert_eq!(pass.flowed, 1, "what stayed home didn't flow");
		assert_eq!(pass.exit_code(), 1, "a refusal is not a clean once");

		// A folder that can't even be sent for is nonzero too
		let mut down =
			|_: &Path, _: &Outcome| Err::<SendReport, String>("your node didn't answer".into());
		let pass = pass_all(&data, &list, false, RUN, &nowhere(), &mut down);
		assert!(
			pass.errored,
			"folder A was still pending, and the wire died"
		);
		assert_eq!(pass.exit_code(), 1);

		// Everything crosses: a clean exit, and nothing left home
		let mut fine = |_: &Path, o: &Outcome| Ok::<SendReport, String>(crossed(o.hashed));
		let pass = pass_all(&data, &list, false, RUN, &nowhere(), &mut fine);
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
		let house = crate::rules::House::new(&data, &[mount]);

		let shipped = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
		let seen = shipped.clone();
		let mut sender = |o: &Outcome| -> Result<SendReport, String> {
			*seen.borrow_mut() = fs::read_to_string(&o.manifest)
				.unwrap()
				.lines()
				.map(|l| {
					serde_json::from_str::<serde_json::Value>(l).unwrap()["path"]
						.as_str()
						.unwrap()
						.to_owned()
				})
				.collect();
			Ok(crossed(o.hashed))
		};

		let d = pass_dir(&data, &root, true, RUN, &house, &mut sender).unwrap();

		assert_eq!(
			shipped.borrow().as_slice(),
			&["Photos/lake.jpg".to_string()],
			"one file of hers, and nothing of ours"
		);
		assert_eq!(d.changed, 1);
		// Receipted, both walls, every pass
		let receipt = fs::read_to_string(
			data
				.join("ingest")
				.join(ingest::out_key(&root))
				.join("receipt.txt"),
		)
		.unwrap();
		assert!(receipt.contains("house\tmount\ttale\n"), "{receipt}");
		assert!(
			receipt.contains("house\tdata\t.local/share/dacru\n"),
			"{receipt}"
		);

		// A second pass is quiet: the walls didn't move, and nothing of hers
		// changed — the walk around them is not itself a change
		let mut again = |o: &Outcome| Ok::<SendReport, String>(crossed(o.hashed));
		let d = pass_dir(&data, &root, false, RUN, &house, &mut again).unwrap();
		assert_eq!((d.changed, d.sent, d.deleted.len()), (0, 0, 0));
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
		// A status file from before `left_home` still reads — as zero
		let old = r#"{"watching":1,"last_sync":9,"day":"2019-07-04","files_today":2}"#;
		let s: WatchStatus = serde_json::from_str(old).unwrap();
		assert_eq!(s.left_home, 0);
	}

	#[test]
	fn the_registry_remembers_and_dedupes() {
		let tmp = tmp_dir("registry");
		let data = tmp.path().to_owned();
		let a = tmp.path().join("A");
		let b = tmp.path().join("B");
		register(&data, &[a.clone(), b.clone()]).unwrap();
		register(&data, &[a.clone()]).unwrap();
		assert_eq!(registered(&data), vec![a, b]);
	}

	#[test]
	fn ago_reads_like_a_human_said_it() {
		assert_eq!(ago(5), "just now");
		assert_eq!(ago(120), "2m ago");
		assert_eq!(ago(7_200), "2h ago");
		assert_eq!(ago(200_000), "2d ago");
	}
}
