//! The pusher — the ping crosses the edge (`docs/notifications.md`).
//!
//! Every service already tells the people it concerns that something of
//! theirs moved: a [`crate::socket::ResourceMessage`] with `users` on it is
//! a user-addressed *"something of yours changed"*, resolved at the emitter
//! by the only code that knows who to tell. The one gap is that the ping
//! stops at the socket's edge — a phone in a pocket has no socket to hear
//! it on. This module is the ten lines that carry it across, and nothing
//! more.
//!
//! **The wake carries nothing, by construction.** There is no body
//! parameter anywhere in this file: [`wake`] takes an audience and that is
//! all it takes. So "the carrier learns *when*, never *what*" (promise 16)
//! is not a discipline somebody has to keep auditing — there is no code
//! path that could break it. A woken device connects and re-reads its own
//! views, which is where the words have always lived.
//!
//! **Nothing is stored.** No notice exists as data at any point, here or in
//! the log: `docs/notifications.md` opens with why (a stored notification
//! is a derivation frozen at write time, and the moment the world moves it
//! lies — the lesson `chunk`'s `conflicts_get` already paid for once). The
//! one record this feature writes is [`node_wake`](wake): the fact that we
//! poked, which is the box's own business. Who and why is not.
//!
//! ## The audience resolver
//!
//! `<home>/push.json` is auth's publication, beside `devices.json` and
//! `revoked.json` — the pattern every slepau already reads with an mtime
//! cache: stat on every ask, parse only when the mtime moved, so a write
//! is seen by the next read even inside one second. auth is the only
//! service that knows
//! roles, so `admin` rides along on the row and `@admins`
//! ([`Audience::Admins`]) is a filter rather than a question one service
//! has to ask another.
//!
//! The file holds bare endpoints, which are capability URLs — `keys/` is
//! already the folder with that duty, gitignored and owner-only.
//!
//! ## The budget's bottom layer
//!
//! **One wake per endpoint per burst, and it leaves after the burst**
//! ([`DEBOUNCE_SECS`], 5 seconds by default). A ping arms the
//! endpoint's wake for the quiet period ahead; every ping behind it re-arms
//! the same wake forward, so the delivery is one dial that goes out once the
//! pings settle. It never leaves before the burst is over, and the last event
//! of the burst is inside it rather than swallowed by the first. A wake is
//! **delayed** by this window; it is never **dropped** by it (`owed` puts a
//! ceiling on the delay, so a chatty endpoint still rings). There are no event
//! classes and no priorities here — "must not be muted" is the client's rule
//! about bubbles, not a latency promise this layer makes. A ping that resolves
//! to nobody (`news`) arms no wake at all, so a writer's own hand never
//! delays the answer that follows it.
//!
//! Honest residue, named rather than fixed: a ping with no author on it — a
//! peer's delivered ping, a nudge another service scoped to a name — still
//! comes back to the person it names, so their *other* devices can be woken
//! by a fact they already hold. That costs a fetch the debounce already
//! bounds, and the client half stays quiet about it ("in front means quiet",
//! the told-set).

use std::{
	collections::{HashMap, HashSet},
	env, fs,
	sync::{Mutex, RwLock},
	time::{Duration, SystemTime},
};

use lazy_static::lazy_static;
use log::{debug, error, info};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast::error::RecvError;

use crate::{
	socket::ResourceSender,
	utils::{LockRecover, MutexRecover, get_secs},
	vreji::log_node,
};

/// How long an endpoint's wake waits for its burst to settle, in seconds —
/// the default `DEBOUNCE_SECS` carries.
///
/// A turn's closing save and its pen's release, a fold's two resources, a
/// share and its ack: pings milliseconds apart, and one wake is what they
/// earn. Five seconds swallows exactly that — a burst — and no more: a chat is
/// a conversation, so a wake that waited half a minute to say *she finished*
/// would be a doorbell ringing after the guest has sat down. A second write
/// twenty seconds later is a second event, and it gets its own dial
/// (`docs/notifications.md`, "The budget").
const QUIET_DEFAULT: u64 = 5;

/// How many quiet periods one wake may be held for before it rings anyway.
/// Re-arming moves a deadline forward; this stops it being moved forever, so
/// a chatty endpoint is **delayed, never starved** ([`owed`]).
const REARMS: u64 = 3;

lazy_static! {
	/// **How long an endpoint's wake waits for the burst to settle** — the
	/// trailing window. A ping arms its endpoint's wake for `now + this`; every
	/// further ping re-arms the same wake forward, so a burst becomes one wake
	/// that goes out *after* the last event. An endpoint is never muted for the
	/// window: the pending wake is delayed, not dropped (`owed`), and the last
	/// event of a burst is never swallowed by the one before it.
	/// `PUSH_DEBOUNCE_SECS` still tunes it; the default is 5.
	pub static ref DEBOUNCE_SECS: u64 = env::var("PUSH_DEBOUNCE_SECS")
		.ok()
		.and_then(|v| v.parse().ok())
		.unwrap_or(QUIET_DEFAULT);
}

/// Where auth publishes the registry — flat in the box's home
/// ([`crate::home::file`]), beside `revoked.json` and `devices.json`,
/// which every slepau resolves for the same reason.
pub fn path() -> std::path::PathBuf { crate::home::file("push.json") }

/// How long we'll wait on a distributor before giving up on this wake.
///
/// A wake is best-effort by definition — the socket and the device's next
/// open are the truth — so a slow endpoint must never become a slow
/// service.
const DIAL_TIMEOUT: Duration = Duration::from_secs(10);

/// One device's registration, as auth publishes it.
///
/// `role` rides along because auth is the only service that knows standings
/// — as the word auth serializes (`member` · `admin` · `super`), since this
/// crate cannot see `auth::user::Role` and a bool could not tell an admin
/// from a super. Defaulted, so a registry file written before standings had
/// a name reads as a household of members until auth rewrites it, which it
/// does at every boot ([`auth::serve`] publishes the whole registry).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Registration {
	pub user: String,
	#[serde(default)]
	pub role: String,
	/// The capability URL the device handed us at enrollment.
	pub endpoint: String,
	/// `unifiedpush` today; `webpush` and `apns` are named in the design and
	/// are not built. An unknown kind is carried, never guessed at.
	pub kind: String,
}

/// Who a wake is for.
///
/// Deliberately closed: these are the shapes the design has, and a fourth
/// one would be a new audience nobody decided on.
#[derive(Debug, Clone)]
pub enum Audience {
	/// The keepers of the box — a box booked a join, safety turned red.
	/// Both are the machine's business, not the roster's
	/// (docs/auth_super.md, Decision 3).
	Supers,
	/// Everyone who runs the people, supers included: the ladder is ordered
	/// and an admin's audience is an admin's doors. Nothing wakes it today;
	/// it stays because the roster half of the box will want it.
	Admins,
	/// These members by name — what a [`crate::socket::ResourceMessage`]'s
	/// `users` set resolves to.
	Users(HashSet<String>),
}

