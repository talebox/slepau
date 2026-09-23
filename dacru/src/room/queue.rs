//! A journal and its spool, and the one drainer that empties them.
//!
//! **Why (D2).** Two rooms take writes — the tree ([`crate::canon`]) and
//! the dock ([`crate::kurji`]) — and each had grown its own copy of the
//! same three hundred and fifty lines: open a journal beside a spool, push
//! bytes then the line naming them, hand the lines to the wire FIFO, ack
//! each one, back off when nobody answers, sweep the spool to what is
//! still queued. Not similar code — the same code, down to the two backoff
//! constants and the shape of the `select!`.
//!
//! What the rooms keep is what is genuinely theirs: what a line *says*
//! ([`Line`]) and what sending one *means* ([`Carry`]). Everything else —
//! the pairing, the FIFO, the one backoff, the sweep discipline — is here,
//! once.
//!
//! Where the two copies differed the tree's shape won, and the reason is
//! **R3**: the dock read the whole spooled photo *under the queue's lock*,
//! and every syscall in that room takes the same lock to fold in what
//! settled. A gigabyte on a slow disk stalled every `stat`, `ls` and
//! `open` under `kurji/` until the read finished. So the drainer takes the
//! lock to learn a **path** and lets it go before a byte moves
//! ([`Carry::send`] never sees a `Vec`), and the carry streams from the
//! file.
//!
//! The other half of the discipline: **the ack is the journal**. A room's
//! syscall answers once its line is fsync'd, so offline is only a slower
//! drain — the bytes are on disk and the line names them. A refusal (an
//! answer that won't change on a retry) leaves the queue *seen*: silently
//! dropping somebody's photo is the thing this design exists to prevent.
//! raw guards: the takes below `#[cfg(test)]` are deliberate. Every
//! production lock in this crate goes through `lock_ok` (`src/lock.rs`),
//! which also clears the poison and names the caller once; in a test a
//! poisoned lock is a finding and it should be loud.

use std::{
	collections::HashSet,
	fs, io,
	path::{Path, PathBuf},
	sync::{Arc, Mutex, mpsc},
	time::Instant,
};

use client::{
	journal::{self, Journal, Outcome},
	proto::mint_op,
	upload::{Spool, Upload},
};
use serde::{Serialize, de::DeserializeOwned};
use tokio::sync::mpsc::UnboundedReceiver;

// After the wire fails the drainer waits before trying again, then longer
// each time up to a cap, and a nudge or a poke resets it — the crate's one
// ladder, [`crate::courier::Backoff`]. This module used to hold a second
// pair of constants and do its own doubling, which is exactly the drift
// that let two lanes' patience disagree.
use crate::{courier::Backoff, lock::LockOk};

/// What the drainer settled — for the room to fold into its view
/// ([`crate::room::settle`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Settled {
	/// The op landed; `id` is what the node named what it made.
	Landed { op: String, id: String },
	/// The node's final no: the op left the queue seen.
	Refused { op: String, why: String },
	/// A line that wouldn't parse: let go.
	Unreadable { op: String },
}

/// What the wire said about one op. The distinction a drain lives by: the
/// outer `Err` is "nobody answered" (the queue waits), [`Reply::Refused`]
/// is an answer that won't change on a retry (surface it, let the line go).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
	/// It landed, and this is the node's own name for what it made.
	Done { id: String },
	/// It will never land as asked — the node's reason, verbatim.
	Refused(String),
}

/// One queued line, as it crosses the disk.
///
/// A room's own shape: `canon::Op` is a mkdir/mv/rm/link, `kurji::Birth` is
/// a photo on its way to the counter. All the queue needs to know is
/// whether the line names bytes in the spool.
pub trait Line: Serialize + DeserializeOwned + Send + 'static {
	/// The spool file this line names, if it carries bytes at all.
	fn spool(&self) -> Option<&str>;
}

