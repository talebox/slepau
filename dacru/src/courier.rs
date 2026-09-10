//! The courier — the wire half's errand-runner, and the one place a
//! room's need for bytes it doesn't hold becomes a socket.
//!
//! **Why (D9, robustness 2026-09-06).** fuser dispatches every syscall on
//! one thread. The rooms used to `block_on` their own wire calls on it,
//! so one stalled GET froze the whole mount for every process, and a
//! rate limiter made the benign version chronic. The fix is not a
//! thread pool — that converts freeze-risk into poison-risk and keeps
//! the blocking — it is the rule the rest of dacru already lives by:
//! **FUSE ops answer from local state; the syncer owns the wire.**
//!
//! So a room never dials. When a syscall genuinely needs something not
//! yet local — a listing it has never held, the bytes behind a
//! placeholder on `open()` — the room hands the courier a [`Fetch`] and
//! waits on a channel, **bounded by [`PATIENCE`]**: past it the syscall
//! answers `EAGAIN` and the fetch keeps going, so the next ask (a
//! re-`ls`, a re-`open`) finds it landed or still on its way — never a
//! frozen mount. A listing the room already holds is served stale at
//! once and refreshed behind the answer. The courier owns the sockets,
//! the deadlines (`client::conn`'s idle read deadline underneath), the
//! backoff after a failure ([`WIRE_BACKOFF`] — errands during it answer
//! "down" without dialing, so an offline mount stays a filesystem, not a
//! stall) and the drain of the tree room's write queue ([`crate::drain`]).
//!
//! Writes never wait for the wire at all: a tree op lands in its journal
//! (fsync'd) and nudges the drainer; the chunk room's go through
//! [`crate::outbox`] the same way. The op returns once the line is durable.
//!
//! Two shapes, one implementation: the mount spawns the [`Runner`] on
//! its sync thread's runtime (one courier, one token, one backoff for
//! every room); a one-shot consumer — the talebox `it` suite driving a
//! room kernel-free — gets a courier on a thread of its own from
//! [`Courier::spawn`].

use std::{
	collections::HashMap,
	sync::{
		Arc, Mutex,
		mpsc::{self, RecvTimeoutError},
	},
	time::{Duration, Instant},
};

use client::{
	conn::Config,
	counter::{self as counter_wire, Record},
	facets::{self as facet_wire, Facet, View},
	hosts::{self as tree_wire, Row},
};
use tokio::sync::{
	mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel},
	watch,
};

use crate::{
	drain::{self, Nudge, TreeQueue, Wake},
	kurji as dock,
};

/// The longest a syscall may hold the FUSE dispatch thread waiting for
/// the wire. Past it the op answers `EAGAIN`; the fetch keeps going and
/// the next ask picks it up. Ten seconds is the facet room's old patience
/// and the listings' freshness bound — long enough for a cold listing on
/// a home link, short enough that nobody thinks the mount died.
pub const PATIENCE: Duration = Duration::from_secs(10);

/// A fetch the room already waited [`PATIENCE`] for once gets this much
/// per further ask: it's still on its way, and the thread has other
/// callers.
const RECHECK: Duration = Duration::from_secs(1);

/// After the wire fails, how long errands answer "down" without dialing.
const WIRE_BACKOFF: Duration = Duration::from_secs(5);

/// After a write fails, how long before it goes again — then longer each
/// time, up to the cap.
pub const BACKOFF_START: Duration = Duration::from_secs(5);
pub const BACKOFF_MAX: Duration = Duration::from_secs(60);

/// One retry ladder: five seconds after the first failure, doubling to a
/// minute, and back to the start the moment somebody insists.
///
/// Every lane that waits out a dead wire wants exactly this, and each had
/// grown its own: the queue drainer's two constants
/// ([`crate::room::queue`]), and the outbox's flat thirty seconds — which
/// meant a blip cost half a minute and a node that had been down for an
/// hour was asked just as often as one that stumbled once. One ladder, so
/// a lane's patience is a property of *that lane's* failures and nothing
/// else.
#[derive(Debug, Clone, Copy)]
pub struct Backoff(Duration);

impl Default for Backoff {
	fn default() -> Self { Self(BACKOFF_START) }
}

impl Backoff {
	/// How long to wait after this failure. The next one waits longer.
	pub fn again(&mut self) -> Duration {
		let wait = self.0;
		self.0 = (self.0 * 2).min(BACKOFF_MAX);
		wait
	}

	/// The wire answered, or somebody insists: start over.
	pub fn reset(&mut self) { self.0 = BACKOFF_START; }
}

/// Something a room needs from the wire and doesn't hold.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Fetch {
	/// The id behind one of the attic's fixed names — `hosts`, `tree`.
	RootId(&'static str),
	/// One child by name under a known dir (a cold walk, one per component).
	Lookup { parent_id: String, name: String },
	/// A whole directory, every page.
	Listing { dir_id: String },
	/// What's on the counter — the media room's flat listing.
	Records,
	/// The asker's own views, whole (`docs/kurji.md` seam 4) — small, one
	/// ask, no paging.
	Views,
	/// One view's own members, paged to the end — `docs/kurji.md`'s
	/// honesty rule rides along in the [`Landed::ViewRecords`] it lands.
	ViewRecords(String),
	/// Which facets lanli holds — the room probe.
	Facets,
	/// One facet view by path (`date/2019/07`).
	View(String),
	/// The bytes behind a full blake3.
	Blob(String),
}

