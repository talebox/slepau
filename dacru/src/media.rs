//! The `kurji/` room — the loading dock (docs/dacru.md §The media room).
//! *The counter, as files.* Named `kurji/` at the mount since
//! docs/kurji.md seam 4 (the crate and the wire stay `media` until seam
//! 5's rename); the module and every doc comment below still say "the
//! dock" for the same reason `chunks/` is still `World` underneath.
//!
//! Thinner than the others, and mostly reads. The gallery's records with
//! their real names, sizes and dates, **flat**: the counter refuses
//! folders and so does the dock, because hierarchy over matter is chunk's
//! job — `mkdir` here is `EPERM`, not a limitation but the shape.
//! Placeholders carry the right `st_size`, and the two inherited rules
//! hold verbatim:
//!
//! - **A crawler earns metadata only.** A listing, a `stat`, an
//!   `ls -l` of ten thousand photos moves no bytes. `open()` is the human
//!   gesture that faults a payload in through the shared blob cache; a
//!   `read` on a file nobody opened is `EBADF`, never a fetch nobody
//!   asked for. [`crate::pin`] is the other gesture — fetching ahead, on
//!   purpose.
//! - **Quota pressure is `ENOSPC`.** The cache refuses visibly when it's
//!   spent, and what somebody pinned is never what goes.
//!
//! Writes are **births only**. Dropping a file in spools its bytes beside
//! the journal and journals one line naming them (`client::upload::Spool`,
//! exactly the app's own uploads), and the syscall answers there — the ack
//! is the journal. The drainer POSTs it to the gallery's own upload door
//! and the record comes back with its id. Writing *over* a record isn't a
//! thing the counter sells, so the dock doesn't either: `EPERM`, with a
//! sentence in the log.
//!
//! The room holds no wire (D9): what it can't answer from what it holds
//! it hands the [`Courier`] and waits bounded — `EAGAIN` past the
//! patience, the fetch still going, the next ask finding it landed. A
//! listing it already holds answers at once past its freshness and
//! refreshes behind the answer. FUSE-agnostic and in the library half
//! like [`crate::hosts`] and [`crate::facets`], with the counter behind
//! [`Counter`] so the in-crate tests drive every syscall with no kernel
//! and no node.

use std::{
	collections::{HashMap, HashSet},
	io::{Read, Seek},
	path::{Path, PathBuf},
	sync::{Arc, Mutex},
	time::{Duration, Instant},
};

use client::{
	blobs::{BlobCache, CacheError},
	conn::Config,
	counter::{self as wire, Record},
	journal::{Journal, Outcome},
	upload::{Spool, Upload},
};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc::UnboundedReceiver, watch};

use crate::{
	canon::TREE_BIT,
	courier::{Courier, Delivery, Fetch, Landed, Miss, Waiting},
	drain::{Nudge, Settled},
	facets::{Ask, FACET_BIT},
	hosts::{Entry, HOSTS_BIT, Meta},
};

/// The room's inode range: bit 59 set. 63 is the hosts room's, 62 the
/// tree room's, 61 the facet rooms', 60 the chunk door's; the notes
/// themselves count upward from 1. Nobody meets anybody.
pub const MEDIA_BIT: u64 = 1 << 59;
/// The `kurji/` dir itself, at the mount root — the facet rooms
/// (`by-date/`, `by-kind/`) render as its subdirectories now
/// (docs/kurji.md seam 4: they're views, and views live under `kurji/`).
pub const MEDIA_ROOT_INO: u64 = MEDIA_BIT | 1;
/// Its name there. The rename is FUSE-facing only — the slepau behind it
/// is still `media`, like the wire and the routes (docs/kurji.md seam 5).
pub const MEDIA_NAME: &str = "kurji";

/// How long a listing keeps answering before the counter is asked again
/// — the hosts room's TTL, and the bound within which a photo somebody
/// else just added shows up here.
const FRESH: Duration = Duration::from_secs(10);

/// How long the explicit [`MediaRoom::drain`] waits for a pass to end — a
/// one-shot consumer's wait, never a syscall's.
const DRAIN_PATIENCE: Duration = Duration::from_secs(60);

/// Bytes of dropped files the room holds in memory at once, across open
/// write buffers. Past it a file is `EFBIG` and a write that would spend
/// it `ENOSPC` — the bound that makes `truncate -s 1T` an errno instead
/// of an allocation that takes the process down (DACRU-4), the tree
/// room's rule verbatim.
pub const HOLD: u64 = 1 << 30;

/// The longest filename the room will spell, in bytes — the chunk room's
/// cap, and most filesystems'.
const NAME_MAX: usize = 200;

/// Every queued birth's resource starts with this; the spool's own minted
/// name finishes it, so two photos never coalesce into one line.
const RESOURCE_PREFIX: &str = "media/dock/";

/// After the wire fails, how long the drainer waits before trying again
/// — then longer each time, up to the cap; a nudge resets it. The tree
/// drainer's numbers.
const BACKOFF_START: Duration = Duration::from_secs(5);
const BACKOFF_MAX: Duration = Duration::from_secs(60);

/// Is this inode the media room's to answer?
pub fn in_room(ino: u64) -> bool {
	ino & MEDIA_BIT != 0 && ino & (HOSTS_BIT | TREE_BIT | FACET_BIT) == 0
}

// ── the wire ─────────────────────────────────────────────────────────

/// The counter, as the room needs it: what's on it, and the bytes behind
/// a record. A trait so the in-crate tests hand the room a fake node —
/// the same seam [`crate::facets::FacetWire`] keeps open, for the same
/// reason. `wait` says whether the caller has nothing to answer with and
/// will hold (bounded) for it, or is refreshing behind an answer it has.
pub trait Counter: Send {
	fn records(&mut self, wait: bool) -> Ask<Vec<Record>>;
	/// The bytes behind a record's full blake3.
	fn blob(&mut self, hex: &str) -> Ask<Option<Vec<u8>>>;
}

/// The real counter: media's own paged view and its blob door, through
/// the courier.
pub struct NodeCounter {
	courier: Courier,
	waiting: Waiting,
}

impl NodeCounter {
	/// A counter with a courier of its own — a one-shot process's shape.
	/// The mount shares one: [`Self::with_courier`].
	pub fn new(media: Config, token: Option<String>) -> std::io::Result<Self> {
		Ok(Self::with_courier(Courier::spawn(media, None, token)?))
	}

	pub fn with_courier(courier: Courier) -> Self {
		Self {
			courier,
			waiting: Waiting::default(),
		}
	}

	fn ask(&mut self, fetch: Fetch, wait: bool) -> Ask<Landed> {
		let got = if wait {
			self.courier.fetch(&mut self.waiting, fetch)
		} else {
			self.courier.poll(&mut self.waiting, fetch)
		};
		match got {
			Ok(Delivery {
				landed: Ok(landed), ..
			}) => Ask::Answered(landed),
			Ok(Delivery {
				landed: Err(why), ..
			}) => Ask::Failed(why),
			Err(Miss::Wait) => Ask::Wait,
			Err(Miss::Gone) => Ask::Failed("the wire half is gone".into()),
		}
	}
}

impl Counter for NodeCounter {
	fn records(&mut self, wait: bool) -> Ask<Vec<Record>> {
		match self.ask(Fetch::Records, wait) {
			Ask::Answered(Landed::Records(rows)) => Ask::Answered(rows),
			Ask::Answered(_) => Ask::Failed("the wire answered the wrong thing".into()),
			Ask::Wait => Ask::Wait,
			Ask::Failed(why) => Ask::Failed(why),
		}
	}

	fn blob(&mut self, hex: &str) -> Ask<Option<Vec<u8>>> {
		match self.ask(Fetch::Blob(hex.into()), true) {
			Ask::Answered(Landed::Blob(bytes)) => Ask::Answered(bytes),
			Ask::Answered(_) => Ask::Failed("the wire answered the wrong thing".into()),
			Ask::Wait => Ask::Wait,
			Ask::Failed(why) => Ask::Failed(why),
		}
	}
}

