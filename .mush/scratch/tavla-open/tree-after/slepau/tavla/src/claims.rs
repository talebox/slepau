//! The reference registry's second customer (`docs/anchor.md`, M0d).
//!
//! Generated images are not derivable — same prompt, different image — so
//! they live in kurji as the asking user's own records, and conversations
//! reference them as `/kurji/<id>`. kurji holds the registry that keeps
//! those bytes alive; this module keeps it told, the way chunk's
//! `claims.rs` does for notes: a background task wakes when a conversation
//! is saved, re-derives every conversation's references off the files on
//! disk — the read is whole-disk, the regex behind it is per file version
//! ([`SCANNED`]) — and states them as idempotent per-conversation sets.
//!
//! Self-healing by construction: a missed wake is caught by the boot-time
//! full statement, a failed send by the retry (which resends the statement
//! it already computed, never rescanning — [`Reconcile`]), a kurji that
//! lost its DB by the next full statement. A reference can dangle for a
//! debounce — the same named, bounded cost chunk pays.

use std::{
	collections::{BTreeSet, HashMap},
	path::{Path, PathBuf},
	sync::{Arc, LazyLock, Mutex},
};

use common::{
	proquint::Quintable,
	utils::{MutexRecover, REGEX_PROQUINT},
};
use lazy_static::lazy_static;
use log::{error, info, warn};
use regex::Regex;
use tokio::sync::{Notify, watch};

use crate::config::{data_dir, kurji_url};

/// A burst of saves is one statement.
const DEBOUNCE: std::time::Duration = std::time::Duration::from_secs(2);
/// How long a failed statement waits before restating. Short enough that
/// the boot race — this task can say its first word before kurji has bound
/// — heals in one beat.
const RETRY: std::time::Duration = std::time::Duration::from_secs(5);

lazy_static! {
	/// `/kurji/<id>` wherever it appears in a saved conversation — the
	/// markdown image the model wrote *and* the `"url"` in a stored tool
	/// result are both this shape.
	///
	/// `/media/<id>` too, and forever: conversations are markdown on disk,
	/// and every one written before `docs/kurji.md`'s seam 5 spells it that
	/// way. The service renamed; what people already wrote did not.
	static ref REGEX_REFS: Regex =
		Regex::new(&format!(r"/(?:kurji|media)/({REGEX_PROQUINT})")).unwrap();

	static ref SAVED: Notify = Notify::new();
}

/// A conversation moved; the reconciler should debounce and restate.
/// Called by `conversation::save_conversation` — cheap, coalescing, sync.
pub fn notify_saved() { SAVED.notify_one(); }

/// The media ids a conversation's text references.
///
/// Only well-formed media ids (u64 quints) count: the proquint grammar also
/// matches shorter ids, and a claim on a non-id is junk in the registry.
pub fn refs_in(value: &str) -> BTreeSet<String> {
	REGEX_REFS
		.captures_iter(value)
		.map(|c| c[1].to_string())
		.filter(|v| u64::from_quint(v).is_ok())
		.collect()
}