/// What a fetch brought back. `None`s are the node's honest "not there".
#[derive(Clone, Debug)]
pub enum Landed {
	RootId(Option<Row>),
	Lookup(Option<Row>),
	Listing(Option<Vec<Row>>),
	Records(Vec<Record>),
	Views(Vec<counter_wire::ViewMeta>),
	ViewRecords(counter_wire::Listing),
	Facets(Vec<Facet>),
	View(Option<View>),
	Blob(Option<Vec<u8>>),
}

/// What the room hears back: the answer (or why the wire didn't give
/// one), and how many requests it cost — the honest number the gates
/// count as `wire_calls`.
#[derive(Clone, Debug)]
pub struct Delivery {
	pub landed: Result<Landed, String>,
	pub requests: u64,
}

/// Why a fetch didn't answer this time.
#[derive(Debug, PartialEq, Eq)]
pub enum Miss {
	/// Still on its way — `EAGAIN`'s meaning. Ask again.
	Wait,
	/// The wire half is gone (the courier stopped).
	Gone,
}

/// What the wire said to one ask — the shape a room whose wire is a trait
/// speaks (`crate::kurji::Counter`, `crate::facets::FacetWire`).
#[derive(Debug)]
pub enum Ask<T> {
	Answered(T),
	/// Still on its way — ask again (the caller decides whether to wait).
	Wait,
	/// Nobody answered, or the wire is down: the reason.
	Failed(String),
}

/// A room's errand desk: the courier, the fetches still on their way, and
/// the count of what the wire actually did on this room's behalf.
///
/// Four rooms had grown the same two translations (D1) — `ask`, which
/// waits bounded and speaks errno, and `glance`, which never waits — in
/// two idioms: the tree and the attic answered `Result<Landed, i32>`, the
/// dock and the facet rooms an [`Ask`] their own wire traits are shaped
/// around. Both are here now, over one [`Waiting`] and one counter.
///
/// The counter counts **per delivery**: a listing that took three pages
/// cost three requests, and an errand the courier answered out of its own
/// backoff without dialling cost none. That is the honest number, and the
/// one the 100k gate asserts.
pub struct Errands {
	/// The room, for its log lines — `tree`, `hosts`, `dock`, `facets`.
	who: &'static str,
	courier: Courier,
	waiting: Waiting,
	calls: u64,
}

impl Errands {
	pub fn new(who: &'static str, courier: Courier) -> Self {
		Self {
			who,
			courier,
			waiting: Waiting::default(),
			calls: 0,
		}
	}

	/// Waits (bounded) for a fetch. `EAGAIN` while it's still on its way,
	/// `EIO` when the wire failed.
	pub fn ask(&mut self, fetch: Fetch) -> Result<Landed, i32> {
		match self.errand(fetch, true) {
			Ask::Answered(landed) => Ok(landed),
			Ask::Wait => Err(libc::EAGAIN),
			Ask::Failed(why) => Err(eio(self.who, why)),
		}
	}

	/// What has landed of a fetch, starting it if nobody has — no waiting.
	/// The refresh behind a stale answer: a miss is a debug line, because
	/// what the room already holds is the answer.
	pub fn glance(&mut self, fetch: Fetch) -> Option<Landed> {
		match self.errand(fetch, false) {
			Ask::Answered(landed) => Some(landed),
			Ask::Wait => None,
			Ask::Failed(why) => {
				log::debug!(
					"{}: a refresh didn't land ({why}); serving what's here.",
					self.who
				);
				None
			},
		}
	}

	/// The same errand, answered as an [`Ask`] instead of an errno. `wait`
	/// says whether the caller has nothing to answer with and will hold
	/// (bounded) for it, or is refreshing behind an answer it already has.
	pub fn errand(&mut self, fetch: Fetch, wait: bool) -> Ask<Landed> {
		let got = if wait {
			self.courier.fetch(&mut self.waiting, fetch)
		} else {
			self.courier.poll(&mut self.waiting, fetch)
		};
		match got {
			Ok(Delivery { landed, requests }) => {
				self.calls += requests;
				match landed {
					Ok(landed) => Ask::Answered(landed),
					Err(why) => Ask::Failed(why),
				}
			},
			Err(Miss::Wait) => Ask::Wait,
			Err(Miss::Gone) => Ask::Failed("the wire half is gone".into()),
		}
	}

	/// How many requests the wire made on this room's behalf.
	pub fn calls(&self) -> u64 { self.calls }

	/// Requests somebody else made on the room's behalf — the drainer's,
	/// which its queue counts and the room folds in when it settles.
	pub fn drainer_asked(&mut self, requests: u64) { self.calls += requests; }

	/// This device just wrote in a directory: forget what's on its way
	/// about it (P10).
	pub fn wrote(&mut self, dir_id: &str) { self.waiting.wrote(dir_id); }

	/// The courier itself — for the queue handovers, the nudges and the
	/// explicit drains, which are errands of a different kind.
	pub fn courier(&self) -> &Courier { &self.courier }

	/// Is this fetch still on its way? The rooms' tests ask, to pin what a
	/// write does and doesn't invalidate.
	#[cfg(test)]
	pub fn waiting_on(&self, fetch: &Fetch) -> bool { self.waiting.on.contains_key(fetch) }
}

/// A wire that didn't answer is an IO error the caller retries by asking
/// again — the mount stays honest instead of hanging.
pub fn eio(who: &str, err: impl std::fmt::Display) -> i32 {
	log::warn!("{who}: {err}");
	libc::EIO
}

enum Errand {
	Fetch {
		fetch: Fetch,
		reply: mpsc::SyncSender<Delivery>,
	},
	Nudge(Nudge),
	Token(Option<String>),
	/// The tree room's queue, handed once for the drainer to own.
	Queue(Arc<Mutex<TreeQueue>>),
	/// The media room's dock — its queue, handed once, and its nudges.
	Dock(dock::Wake),
}

