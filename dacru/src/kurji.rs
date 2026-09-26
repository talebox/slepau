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
//!   `read` on a file nobody opened is `EBADF` ([`room::no_crawling`], the
//!   one place the four rooms differ on purpose), never a fetch nobody
//!   asked for. [`crate::pin`] is the other gesture — fetching ahead, on
//!   purpose.
//! - **Quota pressure is `ENOSPC`.** The cache refuses visibly when it's
//!   spent, and what somebody pinned is never what goes.
//!
//! Writes are **births only**. Dropping a file in spools its bytes beside
//! the journal and journals one line naming them
//! ([`crate::room::queue`], exactly the app's own uploads), and the
//! syscall answers there — the ack is the journal. The drainer streams it
//! to the gallery's own drop door and the record comes back with its id.
//! Writing *over* a record isn't a thing the counter sells, so the dock
//! doesn't either: `EPERM`, with a sentence in the log.
//!
//! The machinery under all of that is [`crate::room`]'s, shared with the
//! other three rooms (D1): the mint, the errand desk, the freshness
//! ladder, the write buffers, the fault-in, the errnos, the fold of what
//! the drainer settled, and — with the tree room — the queue and its one
//! drainer (D2). What's left here is the dock's own: that its entries are
//! the counter's records, that a write is a birth and nothing else, and
//! the views tier it renders underneath.
//!
//! The room holds no wire (D9): what it can't answer from what it holds
//! it hands the [`Courier`] and waits bounded — `EAGAIN` past the
//! patience, the fetch still going, the next ask finding it landed. A
//! listing it already holds answers at once past its freshness and
//! refreshes behind the answer. FUSE-agnostic and in the library half
//! like [`crate::hosts`] and [`crate::facets`], with the counter behind
//! [`Counter`] so the in-crate tests drive every syscall with no kernel
//! and no node.
//! raw guards: the takes below `#[cfg(test)]` are deliberate. Every
//! production lock in this crate goes through `lock_ok` (`src/lock.rs`),
//! which also clears the poison and names the caller once; in a test a
//! poisoned lock is a finding and it should be loud.

use std::{
	collections::{BTreeSet, HashMap, HashSet},
	path::{Path, PathBuf},
	sync::{
		Arc, Mutex,
		atomic::{AtomicU64, Ordering},
	},
	time::{Duration, Instant},
};

use client::{
	batch::RetryPolicy,
	blobs::BlobCache,
	conn::Config,
	counter::{self as wire, Record},
	media,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc::UnboundedReceiver, watch};

pub use crate::room::{HOLD, KURJI_BIT};
use crate::{
	clock,
	courier::{Courier, Errands, Fetch, Landed},
	lock::LockOk,
	naming::{self, Claims, Mode},
	paths,
	room::{
		self, Ask, Badges, Entry, Fold, Hold, Meta, Mint, Room,
		queue::{self, Carry, Line, Reply, SpooledQueue},
	},
	world::Action,
};

/// The `kurji/` dir itself, at the mount root — the facet rooms
/// (`by-date/`, `by-kind/`) render as its subdirectories now
/// (docs/kurji.md seam 4: they're views, and views live under `kurji/`).
pub const KURJI_ROOT_INO: u64 = KURJI_BIT | 1;
/// Its name there — and, since docs/kurji.md seam 5, the slepau's name
/// too. The mount's door never moved.
pub const KURJI_NAME: &str = "kurji";

/// What this room calls itself in a log line.
const WHO: &str = "dock";

/// Every queued birth's resource starts with this; the spool's own minted
/// name finishes it, so two photos never coalesce into one line.
const RESOURCE_PREFIX: &str = "media/dock/";

/// Is this inode the kurji room's to answer?
pub fn in_room(ino: u64) -> bool {
	matches!(room::route_bit(ino), Some(room::Bit::Kurji))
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

	/// What the last answer actually cost on the wire, and hasn't been
	/// counted yet. One, unless the door paged — or none at all, when the
	/// courier answered out of its own backoff without dialling anybody.
	/// That is the honest number, and the one the gates assert.
	fn asked(&mut self) -> u64 { 1 }
}

/// The real counter: kurji's own paged view and its blob door, through
/// the courier's errand desk.
pub struct NodeCounter {
	errands: Errands,
	/// What the room has already been told about.
	counted: u64,
}

impl NodeCounter {
	/// A counter with a courier of its own — a one-shot process's shape.
	/// The mount shares one: [`Self::with_courier`].
	pub fn new(kurji: Config, token: Option<String>) -> std::io::Result<Self> {
		Ok(Self::with_courier(Courier::spawn(kurji, None, token)?))
	}

	pub fn with_courier(courier: Courier) -> Self {
		Self {
			errands: Errands::new(WHO, courier),
			counted: 0,
		}
	}
}

/// One errand's answer, narrowed to the shape the asker wanted. A wire
/// that answers the wrong thing is a wire that failed.
fn one<T>(got: Ask<Landed>, pick: impl FnOnce(Landed) -> Option<T>) -> Ask<T> {
	match got {
		Ask::Answered(landed) => match pick(landed) {
			Some(v) => Ask::Answered(v),
			None => Ask::Failed("the wire answered the wrong thing".into()),
		},
		Ask::Wait => Ask::Wait,
		Ask::Failed(why) => Ask::Failed(why),
	}
}

impl Counter for NodeCounter {
	fn records(&mut self, wait: bool) -> Ask<Vec<Record>> {
		one(
			self.errands.errand(Fetch::Records, wait),
			|landed| match landed {
				Landed::Records(rows) => Some(rows),
				_ => None,
			},
		)
	}

	fn blob(&mut self, hex: &str) -> Ask<Option<Vec<u8>>> {
		one(
			self.errands.errand(Fetch::Blob(hex.into()), true),
			|landed| match landed {
				Landed::Blob(bytes) => Some(bytes),
				_ => None,
			},
		)
	}

	fn views(&mut self, wait: bool) -> Ask<Vec<wire::ViewMeta>> {
		one(
			self.errands.errand(Fetch::Views, wait),
			|landed| match landed {
				Landed::Views(v) => Some(v),
				_ => None,
			},
		)
	}

	fn view_records(&mut self, id: &str, wait: bool) -> Ask<wire::Listing> {
		one(
			self.errands.errand(Fetch::ViewRecords(id.into()), wait),
			|landed| match landed {
				Landed::ViewRecords(l) => Some(l),
				_ => None,
			},
		)
	}