// ── the birth queue ──────────────────────────────────────────────────

/// One journaled birth, exactly as it crosses the disk. The bytes are in
/// the spool under `spool`; this line is the promise to hand them over.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub(crate) struct Birth {
	/// The name the record will wear — the file's own.
	pub name: String,
	#[serde(default)]
	pub mime: String,
	pub size: u64,
	pub blake3: String,
	pub spool: String,
}

/// The dock's write queue: journal + spool, shared between the room (on
/// the FUSE thread) and the drainer (on the courier's runtime), the way
/// [`crate::drain::TreeQueue`] is. Neither side holds the lock across a
/// wait.
pub(crate) struct DockQueue {
	journal: Journal,
	spool: Spool,
	/// Settled since the room last looked.
	settled: Vec<Settled>,
	/// Requests the drainer made since the room last counted.
	requests: u64,
}

impl DockQueue {
	/// `data` is dacru's data dir: `dock-journal/` and `dock-spool/` under
	/// it. `quota` bounds the journal — pressure refuses new births
	/// visibly (`ENOSPC`), never trims.
	pub fn open(data: &Path, quota: Option<u64>) -> std::io::Result<Self> {
		let mut journal = Journal::open(data.join("dock-journal"))?;
		if let Some(bytes) = quota {
			journal = journal.with_quota(bytes);
		}
		Ok(Self {
			journal,
			spool: Spool::open(data.join("dock-spool"))?,
			settled: Vec::new(),
			requests: 0,
		})
	}

	/// A birth, in one hold of the queue: the bytes spooled (fsync'd),
	/// then the line naming them journaled. [`Self::sweep_spool`] takes
	/// this same lock, so it can never run between the two and take the
	/// bytes of a file that was about to be named. A line that won't land
	/// unspools the bytes: nothing lingers unnamed.
	pub fn push(
		&mut self,
		bytes: &[u8],
		name: &str,
		mime: &str,
		blake3: &str,
	) -> std::io::Result<String> {
		let upload = self.spool.add(bytes, mime)?;
		let birth = Birth {
			name: name.to_owned(),
			mime: mime.to_owned(),
			size: upload.size,
			blake3: blake3.to_owned(),
			spool: upload.file.clone(),
		};
		let value = serde_json::to_string(&birth).expect("a birth is always serializable");
		match self
			.journal
			.push(&format!("{RESOURCE_PREFIX}{}", upload.file), &value, None)
		{
			Ok(op_id) => Ok(op_id),
			Err(err) => {
				std::fs::remove_file(self.spool.path(&upload)).ok();
				Err(err)
			},
		}
	}

	/// Births still on their way home.
	pub fn pending_count(&self) -> usize { self.journal.pending_count() }

	/// What settled since the room last took it, and what it cost.
	pub fn take_settled(&mut self) -> (Vec<Settled>, u64) {
		(
			std::mem::take(&mut self.settled),
			std::mem::take(&mut self.requests),
		)
	}

	/// Keeps the spool to exactly the files queued births still name.
	/// Only ever under the queue's lock — the hold [`Self::push`] takes is
	/// what keeps a birth's bytes safe from it.
	fn sweep_spool(&self) {
		let keep: HashSet<String> = self
			.journal
			.iter()
			.filter_map(|e| serde_json::from_str::<Birth>(&e.value).ok())
			.map(|b| b.spool)
			.collect();
		let Ok(entries) = std::fs::read_dir(self.spool.dir()) else {
			return;
		};
		for entry in entries.flatten() {
			let name = entry.file_name().to_string_lossy().into_owned();
			if !keep.contains(&name) {
				std::fs::remove_file(entry.path()).ok();
			}
		}
	}

	#[cfg(test)]
	pub fn births(&self) -> Vec<Birth> {
		self
			.journal
			.iter()
			.filter_map(|e| serde_json::from_str(&e.value).ok())
			.collect()
	}

	#[cfg(test)]
	pub fn spooled(&self) -> usize {
		std::fs::read_dir(self.spool.dir())
			.map(|d| d.count())
			.unwrap_or(0)
	}
}

/// The dock drainer's inbox — one channel, so the queue always arrives
/// before the first nudge about it.
pub(crate) enum Wake {
	Nudge(Nudge),
	/// The room's queue, handed once.
	Queue(Arc<Mutex<DockQueue>>),
}

/// How a pass ended.
enum Pass {
	Empty,
	Failed,
}

