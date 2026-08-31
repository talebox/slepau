//! `dacru adopt <dir>` — the cutover ceremony (docs/anchor.md M6):
//! verify every byte is on your node, then swap the folder for a window
//! into the mount. Per-folder, opt-in, reversible.
//!
//! The swap is three steps, each atomic, ordered so a kill -9 anywhere
//! leaves your bytes reachable:
//!
//! ```text
//! 1. symlink  <parent>/.<name>.adopting  ->  <mount>/hosts/<host>/…
//! 2. rename   <dir>                      ->  <data>/trash/<name>_<stamp>
//! 3. rename   .<name>.adopting           ->  <dir>
//! ```
//!
//! Before step 2 nothing has moved; after it the originals sit whole in
//! the trash and `dacru adopt --undo <dir>` puts them back. Step 2 is one
//! `rename(2)`, which is why the trash must share a filesystem with the
//! folder — `EXDEV` refuses up front rather than trading atomicity for
//! convenience. The window itself is a plain symlink — the honest v1: no
//! privileges, survives reboots, but tools that won't follow symlinks
//! (`find -xdev`, some backup tools) see a link where a directory stood.
//! A bind mount would look native and is the named upgrade when dacru
//! grows a user unit.
//!
//! The busy check is two quiet scans: anything that changed between them
//! is still being written, and the ceremony steps back. Best-effort by
//! nature — a writer that pauses longer than the verify slips through,
//! and the audit still holds for every byte that existed at scan time.

use std::{
	collections::{HashMap, HashSet},
	fs,
	io::{self, BufRead, Write},
	path::{Path, PathBuf},
};

use client::{batch, secret::TokenStore};
use serde::{Deserialize, Serialize};

use crate::{
	clock,
	ingest::{self, fmt_bytes, fmt_count},
	send,
};

/// One adoption, as `<data>/adopted.json` remembers it — what undo and
/// the watcher read.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Adoption {
	/// The folder that became a window (absolute)
	pub dir: String,
	/// Its trash entry's name under `<data>/trash/`
	pub trash: String,
	/// Where the window points
	pub target: String,
	/// Unix seconds of the swap
	pub at: u64,
}

/// Where the originals wait.
pub fn trash_dir(data: &Path) -> PathBuf { data.join("trash") }

fn records_path(data: &Path) -> PathBuf { data.join("adopted.json") }

/// Every adoption on record.
pub fn records(data: &Path) -> Vec<Adoption> {
	fs::read_to_string(records_path(data))
		.ok()
		.and_then(|v| serde_json::from_str(&v).ok())
		.unwrap_or_default()
}

/// Whole file, tmp + rename — a crash mid-write loses nothing.
fn save_records(data: &Path, records: &[Adoption]) -> io::Result<()> {
	let path = records_path(data);
	let tmp = path.with_extension("tmp");
	fs::create_dir_all(data)?;
	fs::write(&tmp, serde_json::to_string_pretty(records)?)?;
	fs::rename(&tmp, path)
}

pub(crate) fn record(data: &Path, adoption: Adoption) -> io::Result<()> {
	let mut all = records(data);
	all.retain(|a| a.dir != adoption.dir);
	all.push(adoption);
	save_records(data, &all)
}

pub(crate) fn forget(data: &Path, dir: &str) -> io::Result<()> {
	let mut all = records(data);
	all.retain(|a| a.dir != dir);
	save_records(data, &all)
}

/// What the audit found: every manifest hash asked of the have-protocol,
/// the gaps named by path.
pub struct Audited {
	pub files: usize,
	pub bytes: u64,
	/// Paths (one per missing hash, first path wins) the node can't answer
	/// for — a non-empty list refuses the swap.
	pub missing: Vec<String>,
}

