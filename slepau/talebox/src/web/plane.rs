//! **The runtime doc layer.** The four rows of [`super`]'s table that a
//! generated nginx config could never hold: a blob's placement, a foreign
//! id's owner, `/x/{id}`, and a blind holder's refusal.
//!
//! All of it reads one value — [`Placement`], bound once per request — and
//! all of it is a pure function of that value, which is why the whole layer
//! is unit-tested with no socket and no pool. Three properties every rule
//! here keeps, all load-bearing and all pinned by tests next door:
//! **an unknown prefix is local, never a refusal**, **an owner the record
//! cannot dial falls back to local**, and **an owner that is down falls
//! back to local**.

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
	/// This box's name in the doc — one quint, and the prefix of every id it
	/// mints. Without it there is no such thing as a *foreign* id.
	pub(super) me: Option<&'a str>,
	/// Peers silent past `vreji::fed::PEER_DOWN_SECS`. A 307 to one of them
	/// is a redirect into a hole, so the door serves what it holds instead.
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

/// What one path segment turned out to be.
///
/// [`Owned::Unknown`] and [`Owned::Here`] are deliberately different
/// answers even though both keep the request local: `Unknown` means "not an
/// id, keep reading the path", `Here` means "this is the resource being
/// asked for and it is ours". Collapsing them would let a *reference*
/// deeper in the path hijack the route — `/chunk/chunks/<ours>/kurji/
/// <theirs>` is a chunk of ours that embeds a photo of theirs, and it must
/// not become a chunk read sent to the wrong household.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Owned<'a> {
	Unknown,
	Here,
	Elsewhere { node: &'a str, addr: &'a str },
}

impl Placement<'_> {
	/// Whose is this id, and can they answer for it right now?
	///
	/// Five different situations all come out as [`Owned::Here`], on purpose:
	/// our own prefix, an owner the doc gives no address for, a **blind**
	/// owner (ciphertext and no key — a 307 to it strands the caller), an
	/// owner that stopped beaconing, and — through [`Owned::Unknown`] at the
	/// call site — a prefix no doc knows. **An unknown prefix is never a
	/// refusal**: chapter 2's ids have no node prefix at all and still have
	/// to open.
	///
	/// **A box is a door iff the record can dial it**: an address to point at
	/// and a tier that answers plaintext. [`Doc::check`] demands at least one
	/// such box in every record, using the same predicate.
	fn owner_of<'a>(&'a self, id: &'a str) -> Owned<'a> {
		let Some(doc) = self.doc else {
			return Owned::Unknown;
		};
		// `<quint>-<rest>`: a segment with no dash is not an id, and the quint
		// half is the node name by construction (`Doc::node_name`).
		let Some((prefix, rest)) = id.split_once('-') else {
			return Owned::Unknown;
		};
		if rest.is_empty() {
			return Owned::Unknown;
		}
		// The first quint is a box's name, and only a box the record carries
		// can answer for an id. A name no record knows is not a refusal:
		// chapter 2's ids have no node prefix at all and still have to open.
		if doc.node(prefix).is_none() {
			return Owned::Unknown;
		}
		let owner = prefix;
		if Some(owner) == self.me {
			return Owned::Here;
		}
		if self.down.is_some_and(|down| down.contains(owner)) {
			return Owned::Here;
		}
		let door = doc
			.node(owner)
			.filter(|entry| entry.serves() && !entry.at.is_empty())
			.and_then(|entry| entry.at.first());
		match door {
			Some(addr) => Owned::Elsewhere {
				node: owner,
				addr: addr.trim_end_matches('/'),
			},
			None => Owned::Here,
		}
	}
}

/// **The blob plane's row.** `[front].blob` + an address: the bytes if this
/// box has them, otherwise a `307` to a node that has them *and can read
/// them*.
///
/// A blob is not owned by a prefix. It is placed by weighted rendezvous
/// over the doc ([`pool::rendezvous`]), so the one routing rule — first id
/// in the path wins — has nothing to say about it, and this runs before it
/// for the same reason `/web/` does: an address is 64 hex characters and
/// must never be read as an id.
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
/// lists somewhere to dial — the one 307 target.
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
	for (node, entry) in doc.serving_holders(address, dataset) {
		// Ourselves: we already know we haven't got it, and a 307 to this very
		// box is a loop the browser follows twenty times before giving up.
		if Some(node) == placement.me {
			continue;
		}
		// The same fallback the rest of the door keeps: a redirect into a hole
		// is worse than an honest 404, and a box that stopped beaconing is a
		// hole until it says otherwise.
		if placement.down.is_some_and(|down| down.contains(node)) {
			continue;
		}
		let Some(addr) = entry.at.first() else {
			continue;
		};
		return Some(Route::Holder {
			node: node.to_owned(),
			to: format!("{}{path}", addr.trim_end_matches('/')),
		});
	}
	None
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

/// **The one routing rule.** The first path segment that is an id the doc
/// says another node owns sends the whole request there, path and query
/// intact.
///
/// The *first* rather than the last: `/chunk/chunks/tuvok-babab/kurji/
/// kilim-dabab` is a chunk of tuvok's that happens to reference a photo of
/// kilim's, and the resource being asked for is the chunk. Taking the last
/// would send a chunk read to the wrong household — which is why the scan
/// stops at the first id the doc *resolves*, ours included, and not at the
/// first one that happens to be foreign.
pub(super) fn foreign(path: &str, placement: Placement) -> Option<Route> {
	for segment in path.split('/') {
		match placement.owner_of(segment) {
			Owned::Unknown => continue,
			Owned::Here => return None,
			Owned::Elsewhere { node, addr } => {
				return Some(Route::Owner {
					node: node.to_owned(),
					to: format!("{addr}{path}"),
				});
			},
		}
	}
	None
}