/// Current references, whole-disk: `<user>/<conversation>` → media ids.
///
/// Conversations are small markdown files and few (a household's chats),
/// so a statement re-reads the lot rather than trust any event stream to
/// have been complete; the walk over the drawer is the honest index here,
/// as it is for a member's list (`manager.rs::list_conversations`).
///
/// **The regex is paid once per file version** ([`SCANNED`]): the read
/// happens every scan — reading is how the bytes are known — and a file
/// whose bytes are the ones already regexed answers the ids held beside
/// them, so a save that moved one conversation costs one regex, not one
/// per conversation on the box.
fn snapshot(root: &Path) -> HashMap<String, BTreeSet<String>> {
	let mut refs = HashMap::new();
	let Ok(users) = std::fs::read_dir(root) else {
		return refs;
	};
	for user in users.flatten().filter(|e| e.path().is_dir()) {
		let user_name = user.file_name().to_string_lossy().to_string();
		let Ok(files) = std::fs::read_dir(user.path()) else {
			continue;
		};
		for file in files.flatten() {
			let path = file.path();
			if path.extension().and_then(|e| e.to_str()) != Some("md") {
				continue;
			}
			let Ok(text) = std::fs::read_to_string(&path) else {
				continue;
			};
			#[cfg(test)]
			READS.with(|reads| reads.set(reads.get() + 1));
			// The memo, when the file's bytes are the ones it regexed — the
			// very text `refs_in` would be handed below.
			let held = SCANNED
				.mlock()
				.get(&path)
				.filter(|(was, _)| *was == text)
				.map(|(_, ids)| ids.clone());
			let r = match held {
				Some(ids) => ids,
				None => {
					#[cfg(test)]
					PASSES.with(|passes| passes.set(passes.get() + 1));
					let r = refs_in(&text);
					SCANNED.mlock().insert(path.clone(), (text, r.clone()));
					r
				},
			};
			if !r.is_empty() {
				let id = path
					.file_stem()
					.map(|s| s.to_string_lossy().to_string())
					.unwrap_or_default();
				refs.insert(format!("{user_name}/{id}"), r);
			}
		}
	}
	refs
}

/// **The reference answers this process has already paid for, by file.**
/// [`refs_in`] is a function of the text it is handed and of nothing else,
/// so a file whose bytes are the ones held here references exactly the ids
/// held beside them — that is the whole guard, and it is the file's own
/// content.
///
/// Nothing here watches a size or a clock, and nothing here is invalidated
/// by hand: `(size, mtime)` is the smaller guard and it cannot be trusted
/// (`manager.rs::PARSED` says why — a transcript is replaced whole, two
/// saves can land the same size inside one mtime tick, and an editor is a
/// third writer) — and a claim served from yesterday's ids is worse than
/// the regex it saves, because kurji would be told nobody references an
/// image still in a conversation.
///
/// What stays is the read — the memo saves the regex, never the I/O. One
/// entry per path, holding the bytes it compared and the ids they yielded;
/// a file that goes away keeps its entry until the process ends, as
/// `PARSED`'s does.
static SCANNED: LazyLock<Mutex<Scans>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The map [`SCANNED`] locks: one entry per file, the bytes that were read
/// beside the ids they yielded. The pair is the point — the bytes are the
/// guard and the ids are the answer, and neither is worth holding alone.
type Scans = HashMap<PathBuf, (String, BTreeSet<String>)>;

