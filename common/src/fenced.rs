//! **The fence.** One node's refusal to write a dataset it no longer owns.
//!
//! An ownership flip is a doc signature — nothing is deployed, nothing is
//! restarted, and the old owner is still up and still holding the data. The
//! only thing that makes that safe is that the ex-owner *stops writing* the
//! moment it reads the doc. That is this module, and it is why it lands
//! with the first flip rather than after it: a flip without a fence is two
//! pens on one page.
//!
//! ```text
//! doc.owner_of(dataset) == me   → read ok, write ok
//! doc.owner_of(dataset) != me   → read ok, write Fenced
//! no doc at all                 → read ok, write ok
//! a doc that can't be read      → read ok, write Fenced
//! ```
//!
//! The last row is boot's ([`Fed::closed`]): a box that held a doc and can't
//! verify what is on disk now has no doc in force to keep, and "no doc"
//! would make it a federation of zero that owns everything. So every write
//! is refused with the reason until a human puts a doc back, and every read
//! is served as it always is.
//!
//! Chapter 3 adds one more row, and only one: a box a human has put in
//! **shared-stage mode** may take a *journaled* write for an owner it
//! cannot reach, instead of refusing it (see [`crate::stage`]). That is
//! [`Fence::verdict`], and it is the same [`check`] underneath — the
//! stage does not get a second opinion about who owns what.
//!
//! **Reads are always served.** A fenced node still holds a full, verified
//! replica; refusing reads would turn a routing change into an outage, and
//! serving a slightly stale read is the whole reason a replica exists.
//!
//! **A federation of zero fences nothing.** A box with no placement doc is
//! chapter 2, byte for byte — the guard is a lookup that returns `Ok`
//! before it looks at anything else.
//!
//! ## One decision, two doors
//!
//! [`check`] is the only place the question is answered. The axum layer
//! ([`fence_writes`]) and the socket guard ([`Fence::check_socket`]) both
//! call it, so a client that hits the wrong door over HTTP and a client
//! that hits it over a websocket get the *same* [`Fenced`] value with the
//! same owner and the same addresses. Two guards would eventually disagree,
//! and the one they disagreed about would be the write that got through.
//!
//! ## Wired to doc receipt
//!
//! [`Fence`] reads [`Fed::doc`] on every call rather than caching a
//! decision — and, for the same reason, [`Fed::me`] too. [`Fed::accept`]
//! swaps the doc in force under one lock, so the request *after* a doc
//! arrives is already fenced — within this process there is no window
//! between "this node learned it lost the pen" and "this node stopped
//! writing", and no restart in between either. Across processes there is
//! one: a doc the CLI takes reaches the daemon at its next beacon, not
//! sooner (FED-4, robustness 2026-09-06).
//!
//! ## Where a service gets one
//!
//! [`crate::node::fence`], off the same [`crate::node::Plane`] the wire
//! hangs on — one line in a service's `build`, and the same line whether
//! or not this box ever joined a federation.

use std::{
	fmt,
	sync::{
		Arc,
		atomic::{AtomicU64, Ordering},
	},
};

use axum::{
	Json,
	extract::{Extension, Request},
	middleware::Next,
	response::{IntoResponse, Response},
};
use hyper::{Method, StatusCode};
use proquint::Quintable;
use serde::{Deserialize, Serialize};

use crate::{
	federation::{Doc, Fed},
	socket::SocketMessage,
	stage::{self, Ask, Stage, Verdict},
	utils::get_secs,
	vreji::log_node,
};

/// A write that arrived at the wrong node, with the right one named.
///
/// Carries the owner's addresses because a refusal a client can't act on is
/// just an error: the point is that the app retries at the right door on
/// its own, which is what makes a flip's RTO the doc's propagation time
/// rather than a human's.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Fenced {
	pub dataset: String,
	/// The node that holds the pen — one quint, and the prefix of every ID
	/// it mints.
	pub owner: String,
	/// Where to reach it, in the doc's order.
	pub addrs: Vec<String>,
	/// Why, when there is no owner to name: the box booted fenced because
	/// its placement doc can't be read ([`Fed::closed`]). Empty otherwise —
	/// and absent from the JSON then, so what the app reads for a pen move
	/// is the shape it always was.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub why: String,
}

