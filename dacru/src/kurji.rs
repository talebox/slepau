//! The `kurji/` room — the loading dock (docs/dacru.md §The media room).
//! *The counter, as files.* Named `kurji/` at the mount since
//! docs/kurji.md seam 4, and spelled that way all the way down since seam
//! 5; the module and every doc comment below still say "the dock" for the
//! same reason `chunks/` is still `World` underneath.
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
pub const KURJI_BIT: u64 = 1 << 59;
/// The `kurji/` dir itself, at the mount root — the facet rooms
/// (`by-date/`, `by-kind/`) render as its subdirectories now
/// (docs/kurji.md seam 4: they're views, and views live under `kurji/`).
pub const KURJI_ROOT_INO: u64 = KURJI_BIT | 1;
/// Its name there — and, since docs/kurji.md seam 5, the slepau's name
/// too. The mount's door never moved.
pub const KURJI_NAME: &str = "kurji";

/// How long a listing keeps answering before the counter is asked again
/// — the hosts room's TTL, and the bound within which a photo somebody
/// else just added shows up here.
const FRESH: Duration = Duration::from_secs(10);

/// How long the explicit [`KurjiRoom::drain`] waits for a pass to end — a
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

/// Is this inode the kurji room's to answer?
pub fn in_room(ino: u64) -> bool {
	ino & KURJI_BIT != 0 && ino & (HOSTS_BIT | TREE_BIT | FACET_BIT) == 0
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
	/// The asker's own views, whole — small enough for one ask
	/// (docs/kurji.md seam 4, second half).
	fn views(&mut self, wait: bool) -> Ask<Vec<wire::ViewMeta>>;
	/// One view's own members, paged to the end. `complete: false` in the
	/// answer is the honesty line: a meaning filter needed lanli and
	/// couldn't get it — never a plausible subset rendered silently.
	fn view_records(&mut self, id: &str, wait: bool) -> Ask<wire::Listing>;
}

/// The real counter: kurji's own paged view and its blob door, through
/// the courier.
pub struct NodeCounter {
	courier: Courier,
	waiting: Waiting,
}