/// The verify phase's second half: re-ask the have-protocol for every
/// manifest hash and expect nothing missing. `have` is the seam — the
/// wire in the CLI, a closure in the tests.
pub fn audit(
	manifest: &Path,
	have: &dyn Fn(&[String]) -> Result<Vec<String>, String>,
) -> Result<Audited, String> {
	let entries = send::entries_of(manifest)
		.map_err(|err| format!("couldn't read the manifest back: {err}"))?;
	let mut seen = HashSet::new();
	let unique: Vec<String> = entries
		.iter()
		.filter_map(|e| e.blake3.as_deref())
		.filter(|h| seen.insert(*h))
		.map(String::from)
		.collect();
	let missing_hashes: HashSet<String> = have(&unique)?.into_iter().collect();
	let path_of: HashMap<&str, &str> = entries
		.iter()
		.rev() // first path wins after the reversal
		.filter_map(|e| e.blake3.as_deref().map(|h| (h, e.path.as_str())))
		.collect();
	let mut missing: Vec<String> = missing_hashes
		.iter()
		.map(|h| path_of.get(h.as_str()).unwrap_or(&"?").to_string())
		.collect();
	missing.sort();
	Ok(Audited {
		files: entries.len(),
		bytes: entries.iter().map(|e| e.size).sum(),
		missing,
	})
}

/// The three-step swap. Returns where the originals now sit. Atomic per
/// rename semantics: a kill before step 2 moved nothing, after it the
/// originals are whole in the trash.
pub fn swap(dir: &Path, trash: &Path, name: &str, target: &Path) -> io::Result<PathBuf> {
	fs::create_dir_all(trash)?;
	let kept = trash.join(name);
	if kept.symlink_metadata().is_ok() {
		return Err(io::Error::new(
			io::ErrorKind::AlreadyExists,
			format!("the trash already holds '{name}'"),
		));
	}
	let parent = dir
		.parent()
		.filter(|p| !p.as_os_str().is_empty())
		.ok_or_else(|| io::Error::other("that folder has no parent to stage a link in"))?;
	let file_name = dir
		.file_name()
		.ok_or_else(|| io::Error::other("that path names no folder"))?
		.to_string_lossy()
		.into_owned();
	let staged = parent.join(format!(".{file_name}.adopting"));
	// A stale link from a killed run is replaced, never trusted
	if staged.symlink_metadata().is_ok() {
		fs::remove_file(&staged)?;
	}
	std::os::unix::fs::symlink(target, &staged)?;
	// The point of no return — one atomic rename
	if let Err(err) = fs::rename(dir, &kept) {
		fs::remove_file(&staged).ok();
		return Err(err);
	}
	fs::rename(&staged, dir)?;
	Ok(kept)
}

/// The swap, reversed: the window comes down, the originals move back.
pub fn put_back(dir: &Path, kept: &Path) -> io::Result<()> {
	match fs::symlink_metadata(dir) {
		Ok(md) if md.file_type().is_symlink() => fs::remove_file(dir)?,
		Ok(_) => {
			return Err(io::Error::new(
				io::ErrorKind::AlreadyExists,
				"something that isn't the window sits there",
			));
		},
		Err(err) if err.kind() == io::ErrorKind::NotFound => {},
		Err(err) => return Err(err),
	}
	fs::rename(kept, dir)
}

/// One trash entry: named, sized, dated.
pub struct TrashEntry {
	pub name: String,
	pub bytes: u64,
	/// Unix seconds — when it landed there
	pub when: u64,
}

/// What the trash holds, newest last.
pub fn trash_list(data: &Path) -> Vec<TrashEntry> {
	let Ok(rd) = fs::read_dir(trash_dir(data)) else {
		return Vec::new();
	};
	let mut out: Vec<TrashEntry> = rd
		.filter_map(|e| e.ok())
		.filter(|e| e.path().is_dir())
		.map(|e| {
			let when = e
				.metadata()
				.ok()
				.and_then(|m| m.modified().ok())
				.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
				.map(|d| d.as_secs())
				.unwrap_or(0);
			TrashEntry {
				name: e.file_name().to_string_lossy().into_owned(),
				bytes: ingest::du(&e.path()),
				when,
			}
		})
		.collect();
	out.sort_by(|a, b| a.when.cmp(&b.when).then(a.name.cmp(&b.name)));
	out
}

/// A fresh trash name: `<rootname>_<stamp>`, counted up on a same-second
/// clash.
pub(crate) fn trash_name(data: &Path, root_name: &str, secs: u64) -> String {
	let base = format!("{root_name}_{}", clock::stamp(secs));
	let trash = trash_dir(data);
	if trash.join(&base).symlink_metadata().is_err() {
		return base;
	}
	let mut n = 2;
	loop {
		let name = format!("{base}_{n}");
		if trash.join(&name).symlink_metadata().is_err() {
			return name;
		}
		n += 1;
	}
}