impl fmt::Display for Fenced {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		if !self.why.is_empty() {
			return f.write_str(&self.why);
		}
		write!(
			f,
			"'{}' is owned by '{}' now; this node serves reads of it and refuses \
			 writes",
			self.dataset, self.owner
		)?;
		if let Some(addr) = self.addrs.first() {
			write!(f, ". Write to {addr}")?;
		}
		Ok(())
	}
}

impl From<Fenced> for String {
	/// What a socket handler returns. `handle_socket` turns an `Err(String)`
	/// into a `type: Err` reply, so the socket plane's wording is this
	/// [`Display`] and not a second sentence that could drift from it.
	fn from(v: Fenced) -> Self { v.to_string() }
}

impl IntoResponse for Fenced {
	/// **409 Conflict**, and not 421 Misdirected Request.
	///
	/// 421 is defined for a connection reused against an authority it isn't
	/// authoritative for, and RFC 9110 tells a client it may retry *on a new
	/// connection to the same authority* — which is precisely the wrong
	/// advice here, since the same authority will refuse again until the
	/// doc flips back. 409 says the target resource's state conflicts with
	/// the request, which is exactly true, and leaves the body to say where
	/// the pen went.
	fn into_response(self) -> Response {
		(StatusCode::CONFLICT, Json(self)).into_response()
	}
}

/// The one decision. Everything else in this module is a caller.
///
/// `write` rather than a method or a verb: the two planes disagree about
/// what a write looks like (an unsafe HTTP method; a socket message
/// carrying a `value`), and they agree about everything after that.
pub fn check(
	doc: Option<&Doc>,
	dataset: &str,
	me: &str,
	write: bool,
) -> Result<(), Fenced> {
	if !write {
		return Ok(());
	}
	let Some(doc) = doc else { return Ok(()) };
	if doc.writable_by(dataset, me) {
		return Ok(());
	}
	// `writable_by` only says no when there *is* an owner and it isn't us.
	let owner = doc.owner_of(dataset).unwrap_or_default();
	record_refusal(owner, doc.epoch);
	Err(Fenced {
		dataset: dataset.to_string(),
		owner: owner.to_string(),
		addrs: doc.node(owner).map(|n| n.at.clone()).unwrap_or_default(),
		why: String::new(),
	})
}

// ── the refusal, written down ───────────────────────────────────
//
// `fed_fence` is the column the safety screen reads when a family asks why
// their app says the pen moved. It had a reader and no writer, so the
// answer was permanently "nothing here". This is the writer, and it lives
// at [`check`] because that is the one place the question is answered — a
// second one at each door would eventually count a refusal twice or not at
// all.

/// `fed_fence` — owner, doc epoch, writes refused.
const FED_FENCE: &str = "fed_fence";

/// How often a burst of refusals leaves a record.
///
/// A refusal is a client talking to the wrong box, and a client that keeps
/// retrying is the *normal* shape of one — so the volume is the app's, not
/// the household's, and writing a record per refusal would let a stuck
/// retry loop fill the log. A minute is short enough that a human watching
/// the screen during a flip sees it move.
const REFUSAL_SECS: u64 = 60;

/// Refusals since the last record, and when that record was written.
static REFUSED: AtomicU64 = AtomicU64::new(0);
static REFUSED_AT: AtomicU64 = AtomicU64::new(0);

/// Counts one refusal, and writes the burst down when the window is up.
///
/// The *first* refusal after a quiet minute writes immediately — the fact a
/// person needs is "writes are being refused here, and the pen is over
/// there", and it is needed while they are still looking. Everything after
/// it is counted into the next record, which carries the owner of the
/// refusal that closed the window: one service writes one dataset, so that
/// is the same owner for every refusal in it.
fn record_refusal(owner: &str, doc_epoch: u64) {
	let Some(refused) = burst() else { return };
	log_node(FED_FENCE, [
		// A node name is one quint by construction, so it fits a column; a
		// name that isn't one records as 0, and the doc refuses those at
		// signing time.
		u16::from_quint(owner).map(u64::from).unwrap_or(0),
		doc_epoch,
		refused,
		0,
		0,
	]);
}