impl NodeCounter {
	/// A counter with a courier of its own — a one-shot process's shape.
	/// The mount shares one: [`Self::with_courier`].
	pub fn new(kurji: Config, token: Option<String>) -> std::io::Result<Self> {
		Ok(Self::with_courier(Courier::spawn(kurji, None, token)?))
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

	fn views(&mut self, wait: bool) -> Ask<Vec<wire::ViewMeta>> {
		match self.ask(Fetch::Views, wait) {
			Ask::Answered(Landed::Views(v)) => Ask::Answered(v),
			Ask::Answered(_) => Ask::Failed("the wire answered the wrong thing".into()),
			Ask::Wait => Ask::Wait,
			Ask::Failed(why) => Ask::Failed(why),
		}
	}

	fn view_records(&mut self, id: &str, wait: bool) -> Ask<wire::Listing> {
		match self.ask(Fetch::ViewRecords(id.into()), wait) {
			Ask::Answered(Landed::ViewRecords(l)) => Ask::Answered(l),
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

pub struct KurjiRoom {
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

	// ── the views tier: `kurji/<view>/` (docs/kurji.md seam 4, second
	// half) ─────────────────────────────────────────────────────────
	/// The asker's own views, keyed by id — small, and refreshed whole.
	views: HashMap<String, ViewEntry>,
	/// The dirname each view wears at `kurji/`'s own top level → its id.
	/// Sibling views sharing a name wear the clash suffix
	/// ([`with_id`]); a name a real record or a facet room already
	/// answers to is never fought over here — `fs.rs`'s merge skips it,
	/// the same courtesy it gives a facet room.
	view_by_name: HashMap<String, String>,
	views_fresh: Option<Instant>,
	/// Every directory the views tier ever minted — a view's own root,
	/// or one of its group subdirectories (`by-date`, `by-kind`,
	/// `group-by-<label>`) — keyed by inode. `lookup`/`readdir` on a
	/// view answer out of here; nothing computes a filename twice.
	dirs: HashMap<u64, Dir>,
	/// A directory's synthetic files — `.librarian` and the status line
	/// — regenerated whenever the view's content refreshes.
	texts: HashMap<u64, Vec<u8>>,
	/// Which view owns a directory the views tier minted — a view's own
	/// root maps to itself; a group subdirectory maps to the view that
	/// grouped it. Content always refreshes by view, whichever of its
	/// directories a syscall named.
	dir_owner: HashMap<u64, String>,
	/// A grouping layout's own subdirectories: `(view id, group key)` →
	/// inode, stable across a refresh so an open fd on `wedding/2024_08`
	/// survives it.
	group_ino_of: HashMap<(String, String), u64>,
	/// `.librarian` and the status file's own inode, per view root —
	/// stable across a refresh the same way.
	dot_ino_of: HashMap<(u64, String), u64>,
}

/// One view, as the room renders it: enough to name its top and refresh
/// its content on demand. Membership and the fence live in kurji; a
/// rendering never re-derives them.
struct ViewEntry {
	/// The dirname the *view itself* carries — what `.librarian`
	/// explains itself as; [`KurjiRoom::view_by_name`] may wear a clash
	/// suffix this doesn't.
	name: String,
	layout: wire::Layout,
	/// The view's own root directory — always present once the view is
	/// known, whether or not its content has been fetched yet.
	root_ino: u64,
	/// When this view's *content* (not just its name) last landed —
	/// `None` until the first `lookup`/`readdir` actually descends into
	/// it, the same lazy-content shape [`crate::facets`] uses.
	fresh: Option<Instant>,
	/// Whether the last content refresh was the honest whole
	/// (`docs/kurji.md`'s rule: never a plausible subset, silently).
	complete: bool,
	/// Why not, when it wasn't — lanli down, or not configured at all.
	reason: Option<String>,
}

/// One directory the views tier minted: a view's own root, or a group
/// subdirectory under it. Never a real record's own dir — those don't
/// exist; a member is always a plain row in one of these.
#[derive(Default)]
struct Dir {
	rows: Vec<(String, u64, bool)>,
	by_name: HashMap<String, u64>,
}

impl KurjiRoom {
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
			views: HashMap::new(),
			view_by_name: HashMap::new(),
			views_fresh: None,
			dirs: HashMap::new(),
			texts: HashMap::new(),
			dir_owner: HashMap::new(),
			group_ino_of: HashMap::new(),
			dot_ino_of: HashMap::new(),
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
		let ino = KURJI_BIT | self.next_ino;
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
		if ino == KURJI_ROOT_INO || self.dirs.contains_key(&ino) {
			return Some(Meta {
				ino,
				is_dir: true,
				size: 0,
				mtime_ns: 0,
			});
		}
		if let Some(text) = self.texts.get(&ino) {
			return Some(Meta {
				ino,
				is_dir: false,
				size: text.len() as u64,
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
		if parent == KURJI_ROOT_INO {
			self.listing()?;
			let ino = self.by_name.get(name).copied().ok_or(libc::ENOENT)?;
			return self.meta_of(ino).ok_or(libc::ENOENT);
		}
		if self.dirs.contains_key(&parent) {
			self.ensure_view_content(parent)?;
			let ino = self
				.dirs
				.get(&parent)
				.and_then(|d| d.by_name.get(name))
				.copied()
				.ok_or(libc::ENOENT)?;
			return self.meta_of(ino).ok_or(libc::ENOENT);
		}
		Err(libc::ENOTDIR)
	}

	/// `readdir`, whole — the kernel pages through it by offset. The
	/// room's own root is flat; a view (or one of its group
	/// subdirectories) answers what [`Self::ensure_view_content`] built.
	pub fn readdir(&mut self, ino: u64) -> Result<Vec<Entry>, i32> {
		self.settle();
		if ino == KURJI_ROOT_INO {
			self.listing()?;
			return Ok(
				self
					.rows
					.iter()
					.map(|(name, ino)| Entry {
						name: name.clone(),
						ino: *ino,
						is_dir: false,
					})
					.collect(),
			);
		}
		if self.dirs.contains_key(&ino) {
			self.ensure_view_content(ino)?;
			return Ok(
				self
					.dirs
					.get(&ino)
					.map(|d| {
						d.rows
							.iter()
							.map(|(name, ino, is_dir)| Entry {
								name: name.clone(),
								ino: *ino,
								is_dir: *is_dir,
							})
							.collect()
					})
					.unwrap_or_default(),
			);
		}
		Err(libc::ENOTDIR)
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
		if ino == KURJI_ROOT_INO || self.dirs.contains_key(&ino) {
			return Err(libc::EISDIR);
		}
		if self.texts.contains_key(&ino) {
			// `.librarian`/the status line: generated bytes, never a birth —
			// a write here isn't a thing a rendering sells
			return if write { Err(libc::EPERM) } else { Ok(()) };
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
		if let Some(text) = self.texts.get(&ino) {
			let start = (offset as usize).min(text.len());
			let end = start.saturating_add(size as usize).min(text.len());
			return Ok(text[start..end].to_vec());
		}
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
		if self.dirs.contains_key(&parent) {
			// No verbs that move a user's file: a view renders, it doesn't
			// take drops — that's the fence's drop-in, a told, not a write
			// this room owns (`docs/kurji.md`, "What must not happen").
			log::warn!(
				"dock: {name} needs to land in your own tree — a view renders what's already \
				 there; it doesn't take drops of its own."
			);
			return Err(libc::EPERM);
		}
		if parent != KURJI_ROOT_INO {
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

	// ── the views tier: `kurji/<view>/` ─────────────────────────────────
	//
	// docs/kurji.md seam 4, second half — the ratified contract at the
	// phase 7 brief's `CONTRACT-views.md`. A view is membership + layout
	// + fence; kurji resolves all three and answers the paged result
	// (`views/{id}/paged`) the exact way the gallery already pages its
	// own listing (`views/all/paged`) — this tier renders that answer,
	// wholesale, through the same placeholder/open/read machinery the
	// flat room above already has: a member's inode is the *same*
	// inode whichever door found it, `known` and the blob cache neither
	// know nor care that a syscall arrived through a view.

	/// Is `ino` a directory this tier minted — a view's own root, or one
	/// of its group subdirectories? `fs.rs`'s rename guard asks this to
	/// log the fence's name before the generic kurji `EPERM`.
	pub fn is_view_dir(&self, ino: u64) -> bool { self.dirs.contains_key(&ino) }

	/// Refreshes the views *list* — id, name, layout; small, one ask, no
	/// paging (`docs/kurji.md`: "the asker's views, whole"). Registers a
	/// stable root inode per id and a clash-free dirname for each;
	/// content itself (`ensure_view_content`) is fetched lazily, the
	/// first time a syscall actually descends into one.
	fn refresh_views(&mut self) -> Result<(), i32> {
		if self.views_fresh.is_some_and(|at| at.elapsed() < FRESH) {
			return Ok(());
		}
		let cold = self.views_fresh.is_none();
		let mut list = match self.wire.views(cold) {
			Ask::Answered(list) => {
				self.calls += 1;
				list
			},
			Ask::Wait if cold => return Err(libc::EAGAIN),
			Ask::Wait => return Ok(()),
			Ask::Failed(why) => {
				self.calls += 1;
				if cold {
					return Err(eio(why));
				}
				log::debug!("dock: a views refresh didn't land ({why}); serving what's here.");
				return Ok(());
			},
		};
		list.sort_by_key(|v| v.created);
		let live: HashSet<String> = list.iter().map(|v| v.id.clone()).collect();
		let gone: Vec<String> = self
			.views
			.keys()
			.filter(|id| !live.contains(*id))
			.cloned()
			.collect();
		for id in gone {
			self.views.remove(&id);
			self.forget_view(&id);
		}
		self.view_by_name.clear();
		let mut taken: HashSet<String> = HashSet::new();
		for v in &list {
			let root_ino = match self.views.get(&v.id) {
				Some(entry) => entry.root_ino,
				None => self.alloc_ino(),
			};
			self.dir_owner.insert(root_ino, v.id.clone());
			self.dirs.entry(root_ino).or_default();
			let entry = self.views.entry(v.id.clone()).or_insert_with(|| ViewEntry {
				name: v.name.clone(),
				layout: v.layout.clone(),
				root_ino,
				fresh: None,
				complete: true,
				reason: None,
			});
			entry.name = v.name.clone();
			entry.layout = v.layout.clone();
			let dirname = if taken.contains(&v.name) {
				with_id(&v.name, &v.id)
			} else {
				v.name.clone()
			};
			taken.insert(dirname.clone());
			self.view_by_name.insert(dirname, v.id.clone());
		}
		self.views_fresh = Some(Instant::now());
		Ok(())
	}

	/// A view that's gone: every directory it minted (its own root, and
	/// any group subdirectory) forgets its content. The member inodes
	/// stay reserved for the session — [`Self::learn`]'s own rule for a
	/// record the counter stops listing, applied here to a view instead.
	fn forget_view(&mut self, id: &str) {
		let dead: Vec<u64> = self
			.dir_owner
			.iter()
			.filter(|(_, owner)| owner.as_str() == id)
			.map(|(ino, _)| *ino)
			.collect();
		for ino in dead {
			self.dir_owner.remove(&ino);
			self.dirs.remove(&ino);
			self.texts.remove(&ino);
		}
		self.group_ino_of.retain(|(vid, _), _| vid != id);
	}

	/// A view's own content — its root's rows and every group
	/// subdirectory's — fetched once per [`FRESH`] window and rebuilt
	/// wholesale, the same held-or-wait shape [`Self::listing`] gives the
	/// flat room. `dir_ino` may be the view's own root or one of its
	/// group subdirectories; either refreshes the whole view, since one
	/// paged walk answers both at once.
	fn ensure_view_content(&mut self, dir_ino: u64) -> Result<(), i32> {
		let Some(id) = self.dir_owner.get(&dir_ino).cloned() else {
			return Ok(());
		};
		let fresh = self.views.get(&id).and_then(|e| e.fresh);
		if fresh.is_some_and(|at| at.elapsed() < FRESH) {
			return Ok(());
		}
		let cold = fresh.is_none();
		let listing = match self.wire.view_records(&id, cold) {
			Ask::Answered(l) => {
				self.calls += 1;
				l
			},
			Ask::Wait if cold => return Err(libc::EAGAIN),
			Ask::Wait => return Ok(()),
			Ask::Failed(why) => {
				self.calls += 1;
				if cold {
					return Err(eio(why));
				}
				log::debug!("dock: {id}'s refresh didn't land ({why}); serving what's here.");
				return Ok(());
			},
		};
		self.build_view(&id, listing);
		Ok(())
	}

	/// Rebuilds one view's whole directory tree off a fresh paged answer
	/// — the root's rows, every group subdirectory's, `.librarian` and
	/// the status line. Member inodes come from the *same* `ino_of`/
	/// `known` the flat room shares: a photo opened through a view is
	/// the identical open the flat listing would have served.
	fn build_view(&mut self, id: &str, listing: wire::Listing) {
		let Some((name, layout, root_ino)) = self
			.views
			.get(id)
			.map(|e| (e.name.clone(), e.layout.clone(), e.root_ino))
		else {
			return;
		};
		self.dirs.entry(root_ino).or_default();
		if let Some(d) = self.dirs.get_mut(&root_ino) {
			d.rows.clear();
			d.by_name.clear();
		}
		let groups: Vec<u64> = self
			.group_ino_of
			.iter()
			.filter(|((vid, _), _)| vid == id)
			.map(|(_, ino)| *ino)
			.collect();
		for ino in groups {
			if let Some(d) = self.dirs.get_mut(&ino) {
				d.rows.clear();
				d.by_name.clear();
			}
		}
		for r in &listing.records {
			let member_ino = self.ino_for_id(&r.id);
			self.known.insert(member_ino, Known {
				id: Some(r.id.clone()),
				name: r.name.clone(),
				size: r.meta.size,
				mtime_ns: r.mtime_ns(),
				b3: r.meta.b3.clone(),
				mime: r.meta.mime.clone(),
			});
			let base = match layout.name {
				wire::NameScheme::Given => file_name(&r.name, &r.id),
				wire::NameScheme::Datetime => datetime_name(r.mtime_ns(), &r.name),
			};
			let numbered = matches!(layout.name, wire::NameScheme::Datetime);
			let target = match group_key(&layout.shape, r) {
				None => root_ino,
				Some(key) => {
					let gino = self.group_dir_ino(id, &key);
					let already = self
						.dirs
						.get(&root_ino)
						.is_some_and(|d| d.by_name.contains_key(&key));
					if !already && let Some(d) = self.dirs.get_mut(&root_ino) {
						d.by_name.insert(key.clone(), gino);
						d.rows.push((key, gino, true));
					}
					gino
				},
			};
			self.place_member(target, &base, member_ino, numbered, &r.id);
		}
		let librarian_ino = self.dot_ino(root_ino, VIEW_LIBRARIAN);
		let status_ino = self.dot_ino(root_ino, VIEW_STATUS);
		self.texts.insert(
			librarian_ino,
			librarian_text(&name, &layout, listing.records.len()),
		);
		self.texts.insert(
			status_ino,
			status_text(
				listing.records.len(),
				listing.complete,
				listing.reason.as_deref(),
			),
		);
		if let Some(d) = self.dirs.get_mut(&root_ino) {
			d.by_name.insert(VIEW_LIBRARIAN.into(), librarian_ino);
			d.rows.push((VIEW_LIBRARIAN.into(), librarian_ino, false));
			d.by_name.insert(VIEW_STATUS.into(), status_ino);
			d.rows.push((VIEW_STATUS.into(), status_ino, false));
		}
		if let Some(e) = self.views.get_mut(id) {
			e.fresh = Some(Instant::now());
			e.complete = listing.complete;
			e.reason = listing.reason;
		}
	}

	/// A grouping layout's own subdirectory, stable across a refresh.
	fn group_dir_ino(&mut self, view_id: &str, key: &str) -> u64 {
		if let Some(&ino) = self
			.group_ino_of
			.get(&(view_id.to_string(), key.to_string()))
		{
			return ino;
		}
		let ino = self.alloc_ino();
		self
			.group_ino_of
			.insert((view_id.to_string(), key.to_string()), ino);
		self.dir_owner.insert(ino, view_id.to_string());
		self.dirs.entry(ino).or_default();
		ino
	}

	/// `.librarian`/the status file's own inode, stable across a refresh.
	fn dot_ino(&mut self, dir_ino: u64, name: &str) -> u64 {
		if let Some(&ino) = self.dot_ino_of.get(&(dir_ino, name.to_string())) {
			return ino;
		}
		let ino = self.alloc_ino();
		self.dot_ino_of.insert((dir_ino, name.to_string()), ino);
		ino
	}

	/// Places one member under `dir_ino` at `base`, or — on a clash — a
	/// collision-free variant: `Given` names clash by id (chunk room's
	/// suffix, [`with_id`]); `Datetime` names clash by a plain `_2`, `_3`
	/// (`docs/kurji.md`: "collisions taking `_2` before the extension" —
	/// two different photos can genuinely share a timestamp, and a
	/// number says that plainer than another proquint would).
	fn place_member(
		&mut self,
		dir_ino: u64,
		base: &str,
		member_ino: u64,
		numbered: bool,
		id: &str,
	) {
		let dir = self.dirs.entry(dir_ino).or_default();
		if !dir.by_name.contains_key(base) {
			dir.by_name.insert(base.to_string(), member_ino);
			dir.rows.push((base.to_string(), member_ino, false));
			return;
		}
		if numbered {
			let mut n: u32 = 2;
			loop {
				let candidate = with_id(base, &n.to_string());
				if !dir.by_name.contains_key(&candidate) {
					dir.by_name.insert(candidate.clone(), member_ino);
					dir.rows.push((candidate, member_ino, false));
					return;
				}
				n += 1;
			}
		} else {
			let candidate = with_id(base, id);
			dir.by_name.insert(candidate.clone(), member_ino);
			dir.rows.push((candidate, member_ino, false));
		}
	}

	/// `kurji/`'s own top level, past real records and facet rooms
	/// (`docs/dacru.md`'s fallback chain: "real record → facet room →
	/// views → `ENOENT`"): a view's own dirname, or — with exactly one
	/// view — straight into its content (the single-view collapse:
	/// "`kurji/` *is* that view", both forms always resolving).
	pub fn root_view_lookup(&mut self, name: &str) -> Result<Meta, i32> {
		self.refresh_views()?;
		if let Some(id) = self.view_by_name.get(name).cloned() {
			let root_ino = self
				.views
				.get(&id)
				.map(|e| e.root_ino)
				.ok_or(libc::ENOENT)?;
			return self.meta_of(root_ino).ok_or(libc::ENOENT);
		}
		if self.views.len() == 1 {
			let root_ino = self.views.values().next().map(|e| e.root_ino).unwrap();
			self.ensure_view_content(root_ino)?;
			if let Some(ino) = self
				.dirs
				.get(&root_ino)
				.and_then(|d| d.by_name.get(name))
				.copied()
			{
				return self.meta_of(ino).ok_or(libc::ENOENT);
			}
		}
		Err(libc::ENOENT)
	}

	/// The extra rows `kurji/`'s own readdir carries past real records
	/// and facet rooms: every view's own dirname, plus — with exactly
	/// one view — its content blended straight in.
	pub fn root_view_rows(&mut self) -> Result<Vec<Entry>, i32> {
		self.refresh_views()?;
		let mut out: Vec<Entry> = self
			.view_by_name
			.iter()
			.filter_map(|(dirname, id)| {
				self.views.get(id).map(|e| Entry {
					name: dirname.clone(),
					ino: e.root_ino,
					is_dir: true,
				})
			})
			.collect();
		if self.views.len() == 1 {
			let root_ino = self.views.values().next().map(|e| e.root_ino).unwrap();
			self.ensure_view_content(root_ino)?;
			if let Some(d) = self.dirs.get(&root_ino) {
				out.extend(d.rows.iter().map(|(name, ino, is_dir)| Entry {
					name: name.clone(),
					ino: *ino,
					is_dir: *is_dir,
				}));
			}
		}
		Ok(out)
	}
}

/// `.librarian` — a view explains itself, adapted from the shelf's own
/// `{what, why, confidence}` (`docs/lanli.md`): a view has no inference
/// to be confident *about* (a person made it), so the third field is a
/// plain member count instead.
const VIEW_LIBRARIAN: &str = ".librarian";
/// The view root's honesty line (`docs/kurji.md`, "Honesty"): a pull
/// surface, never a badge, never something that nags.
const VIEW_STATUS: &str = ".status";

fn librarian_text(name: &str, layout: &wire::Layout, count: usize) -> Vec<u8> {
	let shape = match &layout.shape {
		wire::Shape::Flat => "flat".to_string(),
		wire::Shape::ByDate => "by-date".to_string(),
		wire::Shape::ByKind => "by-kind".to_string(),
		wire::Shape::ByPerson => "by-person".to_string(),
		wire::Shape::GroupBy(label) => format!("group-by-{label}"),
		// The degrade says so out loud: a layout drawn flat because this
		// box can't draw it is not the same thing as a flat view
		// (`docs/kurji.md`, "Honesty" — degrade visibly, never silently).
		wire::Shape::Unknown => "a layout this box can't draw yet, so it's flat here".into(),
	};
	let names = match layout.name {
		wire::NameScheme::Given => "given",
		wire::NameScheme::Datetime => "datetime",
	};
	serde_json::json!({
		"what": name,
		"why": format!("a view you made — {shape}, named {names}"),
		"members": count,
	})
	.to_string()
	.into_bytes()
}

/// The status file's one line — a pull surface, read only when a person
/// looks (`docs/kurji.md`: "never a badge, never a count that nags").
/// The near-miss half of the honesty line ("9 more look close") needs
/// kurji's `/edge` door, which the mount doesn't dial; what's here is the
/// half the paged answer already carries: how many are in, and — when a
/// meaning filter couldn't resolve — why the view might be short.
///
/// A reason can ride a **whole** answer too: the members are all of them,
/// but the order isn't the one the view asked for, because ranking them
/// needed the librarian (`slepau/kurji/src/db/views.rs::ordered_page`,
/// and the same sentence `/edge` answers with since the door grew its
/// `reason`). That used to be dropped on the floor here — a view quietly
/// in the wrong order is exactly the silent subset this file exists to
/// refuse.
///
/// So the reason is the whole sentence when there is one: a view can be
/// short because the librarian is quiet **or** because the counter sent a
/// row nobody could read (`client::counter`'s page walk), and naming the
/// librarian for both would be a wrong answer to "why is my album
/// missing photos?".
fn status_text(count: usize, complete: bool, reason: Option<&str>) -> Vec<u8> {
	let mut line = format!("{count} in this view.\n");
	match (complete, reason) {
		(false, Some(why)) => line.push_str(&format!("Some of it isn't here: {why}.\n")),
		(false, None) => {
			line.push_str("Part of it needs your librarian, and it's quiet right now.\n")
		},
		(true, Some(why)) => line.push_str(&format!(
			"All of it's here, just not in the order you asked for: {why}.\n"
		)),
		(true, None) => {},
	}
	line.into_bytes()
}

/// A view's grouping shape, as a subdirectory name — `docs/kurji.md`:
/// "Layouts that group... render as subdirectories; flat does not."
///
/// Two degrades, both loud rather than wrong:
///
/// - `ByPerson`/`GroupBy` need meaning data (people, labels) dacru has no
///   door of its own for yet, so everything lands in one `ungrouped/`
///   bucket until that door exists — honest-degraded, never a silent
///   misgroup.
/// - a shape this build can't draw ([`wire::Shape::Unknown`], which is
///   where `tree` lands until the mount renders it) draws **flat**, the
///   server's own rule for a layout it can't read. A render is never
///   worth an `EIO`.
fn group_key(shape: &wire::Shape, r: &Record) -> Option<String> {
	match shape {
		wire::Shape::Flat | wire::Shape::Unknown => None,
		wire::Shape::ByDate => {
			let days = (r.mtime_ns() / 1_000_000_000 / 86_400) as i64;
			let (y, m, _d) = civil_from_days(days);
			Some(format!("{y:04}_{m:02}"))
		},
		// The record's own kind word, in the facet's eight
		// (`Record::kind_word`) — the same call the `kind` filter matches
		// by, so a `by-kind` view's buckets and its membership can never
		// mean different things by "document".
		wire::Shape::ByKind => Some(r.kind_word().to_string()),
		wire::Shape::ByPerson | wire::Shape::GroupBy(_) => Some("ungrouped".to_string()),
	}
}

/// Days since the Unix epoch → (year, month, day), UTC, no leap seconds
/// — Howard Hinnant's `civil_from_days`
/// (<http://howardhinnant.github.io/date_algorithms.html>), so a
/// `Datetime` name doesn't need a new dependency for one calendar date.
/// Every other epoch-seconds field in this codebase already means UTC;
/// this keeps meaning the same thing.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
	let z = z + 719_468;
	let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
	let doe = (z - era * 146_097) as u64;
	let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
	let y = yoe as i64 + era * 400;
	let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
	let mp = (5 * doy + 2) / 153;
	let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
	let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
	let y = if m <= 2 { y + 1 } else { y };
	(y, m, d)
}

/// `2024_08_01_12_01_01.jpg` — the `Datetime` name scheme
/// (`docs/kurji.md`, "Filenames"): the moment a person means (taken,
/// falling back to created — [`Record::mtime_ns`]'s own rule), extension
/// always kept.
fn datetime_name(ts_ns: u64, given: &str) -> String {
	let secs = (ts_ns / 1_000_000_000) as i64;
	let days = secs.div_euclid(86_400);
	let sod = secs.rem_euclid(86_400);
	let (y, m, d) = civil_from_days(days);
	let (hh, mm, ss) = (sod / 3600, (sod % 3600) / 60, sod % 60);
	let stem = format!("{y:04}_{m:02}_{d:02}_{hh:02}_{mm:02}_{ss:02}");
	match given.rsplit_once('.') {
		Some((_, ext)) if !ext.is_empty() => format!("{stem}.{ext}"),
		_ => stem,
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
	#[derive(Default)]
	struct FakeCounter {
		records: Vec<Record>,
		blobs: HashMap<String, Vec<u8>>,
		/// How many blob asks are still on their way before one answers
		stalls: u64,
		/// …and the same for the listing
		list_stalls: u64,
		asks: Arc<AtomicU64>,
		/// The views tier's own fixtures — empty by default, so every
		/// existing test (which never touches views) still compiles with
		/// `..Default::default()`.
		views: Vec<wire::ViewMeta>,
		view_pages: HashMap<String, wire::Listing>,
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
			kind: None,
		}
	}

	/// A record whose bytes are a mime and a name, for the buckets — the
	/// two facts a paged row actually carries about what a thing is.
	fn record_of(id: &str, name: &str, mime: &str) -> Record {
		Record {
			meta: client::counter::Meta {
				mime: mime.into(),
				..record(id, name, b"x", 0).meta
			},
			..record(id, name, b"x", 0)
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

		fn views(&mut self, _wait: bool) -> Ask<Vec<wire::ViewMeta>> {
			Ask::Answered(self.views.clone())
		}

		fn view_records(&mut self, id: &str, _wait: bool) -> Ask<wire::Listing> {
			Ask::Answered(self.view_pages.get(id).cloned().unwrap_or_default())
		}
	}

	struct Room {
		room: KurjiRoom,
		asks: Arc<AtomicU64>,
		_dir: TmpDir,
	}

	impl std::ops::Deref for Room {
		type Target = KurjiRoom;

		fn deref(&self) -> &KurjiRoom { &self.room }
	}
	impl std::ops::DerefMut for Room {
		fn deref_mut(&mut self) -> &mut KurjiRoom { &mut self.room }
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
			..Default::default()
		};
		let room =
			KurjiRoom::with_wire(Box::new(wire), courier, cache, dir.path(), None).unwrap();
		Room {
			room,
			asks,
			_dir: dir,
		}
	}

	/// A room whose views tier is pre-seeded — no courier, no listing
	/// fetch: the views tier is driven entirely by `FakeCounter`'s own
	/// `views`/`view_pages` fixtures, the same seam [`room_with`] gives
	/// the flat listing.
	fn room_with_views(
		test: &str,
		views: Vec<wire::ViewMeta>,
		view_pages: HashMap<String, wire::Listing>,
	) -> Room {
		let dir = TmpDir::new("dacru_dock", test);
		let cache = Arc::new(Mutex::new(
			BlobCache::open(dir.join("blobs"), 1 << 20).expect("a blob cache dir"),
		));
		let wire = FakeCounter {
			views,
			view_pages,
			..Default::default()
		};
		let room =
			KurjiRoom::with_wire(Box::new(wire), None, cache, dir.path(), None).unwrap();
		Room {
			room,
			asks: Arc::new(AtomicU64::new(0)),
			_dir: dir,
		}
	}

	fn view_meta(
		id: &str,
		name: &str,
		shape: wire::Shape,
		scheme: wire::NameScheme,
		created: u64,
	) -> wire::ViewMeta {
		wire::ViewMeta {
			id: id.into(),
			name: name.into(),
			layout: wire::Layout {
				shape,
				name: scheme,
			},
			created,
			starter: false,
		}
	}

	fn complete(records: Vec<Record>) -> wire::Listing {
		wire::Listing {
			records,
			complete: true,
			reason: None,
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
		let rows = r.readdir(KURJI_ROOT_INO).expect("a cold listing fetches");
		assert_eq!(rows.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), [
			"lake.jpg",
			"cabin.png"
		]);
		assert!(rows.iter().all(|e| !e.is_dir && in_room(e.ino)));
		let lake = r.lookup(KURJI_ROOT_INO, "lake.jpg").unwrap();
		assert_eq!(lake.size, LAKE.len() as u64);
		assert_eq!(lake.mtime_ns, 1_700_000_000_000_000_000);
		assert!(!lake.is_dir);
		assert_eq!(r.id_of(lake.ino).as_deref(), Some("babab_dabab"));
		// Flat means flat, in both directions
		assert_eq!(r.mkdir(KURJI_ROOT_INO, "2019"), Err(libc::EPERM));
		assert_eq!(r.readdir(lake.ino), Err(libc::ENOTDIR));
		assert_eq!(r.lookup(lake.ino, "anything"), Err(libc::ENOTDIR));
		assert_eq!(r.lookup(KURJI_ROOT_INO, "nope"), Err(libc::ENOENT));
	}

	/// A crawler earns metadata only: the whole room stats with correct
	/// sizes and not one byte moves, and a `read` of a placeholder nobody
	/// opened is refused rather than quietly fetching a gigabyte.
	#[test]
	fn a_crawler_stats_the_room_and_moves_nothing() {
		let mut r = room_with("crawl", two_records(), &[LAKE, CABIN], 0, 0, 1 << 20, None);
		let rows = r.readdir(KURJI_ROOT_INO).unwrap();
		for row in &rows {
			let meta = r.attr(row.ino).expect("every row stats");
			assert!(meta.size > 0, "the placeholder carries the real size");
			assert!(r.is_placeholder(row.ino));
		}
		assert_eq!(r.cached_bytes(), 0, "a listing moves no bytes");
		let lake = r.lookup(KURJI_ROOT_INO, "lake.jpg").unwrap();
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
		let lake = r.lookup(KURJI_ROOT_INO, "lake.jpg").unwrap();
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
		let lake = r.lookup(KURJI_ROOT_INO, "lake.jpg").unwrap();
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
		let lake = r.lookup(KURJI_ROOT_INO, "lake.jpg").unwrap();
		let cabin = r.lookup(KURJI_ROOT_INO, "cabin.png").unwrap();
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
				..Default::default()
			};
			let mut room =
				KurjiRoom::with_wire(Box::new(wire), None, cache, dir.path(), None).unwrap();
			let lake = room.lookup(KURJI_ROOT_INO, "lake.jpg").unwrap();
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
			..Default::default()
		};
		let mut room =
			KurjiRoom::with_wire(Box::new(wire), None, cache, dir.path(), None).unwrap();
		let lake = room.lookup(KURJI_ROOT_INO, "lake.jpg").unwrap();
		assert!(
			!room.is_placeholder(lake.ino),
			"the bytes came back with it"
		);
		let cabin = room.lookup(KURJI_ROOT_INO, "cabin.png").unwrap();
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
		let rows = r.readdir(KURJI_ROOT_INO).unwrap();
		assert_eq!(rows.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), [
			"IMG_1234.jpg",
			"IMG_1234_kolab_domur.jpg",
			"lusab_babad"
		]);
		// The incumbent keeps resolving to the same photo across a refresh
		let first = r.lookup(KURJI_ROOT_INO, "IMG_1234.jpg").unwrap().ino;
		r.forget();
		assert_eq!(r.lookup(KURJI_ROOT_INO, "IMG_1234.jpg").unwrap().ino, first);
		assert_eq!(r.id_of(first).as_deref(), Some("babab_dabab"));
	}

	/// D9: the room never dials on the dispatch thread. A listing it has
	/// never held answers `EAGAIN` while the counter is still on its way —
	/// never a frozen mount — and one it holds answers at once past its
	/// freshness, refreshing behind the answer.
	#[test]
	fn a_cold_listing_is_eagain_and_a_held_one_answers_at_once() {
		let mut r = room_with("d9", two_records(), &[], 0, 1, 1 << 20, None);
		assert_eq!(r.readdir(KURJI_ROOT_INO), Err(libc::EAGAIN), "not yet");
		assert_eq!(r.wire_calls(), 0, "a wait isn't an answer");
		assert_eq!(r.readdir(KURJI_ROOT_INO).unwrap().len(), 2, "it landed");
		// Stale: served from what's here, the refresh behind it. The fake
		// stalls again, and the held listing stands
		r.room.wire = Box::new(FakeCounter {
			records: vec![],
			blobs: HashMap::new(),
			stalls: 0,
			list_stalls: 1,
			asks: Arc::new(AtomicU64::new(0)),
			..Default::default()
		});
		r.room.fresh = Some(Instant::now() - FRESH * 2);
		let t0 = Instant::now();
		assert_eq!(
			r.readdir(KURJI_ROOT_INO).unwrap().len(),
			2,
			"held: served stale"
		);
		assert!(t0.elapsed() < Duration::from_secs(1), "and never a wait");
		// …and once the refresh lands, the counter's truth is the room's
		assert!(r.readdir(KURJI_ROOT_INO).unwrap().is_empty());
		// A ping says "don't trust what you hold": the next ask waits
		r.room.wire = Box::new(FakeCounter {
			records: two_records(),
			blobs: HashMap::new(),
			stalls: 0,
			list_stalls: 1,
			asks: Arc::new(AtomicU64::new(0)),
			..Default::default()
		});
		r.forget();
		assert_eq!(r.readdir(KURJI_ROOT_INO), Err(libc::EAGAIN));
	}

	/// A dropped file is a birth: the bytes ride the spool, one fsync'd
	/// line names them, and the syscall answers there — the ack is the
	/// journal. Writing *over* a record the node already holds is refused.
	#[test]
	fn a_drop_is_a_birth_and_a_rewrite_is_refused() {
		let mut r = room_with("birth", two_records(), &[], 0, 0, 1 << 20, None);
		r.readdir(KURJI_ROOT_INO).unwrap();
		let meta = r.create(KURJI_ROOT_INO, "new.png").expect("a birth starts");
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
		assert_eq!(r.lookup(KURJI_ROOT_INO, "new.png").unwrap().size, 11);
		assert!(!r.is_placeholder(meta.ino), "its bytes are ours already");

		// A record the counter already holds takes no rewrite
		let lake = r.lookup(KURJI_ROOT_INO, "lake.jpg").unwrap();
		assert_eq!(r.open(lake.ino, true, true), Err(libc::EPERM));
		assert_eq!(r.create(KURJI_ROOT_INO, "lake.jpg"), Err(libc::EPERM));
		assert_eq!(r.truncate(lake.ino, 0), Err(libc::EPERM));
		assert_eq!(r.write(lake.ino, 0, b"nope"), Err(libc::EPERM));
		// …and the counter's own delete is the gallery's gesture, not ours
		assert_eq!(r.unlink(KURJI_ROOT_INO, "lake.jpg"), Err(libc::EPERM));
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
		let meta = r.create(KURJI_ROOT_INO, "new.png").unwrap();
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
		assert_eq!(door.asked(), vec!["/kurji/kurji"]);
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
		let meta = r.create(KURJI_ROOT_INO, "a.png").unwrap();
		r.write(meta.ino, 0, b"hi").unwrap();
		r.release(meta.ino).unwrap();
		assert_eq!(r.drain(), 0, "nothing settled");
		{
			let queue = r.queue.lock().unwrap();
			assert_eq!(queue.pending_count(), 1, "the queue waits");
			assert_eq!(queue.spooled(), 1, "…and so do its bytes");
		}
		assert!(
			r.lookup(KURJI_ROOT_INO, "a.png").is_ok(),
			"and it's still a file here"
		);

		// A final no: the line leaves the queue seen, and the row with it
		let door = Door::forever(413, "Body > 100 MB");
		let courier = Courier::spawn(door.config(), None, Some("t".into()))
			.expect("a courier")
			.with_patience(Duration::from_secs(5));
		let mut r = room_with("refused2", vec![], &[], 0, 0, 1 << 20, Some(courier));
		let meta = r.create(KURJI_ROOT_INO, "big.png").unwrap();
		r.write(meta.ino, 0, b"hi").unwrap();
		r.release(meta.ino).unwrap();
		assert_eq!(r.drain(), 1);
		assert_eq!(r.queue.lock().unwrap().pending_count(), 0);
		assert_eq!(
			r.lookup(KURJI_ROOT_INO, "big.png"),
			Err(libc::ENOENT),
			"the room stops claiming what the node refused"
		);
	}

	/// The bound that makes `truncate -s 1T` an errno (DACRU-4).
	#[test]
	fn a_wild_size_is_an_errno_not_an_allocation() {
		let mut r = room_with("hold", vec![], &[], 0, 0, 1 << 20, None);
		r.room.hold = 64;
		let meta = r.create(KURJI_ROOT_INO, "big.bin").unwrap();
		assert_eq!(r.truncate(meta.ino, 1 << 40), Err(libc::EFBIG));
		assert_eq!(r.write(meta.ino, u64::MAX - 1, b"xx"), Err(libc::EFBIG));
		r.truncate(meta.ino, 64).unwrap();
		let other = r.create(KURJI_ROOT_INO, "other.bin").unwrap();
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

	// ── the views tier: `kurji/<view>/` (docs/kurji.md seam 4, second
	// half) ─────────────────────────────────────────────────────────

	/// A view renders under `kurji/`, flat, with the record's own name —
	/// and with exactly one view, the level collapses: its members
	/// answer at `kurji/`'s own top too, both forms at once
	/// (`docs/kurji.md`: "`kurji/` *is* that view").
	#[test]
	fn a_lone_view_renders_and_the_root_collapses_into_it() {
		let wedding = view_meta(
			"babab_dabab",
			"wedding",
			wire::Shape::Flat,
			wire::NameScheme::Given,
			0,
		);
		let mut pages = HashMap::new();
		pages.insert("babab_dabab".to_string(), complete(two_records()));
		let mut r = room_with_views("lone_view", vec![wedding], pages);

		let dir = r.room.root_view_lookup("wedding").expect("the named form");
		assert!(dir.is_dir);
		let rows = r.room.readdir(dir.ino).expect("its own listing");
		let names: HashSet<&str> = rows.iter().map(|e| e.name.as_str()).collect();
		assert!(names.contains("lake.jpg") && names.contains("cabin.png"));
		assert!(names.contains(VIEW_LIBRARIAN) && names.contains(VIEW_STATUS));

		// The bare form: the same photo, straight at `kurji/`'s own top
		let collapsed = r
			.room
			.root_view_lookup("lake.jpg")
			.expect("the collapsed form");
		assert!(!collapsed.is_dir);
		assert_eq!(collapsed.size, LAKE.len() as u64);
		let root_rows = r.room.root_view_rows().unwrap();
		assert!(root_rows.iter().any(|e| e.name == "wedding" && e.is_dir));
		assert!(root_rows.iter().any(|e| e.name == "lake.jpg" && !e.is_dir));
	}

	/// A second view is born: the first's own named path keeps resolving
	/// exactly as it did, and the bare-root collapse — an affordance of
	/// there being exactly one — retires on its own, honestly, rather
	/// than guessing which of two views the bare name would mean
	/// (`docs/kurji.md`: "view #2's birth adds paths without breaking
	/// one").
	#[test]
	fn a_second_views_birth_never_breaks_the_firsts_own_path() {
		let wedding = view_meta(
			"babab_dabab",
			"wedding",
			wire::Shape::Flat,
			wire::NameScheme::Given,
			0,
		);
		let mut pages = HashMap::new();
		pages.insert("babab_dabab".to_string(), complete(two_records()));
		let mut r = room_with_views("one_view", vec![wedding.clone()], pages.clone());
		let before = r.room.root_view_lookup("wedding").unwrap().ino;
		assert!(
			r.room.root_view_lookup("lake.jpg").is_ok(),
			"collapsed while alone"
		);

		// Now the same room hears about a second view
		let trip = view_meta(
			"kolab_domur",
			"trip",
			wire::Shape::Flat,
			wire::NameScheme::Given,
			1,
		);
		pages.insert(
			"kolab_domur".to_string(),
			complete(vec![record("lusab_babad", "tent.jpg", b"tent", 5)]),
		);
		r.room.wire = Box::new(FakeCounter {
			views: vec![wedding, trip],
			view_pages: pages,
			..Default::default()
		});
		r.room.views_fresh = None; // a fresh mount would ask again; force it here

		let after = r.room.root_view_lookup("wedding").expect("still there").ino;
		assert_eq!(after, before, "the same view, the same inode");
		assert!(r.room.root_view_lookup("trip").unwrap().is_dir);
		assert_eq!(
			r.room.root_view_lookup("lake.jpg"),
			Err(libc::ENOENT),
			"the collapse was a one-view affordance, not a promise past it"
		);
	}

	/// `Datetime` names come off immutable facts, extension kept; two
	/// photos that land the same second wear a plain `_2`, never another
	/// proquint (`docs/kurji.md`: "collisions taking `_2` before the
	/// extension").
	#[test]
	fn datetime_names_are_fact_derived_and_collide_with_a_plain_number() {
		let view = view_meta(
			"babab_dabab",
			"wedding",
			wire::Shape::Flat,
			wire::NameScheme::Datetime,
			0,
		);
		let same_second = vec![
			record("aaaaa_aaaaa", "IMG_0001.jpg", b"one", 0),
			record("bbbbb_bbbbb", "IMG_0002.jpg", b"two", 0),
		];
		let mut pages = HashMap::new();
		pages.insert("babab_dabab".to_string(), complete(same_second));
		let mut r = room_with_views("datetime", vec![view], pages);
		let dir = r.room.root_view_lookup("wedding").unwrap();
		let rows = r.room.readdir(dir.ino).unwrap();
		let mut names: Vec<&str> = rows
			.iter()
			.map(|e| e.name.as_str())
			.filter(|n| n.starts_with("1970"))
			.collect();
		names.sort();
		assert_eq!(names, [
			"1970_01_01_00_00_00.jpg",
			"1970_01_01_00_00_00_2.jpg"
		]);
	}

	/// `ByDate` groups into month subdirectories — `docs/kurji.md`:
	/// "Layouts that group... render as subdirectories."
	#[test]
	fn by_date_groups_into_month_subdirectories() {
		let view = view_meta(
			"babab_dabab",
			"timeline",
			wire::Shape::ByDate,
			wire::NameScheme::Given,
			0,
		);
		let records = vec![
			record("aaaaa_aaaaa", "a.jpg", b"a", 0), // 1970-01-01
			record("bbbbb_bbbbb", "b.jpg", b"b", 86_400 * 200), // ~2nd half of 1970
		];
		let mut pages = HashMap::new();
		pages.insert("babab_dabab".to_string(), complete(records));
		let mut r = room_with_views("bydate", vec![view], pages);
		let dir = r.room.root_view_lookup("timeline").unwrap();
		let rows = r.room.readdir(dir.ino).unwrap();
		let month_dirs: Vec<&str> = rows
			.iter()
			.filter(|e| e.is_dir && e.name != VIEW_LIBRARIAN)
			.map(|e| e.name.as_str())
			.collect();
		assert!(month_dirs.contains(&"1970_01"));
		assert!(month_dirs.len() >= 2, "two different months, two dirs");
		let jan = rows.iter().find(|e| e.name == "1970_01").unwrap();
		let jan_rows = r.room.readdir(jan.ino).unwrap();
		assert_eq!(
			jan_rows.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
			["a.jpg"]
		);
	}

	/// A layout this build can't draw — `tree`, or anything a newer
	/// Talebox knows — renders **flat** and says so, and never takes the
	/// tier down with it: a render is not worth an `EIO` for every view in
	/// `kurji/`. The shape comes off the wire the way the counter sends
	/// it, so this pins the whole path, not just the enum.
	#[test]
	fn an_unknown_layout_renders_flat_never_eio() {
		let tree: wire::ViewMeta = serde_json::from_str(
			r#"{"id":"babab_dabab","name":"trip","owner":"john","membership":{},
			    "layout":{"shape":"tree","name":"given"},"fence":{},"created":1}"#,
		)
		.expect("a layout this build can't draw still reads");
		assert_eq!(tree.layout.shape, wire::Shape::Unknown);
		let mut pages = HashMap::new();
		pages.insert("babab_dabab".to_string(), complete(two_records()));
		let mut r = room_with_views("unknown_shape", vec![tree], pages);

		// The tier stands: the room lists, the view is there, its members
		// are there — flat, no bucket invented for a shape nobody read.
		let top = r.room.root_view_rows().expect("no EIO for the tier");
		assert!(top.iter().any(|e| e.name == "trip" && e.is_dir));
		let dir = r.room.root_view_lookup("trip").unwrap();
		let rows = r.room.readdir(dir.ino).unwrap();
		assert_eq!(
			rows
				.iter()
				.filter(|e| !e.name.starts_with('.'))
				.map(|e| (e.name.as_str(), e.is_dir))
				.collect::<Vec<_>>(),
			[("lake.jpg", false), ("cabin.png", false)],
			"flat means flat: {rows:?}"
		);

		// …and the degrade is visible, never silent
		let librarian = r.room.lookup(dir.ino, VIEW_LIBRARIAN).unwrap();
		r.room.open(librarian.ino, false, false).unwrap();
		let text = String::from_utf8(r.room.read(librarian.ino, 0, 4096).unwrap()).unwrap();
		assert!(
			text.contains("can't draw yet") && text.contains("flat"),
			"the librarian says which layout it drew: {text}"
		);
	}

	/// `by-kind` buckets speak the facet's **eight** words
	/// (`docs/kurji.md` item 4, `smuni::rules::kind_of_parts`) — not the
	/// five mime families the mount used to fold them into, where a text
	/// file and a zip were both "document".
	#[test]
	fn kind_buckets_speak_the_eight_words() {
		let view = view_meta(
			"babab_dabab",
			"everything",
			wire::Shape::ByKind,
			wire::NameScheme::Given,
			0,
		);
		let records = vec![
			record_of("aaaaa_aaaaa", "lake.jpg", "image/jpeg"),
			record_of("babab_babab", "clip.mp4", "video/mp4"),
			record_of("cabab_cabab", "song.flac", "audio/flac"),
			record_of("dabab_dabab", "lease.pdf", "application/pdf"),
			record_of("fabab_fabab", "notes.txt", "text/plain"),
			record_of("gabab_gabab", "trip.zip", "application/zip"),
			// No mime for either: the name is the only leg `code` has,
			// and a thing nobody can place is `other`, never a sixth
			// family with a document's name on it
			record_of("habab_habab", "main.rs", ""),
			record_of("jabab_jabab", "blob.bin", ""),
		];
		let mut pages = HashMap::new();
		pages.insert("babab_dabab".to_string(), complete(records));
		let mut r = room_with_views("bykind", vec![view], pages);
		let dir = r.room.root_view_lookup("everything").unwrap();
		let rows = r.room.readdir(dir.ino).unwrap();
		let mut buckets: Vec<&str> = rows
			.iter()
			.filter(|e| e.is_dir)
			.map(|e| e.name.as_str())
			.collect();
		buckets.sort_unstable();
		assert_eq!(buckets, [
			"archive", "audio", "code", "document", "image", "other", "text", "video"
		]);
		// The one the old five got wrong, spelled out: text is text
		let text = rows.iter().find(|e| e.name == "text").unwrap();
		assert_eq!(
			r.room
				.readdir(text.ino)
				.unwrap()
				.iter()
				.map(|e| e.name.as_str())
				.collect::<Vec<_>>(),
			["notes.txt"]
		);
	}

	/// A grouping the mount has no door for yet lands in one honest
	/// `ungrouped/` bucket — never a silent misgroup, and never a bucket
	/// per person the mount made up.
	#[test]
	fn an_unshaped_group_lands_in_ungrouped() {
		for (test, shape) in [
			("byperson", wire::Shape::ByPerson),
			("groupby", wire::Shape::GroupBy("trip".into())),
		] {
			let view = view_meta("babab_dabab", "faces", shape, wire::NameScheme::Given, 0);
			let mut pages = HashMap::new();
			pages.insert("babab_dabab".to_string(), complete(two_records()));
			let mut r = room_with_views(test, vec![view], pages);
			let dir = r.room.root_view_lookup("faces").unwrap();
			let rows = r.room.readdir(dir.ino).unwrap();
			let buckets: Vec<&str> = rows
				.iter()
				.filter(|e| e.is_dir)
				.map(|e| e.name.as_str())
				.collect();
			assert_eq!(buckets, ["ungrouped"], "{test}: one bucket, honestly");
			let ungrouped = rows.iter().find(|e| e.name == "ungrouped").unwrap();
			assert_eq!(
				r.room
					.readdir(ungrouped.ino)
					.unwrap()
					.iter()
					.map(|e| e.name.as_str())
					.collect::<Vec<_>>(),
				["lake.jpg", "cabin.png"],
				"{test}: every member is in it"
			);
		}
	}

	/// The status file is the honesty line: how many are in, and — when
	/// a meaning filter couldn't resolve — why the view might be short.
	/// `docs/kurji.md`: "a view that can't lie about its edges."
	#[test]
	fn the_status_file_says_how_many_and_when_it_could_be_short() {
		let view = view_meta(
			"babab_dabab",
			"wedding",
			wire::Shape::Flat,
			wire::NameScheme::Given,
			0,
		);
		let mut pages = HashMap::new();
		pages.insert("babab_dabab".to_string(), wire::Listing {
			records: vec![],
			complete: false,
			reason: Some("lanli isn't configured on this box".into()),
		});
		let mut r = room_with_views("honesty", vec![view], pages);
		let dir = r.room.root_view_lookup("wedding").unwrap();
		let status = r
			.room
			.lookup(dir.ino, VIEW_STATUS)
			.expect(".status is a real, listed file");
		r.room.open(status.ino, false, false).unwrap();
		let bytes = r.room.read(status.ino, 0, 4096).unwrap();
		let text = String::from_utf8(bytes).unwrap();
		assert!(text.contains("0 in this view"));
		assert!(text.contains("Some of it isn't here"));
		assert!(text.contains("lanli isn't configured on this box"));

		let librarian = r.room.lookup(dir.ino, VIEW_LIBRARIAN).unwrap();
		r.room.open(librarian.ino, false, false).unwrap();
		let bytes = r.room.read(librarian.ino, 0, 4096).unwrap();
		assert!(String::from_utf8(bytes).unwrap().contains("wedding"));
	}

	/// A reason rides a **whole** answer too: every member is here, but
	/// the order isn't the one the view asked for, because ranking them
	/// needed the librarian. `.status` says it — the sentence the paged
	/// door (and `/edge`) already carries used to be dropped on the
	/// floor, which made a wrongly-ordered view look like a right one.
	#[test]
	fn a_whole_view_in_the_wrong_order_says_so() {
		let view = view_meta(
			"babab_dabab",
			"closest",
			wire::Shape::Flat,
			wire::NameScheme::Given,
			0,
		);
		let mut pages = HashMap::new();
		pages.insert("babab_dabab".to_string(), wire::Listing {
			records: two_records(),
			complete: true,
			reason: Some("lanli isn't configured on this box".into()),
		});
		let mut r = room_with_views("order", vec![view], pages);
		let dir = r.room.root_view_lookup("closest").unwrap();
		let status = r.room.lookup(dir.ino, VIEW_STATUS).unwrap();
		r.room.open(status.ino, false, false).unwrap();
		let text = String::from_utf8(r.room.read(status.ino, 0, 4096).unwrap()).unwrap();
		assert!(text.contains("2 in this view"));
		assert!(
			text.contains("lanli isn't configured on this box"),
			"the reason is said, not swallowed: {text}"
		);
		assert!(
			!text.contains("needs your librarian, and it's quiet"),
			"a whole view is never reported short: {text}"
		);
	}

	/// No verbs that move a user's file: a view renders, it doesn't take
	/// drops or make room for a hand-made subdirectory
	/// (`docs/kurji.md`: "What must not happen").
	#[test]
	fn a_view_dir_refuses_every_write() {
		let view = view_meta(
			"babab_dabab",
			"wedding",
			wire::Shape::Flat,
			wire::NameScheme::Given,
			0,
		);
		let mut pages = HashMap::new();
		pages.insert("babab_dabab".to_string(), complete(two_records()));
		let mut r = room_with_views("refuse", vec![view], pages);
		let dir = r.room.root_view_lookup("wedding").unwrap();
		assert_eq!(r.room.create(dir.ino, "new.jpg"), Err(libc::EPERM));
		assert_eq!(r.room.mkdir(dir.ino, "sub"), Err(libc::EPERM));
		assert_eq!(r.room.unlink(dir.ino, "lake.jpg"), Err(libc::EPERM));
		assert!(r.room.is_view_dir(dir.ino));
	}
}
