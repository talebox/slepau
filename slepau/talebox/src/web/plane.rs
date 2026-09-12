//! **The runtime doc layer.** The row of [`super`]'s table that a
//! generated nginx config could never hold: a blob's placement, and the
//! **member** holder a client is sent to when this box hasn't got the bytes.
//!
//! All of it reads one value — [`Placement`], bound once per request — and
//! all of it is a pure function of that value, which is why the whole layer
//! is unit-tested with no socket and no pool. The properties every rule
//! here keeps, all load-bearing and all pinned by tests next door: **a
//! 307 only ever targets a holder that can unseal the bytes** (member-tier,
//! never blind), and **a holder with no road — no address, or down — is
//! skipped rather than fatal**, so one NAT'd box cannot hide every other
//! copy.

use std::collections::BTreeSet;

use common::federation::Doc;
use pool::seal::Address;

// The generated table's constants (`X`, `BLOB`, `HOLDS`…): a runtime rule
// still routes to the paths `config/routes.toml` names, or the two halves
// of the door would disagree about where a rewritten request lands.
use super::{Route, door::routing};

/// What the runtime doc layer reads. All-`None` is a federation of zero, in
/// which every rule it adds is skipped and the door is chapter 2's exactly.
#[derive(Clone, Copy, Default)]
pub(super) struct Placement<'a> {
	pub(super) doc: Option<&'a Doc>,
	/// This box's name in the doc — the holder a 307 never targets, because
	/// a box that hasn't got the bytes cannot fetch them for you.
	pub(super) me: Option<&'a str>,
	/// Peers silent past `vreji::fed::PEER_DOWN_SECS`. A 307 to one of them
	/// is a redirect into a hole, so the door skips it.
	pub(super) down: Option<&'a BTreeSet<String>>,
	/// Does this box have a blob's bytes? `None` is a box with no pool
	/// plane, which answers no to every address — the same shape
	/// [`pool::NoWire`] has, for the same reason: pretending would send a
	/// client to a store that hasn't got it.
	pub(super) held: Option<&'a dyn Fn(&Address) -> bool>,
	/// Is *this* box blind-tier in the doc in force — ciphertext and no
	/// family key? Then it proxies nothing. Defaults to `false`, which is
	/// what an unfederated box is: chapter 2 had no tiers and every door
	/// served.
	pub(super) blind: bool,
}

/// **The blob plane's row.** `[front].blob` + an address: the bytes if this
/// box has them, otherwise a `307` to a node that has them *and can read
/// them*.
///
/// A blob is not owned by a prefix. It is placed by weighted rendezvous
/// over the doc ([`pool::rendezvous`]), so no id in the path decides it,
/// and this runs before the table for the same reason `/web/` does: an
/// address is 64 hex characters and must never be read as an id.
///
/// The redirect set is [`Doc::serving_holders`], **never** `holders_of`.
/// Durability placement counts every holder, including blind-tier boxes
/// that store ciphertext they cannot read; serving placement counts keys. A
/// client 307'd to a blind holder gets bytes and no way to render them, so
/// the tier filter is the whole point of this function and is pinned by a
/// test.
pub(super) fn blob(
	path: &str,
	query: Option<&str>,
	placement: Placement,
) -> Option<Route> {
	let rest = path.strip_prefix(routing::BLOB)?;
	let Ok(address) = rest.parse::<Address>() else {
		// Under the prefix but not an address: nothing else lives here, so it
		// is a 404 rather than something the table below should look at.
		return Some(Route::NotFound);
	};
	if placement.held.is_some_and(|held| held(&address)) {
		return Some(Route::Blob(address));
	}
	let holder = placement
		.doc
		.and_then(|doc| holder_of(doc, &address, dataset(query), placement, path));
	Some(holder.unwrap_or(Route::NotFound))
}

/// The first member-tier holder of `address` that isn't us, isn't down, and
/// lists somewhere to dial — the one 307 target. [`Doc::first_serving_holder`]
/// is the rule; this is only its spelling as a [`Route`].
///
/// The candidates are [`Doc::serving_holders`] and never `holders_of`:
/// durability counts every holder, serving counts keys. A holder with no
/// address is no more a door than a stopped one, and it is skipped rather
/// than fatal — one NAT'd member must not hide every road behind it.
pub(super) fn holder_of(
	doc: &Doc,
	address: &Address,
	dataset: &str,
	placement: Placement,
	path: &str,
) -> Option<Route> {
	let (node, to) =
		doc.first_serving_holder(address, dataset, placement.me, placement.down)?;
	Some(Route::Holder {
		node,
		to: format!("{to}{path}"),
	})
}

/// `?dataset=<name>` — which dataset's policy decides this blob's holders.
///
/// Absent is the empty string, which [`Doc::policy_for`] reads as the
/// default policy. That is the honest answer rather than a guess: a family
/// that has set no per-dataset override has exactly one policy, and a
/// caller that knows better says so.
pub(super) fn dataset(query: Option<&str>) -> &str {
	query
		.unwrap_or_default()
		.split('&')
		.find_map(|pair| pair.strip_prefix("dataset="))
		.unwrap_or_default()
}