/// A journal and the spool beside it: one fsync'd line per write, the bytes
/// of a dropped file spooled next to it, shared between the room (on the
/// syscall thread) and the drainer (on the courier's runtime).
///
/// Neither side ever holds the lock across a wait. The room's syscalls are
/// local; the drainer takes it to read the next line and to write an ack,
/// and — since R3 — never for the IO in between.
pub struct SpooledQueue<L> {
	journal: Journal,
	spool: Spool,
	/// Every line's resource starts with this; the rest is minted, so no two
	/// ops ever coalesce into one entry (each is its own promise).
	prefix: &'static str,
	/// Settled since the room last looked.
	settled: Vec<Settled>,
	/// Requests the drainer made since the room last counted.
	requests: u64,
	/// A seam for the tests: what another thread tries between a birth's
	/// spool and its journal line — under the hold, so it waits.
	#[cfg(test)]
	pub between_spool_and_line: Option<Box<dyn FnMut() + Send>>,
	_line: std::marker::PhantomData<L>,
}

impl<L: Line> SpooledQueue<L> {
	/// The journal at `journal_dir`, the spool at `spool_dir`. `quota`
	/// bounds the journal — pressure refuses new lines visibly (`ENOSPC`),
	/// never trims. Each room wraps this in an `open` of its own, which
	/// knows where under the data dir its two directories live.
	pub fn open_in(
		journal_dir: PathBuf,
		spool_dir: PathBuf,
		quota: Option<u64>,
		prefix: &'static str,
	) -> io::Result<Self> {
		let mut journal = Journal::open(journal_dir)?;
		if let Some(bytes) = quota {
			journal = journal.with_quota(bytes);
		}
		Ok(Self {
			journal,
			spool: Spool::open(spool_dir)?,
			prefix,
			settled: Vec::new(),
			requests: 0,
			#[cfg(test)]
			between_spool_and_line: None,
			_line: std::marker::PhantomData,
		})
	}

	/// Lands one line — fsync'd — and answers the op id it travels under.
	pub fn push(&mut self, line: &L) -> io::Result<String> {
		let resource = format!("{}{}_{}", self.prefix, mint_op(), mint_op());
		self.write(&resource, line)
	}

	/// Bytes and the line naming them, **in one hold of the queue**: the
	/// bytes spooled (fsync'd), then the line journaled. [`Self::sweep_spool`]
	/// keeps the spool to what queued lines name and takes this same lock, so
	/// it can never run between the two and take the bytes of a file that was
	/// about to be named — which, on its own thread, it did. A line that
	/// won't land unspools the bytes: nothing lingers unnamed.
	pub fn push_spooled(
		&mut self,
		bytes: &[u8],
		mime: &str,
		line: impl FnOnce(&Upload) -> L,
	) -> io::Result<(Upload, String)> {
		let upload = self.spool.add(bytes, mime)?;
		#[cfg(test)]
		if let Some(hook) = &mut self.between_spool_and_line {
			hook();
		}
		let resource = format!("{}{}", self.prefix, upload.file);
		match self.write(&resource, &line(&upload)) {
			Ok(op_id) => Ok((upload, op_id)),
			Err(err) => {
				fs::remove_file(self.spool.path(&upload)).ok();
				Err(err)
			},
		}
	}

	fn write(&mut self, resource: &str, line: &L) -> io::Result<String> {
		let value = serde_json::to_string(line).expect("a queued line is serializable");
		self.journal.push(resource, &value, None)
	}

	/// Ops still on their way home — the grey check's number.
	pub fn pending_count(&self) -> usize { self.journal.pending_count() }

	/// What settled since the room last took it, and what it cost.
	pub fn take_settled(&mut self) -> (Vec<Settled>, u64) {
		(
			std::mem::take(&mut self.settled),
			std::mem::take(&mut self.requests),
		)
	}

	/// The next line the wire hasn't been handed, oldest first.
	pub fn next_unsent(&self) -> Option<journal::Entry> {
		self.journal.next_unsent().cloned()
	}