/// The drainer: waits for a queue, then for nudges and its own retries.
/// Offline is a slower drain — the bytes are on disk and the line is
/// fsync'd, so a laptop that dropped forty photos on a train hands them
/// over when it gets home.
pub(crate) async fn drain(
	mut inbox: UnboundedReceiver<Wake>,
	cfg: Config,
	token: watch::Receiver<Option<String>>,
) {
	let mut queue: Option<Arc<Mutex<DockQueue>>> = None;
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

/// One pass: FIFO until the queue is empty or the wire fails. A refusal
/// leaves the queue *seen* — silently dropping somebody's photo is the
/// thing this whole design exists to prevent.
async fn pass(
	queue: &Arc<Mutex<DockQueue>>,
	cfg: &Config,
	token: &watch::Receiver<Option<String>>,
) -> Pass {
	let mut acked = false;
	let end = loop {
		let Some(entry) = queue.lock().unwrap().journal.next_unsent().cloned() else {
			break Pass::Empty;
		};
		let Ok(birth) = serde_json::from_str::<Birth>(&entry.value) else {
			log::warn!(
				"dock: a queued birth wasn't readable, letting it go ({}).",
				entry.op
			);
			let mut q = queue.lock().unwrap();
			q.journal.ack(&entry.op, Outcome::Dropped, None).ok();
			q.settled.push(Settled::Unreadable { op: entry.op });
			continue;
		};
		// Through `Spool::path`, never a raw join: a `spool` read back from
		// a tampered journal must not become a path out of the spool
		let bytes = {
			let q = queue.lock().unwrap();
			std::fs::read(q.spool.path(&Upload {
				file: birth.spool.clone(),
				mime: birth.mime.clone(),
				size: birth.size,
			}))
		};
		let bytes = match bytes {
			Ok(bytes) => bytes,
			// The bytes a line promised are gone (a swept spool, a wiped
			// disk): a retry can never find them, so say so and let it go
			Err(err) => {
				log::warn!("dock: {}'s bytes are gone ({err}).", birth.name);
				let mut q = queue.lock().unwrap();
				q.journal.ack(&entry.op, Outcome::Dropped, None).ok();
				q.settled.push(Settled::Refused {
					op: entry.op,
					why: format!("its bytes are gone: {err}"),
				});
				acked = true;
				continue;
			},
		};
		let token = token.borrow().clone();
		let reply = wire::post(cfg, token.as_deref(), &birth.name, &birth.mime, &bytes).await;
		let mut q = queue.lock().unwrap();
		q.requests += 1;
		match reply {
			Ok(wire::Reply::Took(record)) => {
				q.journal.ack(&entry.op, Outcome::Applied, None).ok();
				q.settled.push(Settled::Landed {
					op: entry.op,
					id: record.id,
				});
				acked = true;
			},
			Ok(wire::Reply::Refused(why)) => {
				log::warn!("dock: your node wouldn't take {}: {why}", birth.name);
				q.journal.ack(&entry.op, Outcome::Dropped, None).ok();
				q.settled.push(Settled::Refused { op: entry.op, why });
				acked = true;
			},
			Err(why) => {
				log::debug!("dock: can't reach the node ({why}); the queue waits.");
				break Pass::Failed;
			},
		}
	};
	if acked {
		queue.lock().unwrap().sweep_spool();
	}
	end
}

// ── the room ─────────────────────────────────────────────────────────

/// What the room knows about one entry. A birth still on its way has no
/// `id` yet — the drainer's ack brings it.
struct Known {
	id: Option<String>,
	name: String,
	size: u64,
	mtime_ns: u64,
	b3: Option<String>,
	mime: String,
}

pub struct MediaRoom {
	wire: Box<dyn Counter>,
	/// The courier, when there is one: the dock's drain and its nudge.
	/// A room whose counter is a fake (the in-crate tests) may have none.
	courier: Option<Courier>,
	/// Shared with the other rooms: one cache, one quota — the mount's
	/// payload budget is a single number.
	cache: Arc<Mutex<BlobCache>>,
	queue: Arc<Mutex<DockQueue>>,
	/// Session-stable inos per record id — an open fd survives a refresh.
	ino_of: HashMap<String, u64>,
	/// The filename each record wears *here*. The incumbent keeps the
	/// clean name; a later record with the same name wears the suffix —
	/// per device, exactly the chunk room's clash rule, so a path never
	/// silently changes which photo it means under your feet.
	name_of: HashMap<String, String>,
	known: HashMap<u64, Known>,
	rows: Vec<(String, u64)>,
	by_name: HashMap<String, u64>,
	fresh: Option<Instant>,
	/// Which local inode each queued birth will name when it acks.
	queued_ino: HashMap<String, u64>,
	/// Open write buffers — a file being dropped in.
	bufs: HashMap<u64, Vec<u8>>,
	/// What the open buffers may hold together — [`HOLD`], smaller in tests.
	hold: u64,
	/// Opened (read) files → where their bytes sit in the cache.
	opened: HashMap<u64, PathBuf>,
	next_ino: u64,
	calls: u64,
}

impl MediaRoom {
	/// A room with a courier of its own — a one-shot process's shape.
	/// `data` is dacru's data dir: the dock's journal and spool live under
	/// it.
	pub fn new(
		cfg: Config,
		token: Option<String>,
		cache: Arc<Mutex<BlobCache>>,
		data: &Path,
	) -> std::io::Result<Self> {
		Self::with_courier(Courier::spawn(cfg, None, token)?, cache, data)
	}

	/// The mount's shape: one courier for every room.
	pub fn with_courier(
		courier: Courier,
		cache: Arc<Mutex<BlobCache>>,
		data: &Path,
	) -> std::io::Result<Self> {
		let wire = Box::new(NodeCounter::with_courier(courier.clone()));
		Self::with_wire(wire, Some(courier), cache, data, None)
	}

	/// A room whose counter is somebody else's — the seam that keeps this
	/// module driveable with no node in the loop.
	pub fn with_wire(
		wire: Box<dyn Counter>,
		courier: Option<Courier>,
		cache: Arc<Mutex<BlobCache>>,
		data: &Path,
		quota: Option<u64>,
	) -> std::io::Result<Self> {
		let queue = Arc::new(Mutex::new(DockQueue::open(data, quota)?));
		// The drainer's from here on: what a previous mount left goes first
		if let Some(courier) = &courier {
			courier.dock(queue.clone());
		}
		Ok(Self {
			wire,
			courier,
			cache,
			queue,
			ino_of: HashMap::new(),
			name_of: HashMap::new(),
			known: HashMap::new(),
			rows: Vec::new(),
			by_name: HashMap::new(),
			fresh: None,
			queued_ino: HashMap::new(),
			bufs: HashMap::new(),
			hold: HOLD,
			opened: HashMap::new(),
			// 1 is the room's own root
			next_ino: 2,
			calls: 0,
		})
	}

	/// How many times the wire answered anything (a wait isn't an answer).
	pub fn wire_calls(&self) -> u64 { self.calls }

	/// Bytes the (shared) cache holds — zero until somebody actually opens
	/// something, which is the crawler rule made assertable.
	pub fn cached_bytes(&self) -> u64 { self.cache.lock().unwrap().used() }

	/// Births still on their way home — the grey check's number.
	pub fn pending_count(&self) -> usize { self.queue.lock().unwrap().pending_count() }

	/// The record id behind an inode — the xattr badge. A birth the node
	/// hasn't taken yet has none, which is the honest answer.
	pub fn id_of(&self, ino: u64) -> Option<String> {
		self.known.get(&ino).and_then(|k| k.id.clone())
	}

	/// A birth this room has journaled and the node hasn't taken yet —
	/// `user.talebox.pending`, the chunk room's badge, meaning the same
	/// thing: the bytes are here, the record isn't.
	pub fn is_pending(&self, ino: u64) -> bool {
		self.known.get(&ino).is_some_and(|k| k.id.is_none())
	}

	/// A file whose bytes haven't been faulted in yet.
	pub fn is_placeholder(&self, ino: u64) -> bool {
		self.known.get(&ino).is_some_and(|k| {
			!self.bufs.contains_key(&ino)
				&& !k
					.b3
					.as_deref()
					.is_some_and(|hex| self.cache.lock().unwrap().contains(hex))
		})
	}

	/// Drops the listing's freshness — the nudge a resource ping gives.
	pub fn forget(&mut self) { self.fresh = None; }

	/// Drains the dock now and folds in what settled. The explicit verb a
	/// one-shot consumer uses; never a syscall's.
	pub fn drain(&mut self) -> usize {
		if let Some(courier) = &self.courier {
			courier.drain_dock(DRAIN_PATIENCE);
		}
		self.settle()
	}

	/// What the drainer settled since the last syscall, folded in: a
	/// landed birth names its record; a refused one leaves the room, and
	/// the counter's truth returns on the next listing.
	fn settle(&mut self) -> usize {
		let (settled, requests) = self.queue.lock().unwrap().take_settled();
		self.calls += requests;
		let n = settled.len();
		for s in settled {
			match s {
				Settled::Landed { op, id } => {
					let Some(ino) = self.queued_ino.remove(&op) else {
						continue;
					};
					if let Some(k) = self.known.get_mut(&ino) {
						k.id = Some(id.clone());
						self.name_of.insert(id.clone(), k.name.clone());
					}
					self.ino_of.insert(id, ino);
				},
				Settled::Refused { op, why } => {
					log::warn!("dock: a photo didn't land ({why}).");
					self.forget_birth(&op);
				},
				Settled::Unreadable { op } => self.forget_birth(&op),
			}
		}
		n
	}

	/// A birth that will never land: its row goes, and the next listing is
	/// the truth.
	fn forget_birth(&mut self, op: &str) {
		let Some(ino) = self.queued_ino.remove(op) else {
			return;
		};
		if let Some(k) = self.known.remove(&ino) {
			self.by_name.remove(&k.name);
			self.rows.retain(|(_, i)| *i != ino);
		}
		self.bufs.remove(&ino);
		self.opened.remove(&ino);
	}

	// ── the projection ─────────────────────────────────────────────────

	fn alloc_ino(&mut self) -> u64 {
		let ino = MEDIA_BIT | self.next_ino;
		self.next_ino += 1;
		ino
	}

	fn ino_for_id(&mut self, id: &str) -> u64 {
		if let Some(ino) = self.ino_of.get(id) {
			return *ino;
		}
		let ino = self.alloc_ino();
		self.ino_of.insert(id.into(), ino);
		ino
	}

	fn meta_of(&self, ino: u64) -> Option<Meta> {
		if ino == MEDIA_ROOT_INO {
			return Some(Meta {
				ino,
				is_dir: true,
				size: 0,
				mtime_ns: 0,
			});
		}
		self.known.get(&ino).map(|k| Meta {
			ino,
			is_dir: false,
			size: self
				.bufs
				.get(&ino)
				.map(|b| b.len() as u64)
				.unwrap_or(k.size),
			mtime_ns: k.mtime_ns,
		})
	}

	/// The counter's answer, folded in. Names are settled here and
	/// remembered: a record that already wears a name here keeps it.
	fn learn(&mut self, records: Vec<Record>) {
		// The names already spoken for: this device's incumbents, and the
		// births still on their way (their row is real, their id isn't yet)
		let live: HashSet<String> = records.iter().map(|r| r.id.clone()).collect();
		self.name_of.retain(|id, _| live.contains(id));
		let mut taken: HashSet<String> = self.name_of.values().cloned().collect();
		let unborn: Vec<u64> = self
			.known
			.iter()
			.filter(|(_, k)| k.id.is_none())
			.map(|(ino, _)| *ino)
			.collect();
		for ino in &unborn {
			if let Some(k) = self.known.get(ino) {
				taken.insert(k.name.clone());
			}
		}
		let mut rows = Vec::with_capacity(records.len() + unborn.len());
		for r in &records {
			let ino = self.ino_for_id(&r.id);
			let name = match self.name_of.get(&r.id) {
				Some(name) => name.clone(),
				None => {
					let want = file_name(&r.name, &r.id);
					let name = if taken.contains(&want) {
						with_id(&want, &r.id)
					} else {
						want
					};
					taken.insert(name.clone());
					self.name_of.insert(r.id.clone(), name.clone());
					name
				},
			};
			self.known.insert(ino, Known {
				id: Some(r.id.clone()),
				name: name.clone(),
				size: r.meta.size,
				mtime_ns: r.mtime_ns(),
				b3: r.meta.b3.clone(),
				mime: r.meta.mime.clone(),
			});
			rows.push((name, ino));
		}
		// A record the counter no longer lists is gone from the room; the
		// inode stays reserved for the session, so an open fd never lands
		// on somebody else's photo
		let gone: Vec<u64> = self
			.known
			.iter()
			.filter(|(ino, k)| {
				k.id.as_deref().is_some_and(|id| !live.contains(id))
					&& !self.bufs.contains_key(ino)
			})
			.map(|(ino, _)| *ino)
			.collect();
		for ino in gone {
			self.known.remove(&ino);
			self.opened.remove(&ino);
		}
		for ino in unborn {
			if let Some(k) = self.known.get(&ino) {
				rows.push((k.name.clone(), ino));
			}
		}
		self.by_name = rows.iter().map(|(n, i)| (n.clone(), *i)).collect();
		self.rows = rows;
		self.fresh = Some(Instant::now());
	}

	/// The room's listing: fresh, or held and refreshed behind the answer,
	/// or — never held — asked for now, bounded.
	fn listing(&mut self) -> Result<(), i32> {
		if self.fresh.is_some_and(|at| at.elapsed() < FRESH) {
			return Ok(());
		}
		let cold = self.fresh.is_none();
		match self.wire.records(cold) {
			Ask::Answered(records) => {
				self.calls += 1;
				self.learn(records);
				Ok(())
			},
			// Still on its way. Cold, that's `EAGAIN` — the fetch keeps
			// going and the next `ls` finds it; held, what's here answers
			Ask::Wait if cold => Err(libc::EAGAIN),
			Ask::Wait => Ok(()),
			Ask::Failed(why) => {
				self.calls += 1;
				if cold {
					return Err(eio(why));
				}
				log::debug!("dock: a refresh didn't land ({why}); serving what's here.");
				Ok(())
			},
		}
	}

	// ── the read syscalls ──────────────────────────────────────────────

	/// `getattr` — answers what's known, never waits. A crawler's `stat`
	/// gets the real `st_size` and moves no bytes, which is the whole
	/// point of a placeholder.
	pub fn attr(&mut self, ino: u64) -> Result<Meta, i32> {
		self.settle();
		self.meta_of(ino).ok_or(libc::ENOENT)
	}

	/// `lookup`. A held listing answers (yes or no) without the wire.
	pub fn lookup(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		self.settle();
		if parent != MEDIA_ROOT_INO {
			return Err(libc::ENOTDIR);
		}
		self.listing()?;
		let ino = self.by_name.get(name).copied().ok_or(libc::ENOENT)?;
		self.meta_of(ino).ok_or(libc::ENOENT)
	}

	/// `readdir`, whole — the kernel pages through it by offset. Flat: the
	/// room's root is the only directory there is.
	pub fn readdir(&mut self, ino: u64) -> Result<Vec<Entry>, i32> {
		self.settle();
		if ino != MEDIA_ROOT_INO {
			return Err(libc::ENOTDIR);
		}
		self.listing()?;
		Ok(
			self
				.rows
				.iter()
				.map(|(name, ino)| Entry {
					name: name.clone(),
					ino: *ino,
					is_dir: false,
				})
				.collect(),
		)
	}

	/// `mkdir` — `EPERM`, always. The counter refuses folders and so does
	/// the dock: hierarchy over matter is chunk's job (an album is a note
	/// that embeds media ids, rendered as a gallery).
	pub fn mkdir(&mut self, _parent: u64, _name: &str) -> Result<Meta, i32> {
		Err(libc::EPERM)
	}

	/// `open`. A read faults the payload in through the shared cache —
	/// bounded, `EAGAIN` while the bytes are still coming, and the next
	/// open finds them; a hit costs nothing. A write is only ever a birth
	/// in progress: writing over a record the node already holds is not
	/// something the counter sells.
	pub fn open(&mut self, ino: u64, write: bool, _trunc: bool) -> Result<(), i32> {
		self.settle();
		if ino == MEDIA_ROOT_INO {
			return Err(libc::EISDIR);
		}
		let k = self.known.get(&ino).ok_or(libc::ENOENT)?;
		if write {
			if self.bufs.contains_key(&ino) {
				return Ok(());
			}
			log::warn!(
				"dock: {} is already on your node — the counter sells no rewrite, only a \
				 new photo.",
				k.name
			);
			return Err(libc::EPERM);
		}
		if self.bufs.contains_key(&ino) {
			return Ok(());
		}
		// A record whose bytes predate the blob store has a size and no
		// payload to give
		let hex = k.b3.clone().ok_or(libc::ENODATA)?;
		if let Some(path) = self.cache.lock().unwrap().get(&hex) {
			self.opened.insert(ino, path);
			return Ok(());
		}
		let bytes = match self.wire.blob(&hex) {
			Ask::Answered(Some(bytes)) => {
				self.calls += 1;
				bytes
			},
			Ask::Answered(None) => {
				self.calls += 1;
				return Err(libc::ENODATA);
			},
			Ask::Wait => return Err(libc::EAGAIN),
			Ask::Failed(why) => {
				self.calls += 1;
				return Err(eio(why));
			},
		};
		let path = land(&self.cache, &hex, &bytes)?;
		self.opened.insert(ino, path);
		Ok(())
	}

	/// `read`: offset + size out of the open buffer, or out of the payload
	/// `open()` faulted in. **Never a fetch of its own** — a read on a
	/// placeholder nobody opened is `EBADF`, because the want list comes
	/// from a human gesture and not from a crawler. A cache that moved
	/// under an open file is refaulted once: that gesture already happened.
	pub fn read(&mut self, ino: u64, offset: u64, size: u32) -> Result<Vec<u8>, i32> {
		if let Some(buf) = self.bufs.get(&ino) {
			let start = (offset as usize).min(buf.len());
			let end = start.saturating_add(size as usize).min(buf.len());
			return Ok(buf[start..end].to_vec());
		}
		if !self.opened.contains_key(&ino) {
			return Err(libc::EBADF);
		}
		for retry in [false, true] {
			let path = self.opened.get(&ino).ok_or(libc::EIO)?;
			match read_at(path, offset, size) {
				Ok(bytes) => return Ok(bytes),
				Err(_) if !retry => {
					// The cache moved under us — drop the stale path and
					// fault back in, once
					self.opened.remove(&ino);
					self.open(ino, false, false)?;
				},
				Err(_) => return Err(libc::EIO),
			}
		}
		Err(libc::EIO)
	}

	// ── the write syscalls: births, and nothing else ───────────────────

	/// A name the room can hold: nothing empty, no separators, no
	/// dots-only.
	fn check_name(name: &str) -> Result<(), i32> {
		if name.is_empty()
			|| name == "."
			|| name == ".."
			|| name.contains(['/', '\0'])
			|| name.len() > NAME_MAX
		{
			return Err(libc::EINVAL);
		}
		Ok(())
	}

	/// `create` — the start of a birth: an empty file and an open write
	/// buffer. Over a name the counter already holds it is `EPERM`: a
	/// record's bytes never change, so the dock has nothing to offer but a
	/// new photo under a new name.
	pub fn create(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		self.settle();
		if parent != MEDIA_ROOT_INO {
			return Err(libc::ENOTDIR);
		}
		Self::check_name(name)?;
		// Best effort: a cold counter still takes a drop (offline births
		// are the point of the spool)
		self.listing().ok();
		if let Some(ino) = self.by_name.get(name).copied() {
			if self.bufs.contains_key(&ino) {
				return Err(libc::EEXIST);
			}
			log::warn!(
				"dock: {name} is already on your node — drop it under another name, or \
				 change it in the gallery."
			);
			return Err(libc::EPERM);
		}
		let ino = self.alloc_ino();
		self.known.insert(ino, Known {
			id: None,
			name: name.into(),
			size: 0,
			mtime_ns: now_ns(),
			b3: None,
			mime: String::new(),
		});
		self.by_name.insert(name.into(), ino);
		self.rows.push((name.into(), ino));
		self.bufs.insert(ino, Vec::new());
		self.meta_of(ino).ok_or(libc::EIO)
	}

	/// A buffer may grow to `end` bytes — bounded twice: one file never
	/// past the hold (`EFBIG`), and the open buffers together never past
	/// it either (`ENOSPC`). Checked before a byte is allocated.
	fn room_for(&self, ino: u64, end: u64) -> Result<usize, i32> {
		if end > self.hold {
			return Err(libc::EFBIG);
		}
		let others: u64 = self
			.bufs
			.iter()
			.filter(|(k, _)| **k != ino)
			.map(|(_, b)| b.len() as u64)
			.sum();
		if others.saturating_add(end) > self.hold {
			return Err(libc::ENOSPC);
		}
		Ok(end as usize)
	}

	/// `truncate` (setattr's size) — belongs to an open write buffer;
	/// resizing a record's bytes in place isn't a thing the counter sells.
	pub fn truncate(&mut self, ino: u64, size: u64) -> Result<(), i32> {
		if !self.bufs.contains_key(&ino) {
			return Err(libc::EPERM);
		}
		let size = self.room_for(ino, size)?;
		if let Some(buf) = self.bufs.get_mut(&ino) {
			buf.resize(size, 0);
		}
		Ok(())
	}

	/// `write` — into the open buffer; the wire sees nothing until the
	/// last close.
	pub fn write(&mut self, ino: u64, offset: u64, data: &[u8]) -> Result<u32, i32> {
		if !self.bufs.contains_key(&ino) {
			return Err(libc::EPERM);
		}
		let end = offset.checked_add(data.len() as u64).ok_or(libc::EFBIG)?;
		let end = self.room_for(ino, end)?;
		let buf = self.bufs.get_mut(&ino).ok_or(libc::EPERM)?;
		if buf.len() < end {
			buf.resize(end, 0);
		}
		buf[offset as usize..end].copy_from_slice(data);
		Ok(data.len() as u32)
	}

	/// `release` — the last close, and the commit: a closed write buffer
	/// spools its bytes and journals the line naming them, and the syscall
	/// answers there. The drainer takes it from there; reads just drop
	/// their handle, and the bytes stay cached.
	pub fn release(&mut self, ino: u64) -> Result<(), i32> {
		self.settle();
		self.opened.remove(&ino);
		let Some(buf) = self.bufs.remove(&ino) else {
			return Ok(());
		};
		let (name, mime) = {
			let k = self.known.get(&ino).ok_or(libc::EIO)?;
			(k.name.clone(), k.mime.clone())
		};
		let hex = blake3::hash(&buf).to_hex().to_string();
		let size = buf.len() as u64;
		let pushed = self
			.queue
			.lock()
			.unwrap()
			.push(&buf, &name, &mime, &hex)
			.map_err(|err| wont_land("save the photo", err));
		let op_id = match pushed {
			Ok(op_id) => op_id,
			Err(errno) => {
				// A line that won't land leaves no half-born row behind
				self.known.remove(&ino);
				self.by_name.remove(&name);
				self.rows.retain(|(_, i)| *i != ino);
				return Err(errno);
			},
		};
		self.queued_ino.insert(op_id, ino);
		if let Some(k) = self.known.get_mut(&ino) {
			k.size = size;
			k.mtime_ns = now_ns();
			k.b3 = Some(hex.clone());
		}
		// The bytes are ours already — a re-open reads locally, best effort
		self.cache.lock().unwrap().put(&hex, &buf).ok();
		if let Some(courier) = &self.courier {
			courier.nudge_dock();
		}
		Ok(())
	}

	/// `unlink` — `EPERM`. Taking a photo off the counter is the gallery's
	/// own gesture (and its trash); the dock only ever adds. Named here so
	/// nobody files the refusal as a bug.
	pub fn unlink(&mut self, _parent: u64, _name: &str) -> Result<(), i32> {
		Err(libc::EPERM)
	}
}

/// Lands bytes in the shared cache, as errno. The quota being spent is
/// `ENOSPC` — the error every program already handles — and what somebody
/// pinned is never what goes to make room.
fn land(cache: &Arc<Mutex<BlobCache>>, hex: &str, bytes: &[u8]) -> Result<PathBuf, i32> {
	cache
		.lock()
		.unwrap()
		.put(hex, bytes)
		.map_err(|err| match err {
			CacheError::Full => libc::ENOSPC,
			CacheError::Lied | CacheError::Io(_) => {
				log::warn!("dock: couldn't land {hex}: {err}");
				libc::EIO
			},
		})
}

fn read_at(path: &Path, offset: u64, size: u32) -> std::io::Result<Vec<u8>> {
	let mut file = std::fs::File::open(path)?;
	file.seek(std::io::SeekFrom::Start(offset))?;
	let mut out = Vec::with_capacity(size as usize);
	file.take(size as u64).read_to_end(&mut out)?;
	Ok(out)
}

fn now_ns() -> u64 {
	std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.map(|d| d.as_nanos() as u64)
		.unwrap_or(0)
}

/// A wire that didn't answer is an IO error the caller retries by asking
/// again — the mount stays honest instead of hanging.
fn eio(err: String) -> i32 {
	log::warn!("dock: {err}");
	libc::EIO
}

/// A line (or the bytes it names) that won't land on disk, as errno —
/// the tree room's taxonomy: the journal's own quota and a full disk are
/// both "no room".
fn wont_land(what: &str, err: std::io::Error) -> i32 {
	log::warn!("dock: couldn't {what}: {err}");
	match err.kind() {
		std::io::ErrorKind::StorageFull | std::io::ErrorKind::Other => libc::ENOSPC,
		_ => libc::EIO,
	}
}

/// A record's name as a filename: the leaf, no control characters, never
/// a path and never a dot-name, capped at [`NAME_MAX`] bytes. A record
/// nobody named degrades to its id — the chunk room's rule for an empty
/// ref, and `.by-id/`'s spelling.
fn file_name(name: &str, id: &str) -> String {
	let leaf = name.rsplit(['/', '\\']).next().unwrap_or("");
	let cleaned: String = leaf.trim().chars().filter(|c| !c.is_control()).collect();
	let cleaned = truncate_bytes(cleaned.trim(), NAME_MAX);
	if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
		return id.to_string();
	}
	cleaned.to_string()
}