#[derive(Default)]
struct Cache {
	/// The file's mtime the rows were read at; the stat runs on every ask,
	/// the parse only when it moved — and only a moved mtime takes the
	/// write lock, so a quiet ask answers under the read lock.
	mtime: Option<SystemTime>,
	rows: Vec<Registration>,
}

lazy_static! {
	static ref CACHE: RwLock<Cache> = RwLock::new(Cache::default());
	/// endpoint -> the wake it is owed. A ping arms one; every ping behind it
	/// re-arms the same one forward ([`arm`]).
	static ref PENDING: Mutex<HashMap<String, Pending>> = Default::default();
}

/// One endpoint's wake, waiting out its burst.
struct Pending {
	/// The second this wake is owed at. Every ping re-arms it forward, up to
	/// the cap; only a read of the very room it is about cancels it
	/// ([`settle`]).
	due_at: u64,
	/// When the first ping of the burst armed it — the floor the cap counts
	/// from, so a chatty endpoint cannot push the wake away forever.
	arm_at: u64,
	/// The registration to poke when the deadline arrives.
	row: Registration,
	/// The audience that armed it, for the log line ([`deliver`]).
	audience: Audience,
	/// **The resource of the ping that last armed it** — the
	/// [`crate::socket::ResourceMessage`]'s `message.resource`, as it went on
	/// the wire: `conversations/<id>`, or `""` for a wake that is about
	/// nothing in particular ([`wake`]). What a read settles against
	/// ([`settle`]): a wake owed for the very room that was read is one the
	/// device must not be rung for at all, and a wake owed for another room is
	/// left alone.
	resource: String,
}

/// Parse `path` into `cache` when `mtime` has moved since the rows were
/// read. The caller stat'ed already, so an ask costs one stat and the
/// write lock is only held by one that actually has something to parse.
fn reload(cache: &mut Cache, path: &str, mtime: Option<SystemTime>) {
	if mtime == cache.mtime {
		return;
	}

	match fs::read(path) {
		Ok(bytes) => match serde_json::from_slice::<Vec<Registration>>(&bytes) {
			Ok(rows) => {
				cache.mtime = mtime;
				cache.rows = rows;
			},
			// Keep what we knew and retry on the next change: a half-written
			// file must not silently unregister the whole family.
			Err(err) => error!("Parsing {path}: {err}"),
		},
		// No file at all is the ordinary state of a box nobody enrolled a
		// phone against, and it behaves exactly as it did before there were
		// any: nothing is woken, everything catches up on the next open.
		Err(_) => {
			cache.mtime = mtime;
			cache.rows.clear();
		},
	}
}

/// Every registration this box knows about.
///
/// The stat is cheap and runs on every ask, so a `push.json` written after
/// the last call is seen by the next one — the same second included, which
/// is what a phone enrolled and woken in one tick needs. Only the parse
/// waits for the mtime to move, and only a moved mtime takes the write
/// lock: a quiet registry answers under the read lock, so the pings of a
/// burst don't queue behind one another for a file that didn't change.
pub fn registrations() -> Vec<Registration> {
	registrations_at(&path().to_string_lossy())
}

/// [`registrations`] with the path in hand — the seam the cache cells drive,
/// so one test's scratch file is never another's registry.
fn registrations_at(path: &str) -> Vec<Registration> {
	let mtime = fs::metadata(path).and_then(|m| m.modified()).ok();
	{
		let cache = CACHE.rlock();
		if cache.mtime == mtime {
			return cache.rows.clone();
		}
	}
	let mut cache = CACHE.wlock();
	// An ask that raced us to the lock may have paid for this same mtime
	// already; what it read is this stat's answer.
	if cache.mtime != mtime {
		reload(&mut cache, path, mtime);
	}
	cache.rows.clone()
}

/// The resolver: an audience becomes the endpoints it names.
///
/// No service ever asks another service who someone is — the roles are on
/// the rows, because auth is the one that put them there.
pub fn resolve(audience: &Audience) -> Vec<Registration> {
	pick(&registrations(), audience)
}

fn pick(rows: &[Registration], audience: &Audience) -> Vec<Registration> {
	rows
		.iter()
		.filter(|row| match audience {
			Audience::Supers => row.role == "super",
			Audience::Admins => matches!(row.role.as_str(), "admin" | "super"),
			Audience::Users(users) => users.contains(&row.user),
		})
		.cloned()
		.collect()
}

/// When a wake first armed at `arm_at` and re-armed at `now` is owed: the
/// quiet period after the last ping, never past the cap.
///
/// **A wake may be delayed; it may never be dropped.** The quiet period is
/// what makes a burst one wake; the cap is what keeps a chatty endpoint from
/// re-arming its wake out of existence — it rings at worst every [`REARMS`]
/// quiet periods, so the device is told in the end.
fn owed(arm_at: u64, now: u64) -> u64 {
	let quiet = *DEBOUNCE_SECS;
	(now + quiet).min(arm_at + quiet * REARMS)
}

/// Arm — or re-arm — `endpoint`'s wake for `row` at `now`, remembering that
/// `resource` is what it is about. Answers the deadline it now holds.
///
/// A re-arm only moves the deadline — and the resource with it, since the
/// last ping is the one the wake is now owed for: the wake is never
/// cancelled by a ping, so nothing a ping carries is lost, and the task
/// already sleeping for the old deadline leaves the wake to the newer one
/// ([`wait_then_deliver`]). Only a read of that resource cancels it
/// ([`settle_at`]).
fn arm(
	pending: &mut HashMap<String, Pending>,
	row: Registration,
	audience: &Audience,
	resource: &str,
	now: u64,
) -> u64 {
	let entry = pending
		.entry(row.endpoint.clone())
		.or_insert_with(|| Pending {
			due_at: now,
			arm_at: now,
			row: row.clone(),
			audience: audience.clone(),
			resource: resource.to_string(),
		});
	entry.due_at = owed(entry.arm_at, now);
	entry.row = row;
	entry.audience = audience.clone();
	entry.resource = resource.to_string();
	entry.due_at
}

/// The wakes the clock has reached (`due_at <= now`), taken out of `pending`.
///
/// The pure half of the flusher: the sleeping task calls this when its
/// deadline arrives, so a cell can deliver at a fake `now` with no sleep.
fn ripe(pending: &mut HashMap<String, Pending>, now: u64) -> Vec<Pending> {
	let ready: Vec<String> = pending
		.iter()
		.filter(|(_, wake)| wake.due_at <= now)
		.map(|(endpoint, _)| endpoint.clone())
		.collect();
	ready
		.into_iter()
		.filter_map(|endpoint| pending.remove(&endpoint))
		.collect()
}