	/// Every line in the queue, oldest first — what a pass is about to send,
	/// so a [`Carry`] can ask once what it would otherwise ask per op (P9).
	pub fn queued(&self) -> Vec<L> {
		self
			.journal
			.iter()
			.filter_map(|e| serde_json::from_str(&e.value).ok())
			.collect()
	}

	/// Where a line's bytes are. Through [`Spool::path`], never a raw join:
	/// a spool name read back from a tampered journal must not become a path
	/// out of the spool.
	pub fn spool_path(&self, line: &L) -> Option<PathBuf> {
		let file = line.spool()?;
		Some(self.spool.path(&Upload {
			file: file.to_owned(),
			mime: String::new(),
			size: 0,
		}))
	}

	/// It landed: the line leaves the journal, and the room learns what the
	/// node called it.
	pub fn landed(&mut self, op: String, id: String) {
		self.journal.ack(&op, Outcome::Applied, None).ok();
		self.settled.push(Settled::Landed { op, id });
	}

	/// A final no: the line leaves the journal **seen**.
	pub fn refused(&mut self, op: String, why: String) {
		self.journal.ack(&op, Outcome::Dropped, None).ok();
		self.settled.push(Settled::Refused { op, why });
	}

	/// A line nobody can read: let it go, and say so.
	pub fn unreadable(&mut self, op: String) {
		self.journal.ack(&op, Outcome::Dropped, None).ok();
		self.settled.push(Settled::Unreadable { op });
	}

	/// The drainer made this many requests on the room's behalf.
	pub fn asked(&mut self, requests: u64) { self.requests += requests; }

	/// Keeps the spool to exactly the files queued lines still name.
	///
	/// Only ever under the queue's lock — the hold [`Self::push_spooled`]
	/// takes is what keeps a birth's bytes safe from it.
	pub fn sweep_spool(&self) {
		let keep: HashSet<String> = self
			.journal
			.iter()
			.filter_map(|e| serde_json::from_str::<L>(&e.value).ok())
			.filter_map(|line| line.spool().map(str::to_owned))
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

	/// How many files are in the spool.
	#[cfg(test)]
	pub fn spooled(&self) -> usize {
		fs::read_dir(self.spool.dir())
			.map(|d| d.count())
			.unwrap_or(0)
	}
}

/// What wakes the drainer.
pub struct Nudge {
	/// Drain now even inside a backoff — the node is back, or somebody
	/// insists.
	pub force: bool,
	/// Answered when the pass ends (or at once, if there's nothing to do).
	pub reply: Option<mpsc::SyncSender<()>>,
}

/// The drainer's inbox — one channel, so the queue always arrives before
/// the first nudge about it.
pub enum Wake<L> {
	Nudge(Nudge),
	/// The room's queue, handed once.
	Queue(Arc<Mutex<SpooledQueue<L>>>),
}

/// What one room's lines mean on the wire — the only part of a drain that
/// isn't shared.
pub trait Carry: Send + Sync + 'static {
	/// What the room calls itself in a log line: `tree`, `dock`.
	const WHO: &'static str;

	/// One queued line, as this room writes it.
	type Item: Line;

	/// The line behind a journal entry, or `None` if it isn't readable here.
	fn parse(entry: &journal::Entry) -> Option<Self::Item> {
		serde_json::from_str(&entry.value).ok()
	}

	/// Everything this pass will send, before any of it goes — one place to
	/// ask what can be asked once rather than once per op (P9). Failing here
	/// is not an error: every `send` still stands on its own.
	fn ahead(&self, _pass: &[Self::Item]) -> impl Future<Output = ()> + Send { async {} }

	/// One line over the wire. `spool` is where its bytes are — **a path,
	/// never the bytes** (R3): the queue's lock is already released, and a
	/// body streams from the file rather than through memory.
	fn send(
		&self,
		item: &Self::Item,
		spool: Option<&Path>,
	) -> impl Future<Output = Result<Reply, String>> + Send;