/// `lake_babab_dabab.jpg` — the clash suffix, before the extension so the
/// name still says what kind of file it is. The arriving record wears it;
/// the incumbent keeps the clean name.
fn with_id(name: &str, id: &str) -> String {
	if name == id {
		return name.to_string();
	}
	let full = match name.rsplit_once('.') {
		Some((stem, ext)) if !stem.is_empty() => format!("{stem}_{id}.{ext}"),
		_ => format!("{name}_{id}"),
	};
	// A suffixed name must still fit — trim the stem, never the id
	if full.len() <= NAME_MAX {
		return full;
	}
	match name.rsplit_once('.') {
		Some((stem, ext)) if !stem.is_empty() => {
			let room = NAME_MAX.saturating_sub(id.len() + ext.len() + 2);
			format!("{}_{id}.{ext}", truncate_bytes(stem, room))
		},
		_ => format!(
			"{}_{id}",
			truncate_bytes(name, NAME_MAX.saturating_sub(id.len() + 1))
		),
	}
}

/// The longest prefix of `s` that fits in `max` bytes without cutting a
/// character in half.
fn truncate_bytes(s: &str, max: usize) -> &str {
	if s.len() <= max {
		return s;
	}
	let mut end = max;
	while end > 0 && !s.is_char_boundary(end) {
		end -= 1;
	}
	&s[..end]
}

