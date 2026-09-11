//! The safety watcher — vreji grows a pulse (`docs/notifications.md`).
//!
//! [`crate::safety::read`] answers *is the family's data safe?* whenever
//! somebody asks. Nobody was asking between one open of the screen and the
//! next, so a pool that turned red at three in the morning stayed a fact
//! nobody had been told. This is the small task that keeps asking, and the
//! two things it does with the answer: wake the admins
//! ([`common::push::wake`]) and nudge whatever screen is already open.
//!
//! **Nothing is stored.** The last verdict lives in this task's memory and
//! nowhere else — `docs/notifications.md` opens with why a stored
//! notification is a derivation frozen at write time, and the moment the
//! world moves it lies. This module adds no key to the log either: the one
//! record the whole feature writes is the pusher's `node_wake`, *that* we
//! poked, which is the box's own business. What the verdict was is the
//! screen's, and the screen derives it.
//!
//! ## A transition is an edge, not a level
//!
//! Red is told on the way in and never again while it holds. Amber is a
//! *visible state, never an error* ([`crate::safety`] says so at length —
//! `copies: 2` on one household is the state this chapter ships in), so it
//! is given three days to clear itself before it is worth anybody's phone.
//!
//! **The first verdict is a baseline, not an edge.** A box that comes up
//! red has usually come up mid-catch-up — nothing sealed for the hours it
//! was off — and goes green a tick or two later on its own. A box that is
//! genuinely red was already red while it was running, so whoever restarted
//! it hoping to fix it has been told once already. Waking on boot would
//! turn a crash loop into a phone that buzzes every five minutes, which is
//! the one failure a notification feature cannot afford. The screen still
//! says red, and every device re-reads it on open.
//!
//! ## The clock is a parameter
//!
//! [`Clock`] is the wall plus whatever has been added to it: zero in every
//! running box, three days in the test that has to watch an amber sit.
//! "Amber 3+ days" is unassertable against a wall clock — promise 16 says
//! exactly that — and the restore drill's yearly cadence is the same shape,
//! so the threshold is config here rather than surgery later.

use std::{
	future::Future,
	sync::{
		Arc,
		atomic::{AtomicU64, Ordering},
	},
	time::Duration,
};

use common::{
	node::Plane,
	push::{self, Audience},
	socket::ResourceMessage,
	sonnerie::log_dir,
	utils::{SECS_IN_DAY, get_secs},
};
use log::{debug, info};
use tokio::sync::watch;

use crate::safety::{self, State};

/// The resource a screen re-requests its verdict on.
///
/// Unaddressed on purpose — see [`ping`].
pub const SAFETY: &str = "safety";

/// How long an amber is given to clear itself before it is worth a phone.
///
/// The plan's number ("amber 3+ days, or any red"), and the whole reason
/// the clock is a parameter.
const AMBER_PATIENCE_SECS: u64 = SECS_IN_DAY * 3;

/// How long a red a box *booted into* has to hold before it is worth a
/// phone.
///
/// Three ticks. Long enough that a box crash-looping, or one still reading
/// its own records, never rings; short enough that a disk which degraded
/// while the box was off is heard about the morning it comes back on.
const BOOT_PATIENCE_SECS: u64 = 900;

/// How often the verdict is recomputed.
///
/// The pusher collapses to one wake per endpoint per five minutes anyway,
/// so a faster pulse would buy a latency nobody could hear — and the
/// freshest number on the screen, the seal's age, goes stale at three
/// hours.
const WATCH_EVERY: Duration = Duration::from_secs(300);

/// **The watcher's own sense of time.**
///
/// The wall clock plus whatever has been added to it: zero in every running
/// box, three days in the test that has to watch an amber sit. It is a
/// value rather than an env var precisely so a suite can move it without
/// touching the process everybody else's tests share.
#[derive(Clone, Default, Debug)]
pub struct Clock(Arc<AtomicU64>);

impl Clock {
	/// A clock that reads the wall, which is every one a box ever builds.
	pub fn new() -> Self { Self::default() }

	/// Now, in seconds.
	pub fn now(&self) -> u64 { get_secs().saturating_add(self.0.load(Ordering::Relaxed)) }

	/// Move it forward. Three days cost nothing and nobody sleeps for them.
	pub fn advance(&self, secs: u64) { self.0.fetch_add(secs, Ordering::Relaxed); }
}

