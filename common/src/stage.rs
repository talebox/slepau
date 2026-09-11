//! **Shared-stage mode** — the Pi at the campsite.
//!
//! A family drives to a campsite with a Raspberry Pi in the glovebox. It
//! holds a pinned replica of `chunk`; the record's `write` names the house
//! box that owns that dataset, and that box is two hundred miles away behind
//! a WAN that isn't there. The phones' sessions still verify against the
//! record — every box's key is in it — so everyone can read. Under
//! [`crate::fenced`] alone, nobody could write for a week — the packing list
//! would be a photograph.
//!
//! This module is the third answer, between "write" and "refuse":
//!
//! ```text
//! owner is me                                  -> Write
//! owner is elsewhere, and reachable            -> Fenced   (go ask it)
//! owner is elsewhere, unreachable, stage off   -> Fenced   (unchanged)
//! owner is elsewhere, unreachable, stage on    -> Staged
//! ```
//!
//! **Staged is not owned.** A stage accepts the write, journals it
//! durably, shows it in the local view with a badge that says *provisional*,
//! and replays it to the real owner when the WAN comes back. It never
//! publishes a head, never merges, and never claims the pen. Authority is
//! what splits brains, and the stage carries none — [`pool::head`] holds
//! the refusal that makes that structural rather than a promise in prose.
//!
//! ## Why a journaled write, and only a journaled write
//!
//! [`Ask::journaled`] is a condition of staging, not a detail of the
//! caller. A write with no client-minted op id cannot be deduplicated by
//! the owner when it is replayed, and a write that cannot be replayed
//! idempotently is a write a stage would either lose or double. Accepting
//! one would be the silent loss promise 2 refuses, dressed up as
//! helpfulness — so a plain `PUT /chunks` at a stage is fenced exactly as
//! it is today, and told where the pen went.
//!
//! That is also what keeps the two doors of [`crate::fenced`] honest. The
//! HTTP layer and the socket guard still ask *one* function; they differ
//! only in an input they genuinely differ in, and the answer for an
//! un-journaled write is byte-for-byte the one they gave before this
//! module existed.
//!
//! ## Opt-in, explicit, and loud
//!
//! [`STAGE_VAR`] — an environment variable, in the shape
//! `TALEBOX_UPDATE`/`TALEBOX_WEB` already use. A box does not start
//! accepting writes it has no authority for because a doc said so: the
//! doc *is* authority, and putting a `caps` entry there would make the
//! stage a thing the federation grants rather than a thing a human at the
//! campsite elected. It is one box's local posture, so it is one box's
//! local config, and [`Stage::from_env`] shouts a `warn!` at boot when it
//! is on.
//!
//! ## Reachability comes from the wire
//!
//! Whether the owner is up is `talebox::fed::Node::down()`'s knowledge,
//! and `common` cannot depend on `talebox`. So it arrives as [`Reach`],
//! injected — and asked *per call*, never cached, for the same reason
//! [`crate::fenced::Fence::me`] re-reads the doc: the WAN coming back is
//! precisely the event that must change the answer without a restart.
//!
//! The injection site is [`crate::node::Plane::reaching`], called by
//! `talebox::serve` on the plane it installs *before any service is
//! built* — `talebox::fed::Node` implements [`Reach`] over its own
//! down-sweep, and every [`crate::node::Plane::fence`] a carried service
//! takes carries it from there.
//!
//! The default is [`Everyone`], which says every node is up, so a stage
//! that was never handed the wire's knowledge stages nothing. Safe is the
//! right way for that wire to be missing, and it is what every dev binary
//! gets, since none of them installs a plane at all.
//!
//! One asymmetry in `Node`'s answer is load-bearing and lives there: a
//! peer that has not been *polled* yet reads as **reachable**, not as
//! down. A freshly rebooted stage that read the other way would journal
//! writes on behalf of an owner sitting there perfectly healthy.
//!
//! ## Where the writes go, and how they come home
//!
//! Not here. A stage stores writes, so what it stores them in is a
//! [`client::journal::Journal`] — the same append-only, fsync'd,
//! temp-then-rename directory a phone queues its own writes in, with one
//! file per camper. One format, one set of bugs, and a reboot at a
//! campsite with no power finds its writes exactly where a phone finds its
//! own. Everything a stage then *does* with them — the drain, the offer,
//! the cargo, the acks, the seal — is that type's, and is documented
//! there: stage, outbox, ex-owner and owner intake are one struct in four
//! situations (`docs/talebox_implementation.md`, Abstraction 1), and a
//! second implementation of the same file format is the thing this module
//! is careful not to be.
//!
//! **The trigger is `talebox::fed`'s**, off the down-sweep: a peer leaving
//! the down set is the WAN coming back, and that is when the drain runs.
//! The delivery is `talebox::union`'s, and it is the *general* verb rather
//! than a stage-shaped pipe, which is the whole point (D2).