/// The rooms' end: hand an errand over, wait bounded.
#[derive(Clone)]
pub struct Courier {
	tx: UnboundedSender<Errand>,
	patience: Duration,
}

/// How long a room keeps a fetch nobody asks about again — a refresh
/// started behind an answer whose directory is never listed again would
/// otherwise sit there, rows and all.
const WAITING_TTL: Duration = Duration::from_secs(60);

/// Which door a fetch dials — each backs off on its own: lanli not being
/// carried must not stall the attic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Door {
	Media,
	Lanli,
}

impl Fetch {
	fn door(&self) -> Door {
		match self {
			Fetch::Facets | Fetch::View(_) => Door::Lanli,
			_ => Door::Media,
		}
	}
}

/// The fetches a room is still waiting on — a syscall that gave up at
/// [`PATIENCE`] leaves its receiver here, and the next ask for the same
/// thing finds the answer instead of asking twice.
pub struct Waiting {
	on: HashMap<Fetch, (Instant, mpsc::Receiver<Delivery>)>,
	ttl: Duration,
}

impl Default for Waiting {
	fn default() -> Self {
		Self {
			on: HashMap::new(),
			ttl: WAITING_TTL,
		}
	}
}

impl Waiting {
	/// A shorter memory than [`WAITING_TTL`] — the tests', so the pruning
	/// is assertable without a minute of sleeping.
	pub fn with_ttl(ttl: Duration) -> Self {
		Self {
			on: HashMap::new(),
			ttl,
		}
	}

	/// Forgets the fetches nobody came back for — on the way in as well as
	/// out. It used to happen only on a `take`, so a receiver whose syscall
	/// never asked again sat here, rows and all, until somebody happened to
	/// want the very same thing.
	fn prune(&mut self) {
		let ttl = self.ttl;
		self.on.retain(|_, (since, _)| since.elapsed() < ttl);
	}

	fn take(&mut self, fetch: &Fetch) -> Option<mpsc::Receiver<Delivery>> {
		self.prune();
		self.on.remove(fetch).map(|(_, rx)| rx)
	}

	fn stash(&mut self, fetch: Fetch, rx: mpsc::Receiver<Delivery>) {
		// The stale ones go first, so the one being stashed is never one of
		// them
		self.prune();
		self.on.insert(fetch, (Instant::now(), rx));
	}

	/// A local write in one directory invalidates the fetches that would
	/// answer with it as it was before the write: that directory's listing,
	/// and lookups under it.
	///
	/// **Nothing else moves** (P10). This used to drop every non-`Blob`
	/// fetch on its way — the tree's own root id, the counter's records,
	/// another directory's listing — so a stream of writes kept restarting
	/// refreshes that had nothing to do with them.
	pub fn wrote(&mut self, dir_id: &str) {
		self.on.retain(|fetch, _| match fetch {
			Fetch::Listing { dir_id: d } => d != dir_id,
			Fetch::Lookup { parent_id, .. } => parent_id != dir_id,
			_ => true,
		});
	}
}

/// One syscall's whole chain of asks, sharing one patience (P15).
///
/// A room's lock is held across the courier's bounded wait — accepted
/// design (DACRU-2): a cold listing costs one patience and the mount stays
/// a mount. What is not accepted is *stacking* those waits. One `ls
/// kurji/something` misses the flat room, then the facet rooms, then the
/// views tier, and each cold ask used to start its own ten seconds — half
/// a minute for one lookup. A chain opened at the top of a syscall hands
/// the whole chain one deadline: the first cold ask spends it, the rest
/// answer at once, and every one of them keeps going behind the answer, so
/// the next ask finds it landed.
///
/// It lasts as long as the guard, and nests: an inner chain hands the
/// outer one's deadline back when it ends.
#[must_use = "the chain lasts exactly as long as this guard"]
pub struct Chain(Option<Instant>);

impl Drop for Chain {
	fn drop(&mut self) { CHAIN.set(self.0); }
}

thread_local! {
	/// The deadline every ask on this thread shares while a [`Chain`] is
	/// open. Thread-local because that is what one syscall *is*: fuser
	/// dispatches them one at a time, on one thread.
	static CHAIN: std::cell::Cell<Option<Instant>> =
		const { std::cell::Cell::new(None) };
}

/// Opens a [`Chain`]: from here until the guard drops, every ask this
/// thread makes shares `patience` between them.
pub fn one_syscall(patience: Duration) -> Chain {
	Chain(CHAIN.replace(Some(Instant::now() + patience)))
}

/// What's left of the open chain's patience — `None` when no chain is
/// open, which is every caller that isn't a syscall.
fn left_to_wait() -> Option<Duration> {
	CHAIN
		.get()
		.map(|by| by.saturating_duration_since(Instant::now()))
}

/// A wait of nothing is a look, not a wait: `recv_timeout(0)` isn't
/// promised to check the channel at all.
fn recv_within(
	rx: &mpsc::Receiver<Delivery>,
	wait: Duration,
) -> Result<Delivery, RecvTimeoutError> {
	if wait.is_zero() {
		return rx.try_recv().map_err(|gone| match gone {
			mpsc::TryRecvError::Empty => RecvTimeoutError::Timeout,
			mpsc::TryRecvError::Disconnected => RecvTimeoutError::Disconnected,
		});
	}
	rx.recv_timeout(wait)
}

