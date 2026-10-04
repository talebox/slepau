//! **The union plane** — entries or facts, over the node's authenticated
//! HTTP.
//!
//! [`client::union`] is the verb: `Offer` → `Want` → `Cargo` → `Landings`,
//! four immutable types and two pure functions, testable without a socket.
//! This module is the hop those four types take between two boxes, and the
//! loop that decides to take it. Two endpoints, both of them the *node's*
//! rather than a slepau's, because *which* box holds a dataset's pen is a
//! runtime question the record answers — which is the very question
//! that made the sender a carrier:
//!
//! ```text
//! POST /pool/union/offer   Offer  -> Want      "here is what I hold"
//! POST /pool/union/cargo   Cargo  -> Landings  "here they are"
//! ```
//!
//! ## Why HTTP, and not a fifth wire message
//!
//! [`common::wire`] is a 4 KiB control plane and says so at length: doc,
//! beacon, head, ping, and [`common::wire::Wire::encode`] refuses anything
//! larger in both directions. A stage's journal is a family's *writes* —
//! whole values, a run at a time — so it belongs where the blobs already
//! went, on the node-key-authenticated HTTP hop [`crate::blob`] built. The
//! wire's four messages do not change (`docs/talebox_implementation.md`,
//! D2), and nothing here is a second protocol: it is
//! [`crate::blob::Plane::caller`]'s authentication, [`crate::blob::Http`]'s
//! transport, and a different body.
//!
//! ## The pen is checked before the entries are
//!
//! A box that does not hold the offered dataset's pen refuses the whole
//! union with [`common::fenced::Fenced`] — the same 409 and the same
//! sentence every other fenced write gets, addresses included. Taking the
//! entries anyway would make this box a second carrier for writes it can
//! only relay again, and a relay chain is how one refusal turns into three
//! copies of somebody's note nobody can account for. Union moves entries.
//! It never moves authority, and it never *acquires* any either.
//!
//! ## Two lanes, one verb
//!
//! The record decides which payload rides the cargo. A dataset that names
//! exactly one writer ([`common::federation::Doc::owner_of`]'s answer) is
//! the **mailbox**: the fence refuses a non-writer, and the entries go to
//! the pen as [`client::journal::Entry`] values through `Intake::take`. A
//! dataset that names nobody — `write = "member"`, a root dataset, several
//! writers, no record at all — is the **fold**: every member holds the log,
//! and the cargo is JSON `Fact<O>` values adopted through
//! `Intake::adopt_facts` in one call (docs/replication.md, "Facts and
//! union"). The offer, the want, the ceiling and the landings do not fork;
//! only what sits inside the cargo does, and a refusal is `None` on either
//! lane.
//!
//! ## The half that costs nothing, and pays anyway
//!
//! The offer's answer has two lists. `want` is the interesting one; `known`
//! is the one that makes the round trip worth making even when the wire is
//! slow: an op the owner already applied clears a camper's queue with
//! nothing but its id crossing. A phone that came home through some other
//! door, a stage that already delivered and lost the answer, a re-drain
//! after a reboot — all of them are `known`, and all of them empty a
//! journal for the price of one 32-bit proquint.
//!
//! ## Refusals are held, not dropped
//!
//! [`client::union::Landing::outcome`] is an `Option` and `None` clears
//! nothing ([`client::journal::Journal::land`] is where that is
//! enforced). A wedged entry is visible in a pending count; a discarded one
//! is not.
//!
//! ## The direction with no round trip in it
//!
//! [`heard`] is the other half, and it costs nothing at all: the owner's
//! signed head already says which ops its pen applied and how far it has
//! sealed, so a head arriving on the wire empties this box's queue with no
//! offer, no cargo and nobody's socket in the middle
//! (`docs/talebox_implementation.md`, D3). A camper who came home through
//! another door clears the campsite's copy of their write without the two
//! boxes ever speaking about it.

// The two fallible functions below answer `Result<_, Response>` — axum's own
// answer type, the shape `IntoResponse` routes are written in. Boxing it for
// a size lint would respell their signatures for a memory hint.
#![allow(
	clippy::result_large_err,
	reason = "the Err half is axum's Response, the door's answer type — boxing it respells the routes"
)]

use std::{
	collections::BTreeSet,
	sync::{Arc, Mutex},
};

use axum::{
	Json, Router,
	http::{HeaderMap, Method, StatusCode},
	response::{IntoResponse, Response},
	routing::post,
};
use client::{
	journal::{Entry, Journal, Outcome},
	pocket::Bundle,
	union::{
		Cargo, Carried, Held, Landing, Landings, Offer, Took, UNION_MAX, Unioned, Want,
		duplicates, wanted,
	},
};
use common::{federation::Doc, node::Intake};
use log::{debug, error, info, warn};
use pool::head::SignedHead;
use serde::{Serialize, de::DeserializeOwned};

use crate::blob::{Http, Plane};