/// The pure half of [`settle`]: what one read of `room` does to the pending
/// wakes the audience's endpoints hold.
///
/// Answers the deadlines whose waiters the caller must spawn. A wake
/// **cancelled** answers nothing — its endpoint is owed nothing at all now —
/// and a wake **left alone** answers nothing too, being already owed for
/// something else. Only a fresh arm answers its own deadline.
///
/// `now` is handed in so a cell drives this with a fake clock and no sleeps,
/// exactly as [`arm`] and [`ripe`] are driven.
fn settle_at(
	pending: &mut HashMap<String, Pending>,
	rows: &[Registration],
	audience: &Audience,
	room: &str,
	now: u64,
) -> Vec<u64> {
	let resource = format!("conversations/{room}");
	let mut armed = Vec::new();
	for row in rows {
		// Read the state before touching it, so `pending` is never borrowed
		// twice: this endpoint is either waiting for this very room, waiting
		// for another, or owed nothing.
		match pending
			.get(&row.endpoint)
			.map(|wake| wake.resource == resource)
		{
			// The read reached the room before the wake did: that device was
			// never told, so it holds no bubble to take down and must not be
			// rung at all.
			Some(true) => {
				pending.remove(&row.endpoint);
			},
			// Owed for something else: re-arming it would only delay a wake
			// this read has nothing to say about.
			Some(false) => {},
			// Nothing pending: it may still hold a bubble from a wake that
			// has already gone out, so it is rung to fetch and take it down.
			None => armed.push(arm(pending, row.clone(), audience, &resource, now)),
		}
	}
	armed
}

fn client() -> &'static reqwest::Client {
	static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
	CLIENT.get_or_init(|| {
		reqwest::Client::builder()
			.timeout(DIAL_TIMEOUT)
			.build()
			.unwrap_or_default()
	})
}

/// **Wake whoever this concerns.** The primitive.
///
/// Best-effort and off the caller's thread: an emitter poking a phone must
/// never be an emitter waiting on one. Delivery failures are a debug line
/// and nothing else. The wake remembers no resource: auth's enrolment and
/// vreji's pulse are about the box, not a room, and no read settles them
/// ([`wake_of`], [`settle`]).
pub fn wake(audience: Audience) { wake_of(audience, "") }

/// [`wake`] for a ping that knows what it is about: `resource` — a
/// [`crate::socket::ResourceMessage`]'s `message.resource` — rides the
/// endpoint's pending wake ([`Pending::resource`]), so a member's own read of
/// that very room cancels it before it dials ([`settle`]). `""` is [`wake`]'s
/// own: a wake about nothing in particular, which no read ever settles.
fn wake_of(audience: Audience, resource: &str) {
	if tokio::runtime::Handle::try_current().is_err() {
		// No runtime is a test or a one-shot CLI, and neither has anybody to
		// wake. Silently doing nothing is right; panicking is not.
		return;
	}
	let resource = resource.to_string();
	tokio::spawn(async move {
		wake_now(audience, &resource);
	});
}

/// Resolve `audience`, arm a wake for each of its endpoints — owed for
/// `resource` — and start the task that delivers when the quiet has passed.
/// Answers how many endpoints were armed.
///
/// **Nothing is poked here.** The wake goes out from the task, once the burst
/// has settled (`owed`); a caller that wants to see the wire shape drives
/// `deliver` directly (the body cell).
pub fn wake_now(audience: Audience, resource: &str) -> usize {
	let rows = resolve(&audience);
	if rows.is_empty() {
		return 0;
	}
	let now = get_secs();
	let mut armed = Vec::with_capacity(rows.len());
	{
		let mut pending = PENDING.mlock();
		for row in rows {
			armed.push(arm(&mut pending, row, &audience, resource, now));
		}
	}
	for due_at in &armed {
		tokio::spawn(wait_then_deliver(*due_at));
	}
	armed.len()
}

/// **One read landed in `room`.** The member's look at a room is both the
/// reason their *other* devices are rung and the reason a wake still waiting
/// out its window must not go out at all.
///
/// For each endpoint the audience resolves to:
///
///   - a pending wake **for this very room** ([`Pending::resource`] ==
///     `conversations/{room}`) is cancelled: that device was never told about
///     the message, so there is no bubble to take down and it must not be rung
///     at all — the owner's *the phone is never woken at all*;
///   - a pending wake for **another** resource is left exactly as it is: it is
///     owed for something else, and re-arming it would only delay it;
///   - **no** pending wake arms one for this room: the device may be holding a
///     bubble from a wake that has already gone out, so it is rung to fetch —
///     and its own look takes that bubble down, which is the owner's *when
///     looked at all the bubbles from all devices should go away as well*.
///
/// **The window is the grace.** [`DEBOUNCE_SECS`] outlasts the client's own
/// mark delay (`web/apps/tavla/lib/read.js::MARK_DELAY`, pinned by
/// `the_node_window_outlasts_the_clients_mark`), so a reader's mark lands
/// while the write's wake is still waiting and cancels it: the bubble is
/// never drawn, rather than drawn and taken away.
///
/// Best-effort and off the caller's thread, exactly like [`wake`]: a reader
/// marking a page must never wait on a phone, and a process with no runtime
/// has nobody to ring.
pub fn settle(audience: Audience, room: &str) {
	if tokio::runtime::Handle::try_current().is_err() {
		return;
	}
	let room = room.to_string();
	tokio::spawn(async move {
		let rows = resolve(&audience);
		let now = get_secs();
		let armed = {
			let mut pending = PENDING.mlock();
			settle_at(&mut pending, &rows, &audience, &room, now)
		};
		for due_at in &armed {
			tokio::spawn(wait_then_deliver(*due_at));
		}
	});
}

/// Sleep out the quiet, then deliver every wake the clock has reached.
///
/// A task per arm is the simple shape, and the deadline it slept for is its
/// only identity: when it arrives, [`ripe`] takes the wakes whose deadline has
/// come — its own, unless a later ping re-armed that endpoint past this
/// moment, in which case the newer task owns it and this one finds nothing.
/// Waking a moment late and flushing whatever is ripe loses nothing: the push
/// carries no body, so a device that is told fetches everything.
async fn wait_then_deliver(due_at: u64) {
	loop {
		let now = get_secs();
		if now >= due_at {
			break;
		}
		tokio::time::sleep(Duration::from_secs(due_at - now)).await;
	}
	let wakes = {
		let mut pending = PENDING.mlock();
		ripe(&mut pending, get_secs())
	};
	for wake in wakes {
		deliver(vec![wake.row], &wake.audience).await;
	}
}