// The files this thread's [`snapshot`] read, and the ones it had to regex.
// Two numbers, because the memo saves only the second: the read is the price
// of knowing the bytes are the same, and a cell that pinned the saving by
// equal output would pass on a scan that read and regexed the lot again.
#[cfg(test)]
thread_local! {
	/// Test-only, so production pays nothing for a number nobody reads.
	static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
	static PASSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The files [`snapshot`] has read on this thread since [`counts_reset`].
#[cfg(test)]
pub fn reads_taken() -> usize { READS.with(std::cell::Cell::get) }

/// The texts [`snapshot`] has run [`refs_in`] over on this thread since
/// [`counts_reset`] — the memo's misses.
#[cfg(test)]
pub fn passes_taken() -> usize { PASSES.with(std::cell::Cell::get) }

/// Forget this thread's counts ([`reads_taken`], [`passes_taken`]).
#[cfg(test)]
pub fn counts_reset() {
	READS.with(|reads| reads.set(0));
	PASSES.with(|passes| passes.set(0));
}

/// What `current` says that `sent` didn't — the incremental statement:
/// changed conversations carry their new set, vanished ones an empty one.
fn diff(
	sent: &HashMap<String, BTreeSet<String>>,
	current: &HashMap<String, BTreeSet<String>>,
) -> HashMap<String, BTreeSet<String>> {
	let mut out = HashMap::new();
	for (id, refs) in current {
		if sent.get(id) != Some(refs) {
			out.insert(id.clone(), refs.clone());
		}
	}
	for id in sent.keys() {
		if !current.contains_key(id) {
			out.insert(id.clone(), Default::default());
		}
	}
	out
}

/// A statement computed from a scan and not yet acked: the payload kurji is
/// owed, and the whole-disk map it was derived from (what `sent` becomes
/// when the statement lands).
struct Pending {
	full: bool,
	refs: HashMap<String, BTreeSet<String>>,
	current: HashMap<String, BTreeSet<String>>,
}

/// What the reconciler holds between statements: the whole-disk map kurji
/// last acked (`sent` — `None` until the first statement lands, which is why
/// that one is full) and the statement computed but not yet acked
/// (`pending`).
///
/// **A retry is a resend, not a rescan** (recon R3): while a send goes
/// unacked its statement stands as computed, and the deadline after a
/// refusal sends that very statement again — [`Reconcile::statement`] scans
/// only when nothing is pending, which is the first statement or the wake
/// that says a save moved the disk ([`Reconcile::moved`]). So a kurji
/// that is down costs one disk pass, not one per retry, and a save during
/// the outage is still stated: the wake drops `pending`, and the next
/// deadline scans and diffs against what kurji holds.
#[derive(Default)]
struct Reconcile {
	sent: Option<HashMap<String, BTreeSet<String>>>,
	pending: Option<Pending>,
}

impl Reconcile {
	/// The statement this deadline owes kurji — the pending one as it stands,
	/// or a fresh scan of `root` diffed against what was acked. `None` means
	/// there is nothing to say: the disk holds what `sent` already says.
	fn statement(
		&mut self,
		root: &Path,
	) -> Option<(bool, HashMap<String, BTreeSet<String>>)> {
		if self.pending.is_none() {
			let current = snapshot(root);
			let (full, refs) = match &self.sent {
				Some(sent) => (false, diff(sent, &current)),
				None => (true, current.clone()),
			};
			if refs.is_empty() && !full {
				return None;
			}
			self.pending = Some(Pending {
				full,
				refs,
				current,
			});
		}
		self.pending.as_ref().map(|p| (p.full, p.refs.clone()))
	}

	/// kurji took the statement: what it was derived from is now what kurji
	/// holds, and the next deadline computes against it.
	fn acked(&mut self) {
		if let Some(p) = self.pending.take() {
			self.sent = Some(p.current);
		}
	}

	/// A save moved the disk: a statement computed before it no longer speaks
	/// for what is there, so the next deadline scans.
	fn moved(&mut self) { self.pending = None; }
}

#[derive(serde::Serialize)]
struct ClaimsOut<'a> {
	full: bool,
	refs: &'a HashMap<String, BTreeSet<String>>,
}

async fn post(
	client: &reqwest::Client,
	url: &str,
	full: bool,
	refs: &HashMap<String, BTreeSet<String>>,
) -> Result<(), String> {
	let res = client
		.post(url)
		.header(
			reqwest::header::AUTHORIZATION,
			format!("Bearer {}", auth::service::mint("tavla")),
		)
		// Services take their client ip from this header when the chain is
		// local (`common::client_ip`); a service speaking for itself says so.
		.header("x-real-ip", "127.0.0.1")
		.json(&ClaimsOut { full, refs })
		.send()
		.await
		.map_err(|err| err.to_string())?;
	if !res.status().is_success() {
		return Err(res.status().to_string());
	}
	Ok(())
}