/// `<UNION>offer` — where a carrier says what it holds.
///
/// Built rather than a `const` because [`crate::web::routing::UNION`] is
/// generated from `config/routes.toml` and `concat!` won't take a static.
/// One function per path so the router, the signature and the client all
/// spell it the same way — a path signed one way and dialed another is a
/// 403 with nothing to read.
/// A path's spelling lives here so the router, the signature and the client
/// all agree; `pub(crate)` because the matrix cells drive the same door a
/// peer does.
pub(crate) fn offer_path() -> String { format!("{}offer", crate::web::routing::UNION) }

/// `<UNION>cargo` — where the entries themselves land.
/// `pub(crate)` because the matrix cells drive the same door a peer does.
pub(crate) fn cargo_path() -> String { format!("{}cargo", crate::web::routing::UNION) }

/// `<UNION>gossip` — where a node's pocket exchanges freshness with a
/// peer's (D5–D7): registers, mint-requests, envelopes, receipts.
/// `pub(crate)` because the CLI's checkout knocks on it too
/// (`crate::doc`): a doc carried in through here takes the same
/// `take_doc` a doc off the wire does, on the node running on this box.
pub(crate) fn gossip_path() -> String { format!("{}gossip", crate::web::routing::UNION) }

/// A refusal with its reason in the body, exactly as [`crate::blob`]'s is.
/// Every one of these is read by a human staring at a queue that isn't
/// emptying.
fn refuse(status: StatusCode, why: &str) -> Response {
	(status, format!("{why}\n")).into_response()
}

// ── the lane ───────────────────────────────────────────────────────────

/// **Which shape a dataset's union takes.** The record decides, not the
/// payload: [`Doc::owner_of`] naming exactly one writer is the whole
/// predicate.
///
/// - [`Lane::Mailbox`] — one writer owns the dataset. Everybody else carries
///   the write to it and the pen applies it through [`Intake::take`]; the
///   fence refuses a non-writer before a single entry is parsed, which is
///   exactly the authority the mailbox has always been.
/// - [`Lane::Fold`] — nothing names one writer: `write = "member"`, a root
///   dataset, several named writers, or no record at all. Every member folds
///   the same facts through [`Intake::adopt_facts`], and the fold is the
///   state (docs/replication.md, "Facts and union").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lane {
	Mailbox,
	Fold,
}

/// The lane, from the record. No record is Fold: nothing names a writer, so
/// there is no mailbox to keep and a federation of zero is chapter 2.
fn lane(doc: Option<&Doc>, dataset: &str) -> Lane {
	if doc.and_then(|doc| doc.owner_of(dataset)).is_some() {
		Lane::Mailbox
	} else {
		Lane::Fold
	}
}

// ── the endpoints ──────────────────────────────────────────────────────

/// Both halves of the verb, on the plane that already knows who is enrolled.
///
/// `None` — a box with no pool and so no node key — mounts nothing, which
/// is right: there is no doc to recognise a caller against, and a union
/// endpoint that answered anyway would take a stranger's writes.
pub fn routes(plane: Option<Arc<Plane>>) -> Router {
	let Some(plane) = plane else {
		return Router::new();
	};
	let cargo = plane.clone();
	let gossip = plane.clone();
	Router::new()
		.route(
			&offer_path(),
			post(move |headers: HeaderMap, Json(offer): Json<Offer>| {
				let plane = plane.clone();
				async move { offer_endpoint(&plane, offer, &headers) }
			}),
		)
		.route(
			&cargo_path(),
			post(
				move |headers: HeaderMap, Json(body): Json<serde_json::Value>| {
					let plane = cargo.clone();
					async move { cargo_endpoint(&plane, body, &headers) }
				},
			),
		)
		.route(
			&gossip_path(),
			post(move |headers: HeaderMap, Json(body): Json<Bundle>| {
				let plane = gossip.clone();
				async move { gossip_endpoint(&plane, body, &headers) }
			}),
		)
}

/// **Who is asking, and may this box answer for that dataset at all** — the
/// two questions both endpoints ask before they read a single entry.
///
/// Authentication then the fence, in that order and both before anything
/// else: a box that has lost the pen must refuse the union with the doc's
/// own sentence rather than with "I don't carry that slepau", which would
/// send a carrier looking for a bug in its own deployment.
fn allowed(
	plane: &Plane,
	dataset: &str,
	path: &str,
	headers: &HeaderMap,
) -> Result<String, Response> {
	let (name, _) = plane.caller(&Method::POST, path, headers)?;
	if let Err(fenced) = common::fenced::check(
		plane.doc().as_deref(),
		dataset,
		&plane.me(),
		// Always a write: every reason to union is a write arriving.
		true,
	) {
		// By name and by reason, because a carrier reads this as "my queue
		// isn't moving" and the answer is in the sentence.
		info!("[union] Refused {name}'s union of '{dataset}': {fenced}");
		return Err(fenced.into_response());
	}
	Ok(name)
}