impl Courier {
	/// A courier and the runner that serves it; the caller drives the
	/// runner on a tokio runtime of its choosing.
	pub fn new(
		media: Config,
		lanli: Option<Config>,
		token: Option<String>,
	) -> (Self, Runner) {
		let (tx, rx) = unbounded_channel();
		let (token_tx, token_rx) = watch::channel(token);
		let courier = Self {
			tx,
			patience: PATIENCE,
		};
		let runner = Runner {
			rx,
			media,
			lanli,
			token_tx,
			token_rx,
			inflight: HashMap::new(),
			down: HashMap::new(),
		};
		(courier, runner)
	}

	/// A courier on a thread of its own — for a room a one-shot process
	/// drives, with nobody else to carry its errands.
	pub fn spawn(
		media: Config,
		lanli: Option<Config>,
		token: Option<String>,
	) -> std::io::Result<Self> {
		let (courier, runner) = Self::new(media, lanli, token);
		let rt = tokio::runtime::Builder::new_current_thread()
			.enable_all()
			.build()?;
		std::thread::Builder::new()
			.name("dacru-courier".into())
			.spawn(move || rt.block_on(runner.run()))?;
		Ok(courier)
	}

	/// How long a first ask waits — [`PATIENCE`], shorter in tests.
	pub fn with_patience(mut self, patience: Duration) -> Self {
		self.patience = patience;
		self
	}

	/// Hands the wire `fetch` — or finds it already on its way — and waits
	/// for the delivery: up to the patience the first time, [`RECHECK`]
	/// on every ask after that, and never past the deadline an open
	/// [`Chain`] set for this whole syscall (P15). A wait that runs out
	/// leaves the fetch in `waiting` for the next ask.
	pub fn fetch(&self, waiting: &mut Waiting, fetch: Fetch) -> Result<Delivery, Miss> {
		let (rx, wait) = match waiting.take(&fetch) {
			Some(rx) => (rx, RECHECK),
			None => (self.start(fetch.clone())?, self.patience),
		};
		let wait = match left_to_wait() {
			Some(left) => wait.min(left),
			None => wait,
		};
		match recv_within(&rx, wait) {
			Ok(delivery) => Ok(delivery),
			Err(RecvTimeoutError::Timeout) => {
				waiting.stash(fetch, rx);
				Err(Miss::Wait)
			},
			Err(RecvTimeoutError::Disconnected) => Err(Miss::Gone),
		}
	}

	/// Starts `fetch` if it isn't already on its way and answers what has
	/// landed so far — no waiting. The refresh behind a stale answer.
	pub fn poll(&self, waiting: &mut Waiting, fetch: Fetch) -> Result<Delivery, Miss> {
		let rx = match waiting.take(&fetch) {
			Some(rx) => rx,
			None => self.start(fetch.clone())?,
		};
		match rx.try_recv() {
			Ok(delivery) => Ok(delivery),
			Err(mpsc::TryRecvError::Empty) => {
				waiting.stash(fetch, rx);
				Err(Miss::Wait)
			},
			Err(mpsc::TryRecvError::Disconnected) => Err(Miss::Gone),
		}
	}

	fn start(&self, fetch: Fetch) -> Result<mpsc::Receiver<Delivery>, Miss> {
		let (reply, rx) = mpsc::sync_channel(1);
		self
			.tx
			.send(Errand::Fetch { fetch, reply })
			.map_err(|_| Miss::Gone)?;
		Ok(rx)
	}

	/// A fresh session: every errand from here on rides it.
	pub fn set_token(&self, token: Option<String>) {
		self.tx.send(Errand::Token(token)).ok();
	}

	/// The tree room's queue, for the drainer to own.
	pub(crate) fn adopt(&self, queue: Arc<Mutex<TreeQueue>>) {
		self.tx.send(Errand::Queue(queue)).ok();
	}

	/// The media room's birth queue, for the dock's drainer to own.
	pub(crate) fn dock(&self, queue: Arc<Mutex<dock::DockQueue>>) {
		self.tx.send(Errand::Dock(dock::Wake::Queue(queue))).ok();
	}

	/// There's a photo in the dock's queue — hand it over when the wire
	/// allows.
	pub fn nudge_dock(&self) {
		self
			.tx
			.send(Errand::Dock(dock::Wake::Nudge(Nudge {
				force: true,
				reply: None,
			})))
			.ok();
	}

	/// Drains the dock now and waits — up to `patience` — for the pass to
	/// end. The explicit verb a one-shot consumer uses; never a syscall's.
	/// `true` when the pass ended in time.
	pub fn drain_dock(&self, patience: Duration) -> bool {
		let (tx, rx) = mpsc::sync_channel(1);
		if self
			.tx
			.send(Errand::Dock(dock::Wake::Nudge(Nudge {
				force: true,
				reply: Some(tx),
			})))
			.is_err()
		{
			return false;
		}
		rx.recv_timeout(patience).is_ok()
	}

	/// There's more in the tree queue — drain when the wire allows.
	pub fn nudge(&self) {
		self
			.tx
			.send(Errand::Nudge(Nudge {
				force: false,
				reply: None,
			}))
			.ok();
	}

	/// The node is back (or somebody insists): **every** queue drains now,
	/// backoff or not.
	///
	/// Both of them, which it did not use to be. The syncer pokes here the
	/// moment the core says `Online`, and the poke reached the tree's
	/// drainer only — so a laptop that opened its lid sent its folder
	/// changes at once and left the photos sitting in the dock for the rest
	/// of a sixty-second backoff that the wire coming back had already made
	/// meaningless. A reconnect is news for everything that was waiting on
	/// the wire.
	pub fn poke(&self) {
		self
			.tx
			.send(Errand::Nudge(Nudge {
				force: true,
				reply: None,
			}))
			.ok();
		self
			.tx
			.send(Errand::Dock(dock::Wake::Nudge(Nudge {
				force: true,
				reply: None,
			})))
			.ok();
	}

