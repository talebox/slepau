//! **Weather on a [`Link`]** — instrument 1 of docs/net_testing.md.
//!
//! A link has weather. Every lane in the repo used to model the network as
//! binary — reachable or refused — and real federation lives in the third
//! state: *up but bad*. This module is a task between the two halves of a
//! [`Link::pair`] that, per frame and per direction, consults a seeded RNG
//! against a [`Profile`]: drop it, hold it, send it twice, or release held
//! frames out of order.
//!
//! Weather is **per direction** on purpose. "North hears south, south
//! doesn't hear north" is where the nastiest federation bugs live, and a
//! symmetric instrument cannot express it.
//!
//! Everything here is `tokio::time`, so under
//! `#[tokio::test(start_paused = true)]` the delays cost nothing and a
//! "40 s" convergence runs in milliseconds. The RNG is seeded and the seed
//! belongs in every panic message — tokio's scheduler is not
//! guaranteed-deterministic, so a seed reproduces with high probability,
//! not certainty; one that stops reproducing gets promoted to an explicit
//! `Vec<Wire>` fixture (see docs/testing.md).

use std::time::Duration;

use common::wire::WIRE_QUEUE;
use tokio::{
	sync::{mpsc, watch},
	time,
};

use super::transport::Link;

// ── the vocabulary ─────────────────────────────────────────────────────

/// One direction's conditions, named like the sky they stand for.
///
/// A profile is a named thing a test reads like prose — never a soup of
/// numbers at the call site.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Profile {
	pub latency_ms: u64,
	/// Spread around the latency: an actual delay lands in
	/// `latency ± jitter`.
	pub jitter_ms: u64,
	/// Chance a frame is dropped outright.
	pub loss: f64,
	/// Chance a frame arrives twice.
	pub dup: f64,
	/// Chance a frame is held and released after the one behind it.
	pub reorder: f64,
	/// Accepts everything, delivers nothing, never closes — the half-open
	/// router, the one failure *refused* never rehearses.
	pub silent: bool,
}

impl Profile {
	/// The loopback we test on every other day.
	pub const CLEAR: Self = Self {
		latency_ms: 0,
		jitter_ms: 0,
		loss: 0.0,
		dup: 0.0,
		reorder: 0.0,
		silent: false,
	};
	/// A domestic uplink on a normal day.
	pub const RAIN: Self = Self {
		latency_ms: 40,
		jitter_ms: 10,
		loss: 0.01,
		..Self::CLEAR
	};
	/// The campsite hotspot.
	pub const STORM: Self = Self {
		latency_ms: 300,
		jitter_ms: 100,
		loss: 0.05,
		dup: 0.03,
		reorder: 0.10,
		silent: false,
	};
	/// The half-open router.
	pub const SILENT: Self = Self {
		silent: true,
		..Self::CLEAR
	};
}

/// A direction's weather over time. [`Profile`] is a moment; this is the
/// forecast.
#[derive(Clone)]
pub enum Sky {
	Steady(Profile),
	/// The wifi at the edge of the yard: `a` for one `period`, then `b`,
	/// forever.
	Flap {
		a: Profile,
		b: Profile,
		period: Duration,
	},
	/// A dial the test turns by hand, for the scenarios a cadence can't
	/// script — "go silent *now*, mid-session".
	Dial(watch::Receiver<Profile>),
}

impl From<Profile> for Sky {
	fn from(profile: Profile) -> Self { Self::Steady(profile) }
}

impl Sky {
	pub fn flap(a: Profile, b: Profile, period: Duration) -> Self {
		Self::Flap { a, b, period }
	}

	/// A hand-turned dial and the sky reading it.
	pub fn dial(initial: Profile) -> (watch::Sender<Profile>, Self) {
		let (tx, rx) = watch::channel(initial);
		(tx, Self::Dial(rx))
	}

	/// The conditions `elapsed` into the link's life.
	fn at(&self, elapsed: Duration) -> Profile {
		match self {
			Self::Steady(profile) => *profile,
			Self::Flap { a, b, period } => {
				if (elapsed.as_millis() / period.as_millis().max(1)).is_multiple_of(2) {
					*a
				} else {
					*b
				}
			},
			Self::Dial(rx) => *rx.borrow(),
		}
	}
}

/// Both directions and the seed, built like prose:
///
/// ```ignore
/// let weather = Weather::seeded(seed).a_to_b(Profile::STORM).b_to_a(Profile::RAIN);
/// let (a, b) = Link::weathered(weather);
/// ```
///
/// `a_to_b` governs frames the `a` end sends. Asymmetry is not an option,
/// it is the point.
pub struct Weather {
	seed: u64,
	a_to_b: Sky,
	b_to_a: Sky,
}