use std::{env, fmt, sync::Arc};

use log::warn;

use crate::{
	federation::Doc,
	fenced::{Fenced, check},
};

/// The one switch. Anything but unset/`0`/`off`/`false`/`no` turns shared-
/// stage mode on, matching `talebox::update::channel`.
pub const STAGE_VAR: &str = "TALEBOX_STAGE";

// ── the decision ───────────────────────────────────────────────────────

/// What to do with one write. Three-valued, because "yes" and "no" were
/// the two answers that made the camping trip impossible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
	/// This node holds the pen (or nobody does). Chapter 2, byte for byte.
	Write,
	/// Taken on behalf of `owner`, which we cannot reach. Journal it, badge
	/// it, replay it — and do not, under any circumstance, publish a head
	/// for it.
	Staged { owner: String },
	/// Somebody else holds the pen and can be asked. Unchanged.
	Fenced(Fenced),
}

impl Verdict {
	pub fn is_staged(&self) -> bool { matches!(self, Self::Staged { .. }) }

	/// The node whose pen this write is waiting on, when it is waiting on
	/// one — for the journal's log line and the badge's sentence.
	pub fn owner(&self) -> Option<&str> {
		match self {
			Self::Write => None,
			Self::Staged { owner } => Some(owner),
			Self::Fenced(f) => Some(&f.owner),
		}
	}
}

/// Everything the verdict is made of, and nothing else — so [`decide`]
/// stays a function of its arguments and the tests can enumerate the
/// whole space.
pub struct Ask<'a> {
	/// The placement doc in force. `None` is a box that never joined a
	/// federation, and it fences nothing.
	pub doc: Option<&'a Doc>,
	pub dataset: &'a str,
	/// This node's name in that doc.
	pub me: &'a str,
	/// Does this request change anything? A read is served, always, by
	/// every posture — see [`crate::fenced`].
	pub write: bool,
	/// Does the write carry a client-minted op id, so the owner's dedupe
	/// can recognize it on replay? Only such a write can be staged; see
	/// the module docs.
	pub journaled: bool,
	/// Can the owner be reached right now? A reachable owner is asked, not
	/// staged for — staging past a live owner would be inventing a
	/// partition, and two writers on one dataset is the one failure this
	/// design exists to prevent.
	pub owner_reachable: bool,
	/// Has a human at this box elected shared-stage mode?
	pub enabled: bool,
}

/// The one decision. [`crate::fenced::Fence`] is its caller, and
/// [`crate::fenced::check`] is the half of it that predates this module —
/// called here rather than restated, so a stage and a fence can never
/// disagree about who owns what.
pub fn decide(ask: Ask) -> Verdict {
	let Err(fenced) = check(ask.doc, ask.dataset, ask.me, ask.write) else {
		return Verdict::Write;
	};
	if !ask.enabled || !ask.journaled || ask.owner_reachable {
		return Verdict::Fenced(fenced);
	}
	Verdict::Staged {
		owner: fenced.owner,
	}
}

// ── reachability, injected ─────────────────────────────────────────────

/// Who is answering right now. The wire's knowledge, reaching `common`
/// without `common` learning that `talebox` exists.
pub trait Reach: Send + Sync {
	/// Asked once per write, deliberately. Caching this is caching the
	/// partition, and the WAN coming back is the whole event.
	fn reachable(&self, node: &str) -> bool;
}

