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
//! change (robustness 2026-09-06 DACRU-6).
//!
//! **Deletions are recorded, never propagated.** The attic keeps: a file
//! gone from a watched folder means "this machine no longer holds it",
//! not "erase it from my node" — the rolling receipt notes it, the tree
//! entry stays. An adopted folder needs no watcher at all: it is a
//! window into the mount, and the mount journals its writes live.

use std::{
	collections::HashSet,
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
/// sync was, how much flowed today.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq, Eq)]
pub struct WatchStatus {
	pub watching: usize,
	/// Unix seconds of the last completed pass
	pub last_sync: u64,
	/// Which civil day `files_today` counts for
	pub day: String,
	pub files_today: u64,
}

pub fn status_of(data: &Path) -> Option<WatchStatus> {
	serde_json::from_str(&fs::read_to_string(status_path(data)).ok()?).ok()
}

fn bump_status(data: &Path, watching: usize, files: u64, now: u64) {
	let today = clock::day(now);
	let mut s = status_of(data).unwrap_or_default();
	if s.day != today {
		s.day = today;
		s.files_today = 0;
	}
	s.watching = watching;
	s.last_sync = now;
	s.files_today += files;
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
	send: &mut dyn FnMut(&Outcome) -> Result<usize, String>,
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
	if first || pending {
		sent = send(&outcome)?;
		if let Some(mark) = &hashed_now {
			// Best-effort: a mark that didn't land costs one more send,
			// and the have-protocol makes that cheap
			write_atomic(&sent_path(&out_dir), mark).ok();
		}
	}
	if changed > 0 || sent > 0 || !deleted.is_empty() {
		receipt(data, root, run, changed, sent, &deleted).ok();
	}
	Ok(DirOutcome {
		changed,
		sent,
		deleted,
	})
}

/// One dated batch in the rolling receipt: a `sync` line (ending in the
/// cycle's `run=` id), then one `deleted` line per path that left this
/// machine — the attic keeps.
fn receipt(
	data: &Path,
	root: &Path,
	run: &str,
	changed: usize,
	sent: usize,
	deleted: &[String],
) -> std::io::Result<()> {
	fs::create_dir_all(data)?;
	let mut w = fs::OpenOptions::new()
		.create(true)
		.append(true)
		.open(receipt_path(data))?;
	let stamp = clock::date_time(clock::now_secs());
	writeln!(
		w,
		"sync\t{stamp}\t{}\tchanged={changed}\tsent={sent}\tdeleted={}\trun={run}",
		root.display(),
		deleted.len()
	)?;
	for rel in deleted {
		writeln!(w, "deleted\t{stamp}\t{}\t{rel}", root.display())?;
	}
	Ok(())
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
	loop {
		// A look every minute for days: the session has to keep itself alive
		// here the way a mount's does, or the third morning refuses everything
		if !first {
			token = session_token(data, &cfg, &rt).unwrap_or(token);
		}
		// One run id per cycle: every folder's calls carry it
		let run = client::batch::run_id();
		let mut flowed = 0u64;
		for root in &list {
			let mut sender = |o: &Outcome| -> Result<usize, String> {
				let entries = send::entries_of(&o.manifest).map_err(|err| err.to_string())?;
				let stats =
					rt.block_on(send::send(&cfg, Some(&token), &run, root, &entries, false))?;
				if !stats.refused.is_empty() {
					send::receipt_refusals(&o.receipt, &entries, &stats.refused).ok();
					println!(
						"Your node refused {} from {} — see {}.",
						fmt_count(stats.refused.len()),
						root.display(),
						o.receipt.display()
					);
				}
				Ok(stats.sent)
			};
			match pass_dir(data, root, first, &run, &house, &mut sender) {
				Ok(d) => {
					flowed += d.changed.max(d.sent) as u64;
					if d.changed > 0 {
						match d.changed - d.sent.min(d.changed) {
							0 => println!("{}: {} files up.", root.display(), fmt_count(d.changed)),
							known => println!(
								"{}: {} files up — {} already there.",
								root.display(),
								fmt_count(d.changed),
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
					println!(
						"Couldn't look at {}: {why} — next pass will try again.",
						root.display()
					);
				},
			}
		}
		bump_status(data, list.len(), flowed, clock::now_secs());
		first = false;
		if once {
			return 0;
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

	/// A sender that counts calls and pretends everything crosses.
	fn counting(
		calls: std::rc::Rc<std::cell::Cell<usize>>,
	) -> impl FnMut(&Outcome) -> Result<usize, String> {
		move |o: &Outcome| {
			calls.set(calls.get() + 1);
			Ok(o.hashed)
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
		let mut down = |_: &Outcome| Err::<usize, String>("your node didn't answer".into());
		let why = pass_dir(&data, &root, false, RUN, &nowhere(), &mut down).unwrap_err();
		assert_eq!(why, "your node didn't answer");

		// The folder stays quiet — the newcomer still has to go
		let mut wire = |_: &Outcome| Ok::<usize, String>(1);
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
		let mut sender = |o: &Outcome| -> Result<usize, String> {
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
			Ok(o.hashed)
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
		let mut again = |o: &Outcome| Ok::<usize, String>(o.hashed);
		let d = pass_dir(&data, &root, false, RUN, &house, &mut again).unwrap();
		assert_eq!((d.changed, d.sent, d.deleted.len()), (0, 0, 0));
	}

	#[test]
	fn the_status_line_accumulates_today_and_resets_tomorrow() {
		let tmp = tmp_dir("status");
		let data = tmp.path().to_owned();
		let noon = 1_562_241_600; // 2019-07-04 12:00
		bump_status(&data, 2, 3, noon);
		bump_status(&data, 2, 4, noon + 60);
		let s = status_of(&data).unwrap();
		assert_eq!((s.watching, s.files_today), (2, 7));
		assert_eq!(s.day, "2019-07-04");
		assert_eq!(s.last_sync, noon + 60);
		// A new day starts its own count
		bump_status(&data, 2, 5, noon + 86_400);
		let s = status_of(&data).unwrap();
		assert_eq!((s.day.as_str(), s.files_today), ("2019-07-05", 5));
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