/// Two quiet scans, back to back: anything hashed by the second changed
/// under us — somebody's still writing. Best-effort, and cheap: the
/// second scan reuses every unchanged hash.
pub fn settled(data: &Path, root: &Path) -> io::Result<bool> {
	let again = ingest::run_local(data, root, false)?;
	Ok(again.hashed == 0)
}

// ── the CLI ────────────────────────────────────────────────────────────

fn ask(prompt: &str) -> Option<String> {
	print!("{prompt}");
	io::stdout().flush().ok();
	io::stdin().lock().lines().next().and_then(|l| l.ok())
}

fn yes() -> bool {
	matches!(ask("Type 'yes' to continue: "), Some(v) if v.trim() == "yes")
}

/// Where the mount is, while one is up — `mount` writes this.
fn mount_dir(data: &Path) -> Option<PathBuf> {
	fs::read_to_string(data.join("mountpoint"))
		.ok()
		.map(|v| PathBuf::from(v.trim()))
		.filter(|p| !p.as_os_str().is_empty())
}

/// `dacru adopt <dir>` / `dacru adopt --undo <dir>`.
pub fn run(data: &Path, dir: &Path, undo: bool) -> i32 {
	if undo {
		return run_undo(data, dir);
	}
	let Ok(root) = std::path::absolute(dir) else {
		eprintln!("Couldn't make sense of {}.", dir.display());
		return 1;
	};
	match fs::symlink_metadata(&root) {
		Ok(md) if md.file_type().is_symlink() => {
			println!(
				"{} is already a window — `dacru adopt --undo {}` puts the originals back.",
				root.display(),
				dir.display()
			);
			return 0;
		},
		Ok(md) if !md.is_dir() => {
			eprintln!("{} isn't a folder — adopt takes a folder.", dir.display());
			return 1;
		},
		Ok(_) => {},
		Err(err) => {
			eprintln!("Couldn't read {}: {err}", dir.display());
			return 1;
		},
	}
	let Some(token) = client::secret::FileToken::new(data.join("token")).get() else {
		eprintln!("Sign in first: `dacru login <user> --node <url>`.");
		return 1;
	};
	// The window needs somewhere to point — refuse politely without a mount
	let Some(mount) = mount_dir(data).filter(|m| m.join("hosts").is_dir()) else {
		eprintln!("Your mount isn't up — `dacru mount <dir>` in another terminal first.");
		return 1;
	};
	if root.starts_with(&mount) {
		eprintln!("That's already inside the mount — nothing to adopt.");
		return 1;
	}

	println!(
		"This is the cutover: {} becomes a window into your node.",
		root.display()
	);
	println!("Checking every byte first...");
	let outcome = match ingest::run_local(data, &root, false) {
		Ok(o) => o,
		Err(err) => {
			eprintln!("Couldn't read the folder: {err}");
			return 1;
		},
	};
	let cfg = send::config(crate::node_url(data, None));
	let rt = tokio::runtime::Runtime::new().expect("a tokio runtime");
	let entries = match send::entries_of(&outcome.manifest) {
		Ok(v) => v,
		Err(err) => {
			eprintln!("Couldn't read the manifest back: {err}");
			return 1;
		},
	};
	let sent = match rt.block_on(send::send(&cfg, Some(&token), &root, &entries, true)) {
		Ok(stats) => stats,
		Err(why) => {
			eprintln!("Couldn't reach your node: {why}");
			eprintln!("Nothing was moved — run this again when it's back.");
			return 1;
		},
	};
	if !sent.refused.is_empty() {
		send::receipt_refusals(&outcome.receipt, &entries, &sent.refused).ok();
		eprintln!(
			"Your node refused {} — see the receipt: {}",
			fmt_count(sent.refused.len()),
			outcome.receipt.display()
		);
		eprintln!("Nothing was moved.");
		return 1;
	}
	// The audit: every manifest hash, answered present — no trust in the
	// send's bookkeeping, just the have-protocol asked fresh
	let have = |hashes: &[String]| rt.block_on(batch::have(&cfg, Some(&token), hashes));
	let audited = match audit(&outcome.manifest, &have) {
		Ok(a) => a,
		Err(why) => {
			eprintln!("Couldn't verify: {why}");
			eprintln!("Nothing was moved.");
			return 1;
		},
	};
	if !audited.missing.is_empty() {
		eprintln!(
			"Your node is missing {} of {} files — nothing was moved:",
			fmt_count(audited.missing.len()),
			fmt_count(audited.files)
		);
		for path in audited.missing.iter().take(5) {
			eprintln!("  {path}");
		}
		if audited.missing.len() > 5 {
			eprintln!("  ...and {} more.", fmt_count(audited.missing.len() - 5));
		}
		eprintln!("Run `dacru ingest {}` and try again.", dir.display());
		return 1;
	}
	// The busy check: a second quiet scan — anything that changed since
	// the first is somebody still writing
	match settled(data, &root) {
		Ok(true) => {},
		Ok(false) => {
			eprintln!(
				"Something's still writing in {} — let it finish and run this again.",
				root.display()
			);
			eprintln!("Nothing was moved.");
			return 1;
		},
		Err(err) => {
			eprintln!("Couldn't re-check the folder: {err}");
			return 1;
		},
	}
	println!(
		"Verified — all {} files ({}) are on your node.",
		fmt_count(audited.files),
		fmt_bytes(audited.bytes)
	);
	if outcome.skipped_bytes > 0 {
		println!(
			"The receipt accounts for {} you can rebuild.",
			fmt_bytes(outcome.skipped_bytes)
		);
	}

	// Where the window points: this machine's attic by default, or a spot
	// you organized in tree/
	let target = match ask(
		"Point it at your machine's attic or your organized tree? [hosts]/tree: ",
	) {
		Some(v) if v.trim() == "tree" => {
			let Some(rel) = ask("Where under tree/? (e.g. Photos/2019): ") else {
				println!("Left alone.");
				return 0;
			};
			mount.join(crate::canon::TREE_NAME).join(rel.trim())
		},
		Some(_) => {
			let rel: PathBuf = root.components().skip(1).collect();
			mount
				.join(crate::hosts::HOSTS_NAME)
				.join(send::hostname())
				.join(rel)
		},
		None => {
			println!("Left alone.");
			return 0;
		},
	};
	if !target.is_dir() {
		eprintln!(
			"The mount doesn't show {} yet — nothing was moved.",
			target.display()
		);
		return 1;
	}

	let now = clock::now_secs();
	let root_name = root
		.file_name()
		.map(|n| n.to_string_lossy().into_owned())
		.unwrap_or_else(|| "folder".into());
	let name = trash_name(data, &root_name, now);
	println!("This moves your files. The originals stay in your trash until YOU empty it.");
	println!(
		"  {} -> {}",
		root.display(),
		trash_dir(data).join(&name).display()
	);
	println!(
		"  {} becomes a link to {}",
		root.display(),
		target.display()
	);
	if !yes() {
		println!("Left alone.");
		return 0;
	}
	match swap(&root, &trash_dir(data), &name, &target) {
		Ok(kept) => {
			record(data, Adoption {
				dir: root.to_string_lossy().into_owned(),
				trash: name,
				target: target.to_string_lossy().into_owned(),
				at: now,
			})
			.ok();
			println!("Done — {} now lives on your node.", root.display());
			println!(
				"The originals wait in {} — `dacru trash` to see them, `dacru adopt --undo {}` to go back.",
				kept.display(),
				dir.display()
			);
			0
		},
		Err(err) if err.raw_os_error() == Some(libc::EXDEV) => {
			eprintln!(
				"Your trash ({}) sits on a different disk than {} — the swap must be one atomic rename.",
				trash_dir(data).display(),
				root.display()
			);
			eprintln!("Point --data at the same disk and run this again. Nothing was moved.");
			1
		},
		Err(err) => {
			eprintln!("Couldn't swap: {err}");
			1
		},
	}
}