impl Weather {
	/// Clear in both directions until told otherwise.
	pub fn seeded(seed: u64) -> Self {
		Self {
			seed,
			a_to_b: Sky::Steady(Profile::CLEAR),
			b_to_a: Sky::Steady(Profile::CLEAR),
		}
	}

	pub fn a_to_b(mut self, sky: impl Into<Sky>) -> Self {
		self.a_to_b = sky.into();
		self
	}

	pub fn b_to_a(mut self, sky: impl Into<Sky>) -> Self {
		self.b_to_a = sky.into();
		self
	}

	pub fn both(self, sky: impl Into<Sky>) -> Self {
		let sky = sky.into();
		self.a_to_b(sky.clone()).b_to_a(sky)
	}
}

// ── the interposer ─────────────────────────────────────────────────────

impl Link {
	/// A pair of links wired to each other **through the weather**: the
	/// shape of [`Link::pair`], with one interposer task per direction in
	/// the middle. Spawns onto the current runtime.
	pub fn weathered(weather: Weather) -> (Self, Self) {
		let (a_out, ab_rx) = mpsc::channel(WIRE_QUEUE);
		let (ab_tx, b_in) = mpsc::channel(WIRE_QUEUE);
		let (b_out, ba_rx) = mpsc::channel(WIRE_QUEUE);
		let (ba_tx, a_in) = mpsc::channel(WIRE_QUEUE);
		let born = time::Instant::now();
		tokio::spawn(blow(
			ab_rx,
			ab_tx,
			weather.a_to_b,
			Rng::new(weather.seed),
			born,
		));
		// The other direction salts the seed so the two aren't mirror images
		// dropping the same nth frame.
		tokio::spawn(blow(
			ba_rx,
			ba_tx,
			weather.b_to_a,
			Rng::new(weather.seed ^ 0x9E3779B97F4A7C15),
			born,
		));
		(Link::from_parts(a_out, a_in), Link::from_parts(b_out, b_in))
	}
}

/// One direction's weather, frame by frame.
async fn blow(
	mut rx: mpsc::Receiver<String>,
	tx: mpsc::Sender<String>,
	sky: Sky,
	mut rng: Rng,
	born: time::Instant,
) {
	// Delivery time is monotone, like a real pipe: a frame never overtakes
	// an earlier one unless `reorder` held the earlier one on purpose.
	let mut horizon = time::Instant::now();
	let mut held: Option<String> = None;
	loop {
		let Some(frame) = rx.recv().await else {
			// The near side hung up. Under `silent` the far side must never
			// see the close — a half-open router doesn't say goodbye — so the
			// sender stays alive here forever. Otherwise flush a held frame
			// (held is delayed, not lost) and let the drop of `tx` carry the
			// close.
			if sky.at(born.elapsed()).silent {
				std::future::pending::<()>().await;
			}
			if let Some(frame) = held.take() {
				tx.send(frame).await.ok();
			}
			return;
		};
		let p = sky.at(born.elapsed());
		if p.silent || rng.chance(p.loss) {
			continue;
		}
		if held.is_none() && rng.chance(p.reorder) {
			held = Some(frame);
			continue;
		}
		let mut out = vec![frame];
		if let Some(earlier) = held.take() {
			out.push(earlier);
		}
		for frame in out {
			let jitter = rng.upto(p.jitter_ms * 2);
			let delay =
				Duration::from_millis(p.latency_ms.saturating_sub(p.jitter_ms) + jitter);
			horizon = horizon.max(time::Instant::now() + delay);
			time::sleep_until(horizon).await;
			let twice = rng.chance(p.dup);
			if tx.send(frame.clone()).await.is_err() || (twice && tx.send(frame).await.is_err())
			{
				return;
			}
		}
	}
}

// ── the dice ───────────────────────────────────────────────────────────

/// splitmix64 — ten lines, no dependency, and deterministic across
/// toolchains, which is what a printed seed is worth.
struct Rng(u64);

impl Rng {
	fn new(seed: u64) -> Self { Self(seed) }

	fn next(&mut self) -> u64 {
		self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
		let mut z = self.0;
		z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
		z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
		z ^ (z >> 31)
	}

	fn chance(&mut self, p: f64) -> bool {
		p > 0.0 && ((self.next() >> 11) as f64) / ((1u64 << 53) as f64) < p
	}

	fn upto(&mut self, n: u64) -> u64 { if n == 0 { 0 } else { self.next() % n } }
}