/// **The last verdict, and whether anybody has been told about it.**
///
/// Three fields is the whole state machine: what we last saw, when that run
/// of it began, and whether it has already cost somebody a buzz. In memory,
/// never on disk — a restart starts a fresh baseline, which is the
/// module doc's point about boots.
#[derive(Debug, Default)]
pub struct Watch {
	last: Option<State>,
	/// When the current run of the same verdict began — the clock the
	/// three days are measured against.
	since: u64,
	/// Has this run already been told? An edge spends this once.
	told: bool,
	/// Did we *boot* into this run rather than watch it arrive?
	///
	/// A red we became is news the moment it happens. A red we came up
	/// already holding might be a box mid-catch-up, so it waits out
	/// [`BOOT_PATIENCE_SECS`] before it is worth a phone — but it does
	/// eventually ring, because a disk that degraded while the box was off
	/// is exactly the red nobody would otherwise ever hear about.
	booted_into: bool,
}

impl Watch {
	/// **One verdict in, "tell the admins" out.**
	///
	/// The one function the whole watcher is about, and it takes its `now`
	/// so the three days can be asserted without waiting them out.
	pub fn observe(&mut self, state: State, now: u64) -> bool {
		let baseline = self.last.is_none();
		if self.last != Some(state) {
			self.last = Some(state);
			self.since = now;
			self.told = false;
			// The very first verdict is what this box *is*, not something it
			// just became. That earns it patience, not silence.
			self.booted_into = baseline;
		}
		if self.told {
			return false;
		}
		let held = now.saturating_sub(self.since);
		let worth_telling = match state {
			// Green clears itself, which is the point of it.
			State::Green => false,
			State::Amber => held >= AMBER_PATIENCE_SECS,
			// A red we booted into waits out one settling period first: a
			// box mid-catch-up, or one crash-looping, must not become a
			// phone that buzzes every restart. A red that holds past it is
			// a real red — the disk that degraded while the box was off is
			// the case that would otherwise never reach anybody at all.
			State::Red if self.booted_into => held >= BOOT_PATIENCE_SECS,
			State::Red => true,
		};
		self.told |= worth_telling;
		worth_telling
	}
}

/// The verdict, off the box's own log. `None` is a log we couldn't read,
/// which is a tick to skip rather than a state to react to: reacting to it
/// would mean a misconfigured `DB_PATH_LOG` reading as "everything's fine".
fn verdict(now: u64) -> Option<State> {
	let log = log_dir()?;
	match safety::screen(&log, now) {
		Ok(s) => Some(s.state),
		Err(err) => {
			debug!("The watcher couldn't read the log: {err:?}");
			None
		},
	}
}

/// The nudge a screen that is already open hears, built here so its shape
/// can be asserted without a node plane behind it.
///
/// **Unaddressed.** A [`ResourceMessage`] with `users` on it is news for
/// named people and [`push::subscribe`] turns it into a wake — which this
/// transition has already sent, directly, to the audience auth knows how to
/// resolve. Naming users here would buy a second wake for the same edge.
///
/// **And it stays home.** `hops: 1` is what
/// [`common::wire::WireHandle::broadcast_ping_from`] refuses to put on the
/// wire, and refusing is right: every node computes its own verdict off its
/// own records, so a peer's screen re-reading *its* safety because ours
/// moved would be a round trip that changes nothing.
pub(crate) fn ping() -> ResourceMessage {
	ResourceMessage {
		hops: 1,
		..ResourceMessage::from(SAFETY)
	}
}

/// Puts [`ping`] on every fanout this box is holding.
///
/// vreji has no socket of its own (`config/routes.toml` gives it no
/// `stream`), and the screen that shows the verdict is an island in the
/// shell — so the ping goes out on the fanouts the shell's socket actually
/// rides, whichever slepau that is on the page. With no plane installed —
/// every dev binary, every test that didn't ask for one — there is nothing
/// holding a socket in this process and nothing to nudge, which is exactly
/// how the box behaved before there was a watcher.
fn nudge_screens() {
	if let Some(plane) = Plane::current() {
		plane.broadcast(ping());
	}
}

/// Both halves of telling somebody: the phone in a pocket, and the screen
/// already open on the kitchen tablet.
fn alert(state: State) {
	info!("Safety went {state:?} — letting the admins know.");
	push::wake(Audience::Supers);
	nudge_screens();
}

/// The watcher, as a task — one line in [`crate::serve::build`].
pub async fn service(clock: Clock, shutdown: watch::Receiver<()>) {
	run(
		clock,
		shutdown,
		|now| async move {
			// `df`, a walk of the pool folder and one pass over the log: the
			// same work `GET /safety` hands to a blocking thread, off the
			// runtime for the same reason (VREJI-1).
			tokio::task::spawn_blocking(move || verdict(now))
				.await
				.ok()
				.flatten()
		},
		alert,
	)
	.await
}