/// The POST half, once the audience is resolved and the quiet has passed.
///
/// Split out so a test can drive the wire shape without the registry file,
/// and no less private for it: like every other function here, it has no
/// parameter that could carry a body.
async fn deliver(rows: Vec<Registration>, audience: &Audience) -> usize {
	if rows.is_empty() {
		return 0;
	}

	// The one record the whole feature writes: *that* we poked, and for
	// which kind of audience. Not who, not why — those aren't the log's
	// business, and a notice has never existed as data to log anyway.
	let (admins, members) = match audience {
		Audience::Supers | Audience::Admins => (rows.len() as u64, 0),
		Audience::Users(_) => (0, rows.len() as u64),
	};
	log_node("node_wake", [admins, members, 0, 0, 0]);

	let mut poked = 0;
	for row in rows {
		// No body. Not "an empty body we remembered to send" — there is no
		// parameter anywhere in this module that could carry one.
		match client().post(&row.endpoint).send().await {
			// At `info`, not `debug`: the box keeps `info` and nothing sets
			// `RUST_LOG` on the unit, so a `debug!` here was a witness nobody
			// could read — a wake that reached a phone and one that never left
			// were the same silence in the journal, and a phone that stayed
			// quiet had no `why` anywhere to look at (owner, 2026-10-05). Both
			// outcomes say so now; *what* the wake was about stays unsaid, as
			// it always did.
			Ok(res) if res.status().is_success() => {
				poked += 1;
				info!("{} took a wake.", row.endpoint);
			},
			Ok(res) => info!("{} said {} to a wake.", row.endpoint, res.status()),
			Err(err) => info!("Couldn't reach {}: {err}", row.endpoint),
		}
	}
	poked
}

/// What a ping means to the pusher: news for named people, or a nudge.
///
/// The whole rule, in one place so it can be pinned. A message carrying
/// `users` was already resolved at the emitter by the only code that knows
/// who to tell, so it is news. One without names nobody — it is a cache
/// nudge for whoever happens to be connected, and lanli's shelf pings are
/// deliberately that shape: a shelf pass must never be a reason to buzz a
/// phone in a pocket.
///
/// **The author drops out.** A write is news for the room but never for the
/// hand that wrote it — your own words make nothing unread
/// (`docs/tavla.md` §5) — so the author of the write is removed before the
/// audience resolves. A ping naming only its own author resolves to nobody,
/// and `None` here means `wake` is never called at all: no wake is armed for
/// that endpoint, so the answer the write was waiting on is not held behind
/// the write before it.
///
/// **And so does a member already caught up**
/// ([`crate::socket::ResourceMessage::caught_up`]): their device hears the
/// ping on the socket, so their view settles, but a wake for words they have
/// already read could only say nothing (`view::due`, §5/§6). Subtracting them
/// here is what lets the socket leg carry every member while the wake stays
/// the smaller audience it always was.
///
/// **And a ping that marks itself `wake: false` resolves to nobody.** A turn
/// still answering pings the room's sockets as each intermediate step lands —
/// a tool call, a step's thinking, a partial burst — and a phone rung there
/// would buzz before the answer exists; the answer's own wake is the ping the
/// turn's end makes (`conversation::save_conversation_quiet`, the owner's
/// report). The socket leg is unchanged: the members it names still fetch and
/// settle ([`crate::socket::ResourceMessage::wake`]).
///
/// Public so a service's emit boundary can pin it: chunk's
/// `socket::tests::a_persons_write_names_its_author` drives this over the
/// very [`crate::socket::ResourceMessage`] its door puts on the wire, so the
/// author carrying the writer is asserted where the ping is born, not only
/// here.
pub fn news(message: &crate::socket::ResourceMessage) -> Option<Audience> {
	if !message.wake {
		return None;
	}
	let mut users = message.users.clone()?;
	if let Some(author) = message.author.as_deref() {
		users.remove(author);
	}
	for member in &message.caught_up {
		users.remove(member);
	}
	(!users.is_empty()).then_some(Audience::Users(users))
}

/// The adapter for socketed services: one more subscriber beside the
/// socket loops.
///
/// A [`crate::socket::ResourceMessage`] carrying `users` is news for named
/// people, so it becomes a wake. One without is a cache nudge for whoever
/// happens to be connected — lanli's shelf pings, for one — and the pusher
/// rightly ignores it. Nothing here invents an event; it forwards the ones
/// the emitters already resolved.
///
/// The ping's own `resource` rides the wake it arms ([`wake_of`]), so a
/// member who reads that room before the window is out cancels the wake
/// instead of being rung for words they have already seen ([`settle`]).
pub fn subscribe(tx_resource: ResourceSender) {
	if tokio::runtime::Handle::try_current().is_err() {
		// The same courtesy [`wake`] extends, for the same reason: a process
		// with no runtime has nobody to wake, and quietly doing nothing beats
		// panicking at a caller who only wanted the pings forwarded.
		return;
	}
	let mut rx = tx_resource.subscribe();
	tokio::spawn(async move {
		loop {
			match rx.recv().await {
				Ok(message) => {
					if let Some(audience) = news(&message) {
						wake_of(audience, &message.message.resource);
					}
				},
				// A wake we lagged past is a wake we don't owe: the device
				// fetches everything when it lands anyway, and the pings we
				// missed were about the very views it will re-read.
				Err(RecvError::Lagged(n)) => debug!("The pusher lagged {n} pings."),
				Err(RecvError::Closed) => break,
			}
		}
	});
}

#[cfg(test)]
mod tests {
	use std::{
		io::Write,
		sync::{
			Arc,
			atomic::{AtomicU64, Ordering},
			mpsc,
		},
	};

	use axum::{
		Router,
		http::{HeaderMap, StatusCode},
		routing::post,
	};

	use super::*;
	use crate::test_env::TmpDir;

	/// The cells that drive the one process-wide cache. `CACHE` is a static,
	/// so they take turns when a runner puts them in one process (`cargo
	/// test` beside nextest's one-process-per-test).
	static CACHE_ASKS: Mutex<()> = Mutex::new(());

	fn row(user: &str, role: &str, endpoint: &str) -> Registration {
		Registration {
			user: user.into(),
			role: role.into(),
			endpoint: endpoint.into(),
			kind: "unifiedpush".into(),
		}
	}

	fn write_registry(dir: &TmpDir, rows: &[Registration]) -> String {
		let path = dir.path().join("push.json");
		let mut f = fs::File::create(&path).unwrap();
		f.write_all(&serde_json::to_vec(rows).unwrap()).unwrap();
		path.to_string_lossy().into_owned()
	}

	/// The mtime [`reload`] compares against, for the callers that stat for
	/// themselves ([`registrations_at`] does its own).
	fn mtime(path: &str) -> Option<SystemTime> {
		fs::metadata(path).and_then(|m| m.modified()).ok()
	}

	#[test]
	fn admins_resolve_to_the_admins_and_nobody_else() {
		let rows = [
			row("anna", "admin", "https://up.example/anna"),
			row("john", "member", "https://up.example/john"),
		];
		let got = pick(&rows, &Audience::Admins);
		assert_eq!(got.len(), 1);
		assert_eq!(got[0].user, "anna");
	}

