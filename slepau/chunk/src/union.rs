//! **The union verb on the client socket** — the node's end of the campsite
//! mesh, where the carrier is a phone with a token rather than a doc-enrolled
//! node.
//!
//! `client::union` is the verb; `talebox::union` is its node-to-node hop over
//! authenticated HTTP. This module is the same verb on chunk's existing
//! socket dispatch — the entry exchange, answered for this box's own
//! dataset, and the freshness exchange beside it (D5–D7):
//!
//! ```text
//! union/pickup     Offer  -> Cargo     "hand my pocket what it may carry"
//! union/offer      Offer  -> Want      "here is what I hold; what do you lack?"
//! union/cargo      Cargo  -> Landings  "here they are"
//! union/registers  Bundle -> Bundle    registers, requests, envelopes, wants
//! union/blobs      Bundle -> Bundle    carried payload bytes, delivered
//! ```
//!
//! The `dataset` a client names in its [`Offer`] is ignored: the socket it
//! arrived on already says which slepau is answering, and the reply echoes
//! this box's own name for it, so a client with no name yet learns it.
//!
//! ## The rule that is new here
//!
//! On the node-to-node edge a claimed user is vouched for by the enrolled
//! node that handed the entry over. On this edge nothing vouches: the
//! carrier is a phone, and `auth::device::attribute` deliberately answers
//! `Ok(None)` for a device this box has never met — right on the token path,
//! where the socket says who is writing, and a hole here, where an unsigned
//! entry claiming `user: "anna"` would otherwise land as Anna's write.
//!
//! So [`vouch`] runs before anything is taken: an entry carried for
//! *somebody else* must prove itself — a signature that verifies, by a
//! device auth's registry says is the claimed user's. Unsigned, unverifying,
//! unknown, or somebody else's device is a refusal with `outcome: None`,
//! which clears nothing on the carrier: the write stays in John's pocket and
//! reaches Anna's box some other way, rather than being lost or forged. A
//! device this box has never met is a refusal *here* even though it is a
//! shrug on the token path — the doc bounded the shrug to "the one edge that
//! exists", and this edge is the second one.
//!
//! Entries carried for the token user themselves are unchanged: the token
//! already says who they are, and they go down exactly the road a journaled
//! socket write takes — [`Relay::take`](crate::relay::Relay), the same five
//! rules, the same op-id dedupe, the same `auth::device::attribute`.
//!
//! ## The pen question, asked by name
//!
//! `Fence::verdict_socket` classifies a *message*: a `value` is a write. All
//! three union resources carry one — the offer rides in it — so classified
//! that way a stage would fence a pocket off the very entries it exists to
//! hand over, and might stage a cargo it must refuse. The socket handler
//! therefore lets these three past the message-level verdict and they ask
//! the fence themselves: pickup and offer are reads and are served by every
//! posture, exactly as `views/*` is; cargo is a write and asks the
//! **two-valued** [`Fence::check`], never the stage's third answer. A box
//! that does not hold the pen refuses the whole batch with
//! [`Fenced`](common::fenced::Fenced)'s own sentence, addresses included —
//! taking the entries anyway would make this box a second carrier, and a
//! relay chain is how one refusal becomes three copies of somebody's note.
//!
//! ## Read rights are the socket's own
//!
//! `union/pickup` is answered out of the stage journal alone — a box with
//! none answers an empty cargo, which is every box that isn't a Pi in a
//! glovebox. What it hands over is filtered by
//! [`Journal::held_for`](client::journal::Journal::held_for) and
//! [`Journal::cargo_for`](client::journal::Journal::cargo_for) with
//! [`relay::readable`] as the predicate: the same `DB::get_chunk` a
//! `views/*` request goes through, because a second opinion about who may
//! read a note is the privacy leak the ledger warns about
//! (`docs/talebox_implementation.md`, "What this spends": *carried plaintext
//! follows read rights*).

use std::collections::HashSet;

use client::{
	journal::Entry,
	union::{Cargo, Carried, Held, Landing, Landings, Offer, UNION_MAX, wanted},
};
use common::{
	error::Error,
	fenced::Fence,
	node::Intake,
	socket::{SocketCtx, SocketMessage},
	utils::LockedAtomic,
};
use log::{info, warn};
use serde::de::DeserializeOwned;
use serde_json::json;

use crate::{
	db::{self, DB},
	relay::{self, Relay},
	socket::Staging,
};

/// The union half of chunk's socket dispatch: `union/<verb>`, already split
/// off the resource. Everything else about the reply — the id echo, the
/// `type: Ok` — is the socket loop's, exactly as for `views/*`.
pub(crate) fn dispatch(
	piece: Option<&str>,
	m: &SocketMessage,
	ctx: &SocketCtx,
	db: &LockedAtomic<DB>,
	user: &str,
	staging: &Staging,
	fence: &Fence,
) -> Result<Option<SocketMessage>, String> {
	match piece {
		Some("pickup") => pickup(m, db, user, staging, fence),
		Some("offer") => offer(m, db),
		Some("cargo") => cargo(m, ctx, db, user, fence),
		Some("registers") => registers(m, user),
		Some("blobs") => blobs(m, user),
		_ => Err(format!("Resource '{}' not recognized", m.resource)),
	}
}