#[cfg(test)]
mod tests {
	use std::sync::atomic::{AtomicU64, Ordering};

	use common::test_env::TmpDir;

	use super::*;
	use crate::door::Door;

	const LAKE: &[u8] = b"the lake, at noon";
	const CABIN: &[u8] = b"the cabin";

	fn hex_of(bytes: &[u8]) -> String { blake3::hash(bytes).to_hex().to_string() }

	/// A counter that answers a fixed set of records, counts blob asks,
	/// and can be told to stall (the wire still on its way) or to fail.
	struct FakeCounter {
		records: Vec<Record>,
		blobs: HashMap<String, Vec<u8>>,
		/// How many blob asks are still on their way before one answers
		stalls: u64,
		/// …and the same for the listing
		list_stalls: u64,
		asks: Arc<AtomicU64>,
	}

	fn record(id: &str, name: &str, bytes: &[u8], created: u64) -> Record {
		Record {
			id: id.into(),
			name: name.into(),
			meta: client::counter::Meta {
				size: bytes.len() as u64,
				mime: "image/jpeg".into(),
				b3: Some(hex_of(bytes)),
			},
			created,
			taken: None,
		}
	}

	impl Counter for FakeCounter {
		fn records(&mut self, _wait: bool) -> Ask<Vec<Record>> {
			if self.list_stalls > 0 {
				self.list_stalls -= 1;
				return Ask::Wait;
			}
			Ask::Answered(self.records.clone())
		}