	/// **The two audiences are one ladder, not two lists.** A super runs the
	/// people too, so an admin's wake reaches them; an admin does not have
	/// the box, so a super's wake does not reach an admin
	/// (docs/auth_super.md, Decision 3).
	#[test]
	fn supers_are_woken_alone_and_admins_wake_them_too() {
		let rows = [
			row("nina", "super", "https://up.example/nina"),
			row("anna", "admin", "https://up.example/anna"),
			row("john", "member", "https://up.example/john"),
		];

		let supers = pick(&rows, &Audience::Supers);
		assert_eq!(supers.len(), 1, "only the keeper of the box");
		assert_eq!(supers[0].user, "nina");

		let admins = pick(&rows, &Audience::Admins);
		assert_eq!(
			admins.iter().map(|r| r.user.as_str()).collect::<Vec<_>>(),
			["nina", "anna"],
			"the ladder is ordered: a super holds an admin's doors"
		);
	}

	/// A registry written before standings had a name reads as a household
	/// of members: nobody is woken by a role audience until auth republishes
	/// it, which it does at every boot. The alternative — guessing — would
	/// ring the wrong phone.
	#[test]
	fn a_row_with_no_standing_is_nobodys_admin() {
		let old: Registration =
			serde_json::from_str(r#"{"user":"anna","admin":true,"endpoint":"https://up.example/anna","kind":"unifiedpush"}"#)
				.expect("a pre-role row still reads");
		assert_eq!(old.role, "");
		assert!(pick(std::slice::from_ref(&old), &Audience::Admins).is_empty());
		assert!(pick(&[old], &Audience::Supers).is_empty());
	}

	#[test]
	fn a_named_audience_resolves_to_that_persons_devices_and_stops_there() {
		let rows = [
			row("anna", "admin", "https://up.example/anna-phone"),
			row("anna", "admin", "https://up.example/anna-tablet"),
			row("john", "member", "https://up.example/john"),
		];
		let got = pick(&rows, &Audience::Users(["anna".to_string()].into()));
		assert_eq!(got.len(), 2);
		assert!(got.iter().all(|r| r.user == "anna"));
	}

	/// A box nobody ever enrolled a phone against behaves exactly as it did
	/// before there were any: the file isn't there, and nothing is woken.
	#[test]
	fn a_registry_that_isnt_there_registers_nobody() {
		let dir = TmpDir::new("push", "absent");
		let path = dir.path().join("push.json");
		let path = path.to_string_lossy();
		let mut cache = Cache::default();
		reload(&mut cache, &path, mtime(&path));
		assert!(cache.rows.is_empty());
		assert!(pick(&cache.rows, &Audience::Admins).is_empty());
	}

	/// Half a file is not "no devices" — it's a file we caught mid-write.
	/// Un-registering the whole family over it would be the worst possible
	/// reading of a race auth's next publish fixes on its own.
	#[test]
	fn a_half_written_registry_keeps_the_last_one_in_force() {
		let dir = TmpDir::new("push", "torn");
		let path = write_registry(&dir, &[row("anna", "admin", "https://up.example/anna")]);

		let mut cache = Cache::default();
		reload(&mut cache, &path, mtime(&path));
		assert_eq!(cache.rows.len(), 1);

		fs::write(&path, b"[{\"user\": \"an").unwrap();
		reload(&mut cache, &path, mtime(&path));
		assert_eq!(cache.rows.len(), 1, "the last good registry still stands");
		assert_eq!(cache.rows[0].user, "anna");
	}

	/// **A registry written after the last read is seen at once** — the same
	/// second included. Auth writes `push.json` and may poke the node in the
	/// same tick; a cache keyed on the wall-clock second hid that enrolment
	/// until the next second (the restore-drill wake found this the hard
	/// way).
	#[test]
	fn a_registry_written_after_the_last_read_is_seen_at_once() {
		let _asks = CACHE_ASKS.mlock();
		let dir = TmpDir::new("push", "same_second");
		let path = write_registry(&dir, &[row("anna", "admin", "https://up.example/anna")]);
		assert_eq!(registrations_at(&path).len(), 1);

		write_registry(&dir, &[
			row("anna", "admin", "https://up.example/anna"),
			row("john", "member", "https://up.example/john"),
		]);
		assert_eq!(
			registrations_at(&path).len(),
			2,
			"the second row lands without waiting for the clock"
		);
	}

	/// **A quiet registry costs no lock.** Freshness is a stat, so the answer
	/// for a file that didn't move comes from under the read lock — an ask
	/// must not queue behind the write lock a parse would take. The guard
	/// held here is a reader, so a `registrations_at` that answers while it
	/// stands is the many-readers path the every-ask write lock had given up.
	#[test]
	fn a_quiet_registry_is_answered_while_the_cache_is_read() {
		let _asks = CACHE_ASKS.mlock();
		let dir = TmpDir::new("push", "read_lock");
		let path = write_registry(&dir, &[row("anna", "admin", "https://up.example/anna")]);
		assert_eq!(registrations_at(&path).len(), 1, "the cache is warm");

		let held = CACHE.rlock();
		let (tx, rx) = mpsc::channel();
		let asked = path.clone();
		std::thread::spawn(move || {
			tx.send(registrations_at(&asked)).unwrap();
		});
		let rows = rx
			.recv_timeout(Duration::from_secs(5))
			.expect("the ask queued on the write lock");
		assert_eq!(rows.len(), 1);
		drop(held);
	}

	/// **A burst becomes one wake, and it leaves after the burst.** A turn's
	/// closing save and its pen's release, a fold's two resources — pings
	/// milliseconds apart — are one dial, and it goes out once the endpoint has
	/// been quiet for [`DEBOUNCE_SECS`]. The fake clock is the point: pings land
	/// at t, t+1, t+2 and nothing is owed at their own second.
	#[test]
	fn a_burst_is_one_wake_after_it_settles() {
		let quiet = *DEBOUNCE_SECS;
		let t = 1_000_000;
		let mut pending = HashMap::new();
		let rows = [row("anna", "admin", "https://up.example/burst")];
		let audience = Audience::Admins;

		for at in [t, t + 1, t + 2] {
			arm(&mut pending, rows[0].clone(), &audience, "", at);
			assert!(
				ripe(&mut pending, at).is_empty(),
				"nothing is owed while the burst is still going"
			);
		}
		assert_eq!(
			ripe(&mut pending, t + 2 + quiet - 1).len(),
			0,
			"the quiet has not passed yet"
		);
		assert_eq!(
			ripe(&mut pending, t + 2 + quiet).len(),
			1,
			"one wake, once the endpoint settles"
		);
		assert!(pending.is_empty(), "and the endpoint is owed nothing more");
	}

	/// **A write twenty seconds after another is its own wake.** The owner's case
	/// (2026-10-05): *if someone writes something to me and then types something
	/// else 20 s later I'm only gonna get a notification for that first
	/// message* — the leading mute swallowed the second. A quiet period a fifth
	/// of that gap leaves the first wake on its own deadline and arms a *second*
	/// for the later write, so both are told and neither is inside the other's
	/// window. What the quiet collapses is a burst — pings milliseconds apart —
	/// and nothing wider.
	#[test]
	fn a_write_twenty_seconds_after_another_is_its_own_wake() {
		let quiet = *DEBOUNCE_SECS;
		assert!(
			quiet < 20,
			"this cell drives a twenty-second gap, so the quiet must fit inside it"
		);
		let t = 2_000_000;
		let mut pending = HashMap::new();
		let rows = [row("anna", "admin", "https://up.example/twenty")];
		let audience = Audience::Admins;

		let first = arm(&mut pending, rows[0].clone(), &audience, "", t);
		assert_eq!(first, t + quiet, "armed to leave after the quiet");
		assert_eq!(
			ripe(&mut pending, t + quiet).len(),
			1,
			"the first write's wake leaves on its own deadline"
		);
		assert!(
			pending.is_empty(),
			"and it leaves nothing behind to swallow the next write"
		);

		let second = arm(&mut pending, rows[0].clone(), &audience, "", t + 20);
		assert_eq!(
			second,
			t + 20 + quiet,
			"the later write arms a wake of its own"
		);
		assert_eq!(
			ripe(&mut pending, second).len(),
			1,
			"and it leaves too: two writes, two tellings, none swallowed"
		);
	}

	/// **A chatty endpoint is delayed, never starved.** Pings every second keep
	/// re-arming the wake, but only up to [`REARMS`] quiet periods past the
	/// first, so the device is told in the end — a wake that can never leave is
	/// a wake that was dropped.
	#[test]
	fn a_chatty_endpoint_still_rings_at_the_cap() {
		let quiet = *DEBOUNCE_SECS;
		let cap = quiet * REARMS;
		let t = 3_000_000;
		let mut pending = HashMap::new();
		let rows = [row("anna", "admin", "https://up.example/chatty")];
		let audience = Audience::Admins;

		let mut owed_at = 0;
		for now in t..t + cap + 5 {
			owed_at = arm(&mut pending, rows[0].clone(), &audience, "", now);
		}
		assert_eq!(owed_at, t + cap, "re-arming is capped at the first ping");
		assert_eq!(
			ripe(&mut pending, t + cap).len(),
			1,
			"the wake rings at the cap even though the pings never stop"
		);
	}

	/// **The flusher leaves at the deadline.** The pure collapse answers *what*
	/// is owed; this drives the task `wake_now` starts to the POST — on a
	/// deadline already past, so the cell does not wait out the quiet.
	#[tokio::test]
	async fn the_flusher_leaves_once_the_deadline_has_come() {
		let seen = Arc::new(AtomicU64::new(0));
		let record = seen.clone();
		let app = Router::new().route(
			"/wake",
			post(move || {
				let record = record.clone();
				async move {
					record.fetch_add(1, Ordering::SeqCst);
					"ok"
				}
			}),
		);
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let addr = listener.local_addr().unwrap();
		tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

		let now = get_secs();
		let quiet = *DEBOUNCE_SECS;
		{
			let mut pending = PENDING.mlock();
			// Armed long enough ago that its quiet has already passed.
			arm(
				&mut pending,
				row("anna", "admin", &format!("http://{addr}/wake")),
				&Audience::Admins,
				"",
				now - quiet - 1,
			);
		}
		assert_eq!(seen.load(Ordering::SeqCst), 0, "nothing has left yet");
		wait_then_deliver(now - 1).await;
		assert_eq!(
			seen.load(Ordering::SeqCst),
			1,
			"the wake left at its deadline"
		);
		assert!(
			PENDING.mlock().is_empty(),
			"and the endpoint is owed nothing more"
		);
	}

	/// **The privacy promise, pinned.** A recording endpoint stands in for a
	/// distributor and asserts what actually arrived: no bytes, and a
	/// `content-length` that says so. There is no parameter in this module
	/// that could put anything there — this test is the proof that stays
	/// true when somebody refactors it.
	#[tokio::test]
	async fn a_wake_carries_no_body_at_all() {
		// `MAX` is "the handler never ran" — an assertion that passes because
		// nothing arrived is the one way this test could lie.
		let seen = Arc::new(AtomicU64::new(u64::MAX));
		let body_len = Arc::new(AtomicU64::new(u64::MAX));
		let (s, b) = (seen.clone(), body_len.clone());

		let app = Router::new().route(
			"/wake",
			post(move |headers: HeaderMap, body: axum::body::Bytes| {
				let (s, b) = (s.clone(), b.clone());
				async move {
					// Absent is as good as zero — neither carries anything — so
					// both record 0 and a *present* header that isn't 0 fails.
					let len = match headers.get("content-length") {
						None => 0,
						Some(v) => v.to_str().unwrap().parse::<u64>().unwrap(),
					};
					s.store(len, Ordering::SeqCst);
					b.store(body.len() as u64, Ordering::SeqCst);
					"ok"
				}
			}),
		);
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let addr = listener.local_addr().unwrap();
		tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

		let poked = deliver(
			vec![row("anna", "admin", &format!("http://{addr}/wake"))],
			&Audience::Admins,
		)
		.await;

		assert_eq!(poked, 1);
		assert_ne!(
			body_len.load(Ordering::SeqCst),
			u64::MAX,
			"the recording endpoint never ran, so this test proved nothing"
		);
		assert_eq!(seen.load(Ordering::SeqCst), 0, "content-length: 0");
		assert_eq!(body_len.load(Ordering::SeqCst), 0, "not one byte of body");
	}

	/// **A dial says where it landed, where the box can read it.** The
	/// owner's node runs at `info` with no `RUST_LOG` on the unit, so the
	/// `debug!` lines here were no witness at all: a wake that reached a
	/// phone and one that never left were the same empty journal, and a
	/// phone that stayed silent had no `why` anywhere to look at. Both
	/// outcomes now say so at `info`. `cargo test` installs no logger, so
	/// the cell installs one and reads it.
	#[tokio::test]
	async fn a_dial_says_where_it_landed() {
		static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());
		struct Dial;
		impl log::Log for Dial {
			fn enabled(&self, metadata: &log::Metadata) -> bool {
				metadata.level() <= log::Level::Info
			}
			fn log(&self, record: &log::Record) {
				SAID.mlock().push(record.args().to_string());
			}
			fn flush(&self) {}
		}
		// One logger per process: a cell that installed first would win, and
		// that is the `.ok()`. Nothing else in this crate installs one.
		let _ = log::set_boxed_logger(Box::new(Dial));
		log::set_max_level(log::LevelFilter::Info);

		// The endpoint that takes the wake, one that refuses it, and one that
		// is not there at all: the three outcomes the loop can reach.
		let app = Router::new().route("/ok", post(|| async { "ok" })).route(
			"/no",
			post(|| async { (StatusCode::INTERNAL_SERVER_ERROR, "no") }),
		);
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let addr = listener.local_addr().unwrap();
		tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

		let ok = format!("http://{addr}/ok");
		let no = format!("http://{addr}/no");
		// Port 0 is the one address no listener can hold, so the dial fails
		// without the cell poking a port somebody might own.
		let gone = "http://127.0.0.1:0/wake".to_string();
		let poked = deliver(
			vec![
				row("anna", "admin", &ok),
				row("john", "member", &no),
				row("nina", "super", &gone),
			],
			&Audience::Admins,
		)
		.await;
		assert_eq!(poked, 1, "exactly the endpoint that took it");

		let said = SAID.mlock().clone();
		assert!(
			said
				.iter()
				.any(|line| line == &format!("{ok} took a wake.")),
			"a wake that landed says so: {said:?}"
		);
		assert!(
			said
				.iter()
				.any(|line| line.starts_with(&format!("{no} said 500"))),
			"and one the endpoint refused says so too: {said:?}"
		);
		assert!(
			said
				.iter()
				.any(|line| line.starts_with(&format!("Couldn't reach {gone}"))),
			"and one that never left does not go unnamed: {said:?}"
		);
	}