/// A union message's payload. Every one of the three carries it in `value` —
/// which is also what misleads the fence's message-level verdict, see the
/// module docs.
fn body<T: DeserializeOwned>(m: &SocketMessage) -> Result<T, String> {
	let Some(value) = m.value.as_deref() else {
		return Err(format!("'{}' wants a body", m.resource));
	};
	serde_json::from_str(value)
		.map_err(|err| format!("'{}' came with a body that isn't one: {err}", m.resource))
}

/// `union/pickup` — the stage hands a pocket what it may carry, and no more.
fn pickup(
	m: &SocketMessage,
	db: &LockedAtomic<DB>,
	user: &str,
	staging: &Staging,
	fence: &Fence,
) -> Result<Option<SocketMessage>, String> {
	let offer: Offer = body(m)?;
	// The name the socket already answered for. `offer.dataset` is the
	// client's guess — listened to nowhere, corrected here.
	let dataset = fence.dataset.clone();
	let reply = |entries: Vec<Carried<Entry>>| {
		Ok(Some(
			(&json!(Cargo::<Entry> {
				dataset: dataset.clone(),
				entries,
			}))
				.into(),
		))
	};
	// Every box that is not a Pi in a glovebox takes this exit: an empty
	// cargo, not an error — there is nothing here to pick up *from*.
	let Some(journal) = staging else {
		return reply(Vec::new());
	};
	let Ok(journal) = journal.lock() else {
		return reply(Vec::new());
	};
	// The one read-rights answer this box gives, asked per resource — see
	// `relay::readable` for why it is that function and no other.
	let may_read = |resource: &str| relay::readable(db, user, resource);
	// What the pocket says it already holds comes off first: a pocket back
	// for a second helping must not be re-handed the first — that is how one
	// note becomes two.
	let has: HashSet<&Held> = offer.held.iter().collect();
	let want = journal
		.held_for(user, &may_read)
		.into_iter()
		.filter(|held| !has.contains(held))
		.take(UNION_MAX)
		.collect::<Vec<_>>();
	// `cargo_for` re-asks the rule rather than trusting the list it handed
	// out: an asker that names an op it was never offered gets nothing back.
	let entries = journal.cargo_for(user, &want, &may_read);
	if !entries.is_empty() {
		info!(
			"[union] Handed {user} {} write(s) for '{dataset}'.",
			entries.len()
		);
	}
	reply(entries)
}

/// `union/offer` — what does this pen lack, out of the one ring.
fn offer(
	m: &SocketMessage,
	db: &LockedAtomic<DB>,
) -> Result<Option<SocketMessage>, String> {
	let offer: Offer = body(m)?;
	// The same dedupe ring `write_journaled` consults, asked directly.
	// `Relay::seen` — the closure `talebox::union::offer_endpoint` passes — is
	// this very line, and the DB is already in dispatch's hand; reaching this
	// box's own registered `Intake` back through the node plane would be a
	// detour to the same answer, through a registry no test installs.
	let want = wanted(&offer, |held| {
		db::read(db).op_seen(&held.user, &held.op).is_some()
	});
	Ok(Some((&json!(want)).into()))
}

/// `union/cargo` — the entries, and what this pen did with each.
fn cargo(
	m: &SocketMessage,
	ctx: &SocketCtx,
	db: &LockedAtomic<DB>,
	user: &str,
	fence: &Fence,
) -> Result<Option<SocketMessage>, String> {
	// The pen question, asked of the two-valued fence and never the stage's
	// verdict: a cargo taken at a box that lost the pen is a write this box
	// cannot replay as anything but a second carrier, so a stage refuses it
	// exactly like any other ex-owner — `Fenced`'s own sentence, with the
	// owner's addresses in it.
	if let Err(fenced) = fence.check(true) {
		info!(
			"[union] Refused {user}'s cargo for '{}': {fenced}",
			fence.dataset
		);
		return Err(fenced.into());
	}
	let cargo: Cargo<Entry> = body(m)?;
	// The same ceiling the node-to-node door has: a carrier holding more
	// delivers the rest on the next round anyway.
	if cargo.entries.len() > UNION_MAX {
		warn!(
			"[union] {user} sent {} entries, over the {UNION_MAX} ceiling.",
			cargo.entries.len()
		);
		return Err(format!(
			"{UNION_MAX} entries is the ceiling on one union; send the rest on the \
			 next round."
		));
	}
	// Every entry takes the road a relayed entry takes — the same five
	// rules, the same op-id dedupe, the same `auth::device::attribute` —
	// with `vouch` in front of it, because the carrier here is a phone and
	// not an enrolled node. `from` is the token user: they are who carried
	// it, and the log line should say so.
	let relay = Relay::new(db.clone(), ctx.tx_resource.clone());
	let landings = cargo
		.entries
		.iter()
		.map(|carried| {
			let took = vouch(user, carried)
				.and_then(|()| relay.take(user, &carried.user, &carried.entry));
			if let Err(why) = &took {
				// The one a human has to see: this box is about to tell a
				// carrier to keep holding somebody's write.
				warn!(
					"[union] Refused {}'s write {} from {user}: {why}",
					carried.user, carried.entry.op
				);
			}
			// Whose write it was and which op is the carrier's bookkeeping,
			// restated here and nowhere else — see `client::union::Landing`.
			Landing::of(&Held::new(&carried.user, &carried.entry.op), took)
		})
		.collect::<Vec<_>>();
	let refused = landings.iter().filter(|l| l.outcome.is_none()).count();
	info!(
		"[union] Took {} of {user}'s {} carried write(s){}.",
		landings.len() - refused,
		landings.len(),
		if refused > 0 {
			format!(", refused {refused}")
		} else {
			String::new()
		}
	);
	Ok(Some((&json!(Landings { landings })).into()))
}

