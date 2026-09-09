//! The tree room's write queue and its drain — the wire half of
//! [`crate::canon`], run by the [`crate::courier`].
//!
//! The room (on the FUSE thread) pushes ops here: one fsync'd journal
//! line each, the bytes of a dropped file spooled beside it, and the
//! syscall answers once the line is down. The drainer, a task on the
//! courier's runtime, sends them FIFO into kurji's `tree/` write doors
//! (`client::canon`) — `have` → blobs → `link` for a birth — and acks
//! each line; what it settled waits in [`TreeQueue::settled`] for the
//! room to fold into its view at its next syscall. Neither side ever
//! holds the queue's lock across a wait: the room's syscalls are local,
//! and the drainer takes it only to read the next op and to write an
//! ack.
//!
//! Offline is a slower drain: a wire failure ends the pass, the drainer
//! backs off (doubling, capped) and tries again on its own; a nudge from
//! the room says there's more, a poke from the syncer (the node came
//! back) says try now. A refusal — an answer that won't change on a
//! retry (DACRU-1's taxonomy in `client::canon::classify`) — is acked
//! `Dropped` and surfaced so the room forgets its overlay and the node's
//! truth returns on the next listing.

use std::{
	collections::HashSet,
	fs, io,
	path::Path,
	sync::{Arc, Mutex, mpsc},
	time::{Duration, Instant},
};

use client::{
	batch, canon as wire,
	conn::Config,
	journal::{Journal, Outcome},
	proto::mint_op,
	upload::{Spool, Upload},
};
use tokio::sync::{mpsc::UnboundedReceiver, watch};

use crate::canon::{Op, RESOURCE_PREFIX};

/// After the wire fails, how long the drainer waits before trying again
/// — then longer each time, up to the cap; a nudge or a poke resets it.
const BACKOFF_START: Duration = Duration::from_secs(5);
const BACKOFF_MAX: Duration = Duration::from_secs(60);

/// What the drainer settled — for the room to fold into its view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Settled {
	/// The op landed; `id` is the entry it named.
	Landed { op: String, id: String },
	/// The node's final no: the op left the queue seen.
	Refused { op: String, why: String },
	/// A line that wouldn't parse: let go.
	Unreadable { op: String },
}

/// The queue: journal + spool, shared between the room and the drainer.
pub(crate) struct TreeQueue {
	journal: Journal,
	spool: Spool,
	/// Settled since the room last looked.
	settled: Vec<Settled>,
	/// Requests the drainer made since the room last counted.
	requests: u64,
	/// A seam for the tests: what another thread tries between a birth's
	/// spool and its journal line — under the hold, so it waits.
	#[cfg(test)]
	pub(crate) between_spool_and_line: Option<Box<dyn FnMut() + Send>>,
}

impl TreeQueue {
	/// `data` is dacru's data dir: `tree-journal/` and `tree-spool/` under
	/// it. `quota` bounds the journal — pressure refuses new lines visibly
	/// (`ENOSPC`), never trims.
	pub fn open(data: &Path, quota: Option<u64>) -> io::Result<Self> {
		let mut journal = Journal::open(data.join("tree-journal"))?;
		if let Some(bytes) = quota {
			journal = journal.with_quota(bytes);
		}
		Ok(Self {
			journal,
			spool: Spool::open(data.join("tree-spool"))?,
			settled: Vec::new(),
			requests: 0,
			#[cfg(test)]
			between_spool_and_line: None,
		})
	}

	/// Lands one op — fsync'd — and answers the op id it travels under.
	pub fn push(&mut self, op: &Op) -> io::Result<String> {
		let resource = format!("{RESOURCE_PREFIX}{}_{}", mint_op(), mint_op());
		let value = serde_json::to_string(op).expect("an op is always serializable");
		self.journal.push(&resource, &value, None)
	}

	/// A birth, in one hold of the queue: the bytes spooled (fsync'd), then
	/// the line naming them journaled. The drainer's [`Self::sweep_spool`]
	/// keeps the spool to what queued links name and takes this same lock,
	/// so it can never run between the two and take the bytes of a file
	/// that was about to be named — which, on its own thread, it did. A
	/// line that won't land unspools the bytes: nothing lingers unnamed.
	pub fn push_link(
		&mut self,
		bytes: &[u8],
		op: impl FnOnce(&Upload) -> Op,
	) -> io::Result<(Upload, String)> {
		let upload = self.spool.add(bytes, "")?;
		#[cfg(test)]
		if let Some(hook) = &mut self.between_spool_and_line {
			hook();
		}
		match self.push(&op(&upload)) {
			Ok(op_id) => Ok((upload, op_id)),
			Err(err) => {
				fs::remove_file(self.spool.path(&upload)).ok();
				Err(err)
			},
		}
	}