	/// **lanli's shelf pings stay at the socket's edge.** An unaddressed
	/// ping names nobody, so there is nobody to wake — the librarian
	/// reading a shelf must never be a reason a phone buzzes. This is the
	/// pin under `docs/notifications.md`'s withdrawn row: lanli's stream
	/// carries no notification, by construction rather than by restraint.
	#[test]
	fn an_unaddressed_ping_is_a_nudge_and_wakes_nobody() {
		let nudge = crate::socket::ResourceMessage::from("facets");
		assert!(nudge.users.is_none(), "lanli's pings name nobody");
		assert!(news(&nudge).is_none(), "so the pusher lets them pass");
	}

	/// The other half: a ping the emitter *did* address is news, and the
	/// audience is exactly the set it named — the pusher invents nobody.
	#[test]
	fn an_addressed_ping_is_news_for_exactly_who_it_names() {
		let told: std::collections::HashSet<String> =
			["anna".to_string(), "john".to_string()].into();
		let ping = crate::socket::ResourceMessage::from(("chunks", told.clone()));
		match news(&ping) {
			Some(Audience::Users(users)) => assert_eq!(users, told),
			other => panic!("an addressed ping should be news: {other:?}"),
		}
	}

	/// **The writer is never woken by their own write** — the room hears it,
	/// the hand that wrote it does not (`docs/tavla.md` §5: your own words make
	/// nothing unread). A ping naming only its author resolves to nobody.
	#[test]
	fn a_ping_by_its_own_author_wakes_everyone_but_them() {
		let room: HashSet<String> = ["anna", "john"].map(str::to_string).into();
		let mut ping = crate::socket::ResourceMessage::from(("conversations", room));
		ping.author = Some("anna".into());
		match news(&ping) {
			Some(Audience::Users(users)) => assert_eq!(
				users,
				HashSet::from(["john".to_string()]),
				"the room minus the writer"
			),
			other => panic!("anna's write is news for the room: {other:?}"),
		}

		// A room of one: the writer's own message rings nobody at all.
		let alone: HashSet<String> = ["anna"].map(str::to_string).into();
		let mut ping = crate::socket::ResourceMessage::from(("conversations", alone));
		ping.author = Some("anna".into());
		assert!(
			news(&ping).is_none(),
			"a room that is only the writer has nobody else to tell"
		);
	}