/// The loop itself, with the two things a test wants to stand in for: where
/// the verdict comes from, and what being told costs.
///
/// Asks first and sleeps second, like [`crate::safety::disk_service`]: a
/// box that just came up has nothing to race with, and the first verdict is
/// the baseline everything after it is an edge against.
async fn run<V, F, A>(
	clock: Clock,
	mut shutdown: watch::Receiver<()>,
	verdict: V,
	mut alert: A,
) where
	V: Fn(u64) -> F,
	F: Future<Output = Option<State>>,
	A: FnMut(State),
{
	let mut watch = Watch::default();
	loop {
		let now = clock.now();
		if let Some(state) = verdict(now).await {
			if watch.observe(state, now) {
				alert(state);
			}
		}
		tokio::select! {
			_ = tokio::time::sleep(WATCH_EVERY) => {}
			_ = shutdown.changed() => break,
		}
	}
}

#[cfg(test)]
mod tests {
	use std::sync::{
		Mutex,
		atomic::{AtomicUsize, Ordering::SeqCst},
	};

	use common::{utils::MutexRecover, wire::WireHandle};
	use tokio::sync::broadcast;

	use super::*;

	const NOW: u64 = 1_000_000;

	/// The plain edge: a box that was fine and isn't any more.
	#[test]
	fn a_box_that_turns_red_is_worth_telling_once() {
		let mut w = Watch::default();
		assert!(!w.observe(State::Green, NOW), "green is never news");
		assert!(w.observe(State::Red, NOW + 60));
		assert!(
			!w.observe(State::Red, NOW + 120),
			"holding red tells nobody a second time"
		);
	}

	/// A red that clears and comes back is a new red, not the old one.
	#[test]
	fn red_that_goes_green_and_comes_back_is_worth_telling_again() {
		let mut w = Watch::default();
		w.observe(State::Green, NOW);
		assert!(w.observe(State::Red, NOW + 60));
		assert!(!w.observe(State::Green, NOW + 120), "going green is quiet");
		assert!(w.observe(State::Red, NOW + 180));
	}

	/// The boot rule: whatever a box comes up as is what it *is*. A crash
	/// loop must not become a phone that buzzes every five minutes.
	#[test]
	fn the_verdict_a_box_boots_with_is_a_baseline_not_an_edge() {
		let mut w = Watch::default();
		assert!(
			!w.observe(State::Red, NOW),
			"coming up red is not turning red"
		);
		assert!(
			!w.observe(State::Red, NOW + BOOT_PATIENCE_SECS - 1),
			"a box still settling — or crash-looping — rings nobody"
		);
		// But it is patience, not silence: a disk that degraded while the
		// box was off is a red nobody would otherwise ever be told about.
		assert!(
			w.observe(State::Red, NOW + BOOT_PATIENCE_SECS),
			"a red that holds past the settling period is a real red"
		);
		assert!(
			!w.observe(State::Red, NOW + SECS_IN_DAY * 30),
			"and holding it still costs exactly one buzz"
		);
		// …and the box is not deaf afterwards: a red it recovers from and
		// falls back into is an edge, told at once, with no patience owed.
		assert!(!w.observe(State::Green, NOW + SECS_IN_DAY * 31));
		assert!(w.observe(State::Red, NOW + SECS_IN_DAY * 32));
	}

	/// The leg the clock unlocks, on the clock — three days move, nothing
	/// sleeps.
	#[test]
	fn an_amber_is_worth_telling_after_three_days_and_not_after_two() {
		let clock = Clock::new();
		let mut w = Watch::default();
		w.observe(State::Green, clock.now());
		assert!(
			!w.observe(State::Amber, clock.now()),
			"amber is a state, not news"
		);

		clock.advance(SECS_IN_DAY * 2);
		assert!(
			!w.observe(State::Amber, clock.now()),
			"two days is patience"
		);

		clock.advance(SECS_IN_DAY);
		assert!(w.observe(State::Amber, clock.now()), "three is enough");
		clock.advance(SECS_IN_DAY * 10);
		assert!(
			!w.observe(State::Amber, clock.now()),
			"and it is told once, not daily"
		);
	}