fn run_undo(data: &Path, dir: &Path) -> i32 {
	let Ok(root) = std::path::absolute(dir) else {
		eprintln!("Couldn't make sense of {}.", dir.display());
		return 1;
	};
	let root_str = root.to_string_lossy().into_owned();
	let Some(rec) = records(data).into_iter().find(|a| a.dir == root_str) else {
		eprintln!(
			"I have no record of adopting {} — nothing to undo.",
			root.display()
		);
		return 1;
	};
	let kept = trash_dir(data).join(&rec.trash);
	if !kept.is_dir() {
		eprintln!("That trash was emptied — the copies on your node are the only ones now.");
		return 1;
	}
	match put_back(&root, &kept) {
		Ok(()) => {
			forget(data, &root_str).ok();
			println!("Put back — {} is local again.", root.display());
			0
		},
		Err(err) => {
			eprintln!("Couldn't put it back: {err}");
			1
		},
	}
}

/// `dacru trash` / `dacru trash --empty <name>`.
pub fn trash_cmd(data: &Path, empty: Option<String>) -> i32 {
	let Some(name) = empty else {
		let held = trash_list(data);
		if held.is_empty() {
			println!("Your trash is empty.");
			return 0;
		}
		for e in held {
			println!(
				"{}  {}  {}",
				e.name,
				fmt_bytes(e.bytes),
				clock::date_time(e.when)
			);
		}
		println!("`dacru trash --empty <name>` lets one go.");
		return 0;
	};
	let path = trash_dir(data).join(&name);
	if !path.is_dir() {
		eprintln!("There's no '{name}' in your trash.");
		return 1;
	}
	println!("This lets {name} go for good.");
	println!("After this, the copies on your node are the only ones.");
	if !yes() {
		println!("Left alone.");
		return 0;
	}
	match fs::remove_dir_all(&path) {
		Ok(()) => {
			println!("Gone.");
			0
		},
		Err(err) => {
			eprintln!("Couldn't empty it: {err}");
			1
		},
	}
}