	/// **A member already caught up is left out of the wake beside the author**
	/// (`docs/tavla.md` §5/§6). A room ping reaches every live socket — the
	/// writer's own device and the member who has read it included, so their
	/// views settle — but `caught_up` marks the ones `view::due` left out, and
	/// the pusher subtracts them here, beside [`ResourceMessage::author`]. When
	/// the writer and the caught-up member are the whole room, nobody is left
	/// to wake; when somebody else is behind, the wake is exactly them.
	#[test]
	fn a_caught_up_member_is_left_out_of_the_wake_beside_the_author() {
		// anna wrote it, bo has read it: the room is on the wire, the wake is
		// nobody.
		let room: HashSet<String> = ["anna", "bo"].map(str::to_string).into();
		let mut ping = crate::socket::ResourceMessage::from(("conversations", room));
		ping.author = Some("anna".into());
		ping.caught_up = HashSet::from(["bo".to_string()]);
		assert!(
			news(&ping).is_none(),
			"every member left is the writer or already caught up"
		);

		// cy is behind: the wake is the room that is not caught up.
		let room: HashSet<String> = ["anna", "bo", "cy"].map(str::to_string).into();
		let mut ping = crate::socket::ResourceMessage::from(("conversations", room));
		ping.author = Some("anna".into());
		ping.caught_up = HashSet::from(["bo".to_string()]);
		match news(&ping) {
			Some(Audience::Users(users)) => assert_eq!(
				users,
				HashSet::from(["cy".to_string()]),
				"the caught-up member stays off the wake"
			),
			other => panic!("somebody behind is news: {other:?}"),
		}
	}

	/// **A ping marked `wake: false` arms nothing.** A turn still answering makes
	/// one of these as each intermediate step lands — a tool call, a step's
	/// thinking — so the room's sockets are told and **no phone is rung until the
	/// answer stands** (`crate::socket::ResourceMessage::wake`, the owner's
	/// report). The same ping with its wake left armed is the answer's own news.
	#[test]
	fn a_socket_only_ping_wakes_nobody() {
		let room: HashSet<String> = ["anna"].map(str::to_string).into();
		let mut landing = crate::socket::ResourceMessage::from(("conversations", room));
		landing.author = Some("Lyra".into());
		landing.wake = false;
		assert!(
			news(&landing).is_none(),
			"a socket-only ping resolves to nobody, whatever it names"
		);

		// The answer's own landing, one state later: the wake is armed.
		let mut answer = crate::socket::ResourceMessage::from((
			"conversations",
			HashSet::from(["anna".to_string()]),
		));
		answer.author = Some("Lyra".into());
		assert!(
			news(&answer).is_some(),
			"the answer's landing is news for the person"
		);
	}

	/// **The box's answer is the wake this feature exists for.** Its author is
	/// the box's own name, which is no registry row, so removing it leaves the
	/// person in the audience — the half of the rule that must not be got
	/// backwards (`docs/notifications.md`, the chat row).
	#[test]
	fn the_boxes_write_wakes_the_person() {
		let asked: HashSet<String> = ["anna"].map(str::to_string).into();
		let mut ping = crate::socket::ResourceMessage::from(("conversations", asked));
		ping.author = Some("Lyra".into());
		match news(&ping) {
			Some(Audience::Users(users)) => {
				assert_eq!(users, HashSet::from(["anna".to_string()]));
			},
			other => panic!("the answer is news for the person: {other:?}"),
		}
	}

