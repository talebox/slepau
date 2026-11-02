//! **The loop, as kurji's task** (`docs/kurji.md`).
//!
//! The sweep and the semantic pass used to run in lanli's own process,
//! against kurji's doors over loopback, on lanli's own cadence. The
//! listener is gone, so the loop lives here, where the store and the bytes
//! already are: the facts feed is `DB::facts_page`, the tree walk is
//! `DB::tree`, and every byte the model is shown — a thumb, an excerpt, a
//! text's head — is read in-process ([`bytes`]) and handed to the `lanli`
//! crate's contracts as the bytes they are.
//!
//! **It is a kurji task.** One derivation is one task:
//!
//! - **weighed** — while a round runs it takes one conversion slot
//!   (`DB::derive_in_flight`), which the conversion service subtracts from
//!   its own budget, so a derivation and a family's photo conversions share
//!   one box instead of fighting for it;
//! - **cancellable** — a shutdown drops the round at its next await. Nothing
//!   earned is lost: every judgment is `remember`ed, and the offsets
//!   persisted, as it lands, so the next task asks only the rest;
//! - **`202`-shaped** — [`Asked`] is a request, [`Queued`] the answer a door
//!   returns with `202 Accepted`, exactly like the conversion lane's.
//!
//! And it is **rate-limited by the queue, not by a thread pool**: the door
//! that asks joins the same queue the cadence fills, so asking twice while
//! one runs queues one more, never two in flight.

pub mod bytes;
pub mod pass;
pub mod peaks;
pub mod sweep;
pub mod witness;

use std::sync::Arc;

use bytes::Media;
use common::{
	socket::ResourceSender,
	utils::{LockRecover, LockedAtomic, get_secs},
	vreji::log_node,
};
use lanli::db::{DB, InForce, read_db, write_db};
use log::{info, warn};
use tokio::sync::{mpsc, oneshot, watch};

/// A burst of pings — or of asks — is one derivation.
const DEBOUNCE: std::time::Duration = std::time::Duration::from_secs(2);
/// How long a failed round waits.
const RETRY: std::time::Duration = std::time::Duration::from_secs(5);

/// One derivation, asked for at a door.
pub struct Asked {
	/// Where the `202`'s small body goes: whether a round is already
	/// running, so a caller can tell "queued behind one" from "this is it".
	pub reply: oneshot::Sender<Queued>,
}

/// The answer: a derivation is running, and this ask is the queue behind
/// it — the conversion lane's own shape (`db::task::TaskOneshot`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Queued {
	pub running: bool,
}

/// A handle a door holds to ask for a derivation.
pub type AskSender = mpsc::Sender<Asked>;

/// **[`Handle::ask`]'s cheap end**: how a door requests one and answers
/// `202` without waiting for it.
#[derive(Clone)]
pub struct Handle {
	tx: AskSender,
	/// Whether a round is in flight right now — set by [`service`], read by
	/// the door for its `202`'s small body.
	running: Arc<std::sync::atomic::AtomicBool>,
}

impl Handle {
	/// The service's end and the door's end of one channel.
	pub fn channel() -> (Self, mpsc::Receiver<Asked>) {
		let (tx, rx) = mpsc::channel(8);
		(
			Self {
				tx,
				running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
			},
			rx,
		)
	}

	/// Whether a round is in flight right now — what the `202`'s body says.
	pub fn running(&self) -> bool {
		self.running.load(std::sync::atomic::Ordering::Relaxed)
	}

	/// Ask for a derivation. `true` when the ask landed (a `202`); `false`
	/// when the service is gone, which is a box shutting down.
	pub async fn ask(&self) -> bool {
		let (reply, _answer) = oneshot::channel();
		self.tx.send(Asked { reply }).await.is_ok()
	}
}