/// Where a relayed entry for this dataset lands, or a 404-shaped refusal
/// saying this box doesn't carry that slepau.
///
/// Looked up *after* the fence, and after the cargo's ceiling where there
/// is one, because it is the only one of the checks that is about this
/// box's build rather than about the caller — and a deployment answer given
/// in place of an authority answer is the one a carrier acts on wrongly.
fn intake_of(dataset: &str, name: &str) -> Result<Arc<dyn Intake>, Response> {
	let service = crate::fed::service_of(dataset).ok_or_else(|| {
		warn!("[union] {name} offered '{dataset}', which names no slepau.");
		refuse(
			StatusCode::NOT_FOUND,
			"That dataset doesn't name a slepau this box could carry.",
		)
	})?;
	common::node::Plane::current()
		.and_then(|plane| plane.intake(service))
		.ok_or_else(|| {
			warn!("[union] {name} offered '{dataset}' and this box carries no {service}.");
			refuse(
				StatusCode::NOT_FOUND,
				&format!(
					"This box doesn't carry {service}, so there is nothing here to take \
					 those writes."
				),
			)
		})
}

/// `POST <UNION>offer` — "here is every (user, op) I hold for this dataset."
fn offer_endpoint(plane: &Plane, offer: Offer, headers: &HeaderMap) -> Response {
	let name = match allowed(plane, &offer.dataset, &offer_path(), headers) {
		Ok(v) => v,
		Err(response) => return response,
	};
	let intake = match intake_of(&offer.dataset, &name) {
		Ok(v) => v,
		Err(response) => return response,
	};
	let want = match lane(plane.doc().as_deref(), &offer.dataset) {
		Lane::Mailbox => wanted(&offer, |held| intake.seen(&held.user, &held.op)),
		Lane::Fold => {
			// The facts face names a held fact the same way a journal does, so
			// one `wanted` answers both lanes and the split can never fork the
			// offer's arithmetic.
			let known: BTreeSet<Held> = intake
				.facts_held()
				.unwrap_or_default()
				.into_iter()
				.collect();
			wanted(&offer, |held| known.contains(held))
		},
	};
	debug!(
		"[union] {name} offers {} write(s) for '{}': {} wanted, {} already here.",
		offer.held.len(),
		offer.dataset,
		want.want.len(),
		want.known.len()
	);
	Json(want).into_response()
}

/// `POST <UNION>cargo` — the entries or the facts, and what the pen did
/// with each.
///
/// The body arrives as raw JSON because the lane decides its type, and the
/// lane is a question about the record, not about the bytes. Every check
/// that comes before the payload — authentication, the fence, the ceiling,
/// and which box carries the slepau — is shared by both halves below.
fn cargo_endpoint(
	plane: &Plane,
	body: serde_json::Value,
	headers: &HeaderMap,
) -> Response {
	// The dataset first: it is the fence's input and the lane's, and a body
	// that cannot name it cannot be a cargo at all.
	let Some(dataset) = body
		.get("dataset")
		.and_then(|v| v.as_str())
		.map(str::to_owned)
	else {
		return refuse(
			StatusCode::UNPROCESSABLE_ENTITY,
			"A union cargo has to name its dataset; without one there is no lane and \
			 no pen to ask.",
		);
	};
	let name = match allowed(plane, &dataset, &cargo_path(), headers) {
		Ok(v) => v,
		Err(response) => return response,
	};
	match lane(plane.doc().as_deref(), &dataset) {
		Lane::Mailbox => cargo_entries(&name, &dataset, body),
		Lane::Fold => cargo_facts(&name, &dataset, body),
	}
}

/// The mailbox lane's half of the cargo endpoint: relayed entries, byte for
/// byte what this endpoint did before the split.
fn cargo_entries(name: &str, dataset: &str, body: serde_json::Value) -> Response {
	let cargo: Cargo<Entry> = match serde_json::from_value(body) {
		Ok(cargo) => cargo,
		Err(err) => {
			return refuse(
				StatusCode::UNPROCESSABLE_ENTITY,
				&format!("This cargo for '{dataset}' doesn't read as mailbox entries: {err}"),
			);
		},
	};
	// The same ceiling `Wire::decode` has, arrived at from the other side: an
	// enrolled peer may not make this box parse and apply an unbounded body,
	// and a carrier holding more delivers the rest on the next round anyway.
	if cargo.entries.len() > UNION_MAX {
		warn!(
			"[union] {name} sent {} entries for '{dataset}', over the {UNION_MAX} ceiling.",
			cargo.entries.len()
		);
		return refuse(
			StatusCode::PAYLOAD_TOO_LARGE,
			&format!(
				"{UNION_MAX} entries is the ceiling on one union; send the rest on the \
				 next round."
			),
		);
	}
	let intake = match intake_of(dataset, name) {
		Ok(v) => v,
		Err(response) => return response,
	};
	let landings = cargo
		.entries
		.iter()
		.map(|carried| {
			let took = intake.take(name, &carried.user, &carried.entry);
			if let Err(why) = &took {
				// The one a human has to see: this box is about to tell a carrier
				// to keep holding somebody's write.
				warn!(
					"[union] Refused {}'s write {} from {name}: {why}",
					carried.user, carried.entry.op
				);
			}
			// The carrier's bookkeeping, restated here and nowhere else: a slepau
			// that had to name the user and the op again would be a second place
			// for them to be wrong.
			Landing::of(&Held::new(&carried.user, &carried.entry.op), took)
		})
		.collect::<Vec<_>>();
	let refused = landings.iter().filter(|l| l.outcome.is_none()).count();
	info!(
		"[union] Took {} of {name}'s {} write(s) for '{dataset}'{}.",
		landings.len() - refused,
		landings.len(),
		if refused > 0 {
			format!(", refused {refused}")
		} else {
			String::new()
		}
	);
	Json(Landings { landings }).into_response()
}

