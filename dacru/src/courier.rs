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
#[derive(Default)]
pub struct Waiting(HashMap<Fetch, (Instant, mpsc::Receiver<Delivery>)>);

impl Waiting {
	fn take(&mut self, fetch: &Fetch) -> Option<mpsc::Receiver<Delivery>> {
		self.0.retain(|_, (since, _)| since.elapsed() < WAITING_TTL);
		self.0.remove(fetch).map(|(_, rx)| rx)
	}

	fn stash(&mut self, fetch: Fetch, rx: mpsc::Receiver<Delivery>) {
		self.0.insert(fetch, (Instant::now(), rx));
	}

	/// A local write invalidates every listing on its way: one that landed
	/// after it would show the tree as it was before.
	pub fn drop_listings(&mut self) {
		self.0.retain(|fetch, _| matches!(fetch, Fetch::Blob(_)));
	}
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
	/// on every ask after that. A wait that runs out leaves the fetch in
	/// `waiting` for the next ask.
	pub fn fetch(&self, waiting: &mut Waiting, fetch: Fetch) -> Result<Delivery, Miss> {
		let (rx, wait) = match waiting.take(&fetch) {
			Some(rx) => (rx, RECHECK),
			None => (self.start(fetch.clone())?, self.patience),
		};
		match rx.recv_timeout(wait) {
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

	/// The node is back (or somebody insists): drain now, backoff or not.
	pub fn poke(&self) {
		self
			.tx
			.send(Errand::Nudge(Nudge {
				force: true,
				reply: None,
			}))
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
	use super::*;
	use crate::door::Door;

	fn courier_at(door: &Door, patience: Duration) -> Courier {
		Courier::spawn(door.config(), None, Some("t".into()))
			.expect("a courier")
			.with_patience(patience)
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
		assert!(waiting.0.contains_key(&fetch), "still on its way");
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
			("fs.rs", include_str!("fs.rs")),
			("world.rs", include_str!("world.rs")),
		] {
			assert!(!src.contains("block_on("), "{name} blocks on the wire");
			assert!(!src.contains("tokio::runtime"), "{name} owns a runtime");
			assert!(!src.contains("conn::get_raw"), "{name} dials");
		}
	}
}
