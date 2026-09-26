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
//! `keys/push.json` is auth's publication, beside `devices.json` and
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
//! One wake per endpoint per window ([`DEBOUNCE_SECS`], 5 minutes by
//! default). Collapsing is lossless: the push carries nothing and the woken
//! device fetches *all* its views, so a second wake inside the window would
//! tell it precisely what the first one did. There are no event classes and
//! no priorities here — "must not be muted" is the client's rule about
//! bubbles, not a latency promise this layer makes.
//!
//! Honest residue, named rather than fixed: a member's own write comes back
//! as a ping addressed to them, so their *other* devices are woken by their
//! own hand. That costs a fetch the debounce already bounds, and the client
//! half stays quiet about it ("in front means quiet", the told-set).

use std::{
	collections::{HashMap, HashSet},
	env, fs,
	sync::{Mutex, RwLock},
	time::{Duration, SystemTime},
};

use lazy_static::lazy_static;
use log::{debug, error};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast::error::RecvError;

use crate::{
	socket::ResourceSender,
	utils::{LockRecover, MutexRecover, get_secs},
	vreji::log_node,
};

lazy_static! {
	/// Where auth publishes the registry — beside `revoked.json` and
	/// `devices.json`, for the same reason: `keys/` is the one folder every
	/// slepau already resolves identically.
	pub static ref PUSH_PATH: String =
		env::var("PUSH_PATH").unwrap_or_else(|_| "keys/push.json".into());

	/// One wake per endpoint per this many seconds.
	pub static ref DEBOUNCE_SECS: u64 = env::var("PUSH_DEBOUNCE_SECS")
		.ok()
		.and_then(|v| v.parse().ok())
		.unwrap_or(300);
}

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
	/// endpoint -> the second we last poked it.
	static ref LAST_WOKE: Mutex<HashMap<String, u64>> = Default::default();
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
pub fn registrations() -> Vec<Registration> { registrations_at(PUSH_PATH.as_str()) }

/// [`registrations`] with the path in hand — the seam the cache cells drive,
/// so one test's scratch file is never another's `PUSH_PATH`.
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

/// Which of these are outside their window right now — and marks them.
///
/// Marking here rather than after the POST is deliberate: a wake that fails
/// to land must not free the endpoint to be dialed again immediately by the
/// next ping of the same burst. The device learns on its next open, which
/// is the floor this whole feature sits on.
fn due(rows: Vec<Registration>, now: u64) -> Vec<Registration> {
	let mut last = LAST_WOKE.mlock();
	rows
		.into_iter()
		.filter(|row| match last.get(&row.endpoint) {
			Some(then) if now.saturating_sub(*then) < *DEBOUNCE_SECS => false,
			_ => {
				last.insert(row.endpoint.clone(), now);
				true
			},
		})
		.collect()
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
/// and nothing else.
pub fn wake(audience: Audience) {
	if tokio::runtime::Handle::try_current().is_err() {
		// No runtime is a test or a one-shot CLI, and neither has anybody to
		// wake. Silently doing nothing is right; panicking is not.
		return;
	}
	tokio::spawn(async move {
		wake_now(audience).await;
	});
}

/// The same wake, awaited — how many endpoints we actually poked.
///
/// [`wake`] is this on a task. A caller that wants to know (a test, mostly)
/// awaits it directly.
pub async fn wake_now(audience: Audience) -> usize {
	let rows = due(resolve(&audience), get_secs());
	deliver(rows, &audience).await
}

/// The POST half, once the audience is resolved and the window allows it.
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
			Ok(res) if res.status().is_success() => poked += 1,
			Ok(res) => debug!("{} said {} to a wake.", row.endpoint, res.status()),
			Err(err) => debug!("Couldn't reach {}: {err}", row.endpoint),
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
fn news(message: &crate::socket::ResourceMessage) -> Option<Audience> {
	message.users.clone().map(Audience::Users)
}

/// The adapter for socketed services: one more subscriber beside the
/// socket loops.
///
/// A [`crate::socket::ResourceMessage`] carrying `users` is news for named
/// people, so it becomes a wake. One without is a cache nudge for whoever
/// happens to be connected — lanli's shelf pings, for one — and the pusher
/// rightly ignores it. Nothing here invents an event; it forwards the ones
/// the emitters already resolved.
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
						wake(audience);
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

	use axum::{Router, http::HeaderMap, routing::post};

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

	#[test]
	fn one_wake_per_endpoint_per_window() {
		let now = 1_000_000;
		let rows = vec![row("anna", "admin", "https://up.example/debounce-a")];
		assert_eq!(due(rows.clone(), now).len(), 1);
		assert_eq!(due(rows.clone(), now + 1).len(), 0);
		assert_eq!(due(rows.clone(), now + *DEBOUNCE_SECS - 1).len(), 0);
		assert_eq!(due(rows, now + *DEBOUNCE_SECS).len(), 1);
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