/// The fold lane's half: JSON `Fact<O>` values, adopted all-or-nothing.
fn cargo_facts(name: &str, dataset: &str, body: serde_json::Value) -> Response {
	let cargo: Cargo<serde_json::Value> = match serde_json::from_value(body) {
		Ok(cargo) => cargo,
		Err(err) => {
			return refuse(
				StatusCode::UNPROCESSABLE_ENTITY,
				&format!("This cargo for '{dataset}' doesn't read as fold facts: {err}"),
			);
		},
	};
	if cargo.entries.len() > UNION_MAX {
		warn!(
			"[union] {name} sent {} facts for '{dataset}', over the {UNION_MAX} ceiling.",
			cargo.entries.len()
		);
		return refuse(
			StatusCode::PAYLOAD_TOO_LARGE,
			&format!(
				"{UNION_MAX} entries is the ceiling on one union; send the rest on the \
				 next round."
			),
		);
	}
	let intake = match intake_of(dataset, name) {
		Ok(v) => v,
		Err(response) => return response,
	};
	// The carried name is the carrier's bookkeeping; the fact's own author is
	// the truth. A cargo that says otherwise is refused whole, before the pen
	// hears of it — otherwise a carrier could relabel a fact and make a
	// landing clear somebody else's queue.
	if let Some(carried) = cargo
		.entries
		.iter()
		.find(|c| c.entry.get("author").and_then(|v| v.as_str()) != Some(c.user.as_str()))
	{
		let why = format!(
			"A fact for '{dataset}' rides as '{}' but its author says otherwise.",
			carried.user
		);
		warn!("[union] Refused {name}'s facts for '{dataset}': {why}");
		return Json(refusals(&cargo.entries, &why)).into_response();
	}
	let facts: Vec<serde_json::Value> = cargo
		.entries
		.iter()
		.map(|carried| carried.entry.clone())
		.collect();
	match intake.adopt_facts(&facts) {
		Ok(landed) => {
			// Every fact is held once this returns; `landed` is how many were
			// new, and a cargo of nothing new is still adopted — the carrier
			// gets its ack, a `Duplicate`, and a fold that did not move.
			let took = Took::new(
				if landed == 0 {
					Outcome::Duplicate
				} else {
					Outcome::Applied
				},
				None,
			);
			let landings = cargo
				.entries
				.iter()
				.map(|carried| Landing::landed(&held_of(carried), took))
				.collect::<Vec<_>>();
			info!(
				"[union] Took {} of {name}'s {} fact(s) for '{dataset}' ({landed} new).",
				landings.len(),
				facts.len()
			);
			Json(Landings { landings }).into_response()
		},
		Err(why) => {
			// The loud direction: a malformed or forged fact refuses the whole
			// cargo, `None` clears nothing, and the carrier keeps every fact.
			warn!("[union] Refused {name}'s facts for '{dataset}': {why}");
			Json(refusals(&cargo.entries, &why.to_string())).into_response()
		},
	}
}

/// One carried fact as the union verb names it. The op's own canonical
/// bytes are the name: the node cannot compute a slepau's `Fold::op_id`
/// from JSON, and nothing on the fold lane clears by name — the receiver's
/// log is the truth — so this is the paper trail a landing keeps, not a key.
fn held_of(carried: &Carried<serde_json::Value>) -> Held {
	let op = carried
		.entry
		.get("op")
		.map(|op| match op {
			serde_json::Value::String(name) => name.clone(),
			other => other.to_string(),
		})
		.unwrap_or_default();
	Held::new(&carried.user, op)
}

/// Every carried fact refused with the same sentence — what a cargo that
/// refused as a whole answers.
fn refusals(entries: &[Carried<serde_json::Value>], why: &str) -> Landings {
	Landings {
		landings: entries
			.iter()
			.map(|carried| Landing::refused(&held_of(carried), why))
			.collect(),
	}
}