	/// Requests this carry has made and not yet had counted — the room's
	/// wire-call number includes what the drainer spent on its behalf.
	/// Taking them resets the count.
	fn asked(&self) -> u64 { 0 }
}

/// How a pass ended.
enum Pass {
	Empty,
	Failed,
}

/// The drainer: waits for a queue, then for nudges and its own retries.
///
/// Offline is a slower drain — the bytes are on disk and the line is
/// fsync'd, so a laptop that dropped forty photos on a train hands them
/// over when it gets home.
pub async fn drain<C: Carry>(mut inbox: UnboundedReceiver<Wake<C::Item>>, carry: C) {
	let mut queue: Option<Arc<Mutex<SpooledQueue<C::Item>>>> = None;
	let mut retry_at: Option<Instant> = None;
	let mut backoff = Backoff::default();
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
			backoff.reset();
		}
		if let Some(q) = &queue
			&& (nudge.force || !backing_off)
		{
			match pass(q, &carry).await {
				Pass::Empty => {
					retry_at = None;
					backoff.reset();
				},
				Pass::Failed => retry_at = Some(Instant::now() + backoff.again()),
			}
		}
		if let Some(reply) = nudge.reply {
			reply.try_send(()).ok();
		}
	}
}

/// One pass: FIFO until the queue is empty or the wire fails.
async fn pass<C: Carry>(queue: &Arc<Mutex<SpooledQueue<C::Item>>>, carry: &C) -> Pass {
	let who = C::WHO;
	// What this pass is about to send, so the carry can ask its questions in
	// one round trip instead of one per op (P9). Only worth reading the
	// journal back for when there is more than one line in it — a pass
	// carrying one op asks the same question either way.
	if queue.lock_ok().pending_count() > 1 {
		let ahead = queue.lock_ok().queued();
		carry.ahead(&ahead).await;
		queue.lock_ok().asked(carry.asked());
	}
	let end = loop {
		let Some(entry) = queue.lock_ok().next_unsent() else {
			break Pass::Empty;
		};
		let Some(item) = C::parse(&entry) else {
			log::warn!(
				"{who}: a queued line wasn't readable, letting it go ({}).",
				entry.op
			);
			queue.lock_ok().unreadable(entry.op);
			continue;
		};
		// The path under the lock, every byte outside it (R3). Every syscall
		// in the room takes this same lock to fold in what settled, so a
		// gigabyte read while it waits is a mount that stopped answering.
		let spool = queue.lock_ok().spool_path(&item);
		let reply = carry.send(&item, spool.as_deref()).await;
		let mut q = queue.lock_ok();
		q.asked(carry.asked());
		match reply {
			Ok(Reply::Done { id }) => q.landed(entry.op, id),
			// It leaves the queue *seen*: silently dropping somebody's write
			// is the thing this design exists to prevent
			Ok(Reply::Refused(why)) => {
				log::warn!("{who}: the node wouldn't take a write: {why}");
				q.refused(entry.op, why);
			},
			Err(why) => {
				log::debug!("{who}: can't reach the node ({why}); the queue waits.");
				break Pass::Failed;
			},
		}
	};
	// The sweep runs at **every** pass end, acked or not. It keeps exactly
	// what queued lines name, so a failed pass is safe to sweep — and it had
	// to be: an orphaned spool file (a birth whose line never landed) used
	// to wait for some *other* op to ack before its bytes were collected, so
	// an empty queue never collected anything at all.
	queue.lock_ok().sweep_spool();
	end
}

#[cfg(test)]
mod tests {
	use std::{
		collections::VecDeque,
		sync::atomic::{AtomicU64, Ordering},
		time::Duration,
	};

	use common::test_env::TmpDir;
	use serde::Deserialize;
	use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

	use super::*;

	/// A room's line, as small as one gets: something to say, and maybe some
	/// bytes in the spool.
	#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
	struct Note {
		what: String,
		spool: Option<String>,
	}