/// The service: wake on a nudge, debounce, run one task; a boot pass; a
/// periodic one besides.
pub async fn service(
	library: LockedAtomic<DB>,
	media: LockedAtomic<crate::db::DB>,
	source: Arc<dyn Media>,
	resource_tx: ResourceSender,
	mut shutdown_rx: watch::Receiver<()>,
	handle: Handle,
	mut rx: mpsc::Receiver<Asked>,
) {
	// Patient, not infinite: a household model answers one request at a
	// time, so a call queued behind a person's own question can take
	// minutes — and one that never answers must not hold the next round,
	// the told facts or a shutdown hostage. A timeout is a transport
	// error: nothing cached, asked again next round.
	let client = reqwest::Client::builder()
		.connect_timeout(std::time::Duration::from_secs(pass::CONNECT_SECS))
		.timeout(std::time::Duration::from_secs(pass::REQUEST_SECS))
		.build()
		.expect("a plain http client builds");
	// When the next round is due; the boot one is immediate.
	let mut due = Some(tokio::time::Instant::now());
	// Failures repeat on the retry cadence; say so once, not once per try.
	let mut failing = false;
	// **A ping on the box's fanout is a reason to look.** Every write that
	// moves content sends one (`ends`', `canon`', `read`'), and this
	// subscription is what the lanli process used to keep open on kurji's
	// `/stream` — the wire went with the listener, the promptness did not:
	// without it a person's drop waited out `kurji.derive_every` (five
	// minutes by default) before anything was looked at. Over-nudging costs
	// a debounce; the round re-derives either way.
	let mut pings = resource_tx.subscribe();

	loop {
		let deadline = due.unwrap_or_else(|| {
			tokio::time::Instant::now() + std::time::Duration::from_secs(3600)
		});
		tokio::select! {
			_ = shutdown_rx.changed() => break,
			_ = sweep::wait_nudge() => {
				due = Some(due.map_or_else(
					|| tokio::time::Instant::now() + DEBOUNCE,
					|d| d.min(tokio::time::Instant::now() + DEBOUNCE),
				));
			},
			// `Err` here is a lag, never a closed channel — the service owns a
			// sender, so the fanout outlives it — and either way this arm's
			// whole job is to make the round prompt.
			_ = pings.recv() => {
				due = Some(due.map_or_else(
					|| tokio::time::Instant::now() + DEBOUNCE,
					|d| d.min(tokio::time::Instant::now() + DEBOUNCE),
				));
			},
			Some(ask) = rx.recv() => {
				// A door's ask joins the cadence's own queue: one round in
				// flight at most, and the `202` says whether this is it.
				let running = due.is_some_and(|d| d <= tokio::time::Instant::now());
				ask.reply.send(Queued { running }).ok();
				due = Some(due.map_or_else(
					|| tokio::time::Instant::now() + DEBOUNCE,
					|d| d.min(tokio::time::Instant::now() + DEBOUNCE),
				));
			},
			_ = tokio::time::sleep_until(deadline), if due.is_some() => {
				// **The round is a slot.** The conversion service subtracts
				// this from its own budget (`DB::derive_in_flight`), so the
				// family's photos never wait behind a corpus-wide pass —
				// and the pass never waits behind them.
				media.wlock().derive_in_flight = true;
				handle
					.running
					.store(true, std::sync::atomic::Ordering::Relaxed);
				let round = tokio::select! {
					_ = shutdown_rx.changed() => break,
					r = one_round(&library, &media, source.as_ref(), &client, &resource_tx) => r,
				};
				handle
					.running
					.store(false, std::sync::atomic::Ordering::Relaxed);
				media.wlock().derive_in_flight = false;
				match round {
					Ok(()) => {
						failing = false;
						due = Some(tokio::time::Instant::now() + sweep::period());
					},
					Err(err) => {
						if !failing {
							warn!(
								"Couldn't derive ({err}); trying again every {}s.",
								RETRY.as_secs()
							);
							failing = true;
						}
						due = Some(tokio::time::Instant::now() + RETRY);
					},
				}
			}
		}
	}
}

/// One derivation: the sweep (the deterministic floor) and the pass (the
/// model's own columns), with the settings read fresh — a keeper who
/// points a model somewhere else from a phone is heard on the next round,
/// with nothing to restart.
///
/// **And the round lays down which models are in force** (`db::InForce`):
/// one resolution per round, where the loop already resolves them, so a
/// cache read never has to ask the knobs — and a model the keeper swapped
/// is what makes an answer written by the old one stop counting.
async fn one_round(
	library: &LockedAtomic<DB>,
	media: &LockedAtomic<crate::db::DB>,
	source: &dyn Media,
	client: &reqwest::Client,
	resource_tx: &ResourceSender,
) -> Result<(), String> {
	write_db(library).set_in_force(InForce::of_env());
	let mut env = pass::PassEnv::from_env();
	// The round is where both stores meet, so a derived artifact can be
	// **landed as a version of its record** (`pass::land_artifact`): the
	// pass holds the library and the sweep holds the media records.
	env.media = Some(media.clone());
	let (stats, _vectored, folded) = sweep::sweep_once(library, media, &env).await?;
	if stats.changed > 0 || folded {
		resource_tx.send("facets".into()).ok();
	}
	if stats.changed > 0 {
		info!(
			"Swept {} files: {} judged contents, {} changed, 0 bytes fetched.",
			stats.files, stats.uniques, stats.changed
		);
		// The sweep's account for the honesty widget: files seen, uniques,
		// changed, blob bytes, ms
		log_node("lanli_sweep", [
			stats.files,
			stats.uniques,
			stats.changed,
			stats.blob_bytes,
			stats.ms,
		]);
	}
	// The semantic pass — evidence and judgment, budgeted, nudged dirs and
	// hashes first. Idles without upstreams; the free cluster rung and the
	// deterministic floor stand regardless.
	let nudges = sweep::take_nudges();
	let (p, moved) = pass::pass_once(&env, source, client, library, &nudges).await;
	if moved {
		resource_tx.send("facets".into()).ok();
	}
	if p.judge_calls + p.judge_hits + p.judge_refusals > 0 {
		// The judgment's meter — the landlord clause, watched: calls, cache
		// hits, refusals, budget
		log_node("lanli_judge", [
			p.judge_calls,
			p.judge_hits,
			p.judge_refusals,
			p.judge_budget,
			0,
		]);
	}
	if p.look_calls + p.look_hits + p.look_refusals > 0 {
		// The look's meter: photos shown, cache hits, refusals, budget
		log_node("lanli_look", [
			p.look_calls,
			p.look_hits,
			p.look_refusals,
			p.look_budget,
			0,
		]);
	}
	if p.hear_calls + p.hear_hits + p.hear_refusals > 0 {
		// The listen's meter: excerpts sent, cache hits, refusals, budget
		log_node("lanli_hear", [
			p.hear_calls,
			p.hear_hits,
			p.hear_refusals,
			p.hear_budget,
			0,
		]);
	}
	if p.embedded + p.embed_skipped > 0 {
		// embedded, skipped (too big), lease bytes, groups
		log_node("lanli_tier3", [
			p.embedded,
			p.embed_skipped,
			p.blob_bytes,
			p.clusters,
			p.ms,
		]);
	}
	let _ = (get_secs(), read_db(library).facts_len());
	Ok(())
}