/// `POST <UNION>gossip` — one pocket bundle in, one out, between two
/// enrolled nodes.
///
/// Authenticated like every hop on this plane, and **not fenced**:
/// registers move facts, never authority, and a fenced box needs fresh
/// registers most of all. The heavy lifting — the accepts, the watermark,
/// the minting, the spool — is [`common::gossip::exchange`], the same
/// function chunk's socket arm calls, so the phone door and the node door
/// cannot drift.
fn gossip_endpoint(plane: &Plane, bundle: Bundle, headers: &HeaderMap) -> Response {
	let name = match plane.caller(&Method::POST, &gossip_path(), headers) {
		Ok((name, _)) => name,
		Err(response) => return response,
	};
	let answer = common::gossip::exchange(&name, &bundle);
	debug!(
		"[union] Gossiped with {name}: {} request(s), {} envelope(s), {} head(s) back.",
		answer.requests.len(),
		answer.envelopes.len(),
		answer.heads.len()
	);
	Json(answer).into_response()
}

/// **This node's pocket, taken to auth's pen** — one exchange per pass,
/// from the beacon loop.
///
/// The node edge of the cabin walkthrough's return trip: a Pi that
/// spooled the family's mint-requests through a WAN outage hands them
/// over the moment the owner answers, and carries back the envelopes,
/// the watermark and whatever registers are newer. Cheap when there is
/// nothing to say — the caller decides the cadence — and silent when the
/// owner is away: the spool waits, which is what a spool is for.
pub async fn gossip_sweep(node: &crate::fed::Node, plane: &Plane) {
	let Some(doc) = node.doc() else {
		return;
	};
	let dataset = common::conf::Conf::of("auth").pool_dataset;
	let Some(owner) = doc.owner_of(dataset) else {
		return;
	};
	if Some(owner) == node.me().as_deref() {
		// The pen is here; every exchange comes to us.
		return;
	}
	if node.down().contains(owner) {
		return;
	}
	let addrs = doc.node(owner).map(|e| e.at.clone()).unwrap_or_default();
	if addrs.is_empty() {
		return;
	}
	let Some(pocket) = common::gossip::pocket() else {
		return;
	};
	let handout = {
		let Ok(mut pocket) = pocket.lock() else {
			return;
		};
		let now = pool::now_secs();
		pocket.sweep(now);
		pocket.handout(now)
	};
	let bundle = client::pocket::Bundle {
		requests: handout.requests,
		envelopes: handout.envelopes,
		received: handout.received,
		..Default::default()
	};
	let answer: Bundle = match post_json(plane, &addrs, &gossip_path(), &bundle).await {
		Ok(v) => v,
		Err(why) => {
			debug!("[union] Couldn't gossip with {owner}: {why}");
			return;
		},
	};
	// The answer goes through the same door an inbound bundle does: the
	// registers through their accepts, the small stuff into the spool.
	common::gossip::take(owner, &answer, pool::now_secs());
}

// ── the carrier's half ─────────────────────────────────────────

/// One dataset's journal, offered to the node that holds its pen.
///
/// The whole exchange, and the only thing in this file that changes a
/// journal: offer, ack what the owner already had, ship what it lacks, land
/// the answers. Every failure short-circuits to "nothing moved", which is
/// the honest report — an unreachable owner is a queue that waits, and the
/// beacon loop will be back in twenty seconds.
///
/// **The mutex is never held across an `.await`.** [`Journal`] sits
/// behind a `std::sync::Mutex` (the wire's drain holds it too), and a guard
/// that survived a suspension point would stop the beacon loop the first
/// time an owner was slow. [`with`] is what makes that structural rather
/// than a rule to remember.
pub async fn deliver(
	plane: &Plane,
	addrs: &[String],
	dataset: &str,
	journal: &Arc<Mutex<Journal>>,
) -> Unioned {
	let mut count = Unioned::default();
	let Some(held) = with(journal, dataset, |journal| journal.held()) else {
		return count;
	};
	if held.is_empty() {
		// Not a request. A box that is a stage and has nothing held is the
		// commonest box there is, and it must not cost a round trip per peer
		// per beacon to say so.
		return count;
	}
	count.offered = held.len();
	let offer = Offer {
		dataset: dataset.to_owned(),
		held,
	};
	let want: Want = match post_json(plane, addrs, &offer_path(), &offer).await {
		Ok(v) => v,
		Err(why) => {
			debug!("[union] Couldn't offer '{dataset}': {why}");
			return count;
		},
	};
	count.sent = want.want.len();
	count.known = want.known.len();

	// **The half that pays for itself.** An op the owner already applied
	// clears this box's queue without a single entry crossing the wire — a
	// camper who came home through another door, or a delivery whose answer
	// we lost, costs one proquint instead of one whole write.
	if !want.known.is_empty() {
		let landed = duplicates(&want.known);
		count.cleared += land(journal, dataset, &landed);
	}
	let Some(entries) = with(journal, dataset, |journal| journal.cargo(&want.want)) else {
		return count;
	};
	if entries.is_empty() {
		return count;
	}
	let cargo = Cargo {
		dataset: dataset.to_owned(),
		entries,
	};
	let landings: Landings = match post_json(plane, addrs, &cargo_path(), &cargo).await {
		Ok(v) => v,
		Err(why) => {
			// The entries are still here, and still queued. Nothing was lost;
			// the next round offers them again and the owner's dedupe ring
			// answers `known` for any that did land.
			warn!("[union] Couldn't deliver '{dataset}': {why}");
			return count;
		},
	};
	count.refused = landings
		.landings
		.iter()
		.filter(|l| l.outcome.is_none())
		.count();
	count.cleared += land(journal, dataset, &landings.landings);
	count
}