	/// Ops still on their way home.
	pub fn pending_count(&self) -> usize { self.journal.pending_count() }

	/// What settled since the room last took it, and what it cost.
	pub fn take_settled(&mut self) -> (Vec<Settled>, u64) {
		(
			std::mem::take(&mut self.settled),
			std::mem::take(&mut self.requests),
		)
	}

	/// Every queued op, oldest first — the tests read the journal back.
	#[cfg(test)]
	pub fn ops(&self) -> Vec<Op> {
		self
			.journal
			.iter()
			.filter_map(|e| serde_json::from_str(&e.value).ok())
			.collect()
	}

	#[cfg(test)]
	pub fn spooled(&self) -> usize {
		fs::read_dir(self.spool.dir())
			.map(|d| d.count())
			.unwrap_or(0)
	}

	/// Keeps the spool to exactly the files queued `link` ops still name.
	/// Only ever under the queue's lock — the hold [`Self::push_link`]
	/// takes is what keeps a birth's bytes safe from it.
	pub(crate) fn sweep_spool(&self) {
		let keep: HashSet<String> = self
			.journal
			.iter()
			.filter_map(|e| serde_json::from_str::<Op>(&e.value).ok())
			.filter_map(|op| match op {
				Op::Link { spool, .. } => Some(spool),
				_ => None,
			})
			.collect();
		let Ok(entries) = fs::read_dir(self.spool.dir()) else {
			return;
		};
		for entry in entries.flatten() {
			let name = entry.file_name().to_string_lossy().into_owned();
			if !keep.contains(&name) {
				fs::remove_file(entry.path()).ok();
			}
		}
	}
}

/// What wakes the drainer.
pub(crate) struct Nudge {
	/// Drain now even inside a backoff — the node is back, or somebody
	/// insists.
	pub force: bool,
	/// Answered when the pass ends (or at once, if there's nothing to do).
	pub reply: Option<mpsc::SyncSender<()>>,
}

/// The drainer's inbox — one channel, so the queue always arrives before
/// the first nudge about it.
pub(crate) enum Wake {
	Nudge(Nudge),
	/// The tree room's queue, handed once.
	Queue(Arc<Mutex<TreeQueue>>),
}

/// How a pass ended.
enum Pass {
	Empty,
	Failed,
}

/// The drainer: waits for a queue, then for nudges and its own retries.
pub(crate) async fn run(
	mut inbox: UnboundedReceiver<Wake>,
	cfg: Config,
	token: watch::Receiver<Option<String>>,
) {
	let mut queue: Option<Arc<Mutex<TreeQueue>>> = None;
	let mut retry_at: Option<Instant> = None;
	let mut backoff = BACKOFF_START;
	loop {
		let nudge = tokio::select! {
			woke = inbox.recv() => match woke {
				None => return,
				Some(Wake::Nudge(n)) => n,
				// What the last mount left in the queue goes first
				Some(Wake::Queue(q)) => {
					queue = Some(q);
					Nudge { force: true, reply: None }
				},
			},
			_ = async {
				match retry_at {
					Some(at) => tokio::time::sleep_until(at.into()).await,
					None => std::future::pending::<()>().await,
				}
			} => Nudge { force: false, reply: None },
		};
		let backing_off = retry_at.is_some_and(|at| Instant::now() < at);
		if nudge.force {
			backoff = BACKOFF_START;
		}
		if let Some(q) = &queue
			&& (nudge.force || !backing_off)
		{
			match pass(q, &cfg, &token).await {
				Pass::Empty => {
					retry_at = None;
					backoff = BACKOFF_START;
				},
				Pass::Failed => {
					retry_at = Some(Instant::now() + backoff);
					backoff = (backoff * 2).min(BACKOFF_MAX);
				},
			}
		}
		if let Some(reply) = nudge.reply {
			reply.try_send(()).ok();
		}
	}
}

