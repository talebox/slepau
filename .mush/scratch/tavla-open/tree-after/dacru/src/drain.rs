//! The tree room's write queue and its drain — the wire half of
//! [`crate::canon`], run by the [`crate::courier`].
//!
//! The queue, the FIFO, the backoff and the sweep are
//! [`crate::room::queue`]'s, shared with the dock (D2). What's here is the
//! tree's own half: that a line is an [`Op`], and what sending one means —
//! `have` → blobs → `rm` → `link` for a birth, in that order, because a
//! refusal on the bytes must leave the old version standing.
//!
//! The room (on the FUSE thread) pushes ops: one fsync'd journal line
//! each, the bytes of a dropped file spooled beside it, and the syscall
//! answers once the line is down. The drainer, a task on the courier's
//! runtime, sends them FIFO into kurji's `tree/` write doors
//! (`client::canon`) and acks each line; what it settled waits for the room
//! to fold into its view at its next syscall.
//!
//! Offline is a slower drain: a wire failure ends the pass, the drainer
//! backs off (doubling, capped) and tries again on its own; a nudge from
//! the room says there's more, a poke from the syncer (the node came back)
//! says try now. A refusal — an answer that won't change on a retry
//! (DACRU-1's taxonomy in `client::canon::classify`) — is acked `Dropped`
//! and surfaced so the room forgets its overlay and the node's truth
//! returns on the next listing.
//! raw guards: the takes below `#[cfg(test)]` are deliberate. Every
//! production lock in this crate goes through `lock_ok` (`src/lock.rs`),
//! which also clears the poison and names the caller once; in a test a
//! poisoned lock is a finding and it should be loud.

use std::{
	collections::HashSet,
	path::Path,
	sync::{
		Mutex,
		atomic::{AtomicU64, Ordering},
	},
};

use client::{batch, canon as wire, conn::Config, upload::Upload};
use tokio::sync::{mpsc::UnboundedReceiver, watch};

pub(crate) use crate::room::queue::{Nudge, Settled};
use crate::{
	canon::{Op, RESOURCE_PREFIX},
	lock::LockOk,
	paths,
	room::queue::{self, Carry, Line, Reply, SpooledQueue},
};

/// The tree's queue: journal + spool, [`SpooledQueue`]'s shape with the
/// tree's own line in it.
pub(crate) type TreeQueue = SpooledQueue<Op>;

/// The tree drainer's inbox.
pub(crate) type Wake = queue::Wake<Op>;

impl Line for Op {
	/// Only a birth carries bytes; a mkdir, an mv and an rm are the line.
	fn spool(&self) -> Option<&str> {
		match self {
			Op::Link { spool, .. } => Some(spool),
			_ => None,
		}
	}
}

impl TreeQueue {
	/// `data` is dacru's data dir: `tree-journal/` and `tree-spool/` under
	/// it. `quota` bounds the journal — pressure refuses new lines visibly
	/// (`ENOSPC`), never trims.
	pub fn open(data: &Path, quota: Option<u64>) -> std::io::Result<Self> {
		SpooledQueue::open_in(
			paths::tree_journal(data),
			paths::tree_spool(data),
			quota,
			RESOURCE_PREFIX,
		)
	}

	/// A birth, in one hold of the queue: the bytes spooled (fsync'd), then
	/// the line naming them journaled.
	pub fn push_link(
		&mut self,
		bytes: &[u8],
		op: impl FnOnce(&Upload) -> Op,
	) -> std::io::Result<(Upload, String)> {
		self.push_spooled(bytes, "", op)
	}

	/// Every queued op, oldest first — the tests read the journal back.
	#[cfg(test)]
	pub fn ops(&self) -> Vec<Op> { self.queued() }
}

/// The tree's half of a drain: kurji's `tree/` write doors, and the ingest
/// blobs door for the bytes a birth names.
pub(crate) struct Tree {
	cfg: Config,
	token: watch::Receiver<Option<String>>,
	/// What the node was missing when this pass began (P9): one `have` for
	/// every birth in the pass instead of one per birth. `None` while
	/// nothing has been asked — then each birth asks for itself, which is
	/// what a pass whose opening question failed falls back to.
	missing: Mutex<Option<HashSet<String>>>,
	/// Requests made and not yet counted by the room.
	asked: AtomicU64,
}