	impl Line for Note {
		fn spool(&self) -> Option<&str> { self.spool.as_deref() }
	}

	fn queue_at(test: &str) -> (TmpDir, Arc<Mutex<SpooledQueue<Note>>>) {
		let dir = TmpDir::new("dacru_queue", test);
		let queue =
			SpooledQueue::open_in(dir.join("journal"), dir.join("spool"), None, "test/queue/")
				.expect("a journal and a spool");
		(dir, Arc::new(Mutex::new(queue)))
	}

	/// Runs the drainer on a runtime of its own, the way the courier does.
	/// The sender comes back: dropping it is what ends the drainer.
	fn drainer<C: Carry>(
		queue: Arc<Mutex<SpooledQueue<C::Item>>>,
		carry: C,
	) -> UnboundedSender<Wake<C::Item>> {
		let (wake, inbox) = unbounded_channel();
		wake.send(Wake::Queue(queue)).ok();
		std::thread::spawn(move || {
			let rt = tokio::runtime::Builder::new_current_thread()
				.enable_all()
				.build()
				.expect("a runtime");
			rt.block_on(drain(inbox, carry));
		});
		wake
	}

	/// How long an effect on another thread gets to show up in the queue: a
	/// pass a test can see has landed by then or something is wrong. The
	/// budget is a ceiling on a busy box, never what a test asserts about
	/// the queue's discipline — that is asserted on the lock itself, where
	/// no clock decides (`a_slow_spool_read_never_blocks_a_syscall`).
	const SETTLE: Duration = Duration::from_secs(5);

	/// Waits for `f`, up to [`SETTLE`].
	fn until(mut f: impl FnMut() -> bool) -> bool {
		let began = Instant::now();
		while began.elapsed() < SETTLE {
			if f() {
				return true;
			}
			std::thread::sleep(Duration::from_millis(5));
		}
		false
	}

	/// A carry that says it has started and then **parks inside the send**
	/// until the test lets it go — then reads the bytes off the spool the way
	/// a slow disk would.
	///
	/// A parked send is what a slow disk *is*, from the queue's side: a send
	/// future in flight on the drainer's thread. Parking it on a channel
	/// makes that state something the test *knows*, instead of something it
	/// infers from a wall clock — the old shape's 600 ms sleep and 400 ms
	/// budget measured the machine's scheduling as much as the queue's
	/// discipline (under a concurrent `cargo check --workspace`, 11 of 30
	/// runs failed on "only 33–72 syscalls got through in 400 ms" — none of
	/// them on the wait itself). The read is still a real `fs::read` of the
	/// whole spool, on the drainer's thread.
	struct Parked {
		/// Sent from inside the send, once, before it parks.
		started: mpsc::Sender<()>,
		/// The test's go-ahead: in the product the wait is a disk's.
		go: Arc<Mutex<mpsc::Receiver<()>>>,
		read: Arc<AtomicU64>,
	}

	impl Carry for Parked {
		const WHO: &'static str = "parked";

		type Item = Note;

		fn send(
			&self,
			_item: &Note,
			spool: Option<&Path>,
		) -> impl Future<Output = Result<Reply, String>> + Send {
			let path = spool.map(Path::to_path_buf);
			let started = self.started.clone();
			let go = self.go.clone();
			let read = self.read.clone();
			async move {
				let path = path.ok_or("a line with bytes names them")?;
				started.send(()).ok();
				// Parked: the drainer is inside the send, past every lock hold,
				// until the test says a disk answered. The timeout is a leak
				// guard for a test that died before its go-ahead, not a budget.
				go.lock()
					.unwrap()
					.recv_timeout(SETTLE)
					.expect("the test lets the read go");
				let bytes = fs::read(&path).map_err(|e| e.to_string())?;
				read.store(bytes.len() as u64, Ordering::SeqCst);
				Ok(Reply::Done {
					id: "babab_dabab".into(),
				})
			}
		}
	}