		fn blob(&mut self, hex: &str) -> Ask<Option<Vec<u8>>> {
			if self.stalls > 0 {
				self.stalls -= 1;
				return Ask::Wait;
			}
			self.asks.fetch_add(1, Ordering::Relaxed);
			Ask::Answered(self.blobs.get(hex).cloned())
		}
	}

	struct Room {
		room: MediaRoom,
		asks: Arc<AtomicU64>,
		_dir: TmpDir,
	}

	impl std::ops::Deref for Room {
		type Target = MediaRoom;

		fn deref(&self) -> &MediaRoom { &self.room }
	}
	impl std::ops::DerefMut for Room {
		fn deref_mut(&mut self) -> &mut MediaRoom { &mut self.room }
	}

	#[allow(clippy::too_many_arguments)]
	fn room_with(
		test: &str,
		records: Vec<Record>,
		blobs: &[&[u8]],
		stalls: u64,
		list_stalls: u64,
		quota: u64,
		courier: Option<Courier>,
	) -> Room {
		let dir = TmpDir::new("dacru_dock", test);
		let cache = Arc::new(Mutex::new(
			BlobCache::open(dir.join("blobs"), quota).expect("a blob cache dir"),
		));
		let asks = Arc::new(AtomicU64::new(0));
		let wire = FakeCounter {
			records,
			blobs: blobs.iter().map(|b| (hex_of(b), b.to_vec())).collect(),
			stalls,
			list_stalls,
			asks: asks.clone(),
		};
		let room =
			MediaRoom::with_wire(Box::new(wire), courier, cache, dir.path(), None).unwrap();
		Room {
			room,
			asks,
			_dir: dir,
		}
	}

	fn two_records() -> Vec<Record> {
		vec![
			record("babab_dabab", "lake.jpg", LAKE, 1_700_000_000),
			record("kolab_domur", "cabin.png", CABIN, 1_600_000_000),
		]
	}