/// **Everything this box is still holding, taken to whichever owner is
/// answering.** One pass, called every beacon tick.
///
/// A pass and not an event, and that distinction is the whole of this
/// function. [`crate::fed::Node::drain_stages`] fires when a peer *leaves*
/// the down set — the WAN coming back, which is the right moment and is
/// not the only one. A Pi that lost power at the campsite and boots at home
/// with the WAN already up never sees a peer leave a down set it was never
/// in, and its held writes would wait for the owner to go down and come
/// back once before anybody noticed. So the trigger stays an event and the
/// *delivery* is a sweep over what is on disk.
///
/// It costs nothing on an ordinary box: a journal with nothing in it makes
/// no request at all (see [`deliver`]), and every box that is not a Pi in a
/// glovebox has no journal at all.
///
/// **Plan, then move, per journal.** [`crate::fed::drain_every_user`] is
/// [`client::demote::plan`] + `execute`: it folds each resource's run into
/// the one write that carries it, under the first op's id. That fold is not
/// an optimisation — without it, forty edits to one note arriving at an
/// owner that moved are forty conflict copies instead of the one
/// `client::demote` promises. It is idempotent, so running it once a tick
/// against a journal whose owner is still away changes nothing.
///
/// It plans against [`crate::canon`] now, which reassembles the owner's
/// newest sealed snapshot out of this box's own pool. That is real work, so
/// it happens after the three cheap refusals above — owner down, no address,
/// nothing held — and therefore only on the ticks where something is
/// actually about to be delivered.
pub async fn deliver_held(node: &crate::fed::Node, plane: &Plane) -> Unioned {
	let mut total = Unioned::default();
	let (Some(current), Some(doc)) = (common::node::Plane::current(), node.doc()) else {
		return total;
	};
	let down = node.down();
	for (service, journal) in current.stages() {
		// The dataset a stage staged *for*: `Fence::verdict_socket` decides
		// off `Conf::pool_dataset` and the journal is what it wrote into, so
		// asking the same config here is asking the same question.
		let dataset = common::conf::Conf::of(service).pool_dataset;
		let Some(owner) = doc.owner_of(dataset) else {
			// Nobody owns it, so nobody was ever fenced out of it and nothing
			// here was staged for anyone.
			continue;
		};
		if down.contains(owner) {
			// Still away. The queue waits, which is what a queue is for.
			continue;
		}
		let addrs = doc.node(owner).map(|e| e.at.clone()).unwrap_or_default();
		if addrs.is_empty() {
			// A NAT'd owner dials us; this direction has nowhere to go. Said out
			// loud rather than skipped silently, because "my queue never empties"
			// deserves a line that names the reason.
			debug!(
				"[union] {owner} owns '{dataset}' and the doc lists no address for \
				 it, so {service}'s held writes have nowhere to go from here. It has \
				 to dial us."
			);
			continue;
		}
		if with(&journal, dataset, |journal| journal.is_empty()).unwrap_or(true) {
			continue;
		}
		with(&journal, dataset, |journal| {
			crate::fed::drain_every_user(journal, &format!("{service}'s stage"), dataset)
		});
		let count = deliver(plane, &addrs, dataset, &journal).await;
		if count.moved() {
			info!("[union] {service} \u{2192} {owner}: {count}");
		}
		total.add(count);
	}
	total
}