	/// **R3, the whole reason this module exists.** The dock used to read the
	/// entire spooled photo *under the queue's lock* — and every syscall in
	/// that room takes the same lock to fold in what the drainer settled, so
	/// a gigabyte on a slow disk stalled every `stat`, `ls` and `open` under
	/// `kurji/` until the read finished. The drainer takes the lock to learn
	/// a path and lets it go before a byte moves.
	///
	/// A real concurrency test: the send is genuinely in flight on the
	/// drainer's thread — parked there by the test's own channel — while
	/// this one asks what a syscall would wait.
	#[test]
	fn a_slow_spool_read_never_blocks_a_syscall() {
		let (_dir, queue) = queue_at("slow_read");
		let photo = vec![7u8; 512 * 1024];
		queue
			.lock()
			.unwrap()
			.push_spooled(&photo, "image/jpeg", |up| Note {
				what: "a photo".into(),
				spool: Some(up.file.clone()),
			})
			.expect("a birth");
		let read = Arc::new(AtomicU64::new(0));
		let (started, started_rx) = mpsc::channel();
		let (go, go_rx) = mpsc::channel();
		let _wake = drainer(queue.clone(), Parked {
			started,
			go: Arc::new(Mutex::new(go_rx)),
			read: read.clone(),
		});
		// The send is genuinely in flight before the first question is
		// asked: it said so, and it stays parked until let go. A wait on
		// that signal — the send is on the drainer's thread, not a clock's.
		started_rx
			.recv_timeout(SETTLE)
			.expect("the pass reaches its send");

		// The read is in flight. This is a syscall's question — `settle()`
		// takes exactly this lock — and it must be answerable *now*: the
		// drainer took the lock to learn a path and let it go before a byte
		// moved. `try_lock` fails the assertion at once instead of parking
		// the test on a lock a buggy drainer would hold for the whole read;
		// a hundred takes, because one proves a moment, not a discipline.
		for _ in 0..100 {
			let pending = queue
				.try_lock()
				.expect("a syscall's lock stays free while the read is in flight")
				.pending_count();
			assert_eq!(pending, 1, "…and it really was still sending");
		}

		// The disk answers: the bytes are read off the spool, on the
		// drainer's thread, and must land whole.
		go.send(())
			.expect("the send is parked, waiting for the go-ahead");
		assert!(
			until(|| queue.lock().unwrap().pending_count() == 0),
			"the birth lands"
		);
		assert_eq!(read.load(Ordering::SeqCst), photo.len() as u64);
		let (settled, _) = queue.lock().unwrap().take_settled();
		assert!(
			matches!(&settled[..], [Settled::Landed { id, .. }] if id == "babab_dabab"),
			"one birth, landed: {settled:?}"
		);
		// The sweep is its own step at the pass's end — wait for it to show,
		// rather than assume it beat this thread to the look (it won the
		// race to `pending_count() == 0`, which is not that one).
		assert!(
			until(|| queue.lock().unwrap().spooled() == 0),
			"acked: the spool is swept"
		);
	}

	/// A carry that answers a script, remembers what a pass told it was
	/// coming (P9's seam) and counts its own requests.
	struct Scripted {
		answers: Mutex<VecDeque<Result<Reply, String>>>,
		ahead: Mutex<Vec<String>>,
		asked: AtomicU64,
	}

	impl Scripted {
		fn new(answers: Vec<Result<Reply, String>>) -> Self {
			Self {
				answers: Mutex::new(answers.into()),
				ahead: Mutex::new(Vec::new()),
				asked: AtomicU64::new(0),
			}
		}
	}

	impl Carry for Arc<Scripted> {
		const WHO: &'static str = "scripted";

		type Item = Note;

		fn ahead(&self, pass: &[Note]) -> impl Future<Output = ()> + Send {
			let seen: Vec<String> = pass.iter().map(|n| n.what.clone()).collect();
			let me = self.clone();
			async move {
				*me.ahead.lock().unwrap() = seen;
				// One question for the whole pass, however many lines it holds
				me.asked.fetch_add(1, Ordering::SeqCst);
			}
		}