	/// The room lists what's on the counter, flat, with the names, sizes
	/// and dates the records carry — and `mkdir` is `EPERM`, because the
	/// counter refuses folders and so does the dock.
	#[test]
	fn the_counter_lists_flat_and_mkdir_is_refused() {
		let mut r = room_with("flat", two_records(), &[], 0, 0, 1 << 20, None);
		let rows = r.readdir(MEDIA_ROOT_INO).expect("a cold listing fetches");
		assert_eq!(rows.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), [
			"lake.jpg",
			"cabin.png"
		]);
		assert!(rows.iter().all(|e| !e.is_dir && in_room(e.ino)));
		let lake = r.lookup(MEDIA_ROOT_INO, "lake.jpg").unwrap();
		assert_eq!(lake.size, LAKE.len() as u64);
		assert_eq!(lake.mtime_ns, 1_700_000_000_000_000_000);
		assert!(!lake.is_dir);
		assert_eq!(r.id_of(lake.ino).as_deref(), Some("babab_dabab"));
		// Flat means flat, in both directions
		assert_eq!(r.mkdir(MEDIA_ROOT_INO, "2019"), Err(libc::EPERM));
		assert_eq!(r.readdir(lake.ino), Err(libc::ENOTDIR));
		assert_eq!(r.lookup(lake.ino, "anything"), Err(libc::ENOTDIR));
		assert_eq!(r.lookup(MEDIA_ROOT_INO, "nope"), Err(libc::ENOENT));
	}

	/// A crawler earns metadata only: the whole room stats with correct
	/// sizes and not one byte moves, and a `read` of a placeholder nobody
	/// opened is refused rather than quietly fetching a gigabyte.
	#[test]
	fn a_crawler_stats_the_room_and_moves_nothing() {
		let mut r = room_with("crawl", two_records(), &[LAKE, CABIN], 0, 0, 1 << 20, None);
		let rows = r.readdir(MEDIA_ROOT_INO).unwrap();
		for row in &rows {
			let meta = r.attr(row.ino).expect("every row stats");
			assert!(meta.size > 0, "the placeholder carries the real size");
			assert!(r.is_placeholder(row.ino));
		}
		assert_eq!(r.cached_bytes(), 0, "a listing moves no bytes");
		let lake = r.lookup(MEDIA_ROOT_INO, "lake.jpg").unwrap();
		assert_eq!(
			r.read(lake.ino, 0, 64),
			Err(libc::EBADF),
			"a read is not a want list"
		);
		assert_eq!(r.cached_bytes(), 0, "…and it faulted nothing in");
		assert_eq!(r.asks.load(Ordering::Relaxed), 0);
	}

	/// `open()` is the gesture that moves bytes; the second one is local.
	#[test]
	fn open_faults_in_once_and_the_cache_answers_after() {
		let mut r = room_with("open", two_records(), &[LAKE, CABIN], 0, 0, 1 << 20, None);
		let lake = r.lookup(MEDIA_ROOT_INO, "lake.jpg").unwrap();
		r.open(lake.ino, false, false).unwrap();
		assert_eq!(r.read(lake.ino, 0, 64).unwrap(), LAKE);
		assert_eq!(r.read(lake.ino, 4, 4).unwrap(), &LAKE[4..8]);
		assert!(!r.is_placeholder(lake.ino), "the bytes are here now");
		assert_eq!(r.cached_bytes(), LAKE.len() as u64);
		r.release(lake.ino).unwrap();
		// A second open is a cache hit — the wire stays quiet
		r.open(lake.ino, false, false).unwrap();
		assert_eq!(r.asks.load(Ordering::Relaxed), 1);
	}

	/// DACRU-2: a fetch that outruns the room's patience answers `EAGAIN`,
	/// the fetch keeps going, and the next `open` finds it landed. Never a
	/// frozen mount.
	#[test]
	fn a_slow_fetch_is_eagain_and_the_next_open_finds_it() {
		let mut r = room_with("slow", two_records(), &[LAKE], 1, 0, 1 << 20, None);
		let lake = r.lookup(MEDIA_ROOT_INO, "lake.jpg").unwrap();
		assert_eq!(r.open(lake.ino, false, false), Err(libc::EAGAIN));
		assert!(r.is_placeholder(lake.ino), "still on its way");
		assert_eq!(r.cached_bytes(), 0);
		// The fetch survived the give-up: the next ask picks it up
		r.open(lake.ino, false, false).expect("it landed");
		assert_eq!(r.read(lake.ino, 0, 64).unwrap(), LAKE);
	}

	/// Quota pressure is `ENOSPC`, and what somebody pinned is never what
	/// goes to make room — the promise `dacru pin` makes.
	#[test]
	fn a_full_cache_refuses_visibly_and_the_pin_holds() {
		// Room for the lake alone
		let mut r = room_with(
			"full",
			two_records(),
			&[LAKE, CABIN],
			0,
			0,
			LAKE.len() as u64,
			None,
		);
		let lake = r.lookup(MEDIA_ROOT_INO, "lake.jpg").unwrap();
		let cabin = r.lookup(MEDIA_ROOT_INO, "cabin.png").unwrap();
		r.open(lake.ino, false, false).unwrap();
		assert!(r.cache.lock().unwrap().pin(&hex_of(LAKE)), "pinned");
		// Nothing evictable is left: the quota refuses, visibly
		assert_eq!(r.open(cabin.ino, false, false), Err(libc::ENOSPC));
		assert!(!r.is_placeholder(lake.ino), "the pin held");
		// Let it go and the same open goes through
		assert!(r.cache.lock().unwrap().unpin(&hex_of(LAKE)));
		r.open(cabin.ino, false, false).unwrap();
		assert!(r.is_placeholder(lake.ino), "the unpinned one made the room");
	}

	/// A pin is a promise the cache keeps across a restart — a room that
	/// comes back up still knows what it promised.
	#[test]
	fn a_pin_outlives_the_room() {
		let dir = TmpDir::new("dacru_dock", "pin_restart");
		let quota = LAKE.len() as u64;
		{
			let cache = Arc::new(Mutex::new(
				BlobCache::open(dir.join("blobs"), quota).unwrap(),
			));
			let wire = FakeCounter {
				records: two_records(),
				blobs: [(hex_of(LAKE), LAKE.to_vec())].into_iter().collect(),
				stalls: 0,
				list_stalls: 0,
				asks: Arc::new(AtomicU64::new(0)),
			};
			let mut room =
				MediaRoom::with_wire(Box::new(wire), None, cache, dir.path(), None).unwrap();
			let lake = room.lookup(MEDIA_ROOT_INO, "lake.jpg").unwrap();
			room.open(lake.ino, false, false).unwrap();
			assert!(room.cache.lock().unwrap().pin(&hex_of(LAKE)));
		}
		// A new mount, the same cache dir
		let cache = Arc::new(Mutex::new(
			BlobCache::open(dir.join("blobs"), quota).unwrap(),
		));
		let wire = FakeCounter {
			records: two_records(),
			blobs: [(hex_of(CABIN), CABIN.to_vec())].into_iter().collect(),
			stalls: 0,
			list_stalls: 0,
			asks: Arc::new(AtomicU64::new(0)),
		};
		let mut room =
			MediaRoom::with_wire(Box::new(wire), None, cache, dir.path(), None).unwrap();
		let lake = room.lookup(MEDIA_ROOT_INO, "lake.jpg").unwrap();
		assert!(
			!room.is_placeholder(lake.ino),
			"the bytes came back with it"
		);
		let cabin = room.lookup(MEDIA_ROOT_INO, "cabin.png").unwrap();
		assert_eq!(
			room.open(cabin.ino, false, false),
			Err(libc::ENOSPC),
			"and the pin still refuses to make room"
		);
	}

	/// Two photos with one name: the incumbent keeps it, the arriving one
	/// wears its id — the chunk room's clash rule, per device.
	#[test]
	fn two_photos_with_one_name_never_collide() {
		let records = vec![
			record("babab_dabab", "IMG_1234.jpg", LAKE, 3),
			record("kolab_domur", "IMG_1234.jpg", CABIN, 2),
			// …and one nobody named at all
			record("lusab_babad", "", b"x", 1),
		];
		let mut r = room_with("clash", records, &[], 0, 0, 1 << 20, None);
		let rows = r.readdir(MEDIA_ROOT_INO).unwrap();
		assert_eq!(rows.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), [
			"IMG_1234.jpg",
			"IMG_1234_kolab_domur.jpg",
			"lusab_babad"
		]);
		// The incumbent keeps resolving to the same photo across a refresh
		let first = r.lookup(MEDIA_ROOT_INO, "IMG_1234.jpg").unwrap().ino;
		r.forget();
		assert_eq!(r.lookup(MEDIA_ROOT_INO, "IMG_1234.jpg").unwrap().ino, first);
		assert_eq!(r.id_of(first).as_deref(), Some("babab_dabab"));
	}

	/// D9: the room never dials on the dispatch thread. A listing it has
	/// never held answers `EAGAIN` while the counter is still on its way —
	/// never a frozen mount — and one it holds answers at once past its
	/// freshness, refreshing behind the answer.
	#[test]
	fn a_cold_listing_is_eagain_and_a_held_one_answers_at_once() {
		let mut r = room_with("d9", two_records(), &[], 0, 1, 1 << 20, None);
		assert_eq!(r.readdir(MEDIA_ROOT_INO), Err(libc::EAGAIN), "not yet");
		assert_eq!(r.wire_calls(), 0, "a wait isn't an answer");
		assert_eq!(r.readdir(MEDIA_ROOT_INO).unwrap().len(), 2, "it landed");
		// Stale: served from what's here, the refresh behind it. The fake
		// stalls again, and the held listing stands
		r.room.wire = Box::new(FakeCounter {
			records: vec![],
			blobs: HashMap::new(),
			stalls: 0,
			list_stalls: 1,
			asks: Arc::new(AtomicU64::new(0)),
		});
		r.room.fresh = Some(Instant::now() - FRESH * 2);
		let t0 = Instant::now();
		assert_eq!(
			r.readdir(MEDIA_ROOT_INO).unwrap().len(),
			2,
			"held: served stale"
		);
		assert!(t0.elapsed() < Duration::from_secs(1), "and never a wait");
		// …and once the refresh lands, the counter's truth is the room's
		assert!(r.readdir(MEDIA_ROOT_INO).unwrap().is_empty());
		// A ping says "don't trust what you hold": the next ask waits
		r.room.wire = Box::new(FakeCounter {
			records: two_records(),
			blobs: HashMap::new(),
			stalls: 0,
			list_stalls: 1,
			asks: Arc::new(AtomicU64::new(0)),
		});
		r.forget();
		assert_eq!(r.readdir(MEDIA_ROOT_INO), Err(libc::EAGAIN));
	}

	/// A dropped file is a birth: the bytes ride the spool, one fsync'd
	/// line names them, and the syscall answers there — the ack is the
	/// journal. Writing *over* a record the node already holds is refused.
	#[test]
	fn a_drop_is_a_birth_and_a_rewrite_is_refused() {
		let mut r = room_with("birth", two_records(), &[], 0, 0, 1 << 20, None);
		r.readdir(MEDIA_ROOT_INO).unwrap();
		let meta = r.create(MEDIA_ROOT_INO, "new.png").expect("a birth starts");
		assert_eq!(r.write(meta.ino, 0, b"fresh bytes").unwrap(), 11);
		assert_eq!(r.pending_count(), 0, "nothing is promised until the close");
		r.release(meta.ino).expect("the last close commits");

		let queue = r.queue.lock().unwrap();
		let births = queue.births();
		assert_eq!(births.len(), 1);
		assert_eq!(births[0].name, "new.png");
		assert_eq!(births[0].size, 11);
		assert_eq!(births[0].blake3, hex_of(b"fresh bytes"));
		assert_eq!(queue.spooled(), 1, "the bytes are on disk, not in the line");
		assert_eq!(queue.pending_count(), 1);
		drop(queue);
		// It shows in the room at once, before the node has seen anything
		assert_eq!(r.lookup(MEDIA_ROOT_INO, "new.png").unwrap().size, 11);
		assert!(!r.is_placeholder(meta.ino), "its bytes are ours already");

		// A record the counter already holds takes no rewrite
		let lake = r.lookup(MEDIA_ROOT_INO, "lake.jpg").unwrap();
		assert_eq!(r.open(lake.ino, true, true), Err(libc::EPERM));
		assert_eq!(r.create(MEDIA_ROOT_INO, "lake.jpg"), Err(libc::EPERM));
		assert_eq!(r.truncate(lake.ino, 0), Err(libc::EPERM));
		assert_eq!(r.write(lake.ino, 0, b"nope"), Err(libc::EPERM));
		// …and the counter's own delete is the gallery's gesture, not ours
		assert_eq!(r.unlink(MEDIA_ROOT_INO, "lake.jpg"), Err(libc::EPERM));
	}

	/// A birth drains into the gallery's own upload door, and the record
	/// the node made comes back as the row's id. The spool is swept once
	/// the line is acked, and never before.
	#[test]
	fn a_birth_drains_and_the_record_names_the_row() {
		let door = Door::open(vec![(
			200,
			r#"{"id":"rusab_gutov","name":"new.png","meta":{"size":11,"type":"image/png"},"created":7}"#,
		)]);
		let courier = Courier::spawn(door.config(), None, Some("t".into()))
			.expect("a courier")
			.with_patience(Duration::from_secs(5));
		let mut r = room_with("drain", vec![], &[], 0, 0, 1 << 20, Some(courier));
		let meta = r.create(MEDIA_ROOT_INO, "new.png").unwrap();
		r.write(meta.ino, 0, b"fresh bytes").unwrap();
		r.release(meta.ino).unwrap();
		assert_eq!(r.id_of(meta.ino), None, "nobody has taken it yet");
		assert!(r.is_pending(meta.ino), "…and the badge says so");

		assert_eq!(r.drain(), 1, "one line settled");
		assert!(
			!r.is_pending(meta.ino),
			"the badge goes when the record lands"
		);
		assert_eq!(
			r.id_of(meta.ino).as_deref(),
			Some("rusab_gutov"),
			"the node's record names the row"
		);
		let queue = r.queue.lock().unwrap();
		assert_eq!(queue.pending_count(), 0);
		assert_eq!(queue.spooled(), 0, "acked: the spool is swept");
		drop(queue);
		assert_eq!(door.asked(), vec!["/media/media"]);
	}

	/// A node that won't take a photo says so once and the line goes,
	/// seen; a node that isn't answering keeps it — offline is a slower
	/// drain, never a lost drop.
	#[test]
	fn a_refusal_is_final_and_a_dead_wire_keeps_the_birth() {
		// Nobody answering: the birth (and its bytes) stay
		let door = Door::open(vec![]);
		let courier = Courier::spawn(door.config(), None, Some("t".into()))
			.expect("a courier")
			.with_patience(Duration::from_secs(5));
		let mut r = room_with("refused", vec![], &[], 0, 0, 1 << 20, Some(courier));
		let meta = r.create(MEDIA_ROOT_INO, "a.png").unwrap();
		r.write(meta.ino, 0, b"hi").unwrap();
		r.release(meta.ino).unwrap();
		assert_eq!(r.drain(), 0, "nothing settled");
		{
			let queue = r.queue.lock().unwrap();
			assert_eq!(queue.pending_count(), 1, "the queue waits");
			assert_eq!(queue.spooled(), 1, "…and so do its bytes");
		}
		assert!(
			r.lookup(MEDIA_ROOT_INO, "a.png").is_ok(),
			"and it's still a file here"
		);

		// A final no: the line leaves the queue seen, and the row with it
		let door = Door::forever(413, "Body > 100 MB");
		let courier = Courier::spawn(door.config(), None, Some("t".into()))
			.expect("a courier")
			.with_patience(Duration::from_secs(5));
		let mut r = room_with("refused2", vec![], &[], 0, 0, 1 << 20, Some(courier));
		let meta = r.create(MEDIA_ROOT_INO, "big.png").unwrap();
		r.write(meta.ino, 0, b"hi").unwrap();
		r.release(meta.ino).unwrap();
		assert_eq!(r.drain(), 1);
		assert_eq!(r.queue.lock().unwrap().pending_count(), 0);
		assert_eq!(
			r.lookup(MEDIA_ROOT_INO, "big.png"),
			Err(libc::ENOENT),
			"the room stops claiming what the node refused"
		);
	}

	/// The bound that makes `truncate -s 1T` an errno (DACRU-4).
	#[test]
	fn a_wild_size_is_an_errno_not_an_allocation() {
		let mut r = room_with("hold", vec![], &[], 0, 0, 1 << 20, None);
		r.room.hold = 64;
		let meta = r.create(MEDIA_ROOT_INO, "big.bin").unwrap();
		assert_eq!(r.truncate(meta.ino, 1 << 40), Err(libc::EFBIG));
		assert_eq!(r.write(meta.ino, u64::MAX - 1, b"xx"), Err(libc::EFBIG));
		r.truncate(meta.ino, 64).unwrap();
		let other = r.create(MEDIA_ROOT_INO, "other.bin").unwrap();
		assert_eq!(
			r.write(other.ino, 0, b"one more byte won't fit"),
			Err(libc::ENOSPC)
		);
	}

	/// The names the room spells: never a path, never a dot-name, capped,
	/// and an unnamed record wears its id.
	#[test]
	fn a_filename_is_a_leaf_and_nothing_else() {
		assert_eq!(file_name("lake.jpg", "babab_dabab"), "lake.jpg");
		assert_eq!(file_name("../../etc/passwd", "babab_dabab"), "passwd");
		assert_eq!(file_name("a\\b\\c.txt", "babab_dabab"), "c.txt");
		assert_eq!(file_name("  ", "babab_dabab"), "babab_dabab");
		assert_eq!(file_name(".", "babab_dabab"), "babab_dabab");
		assert_eq!(file_name("a\tb.jpg", "babab_dabab"), "ab.jpg");
		assert_eq!(file_name(&"a".repeat(300), "babab_dabab").len(), NAME_MAX);
		// The clash suffix goes before the extension, and still fits
		assert_eq!(with_id("lake.jpg", "babab_dabab"), "lake_babab_dabab.jpg");
		assert_eq!(with_id("README", "babab_dabab"), "README_babab_dabab");
		assert_eq!(with_id("babab_dabab", "babab_dabab"), "babab_dabab");
		let long = with_id(&format!("{}.jpg", "a".repeat(NAME_MAX - 4)), "babab_dabab");
		assert!(long.len() <= NAME_MAX && long.ends_with("_babab_dabab.jpg"));
	}
}