/// **The facts this box holds, offered to every live member.** One pass,
/// beside [`deliver_held`] and on the same beacon tick.
///
/// `deliver_held` carries *entries* to the one box that owns a dataset;
/// this carries *facts* to every member, because on a fold-lane dataset
/// every member is a pen. The offer, the want, the cargo and the landings
/// are the very same four messages (`client::union`), over the same
/// authenticated hop — only the payload differs, and the lane decides
/// which.
///
/// It costs nothing on a box that folds nothing: a service whose intake
/// answers `None` to [`Intake::facts_held`] is skipped without a request,
/// and an empty log makes no offer at all.
///
/// **Nothing clears locally.** A fact has no journal here — the receiver's
/// log *is* the truth — so the landings are counted and the line is
/// logged, and the next tick's offer asks again with the names the other
/// side now holds.
pub async fn deliver_facts(node: &crate::fed::Node, plane: &Plane) -> Unioned {
	let mut total = Unioned::default();
	let (Some(current), Some(doc)) = (common::node::Plane::current(), node.doc()) else {
		return total;
	};
	let me = node.me().unwrap_or_default();
	let down = node.down();
	for (service, intake) in current.intakes() {
		// The same question [`deliver_held`] asks of the same config: which
		// dataset a service's facts live under.
		let dataset = common::conf::Conf::of(service).pool_dataset;
		if lane(Some(doc.as_ref()), dataset) != Lane::Fold {
			// A one-writer dataset is the mailbox's, and `deliver_held` carries
			// its entries to the writer.
			continue;
		}
		let Some(held) = intake.facts_held() else {
			// "I don't fold", by this face's own default. No request at all.
			continue;
		};
		if held.is_empty() {
			continue;
		}
		// Every member that can be dialed and is answering: the record's boxes,
		// less the phones, the silent, and us.
		let peers: Vec<(String, Vec<String>)> = doc
			.boxes
			.iter()
			.filter(|(name, entry)| {
				name.as_str() != me
					&& !entry.is_mobile()
					&& !down.contains(name.as_str())
					&& !entry.at.is_empty()
			})
			.map(|(name, entry)| (name.clone(), entry.at.clone()))
			.collect();
		for (peer, addrs) in peers {
			total.offered += held.len();
			let offer = Offer {
				dataset: dataset.to_owned(),
				held: held.clone(),
			};
			let want: Want = match post_json(plane, &addrs, &offer_path(), &offer).await {
				Ok(want) => want,
				Err(why) => {
					debug!("[union] Couldn't offer '{dataset}' facts to {peer}: {why}");
					continue;
				},
			};
			total.known += want.known.len();
			if want.want.is_empty() {
				continue;
			}
			let Some(facts) = intake.facts_cargo(&want.want) else {
				debug!("[union] {service} holds facts for '{dataset}' but handed none over.");
				continue;
			};
			if facts.is_empty() {
				continue;
			}
			let entries: Vec<Carried<serde_json::Value>> = facts
				.into_iter()
				.map(|fact| Carried {
					user: fact
						.get("author")
						.and_then(|v| v.as_str())
						.unwrap_or_default()
						.to_owned(),
					entry: fact,
				})
				.collect();
			let sent = entries.len();
			let cargo = Cargo {
				dataset: dataset.to_owned(),
				entries,
			};
			let landings: Landings = match post_json(plane, &addrs, &cargo_path(), &cargo).await
			{
				Ok(landings) => landings,
				Err(why) => {
					warn!("[union] Couldn't deliver '{dataset}' facts to {peer}: {why}");
					continue;
				},
			};
			total.sent += sent;
			let refused = landings
				.landings
				.iter()
				.filter(|l| l.outcome.is_none())
				.count();
			total.refused += refused;
			info!(
				"[union] {service} \u{2192} {peer}: {sent} fact(s) for '{dataset}' sent, \
				 {} already there, {refused} refused.",
				want.known.len()
			);
		}
	}
	total
}

// ── the half with no round trip in it ─────────────────────────────────

/// **A head is an ack.** What a verified head off the wire does to this
/// box's held writes, in two sentences the owner already signed:
///
/// - the ops its pen applied clear the entries that name them
///   ([`Journal::landed`]);
/// - the sequence it sealed at retires the awaiting-durable tail
///   ([`Journal::sealed`]), which until now nothing on a stage could
///   ever say.
///
/// Returns how many entries left the queue — the log line, and what a test
/// asserts on.
///
/// ## Only from the pen
///
/// A head is news only where the doc says its **signer** owns the dataset.
/// Every other box's head for the same dataset is an ordinary holder's
/// snapshot of somebody else's notes — chapter 2 has always let a replica
/// seal one — and its idea of what "applied" means is its own local view,
/// which is exactly the say-so that must never empty a queue. One check,
/// on the reading end, where the doc is: that is why the *writing* end
/// (`common::init::backup`) needs no ownership question at all.
///
/// ## The clock does not come into it
///
/// Nothing here compares times or sequences of its own. [`Heads::accept`]
/// has already refused anything at or below the high-water, so a stale
/// carrier can delay this news and never rewind it — and the two things it
/// says are both monotonic anyway: an op that landed stays landed, and a
/// seal that happened stays happened.
///
/// [`Heads::accept`]: pool::head::Heads::accept
pub fn heard(doc: &Doc, signed: &SignedHead) -> usize {
	if !from_the_pen(doc, signed) {
		return 0;
	}
	let Some(plane) = common::node::Plane::current() else {
		return 0;
	};
	let head = &signed.head;
	let mut cleared = 0;
	for (service, journal) in plane.stages() {
		// The dataset this stage staged *for* — the same question
		// [`deliver_held`] asks of the same config, so the journal a head
		// empties is the journal that would have been delivered to it.
		if common::conf::Conf::of(service).pool_dataset != head.dataset {
			continue;
		}
		let (landed, durable) = news(head, &journal);
		if landed > 0 || durable > 0 {
			info!(
				"[union] '{}' at {} says {landed} of {service}'s held write(s) landed \
				 and {durable} are sealed. Nobody had to ask.",
				head.dataset, head.seq
			);
		}
		cleared += landed;
	}
	cleared
}