/// How many refusals to write down *now*, if any.
fn burst() -> Option<u64> {
	REFUSED.fetch_add(1, Ordering::Relaxed);
	// Under this crate's own tests every refusal is its own record: the
	// counters are process-global and the test log is one folder for the
	// whole binary, so a coalesced burst would be an assertion about
	// whichever test happened to close the window.
	if cfg!(test) {
		REFUSED.fetch_sub(1, Ordering::Relaxed);
		return Some(1);
	}
	let now = get_secs();
	let last = REFUSED_AT.load(Ordering::Relaxed);
	if now.saturating_sub(last) < REFUSAL_SECS {
		return None;
	}
	// Whoever wins the swap writes the record; the rest keep counting into
	// the next one, so a burst across threads is one row and not twenty.
	REFUSED_AT
		.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
		.ok()?;
	Some(REFUSED.swap(0, Ordering::Relaxed))
}

/// Is this request a write? Everything RFC 9110 doesn't call safe.
///
/// Safe methods rather than a list of writing ones, so a method nobody
/// thought about is fenced rather than waved through.
pub fn is_write(method: &Method) -> bool { !method.is_safe() }

/// A service's standing answer to "may I write?", ready to be cloned into
/// an axum `Extension` and a socket handler alike.
///
/// One dataset per handle because that is the shape of a slepau: chunk's
/// writes all land in `chunk`, and the record's `write` names whose pen that
/// is. A service that touches more than one calls [`Fence::check_dataset`].
#[derive(Clone)]
pub struct Fence {
	fed: Option<Arc<Fed>>,
	/// This node's name when there is no [`Fed`] to ask — see [`Fence::me`].
	me: String,
	/// The dataset this service writes ([`crate::conf::Conf::pool_dataset`]).
	pub dataset: String,
	/// This box's shared-stage posture. [`Stage::off`] unless a human said
	/// otherwise, and [`Stage::off`] changes nothing anywhere.
	stage: Stage,
}

impl Fence {
	pub fn new(
		fed: Option<Arc<Fed>>,
		me: impl Into<String>,
		dataset: impl Into<String>,
	) -> Self {
		Self {
			fed,
			me: me.into(),
			dataset: dataset.into(),
			stage: Stage::off(),
		}
	}

	/// Elects shared-stage mode on this fence — one line in a service's
	/// `build`, beside the one that builds the fence itself.
	///
	/// On the [`Fence`] rather than beside it because the stage's answer is
	/// an *amendment* to the fence's: three values where there were two, off
	/// the same doc and the same `me`. Two objects would be two places to
	/// ask, and the one they disagreed about would be the write that got
	/// through.
	pub fn with_stage(mut self, stage: Stage) -> Self {
		self.stage = stage;
		self
	}

	pub fn stage(&self) -> &Stage { &self.stage }

	/// The fence a service actually gets: both halves of the question — the
	/// doc and this node's name in it — come from [`Fed`], per call.
	pub fn of(fed: Arc<Fed>, dataset: impl Into<String>) -> Self {
		Self::new(Some(fed), "", dataset)
	}

	/// A fence with no federation behind it — the dev loop, and every box
	/// that never joined one. Refuses nothing, ever.
	pub fn solo(me: impl Into<String>, dataset: impl Into<String>) -> Self {
		Self::new(None, me, dataset)
	}

	/// The doc in force *right now*. Read per call on purpose: see the
	/// module docs on doc receipt.
	pub fn doc(&self) -> Option<Arc<Doc>> { self.fed.as_ref().and_then(|f| f.doc()) }

	/// This node's name in the doc in force, read per call for the same
	/// reason the doc is — and one the doc's own freshness doesn't cover.
	///
	/// A box boots before it joins anything: no doc, so no name. A `me`
	/// captured then is the empty string forever, and the empty string owns
	/// nothing — so the first doc to arrive would fence the node out of its
	/// own datasets, and only a restart would let it write again. Asking
	/// [`Fed`] each time makes joining a federation a doc receipt like any
	/// other.
	///
	/// Falls back to the name this fence was built with, which is what
	/// [`Fence::solo`] and the tests use.
	pub fn me(&self) -> String {
		self
			.fed
			.as_ref()
			.and_then(|fed| fed.me())
			.unwrap_or_else(|| self.me.clone())
	}