	/// An amber that clears inside its three days costs nobody anything,
	/// and the next one starts its own three.
	#[test]
	fn an_amber_that_clears_in_time_never_becomes_news() {
		let clock = Clock::new();
		let mut w = Watch::default();
		w.observe(State::Green, clock.now());
		w.observe(State::Amber, clock.now());
		clock.advance(SECS_IN_DAY * 2);
		w.observe(State::Green, clock.now());
		clock.advance(SECS_IN_DAY * 2);
		assert!(
			!w.observe(State::Amber, clock.now()),
			"the new amber starts its own three days"
		);
	}

	/// What the task does, driven end to end: a fake verdict the test
	/// flips, and a counter where the buzz would be.
	struct Rig {
		state: Arc<Mutex<State>>,
		told: Arc<AtomicUsize>,
		clock: Clock,
		stop: watch::Sender<()>,
	}

	impl Rig {
		fn start(state: State) -> Self {
			let state = Arc::new(Mutex::new(state));
			let told = Arc::new(AtomicUsize::new(0));
			let clock = Clock::new();
			let (stop, shutdown) = watch::channel(());
			let (s, t) = (state.clone(), told.clone());
			tokio::spawn(run(
				clock.clone(),
				shutdown,
				move |_| {
					let s = s.clone();
					async move {
						let state = *s.mlock();
						Some(state)
					}
				},
				move |_| {
					t.fetch_add(1, SeqCst);
				},
			));
			Self {
				state,
				told,
				clock,
				stop,
			}
		}

		fn turn(&self, state: State) { *self.state.mlock() = state; }

		/// A few ticks of the watcher's cadence. Under a paused clock this
		/// is instant — nothing here waits five real minutes for anything.
		async fn ticks(&self, n: u32) { tokio::time::sleep(WATCH_EVERY * n).await; }

		fn told(&self) -> usize { self.told.load(SeqCst) }
	}

	impl Drop for Rig {
		fn drop(&mut self) { self.stop.send(()).ok(); }
	}

	/// The doc's sentence, as a test: *a safety transition wakes once,
	/// holding red wakes zero more*.
	#[tokio::test(start_paused = true)]
	async fn a_transition_tells_the_admins_once_and_holding_tells_them_no_more() {
		let rig = Rig::start(State::Green);
		rig.ticks(2).await;
		assert_eq!(rig.told(), 0, "a green box tells nobody anything");

		rig.turn(State::Red);
		rig.ticks(2).await;
		assert_eq!(rig.told(), 1, "the edge is worth exactly one buzz");

		rig.ticks(20).await;
		assert_eq!(rig.told(), 1, "and holding red is worth none");
	}

	/// The same task, on an amber that sits. The clock moves three days;
	/// the test waits for nothing.
	#[tokio::test(start_paused = true)]
	async fn an_amber_that_sits_three_days_reaches_the_admins() {
		let rig = Rig::start(State::Green);
		// One tick on green first: the amber has to be something this box
		// *became*, not the baseline it came up in.
		rig.ticks(1).await;
		rig.turn(State::Amber);
		rig.ticks(2).await;
		assert_eq!(rig.told(), 0, "amber is a state the screen explains");

		rig.clock.advance(SECS_IN_DAY * 2);
		rig.ticks(2).await;
		assert_eq!(rig.told(), 0, "two days is still patience");

		rig.clock.advance(SECS_IN_DAY);
		rig.ticks(2).await;
		assert_eq!(rig.told(), 1, "three days is worth telling");

		rig.clock.advance(SECS_IN_DAY * 10);
		rig.ticks(2).await;
		assert_eq!(rig.told(), 1, "once, not once a tick");
	}

	/// A screen that is open hears the same edge on the socket it is
	/// already holding — no wake needed, because nothing went to sleep.
	#[tokio::test]
	async fn a_screen_that_is_open_hears_the_safety_ping() {
		// This process's one plane. `install` keeps the first if some other
		// test in this binary got here first, which is the behaviour we want
		// either way: we only need *a* plane to broadcast on.
		let plane = Plane::install(Plane::new(WireHandle::new(), None));
		let (tx, _) = broadcast::channel(8);
		let (_stop, shutdown) = watch::channel(());
		// Stand in for a socketed slepau the shell is connected to.
		plane.join("chunk", tx.clone(), shutdown);
		let mut screen = tx.subscribe();

		nudge_screens();

		let m = screen.try_recv().expect("the open screen heard nothing");
		assert_eq!(m.message.resource, SAFETY);
		assert!(
			m.users.is_none(),
			"an unaddressed nudge — the wake already went out on its own"
		);
		assert_eq!(m.hops, 1, "my verdict is not news for a peer's screen");
	}
}