/// Nobody is down. The default, and what every box that was never handed
/// the wire's knowledge gets: a stage that stages nothing is a fence, and
/// a fence is the safe way to be missing a fact.
pub struct Everyone;

impl Reach for Everyone {
	fn reachable(&self, _node: &str) -> bool { true }
}

/// [`Stage::reaching`]'s wrapper, so a caller can hand over a closure
/// without declaring a type for it.
struct Asking<F>(F);

impl<F: Fn(&str) -> bool + Send + Sync> Reach for Asking<F> {
	fn reachable(&self, node: &str) -> bool { (self.0)(node) }
}

/// A box's standing posture: is it a stage, and who can it reach?
///
/// Cheap to clone and it caches no decision — the same contract
/// [`crate::fenced::Fence`] keeps, and for the same reason.
#[derive(Clone)]
pub struct Stage {
	enabled: bool,
	reach: Arc<dyn Reach>,
}

impl Default for Stage {
	fn default() -> Self { Self::off() }
}

impl fmt::Debug for Stage {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(f, "Stage({})", if self.enabled { "on" } else { "off" })
	}
}

impl Stage {
	/// Not a stage. Every box, unless a human said otherwise.
	pub fn off() -> Self {
		Self {
			enabled: false,
			reach: Arc::new(Everyone),
		}
	}

	/// A stage, for tests and for a caller that already read the switch.
	pub fn on() -> Self {
		Self {
			enabled: true,
			reach: Arc::new(Everyone),
		}
	}

	/// Reads [`STAGE_VAR`], and says so out loud when it is on.
	///
	/// Loud because a box quietly accepting writes it has no authority for
	/// is the one thing about this feature a human must never discover by
	/// surprise. One line in a service's `build`.
	pub fn from_env() -> Self {
		let enabled = on_in_env();
		if enabled {
			warn!(
				"{STAGE_VAR} is on: this box is a SHARED STAGE. It will accept \
				 journaled writes for datasets owned by nodes it cannot reach, hold \
				 them on disk, serve them badged as provisional, and replay them to \
				 the owner on reconnect. It does not own those datasets, it will not \
				 publish heads for them, and nothing here is durable until the owner \
				 says so."
			);
		}
		Self {
			enabled,
			reach: Arc::new(Everyone),
		}
	}

	/// Hands over the wire's knowledge of who is down, as a closure — the
	/// shape a test reaches for.
	///
	/// The production wiring goes through [`Stage::with_reach`] instead,
	/// from [`crate::node::Plane::reaching`]: `talebox::fed::Node` already
	/// tracks who has gone silent, so it implements [`Reach`] itself rather
	/// than being wrapped in a closure that reads it.
	pub fn reaching<F>(mut self, reachable: F) -> Self
	where
		F: Fn(&str) -> bool + Send + Sync + 'static,
	{
		self.reach = Arc::new(Asking(reachable));
		self
	}

	/// The same, for a caller with a type of its own to answer with — which
	/// is what `talebox::fed::Node` is. [`crate::node::Plane::reaching`] is
	/// the one production caller.
	pub fn with_reach(mut self, reach: Arc<dyn Reach>) -> Self {
		self.reach = reach;
		self
	}

	pub fn enabled(&self) -> bool { self.enabled }

	pub fn reachable(&self, node: &str) -> bool { self.reach.reachable(node) }
}

/// Has a human elected shared-stage mode on this box?
///
/// [`Stage::from_env`] answers the same question and shouts about it; this
/// is for the callers that need the fact without the sermon — chiefly
/// `pool::head::Pen`'s wiring, which sets the pen once per doc delivery and
/// would otherwise reprint the warning every twenty seconds.
pub fn on_in_env() -> bool { enabled_in(env::var(STAGE_VAR).ok().as_deref()) }

/// The switch's grammar, kept apart from the environment so a test can say
/// what it means without racing every other test in the process.
fn enabled_in(set: Option<&str>) -> bool {
	match set {
		Some(v) => !matches!(v.trim(), "" | "0" | "off" | "false" | "no"),
		None => false,
	}
}

#[cfg(test)]
mod tests;