impl Tree {
	pub fn new(cfg: Config, token: watch::Receiver<Option<String>>) -> Self {
		Self {
			cfg,
			token,
			missing: Mutex::new(None),
			asked: AtomicU64::new(0),
		}
	}

	fn token(&self) -> Option<String> { self.token.borrow().clone() }

	/// One more request the room hasn't counted yet.
	fn one(&self) { self.asked.fetch_add(1, Ordering::SeqCst); }

	/// Does the node still need these bytes? The pass's own answer when it
	/// has one, and a question of its own when it doesn't.
	async fn wanted(&self, token: Option<&str>, blake3: &str) -> Result<bool, String> {
		let known = self
			.missing
			.lock_ok()
			.as_ref()
			.map(|missing| missing.contains(blake3));
		if let Some(answer) = known {
			return Ok(answer);
		}
		self.one();
		let one = [blake3.to_owned()];
		let missing = batch::have(&self.cfg, token, batch::Run::default(), &one).await?;
		Ok(!missing.is_empty())
	}
}

impl Carry for Tree {
	const WHO: &'static str = "tree";

	type Item = Op;

	/// **P9** — one `have` for the whole pass. The door has taken a slice
	/// since it was written and the drainer called it with one hash at a
	/// time: a `cp -r` of a thousand files spent a thousand round trips
	/// asking a question that fits in one. The answer is only ever an
	/// optimization — a birth whose bytes the node turns out to hold anyway
	/// re-sends them, and the blobs door is content-addressed, so a stale
	/// "missing" costs bytes and never correctness.
	///
	/// A pass carrying one birth asks nothing here: one hash is one question
	/// either way, and the birth asks it for itself.
	async fn ahead(&self, pass: &[Op]) {
		*self.missing.lock_ok() = None;
		let hashes: Vec<String> = pass
			.iter()
			.filter_map(|op| match op {
				Op::Link { blake3, .. } => Some(blake3.clone()),
				_ => None,
			})
			.collect::<HashSet<String>>()
			.into_iter()
			.collect();
		if hashes.len() < 2 {
			return;
		}
		let token = self.token();
		self.one();
		match batch::have(&self.cfg, token.as_deref(), batch::Run::default(), &hashes).await {
			Ok(missing) => {
				*self.missing.lock_ok() = Some(missing.into_iter().collect());
			},
			// The pass goes on and asks per birth; the first one to fail ends
			// it the way any wire failure does
			Err(why) => log::debug!("tree: couldn't ask what's missing ({why})."),
		}
	}

	async fn send(&self, op: &Op, spool: Option<&Path>) -> Result<Reply, String> {
		let token = self.token();
		let token = token.as_deref();
		let cfg = &self.cfg;
		match op {
			Op::Mkdir { path } => {
				let (parent, name) = Op::split(path);
				self.one();
				reply(wire::mkdir(cfg, token, parent, name).await)
			},
			Op::Mv { from, to } => {
				let (parent, name) = Op::split(to);
				self.one();
				reply(wire::mv(cfg, token, from, parent, Some(name)).await)
			},
			Op::Rm { path } => {
				self.one();
				reply(wire::rm(cfg, token, path).await)
			},
			Op::Link {
				path,
				blake3,
				size,
				rewrite,
				mtime,
				..
			} => {
				// The bytes first — the blobs door is the wire, idempotent by
				// content address, so a replay after a crash is safe. In a
				// rewrite they also go before the old entry's `rm`: a refusal
				// here leaves the old version standing.
				if self.wanted(token, blake3).await? {
					let path = spool.ok_or("a birth with no bytes to send")?;
					let blob = batch::Blob {
						hash: blake3.clone(),
						size: *size,
						path: path.to_path_buf(),
					};
					self.one();
					let sent =
						batch::send_blobs(cfg, token, batch::Run::default(), &[blob]).await?;
					if let Some(refusal) = sent.refused.first() {
						return Ok(Reply::Refused(refusal.why.clone()));
					}
				}
				if *rewrite {
					// A refusal here is "nothing to replace" — a retry after the
					// wire died between the rm and the link — and the link goes
					// on; anything else the node holds against it (a collision,
					// something still pointing at the old bytes) refuses the
					// link next, and that's the op's answer.
					self.one();
					match wire::rm(cfg, token, path).await? {
						wire::Reply::Refused(why) => {
							log::debug!("tree: nothing to replace at {path} ({why}); linking anyway.");
						},
						wire::Reply::Done { .. } => {},
					}
				}
				let (parent, name) = Op::split(path);
				self.one();
				reply(wire::link(cfg, token, parent, name, blake3, *mtime).await)
			},
		}
	}