	pub fn check(&self, write: bool) -> Result<(), Fenced> {
		self.check_dataset(&self.dataset, write)
	}

	pub fn check_dataset(&self, dataset: &str, write: bool) -> Result<(), Fenced> {
		if let Some(shut) = self.shut(dataset, write) {
			return Err(shut);
		}
		check(self.doc().as_deref(), dataset, &self.me(), write)
	}

	/// The box-wide refusal on a box that booted fenced ([`Fed::closed`]).
	/// Never a read; always a write — there is no doc to say whose pen
	/// anything is, so there is nobody to stage a write for either.
	fn shut(&self, dataset: &str, write: bool) -> Option<Fenced> {
		if !write {
			return None;
		}
		let why = self.fed.as_ref()?.why_closed()?;
		Some(Fenced {
			dataset: dataset.to_string(),
			owner: String::new(),
			addrs: vec![],
			why: why.to_string(),
		})
	}

	/// The three-valued answer, for a door that can honour a
	/// [`Verdict::Staged`] — that is, one that will write the accepted
	/// entry into a [`client::journal::Journal`] before it acks.
	///
	/// `journaled` is whether the write carries a client-minted op id.
	/// [`Fence::check`] is this function with `journaled: false`, which is
	/// why every door that has no journal still behaves exactly as it did
	/// before shared-stage mode existed.
	pub fn verdict(&self, dataset: &str, write: bool, journaled: bool) -> Verdict {
		if let Some(shut) = self.shut(dataset, write) {
			return Verdict::Fenced(shut);
		}
		let doc = self.doc();
		let owner = doc
			.as_deref()
			.and_then(|d| d.owner_of(dataset))
			.unwrap_or_default()
			.to_owned();
		stage::decide(Ask {
			doc: doc.as_deref(),
			dataset,
			me: &self.me(),
			write,
			journaled,
			// Asked per call, and only when there is an owner to ask about: an
			// unowned dataset never reaches the stage's half of the decision.
			owner_reachable: owner.is_empty() || self.stage.reachable(&owner),
			enabled: self.stage.enabled(),
		})
	}

	/// The socket half: a message carrying a `value` is a write.
	///
	/// That is the protocol's own distinction — `{resource}` asks,
	/// `{resource, value}` sets — so the fence reads it rather than
	/// maintaining a second list of which resources write. A
	/// [`crate::socket::ResourceMessage`] is checked through its `.message`.
	pub fn check_socket(&self, m: &SocketMessage) -> Result<(), Fenced> {
		self.check(m.value.is_some())
	}

	/// [`Fence::verdict`] off a socket message, for a service whose socket
	/// handler holds a stage journal.
	///
	/// A message carrying an `op` is a journaled write — the app's journal
	/// put it there, and it is the id the owner will dedupe on when this
	/// stage replays it. A message with a `value` and no `op` is a write
	/// nothing could replay, so it is fenced, exactly as before.
	pub fn verdict_socket(&self, m: &SocketMessage) -> Verdict {
		self.verdict(&self.dataset, m.value.is_some(), m.op.is_some())
	}
}

/// The axum half. Mount it with the [`Fence`] as an extension:
///
/// ```ignore
/// Router::new()
///   .route("/chunks", post(post_chunk))
///   .layer(axum::middleware::from_fn(fence_writes))
///   .layer(Extension(fence.clone()));
/// ```
///
/// A router with no [`Fence`] extension is not an error — it is a service
/// that hasn't been wired into a federation yet, and it must keep working.
pub async fn fence_writes(
	fence: Option<Extension<Fence>>,
	request: Request,
	next: Next,
) -> Response {
	if let Some(Extension(fence)) = fence {
		if let Err(fenced) = fence.check(is_write(request.method())) {
			log::info!("Fenced {} {}: {fenced}", request.method(), request.uri());
			return fenced.into_response();
		}
	}
	next.run(request).await
}

#[cfg(test)]
mod tests;