	/// Drains now and waits — up to `patience` — for the pass to end (the
	/// queue empty, or the wire failing). The explicit verb a one-shot
	/// consumer uses; never a syscall's. `true` when the pass ended in time.
	pub fn drain(&self, patience: Duration) -> bool { self.wait_for_pass(true, patience) }

	/// Waits for the drainer to be idle without insisting: a pass under
	/// way ends, a backoff is respected. `true` when it answered in time.
	pub fn settle(&self, patience: Duration) -> bool { self.wait_for_pass(false, patience) }

	fn wait_for_pass(&self, force: bool, patience: Duration) -> bool {
		let (tx, rx) = mpsc::sync_channel(1);
		if self
			.tx
			.send(Errand::Nudge(Nudge {
				force,
				reply: Some(tx),
			}))
			.is_err()
		{
			return false;
		}
		rx.recv_timeout(patience).is_ok()
	}
}

/// The courier's other end: fetches as tasks, one drainer, one token.
pub struct Runner {
	rx: UnboundedReceiver<Errand>,
	media: Config,
	lanli: Option<Config>,
	token_tx: watch::Sender<Option<String>>,
	token_rx: watch::Receiver<Option<String>>,
	/// Everyone waiting on a fetch already under way — asked once, answered
	/// to all.
	inflight: HashMap<Fetch, Vec<mpsc::SyncSender<Delivery>>>,
	/// While a door is down: since when, and why.
	down: HashMap<Door, (Instant, String)>,
}

impl Runner {
	/// Serves errands until every [`Courier`] is gone.
	pub async fn run(mut self) {
		let (done_tx, mut done_rx) =
			unbounded_channel::<(Fetch, Result<Landed, String>, u64)>();
		let (wake_tx, wake_rx) = unbounded_channel::<Wake>();
		tokio::spawn(drain::run(
			wake_rx,
			self.media.clone(),
			self.token_rx.clone(),
		));
		// The dock's own drainer: births go to the gallery's upload door,
		// tree ops to the tree's — one runtime, two queues, neither
		// waiting on the other
		let (dock_tx, dock_rx) = unbounded_channel::<dock::Wake>();
		tokio::spawn(dock::drain(
			dock_rx,
			self.media.clone(),
			self.token_rx.clone(),
		));
		loop {
			tokio::select! {
				errand = self.rx.recv() => match errand {
					None => break,
					Some(Errand::Fetch { fetch, reply }) => self.start(fetch, reply, &done_tx),
					Some(Errand::Nudge(nudge)) => {
						wake_tx.send(Wake::Nudge(nudge)).ok();
					},
					Some(Errand::Token(token)) => {
						self.token_tx.send_replace(token);
					},
					Some(Errand::Queue(queue)) => {
						wake_tx.send(Wake::Queue(queue)).ok();
					},
					Some(Errand::Dock(wake)) => {
						dock_tx.send(wake).ok();
					},
				},
				done = done_rx.recv() => {
					if let Some((fetch, landed, requests)) = done {
						self.deliver(fetch, landed, requests);
					}
				},
			}
		}
	}

	fn start(
		&mut self,
		fetch: Fetch,
		reply: mpsc::SyncSender<Delivery>,
		done: &UnboundedSender<(Fetch, Result<Landed, String>, u64)>,
	) {
		let door = fetch.door();
		if let Some((since, why)) = self.down.get(&door) {
			if since.elapsed() < WIRE_BACKOFF {
				// Down is an answer: the room serves what it has
				reply
					.try_send(Delivery {
						landed: Err(format!("the node isn't answering ({why})")),
						requests: 0,
					})
					.ok();
				return;
			}
			self.down.remove(&door);
		}
		if let Some(waiters) = self.inflight.get_mut(&fetch) {
			waiters.push(reply);
			return;
		}
		self.inflight.insert(fetch.clone(), vec![reply]);
		let (media, lanli, token, done) = (
			self.media.clone(),
			self.lanli.clone(),
			self.token_rx.borrow().clone(),
			done.clone(),
		);
		tokio::spawn(async move {
			let (landed, requests) =
				perform(&media, lanli.as_ref(), token.as_deref(), &fetch).await;
			done.send((fetch, landed, requests)).ok();
		});
	}

	fn deliver(&mut self, fetch: Fetch, landed: Result<Landed, String>, requests: u64) {
		match &landed {
			Err(why) => {
				self
					.down
					.insert(fetch.door(), (Instant::now(), why.clone()));
			},
			Ok(_) => {
				self.down.remove(&fetch.door());
			},
		}
		for waiter in self.inflight.remove(&fetch).unwrap_or_default() {
			// A waiter that gave up and dropped its end is fine: it stashed
			// nothing, and its next ask starts over
			waiter
				.try_send(Delivery {
					landed: landed.clone(),
					requests,
				})
				.ok();
		}
	}
}