	fn asked(&mut self) -> u64 {
		let all = self.errands.calls();
		let new = all.saturating_sub(self.counted);
		self.counted = all;
		new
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

impl Line for Birth {
	/// A birth is nothing but its bytes and the name to hang on them.
	fn spool(&self) -> Option<&str> { Some(&self.spool) }
}

/// The dock's write queue — [`SpooledQueue`]'s, with a birth for a line.
pub(crate) type DockQueue = SpooledQueue<Birth>;

/// The dock drainer's inbox.
pub(crate) type Wake = queue::Wake<Birth>;

impl DockQueue {
	/// `data` is dacru's data dir: `dock-journal/` and `dock-spool/` under
	/// it. `quota` bounds the journal — pressure refuses new births
	/// visibly (`ENOSPC`), never trims.
	pub fn open(data: &Path, quota: Option<u64>) -> std::io::Result<Self> {
		SpooledQueue::open_in(
			paths::dock_journal(data),
			paths::dock_spool(data),
			quota,
			RESOURCE_PREFIX,
		)
	}

	/// A birth, in one hold of the queue: the bytes spooled (fsync'd), then
	/// the line naming them journaled.
	pub fn push_birth(
		&mut self,
		bytes: &[u8],
		name: &str,
		mime: &str,
		blake3: &str,
	) -> std::io::Result<String> {
		let (_upload, op_id) = self.push_spooled(bytes, mime, |upload| Birth {
			name: name.to_owned(),
			mime: mime.to_owned(),
			size: upload.size,
			blake3: blake3.to_owned(),
			spool: upload.file.clone(),
		})?;
		Ok(op_id)
	}

	/// Every queued birth, oldest first — the tests read the journal back.
	#[cfg(test)]
	pub fn births(&self) -> Vec<Birth> { self.queued() }
}

/// **One try per pass, and no ladder inside it.** The journal is this
/// lane's retry: a line that didn't land is still on disk, and the pass
/// backs off (5 s, doubling, capped at a minute) and goes again with a
/// token that may by then be fresh. Climbing a ladder *inside* a drain
/// would only hold the queue behind a node that has already said "slow
/// down".
const ONE_TRY: RetryPolicy = RetryPolicy {
	tries: 1,
	start: Duration::from_secs(1),
	retry_429: false,
};

/// The dock's half of a drain: the gallery's own drop door, streaming.
pub(crate) struct Dock {
	cfg: Config,
	token: watch::Receiver<Option<String>>,
	asked: AtomicU64,
}

impl Dock {
	pub fn new(cfg: Config, token: watch::Receiver<Option<String>>) -> Self {
		Self {
			cfg,
			token,
			asked: AtomicU64::new(0),
		}
	}
}

impl Carry for Dock {
	const WHO: &'static str = WHO;

	type Item = Birth;

	/// The photo, **streamed off the spool** — [`client::media::post_file`],
	/// the same door and the same disposition header the web's own
	/// drag-and-drop uses, with the file left where it is and only a range
	/// of it on the wire (R3/P5: the dock used to read the whole thing into
	/// memory, under the queue's lock, while every syscall in the room
	/// waited on that lock).
	///
	/// Bytes that aren't there any more (a swept spool, a wiped disk) are a
	/// refusal, not a wire failure: a retry can never find them.
	async fn send(&self, birth: &Birth, spool: Option<&Path>) -> Result<Reply, String> {
		let Some(path) = spool else {
			return Ok(Reply::Refused("its bytes aren't named any more".into()));
		};
		let token = self.token.borrow().clone();
		let mut auth = media::Auth::new(token.unwrap_or_default(), None);
		let arrival = media::Arrival {
			path,
			name: &birth.name,
			album: "",
			size: birth.size,
			mime: &birth.mime,
		};
		self.asked.fetch_add(1, Ordering::SeqCst);
		match media::post_file(&self.cfg, &mut auth, None, &arrival, &ONE_TRY).await {
			Ok(record) => Ok(Reply::Done { id: record.id }),
			Err(media::Nope::Refused(why)) => Ok(Reply::Refused(why)),
			// Nobody answered, or nobody is signed in here any more: either
			// way the photo waits. Offline is a slower drain, and a session
			// that ran out is a login away — never a lost drop.
			Err(media::Nope::Wire(why) | media::Nope::SignedOut(why)) => Err(why),
		}
	}

	fn asked(&self) -> u64 { self.asked.swap(0, Ordering::SeqCst) }
}

/// The drainer, as the courier spawns it.
pub(crate) async fn drain(
	inbox: UnboundedReceiver<Wake>,
	cfg: Config,
	token: watch::Receiver<Option<String>>,
) {
	queue::drain(inbox, Dock::new(cfg, token)).await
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
	mint: Mint,
	/// Who holds which clean name, per directory: the room's own flat
	/// listing, and every directory the views tier renders. Fed
	/// **created-ascending**, which is what makes the answer survive a
	/// remount (R17).
	claims: Claims<u64>,
	known: HashMap<u64, Known>,
	rows: Vec<(String, u64)>,
	by_name: HashMap<String, u64>,
	fresh: Option<Instant>,
	/// Which local inode each queued birth will name when it acks.
	queued_ino: HashMap<String, u64>,
	/// Open write buffers — a file being dropped in, and the bound on what
	/// they may hold together.
	bufs: Hold,
	/// Opened (read) files, each held open for as long as it is (P5).
	opened: room::Opened,
	calls: u64,

	// ── the views tier: `kurji/<view>/` (docs/kurji.md seam 4, second
	// half) ─────────────────────────────────────────────────────────
	/// The asker's own views, keyed by id — small, and refreshed whole.
	views: HashMap<String, ViewEntry>,
	/// The dirname each view wears at `kurji/`'s own top level → its id.
	/// Sibling views sharing a name wear the clash suffix
	/// ([`naming::suffixed`]); a name a real record or a facet room already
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
	/// What the last answer was made of ([`shape_of`]) — an answer that
	/// says the same thing as the one already rendered is stamped fresh
	/// and nothing is rebuilt (P5).
	shape: Option<[u8; 32]>,
	/// Whether the last content refresh was the honest whole
	/// (`docs/kurji.md`'s rule: never a plausible subset, silently).
	complete: bool,
	/// Why not, when it wasn't — lanli down, or not configured at all.
	reason: Option<String>,
	/// The room's own home view ([`wire::ViewMeta::root`]). Rendered like
	/// any other view; the difference is that the single-view collapse
	/// never counts it, because that blend is for a lone view a person
	/// *made* (`docs/dacru.md`, the views tier).
	root: bool,
	/// The record ids the last rendering placed, whatever the layout.
	/// [`KurjiRoom::learn`] keeps a record one of these names: the room's
	/// record table is one table, and a view's members need not be on the
	/// counter's flat listing (this node's own shelf is smaller than the
	/// household's library) — pruning to the flat listing alone used to
	/// leave the view naming inodes it no longer knew (R26).
	members: HashSet<String>,
}

/// One directory the views tier minted: a view's own root, or a group
/// subdirectory under it. Never a real record's own dir — those don't
/// exist; a member is always a plain row in one of these.
#[derive(Default)]
struct Dir {
	rows: Vec<(String, u64, bool)>,
	by_name: HashMap<String, u64>,
}

/// One member of a view, worked out once: which directory it lands in,
/// which inode it wears, and what the clash rule needs to name it.
struct Placed {
	dir: u64,
	ino: u64,
	base: String,
	id: String,
	created: u64,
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
			mint: Mint::new(room::Bit::Kurji),
			claims: Claims::new(),
			known: HashMap::new(),
			rows: Vec::new(),
			by_name: HashMap::new(),
			fresh: None,
			queued_ino: HashMap::new(),
			bufs: Hold::new(HOLD),
			opened: room::Opened::new(),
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

	/// How many requests the wire made on this room's behalf — the drainer's
	/// included, since it spends them carrying this room's writes.
	pub fn wire_calls(&self) -> u64 { self.calls }

	/// What the last answer cost, folded into the room's count.
	fn counted(&mut self) { self.calls += self.wire.asked(); }

	/// Bytes the (shared) cache holds — zero until somebody actually opens
	/// something, which is the crawler rule made assertable.
	pub fn cached_bytes(&self) -> u64 { self.cache.lock_ok().used() }

	/// Births still on their way home — the grey check's number.
	pub fn pending_count(&self) -> usize { self.queue.lock_ok().pending_count() }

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
			room::is_placeholder(&self.cache, k.b3.as_deref(), self.bufs.holds(ino))
		})
	}

	/// Drops the listing's freshness — the nudge a resource ping gives.
	pub fn forget(&mut self) { self.fresh = None; }

	/// Drains the dock now and folds in what settled. The explicit verb a
	/// one-shot consumer uses; never a syscall's.
	pub fn drain(&mut self) -> usize {
		if let Some(courier) = &self.courier {
			courier.drain_dock(room::DRAIN_PATIENCE);
		}
		self.settle()
	}

	/// What the drainer settled since the last syscall, folded in: a
	/// landed birth names its record; a refused one leaves the room, and
	/// the counter's truth returns on the next listing.
	fn settle(&mut self) -> usize {
		let (settled, requests) = self.queue.lock_ok().take_settled();
		self.calls += requests;
		let n = settled.len();
		for fold in room::settle(WHO, &mut self.queued_ino, settled) {
			match fold {
				Fold::Landed { ino, id, .. } => {
					if let Some(ino) = ino {
						if let Some(k) = self.known.get_mut(&ino) {
							k.id = Some(id.clone());
						}
						self.mint.names(&id, ino);
					}
				},
				Fold::Gone { ino, .. } => {
					if let Some(ino) = ino {
						self.forget_birth(ino);
					}
				},
			}
		}
		n
	}

	/// A birth that will never land: its row goes, and the next listing is
	/// the truth.
	fn forget_birth(&mut self, ino: u64) {
		if let Some(k) = self.known.remove(&ino) {
			self.by_name.remove(&k.name);
			self.rows.retain(|(_, i)| *i != ino);
		}
		self.bufs.forget(ino);
		self.opened.remove(&ino);
	}

	// ── the projection ─────────────────────────────────────────────────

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
			// An open write buffer is the size's truth until release commits
			// it, so a refused release leaves the entry as it was
			size: self.bufs.size(ino).unwrap_or(k.size),
			mtime_ns: k.mtime_ns,
		})
	}

	/// The counter's answer, folded in.
	///
	/// Names are settled by the one clash rule ([`Claims`]), fed
	/// **created-ascending**: the earliest-created record keeps the clean
	/// name and every later one wears its id before the extension. That
	/// order is why the answer survives a remount — it used to be
	/// first-seen-wins over a listing the counter hands over newest-first,
	/// so which photo `IMG_1234.jpg` meant could quietly swap when the
	/// mount came back up (R17).
	fn learn(&mut self, records: Vec<Record>) {
		let live: HashSet<&str> = records.iter().map(|r| r.id.as_str()).collect();
		// The births still on their way are the earliest incumbents here:
		// their row is already a file under somebody's hand, and a name must
		// not move under it. They hold their claim under a key of their own
		// until an ack gives them the node's.
		let mut unborn: Vec<(u64, String)> = self
			.known
			.iter()
			.filter(|(_, k)| k.id.is_none())
			.map(|(ino, k)| (*ino, k.name.clone()))
			.collect();
		unborn.sort();
		// **R25** — the window between a birth's ack reaching the queue and
		// this room folding it in. The counter can list the new record before
		// [`Self::settle`] has said which inode it names, and the merge then
		// minted a *second* inode for it: two rows for one photo, and the
		// first inode a ghost for the rest of the session. Content is the
		// identity, so the arriving record adopts the inode its own bytes
		// already have.
		let mut adopted: HashSet<u64> = HashSet::new();
		for r in &records {
			let Some(hex) = r.meta.b3.as_deref() else {
				continue;
			};
			if self.mint.known(&r.id).is_some() {
				continue;
			}
			let mine = unborn.iter().map(|(ino, _)| *ino).find(|ino| {
				!adopted.contains(ino)
					&& self.known.get(ino).and_then(|k| k.b3.as_deref()) == Some(hex)
			});
			if let Some(ino) = mine {
				self.mint.names(&r.id, ino);
				adopted.insert(ino);
			}
		}
		// A birth that just became a record holds its name under the record's
		// id from here, not under the claim it was carrying
		let mut members: Vec<(String, String)> = unborn
			.iter()
			.filter(|(ino, _)| !adopted.contains(ino))
			.map(|(ino, name)| (pending_key(*ino), name.clone()))
			.collect();
		let mut ordered: Vec<&Record> = records.iter().collect();
		// Created-ascending, ties broken by id so the order is total — two
		// photos really can share a second
		ordered.sort_by(|a, b| a.created.cmp(&b.created).then_with(|| a.id.cmp(&b.id)));
		members.extend(
			ordered
				.iter()
				.map(|r| (r.id.clone(), file_name(&r.name, &r.id))),
		);
		let named: HashMap<String, String> = self
			.claims
			.relist(&KURJI_ROOT_INO, &members, Mode::Ext)
			.into_iter()
			.collect();
		// A record the counter no longer lists — and no rendered view still
		// names — is gone from the room. Its inode stays reserved for the
		// session, so an open fd never lands on somebody else's photo — and
		// a handle already open keeps reading (POSIX): the bytes are cached,
		// and only `release` lets them go.
		//
		// **R26** — the flat listing alone is not the room's whole record
		// table: a view's members are placed in `known` too
		// ([`Self::build_view`]), and a member the flat listing doesn't
		// carry — the household's library is bigger than this node's own
		// shelf — is still a name the room serves. Pruning it left every
		// view lookup for that member `ENOENT` while the view went on
		// listing it, until the view's shape happened to change.
		let gone: Vec<u64> = self
			.known
			.iter()
			.filter(|(ino, k)| {
				k.id.as_deref().is_some_and(|id| {
					!live.contains(id) && !self.views.values().any(|v| v.members.contains(id))
				}) && !self.bufs.holds(**ino)
			})
			.map(|(ino, _)| *ino)
			.collect();
		for ino in gone {
			self.known.remove(&ino);
		}
		// The listing keeps the counter's own order; only the *names* come
		// from the created-ascending pass above
		let mut rows = Vec::with_capacity(records.len() + unborn.len());
		for r in &records {
			let ino = self.mint.of(&r.id);
			let name = named
				.get(&r.id)
				.cloned()
				.unwrap_or_else(|| file_name(&r.name, &r.id));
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
		for (ino, _) in &unborn {
			// One that landed in this very merge is a record now, not a birth
			if let Some(k) = self.known.get(ino).filter(|k| k.id.is_none()) {
				rows.push((k.name.clone(), *ino));
			}
		}
		self.by_name = rows.iter().map(|(n, i)| (n.clone(), *i)).collect();
		self.rows = rows;
		self.fresh = Some(Instant::now());
	}

	/// The room's listing, up the shared ladder ([`room::rung`]): fresh, or
	/// held and refreshed behind the answer, or — never held — asked for
	/// now, bounded.
	fn listing(&mut self) -> Result<(), i32> {
		let rung = room::rung(self.fresh, room::freshness());
		if rung == room::Rung::Serve {
			return Ok(());
		}
		let cold = rung == room::Rung::Wait;
		match self.wire.records(cold) {
			Ask::Answered(records) => {
				self.counted();
				// What the drainer settled goes in *before* the counter's
				// answer merges: a birth whose ack is still sitting in the
				// queue would otherwise be met here as a stranger (R25)
				self.settle();
				self.learn(records);
				Ok(())
			},
			// Still on its way. Cold, that's `EAGAIN` — the fetch keeps
			// going and the next `ls` finds it; held, what's here answers
			Ask::Wait if cold => Err(libc::EAGAIN),
			Ask::Wait => Ok(()),
			Ask::Failed(why) => {
				self.counted();
				if cold {
					return Err(room::eio(WHO, why));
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

	/// One page of a directory's rows — `want` bounds it, and the whole
	/// listing is just the widest page (P3: the kernel pages a big
	/// directory by offset, and this room used to clone all of it per page).
	fn page(&mut self, ino: u64, from: usize, want: usize) -> Result<Vec<Entry>, i32> {
		self.settle();
		if ino == KURJI_ROOT_INO {
			self.listing()?;
			let from = from.min(self.rows.len());
			let to = from.saturating_add(want).min(self.rows.len());
			return Ok(
				self.rows[from..to]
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
			let Some(dir) = self.dirs.get(&ino) else {
				return Ok(Vec::new());
			};
			let from = from.min(dir.rows.len());
			let to = from.saturating_add(want).min(dir.rows.len());
			return Ok(
				dir.rows[from..to]
					.iter()
					.map(|(name, ino, is_dir)| Entry {
						name: name.clone(),
						ino: *ino,
						is_dir: *is_dir,
					})
					.collect(),
			);
		}
		Err(libc::ENOTDIR)
	}

	/// `readdir`, whole — the convenience for a one-shot consumer, which is
	/// what the talebox `it` suite is when it drives this room without a
	/// kernel. The room's own root is flat; a view (or one of its group
	/// subdirectories) answers what [`Self::ensure_view_content`] built.
	/// The kernel's own answer is [`Room::readdir`], a page at a time; this
	/// one is not on its way out.
	pub fn readdir(&mut self, ino: u64) -> Result<Vec<Entry>, i32> {
		self.page(ino, 0, usize::MAX)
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
			if self.bufs.holds(ino) {
				return Ok(());
			}
			log::warn!(
				"dock: {} is already on your node — the counter sells no rewrite, only a \
				 new photo.",
				k.name
			);
			return Err(libc::EPERM);
		}
		if self.bufs.holds(ino) {
			return Ok(());
		}
		// A record whose bytes predate the blob store has a size and no
		// payload to give
		let hex = k.b3.clone().ok_or(libc::ENODATA)?;
		let path = self.fault(&hex)?;
		self.opened.insert(ino, path);
		Ok(())
	}

	/// The payload behind a hash, into the shared cache — a hit costs
	/// nothing, a miss is one bounded ask.
	fn fault(&mut self, hex: &str) -> Result<PathBuf, i32> {
		let Self {
			cache, wire, calls, ..
		} = self;
		room::fault_in(cache, WHO, hex, || blob(wire, calls, hex))
	}

	/// `read`: offset + size out of the open buffer, or out of the payload
	/// `open()` faulted in. **Never a fetch of its own** — a read on a
	/// placeholder nobody opened is `EBADF` ([`room::no_crawling`]),
	/// because the want list comes from a human gesture and not from a
	/// crawler. A cache that moved under an open file is refaulted once:
	/// that gesture already happened.
	pub fn read(&mut self, ino: u64, offset: u64, size: u32) -> Result<Vec<u8>, i32> {
		if let Some(text) = self.texts.get(&ino) {
			return Ok(room::slice(text, offset, size));
		}
		if let Some(bytes) = self.bufs.read(ino, offset, size) {
			return Ok(bytes);
		}
		// The dock's own policy, and the one place the four rooms differ on
		// purpose: the others fault an unopened read in, this one refuses it
		if !self.opened.contains_key(&ino) {
			return Err(room::no_crawling().unwrap_err());
		}
		// An open handle keeps reading even if the gallery deleted the record
		// (POSIX): the bytes are cached, and the hash is only what a re-fault
		// would need if the cache moved under us
		let hex = self.known.get(&ino).and_then(|k| k.b3.clone());
		let Self {
			cache,
			wire,
			calls,
			opened,
			..
		} = self;
		room::read_open(opened, ino, offset, size, || match &hex {
			Some(hex) => room::fault_in(cache, WHO, hex, || blob(wire, calls, hex)),
			None => Err(libc::EIO),
		})
	}

	// ── the write syscalls: births, and nothing else ───────────────────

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
		room::check_name(name)?;
		// Best effort: a cold counter still takes a drop (offline births
		// are the point of the spool)
		self.listing().ok();
		if let Some(ino) = self.by_name.get(name).copied() {
			if self.bufs.holds(ino) {
				return Err(libc::EEXIST);
			}
			log::warn!(
				"dock: {name} is already on your node — drop it under another name, or \
				 change it in the gallery."
			);
			return Err(libc::EPERM);
		}
		let ino = self.mint.alloc();
		self.known.insert(ino, Known {
			id: None,
			name: name.into(),
			size: 0,
			mtime_ns: clock::now_ns(),
			b3: None,
			mime: String::new(),
		});
		self.by_name.insert(name.into(), ino);
		self.rows.push((name.into(), ino));
		self.bufs.start(ino);
		self.meta_of(ino).ok_or(libc::EIO)
	}

	/// `truncate` (setattr's size) — belongs to an open write buffer;
	/// resizing a record's bytes in place isn't a thing the counter sells.
	pub fn truncate(&mut self, ino: u64, size: u64) -> Result<(), i32> {
		self.bufs.truncate(ino, size)
	}

	/// `write` — into the open buffer; the wire sees nothing until the
	/// last close.
	pub fn write(&mut self, ino: u64, offset: u64, data: &[u8]) -> Result<u32, i32> {
		self.bufs.write(ino, offset, data)
	}

	/// `release` — the last close, and the commit: a closed write buffer
	/// spools its bytes and journals the line naming them, and the syscall
	/// answers there. The drainer takes it from there; reads just drop
	/// their handle, and the bytes stay cached.
	pub fn release(&mut self, ino: u64) -> Result<(), i32> {
		self.settle();
		self.opened.remove(&ino);
		let Some(buf) = self.bufs.take(ino) else {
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
			.lock_ok()
			.push_birth(&buf, &name, &mime, &hex)
			.map_err(|err| room::wont_land(WHO, "save the photo", err));
		let op_id = match pushed {
			Ok(op_id) => op_id,
			Err(errno) => {
				// A line that won't land leaves no half-born row behind
				self.forget_birth(ino);
				return Err(errno);
			},
		};
		self.queued_ino.insert(op_id, ino);
		if let Some(k) = self.known.get_mut(&ino) {
			k.size = size;
			k.mtime_ns = clock::now_ns();
			k.b3 = Some(hex.clone());
		}
		// The bytes are ours already — a re-open reads locally, best effort
		room::land(&self.cache, WHO, &hex, &buf).ok();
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
		let rung = room::rung(self.views_fresh, room::freshness());
		if rung == room::Rung::Serve {
			return Ok(());
		}
		let cold = rung == room::Rung::Wait;
		let mut list = match self.wire.views(cold) {
			Ask::Answered(list) => {
				self.counted();
				list
			},
			Ask::Wait if cold => return Err(libc::EAGAIN),
			Ask::Wait => return Ok(()),
			Ask::Failed(why) => {
				self.counted();
				if cold {
					return Err(room::eio(WHO, why));
				}
				log::debug!("dock: a views refresh didn't land ({why}); serving what's here.");
				return Ok(());
			},
		};
		// Created-ascending, like the records: the view that was made first
		// keeps the clean dirname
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
				None => self.mint.alloc(),
			};
			self.dir_owner.insert(root_ino, v.id.clone());
			self.dirs.entry(root_ino).or_default();
			let entry = self.views.entry(v.id.clone()).or_insert_with(|| ViewEntry {
				name: v.name.clone(),
				layout: v.layout.clone(),
				root_ino,
				fresh: None,
				shape: None,
				complete: true,
				reason: None,
				root: v.root,
				members: HashSet::new(),
			});
			entry.name = v.name.clone();
			entry.layout = v.layout.clone();
			entry.root = v.root;
			let dirname = if taken.contains(&v.name) {
				naming::suffixed(&v.name, &v.id, true)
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
	/// any group subdirectory) forgets its content, its synthetic files
	/// and the names it held. The member inodes stay reserved for the
	/// session — [`Self::learn`]'s own rule for a record the counter stops
	/// listing, applied here to a view instead.
	///
	/// **R18** — this used to drop `texts` by *directory* inode, and texts
	/// are keyed by the inode of the dot-file itself. So it dropped
	/// nothing: a deleted view's `.librarian` and `.status` went on
	/// answering for the rest of the mount, and `dot_ino_of` never shrank.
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
			self.claims.forget(&ino);
			// The dot-files are keyed by their own inode, not the dir's
			let dots: Vec<(u64, String)> = self
				.dot_ino_of
				.keys()
				.filter(|(at, _)| *at == ino)
				.cloned()
				.collect();
			for key in dots {
				if let Some(dot) = self.dot_ino_of.remove(&key) {
					self.texts.remove(&dot);
				}
			}
			self.texts.remove(&ino);
		}
		self.group_ino_of.retain(|(vid, _), _| vid != id);
	}

	/// A view's own content — its root's rows and every group
	/// subdirectory's — fetched once per [`room::FRESH`] window, the same
	/// held-or-wait shape [`Self::listing`] gives the flat room.
	/// `dir_ino` may be the view's own root or one of its group
	/// subdirectories; either refreshes the whole view, since one paged
	/// walk answers both at once.
	fn ensure_view_content(&mut self, dir_ino: u64) -> Result<(), i32> {
		let Some(id) = self.dir_owner.get(&dir_ino).cloned() else {
			return Ok(());
		};
		let fresh = self.views.get(&id).and_then(|e| e.fresh);
		let rung = room::rung(fresh, room::freshness());
		if rung == room::Rung::Serve {
			return Ok(());
		}
		let cold = rung == room::Rung::Wait;
		let listing = match self.wire.view_records(&id, cold) {
			Ask::Answered(l) => {
				self.counted();
				l
			},
			Ask::Wait if cold => return Err(libc::EAGAIN),
			Ask::Wait => return Ok(()),
			Ask::Failed(why) => {
				self.counted();
				if cold {
					return Err(room::eio(WHO, why));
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
	/// the status line. Member inodes come from the *same* mint the flat
	/// room shares: a photo opened through a view is the identical open
	/// the flat listing would have served.
	///
	/// An answer that says exactly what the last one said rebuilds nothing
	/// (P5): a view being browsed re-fetches every ten seconds, and
	/// re-minting every row, group and text each time is work nobody asked
	/// for.
	fn build_view(&mut self, id: &str, listing: wire::Listing) {
		let Some((name, layout, root_ino)) = self
			.views
			.get(id)
			.map(|e| (e.name.clone(), e.layout.clone(), e.root_ino))
		else {
			return;
		};
		let shape = shape_of(&listing);
		if self.views.get(id).and_then(|e| e.shape) == Some(shape) {
			if let Some(e) = self.views.get_mut(id) {
				e.fresh = Some(Instant::now());
			}
			return;
		}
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
		// A tree layout's boxes come first: every member's landing box has to
		// exist — and have its stable inode — before a member can be placed
		// in it. Every other shape groups one level as it walks the listing
		// (below).
		let tree = matches!(layout.shape, wire::Shape::Tree);
		let (tree_boxes, lived) = if tree {
			tree_shape(&listing)
		} else {
			(Vec::new(), HashMap::new())
		};
		let mut box_ino: HashMap<String, u64> = HashMap::new();
		for b in &tree_boxes {
			box_ino.insert(b.key.clone(), self.group_dir_ino(id, &b.key));
		}
		// `(parent dir ino, child dir ino, key, label)` — a tree's rendered
		// edges, in chain order.
		let edges: Vec<(u64, u64, &str, &str)> = tree_boxes
			.iter()
			.map(|b| {
				let parent = if b.parent.is_empty() {
					root_ino
				} else {
					box_ino[&b.parent]
				};
				(parent, box_ino[&b.key], b.key.as_str(), b.label.as_str())
			})
			.collect();
		// Every member's inode, its base name and which directory it lands
		// in — worked out once, so the clash rule can be handed each
		// directory's whole membership at once (which is what frees the name
		// of a member that left).
		let numbered = matches!(layout.name, wire::NameScheme::Datetime);
		let mut placed: Vec<Placed> = Vec::with_capacity(listing.records.len());
		for r in &listing.records {
			let member_ino = self.mint.of(&r.id);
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
			if tree {
				// A tree member lands in every box its own paths name, and in
				// *each* of them once (a second machine saying the same folder
				// name is the same box, not a second row). A record no place
				// names — or one that only sits directly under a machine — is
				// a loose cell at the view root, beside the boxes.
				match lived.get(&r.id) {
					Some(keys) => {
						for key in keys {
							placed.push(Placed {
								dir: box_ino[key],
								ino: member_ino,
								base: base.clone(),
								id: r.id.clone(),
								created: r.created,
							});
						}
					},
					None => placed.push(Placed {
						dir: root_ino,
						ino: member_ino,
						base,
						id: r.id.clone(),
						created: r.created,
					}),
				}
				continue;
			}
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
			placed.push(Placed {
				dir: target,
				ino: member_ino,
				base,
				id: r.id.clone(),
				created: r.created,
			});
		}
		// A record the node listed twice is one row here
		let mut seen: HashSet<(u64, String)> = HashSet::new();
		placed.retain(|p| seen.insert((p.dir, p.id.clone())));
		// One directory at a time, its members **created-ascending** (R17's
		// rule, and for the same reason): `Given` names clash by id — the
		// chunk room's suffix — and `Datetime` names by a plain `_2`, `_3`,
		// because two different photos can genuinely share a timestamp and a
		// number says that plainer than another proquint would
		// (`docs/kurji.md`: "collisions taking `_2` before the extension").
		//
		// A tree names *every* directory it renders, boxes included: relist
		// wipes a directory's claims down to this listing's members, so the
		// loop below visits the root and every box, empty ones included —
		// that is what frees the name of a box or member that left.
		let mode = if numbered { Mode::Numbered } else { Mode::Ext };
		let mut names: HashMap<(u64, String), String> = HashMap::new();
		let mut dirs: Vec<u64> = placed.iter().map(|p| p.dir).collect();
		dirs.push(root_ino);
		dirs.extend(
			edges
				.iter()
				.flat_map(|(parent, child, _, _)| [*parent, *child]),
		);
		dirs.sort_unstable();
		dirs.dedup();
		for dir_ino in dirs {
			let mut members: Vec<&Placed> =
				placed.iter().filter(|p| p.dir == dir_ino).collect();
			members.sort_by(|a, b| a.created.cmp(&b.created).then_with(|| a.id.cmp(&b.id)));
			let members: Vec<(String, String)> = members
				.into_iter()
				.map(|p| (p.id.clone(), p.base.clone()))
				.collect();
			names.extend(
				self
					.claims
					.relist(&dir_ino, &members, mode)
					.into_iter()
					.map(|(id, name)| ((dir_ino, id), name)),
			);
		}
		// …and a tree's boxes after its files, because the two are one
		// namespace on a filesystem: a box that clashes wears a plain `_2`
		// (`Mode::Numbered`'s word, the one `Datetime` already uses for two
		// photos that genuinely share a timestamp) while a record keeps the
		// clean name its own file has. A box has no proquint of its own; its
		// claim id is the chain it stands for, which is stable across a
		// remount the way a record's id is.
		let mut box_names: HashMap<(u64, String), String> = HashMap::new();
		for (parent, _, key, label) in &edges {
			let name = self
				.claims
				.place(parent, label, &format!("dir:{key}"), Mode::Numbered);
			box_names.insert((*parent, key.to_string()), name);
		}
		// …and the rows themselves: a tree's boxes first, in chain order,
		// then its members in the listing's own order. Every other shape
		// pushed its group dirs while it walked the listing (above), so this
		// is a no-op for them.
		for (parent, child, key, _) in &edges {
			let name = box_names[&(*parent, key.to_string())].clone();
			let dir = self.dirs.entry(*parent).or_default();
			dir.by_name.insert(name.clone(), *child);
			dir.rows.push((name, *child, true));
		}
		for p in &placed {
			let name = names
				.get(&(p.dir, p.id.clone()))
				.cloned()
				.unwrap_or_else(|| p.base.clone());
			let dir = self.dirs.entry(p.dir).or_default();
			dir.by_name.insert(name.clone(), p.ino);
			dir.rows.push((name, p.ino, false));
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
			e.shape = Some(shape);
			e.complete = listing.complete;
			e.reason = listing.reason;
			// What this rendering holds — the P5 skip above leaves it alone,
			// because an answer that says the same thing places the same ids.
			e.members = listing.records.iter().map(|r| r.id.clone()).collect();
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
		let ino = self.mint.alloc();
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
		let ino = self.mint.alloc();
		self.dot_ino_of.insert((dir_ino, name.to_string()), ino);
		ino
	}

	/// The lone view whose members also answer at `kurji/`'s own top — the
	/// single-view collapse (`docs/kurji.md`: "with exactly one view,
	/// `kurji/` *is* that view"). `None` unless there is exactly one view
	/// **and it is not the room's home view**: the collapse is an
	/// affordance for a lone view a person made, and the home view is
	/// minted for every owner whether or not anyone chose it. Blending it
	/// would turn `kurji/`'s top into the library's members — the whole
	/// corpus, attic included — for any household that merely deleted the
	/// starters, and the root's own meaning would then depend on which
	/// views had been deleted (`docs/dacru.md`, the views tier).
	fn collapse_root(&self) -> Option<u64> {
		let mut views = self.views.values();
		let lone = views.next()?;
		if views.next().is_some() || lone.root {
			return None;
		}
		Some(lone.root_ino)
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
		if let Some(root_ino) = self.collapse_root() {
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
		if let Some(root_ino) = self.collapse_root() {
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

impl Room for KurjiRoom {
	fn attr(&mut self, ino: u64) -> Result<Meta, i32> { KurjiRoom::attr(self, ino) }

	fn lookup(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		KurjiRoom::lookup(self, parent, name)
	}

	fn readdir(&mut self, ino: u64, from: i64) -> Result<Vec<Entry>, i32> {
		self.page(ino, from.max(0) as usize, room::PAGE)
	}

	/// A birth's write-open is the one the room already holds; `trunc` is
	/// nothing to it, because a record's bytes are never rewritten.
	fn open(&mut self, ino: u64, write: bool, trunc: bool) -> Result<(), i32> {
		KurjiRoom::open(self, ino, write, trunc)
	}

	fn read(&mut self, ino: u64, offset: u64, size: u32) -> Result<Vec<u8>, i32> {
		KurjiRoom::read(self, ino, offset, size)
	}

	/// A birth's last close is the dock's cue to send, and it sends on its
	/// own queue — so there is nothing here for the mount to carry.
	fn release(&mut self, ino: u64) -> Result<Option<Action>, i32> {
		KurjiRoom::release(self, ino).map(|()| None)
	}

	fn badges(&self, ino: u64) -> Badges {
		Badges {
			id: self.id_of(ino),
			pending: self.is_pending(ino),
			placeholder: self.is_placeholder(ino),
		}
	}

	fn create(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		KurjiRoom::create(self, parent, name)
	}

	/// Not `EROFS`: the dock takes writes, just never this one.
	fn mkdir(&mut self, parent: u64, name: &str) -> Result<Meta, i32> {
		KurjiRoom::mkdir(self, parent, name)
	}

	/// The other half of [`Self::mkdir`]'s refusal, and `EPERM` for the
	/// same reason: there are no folders here to take away. The trait's
	/// default would say `EROFS` — "not here" — and the dock takes
	/// writes, so that would be the wrong sentence.
	fn rmdir(&mut self, _parent: u64, _name: &str) -> Result<(), i32> { Err(libc::EPERM) }

	fn unlink(&mut self, parent: u64, name: &str) -> Result<(), i32> {
		KurjiRoom::unlink(self, parent, name)
	}

	/// A record's name is the counter's, and renaming it here would be a
	/// mutation the counter doesn't sell — rename it in the gallery. A view
	/// directory is the same refusal for a different reason: a view renders
	/// a query, it doesn't take a drop-in by `mv` (that's the fence's own
	/// verb, `docs/kurji.md`, not wired to this room yet).
	fn rename(
		&mut self,
		parent: u64,
		_name: &str,
		new_parent: u64,
		_new_name: &str,
	) -> Result<(), i32> {
		if self.is_view_dir(parent) || self.is_view_dir(new_parent) {
			log::info!(
				"dock: a view renders a query — it doesn't take a drop-in by `mv` yet. \
				 Move the file in your own tree; the view picks it up if it matches."
			);
		}
		Err(libc::EPERM)
	}

	fn truncate(&mut self, ino: u64, size: u64) -> Result<(), i32> {
		KurjiRoom::truncate(self, ino, size)
	}

	fn write(&mut self, ino: u64, offset: u64, data: &[u8]) -> Result<u32, i32> {
		KurjiRoom::write(self, ino, offset, data)
	}
}

/// The bytes behind a hash, off the wire — what [`room::fault_in`] asks
/// for on a cache miss. A wait isn't an answer, so it costs nothing.
fn blob(wire: &mut Box<dyn Counter>, calls: &mut u64, hex: &str) -> Result<Vec<u8>, i32> {
	match wire.blob(hex) {
		Ask::Answered(Some(bytes)) => {
			*calls += wire.asked();
			Ok(bytes)
		},
		Ask::Answered(None) => {
			*calls += wire.asked();
			Err(libc::ENODATA)
		},
		Ask::Wait => Err(libc::EAGAIN),
		Ask::Failed(why) => {
			*calls += wire.asked();
			Err(room::eio(WHO, why))
		},
	}
}

/// The claim a birth holds until the node names it. Never a record id: a
/// record id is a pair of proquints, and this has a digit in it.
fn pending_key(ino: u64) -> String { format!("pending_{ino}") }

/// What a view's answer is made of — its members, their names, sizes and
/// dates, and the honesty line. Two answers with the same shape render
/// identically, so the second one costs nothing (P5). Streamed, never
/// buffered: a fifty-thousand-member view must not build a two-megabyte
/// string to find out it hasn't changed.
fn shape_of(listing: &wire::Listing) -> [u8; 32] {
	let mut h = blake3::Hasher::new();
	for r in &listing.records {
		h.update(r.id.as_bytes());
		h.update(b"\t");
		h.update(r.name.as_bytes());
		h.update(b"\t");
		h.update(&r.meta.size.to_le_bytes());
		h.update(&r.mtime_ns().to_le_bytes());
		h.update(r.meta.mime.as_bytes());
		h.update(r.meta.b3.as_deref().unwrap_or("").as_bytes());
		// Where it lives is part of the shape: a tree layout's boxes are
		// built from these, and a record that only moved folders says the
		// same id, name, size and date as before.
		for path in &r.paths {
			h.update(path.as_bytes());
			h.update(b"\x1f");
		}
		h.update(b"\n");
	}
	h.update(&[listing.complete as u8]);
	h.update(listing.reason.as_deref().unwrap_or("").as_bytes());
	*h.finalize().as_bytes()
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
		// Item 5's own shape: the mount draws it, and the why line says
		// what it draws rather than apologising for a layout it can't.
		wire::Shape::Tree => "a tree of folders, merged by name".to_string(),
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
/// - a shape this build can't draw ([`wire::Shape::Unknown`]) draws
///   **flat**, the server's own rule for a layout it can't read. A render
///   is never worth an `EIO`.
fn group_key(shape: &wire::Shape, r: &Record) -> Option<String> {
	match shape {
		wire::Shape::Flat | wire::Shape::Unknown => None,
		wire::Shape::ByDate => {
			let (y, m, ..) = clock::civil(r.mtime_ns() / 1_000_000_000);
			Some(format!("{y:04}_{m:02}"))
		},
		// The record's own kind word, in the facet's eight
		// (`Record::kind_word`) — the same call the `kind` filter matches
		// by, so a `by-kind` view's buckets and its membership can never
		// mean different things by "document".
		wire::Shape::ByKind => Some(r.kind_word().to_string()),
		wire::Shape::ByPerson | wire::Shape::GroupBy(_) => Some("ungrouped".to_string()),
		// A tree is not one level of grouping at all: it is laid out from
		// the members' own `paths` ([`tree_shape`]), and never asks this
		// key — one directory per name chain, not one bucket per view.
		wire::Shape::Tree => None,
	}
}

/// One place path read, in the web's own reading (`web/apps/kurji/
/// tree.js`'s `place_of`): the folder segments between the machine and
/// the leaf. `hosts/<machine>/…/<leaf>` is the documented shape; anything
/// else is read as a plain path rather than refused, since dropping a
/// real place would be the one thing a tree may not do.
///
/// `None` names **no folder at all** — a record directly under a machine
/// has nowhere to be but beside the boxes, at the view root.
fn place_dirs(path: &str) -> Option<Vec<&str>> {
	let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
	if segs.len() < 2 {
		return None;
	}
	let base = if segs[0] == "hosts" { 2 } else { 0 };
	let end = segs.len() - 1;
	if end <= base {
		return None;
	}
	Some(segs[base..end].to_vec())
}

/// A folder name as a directory name: the leaf, no control characters,
/// never a dot-name — [`file_name`]'s own sanitizing, with the box's key
/// standing in where a record would wear its id. A folder name off the
/// wire must never reach a path raw, the same rule `kind_word` keeps for
/// a bucket.
fn dir_name(name: &str, key: &str) -> String {
	file_name(
		name,
		naming::truncate_bytes(&key.replace('/', "-"), naming::NAME_CAP),
	)
}

/// One box of a tree layout, as the room needs to draw it: the chain of
/// folder names it stands for, its label, and the box it hangs inside —
/// `""` is the view root.
struct TreeBox {
	/// The lowercased chain of folder names — the box's identity, never
	/// its spelling. A box's inode hangs off this key, so the same box
	/// keeps its inode across a refresh — the dock's rule for every
	/// directory it mints — and the key itself is stable across a remount,
	/// the way a record's id is.
	key: String,
	/// The first real spelling the page named, sanitized like a record's
	/// own filename ([`dir_name`]).
	label: String,
	/// The `key` of the box this one renders inside; `""` = the view root.
	parent: String,
}

/// A tree layout, folded off the page's own `paths` — the mount's half of
/// `web/apps/kurji/tree.js`, the same rules and none of its arithmetic:
/// no `MAX_DEPTH`, no `MAX_BOXES`, no `FOLD_UNDER`, no `MAX_ACROSS`. Those
/// are grid render choices that deliberately fold members away to fit a
/// screen; a mount that hid a member would be lying about the corpus.
///
/// - **Folders merge by name, not by path.** A box is keyed by the
///   lowercased *chain* of folder names, so three machines' `Downloads`
///   are one box; the first real spelling the page names wins the label,
///   so `DCIM` stays `DCIM`.
/// - **A record lives everywhere it lives.** A record whose paths name two
///   chains is a member of both boxes — one row per box, one record: the
///   same inode wherever it lands, like a hardlink, because that is what
///   it is.
/// - **A corridor is skipped.** A box holding nothing directly and forking
///   nowhere is a step on the way, not a place: its child takes its slot,
///   all the way down to the first box that holds something or forks.
/// - **No place, or a place directly under a machine, is loose** — the
///   view root holds it, beside the boxes.
///
/// The web also *lifts* a lone top box (everything on screen is already
/// inside it) and folds small boxes back into cells; the mount draws every
/// box, because unlike the grid it has room to — and the name of the
/// folder things live in is not screen furniture. A member is never hidden
/// and no box is ever nameless.
///
/// Answers the boxes — sorted by `(parent, key)`, so a refresh names them
/// in the same order — and, per record id, the box keys it lives in (key
/// order). An id absent from the map is loose.
fn tree_shape(listing: &wire::Listing) -> (Vec<TreeBox>, HashMap<String, Vec<String>>) {
	/// A node before any corridor is skipped: what it holds directly, and
	/// what hangs under it.
	#[derive(Default)]
	struct Node {
		label: String,
		kids: BTreeSet<String>,
		own: Vec<String>,
	}
	let mut nodes: HashMap<String, Node> = HashMap::new();
	let mut roots: BTreeSet<String> = BTreeSet::new();
	let mut lived: HashMap<String, Vec<String>> = HashMap::new();
	for r in &listing.records {
		// One cell per box: two paths that fold to the same chain of names
		// are one box, however many disks say so.
		let mut chains: BTreeSet<String> = BTreeSet::new();
		for path in &r.paths {
			let Some(dirs) = place_dirs(path) else {
				continue;
			};
			let mut parent = String::new();
			for dir in dirs {
				let mut key = parent.clone();
				if !key.is_empty() {
					key.push('/');
				}
				key.push_str(&dir.to_lowercase());
				nodes.entry(key.clone()).or_insert_with(|| Node {
					label: dir_name(dir, &key),
					..Node::default()
				});
				if parent.is_empty() {
					roots.insert(key.clone());
				} else {
					nodes
						.entry(parent.clone())
						.or_default()
						.kids
						.insert(key.clone());
				}
				parent = key;
			}
			chains.insert(parent);
		}
		for chain in &chains {
			nodes
				.entry(chain.clone())
				.or_default()
				.own
				.push(r.id.clone());
		}
		if !chains.is_empty() {
			lived.insert(r.id.clone(), chains.into_iter().collect());
		}
	}
	// A corridor holds nothing and forks nowhere: its child takes its slot,
	// all the way to the first box that holds something or forks.
	let land = |key: &str| -> String {
		let mut at = key.to_string();
		loop {
			let node = &nodes[&at];
			if !node.own.is_empty() || node.kids.len() != 1 {
				return at;
			}
			at = node.kids.iter().next().expect("one kid").clone();
		}
	};
	// …and every member lands in whatever box its own chain landed in.
	for keys in lived.values_mut() {
		for key in keys.iter_mut() {
			*key = land(key);
		}
		keys.sort();
		keys.dedup();
	}
	let mut boxes: Vec<TreeBox> = Vec::new();
	for child in &roots {
		boxes.push(TreeBox {
			key: land(child),
			label: String::new(),
			parent: String::new(),
		});
	}
	for (key, node) in &nodes {
		if land(key) != *key {
			// A corridor: a step on the way, never a box of its own.
			continue;
		}
		for child in &node.kids {
			boxes.push(TreeBox {
				key: land(child),
				label: String::new(),
				parent: key.clone(),
			});
		}
	}
	for b in boxes.iter_mut() {
		b.label = nodes[&b.key].label.clone();
	}
	boxes.sort_by(|a, b| (&a.parent, &a.key).cmp(&(&b.parent, &b.key)));
	boxes.dedup_by(|a, b| a.parent == b.parent && a.key == b.key);
	(boxes, lived)
}

/// `2024_08_01_12_01_01.jpg` — the `Datetime` name scheme
/// (`docs/kurji.md`, "Filenames"): the moment a person means (taken,
/// falling back to created — [`Record::mtime_ns`]'s own rule), extension
/// always kept. The calendar is [`clock::civil`]'s, which is where this
/// crate's one copy of Hinnant's algorithm lives.
fn datetime_name(ts_ns: u64, given: &str) -> String {
	let (y, m, d, hh, mm, ss) = clock::civil(ts_ns / 1_000_000_000);
	let stem = format!("{y:04}_{m:02}_{d:02}_{hh:02}_{mm:02}_{ss:02}");
	match given.rsplit_once('.') {
		Some((_, ext)) if !ext.is_empty() => format!("{stem}.{ext}"),
		_ => stem,
	}
}

/// A record's name as a filename: the leaf, no control characters, never
/// a path and never a dot-name, capped at [`naming::NAME_CAP`] bytes. A
/// record nobody named degrades to its id — the chunk room's rule for an
/// empty ref, and `.by-id/`'s spelling.
///
/// The dock's own, because "what does the counter call this" is the
/// dock's question; the *clash* half of it is [`naming`]'s, shared with
/// the notes room (D3).
fn file_name(name: &str, id: &str) -> String {
	let leaf = name.rsplit(['/', '\\']).next().unwrap_or("");
	let cleaned: String = leaf.trim().chars().filter(|c| !c.is_control()).collect();
	let cleaned = naming::truncate_bytes(cleaned.trim(), naming::NAME_CAP);
	if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
		return id.to_string();
	}
	cleaned.to_string()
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
			paths: Vec::new(),
		}
	}

	/// A record that says where it lives — the `paths` a `tree` layout's
	/// paged rows carry (`client::counter::Record`), in the page's own
	/// shape: empty for a record no tree names.
	fn record_at(
		id: &str,
		name: &str,
		bytes: &[u8],
		created: u64,
		paths: &[&str],
	) -> Record {
		Record {
			paths: paths.iter().map(|p| p.to_string()).collect(),
			..record(id, name, bytes, created)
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

	/// [`room_with_views`] with a flat listing too — the shape R26 is
	/// about: a view whose members are not all on the counter's own
	/// listing (the household's library is bigger than this node's shelf).
	fn room_with_views_and_records(
		test: &str,
		records: Vec<Record>,
		views: Vec<wire::ViewMeta>,
		view_pages: HashMap<String, wire::Listing>,
	) -> Room {
		let dir = TmpDir::new("dacru_dock", test);
		let cache = Arc::new(Mutex::new(
			BlobCache::open(dir.join("blobs"), 1 << 20).expect("a blob cache dir"),
		));
		let wire = FakeCounter {
			records,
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
			root: false,
		}
	}

	/// [`view_meta`] for the room's own home view — `library`.
	fn home_meta(id: &str, created: u64) -> wire::ViewMeta {
		let mut meta = view_meta(
			id,
			"library",
			wire::Shape::Flat,
			wire::NameScheme::Given,
			created,
		);
		meta.root = true;
		meta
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

	/// **The ruling** — a view is a question, and the flat room's floor is
	/// the **home view's** own page: everything the person owns that the
	/// box can describe, the attic included. A counter-only listing leaves
	/// the attic off, and the floor must not be that.
	///
	/// Red as written: this wire's counter-only set is `lake.jpg` alone,
	/// while its home view's page carries `attic.jpg` too (bytes with no
	/// question — the attic), and the flat room still answers `ENOENT` for
	/// the attic.
	#[test]
	fn the_flat_room_renders_the_home_views_answer_attic_included() {
		let lake = record("babab_dabab", "lake.jpg", LAKE, 2);
		let attic = record("kolab_domur", "attic.jpg", CABIN, 1);
		let dir = TmpDir::new("dacru_dock", "home_attic");
		let cache = Arc::new(Mutex::new(
			BlobCache::open(dir.join("blobs"), 1 << 20).expect("a blob cache dir"),
		));
		let wire = FakeCounter {
			// What the counter-only listing answers: what's on the counter,
			// and nothing off it.
			records: vec![lake.clone()],
			blobs: [(hex_of(LAKE), LAKE.to_vec()), (hex_of(CABIN), CABIN.to_vec())]
				.into_iter()
				.collect(),
			views: vec![home_meta("babab_babab", 0)],
			view_pages: [(
				"babab_babab".to_string(),
				complete(vec![lake, attic]),
			)]
			.into_iter()
			.collect(),
			..Default::default()
		};
		let mut room =
			KurjiRoom::with_wire(Box::new(wire), None, cache, dir.path(), None).unwrap();
		let attic = room
			.lookup(KURJI_ROOT_INO, "attic.jpg")
			.expect("the home view's page holds the attic");
		room.open(attic.ino, false, false).unwrap();
		assert_eq!(
			room.read(attic.ino, 0, 64).unwrap(),
			CABIN,
			"and the attic's bytes read behind it"
		);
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

	/// Two photos with one name: the **earliest-created** one keeps it, the
	/// later one wears its id — the chunk room's clash rule, per device.
	///
	/// *Changed deliberately (R17).* It used to be first-seen-wins over a
	/// listing the counter hands over newest-first, so the clean name went
	/// to whichever photo the wire happened to mention first. The suffix
	/// now follows creation order instead, which is a fact about the
	/// photos rather than about the listing — see the remount test below
	/// for why that matters.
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
		// The listing keeps the counter's own order; only the names moved
		assert_eq!(rows.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), [
			"IMG_1234_babab_dabab.jpg",
			"IMG_1234.jpg",
			"lusab_babad"
		]);
		// The incumbent keeps resolving to the same photo across a refresh
		let first = r.lookup(KURJI_ROOT_INO, "IMG_1234.jpg").unwrap().ino;
		r.forget();
		assert_eq!(r.lookup(KURJI_ROOT_INO, "IMG_1234.jpg").unwrap().ino, first);
		assert_eq!(
			r.id_of(first).as_deref(),
			Some("kolab_domur"),
			"the one made first holds the clean name"
		);
	}

	/// **R17** — the same photos, the same names, whichever order the wire
	/// hands them over.
	///
	/// The clash rule used to be first-seen-wins, and the counter's own
	/// listing is newest-first, so a mount that came back up while a *newer*
	/// photo happened to page in first gave that one the clean name — and
	/// `IMG_1234.jpg` silently meant a different photo than it had that
	/// morning. Names come off creation order now: a fact about the photos,
	/// not about the listing.
	#[test]
	fn a_remount_never_swaps_which_photo_a_clean_name_means() {
		let older = record("babab_dabab", "IMG_1234.jpg", LAKE, 100);
		let newer = record("kolab_domur", "IMG_1234.jpg", CABIN, 200);
		// One mount hears about them newest-first, the next oldest-first
		let mut names = Vec::new();
		for (nth, records) in [vec![newer.clone(), older.clone()], vec![
			older.clone(),
			newer.clone(),
		]]
		.into_iter()
		.enumerate()
		{
			let mut r = room_with(&format!("remount{nth}"), records, &[], 0, 0, 1 << 20, None);
			let clean = r.lookup(KURJI_ROOT_INO, "IMG_1234.jpg").expect("the name");
			names.push(r.id_of(clean.ino).expect("a record behind it"));
			// …and the other one is reachable under its suffixed name
			assert!(
				r.lookup(KURJI_ROOT_INO, "IMG_1234_kolab_domur.jpg").is_ok(),
				"the later photo wears its id"
			);
		}
		assert_eq!(
			names[0], names[1],
			"a remount must not change which photo a clean name means"
		);
		assert_eq!(names[0], "babab_dabab", "the one made first keeps it");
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
		r.room.fresh = Some(room::soft_stale(room::FRESH));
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
		r.room.bufs.set_hold(64);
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
		assert_eq!(
			file_name(&"a".repeat(300), "babab_dabab").len(),
			naming::NAME_CAP
		);
		// The clash suffix goes before the extension, and still fits
		assert_eq!(
			naming::suffixed("lake.jpg", "babab_dabab", true),
			"lake_babab_dabab.jpg"
		);
		assert_eq!(
			naming::suffixed("README", "babab_dabab", true),
			"README_babab_dabab"
		);
		assert_eq!(
			naming::suffixed("babab_dabab", "babab_dabab", true),
			"babab_dabab"
		);
		let long = naming::suffixed(
			&format!("{}.jpg", "a".repeat(naming::NAME_CAP - 4)),
			"babab_dabab",
			true,
		);
		assert!(long.len() <= naming::NAME_CAP && long.ends_with("_babab_dabab.jpg"));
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

	/// The room's own home view is rendered like any other — `kurji/library/`
	/// — but it never collapses into `kurji/`'s own top: the collapse is an
	/// affordance for a lone view a person *made*, and the home view is
	/// minted for every owner whether or not anyone chose it. With the
	/// starters deleted it is the only view left, and the root stays the
	/// root: `library/` is a row, and the library's members — here the
	/// whole corpus — are not blended in (`docs/dacru.md`, the views tier).
	#[test]
	fn the_home_view_renders_and_never_collapses_the_root_into_itself() {
		let mut pages = HashMap::new();
		pages.insert("babab_babab".to_string(), complete(two_records()));
		let mut r = room_with_views("home_only", vec![home_meta("babab_babab", 0)], pages);

		let dir = r
			.room
			.root_view_lookup("library")
			.expect("the home view's own dir");
		assert!(dir.is_dir);
		let rows = r.room.readdir(dir.ino).expect("its own listing");
		let names: HashSet<&str> = rows.iter().map(|e| e.name.as_str()).collect();
		assert!(names.contains("lake.jpg") && names.contains("cabin.png"));

		// The bare form is not the home view's: the collapse never fires
		// for it, so nothing of the library sits at `kurji/`'s own top.
		assert_eq!(
			r.room.root_view_lookup("lake.jpg"),
			Err(libc::ENOENT),
			"the room's floor is not the person's one view"
		);
		let root_rows = r.room.root_view_rows().unwrap();
		assert!(
			root_rows.iter().any(|e| e.name == "library" && e.is_dir),
			"the dir is still listed: {root_rows:?}"
		);
		assert!(
			!root_rows.iter().any(|e| e.name == "lake.jpg"),
			"and no member is blended into the root: {root_rows:?}"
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

	/// A layout this build can't draw — anything a newer Talebox knows —
	/// renders **flat** and says so, and never takes the tier down with it:
	/// a render is not worth an `EIO` for every view in `kurji/`. The shape
	/// comes off the wire the way the counter sends it, so this pins the
	/// whole path, not just the enum.
	#[test]
	fn an_unknown_layout_renders_flat_never_eio() {
		let unknown: wire::ViewMeta = serde_json::from_str(
			r#"{"id":"babab_dabab","name":"trip","owner":"john","membership":{},
			    "layout":{"shape":"constellation","name":"given"},"fence":{},"created":1}"#,
		)
		.expect("a layout this build can't draw still reads");
		assert_eq!(unknown.layout.shape, wire::Shape::Unknown);
		let mut pages = HashMap::new();
		pages.insert("babab_dabab".to_string(), complete(two_records()));
		let mut r = room_with_views("unknown_shape", vec![unknown], pages);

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

	/// **Item 5's mount half: a `tree` layout renders as real directories.**
	/// Folders merge by *name*, never by path — three machines'
	/// `Downloads` are one box — and a record whose paths name two folders
	/// is one file in each box: the same inode wherever it lands, like a
	/// hardlink, because it is one record. What no folder names sits beside
	/// the boxes at the view root, never hidden.
	#[test]
	fn a_tree_view_merges_boxes_by_name_across_machines() {
		let view = view_meta(
			"babab_dabab",
			"library",
			wire::Shape::Tree,
			wire::NameScheme::Given,
			0,
		);
		let records = vec![
			record_at("aaaaa_aaaaa", "a.bin", b"a", 0, &[
				"hosts/desktop/Downloads/a.bin",
				"hosts/laptop/downloads/a.bin",
				"hosts/phone/Download/a.bin",
				"hosts/laptop/Documents/copy.bin",
			]),
			record_at("bbbbb_bbbbb", "b.bin", b"b", 1, &[
				"hosts/laptop/Documents/b.bin",
			]),
			record_at("ccccc_ccccc", "dropped.bin", b"c", 2, &[]),
			record_at("ddddd_ddddd", "loose.bin", b"d", 3, &[
				"hosts/laptop/loose.bin",
			]),
			// A record that has a box *and* a place directly under a
			// machine: the box answers, and the machine root is not a cell —
			// there is no folder there to be one.
			record_at("eeeee_eeeee", "e.bin", b"e", 4, &[
				"hosts/laptop/Downloads/e.bin",
				"hosts/laptop/e.bin",
			]),
		];
		let mut pages = HashMap::new();
		pages.insert("babab_dabab".to_string(), complete(records));
		let mut r = room_with_views("tree_merge", vec![view], pages);
		let root = r.room.root_view_lookup("library").unwrap();
		let rows = r.room.readdir(root.ino).unwrap();
		let names: Vec<&str> = rows.iter().map(|e| e.name.as_str()).collect();
		assert!(names.contains(&"Downloads") && names.contains(&"Documents"));
		assert!(names.contains(&"dropped.bin") && names.contains(&"loose.bin"));
		assert!(names.contains(&VIEW_LIBRARIAN) && names.contains(&VIEW_STATUS));
		assert!(
			!names.contains(&"e.bin"),
			"a place under the machine is not a box: {names:?}"
		);

		let dirs: HashMap<&str, u64> = rows
			.iter()
			.filter(|e| e.is_dir)
			.map(|e| (e.name.as_str(), e.ino))
			.collect();
		let downloads = r.room.readdir(dirs["Downloads"]).unwrap();
		assert_eq!(
			downloads
				.iter()
				.map(|e| (e.name.as_str(), e.is_dir))
				.collect::<Vec<_>>(),
			[("a.bin", false), ("e.bin", false)],
			"three machines, one box, one cell per record"
		);
		let documents = r.room.readdir(dirs["Documents"]).unwrap();
		assert_eq!(
			documents
				.iter()
				.map(|e| (e.name.as_str(), e.is_dir))
				.collect::<Vec<_>>(),
			[("a.bin", false), ("b.bin", false)],
			"nothing nests here, so no box appears; a record wears its own \
			 name, not the path's leaf"
		);
		// One record in two folders: the same inode in both.
		let a = downloads.iter().find(|e| e.name == "a.bin").unwrap().ino;
		let copy = documents.iter().find(|e| e.name == "a.bin").unwrap().ino;
		assert_eq!(a, copy, "one record, two boxes, the same file");
		assert_eq!(r.room.id_of(a).as_deref(), Some("aaaaa_aaaaa"));

		// The librarian says what it draws instead of apologising for it.
		let librarian = r.room.lookup(root.ino, VIEW_LIBRARIAN).unwrap();
		r.room.open(librarian.ino, false, false).unwrap();
		let text = String::from_utf8(r.room.read(librarian.ino, 0, 4096).unwrap()).unwrap();
		assert!(text.contains("tree of folders"), "{text}");
		assert!(!text.contains("can't draw"), "{text}");
	}

	/// A tree's boxes nest by folder name, and a **corridor** — a folder
	/// holding nothing directly and forking nowhere — is a step on the
	/// way, not a place: its child takes its slot. Two boxes that land
	/// with one name are two boxes (the web draws two frames beside each
	/// other; a filesystem can't), and the second wears a plain `_2`.
	#[test]
	fn a_tree_view_nests_and_skips_corridors() {
		let view = view_meta(
			"babab_dabab",
			"library",
			wire::Shape::Tree,
			wire::NameScheme::Given,
			0,
		);
		let records = vec![
			record_at("aaaaa_aaaaa", "deep.bin", b"a", 0, &[
				"hosts/m/one/two/deep.bin",
			]),
			record_at("bbbbb_bbbbb", "b.bin", b"b", 1, &["hosts/m/other/b.bin"]),
			record_at("ccccc_ccccc", "u.bin", b"c", 2, &[
				"hosts/m/three/two/u.bin",
			]),
		];
		let mut pages = HashMap::new();
		pages.insert("babab_dabab".to_string(), complete(records));
		let mut r = room_with_views("tree_nest", vec![view], pages);
		let root = r.room.root_view_lookup("library").unwrap();
		let rows = r.room.readdir(root.ino).unwrap();
		assert_eq!(
			rows
				.iter()
				.filter(|e| e.is_dir)
				.map(|e| e.name.as_str())
				.collect::<Vec<_>>(),
			["two", "other", "two_2"],
			"the corridor `one` is skipped, and the clash wears a number: {rows:?}"
		);
		assert_eq!(
			r.room.lookup(root.ino, "one"),
			Err(libc::ENOENT),
			"a step on the way is not a place"
		);
		let two = rows.iter().find(|e| e.name == "two").unwrap();
		let two_2 = rows.iter().find(|e| e.name == "two_2").unwrap();
		assert_eq!(
			r.room
				.readdir(two.ino)
				.unwrap()
				.iter()
				.map(|e| e.name.as_str())
				.collect::<Vec<_>>(),
			["deep.bin"]
		);
		assert_eq!(
			r.room
				.readdir(two_2.ino)
				.unwrap()
				.iter()
				.map(|e| e.name.as_str())
				.collect::<Vec<_>>(),
			["u.bin"],
			"two boxes, one name: neither is dropped"
		);
	}

	/// A tree's boxes keep their inodes across a refresh — the key is
	/// `(view id, chain)`, the same promise a group subdirectory has, and
	/// the reason an open fd on `library/Documents/` survives the answer
	/// being rebuilt with one more member in it.
	#[test]
	fn a_tree_view_keeps_its_box_inodes_across_a_refresh() {
		let view = view_meta(
			"babab_dabab",
			"library",
			wire::Shape::Tree,
			wire::NameScheme::Given,
			0,
		);
		let one = vec![record_at("aaaaa_aaaaa", "a.bin", b"a", 0, &[
			"hosts/m/Documents/a.bin",
		])];
		let mut pages = HashMap::new();
		pages.insert("babab_dabab".to_string(), complete(one));
		let mut r = room_with_views("tree_stable", vec![view.clone()], pages.clone());
		let root = r.room.root_view_lookup("library").unwrap();
		let before = r.room.readdir(root.ino).unwrap();
		let docs = before.iter().find(|e| e.name == "Documents").unwrap().ino;
		let member = r.room.readdir(docs).unwrap()[0].ino;

		// The answer changes — one more member — and comes back
		let mut two = pages;
		two.insert(
			"babab_dabab".to_string(),
			complete(vec![
				record_at("aaaaa_aaaaa", "a.bin", b"a", 0, &[
					"hosts/m/Documents/a.bin",
				]),
				record_at("bbbbb_bbbbb", "b.bin", b"b", 1, &[
					"hosts/m/Documents/b.bin",
				]),
			]),
		);
		r.room.wire = Box::new(FakeCounter {
			views: vec![view],
			view_pages: two,
			..Default::default()
		});
		if let Some(e) = r.room.views.get_mut("babab_dabab") {
			e.fresh = Some(room::soft_stale(room::FRESH));
		}
		let after = r.room.readdir(root.ino).unwrap();
		assert_eq!(
			after.iter().find(|e| e.name == "Documents").unwrap().ino,
			docs,
			"the same box, the same inode"
		);
		assert_eq!(
			r.room
				.readdir(docs)
				.unwrap()
				.iter()
				.map(|e| e.name.as_str())
				.collect::<Vec<_>>(),
			["a.bin", "b.bin"],
			"and the new member is in it"
		);
		assert_eq!(
			r.room.readdir(docs).unwrap()[0].ino,
			member,
			"no row moved where an fd was"
		);
	}

	/// **R26** — the room's record table is *one* table: the counter's flat
	/// listing and every rendered view write to it. A member the flat
	/// listing doesn't carry (the household's library is bigger than this
	/// node's own shelf) must not lose its metadata when the flat listing
	/// refreshes: the view still names its inode, and a `stat` under the
	/// view must go on answering.
	#[test]
	fn a_view_member_the_flat_listing_lacks_keeps_answering() {
		let view = view_meta(
			"babab_dabab",
			"library",
			wire::Shape::Tree,
			wire::NameScheme::Given,
			0,
		);
		let here = record_at("aaaaa_aaaaa", "here.bin", b"a", 0, &["hosts/m/here.bin"]);
		let away = record_at("bbbbb_bbbbb", "away.bin", b"b", 1, &[
			"hosts/rubendl/home/rubend/screens/away.bin",
		]);
		let mut pages = HashMap::new();
		pages.insert(
			"babab_dabab".to_string(),
			complete(vec![here.clone(), away.clone()]),
		);
		let mut r =
			room_with_views_and_records("view_off_counter", vec![here], vec![view], pages);
		let root = r.room.root_view_lookup("library").unwrap();
		let rows = r.room.readdir(root.ino).unwrap();
		let screens = rows.iter().find(|e| e.name == "screens").unwrap().ino;
		let before = r.room.lookup(screens, "away.bin").unwrap();
		assert_eq!(before.size, b"b".len() as u64);
		assert_eq!(r.room.id_of(before.ino).as_deref(), Some("bbbbb_bbbbb"));

		// The counter's own listing refreshes — and it holds only the
		// record this node's shelf carries.
		let flat = r.room.readdir(KURJI_ROOT_INO).expect("a cold flat listing");
		assert_eq!(flat.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), [
			"here.bin"
		]);

		// The member that lives elsewhere in the family still answers —
		// same size, same id — and so does the view root's loose member.
		let after = r.room.lookup(screens, "away.bin").unwrap();
		assert_eq!(after.size, before.size);
		assert_eq!(
			r.room.attr(before.ino).map(|m| m.size).ok(),
			Some(before.size)
		);
		assert!(r.room.lookup(root.ino, "here.bin").is_ok());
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
		// …and the same refusal through the trait `fs.rs` dispatches
		assert_eq!(
			room::Room::rename(&mut r.room, dir.ino, "lake.jpg", dir.ino, "b.jpg"),
			Err(libc::EPERM)
		);
		// `rmdir kurji/<view>` too: the dock takes writes, so its refusals
		// are `EPERM` ("not that gesture"), never the trait's `EROFS`.
		assert_eq!(
			room::Room::rmdir(&mut r.room, KURJI_ROOT_INO, "wedding"),
			Err(libc::EPERM)
		);
		assert_eq!(
			room::Room::rmdir(&mut r.room, dir.ino, "sub"),
			Err(libc::EPERM)
		);
	}

	/// **R18** — a view that goes away leaves nothing behind.
	///
	/// `forget_view` dropped `texts` by *directory* inode, and a
	/// `.librarian` is keyed by its own inode: so it dropped nothing. A
	/// deleted view's dot-files went on answering for the rest of the
	/// mount, and `dot_ino_of` never shrank.
	#[test]
	fn a_deleted_view_leaves_nothing_behind() {
		let wedding = view_meta(
			"babab_dabab",
			"wedding",
			wire::Shape::Flat,
			wire::NameScheme::Given,
			0,
		);
		let mut pages = HashMap::new();
		pages.insert("babab_dabab".to_string(), complete(two_records()));
		let mut r = room_with_views("forget_view", vec![wedding], pages);
		let dir = r.room.root_view_lookup("wedding").expect("the view");
		let librarian = r
			.room
			.lookup(dir.ino, VIEW_LIBRARIAN)
			.expect(".librarian is a real file");
		r.room.open(librarian.ino, false, false).unwrap();
		assert!(!r.room.read(librarian.ino, 0, 4096).unwrap().is_empty());

		// The gallery deletes the view; the next refresh says so
		r.room.wire = Box::new(FakeCounter::default());
		r.room.views_fresh = None;
		assert_eq!(
			r.room.root_view_lookup("wedding"),
			Err(libc::ENOENT),
			"the view is gone"
		);
		assert_eq!(r.room.attr(dir.ino), Err(libc::ENOENT), "…and its dir");
		assert_eq!(
			r.room.attr(librarian.ino),
			Err(libc::ENOENT),
			"…and no ghost .librarian answers forever"
		);
		assert_eq!(r.room.read(librarian.ino, 0, 4096), Err(libc::EBADF));
		assert!(r.room.texts.is_empty(), "nothing left in the texts table");
		assert!(
			r.room.dot_ino_of.is_empty(),
			"nor in the dot-inode table it was minting into"
		);
	}

	/// **R25** — a record that arrives before its own ack is still one
	/// photo.
	///
	/// The counter can list a birth the node has just taken before the
	/// drainer's ack has been folded into this room. The merge used to meet
	/// it as a stranger and mint a *second* inode: two rows for one photo,
	/// and the inode an open fd was holding a ghost for the rest of the
	/// session. Content is the identity.
	#[test]
	fn a_record_that_arrives_before_its_own_ack_is_still_one_photo() {
		let mut r = room_with("learn_settle", vec![], &[], 0, 0, 1 << 20, None);
		r.readdir(KURJI_ROOT_INO).unwrap();
		let meta = r.create(KURJI_ROOT_INO, "new.png").expect("a birth starts");
		r.write(meta.ino, 0, b"fresh bytes").unwrap();
		r.release(meta.ino).expect("the last close commits");

		// The node took it and the counter lists it — before the ack lands
		r.room.wire = Box::new(FakeCounter {
			records: vec![record("rusab_gutov", "new.png", b"fresh bytes", 9)],
			..Default::default()
		});
		r.forget();
		let rows = r.readdir(KURJI_ROOT_INO).unwrap();
		assert_eq!(rows.len(), 1, "one photo, one row: {rows:?}");
		assert_eq!(
			rows[0].name, "new.png",
			"and it keeps the name it was given"
		);
		assert_eq!(
			rows[0].ino, meta.ino,
			"…under the inode an open fd already has"
		);
		assert_eq!(r.id_of(meta.ino).as_deref(), Some("rusab_gutov"));
	}

	/// An open fd keeps reading a record the gallery deleted (POSIX). The
	/// bytes are cached and the handle is a promise; it used to turn
	/// `EBADF` the moment the counter stopped listing the record, so a copy
	/// halfway through a photo failed with the file still open.
	#[test]
	fn an_open_photo_keeps_reading_after_the_gallery_deletes_it() {
		let mut r = room_with(
			"deleted_open",
			two_records(),
			&[LAKE, CABIN],
			0,
			0,
			1 << 20,
			None,
		);
		let lake = r.lookup(KURJI_ROOT_INO, "lake.jpg").unwrap();
		r.open(lake.ino, false, false).unwrap();
		assert_eq!(r.read(lake.ino, 0, 64).unwrap(), LAKE);

		// The gallery takes it off the counter while the file is open
		r.room.wire = Box::new(FakeCounter {
			records: vec![record("kolab_domur", "cabin.png", CABIN, 1_600_000_000)],
			..Default::default()
		});
		r.forget();
		assert_eq!(
			r.lookup(KURJI_ROOT_INO, "lake.jpg"),
			Err(libc::ENOENT),
			"gone from the room"
		);
		assert_eq!(
			r.read(lake.ino, 4, 4).unwrap(),
			&LAKE[4..8],
			"the handle reads on"
		);
		r.release(lake.ino).unwrap();
		assert_eq!(
			r.read(lake.ino, 0, 64),
			Err(libc::EBADF),
			"and only the last close ends it"
		);
	}

	/// The tree room's sweep race, ported to the dock (D2): a birth spools
	/// its bytes and then journals the line naming them, while the drainer
	/// — ending a pass on its own thread — sweeps the spool to what queued
	/// lines name. A sweep between the two took the bytes of a file that
	/// was about to be named. The two are one hold of the queue: the sweep
	/// waits.
	#[test]
	fn a_sweep_between_the_spool_and_the_line_cant_take_a_birth() {
		let mut r = room_with("dock_sweep_race", vec![], &[], 0, 0, 1 << 20, None);
		let queue = r.room.queue.clone();
		r.room.queue.lock().unwrap().between_spool_and_line = Some(Box::new(move || {
			// The drainer, on its thread, sweeps now — and is given ample time
			let q = queue.clone();
			std::thread::spawn(move || q.lock().unwrap().sweep_spool());
			std::thread::sleep(Duration::from_millis(300));
		}));
		let meta = r.create(KURJI_ROOT_INO, "new.png").unwrap();
		r.write(meta.ino, 0, b"fresh bytes").unwrap();
		assert_eq!(r.release(meta.ino), Ok(()));
		let queue = r.room.queue.lock().unwrap();
		assert_eq!(
			queue.spooled(),
			1,
			"the bytes about to be named survive the sweep"
		);
		assert_eq!(queue.pending_count(), 1);
	}

	/// **R3 at the room's own door.** Every syscall here begins with
	/// `settle()`, which takes the queue's lock — and the drainer used to
	/// hold that lock for the whole of a `read` of the spooled photo. A
	/// gigabyte on a slow disk froze `stat`, `ls` and `open` under
	/// `kurji/` until it finished. The bytes never touch the lock now: the
	/// drainer takes it to learn a path and streams from the file.
	///
	/// A real concurrency test: the birth is genuinely on the wire — a door
	/// that accepted the dial and never answers — while the stats below run.
	#[test]
	fn a_birth_on_its_way_never_freezes_the_room() {
		// A node that accepts and never answers: the pass is in flight for
		// as long as this test cares to look
		let door = Door::stalled();
		let courier = Courier::spawn(door.config(), None, Some("t".into()))
			.expect("a courier")
			.with_patience(Duration::from_millis(200));
		let mut r = room_with(
			"drain_vs_syscall",
			vec![],
			&[],
			0,
			0,
			1 << 20,
			Some(courier),
		);
		let meta = r.create(KURJI_ROOT_INO, "big.png").unwrap();
		r.write(meta.ino, 0, &vec![7u8; 256 * 1024]).unwrap();
		r.release(meta.ino)
			.expect("the close commits and nudges the dock");

		// The dial happens on the courier's thread: wait on the door's own
		// signal — it accepted the connection, so the birth is *on the wire*
		// — rather than on a clock.
		assert!(
			until(Duration::from_secs(10), || door.stalls() > 0),
			"the birth is on the wire"
		);

		// Every syscall here begins with `settle()`, which takes the queue's
		// lock — and the drainer is inside the send, parked on a node that
		// never answers. The lock must be free *now*: the drainer learned its
		// path and let go before a byte moved. `try_lock` is the ask; it
		// fails at once where the old drainer would have held the lock for
		// the whole read (which no budget on a wall clock can distinguish
		// from the machine's own scheduling — under a concurrent
		// `cargo check --workspace`, 2 of 30 runs failed on "only 38 stats
		// got through in 300 ms", none of them on the wait). A hundred
		// stats, because one proves a moment, not a discipline.
		for _ in 0..100 {
			let free = r
				.room
				.queue
				.try_lock()
				.expect("a syscall's lock stays free while the birth crosses");
			drop(free);
			r.attr(meta.ino)
				.expect("a stat, while the photo is crossing");
		}
		assert_eq!(r.pending_count(), 1, "…and the photo really was on its way");
	}

	/// Waits for `f`, up to `patience` — something on another thread has
	/// happened by then or it hasn't. A ceiling on a busy box, never a claim
	/// about latency.
	fn until(patience: Duration, mut f: impl FnMut() -> bool) -> bool {
		let began = Instant::now();
		while began.elapsed() < patience {
			if f() {
				return true;
			}
			std::thread::sleep(Duration::from_millis(10));
		}
		false
	}

	/// The trait `fs.rs` will dispatch through answers a *page*, not the
	/// whole listing: the kernel asks again with the next offset, and a
	/// counter with 100k photos on it stops being quadratic (P3).
	#[test]
	fn the_trait_answers_one_page_at_a_time() {
		let records: Vec<Record> = (0..(room::PAGE + 20))
			.map(|n| {
				record(
					&format!("id{n:05}"),
					&format!("f{n:05}.jpg"),
					b"x",
					n as u64,
				)
			})
			.collect();
		let mut r = room_with("paged", records, &[], 0, 0, 1 << 20, None);
		let first = room::Room::readdir(&mut r.room, KURJI_ROOT_INO, 0).expect("a page");
		assert_eq!(first.len(), room::PAGE, "a page, not the lot");
		let next =
			room::Room::readdir(&mut r.room, KURJI_ROOT_INO, room::PAGE as i64).unwrap();
		assert_eq!(next.len(), 20, "the last page is short");
		assert!(
			room::Room::readdir(&mut r.room, KURJI_ROOT_INO, 10_000)
				.unwrap()
				.is_empty(),
			"past the end is the end"
		);
		assert_eq!(r.wire_calls(), 1, "one fetch answered every page");
		// And the badges the mount hangs on a row
		assert_eq!(room::Room::badges(&r.room, first[0].ino), Badges {
			id: Some("id00000".into()),
			pending: false,
			placeholder: true,
		});
	}

	/// A view that hasn't changed rebuilds nothing (P5) — and the rows it
	/// already had are still exactly one each, which is what a rebuild that
	/// forgot to clear would get wrong.
	#[test]
	fn a_view_that_says_the_same_thing_twice_is_built_once() {
		let view = view_meta(
			"babab_dabab",
			"wedding",
			wire::Shape::Flat,
			wire::NameScheme::Given,
			0,
		);
		let mut pages = HashMap::new();
		pages.insert("babab_dabab".to_string(), complete(two_records()));
		let mut r = room_with_views("view_shape", vec![view], pages);
		let dir = r.room.root_view_lookup("wedding").unwrap();
		let before = r.room.readdir(dir.ino).unwrap();
		let lake = before.iter().find(|e| e.name == "lake.jpg").unwrap().ino;
		// The freshness window lapses and the same answer comes back
		if let Some(e) = r.room.views.get_mut("babab_dabab") {
			e.fresh = Some(room::soft_stale(room::FRESH));
		}
		let after = r.room.readdir(dir.ino).unwrap();
		assert_eq!(
			after.len(),
			before.len(),
			"no row is listed twice: {after:?}"
		);
		assert_eq!(
			after.iter().find(|e| e.name == "lake.jpg").unwrap().ino,
			lake,
			"and an open fd's inode never moved"
		);
	}
}