#[cfg(test)]
mod tests {
	use std::sync::atomic::{AtomicU32, Ordering};

	use super::*;

	/// A scratch folder that takes itself away — kept on panic for the
	/// post-mortem, like the ingest tests'.
	struct TmpDir(PathBuf);

	impl TmpDir {
		fn new(tag: &str) -> Self {
			static NTH: AtomicU32 = AtomicU32::new(0);
			let path = std::env::temp_dir().join(format!(
				"dacru_adopt_{tag}_{}_{}",
				std::process::id(),
				NTH.fetch_add(1, Ordering::Relaxed)
			));
			fs::create_dir_all(&path).unwrap();
			Self(path)
		}

		fn path(&self) -> &Path { &self.0 }
	}

	impl Drop for TmpDir {
		fn drop(&mut self) {
			if !std::thread::panicking() {
				fs::remove_dir_all(&self.0).ok();
			}
		}
	}

	fn put(dir: &Path, rel: &str, contents: &str) {
		let path = dir.join(rel);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(path, contents).unwrap();
	}

	/// The fixture: a folder pipelined into a manifest, no wire.
	fn pipelined(root: &Path, out: &Path) -> crate::ingest::Outcome {
		crate::ingest::ingest(root, out, false, None).unwrap()
	}

	#[test]
	fn a_full_node_audits_clean_and_a_gap_names_its_path() {
		let tmp = TmpDir::new("audit");
		let root = tmp.path().join("Photos");
		put(&root, "lake.jpg", "water");
		put(&root, "trips/dunes.jpg", "sand");
		let o = pipelined(&root, &tmp.path().join("out"));

		// A node that has everything: the swap may proceed
		let full = |_: &[String]| Ok(Vec::new());
		let a = audit(&o.manifest, &full).unwrap();
		assert_eq!((a.files, a.missing.len()), (2, 0));
		assert_eq!(a.bytes, 9);

		// A node missing one hash: the gap is named by path, and refuses
		let hole = blake3::hash(b"sand").to_hex().to_string();
		let gappy = move |_: &[String]| Ok(vec![hole.clone()]);
		let a = audit(&o.manifest, &gappy).unwrap();
		assert_eq!(a.missing, vec!["trips/dunes.jpg".to_string()]);
	}

	#[test]
	fn the_swap_and_undo_round_trip() {
		let tmp = TmpDir::new("swap");
		let data = tmp.path().join("data");
		let root = tmp.path().join("Photos");
		put(&root, "lake.jpg", "water");
		// Any real directory works as a target — the ceremony checks it
		// exists, the swap just points at it
		let target = tmp.path().join("mount_spot");
		fs::create_dir_all(&target).unwrap();

		let kept = swap(&root, &trash_dir(&data), "Photos_20260830-114233", &target).unwrap();
		// The originals sit whole in the trash…
		assert_eq!(fs::read_to_string(kept.join("lake.jpg")).unwrap(), "water");
		// …and the folder is now a window pointing at the target
		let md = fs::symlink_metadata(&root).unwrap();
		assert!(md.file_type().is_symlink());
		assert_eq!(fs::read_link(&root).unwrap(), target);

		// Undo: the window comes down, the originals come back
		put_back(&root, &kept).unwrap();
		assert!(fs::symlink_metadata(&root).unwrap().is_dir());
		assert_eq!(fs::read_to_string(root.join("lake.jpg")).unwrap(), "water");
		assert!(!kept.exists(), "the trash entry moved back, not copied");
	}