/// One fetch on the wire, and what it cost.
async fn perform(
	media: &Config,
	lanli: Option<&Config>,
	token: Option<&str>,
	fetch: &Fetch,
) -> (Result<Landed, String>, u64) {
	match fetch {
		Fetch::RootId(name) => (
			tree_wire::lookup(media, token, tree_wire::ROOT, name)
				.await
				.map(Landed::RootId),
			1,
		),
		Fetch::Lookup { parent_id, name } => (
			tree_wire::lookup(media, token, parent_id, name)
				.await
				.map(Landed::Lookup),
			1,
		),
		Fetch::Listing { dir_id } => listing(media, token, dir_id).await,
		Fetch::Records => (
			counter_wire::records(media, token)
				.await
				.map(Landed::Records),
			1,
		),
		Fetch::Views => (
			counter_wire::views(media, token).await.map(Landed::Views),
			1,
		),
		Fetch::ViewRecords(id) => (
			counter_wire::records_of(media, token, Some(id))
				.await
				.map(Landed::ViewRecords),
			1,
		),
		Fetch::Facets => match lanli {
			Some(lanli) => (
				facet_wire::facets(lanli, token).await.map(Landed::Facets),
				1,
			),
			None => (Err("no lanli door to ask".into()), 0),
		},
		Fetch::View(path) => match lanli {
			Some(lanli) => (
				facet_wire::view(lanli, token, path).await.map(Landed::View),
				1,
			),
			None => (Err("no lanli door to ask".into()), 0),
		},
		Fetch::Blob(hex) => (
			tree_wire::blob(media, token, hex).await.map(Landed::Blob),
			1,
		),
	}
}

// ── the one write the journal has no verb for ──────────────────────────

/// Where the true delete lands — the same door the app's own delete
/// button knocks on.
const CHUNKS: &str = "/chunk/chunks";

/// What the node did with a delete.
#[derive(Debug, PartialEq, Eq)]
pub enum Deleted {
	/// They're gone.
	Gone,
	/// Nobody answered, or nobody could yet — the same carve-out every
	/// other write gets. The line stays and goes again later.
	Later(String),
	/// The node's final no, in its own words: the notes stand, and a
	/// resync is what shows that.
	Kept(String),
}

/// **Deletes notes by id.** `dacru rm` at the mount root is the one write
/// the core's journal has no verb for, so it leaves over HTTP the way the
/// app's own delete does.
///
/// It lives here rather than in [`crate::sync`] because the syncer must
/// not spell a wire shape — the design law is that anything that speaks
/// one lives in `client/`, and this is dacru's last holdout. Endpoint,
/// body and the reading of what came back are all in these few lines, so
/// when the core grows the verb there is exactly one place to move.
pub async fn delete_notes(
	cfg: &client::conn::Config,
	token: Option<&str>,
	ids: &[&str],
) -> Deleted {
	let body = serde_json::to_string(ids).unwrap_or_default();
	match client::conn::delete_json(cfg, CHUNKS, token, &body).await {
		Ok((status, reason)) => read_delete(status, reason),
		Err(reason) => Deleted::Later(reason),
	}
}

/// What a status means for a delete (DACRU-1's taxonomy): 2xx is done,
/// the "nobody answered" set keeps the line, and anything else is an
/// answer that won't change on a retry.
fn read_delete(status: u16, reason: String) -> Deleted {
	match status {
		200..300 => Deleted::Gone,
		401 | 408 | 429 => Deleted::Later(reason),
		s if s >= 500 => Deleted::Later(reason),
		_ => Deleted::Kept(reason),
	}
}