/// **Whose key is the pen for this dataset**, out of the doc — the one
/// ownership question anything on this box asks about a head, in one place.
///
/// The key and not the name. A node's name is [`Doc::node_name`] — sixteen
/// bits of its public key — which is a fine thing to print and a poor thing
/// to authenticate with: two enrolled keys sharing two bytes is a birthday
/// party, not an attack, and the decisions on the other side of this
/// `Option` are emptying a camper's queue ([`from_the_pen`]) and telling a
/// plan what the owner holds ([`crate::canon`]).
///
/// `None` is a dataset the doc gives nobody — which by the doc's own rule is
/// writable everywhere, so there is no single box whose word could be canon
/// and no head that could be an ack.
pub(crate) fn pen_key(doc: &Doc, dataset: &str) -> Option<[u8; 32]> {
	doc
		.owner_of(dataset)
		.and_then(|owner| doc.node(owner))
		.map(|owner| owner.key)
}

/// **Did the pen sign this?** [`pen_key`] against the key on the head — and
/// nothing else. Not who delivered it, which is a pocket and says nothing.
fn from_the_pen(doc: &Doc, signed: &SignedHead) -> bool {
	pen_key(doc, &signed.head.dataset) == Some(signed.node)
}

/// What one head does to one journal: `(cleared, retired)`.
///
/// An io error either way is "nothing left the queue", which is exactly
/// what happened — the entries are still on disk, and the next head says
/// the same thing.
fn news(head: &pool::head::Head, journal: &Mutex<Journal>) -> (usize, usize) {
	let applied: Vec<Held> = head
		.applied
		.iter()
		.map(|(user, op)| Held::new(user, op))
		.collect();
	let note = |done: std::io::Result<usize>| {
		done.unwrap_or_else(|err| {
			error!(
				"[union] Couldn't clear '{}' off the stage journal: {err}",
				head.dataset
			);
			0
		})
	};
	with(journal, &head.dataset, |journal| {
		(
			note(journal.landed(&applied)),
			note(journal.sealed(head.seq)),
		)
	})
	.unwrap_or_default()
}

/// Lock, take a value, unlock. The one place a [`Journal`] guard is
/// created on this path, so "never across an `.await`" is a property of the
/// shape rather than of everybody's care.
fn with<T>(
	journal: &Mutex<Journal>,
	dataset: &str,
	f: impl FnOnce(&mut Journal) -> T,
) -> Option<T> {
	match journal.lock() {
		Ok(mut journal) => Some(f(&mut journal)),
		Err(_) => {
			error!(
				"[union] The stage journal for '{dataset}' is poisoned; its held \
				 writes are still on disk and a restart will replay them."
			);
			None
		},
	}
}

/// [`Journal::land`], with the io error swallowed into "nothing left
/// the queue" — which is exactly what happened.
fn land(journal: &Mutex<Journal>, dataset: &str, landings: &[Landing]) -> usize {
	with(journal, dataset, |journal| match journal.land(landings) {
		Ok(cleared) => cleared,
		Err(err) => {
			error!("[union] Couldn't ack '{dataset}' off the stage journal: {err}");
			0
		},
	})
	.unwrap_or(0)
}

/// One signed POST against the first of a peer's addresses that answers.
///
/// The async twin of [`crate::blob::Plane`]'s `ask`, and it keeps the
/// error instead of flattening it to a bool: `ask`'s callers are durability
/// questions where "unreachable" honestly means *no*, and this one's caller
/// has a journal to report on — "the owner refused" and "the owner was
/// asleep" are the same non-delivery and very different log lines.
async fn post_json<T: DeserializeOwned>(
	plane: &Plane,
	addrs: &[String],
	path: &str,
	body: &impl Serialize,
) -> Result<T, String> {
	let body = serde_json::to_vec(body).map_err(|err| format!("encoding it: {err}"))?;
	let mut why = vec![];
	for addr in addrs {
		let addr = addr.trim_end_matches('/');
		let auth = plane
			.key()
			.authorize("POST", path, pool::now_secs())
			.header();
		match Http::fetch(addr, "POST", path, Some(auth), body.clone()).await {
			Ok((StatusCode::OK, answer)) => {
				return serde_json::from_slice(&answer)
					.map_err(|err| format!("{addr} answered something else: {err}"));
			},
			Ok((status, answer)) => why.push(format!(
				"{addr} answered {status}: {}",
				String::from_utf8_lossy(&answer).trim()
			)),
			Err(err) => why.push(format!("{addr}: {err}")),
		}
	}
	Err(why.join("; "))
}

#[cfg(test)]
mod tests;
