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
	fs,
	io::{self, BufRead, Write},
	path::{Path, PathBuf},
};

use client::batch;
use serde::{Deserialize, Serialize};

use crate::{
	atomic, clock, fmt, ingest,
	manifest::{self, OnBadLine},
	paths, receipt, send, session,
	walk::du,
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
pub fn trash_dir(data: &Path) -> PathBuf { paths::trash(data) }

/// Every adoption on record.
pub fn records(data: &Path) -> Vec<Adoption> {
	fs::read_to_string(paths::adopted(data))
		.ok()
		.and_then(|v| serde_json::from_str(&v).ok())
		.unwrap_or_default()
}

/// Whole file, through the one writer that fsyncs before it renames — the
/// copy here didn't, and this file is what `--undo` reads.
fn save_records(data: &Path, records: &[Adoption]) -> io::Result<()> {
	fs::create_dir_all(data)?;
	atomic::write(
		&paths::adopted(data),
		serde_json::to_string_pretty(records)?.as_bytes(),
	)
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
// `have` is the seam itself: the closure signature is the interface.
#[allow(
	clippy::type_complexity,
	reason = "`have` is the wire's seam — a closure signature, spelled where the seam is"
)]
pub fn audit(
	manifest: &Path,
	have: &dyn Fn(&[String]) -> Result<Vec<String>, String>,
) -> Result<Audited, String> {
	// Strictly: a cutover must not be authorised by a manifest we can only
	// read most of (D6).
	let (rows, _) = manifest::read(manifest, OnBadLine::Fail)
		.map_err(|err| format!("couldn't read the manifest back: {err}"))?;
	let unique = manifest::unique_hashes(&rows);
	let missing_hashes = have(&unique)?;
	let named = manifest::path_of(&rows);
	let mut missing: Vec<String> = missing_hashes
		.iter()
		.map(|h| named.get(h.as_str()).unwrap_or(&"?").to_string())
		.collect();
	missing.sort();
	missing.dedup();
	Ok(Audited {
		files: rows.len(),
		bytes: rows.iter().map(|e| e.size).sum(),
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
				bytes: du(&e.path()),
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

pub use crate::receipt::Unwindowed;

/// How many the shout names before it points at the receipt.
const SHOUT: usize = 8;

/// The receipt, read back for the one question the ceremony can't answer
/// on its own: what did we decide not to carry, that this folder is about
/// to stop holding?
///
/// The parse itself is [`receipt::parse_unwindowed`] — it lives beside the
/// writer whose lines it reads, which is the only place it can be kept
/// honest (D7).
pub fn unwindowed(at: &Path) -> Vec<Unwindowed> {
	receipt::parse_unwindowed(&fs::read_to_string(at).unwrap_or_default())
}

/// Named, not hinted at. The receipt has held these lines all along; the
/// person about to swap a folder for a window has to see them without
/// going looking for them.
pub fn shout(left: &[Unwindowed]) -> String {
	if left.is_empty() {
		return String::new();
	}
	let width = left
		.iter()
		.take(SHOUT)
		.map(|u| u.rel.len())
		.max()
		.unwrap_or(0);
	let mut s = String::from("Heads up — the window won't show these:\n");
	s.push_str(&fmt::top_n(
		left,
		SHOUT,
		|u| format!("{:<width$}  {:>8}  {}", u.rel, fmt::bytes(u.bytes), u.why),
		", all in the receipt",
	));
	s.push_str("Your trash keeps the originals until you empty it.\n");
	s
}

/// Two quiet scans, back to back: anything hashed by the second changed
/// under us — somebody's still writing. Best-effort, and cheap: the
/// second scan reuses every unchanged hash.
///
/// Asked twice by the ceremony (R15): once before it starts asking
/// questions, and again after the last `yes` — two unbounded prompts sat
/// between the check and the rename, and anything written during that
/// think-time went to the trash unverified.
pub fn settled(data: &Path, root: &Path) -> io::Result<bool> {
	let again = ingest::run_local(data, root, false)?;
	Ok(again.hashed == 0)
}

/// How many of a list the ceremony names before it points at the receipt.
const NAMED: usize = 5;

// ── the CLI ────────────────────────────────────────────────────────────

fn ask(prompt: &str) -> Option<String> {
	print!("{prompt}");
	io::stdout().flush().ok();
	io::stdin().lock().lines().next().and_then(|l| l.ok())
}

fn yes() -> bool {
	matches!(ask("Type 'yes' to continue: "), Some(v) if v.trim() == "yes")
}

/// `dacru adopt <dir>` / `dacru adopt --undo <dir>`.
///
/// The window has to point at *this* data dir's own mount, really up: the
/// marker this data dir's mount left behind, confirmed by the kernel's
/// table ([`crate::rules::mount_here`]) — never the marker a crash can
/// leave pointing at a folder nobody serves, and never a dacru mount
/// another data dir started.
pub fn run(data: &Path, dir: &Path, undo: bool) -> i32 {
	run_with(data, dir, undo, crate::rules::mount_here(data))
}

/// The same, with the mount handed in — what the M6 gate uses, the way
/// [`crate::rules::House::new`] takes its mounts: no suite here puts a
/// real FUSE session in the loop, so the attic it lays out itself is the
/// mount as far as the ceremony is concerned.
pub fn run_with(data: &Path, dir: &Path, undo: bool, mount: Option<PathBuf>) -> i32 {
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
	// C2: from here on the root is canonical — the same spelling `ingest`
	// uses, so one folder can't grow two working dirs and be hashed and
	// filed twice. The symlink check above had to come first: a folder that
	// is *already* a window is a link, and canonicalizing it would follow it
	// into the mount and lose that answer.
	let root = match root.canonicalize() {
		Ok(root) => root,
		Err(err) => {
			eprintln!("Couldn't read {}: {err}", dir.display());
			return 1;
		},
	};
	let token = match session::signed_in(data) {
		Ok((_, token)) => token,
		Err(line) => {
			eprintln!("{line}");
			return 1;
		},
	};
	// The window needs somewhere to point — refuse politely without a mount
	let Some(mount) = mount else {
		eprintln!("Your mount isn't up — `dacru mount <dir>` in another terminal first.");
		return 1;
	};
	if root.starts_with(&mount) {
		eprintln!("That's already inside the mount — nothing to adopt.");
		return 1;
	}
	// And the inverse: a root that *holds* the house. Adopting `~` would
	// rename the trash into itself, and point the mount at the folder the
	// mount is showing.
	let house = crate::rules::House::new(data, std::slice::from_ref(&mount));
	let holds = house.inside(&root);
	if !holds.is_empty() {
		for wall in holds {
			eprintln!("{}", wall.holding());
		}
		eprintln!("Adopt a folder that doesn't hold them — one level down is fine.");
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
	let cfg = send::config(crate::door_url(data));
	let rt = session::runtime();
	let entries = match send::entries_of(&outcome.manifest) {
		Ok(v) => v,
		Err(err) => {
			eprintln!("Couldn't read the manifest back: {err}");
			return 1;
		},
	};
	let run = batch::run_id();
	let gate = send::SendGate::new();
	// The tree this files is this install's machine tree, keyed by its
	// device key like every ingest (`docs/anchor.md`) — the folder adopted
	// here is the mount's, not another machine's
	let machine = match crate::machine::identity(data, None, None) {
		Ok(machine) => machine,
		Err(why) => {
			eprintln!("{why}");
			return 1;
		},
	};
	let sent = match rt.block_on(send::send(
		&cfg,
		Some(&token),
		&run,
		&root,
		&entries,
		true,
		// Adopt is one run: one whole plan
		true,
		&gate,
		send::slice_bytes(),
		&machine,
	)) {
		Ok(stats) => stats,
		Err(why) => {
			eprintln!("Couldn't reach your node: {why}");
			eprintln!("Nothing was moved — run this again when it's back.");
			return 1;
		},
	};
	if !sent.refused.is_empty() {
		// The receipt is where the person is about to be sent for the full
		// list, so a receipt we couldn't write is worth a line of its own —
		// this used to be an `.ok()` (D7).
		if let Err(err) = send::receipt_refusals(&outcome.receipt, &entries, &sent.refused) {
			eprintln!(
				"Couldn't write the refusals into {} ({err}).",
				outcome.receipt.display()
			);
		}
		// Named like the audit names its missing: the person deciding on a
		// cutover sees *what* stayed home and why, not just a count
		let rel = manifest::path_of(&entries);
		eprintln!(
			"Your node refused {} — nothing was moved:",
			fmt::count(sent.refused.len())
		);
		eprint!(
			"{}",
			fmt::top_n(
				&sent.refused,
				NAMED,
				|r| format!("{}: {}", rel.get(r.hash.as_str()).unwrap_or(&"?"), r.why),
				""
			)
		);
		eprintln!(
			"The full list is in the receipt: {}",
			outcome.receipt.display()
		);
		return 1;
	}
	// The audit: every manifest hash, answered present — no trust in the
	// send's bookkeeping, just the have-protocol asked fresh
	let have = |hashes: &[String]| {
		rt.block_on(batch::have(
			&cfg,
			Some(&token),
			batch::Run::of(&run),
			hashes,
		))
	};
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
			fmt::count(audited.missing.len()),
			fmt::count(audited.files)
		);
		eprint!("{}", fmt::top_n(&audited.missing, NAMED, |p| p.clone(), ""));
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
	// The run got all the way here — the send, the refusal check, the have
	// audit and the settle all passed: say so, so the box can call it `sent`
	// now instead of after its quiet window. The refusal path above said
	// nothing (nothing was moved) and neither do the wire errors.
	send::announce_end(&cfg, Some(&token), &run);
	println!(
		"Verified — all {} files ({}) are on your node (run {run}).",
		fmt::count(audited.files),
		fmt::bytes(audited.bytes)
	);
	if outcome.skipped_bytes > outcome.secret_bytes {
		println!(
			"The receipt accounts for {} you can rebuild.",
			fmt::bytes(outcome.skipped_bytes - outcome.secret_bytes)
		);
	}
	if outcome.secret_bytes > 0 {
		println!(
			"Your secrets stayed home ({}).",
			fmt::bytes(outcome.secret_bytes)
		);
	}
	// A total is a whisper. What the ladder left behind is exactly what
	// this folder stops holding the moment it becomes a window, so it gets
	// named here — before the one question that moves files.
	print!("{}", shout(&unwindowed(&outcome.receipt)));

	// Where the window points: this machine's attic by default, or a folder
	// you organized yourself — which lives at the mount root now, not behind
	// a `tree/` door (docs/kurji.md's four doors).
	let target =
		match ask("Point it at your machine's attic or a folder of your own? [hosts]/mine: ")
		{
			Some(v) if v.trim() == "mine" => {
				let Some(rel) = ask("Which folder? (e.g. Photos/2019): ") else {
					println!("Left alone.");
					return 0;
				};
				mount.join(rel.trim())
			},
			Some(_) => {
				let rel: PathBuf = root.components().skip(1).collect();
				mount
					.join(crate::hosts::HOSTS_NAME)
					.join(session::hostname())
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
	// R15: the quiet check above happened *before* two unbounded prompts, so
	// anything written while somebody was reading the question went to the
	// trash unverified. Ask again, now that nothing else stands between here
	// and the rename.
	match settled(data, &root) {
		Ok(true) => {},
		Ok(false) => {
			eprintln!(
				"Something started writing in {} while we talked — let it finish and run this \
				 again.",
				root.display()
			);
			eprintln!("Nothing was moved.");
			return 1;
		},
		Err(err) => {
			eprintln!("Couldn't re-check the folder: {err}");
			eprintln!("Nothing was moved.");
			return 1;
		},
	}
	// R15's other half: the record used to be written *after* the swap, so a
	// crash in between left the window up with no way to undo it. It goes
	// down first and is taken back if the swap never lands.
	let adoption = Adoption {
		dir: root.to_string_lossy().into_owned(),
		trash: name.clone(),
		target: target.to_string_lossy().into_owned(),
		at: now,
	};
	if let Err(err) = record(data, adoption) {
		eprintln!("Couldn't write down the adoption ({err}) — nothing was moved.");
		return 1;
	}
	match swap(&root, &trash_dir(data), &name, &target) {
		Ok(kept) => {
			println!("Done — {} now lives on your node.", root.display());
			println!(
				"The originals wait in {} — `dacru trash` to see them, `dacru adopt --undo {}` to go back.",
				kept.display(),
				dir.display()
			);
			0
		},
		Err(err) if err.raw_os_error() == Some(libc::EXDEV) => {
			forget(data, &root.to_string_lossy()).ok();
			eprintln!(
				"Your trash ({}) sits on a different disk than {} — the swap must be one atomic rename.",
				trash_dir(data).display(),
				root.display()
			);
			eprintln!("Point --data at the same disk and run this again. Nothing was moved.");
			1
		},
		Err(err) => {
			forget(data, &root.to_string_lossy()).ok();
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
	// The record was written under the canonical spelling (C2). The folder
	// itself must *not* be resolved — after the swap it is a symlink, and
	// following it lands in the mount — so only its parent is.
	let rooted = root
		.parent()
		.and_then(|p| p.canonicalize().ok())
		.zip(root.file_name())
		.map(|(p, name)| p.join(name))
		.unwrap_or_else(|| root.clone());
	let root_str = rooted.to_string_lossy().into_owned();
	let straight = root.to_string_lossy().into_owned();
	let Some(rec) = records(data)
		.into_iter()
		.find(|a| a.dir == root_str || a.dir == straight)
	else {
		eprintln!(
			"I have no record of adopting {} — nothing to undo.",
			root.display()
		);
		return 1;
	};
	let root = PathBuf::from(&rec.dir);
	let root_str = rec.dir.clone();
	let kept = trash_dir(data).join(&rec.trash);
	if !kept.is_dir() {
		// The record goes down before the rename does (R15), so a crash in
		// that window leaves one for an adoption that never happened. A
		// folder that is still a plain folder is the tell.
		if fs::symlink_metadata(&root).is_ok_and(|md| md.is_dir()) {
			forget(data, &root_str).ok();
			println!(
				"Nothing was moved after all — {} is still yours.",
				root.display()
			);
			return 0;
		}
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
				fmt::bytes(e.bytes),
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
	use common::test_env::TmpDir;

	use super::*;

	/// The workspace's one guard (docs/dedup_2026-08-30.md 2.16) — this
	/// module's copy kept the folder on panic *silently*; the shared one
	/// announces the kept path for the post-mortem.
	fn tmp_dir(tag: &str) -> TmpDir { TmpDir::new("dacru_adopt", tag) }

	fn put(dir: &Path, rel: &str, contents: &str) {
		let path = dir.join(rel);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(path, contents).unwrap();
	}

	/// The fixture: a folder pipelined into a manifest, no wire — and no
	/// house, since these roots hold none of it.
	fn pipelined(root: &Path, out: &Path) -> crate::ingest::Outcome {
		let mut ground = crate::walk::Ground::of(crate::rules::House::new(
			Path::new("/nonexistent/dacru"),
			&[],
		));
		crate::ingest::ingest(root, out, false, None, &mut ground).unwrap()
	}

	#[test]
	fn a_full_node_audits_clean_and_a_gap_names_its_path() {
		let tmp = tmp_dir("audit");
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
		let tmp = tmp_dir("swap");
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
		let tmp = tmp_dir("refuse");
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
		let tmp = tmp_dir("trash");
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
		let tmp = tmp_dir("records");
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

	/// The inverse of the inside-the-mount refusal: a root that *holds* the
	/// house. Adopting `~` would rename the trash into itself.
	#[test]
	fn a_root_that_holds_the_house_is_refused_by_name() {
		let tmp = tmp_dir("holds");
		let home = tmp.path().join("home");
		let data = home.join(".local/share/dacru");
		let mount = home.join("tale");
		fs::create_dir_all(data.join("trash")).unwrap();
		fs::create_dir_all(mount.join("hosts")).unwrap();
		put(&home, "Photos/lake.jpg", "water");
		let house = crate::rules::House::new(&data, std::slice::from_ref(&mount));

		let said: Vec<String> = house.inside(&home).iter().map(|w| w.holding()).collect();
		assert_eq!(said.len(), 2, "both walls named: {said:?}");
		assert!(
			said
				.iter()
				.any(|s| s.contains("Your mount") && s.contains("point at itself")),
			"{said:?}"
		);
		assert!(
			said
				.iter()
				.any(|s| s.contains("trash and token") && s.contains("into your own trash")),
			"{said:?}"
		);
		// The folder beside them adopts fine — the refusal is about holding
		// the house, not about being near it
		assert!(house.inside(&home.join("Photos")).is_empty());
	}

	/// A working tree under a `hosts/`-pointed target is the loud case:
	/// the bytes stayed home, the window won't show them, and the person
	/// must see that without opening the receipt.
	#[test]
	fn the_ceremony_shouts_about_what_the_window_wont_show() {
		let tmp = tmp_dir("shout");
		let root = tmp.path().join("Work");
		put(&root, "notes/lease.txt", "the lease clause");
		// A clone with a remote: receipted, its bytes stay home
		let repo = root.join("code/talebox");
		put(&repo, "src/main.rs", "fn main() {}");
		crate::git::sh(&repo, &["init", "-q"]);
		crate::git::sh(&repo, &["add", "."]);
		crate::git::sh(&repo, &["commit", "-q", "-m", "one"]);
		crate::git::sh(&repo, &[
			"remote",
			"add",
			"origin",
			"https://example.com/talebox.git",
		]);
		// And a rebuildable folder, for the second line
		put(&root, "site/node_modules/x.js", "module.exports = 1");

		let o = pipelined(&root, &tmp.path().join("out"));
		let left = unwindowed(&o.receipt);
		let said = shout(&left);

		// The working tree first, named, with the remote you'd clone from
		assert!(
			said.starts_with("Heads up — the window won't show these:\n"),
			"{said}"
		);
		assert_eq!(left[0].rel, "code/talebox", "git first: {said}");
		assert!(
			said.contains("a git clone — https://example.com/talebox.git"),
			"{said}"
		);
		assert!(said.contains("site/node_modules"), "{said}");
		assert!(said.contains("rebuildable — node_modules"), "{said}");
		assert!(
			said.contains("Your trash keeps the originals until you empty it."),
			"{said}"
		);
		// And what did ride is not in the shout
		assert!(!said.contains("lease.txt"), "{said}");
	}

	#[test]
	fn a_clean_folder_gets_no_shout_and_a_long_list_points_at_the_receipt() {
		let tmp = tmp_dir("quiet_shout");
		let root = tmp.path().join("Photos");
		put(&root, "lake.jpg", "water");
		let o = pipelined(&root, &tmp.path().join("out"));
		assert_eq!(shout(&unwindowed(&o.receipt)), "", "nothing left behind");

		// More than the shout names: the tail points at the receipt rather
		// than scrolling a home's worth of caches past somebody
		let receipt = tmp.path().join("many.txt");
		let lines: String = (0..SHOUT + 3)
			.map(|n| format!("skip\tnode_modules\tproj{n}/node_modules\t{n}\n"))
			.collect();
		fs::write(&receipt, lines).unwrap();
		let said = shout(&unwindowed(&receipt));
		assert!(
			said.contains("...and 3 more, all in the receipt."),
			"{said}"
		);
	}

	#[test]
	fn a_dir_still_being_written_reads_busy() {
		let tmp = tmp_dir("busy");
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

		// R15: the ceremony asks twice, because two unbounded prompts sit
		// between the first answer and the rename. A file written during
		// think-time is caught by the second ask, not swept to the trash.
		put(&root, "report.pdf", "v3 — while they read the question");
		assert!(
			!settled(&data, &root).unwrap(),
			"think-time writes are seen"
		);
		assert!(settled(&data, &root).unwrap());
	}

	/// R15's other half: the record used to be written *after* the swap, so
	/// a crash in that window left a window up and no way to undo it. It
	/// goes down first — and a record for a swap that never landed is
	/// recognised for what it is, not reported as an emptied trash.
	#[test]
	fn a_record_for_a_swap_that_never_landed_is_taken_back() {
		let tmp = tmp_dir("staged");
		let data = tmp.path().join("data");
		let root = tmp.path().join("Photos");
		put(&root, "lake.jpg", "water");
		// Exactly the state a crash between the record and the rename leaves
		record(&data, Adoption {
			dir: root.to_string_lossy().into_owned(),
			trash: "Photos_20260909-114233".into(),
			target: tmp.path().join("spot").to_string_lossy().into_owned(),
			at: 7,
		})
		.unwrap();
		assert_eq!(records(&data).len(), 1);

		// The folder is still a plain folder, so nothing was moved — say so
		// rather than "that trash was emptied", and take the record back
		assert_eq!(run_undo(&data, &root), 0);
		assert!(records(&data).is_empty(), "the stale record is gone");
		assert!(root.is_dir(), "and the folder was never touched");
		assert_eq!(fs::read_to_string(root.join("lake.jpg")).unwrap(), "water");

		// A real adoption whose trash really was emptied still says so
		let target = tmp.path().join("spot");
		fs::create_dir_all(&target).unwrap();
		let name = trash_name(&data, "Photos", 7);
		let kept = swap(&root, &trash_dir(&data), &name, &target).unwrap();
		record(&data, Adoption {
			dir: root.to_string_lossy().into_owned(),
			trash: name,
			target: target.to_string_lossy().into_owned(),
			at: 7,
		})
		.unwrap();
		fs::remove_dir_all(&kept).unwrap();
		assert_eq!(run_undo(&data, &root), 1, "an emptied trash is a refusal");
		assert_eq!(records(&data).len(), 1, "…and the record stays");
	}
}