/// One pass: FIFO until the queue is empty or the wire fails.
async fn pass(
	queue: &Arc<Mutex<TreeQueue>>,
	cfg: &Config,
	token: &watch::Receiver<Option<String>>,
) -> Pass {
	let mut acked = false;
	let end = loop {
		let Some(entry) = queue.lock().unwrap().journal.next_unsent().cloned() else {
			break Pass::Empty;
		};
		let Ok(op) = serde_json::from_str::<Op>(&entry.value) else {
			log::warn!(
				"tree: a queued op wasn't readable, letting it go ({}).",
				entry.op
			);
			let mut q = queue.lock().unwrap();
			q.journal.ack(&entry.op, Outcome::Dropped, None).ok();
			q.settled.push(Settled::Unreadable { op: entry.op });
			continue;
		};
		let token = token.borrow().clone();
		let (reply, requests) = send(queue, cfg, token.as_deref(), &op).await;
		let mut q = queue.lock().unwrap();
		q.requests += requests;
		match reply {
			Ok(wire::Reply::Done { id }) => {
				q.journal.ack(&entry.op, Outcome::Applied, None).ok();
				q.settled.push(Settled::Landed { op: entry.op, id });
				acked = true;
			},
			Ok(wire::Reply::Refused(why)) => {
				// It leaves the queue *seen*: silently dropping someone's mv
				// is the thing this design exists to prevent
				log::warn!("tree: the node refused a write: {why}");
				q.journal.ack(&entry.op, Outcome::Dropped, None).ok();
				q.settled.push(Settled::Refused { op: entry.op, why });
				acked = true;
			},
			Err(why) => {
				log::debug!("tree: can't reach the node ({why}); the queue waits.");
				break Pass::Failed;
			},
		}
	};
	if acked {
		queue.lock().unwrap().sweep_spool();
	}
	end
}

/// One op over the wire, and what it cost. `Err` is "nobody answered".
async fn send(
	queue: &Arc<Mutex<TreeQueue>>,
	cfg: &Config,
	token: Option<&str>,
	op: &Op,
) -> (Result<wire::Reply, String>, u64) {
	match op {
		Op::Mkdir { path } => {
			let (parent, name) = Op::split(path);
			(wire::mkdir(cfg, token, parent, name).await, 1)
		},
		Op::Mv { from, to } => {
			let (parent, name) = Op::split(to);
			(wire::mv(cfg, token, from, parent, Some(name)).await, 1)
		},
		Op::Rm { path } => (wire::rm(cfg, token, path).await, 1),
		Op::Link {
			path,
			blake3,
			size,
			mtime,
			spool,
			rewrite,
		} => {
			let mut requests = 1;
			// The bytes first — the blobs door is the wire, idempotent by
			// content address, so a replay after a crash is safe. In a
			// rewrite they also go before the old entry's `rm`: a refusal
			// here leaves the old version standing.
			let missing =
				match batch::have(cfg, token, None, std::slice::from_ref(blake3)).await {
					Ok(missing) => missing,
					Err(why) => return (Err(why), requests),
				};
			if !missing.is_empty() {
				let blob = batch::Blob {
					hash: blake3.clone(),
					size: *size,
					path: queue.lock().unwrap().spool.path(&Upload {
						file: spool.clone(),
						mime: String::new(),
						size: *size,
					}),
				};
				requests += 1;
				match batch::send_blobs(cfg, token, None, &[blob]).await {
					Ok(reply) => {
						if let Some(refusal) = reply.refused.first() {
							return (Ok(wire::Reply::Refused(refusal.why.clone())), requests);
						}
					},
					Err(why) => return (Err(why), requests),
				}
			}
			if *rewrite {
				// A refusal here is "nothing to replace" — a retry after the
				// wire died between the rm and the link — and the link goes
				// on; anything else the node holds against it (a collision,
				// something still pointing at the old bytes) refuses the
				// link next, and that's the op's answer.
				requests += 1;
				match wire::rm(cfg, token, path).await {
					Ok(wire::Reply::Refused(why)) => {
						log::debug!("tree: nothing to replace at {path} ({why}); linking anyway.");
					},
					Ok(wire::Reply::Done { .. }) => {},
					Err(why) => return (Err(why), requests),
				}
			}
			let (parent, name) = Op::split(path);
			requests += 1;
			(
				wire::link(cfg, token, parent, name, blake3, *mtime).await,
				requests,
			)
		},
	}
}