		fn send(
			&self,
			_item: &Note,
			_spool: Option<&Path>,
		) -> impl Future<Output = Result<Reply, String>> + Send {
			let me = self.clone();
			async move {
				me.asked.fetch_add(1, Ordering::SeqCst);
				me.answers
					.lock()
					.unwrap()
					.pop_front()
					.unwrap_or(Err("the script ran out".into()))
			}
		}

		fn asked(&self) -> u64 { self.asked.swap(0, Ordering::SeqCst) }
	}

	/// The fold every drainer shares: what landed leaves the queue named,
	/// what was refused leaves it *seen*, and a wire that stopped answering
	/// ends the pass with everything after it still queued. The requests the
	/// drainer spent are the room's to count.
	#[test]
	fn a_pass_folds_what_landed_what_was_refused_and_stops_at_a_dead_wire() {
		let (_dir, queue) = queue_at("fold");
		for what in ["first", "second", "third"] {
			queue
				.lock()
				.unwrap()
				.push(&Note {
					what: what.into(),
					spool: None,
				})
				.expect("a line");
		}
		let carry = Arc::new(Scripted::new(vec![
			Ok(Reply::Done {
				id: "babab_dabab".into(),
			}),
			Ok(Reply::Refused("somebody else holds that name".into())),
			Err("nobody answered".into()),
		]));
		let _wake = drainer(queue.clone(), carry.clone());
		assert!(
			until(|| queue.lock().unwrap().pending_count() == 1),
			"two settle, one waits"
		);
		let (settled, requests) = queue.lock().unwrap().take_settled();
		assert_eq!(settled.len(), 2);
		assert!(matches!(&settled[0], Settled::Landed { id, .. } if id == "babab_dabab"));
		assert!(matches!(&settled[1], Settled::Refused { why, .. } if why.contains("name")));
		// One for the pass's own question (P9), one per line it sent
		assert_eq!(requests, 4);
		assert_eq!(
			*carry.ahead.lock().unwrap(),
			vec!["first", "second", "third"],
			"a carry is told the whole pass before any of it goes"
		);
	}

	/// A line nobody can read is let go, said out loud, and doesn't wedge
	/// the queue behind it.
	#[test]
	fn a_line_that_wont_parse_leaves_the_queue() {
		let (dir, queue) = queue_at("torn");
		queue
			.lock()
			.unwrap()
			.push(&Note {
				what: "readable".into(),
				spool: None,
			})
			.expect("a line");
		// A journal whose value isn't a `Note` at all — a line from an older
		// shape, or a torn one
		{
			let mut q = queue.lock().unwrap();
			q.journal
				.push("test/queue/nonsense", "{\"not\":\"a note\"}", None)
				.expect("a line");
		}
		let carry = Arc::new(Scripted::new(vec![Ok(Reply::Done {
			id: "babab_dabab".into(),
		})]));
		let _wake = drainer(queue.clone(), carry);
		assert!(
			until(|| queue.lock().unwrap().pending_count() == 0),
			"both lines leave"
		);
		let (settled, _) = queue.lock().unwrap().take_settled();
		assert_eq!(settled.len(), 2);
		assert!(
			settled
				.iter()
				.any(|s| matches!(s, Settled::Unreadable { .. })),
			"the room hears about the one nobody could read"
		);
		drop(dir);
	}

	/// **The orphan sweep (R-low).** The spool is kept to exactly what queued
	/// lines name — and that sweep used to run only after a pass that *acked*
	/// something, so a birth whose journal line never landed left its bytes
	/// sitting there until some other op happened to ack. An empty queue
	/// never swept at all.
	#[test]
	fn an_empty_pass_still_collects_an_orphaned_spool_file() {
		let (dir, queue) = queue_at("orphan");
		let orphan = dir.join("spool").join("babab_dabab");
		fs::write(&orphan, b"bytes no line names").expect("an orphan");
		assert_eq!(queue.lock().unwrap().pending_count(), 0, "nothing queued");
		let carry = Arc::new(Scripted::new(vec![]));
		let _wake = drainer(queue.clone(), carry);
		assert!(until(|| !orphan.exists()), "the empty pass swept it");
		assert_eq!(queue.lock().unwrap().spooled(), 0);
	}