	#[test]
	fn a_swap_refuses_to_clobber_a_trash_entry_and_undo_refuses_a_squatter() {
		let tmp = TmpDir::new("refuse");
		let data = tmp.path().join("data");
		let root = tmp.path().join("Docs");
		put(&root, "a.txt", "a");
		let target = tmp.path().join("spot");
		fs::create_dir_all(&target).unwrap();
		fs::create_dir_all(trash_dir(&data).join("Docs_1")).unwrap();
		assert_eq!(
			swap(&root, &trash_dir(&data), "Docs_1", &target)
				.unwrap_err()
				.kind(),
			io::ErrorKind::AlreadyExists
		);
		assert!(root.is_dir(), "a refusal moves nothing");

		// A real swap, then something lands where the window was
		let kept = swap(&root, &trash_dir(&data), "Docs_2", &target).unwrap();
		fs::remove_file(&root).unwrap();
		fs::create_dir_all(&root).unwrap();
		assert_eq!(
			put_back(&root, &kept).unwrap_err().kind(),
			io::ErrorKind::AlreadyExists,
			"undo never clobbers what a human put there"
		);
	}

	#[test]
	fn trash_lists_what_it_holds_and_a_name_clash_counts_up() {
		let tmp = TmpDir::new("trash");
		let data = tmp.path().join("data");
		assert!(
			trash_list(&data).is_empty(),
			"no trash dir is an empty trash"
		);
		let root = tmp.path().join("Music");
		put(&root, "song.mp3", "la la la");
		let target = tmp.path().join("spot");
		fs::create_dir_all(&target).unwrap();
		let name = trash_name(&data, "Music", 1_562_198_400);
		assert_eq!(name, "Music_20190704-000000");
		swap(&root, &trash_dir(&data), &name, &target).unwrap();

		let held = trash_list(&data);
		assert_eq!(held.len(), 1);
		assert_eq!(held[0].name, name);
		assert_eq!(held[0].bytes, 8);

		// The same second again: the name counts up instead of clashing
		assert_eq!(
			trash_name(&data, "Music", 1_562_198_400),
			"Music_20190704-000000_2"
		);

		// Emptying frees it — and an undo after that says so plainly
		// (mechanics here; the wording lives in `run_undo`)
		fs::remove_dir_all(trash_dir(&data).join(&name)).unwrap();
		assert!(trash_list(&data).is_empty());
	}

	#[test]
	fn adoption_records_survive_and_forget() {
		let tmp = TmpDir::new("records");
		let data = tmp.path().to_owned();
		let a = Adoption {
			dir: "/home/anna/Photos".into(),
			trash: "Photos_20260830-114233".into(),
			target: "/mnt/tale/hosts/anna-laptop/home/anna/Photos".into(),
			at: 7,
		};
		record(&data, a.clone()).unwrap();
		assert_eq!(records(&data), vec![a.clone()]);
		// Recording the same dir again replaces, never duplicates
		let b = Adoption { at: 9, ..a.clone() };
		record(&data, b.clone()).unwrap();
		assert_eq!(records(&data), vec![b]);
		forget(&data, &a.dir).unwrap();
		assert!(records(&data).is_empty());
	}

	#[test]
	fn a_dir_still_being_written_reads_busy() {
		let tmp = TmpDir::new("busy");
		let data = tmp.path().join("data");
		fs::create_dir_all(&data).unwrap();
		let root = tmp.path().join("Inbox");
		put(&root, "report.pdf", "v1");
		// The first scan (the ceremony's verify)…
		crate::ingest::run_local(&data, &root, false).unwrap();
		// …then a writer touches a file before the settle check
		put(&root, "report.pdf", "v2 — longer");
		assert!(
			!settled(&data, &root).unwrap(),
			"a change between scans is busy"
		);
		// And once the writer's done, the same check settles
		assert!(settled(&data, &root).unwrap());
	}
}