	fn asked(&self) -> u64 { self.asked.swap(0, Ordering::SeqCst) }
}

/// The tree doors' own answer, in the drain's words.
fn reply(answer: Result<wire::Reply, String>) -> Result<Reply, String> {
	Ok(match answer? {
		wire::Reply::Done { id } => Reply::Done { id },
		wire::Reply::Refused(why) => Reply::Refused(why),
	})
}

/// The drainer, as the courier spawns it.
pub(crate) async fn run(
	inbox: UnboundedReceiver<Wake>,
	cfg: Config,
	token: watch::Receiver<Option<String>>,
) {
	queue::drain(inbox, Tree::new(cfg, token)).await
}

#[cfg(test)]
mod tests {
	use std::{
		sync::{Arc, Mutex as StdMutex},
		time::{Duration, Instant},
	};

	use common::test_env::TmpDir;

	use super::*;
	use crate::door::Door;

	fn queue_at(dir: &TmpDir) -> Arc<StdMutex<TreeQueue>> {
		Arc::new(StdMutex::new(
			TreeQueue::open(dir.path(), None).expect("a queue"),
		))
	}

	/// Runs one drainer against `door` until the queue stops shrinking.
	fn drained(queue: &Arc<StdMutex<TreeQueue>>, door: &Door) {
		let (wake, inbox) = tokio::sync::mpsc::unbounded_channel();
		wake.send(queue::Wake::Queue(queue.clone())).ok();
		let (_token_tx, token_rx) = watch::channel(Some("t".to_string()));
		let cfg = door.config();
		let queue = queue.clone();
		std::thread::spawn(move || {
			let rt = tokio::runtime::Builder::new_current_thread()
				.enable_all()
				.build()
				.expect("a runtime");
			rt.block_on(async move {
				let _wake = wake;
				let _token_tx = _token_tx;
				let carry = Tree::new(cfg, token_rx);
				tokio::time::timeout(Duration::from_secs(5), queue::drain(inbox, carry))
					.await
					.ok();
			});
		});
		let began = Instant::now();
		while began.elapsed() < Duration::from_secs(3) {
			if queue.lock().unwrap().pending_count() == 0 {
				return;
			}
			std::thread::sleep(Duration::from_millis(5));
		}
	}