/// The reconciler. Wake on [`notify_saved`], debounce, state; open with a
/// full statement so kurji drops whatever this box no longer says.
pub async fn claims_service(mut shutdown_rx: watch::Receiver<()>) {
	let Some(base) = kurji_url() else {
		warn!(
			"No KURJI_URL/KURJI_SOCKET; kurji won't learn what conversations \
			 reference (generated images would be GC bait)."
		);
		return;
	};
	let url = format!("{base}/claims/tavla");
	if reqwest::Url::parse(&url).is_err() {
		error!("KURJI_URL '{base}' isn't a URL; the registry is off.");
		return;
	}
	let client = reqwest::Client::new();
	// The drawer every statement is derived from.
	let root = data_dir().join("conversations");

	// What kurji holds and what is waiting to go ([`Reconcile`]); behind a
	// mutex so the scan can run on the blocking pool when a deadline comes.
	let state = Arc::new(Mutex::new(Reconcile::default()));
	// When the next statement is due; `None` while all quiet.
	let mut due = Some(tokio::time::Instant::now());
	// Failures repeat on the retry cadence; say so once, not once per try.
	let mut failing = false;

	loop {
		let deadline = due.unwrap_or_else(|| {
			tokio::time::Instant::now() + std::time::Duration::from_secs(3600)
		});
		tokio::select! {
			_ = shutdown_rx.changed() => break,
			_ = SAVED.notified() => {
				// The disk moved under any statement still unacked: the next
				// deadline computes again instead of resending it.
				state.mlock().moved();
				due.get_or_insert_with(|| tokio::time::Instant::now() + DEBOUNCE);
			},
			_ = tokio::time::sleep_until(deadline), if due.is_some() => {
				let owed = {
					let state = Arc::clone(&state);
					let root = root.clone();
					// The walk and the read are disk I/O, and they are the only
					// work here that is: a pending statement is handed back
					// without touching the disk.
					tokio::task::spawn_blocking(move || state.mlock().statement(&root))
						.await
				};
				let owed = match owed {
					Ok(owed) => owed,
					Err(err) => {
						error!("Couldn't scan conversations for kurji ({err}); retrying.");
						due = Some(tokio::time::Instant::now() + RETRY);
						continue;
					},
				};
				let Some((full, refs)) = owed else {
					due = None;
					continue;
				};
				match post(&client, &url, full, &refs).await {
					Ok(()) => {
						if failing || full {
							info!(
								"Stated {} conversation references to kurji{}.",
								refs.len(),
								if full { " (full)" } else { "" }
							);
						}
						failing = false;
						state.mlock().acked();
						due = None;
					},
					Err(err) => {
						if !failing {
							warn!(
								"Couldn't tell kurji what conversations reference ({err}); \
								 retrying every {}s.",
								RETRY.as_secs()
							);
							failing = true;
						}
						// The statement stands; the retry resends it rather than
						// rescanning (`Reconcile::statement`).
						due = Some(tokio::time::Instant::now() + RETRY);
					},
				}
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The old spelling, which is what every conversation written before
	/// `docs/kurji.md`'s seam 5 says. A registry that stopped seeing those
	/// would let their images be collected.
	#[test]
	fn a_conversation_written_before_the_rename_still_counts() {
		assert_eq!(
			refs_in("![a cat](/media/hobab_dabab_kizuz_bogab)"),
			["hobab_dabab_kizuz_bogab".to_string()].into()
		);
	}

	/// A message's file clause is a reference like any markdown image: the
	/// registry keeps the bytes because the line says where they are.
	#[test]
	fn a_file_clause_is_a_reference() {
		let line = "user      [1705340000 babab]: what is this? \
			[File: cat.png /kurji/hobab_dabab_kizuz_bogab]";
		assert_eq!(
			refs_in(line),
			["hobab_dabab_kizuz_bogab".to_string()].into(),
			"the clause is the whole reason the bytes survive GC"
		);
	}

	#[test]
	fn refs_are_media_shaped_and_deduped() {
		let value = "\
			![a cat](/kurji/hobab_dabab_kizuz_bogab)\n\
			\"url\": \"/kurji/hobab_dabab_kizuz_bodab\" and again \
			(/kurji/hobab_dabab_kizuz_bogab)\n\
			a chart (/charts/babab_dabab.svg) stays out,\n\
			/kurji/babab is too short to be a media id";
		let refs = refs_in(value);
		assert_eq!(
			refs,
			[
				"hobab_dabab_kizuz_bogab".to_string(),
				"hobab_dabab_kizuz_bodab".to_string()
			]
			.into()
		);
	}

	#[test]
	fn a_statement_says_only_what_changed_and_what_vanished() {
		let sent: HashMap<String, BTreeSet<String>> = [
			("u/a".into(), ["1".to_string()].into()),
			("u/b".into(), ["2".to_string()].into()),
		]
		.into();
		let current: HashMap<String, BTreeSet<String>> = [
			("u/a".into(), ["1".to_string()].into()),
			("u/c".into(), ["3".to_string()].into()),
		]
		.into();
		let d = diff(&sent, &current);
		assert_eq!(d.len(), 2);
		assert_eq!(d["u/b"], BTreeSet::new(), "a deleted conversation releases");
		assert_eq!(d["u/c"], ["3".to_string()].into(), "a new one claims");
		assert!(
			!d.contains_key("u/a"),
			"unchanged conversations say nothing"
		);
	}

	/// A conversations root of one cell's own, empty to start: under the dev
	/// lane's data dir, one directory per cell, so cells running in parallel
	/// never scan each other's files. A scan takes its root, so a cell does
	/// not need the box's own drawer (`socket.rs` tests isolate the same way,
	/// with users of their own).
	fn scratch(name: &str) -> PathBuf {
		// This process's own home, emptied: the root below is
		// `crate::config::data_dir()`, which is `common::home::local("tavla")`
		// plus a name, and one process per test under nextest means a call per
		// test is a home per test.
		common::test_env::own_home();
		let root = crate::config::data_dir().join("claims_scratch").join(name);
		let _ = std::fs::remove_dir_all(&root);
		std::fs::create_dir_all(root.join("ann")).unwrap();
		root
	}

	/// Put one conversation in `root` — `ann/chat.md`, the walk's unit.
	fn write_conv(root: &Path, text: &str) -> PathBuf {
		let path = root.join("ann/chat.md");
		std::fs::write(&path, text).unwrap();
		path
	}

	/// **Two scans of an unchanged drawer regex once** (recon R3): a burst of
	/// statements re-reads the files — reading is how the bytes are known —
	/// and re-derives none of the text it has already regexed. The count is
	/// the rule, not equal output: a second scan could say the same thing and
	/// have paid for it again.
	#[test]
	fn an_unchanged_file_is_regexed_once_across_scans() {
		let root = scratch("unchanged");
		write_conv(&root, "![a cat](/kurji/hobab_dabab_kizuz_bogab)");

		counts_reset();
		let first = snapshot(&root);
		assert_eq!(
			first["ann/chat"],
			["hobab_dabab_kizuz_bogab".to_string()].into()
		);
		assert_eq!(
			(reads_taken(), passes_taken()),
			(1, 1),
			"one file, read and regexed once"
		);

		let again = snapshot(&root);
		assert_eq!(again, first, "the same drawer, the same answer");
		assert_eq!(
			passes_taken(),
			1,
			"the second scan regexed nothing: the bytes stood still"
		);
		assert_eq!(
			reads_taken(),
			2,
			"and it read the file again: the read is the price of the \
			 exact key"
		);
	}

	/// **A file whose bytes changed is re-derived** (recon R3): the memo is a
	/// question about content, so a new claim in a rewritten file is seen.
	#[test]
	fn a_rewritten_file_is_regexed_again() {
		let root = scratch("rewritten");
		let path = write_conv(&root, "![a cat](/kurji/hobab_dabab_kizuz_bogab)");

		counts_reset();
		assert_eq!(
			snapshot(&root)["ann/chat"],
			["hobab_dabab_kizuz_bogab".to_string()].into()
		);
		std::fs::write(&path, "![a dog](/kurji/hobab_dabab_kizuz_bodab)").unwrap();
		assert_eq!(
			snapshot(&root)["ann/chat"],
			["hobab_dabab_kizuz_bodab".to_string()].into(),
			"the file that is there is the one answered"
		);
		assert_eq!(
			(reads_taken(), passes_taken()),
			(2, 2),
			"a changed file is a regex, not a hit"
		);
	}

	/// **The guard is the file's bytes, never `(size, mtime)`** (recon R3, and
	/// `manager.rs::PARSED` for the parse behind it): a file rewritten in place
	/// with the same length *and* its original mtime is still a new file, and
	/// the scan answers it. A stat guard would serve the old claim here — an
	/// image kurji would be told nobody references, which it would then be free
	/// to collect — so the memo compares content instead.
	#[test]
	fn a_rewrite_of_the_same_size_and_mtime_is_never_served_from_the_memo() {
		let root = scratch("same_size");
		let path = write_conv(&root, "![a cat](/kurji/hobab_dabab_kizuz_bogab)");

		counts_reset();
		assert_eq!(
			snapshot(&root)["ann/chat"],
			["hobab_dabab_kizuz_bogab".to_string()].into()
		);
		let stat = std::fs::metadata(&path).unwrap();
		let (size, mtime) = (stat.len(), stat.modified().unwrap());

		// The same number of bytes, a different id — and the clock put back
		// where the first version's was, so `(size, mtime)` cannot tell the
		// two files apart at all.
		let was = std::fs::read_to_string(&path).unwrap();
		let now = was.replace("bogab", "bodab");
		assert_eq!(now.len(), was.len(), "the same size, exactly");
		assert_ne!(now, was, "and not the same id");
		std::fs::write(&path, &now).unwrap();
		std::fs::File::options()
			.write(true)
			.open(&path)
			.unwrap()
			.set_modified(mtime)
			.unwrap();
		let stat = std::fs::metadata(&path).unwrap();
		assert_eq!(
			stat.len(),
			size,
			"the size a stat guard would read is the same"
		);
		assert_eq!(stat.modified().unwrap(), mtime, "and so is its mtime");

		assert_eq!(
			snapshot(&root)["ann/chat"],
			["hobab_dabab_kizuz_bodab".to_string()].into(),
			"the scan answers the file that is there"
		);
		assert_eq!(passes_taken(), 2, "a changed file is a regex, not a hit");
	}

	/// **A retry while kurji is down resends, it does not rescan** (recon R3):
	/// the statement a refused send leaves behind is handed back as it stands,
	/// so three deadlines over one disk that is not moving walk and read it
	/// once. The cell drives [`Reconcile::statement`], the very call the
	/// service's deadline makes; a refusal touches only the clock
	/// (`claims_service`) and a wake only [`Reconcile::moved`], so the retry
	/// the loop schedules is exactly this call again.
	#[test]
	fn a_retry_resends_the_statement_without_reading_the_disk_again() {
		let root = scratch("retry");
		let path = write_conv(&root, "![a cat](/kurji/hobab_dabab_kizuz_bogab)");
		let cat: BTreeSet<String> = ["hobab_dabab_kizuz_bogab".to_string()].into();

		counts_reset();
		let mut state = Reconcile::default();
		let mut sends = 0;
		// The service's deadline, three times over: the first statement, then
		// two retries of a send that failed with nothing on the disk moving.
		for _ in 0..3 {
			let (full, refs) = state
				.statement(&root)
				.expect("a refused statement is owed again");
			assert!(
				full,
				"the first statement is full, and its retry stays full"
			);
			assert_eq!(refs["ann/chat"], cat);
			sends += 1;
		}
		assert_eq!(sends, 3, "the send is retried, not given up on");
		assert_eq!(
			(reads_taken(), passes_taken()),
			(1, 1),
			"three attempts, one read, one regex"
		);

		// And a disk that moves is not lost behind the memo: the send lands,
		// a save drops the computed statement, and the next deadline scans
		// and states the change.
		state.acked();
		state.moved();
		std::fs::write(&path, "![a dog](/kurji/hobab_dabab_kizuz_bodab)").unwrap();
		let (full, refs) = state.statement(&root).expect("the change is owed");
		assert!(!full, "with a map acked, a change is a delta");
		assert_eq!(
			refs["ann/chat"],
			["hobab_dabab_kizuz_bodab".to_string()].into()
		);
		assert_eq!(passes_taken(), 2, "the moved disk is regexed again");
	}
}