	/// **A ping that wakes nobody arms no wake** — the reason the author is
	/// resolved out before [`wake`], not after. The person's own write resolves
	/// to no audience, so no endpoint is armed and nothing waits on it; the
	/// box's answer, a minute later, arms the person's wake and it leaves after
	/// the answer's own quiet (`docs/notifications.md`, "The budget").
	///
	/// This is the bug, and the fake clock is the point: with the author left
	/// in, the person's own ping would arm a wake for their endpoint and the
	/// answer sixty seconds later would be swallowed by it.
	#[test]
	fn a_ping_that_wakes_nobody_arms_no_wake() {
		let quiet = *DEBOUNCE_SECS;
		let t = 4_000_000;
		let mut pending: HashMap<String, Pending> = HashMap::new();
		let row = row("anna", "member", "https://up.example/unspent");
		let to = |author: &str| {
			let mut ping = crate::socket::ResourceMessage::from((
				"conversations",
				HashSet::from(["anna".to_string()]),
			));
			ping.author = Some(author.into());
			ping
		};

		// The person's own write: news for nobody, so `wake` is never called.
		if let Some(audience) = news(&to("anna")) {
			arm(&mut pending, row.clone(), &audience, "", t);
		}
		assert!(pending.is_empty(), "your own write arms nothing");

		// The box's answer a minute later: it arms a wake of its own, with
		// nothing of the person's own write in front of it.
		let audience = news(&to("Lyra")).expect("the answer is news for the person");
		arm(&mut pending, row, &audience, "", t + 60);
		assert_eq!(
			ripe(&mut pending, t + 60 + quiet).len(),
			1,
			"the answer's wake is not inside a window the quiet ping left behind"
		);
	}

	// ── A read settles the room ([`settle`], [`settle_at`]) ───────────────

	/// **A read cancels a wake still waiting for that very room.** The device
	/// that was never told about the message holds no bubble to take down, so
	/// it must not be rung at all — not rung late, not rung with a note: no
	/// wake is left and no waiter is spawned for it.
	#[test]
	fn a_read_cancels_a_wake_still_waiting_for_that_room() {
		let t = 5_000_000;
		let mut pending = HashMap::new();
		let rows = [row("anna", "member", "https://up.example/waiter")];
		let audience = Audience::Users(["anna".to_string()].into());

		arm(
			&mut pending,
			rows[0].clone(),
			&audience,
			"conversations/r",
			t,
		);
		assert_eq!(pending.len(), 1, "the write armed the device");

		let armed = settle_at(&mut pending, &rows, &audience, "r", t + 1);
		assert!(
			armed.is_empty(),
			"a read rings nobody the write had already armed"
		);
		assert!(
			pending.is_empty(),
			"the wake is gone, not merely settled forward"
		);
	}

	/// **A read rings a device that holds no wake.** A device that has been
	/// rung before and not looked yet is holding a bubble, so the read arms it
	/// one — that is how its own look takes the bubble down.
	#[test]
	fn a_read_rings_a_device_that_holds_no_wake() {
		let t = 5_000_001;
		let mut pending = HashMap::new();
		let rows = [row("anna", "member", "https://up.example/holder")];
		let audience = Audience::Users(["anna".to_string()].into());

		let armed = settle_at(&mut pending, &rows, &audience, "r", t);
		assert_eq!(armed.len(), 1, "the other device is rung once");
		let wake = pending
			.get("https://up.example/holder")
			.expect("the device is armed for the room that was read");
		assert_eq!(wake.resource, "conversations/r");
		assert_eq!(
			armed[0], wake.due_at,
			"and for the deadline it was armed at"
		);
	}

	/// **A read leaves another room's wake alone.** The device is owed a wake
	/// for something else: re-arming it would only push that one out, and
	/// cancelling it would lose it.
	#[test]
	fn a_read_leaves_another_rooms_wake_alone() {
		let t = 5_000_002;
		let mut pending = HashMap::new();
		let rows = [row("anna", "member", "https://up.example/elsewhere")];
		let audience = Audience::Users(["anna".to_string()].into());

		let held = arm(
			&mut pending,
			rows[0].clone(),
			&audience,
			"conversations/other",
			t,
		);
		let armed = settle_at(&mut pending, &rows, &audience, "r", t + 1);
		assert!(armed.is_empty(), "nothing new is owed");
		let wake = &pending["https://up.example/elsewhere"];
		assert_eq!(wake.resource, "conversations/other", "still that room's");
		assert_eq!(wake.due_at, held, "and on the deadline it already held");
	}

	/// **A read for one person settles only that person's endpoints.** The
	/// audience is resolved first (`pick`), and a member who is not in it keeps
	/// their own wake for the very same room — somebody else's read is not
	/// theirs to cancel.
	#[test]
	fn a_read_for_one_person_does_not_settle_another() {
		let t = 5_000_003;
		let rows = [
			row("anna", "member", "https://up.example/anna"),
			row("john", "member", "https://up.example/john"),
		];
		let who = Audience::Users(["anna".to_string()].into());
		let mut pending = HashMap::new();

		// John's own wake for the room, waiting out its window.
		arm(&mut pending, rows[1].clone(), &who, "conversations/r", t);
		let armed = settle_at(&mut pending, &pick(&rows, &who), &who, "r", t + 1);

		assert_eq!(armed.len(), 1, "anna, who has nothing pending, is armed");
		assert_eq!(
			armed[0], pending["https://up.example/anna"].due_at,
			"for her own deadline"
		);
		assert!(
			pending.contains_key("https://up.example/john"),
			"john's wake for the same room is his, not another member's to cancel"
		);
	}

	/// **The pusher's window outlasts the client's mark.** A reader's mark is
	/// debounced by `MARK_DELAY` milliseconds on the device
	/// (`web/apps/tavla/lib/read.js`), and [`settle`] is only a way to take a
	/// bubble down because that mark can land *before* the wake goes out. A
	/// window shorter than the mark would dial first: the member sees a bubble
	/// appear and vanish, and the read that was meant to cancel it arrives at a
	/// device that has already been rung.
	#[test]
	fn the_node_window_outlasts_the_clients_mark() {
		let js = include_str!("../../web/apps/tavla/lib/read.js");
		let mark_ms: u64 = js
			.lines()
			.find_map(|line| line.trim().strip_prefix("export const MARK_DELAY ="))
			.expect("read.js still names MARK_DELAY")
			.trim()
			.trim_end_matches(';')
			.parse()
			.expect("MARK_DELAY is a whole number of milliseconds");
		assert!(
			*DEBOUNCE_SECS > mark_ms / 1000,
			"the pusher's {}s window must outlast the client's {mark_ms}ms mark, \
			 or the dial beats the mark and the bubble the read was meant to \
			 cancel is already on the screen",
			*DEBOUNCE_SECS
		);
	}

	/// A distributor that's gone is not an error anybody hears about: the
	/// device learns on its next open, which is exactly today's floor.
	#[tokio::test]
	async fn a_dead_distributor_costs_nothing_but_the_wake() {
		let poked = deliver(
			vec![row("anna", "admin", "http://127.0.0.1:1/nobody-home")],
			&Audience::Admins,
		)
		.await;
		assert_eq!(poked, 0);
	}
}