/// `union/registers` — the pocket's freshness exchange (D5–D7), on the
/// socket the phone already holds.
///
/// **No fence question, on purpose.** Registers move facts, never
/// authority: every carried doc and head goes through the same signed,
/// high-watered `accept` the wire uses (`common::gossip`), a carried
/// watermark is verified against auth's pen, and requests and envelopes
/// prove or seal themselves. A *fenced* box wants this exchange most of
/// all — fresh registers are how it learns the doc that un-fences it —
/// and refusing it would keep a stale box stale.
///
/// And nothing here consults read rights, because nothing here is
/// per-resource plaintext: heads and the doc are family-public facts,
/// envelopes are ciphertext, and payload bytes are sealed and
/// content-addressed. The offering rule that guards *entries*
/// (`Journal::held_for`) guards a class this exchange never carries.
///
/// **But never for the lobby.** A guest-door browser holds no pocket, and
/// registers name the family's members, datasets and addresses — facts a
/// member may carry and a stranger may not read.
fn registers(m: &SocketMessage, user: &str) -> Result<Option<SocketMessage>, String> {
	if user == "public" {
		return Err("A pocket needs an account".into());
	}
	let bundle: client::pocket::Bundle = body(m)?;
	let answer = common::gossip::exchange(&format!("{user}'s pocket"), &bundle);
	Ok(Some((&json!(answer)).into()))
}

/// `union/blobs` — carried payload bytes, delivered (D6). Content
/// addresses are the whole verification: bytes that hash elsewhere are
/// dropped, and `taken` names what this box now holds so the pocket can
/// stop carrying it.
fn blobs(m: &SocketMessage, user: &str) -> Result<Option<SocketMessage>, String> {
	if user == "public" {
		return Err("A pocket needs an account".into());
	}
	let bundle: client::pocket::Bundle = body(m)?;
	let taken = common::gossip::take_blobs(&bundle.blobs);
	if !taken.is_empty() {
		info!("[union] {user}'s pocket delivered {} blob(s).", taken.len());
	}
	Ok(Some(
		(&json!(client::pocket::Bundle {
			taken,
			..Default::default()
		}))
			.into(),
	))
}

/// **May this carrier speak for this entry's claimed author?** — the check
/// that makes a client edge different from a node edge, run before `take`.
/// The why is in the module docs; the shape is: the carrier's own writes
/// need nothing (the token already says who they are), everybody else's need
/// a proof this box can name.
fn vouch(carrier: &str, carried: &Carried<Entry>) -> Result<(), Error> {
	if carried.user == carrier {
		return Ok(());
	}
	let claimed = &carried.user;
	// `signed_by` has no third answer: unsigned and unverifying are the same
	// `None`, deliberately — a signature that doesn't cover what it rode with
	// is not a lesser kind of proof.
	let Some(device) = carried.entry.signed_by() else {
		return Err(Error::refused(format!(
			"it claims to be {claimed}'s and nothing proves it. Somebody else's \
			 pocket can't vouch for {claimed}; their own device has to. Nothing \
			 was changed."
		)));
	};
	let id = client::secret::device_id(device).unwrap_or_else(|| "?".into());
	match auth::device::user_of(device) {
		Some(owner) if owner == *claimed => Ok(()),
		Some(owner) => Err(Error::refused(format!(
			"it claims to be {claimed}'s, but its proof is {owner}'s device ({id}). \
			 Nothing was changed."
		))),
		// A shrug on the token path — the socket vouches for the author there —
		// and a refusal here, where nothing does. The entry is not lost: it
		// stays with the carrier until a box that knows the device is asked.
		// `Refused`, not `NotFound`: a device this box has never met is a fact
		// about today, and the next box asked may know it.
		None => Err(Error::refused(format!(
			"it claims to be {claimed}'s, signed by a device this box has never \
			 met ({id}), and a pocket can't vouch for {claimed}. Nothing was \
			 changed."
		))),
	}
}