	/// The bytes and the line naming them are one hold of the queue: a sweep
	/// on another thread can't come between them and take the bytes of a file
	/// that was about to be named.
	#[test]
	fn a_sweep_between_the_spool_and_the_line_cant_take_a_birth() {
		let (_dir, queue) = queue_at("sweep_race");
		let hold = queue.clone();
		queue.lock().unwrap().between_spool_and_line = Some(Box::new(move || {
			let q = hold.clone();
			std::thread::spawn(move || q.lock().unwrap().sweep_spool());
			std::thread::sleep(Duration::from_millis(200));
		}));
		queue
			.lock()
			.unwrap()
			.push_spooled(b"bytes", "", |up| Note {
				what: "a photo".into(),
				spool: Some(up.file.clone()),
			})
			.expect("a birth");
		assert_eq!(
			queue.lock().unwrap().spooled(),
			1,
			"the bytes about to be named survive the sweep"
		);
	}

	/// A carry that blows up when the drainer asks it what it spent — which
	/// the pass does with the queue's own lock in hand
	/// (`q.asked(carry.asked())`). Not a contrived seam: any panic anywhere
	/// under that hold does the same thing.
	struct Doomed;

	impl Carry for Doomed {
		const WHO: &'static str = "doomed";

		type Item = Note;

		fn send(
			&self,
			_item: &Note,
			_spool: Option<&Path>,
		) -> impl Future<Output = Result<Reply, String>> + Send {
			async {
				Ok(Reply::Done {
					id: "babab_dabab".into(),
				})
			}
		}

		fn asked(&self) -> u64 { panic!("a pass went wrong with the lock in hand") }
	}

	/// **R10, the drainer's half.** The drainer runs on the courier's
	/// runtime and shares this lock with the room, whose every syscall
	/// takes it to fold in what settled. Unwrapping it meant one panic on
	/// the drainer's thread wedged the *mount*: the next `stat` under that
	/// room unwrapped a poisoned `Err`, panicked on the FUSE thread, and a
	/// FUSE thread that unwinds is a process that exits with the kernel
	/// still holding the mountpoint.
	///
	/// So: kill the drainer mid-pass, then ask the queue what a syscall
	/// asks it. The answer comes back, the write nobody acked is still
	/// queued, and a fresh drainer carries it home.
	#[test]
	fn a_drainer_that_dies_holding_the_lock_leaves_the_queue_answering() {
		let (_dir, queue) = queue_at("poisoned_drainer");
		queue
			.lock()
			.unwrap()
			.push(&Note {
				what: "a save mid-flight".into(),
				spool: None,
			})
			.expect("a line");

		let doomed = drainer(queue.clone(), Doomed);
		assert!(
			until(|| queue.is_poisoned()),
			"the drainer really died with the lock in hand"
		);
		drop(doomed);

		// What every syscall in the room does first (`TreeRoom::settle`)
		let (settled, _) = queue.lock_ok().take_settled();
		assert!(settled.is_empty(), "the panic came before the ack");
		assert_eq!(
			queue.lock_ok().pending_count(),
			1,
			"and the save is still queued — nothing was lost"
		);
		assert!(
			!queue.is_poisoned(),
			"the flag is cleared, so the line is said once, not per syscall"
		);

		// …and the queue is not just readable, it still works
		let carry = Arc::new(Scripted::new(vec![Ok(Reply::Done {
			id: "babab_dabab".into(),
		})]));
		let _wake = drainer(queue.clone(), carry);
		assert!(
			until(|| queue.lock_ok().pending_count() == 0),
			"a fresh drainer carries it home"
		);
	}
}