	/// **P9** — the `have` door has always taken a slice; the drainer called
	/// it one hash at a time, so a `cp -r` of a thousand files paid a
	/// thousand round trips for a question that fits in one. One pass, one
	/// `have`, whatever the pass is carrying.
	#[test]
	fn a_pass_asks_what_is_missing_once_for_all_of_it() {
		let dir = TmpDir::new("dacru_drain", "batched_have");
		let door = Door::open(vec![
			// one have for the whole pass: the node has neither
			(200, r#"{"missing":["aaa","bbb"]}"#),
			(200, r#"{"landed":["aaa"],"refused":[]}"#),
			(200, r#"{"id":"first_id"}"#),
			(200, r#"{"landed":["bbb"],"refused":[]}"#),
			(200, r#"{"id":"second_id"}"#),
		]);
		let queue = queue_at(&dir);
		for (name, hash) in [("a.txt", "aaa"), ("b.txt", "bbb")] {
			queue
				.lock()
				.unwrap()
				.push_link(name.as_bytes(), |up| Op::Link {
					path: name.into(),
					blake3: hash.into(),
					size: name.len() as u64,
					mtime: 1,
					spool: up.file.clone(),
					rewrite: false,
				})
				.expect("a birth");
		}
		drained(&queue, &door);
		assert_eq!(queue.lock().unwrap().pending_count(), 0, "both landed");
		assert_eq!(
			door.asked().iter().filter(|p| p.ends_with("/have")).count(),
			1,
			"one question for the pass, not one per birth: {:?}",
			door.asked()
		);
		let (settled, requests) = queue.lock().unwrap().take_settled();
		assert_eq!(settled.len(), 2);
		assert_eq!(requests, 5, "the have, then bytes and a link each");
	}

	/// A pass carrying nothing that names bytes asks nothing extra: the
	/// batched `have` is a birth's question, and a `mkdir` has no bytes.
	/// Neither does a pass with a single birth in it — one hash is one
	/// question either way, and it asks for itself.
	#[test]
	fn a_pass_without_two_births_asks_no_extra_have() {
		let dir = TmpDir::new("dacru_drain", "no_have");
		let door = Door::open(vec![
			(200, r#"{"id":"d_id"}"#),
			// the lone birth's own have, then its bytes and its link
			(200, r#"{"missing":["aaa"]}"#),
			(200, r#"{"landed":["aaa"],"refused":[]}"#),
			(200, r#"{"id":"f_id"}"#),
		]);
		let queue = queue_at(&dir);
		queue
			.lock()
			.unwrap()
			.push(&Op::Mkdir {
				path: "photos".into(),
			})
			.expect("a line");
		queue
			.lock()
			.unwrap()
			.push_link(b"a.txt", |up| Op::Link {
				path: "a.txt".into(),
				blake3: "aaa".into(),
				size: 5,
				mtime: 1,
				spool: up.file.clone(),
				rewrite: false,
			})
			.expect("a birth");
		drained(&queue, &door);
		assert_eq!(door.asked(), vec![
			"/kurji/tree/mkdir",
			"/kurji/ingest/have",
			"/kurji/ingest/blobs",
			"/kurji/tree/link"
		]);
	}

	/// **C3 — what a crash between the node's 200 and our own ack costs.**
	///
	/// The ack is the journal: the line leaves the queue only once the node
	/// has answered. A kill in that window leaves the line queued and the
	/// next mount sends it again — which is exactly this queue, holding one
	/// op twice. Blobs are content-addressed, so re-sending bytes is free;
	/// the *entry* is not, and nothing on the wire carries an idempotency
	/// key. What stops a duplicate directory is the node's own
	/// name-collision refusal, and this pins that we depend on it: the
	/// replay comes back `Refused`, the room forgets its overlay (R7) and
	/// the node's listing — which has the folder exactly once — is the
	/// truth.
	///
	/// *If the node ever stops refusing a colliding `mkdir`, a replay makes
	/// a second folder and nothing here would notice.* Closing it properly
	/// wants an op id on the tree doors, the way uploads already carry
	/// `x-talebox-op`.
	#[test]
	fn a_replayed_op_leans_on_the_nodes_name_collision_refusal() {
		let dir = TmpDir::new("dacru_drain", "replay");
		let door = Door::open(vec![
			(200, r#"{"id":"made_it"}"#),
			(409, "somebody else holds that name"),
		]);
		let queue = queue_at(&dir);
		// The same write, twice: the crash left the first line queued
		for _ in 0..2 {
			queue
				.lock()
				.unwrap()
				.push(&Op::Mkdir {
					path: "photos".into(),
				})
				.expect("a line");
		}
		drained(&queue, &door);
		let (settled, _) = queue.lock().unwrap().take_settled();
		assert_eq!(settled.len(), 2, "both lines were sent");
		assert!(matches!(&settled[0], Settled::Landed { id, .. } if id == "made_it"));
		assert!(
			matches!(&settled[1], Settled::Refused { why, .. } if why.contains("holds that name")),
			"the node's refusal is the only thing between a replay and a \
			 second folder: {settled:?}"
		);
		assert_eq!(queue.lock().unwrap().pending_count(), 0);
	}
}