/// Every page of a directory. A page that says "more" with nothing in it
/// — or nothing *new* — is a door that would page forever, and the
/// listing ends where it is (DACRU-9).
async fn listing(
	media: &Config,
	token: Option<&str>,
	dir_id: &str,
) -> (Result<Landed, String>, u64) {
	let mut rows: Vec<Row> = Vec::new();
	let mut after = String::new();
	let mut requests = 0;
	loop {
		requests += 1;
		let page =
			match tree_wire::list_page(media, token, dir_id, &after, tree_wire::PAGE).await {
				Ok(Some(page)) => page,
				Ok(None) => return (Ok(Landed::Listing(None)), requests),
				Err(why) => return (Err(why), requests),
			};
		let next = match (page.more, page.entries.last()) {
			(true, Some(last)) if last.name > after => Some(last.name.clone()),
			_ => None,
		};
		rows.extend(page.entries);
		match next {
			Some(name) => after = name,
			None => break,
		}
	}
	(Ok(Landed::Listing(Some(rows))), requests)
}

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;

	use super::*;
	use crate::{canon::Op, door::Door, drain::TreeQueue, kurji::DockQueue};

	fn courier_at(door: &Door, patience: Duration) -> Courier {
		Courier::spawn(door.config(), None, Some("t".into()))
			.expect("a courier")
			.with_patience(patience)
	}

	/// Waits for `f`, up to `patience` — something on another thread has
	/// happened by then or it hasn't.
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

	/// DACRU-2: a door that accepts and never answers. The room's ask
	/// returns within its patience — `Wait`, not a frozen thread — and the
	/// fetch is still on its way for the next ask.
	#[test]
	fn a_stalled_door_answers_wait_within_the_patience() {
		let door = Door::stalled();
		let patience = Duration::from_millis(300);
		let courier = courier_at(&door, patience);
		let mut waiting = Waiting::default();
		let fetch = Fetch::Listing { dir_id: "d".into() };
		let t0 = Instant::now();
		assert_eq!(
			courier.fetch(&mut waiting, fetch.clone()).err(),
			Some(Miss::Wait)
		);
		assert!(t0.elapsed() < patience * 4, "{:?}", t0.elapsed());
		assert!(waiting.on.contains_key(&fetch), "still on its way");
		// A second ask waits briefly, not the whole patience again
		let t1 = Instant::now();
		assert_eq!(courier.fetch(&mut waiting, fetch).err(), Some(Miss::Wait));
		assert!(t1.elapsed() < Duration::from_secs(3), "{:?}", t1.elapsed());
	}

	/// A door that fails outright: the delivery says so, at once, and for
	/// the backoff every further errand answers "down" without a dial.
	#[test]
	fn a_dead_door_is_an_answer_and_a_backoff() {
		let door = Door::open(vec![]);
		let courier = courier_at(&door, Duration::from_secs(5));
		let mut waiting = Waiting::default();
		let t0 = Instant::now();
		let d = courier
			.fetch(&mut waiting, Fetch::RootId("tree"))
			.expect("an answer");
		assert!(d.landed.is_err(), "{:?}", d.landed);
		assert_eq!(d.requests, 1);
		let d = courier
			.fetch(&mut waiting, Fetch::RootId("hosts"))
			.expect("an answer");
		assert!(
			d.landed
				.as_ref()
				.is_err_and(|why| why.contains("isn't answering")),
			"{:?}",
			d.landed
		);
		assert_eq!(d.requests, 0, "no dial during the backoff");
		assert!(t0.elapsed() < Duration::from_secs(2));
	}

	/// The listing pages, counts its requests, and ends on a hostile pager.
	#[test]
	fn a_listing_pages_and_counts() {
		let door = Door::open(vec![
			(
				200,
				r#"{"entries":[{"name":"a","id":"x","kind":"file"}],"more":true}"#,
			),
			(
				200,
				r#"{"entries":[{"name":"b","id":"y","kind":"dir"}],"more":false}"#,
			),
		]);
		let courier = courier_at(&door, Duration::from_secs(5));
		let mut waiting = Waiting::default();
		let d = courier
			.fetch(&mut waiting, Fetch::Listing { dir_id: "d".into() })
			.unwrap();
		assert_eq!(d.requests, 2);
		match d.landed {
			Ok(Landed::Listing(Some(rows))) => {
				assert_eq!(rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), [
					"a", "b"
				]);
			},
			other => panic!("{other:?}"),
		}
		assert_eq!(door.asked(), vec![
			"/kurji/tree/d/list?limit=10000&after=",
			"/kurji/tree/d/list?limit=10000&after=a"
		]);

		let door = Door::forever(200, r#"{"entries":[],"more":true}"#);
		let courier = courier_at(&door, Duration::from_secs(5));
		let d = courier
			.fetch(&mut waiting, Fetch::Listing { dir_id: "d".into() })
			.unwrap();
		assert!(matches!(d.landed, Ok(Landed::Listing(Some(rows))) if rows.is_empty()));
		assert_eq!(d.requests, 1);
	}

	/// P15: one syscall's chain of asks shares one patience. Two cold
	/// fetches in a row used to cost two full waits — three of them, on the
	/// `kurji/` lookup chain, cost thirty seconds for one `ls`.
	#[test]
	fn a_chain_of_asks_spends_one_patience_between_them() {
		let door = Door::stalled();
		let patience = Duration::from_millis(400);
		let courier = courier_at(&door, patience);
		let mut waiting = Waiting::default();
		let first_ask = |waiting: &mut Waiting| {
			let t = Instant::now();
			assert_eq!(
				courier
					.fetch(waiting, Fetch::Listing { dir_id: "a".into() })
					.err(),
				Some(Miss::Wait)
			);
			t.elapsed()
		};
		let second_ask = |waiting: &mut Waiting| {
			let t = Instant::now();
			assert_eq!(
				courier
					.fetch(waiting, Fetch::Listing { dir_id: "b".into() })
					.err(),
				Some(Miss::Wait)
			);
			t.elapsed()
		};
		// Without a chain, every ask is its own syscall and waits its own
		// patience — a one-shot consumer's shape, and the stacking P15 names
		assert!(
			second_ask(&mut waiting) >= patience / 2,
			"no chain, no bound"
		);

		let mut waiting = Waiting::default();
		let _chain = one_syscall(patience);
		let cold = first_ask(&mut waiting);
		let stacked = second_ask(&mut waiting);
		assert!(
			cold >= patience / 2,
			"the first ask really waited: {cold:?}"
		);
		assert!(
			stacked < patience / 3,
			"the chain's patience was spent: {stacked:?}"
		);
	}

	/// The chain ends with its guard, and a nested one hands the outer
	/// deadline back.
	#[test]
	fn a_chain_ends_when_its_guard_does() {
		assert!(left_to_wait().is_none(), "no chain to start with");
		{
			let _outer = one_syscall(Duration::from_secs(30));
			let outer = left_to_wait().expect("a chain is open");
			{
				let _inner = one_syscall(Duration::from_millis(1));
				assert!(left_to_wait().unwrap() < outer, "the inner one is shorter");
			}
			assert!(
				left_to_wait().unwrap() > Duration::from_secs(20),
				"the outer one is back"
			);
		}
		assert!(left_to_wait().is_none(), "and gone with its guard");
	}

	/// P10: a write in one directory forgets what's on its way about *that*
	/// directory. Everything else on the wire is still true.
	#[test]
	fn a_write_only_forgets_its_own_directory() {
		let door = Door::stalled();
		let courier = courier_at(&door, Duration::from_millis(50));
		let mut waiting = Waiting::default();
		let on_its_way = [
			Fetch::RootId("tree"),
			Fetch::Records,
			Fetch::Listing {
				dir_id: "d1".into(),
			},
			Fetch::Listing {
				dir_id: "d2".into(),
			},
			Fetch::Lookup {
				parent_id: "d1".into(),
				name: "a".into(),
			},
			Fetch::Blob("aa".repeat(32)),
		];
		for fetch in &on_its_way {
			assert_eq!(
				courier.fetch(&mut waiting, fetch.clone()).err(),
				Some(Miss::Wait)
			);
		}
		assert_eq!(waiting.on.len(), on_its_way.len());
		waiting.wrote("d1");
		let mut left: Vec<String> = waiting.on.keys().map(|f| format!("{f:?}")).collect();
		left.sort();
		assert_eq!(left.len(), 4, "only d1's listing and lookup went: {left:?}");
		assert!(left.iter().any(|f| f.contains("RootId")), "{left:?}");
		assert!(left.iter().any(|f| f.contains("Records")), "{left:?}");
		assert!(left.iter().any(|f| f.contains("d2")), "{left:?}");
		assert!(left.iter().any(|f| f.contains("Blob")), "{left:?}");
	}

	/// A receiver nobody comes back for is dropped on the way past, not
	/// when somebody happens to want the same thing again.
	#[test]
	fn a_fetch_nobody_asks_about_again_is_pruned_eagerly() {
		let door = Door::stalled();
		let courier = courier_at(&door, Duration::from_millis(20));
		let mut waiting = Waiting::with_ttl(Duration::ZERO);
		assert_eq!(
			courier
				.fetch(&mut waiting, Fetch::Listing { dir_id: "a".into() })
				.err(),
			Some(Miss::Wait)
		);
		assert_eq!(
			courier
				.fetch(&mut waiting, Fetch::Listing { dir_id: "b".into() })
				.err(),
			Some(Miss::Wait)
		);
		assert_eq!(waiting.on.len(), 1, "the first one didn't linger");
	}

	/// **A reconnect is news for every queue.** The syncer pokes the moment
	/// the core says the node is back; the poke used to reach the tree's
	/// drainer alone, so the dock sat out the rest of its own backoff — up
	/// to a minute — with the wire already answering. A laptop that opened
	/// its lid sent its folders at once and its photos a minute later, for
	/// no reason anybody could see.
	#[test]
	fn a_reconnect_wakes_both_drains() {
		let dir = TmpDir::new("dacru_courier", "poke_both");
		let door = Door::forever(500, "the node is unwell");
		let tree = Arc::new(Mutex::new(
			TreeQueue::open(dir.path(), None).expect("a tree queue"),
		));
		tree
			.lock()
			.unwrap()
			.push(&Op::Mkdir {
				path: "photos".into(),
			})
			.expect("a folder on its way");
		let dock = Arc::new(Mutex::new(
			DockQueue::open(dir.path(), None).expect("a dock queue"),
		));
		dock
			.lock()
			.unwrap()
			.push_birth(b"a photo", "lake.jpg", "image/jpeg", &"aa".repeat(32))
			.expect("a photo on its way");

		let courier =
			Courier::spawn(door.config(), None, Some("t".into())).expect("a courier");
		courier.adopt(tree);
		courier.dock(dock);

		// Both go, both meet a node that isn't well, both settle into a
		// backoff of their own
		let tried = |what: &str| door.asked().iter().filter(|p| p.contains(what)).count();
		assert!(
			until(Duration::from_secs(10), || tried("/tree/") > 0
				&& tried("/kurji/kurji") > 0),
			"both drains had a first go: {:?}",
			door.asked()
		);
		let (tree_was, dock_was) = (tried("/tree/"), tried("/kurji/kurji"));

		// The node is back. Well inside [`BACKOFF_START`], so what moves
		// here is the poke and nothing else.
		courier.poke();
		assert!(
			until(BACKOFF_START / 2, || tried("/tree/") > tree_was
				&& tried("/kurji/kurji") > dock_was),
			"the poke reached one drain and not the other: {:?}",
			door.asked()
		);
	}

	/// One ladder, shared: five seconds, doubling to a minute, and back to
	/// the start when somebody insists.
	#[test]
	fn a_backoff_doubles_to_a_cap_and_starts_over_on_a_poke() {
		let mut ladder = Backoff::default();
		assert_eq!(ladder.again(), BACKOFF_START, "a blip costs seconds");
		assert_eq!(ladder.again(), BACKOFF_START * 2);
		assert_eq!(ladder.again(), BACKOFF_START * 4);
		for _ in 0..20 {
			ladder.again();
		}
		assert_eq!(ladder.again(), BACKOFF_MAX, "and never more than the cap");
		ladder.reset();
		assert_eq!(ladder.again(), BACKOFF_START, "the node is back");
	}

	/// The delete's reading of a status, in one place: the same carve-out
	/// `client::canon::classify` gives every other write, so "nobody
	/// answered" keeps the line and a final no lets it go.
	#[test]
	fn a_delete_reads_a_status_the_way_every_other_write_does() {
		let why = || "because".to_string();
		assert_eq!(read_delete(200, why()), Deleted::Gone);
		assert_eq!(read_delete(204, why()), Deleted::Gone);
		for waits in [401, 408, 429, 500, 502, 503] {
			assert_eq!(
				read_delete(waits, why()),
				Deleted::Later("because".into()),
				"{waits} is weather"
			);
		}
		for final_no in [400, 403, 404, 409, 413] {
			assert_eq!(
				read_delete(final_no, why()),
				Deleted::Kept("because".into()),
				"{final_no} won't change on a retry"
			);
		}
	}

	/// The structural pin: no room, and nothing on the FUSE thread, owns a
	/// runtime or blocks on the wire. The courier and the CLI verbs are the
	/// wire's only homes.
	#[test]
	fn the_rooms_never_touch_a_socket() {
		for (name, src) in [
			("hosts.rs", include_str!("hosts.rs")),
			("canon.rs", include_str!("canon.rs")),
			("facets.rs", include_str!("facets.rs")),
			("kurji.rs", include_str!("kurji.rs")),
			("room/mod.rs", include_str!("room/mod.rs")),
			("fs.rs", include_str!("fs.rs")),
			("world.rs", include_str!("world.rs")),
		] {
			assert!(!src.contains("block_on("), "{name} blocks on the wire");
			assert!(!src.contains("tokio::runtime"), "{name} owns a runtime");
			assert!(!src.contains("conn::get_raw"), "{name} dials");
		}
	}
}
