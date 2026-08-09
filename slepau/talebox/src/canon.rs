//! **Canon, read off the owner's newest head.**
//!
//! `client::demote::plan` compares a held write's `base` against the version
//! canon holds *right now* and forecasts a fast-forward or a visible copy.
//! Until this module there was nothing on a box that could answer that
//! question, so both drains planned against `fed::Unread` — a
//! [`Canon`](client::demote::Canon) that said "I don't know" to everything
//! — and every run became a conflict copy
//! whether or not one was coming. This is step 4 of
//! `docs/talebox_implementation.md`'s sequencing, and it is small because
//! everything it needs was already built:
//!
//! ```text
//! doc  -> whose key is the pen for this dataset   (union::pen_key)
//! pool -> that key's newest head here             (Pool::latest_head_by)
//! pool -> head -> manifest -> chunks -> plaintext (Pool::restore_head_by)
//! plane -> the slepau whose format that is        (Intake::canon)
//! ```
//!
//! ## Only the owner's word is canon
//!
//! Chapter 2 lets **any** holder seal its own snapshot of somebody else's
//! dataset, and that head is perfectly legal — a replica's, at whatever
//! sequence its own copy reached. Legal is not authoritative: what it holds
//! is a replica's view, and planning against it would be taking a bystander's
//! word for what the pen did. So the head is selected *by the owner's key*
//! ([`Pool::latest_head_by`], never `latest_head`) and reassembled against
//! that same key ([`Pool::restore_head_by`], never `restore_head`, which
//! verifies against **this** box). It is [`crate::union::heard`]'s rule,
//! asked once and in the same shape, because two ownership checks is one of
//! them being wrong.
//!
//! ## Honest degradation, and never a guess
//!
//! There are six ways for this to come back with nothing — no doc, a dataset
//! the doc gives no owner, a dataset that names no slepau this box carries,
//! no head from that owner here, a blob of it this box doesn't hold, a
//! snapshot that won't parse — and all six land on the same answer: the
//! empty [`CanonSnapshot`], which is `Unread` under a new name. That is the
//! safe direction and it is the *old* behaviour: a copy is visible and loses
//! nothing, where a wrong fast-forward silently overwrites whatever the
//! owner wrote while we were away. Losing canon must cost a pessimistic
//! number on a screen and nothing else.
//!
//! **A missing blob is a fallback, not a fetch.** A box that holds a
//! dataset's heads but not its bytes is ordinary — heads ride the wire to
//! everybody, blobs are placed. Pulling the manifest's chunks over
//! [`crate::blob`]'s HTTP to answer a *forecast* would put a network round
//! trip (and a want list, and a budget) inside a pure planning step; the
//! carrier is about to speak to the owner anyway, and the owner decides.
//! That is D6's business, not this step's.
//!
//! ## The snapshot is old, and that is fine
//!
//! A head points at the last *seal*, so canon here lags the owner's live DB.
//! It changes the forecast and it cannot change what lands: the owner re-runs
//! the same base comparison when the write arrives (`chunk`'s
//! `write_journaled`, rules 4 and 5) and answers `conflict` where this said
//! `applied`. "Planner predicts, owner decides", verbatim — and the reverse
//! error, a forecast copy the owner fast-forwards, is exactly what every plan
//! did before this module existed.

use client::demote::CanonSnapshot;
use common::federation::Doc;
use log::{debug, warn};
use pool::{Pool, PoolError};

/// Canon for one dataset, off whatever this box happens to have.
///
/// The ambient half: the doc this process runs on and the pool it opened.
/// A box with neither is a federation of zero — every dev binary and nearly
/// every test — and it gets the same "I don't know" it always did.
pub fn of(dataset: &str) -> CanonSnapshot {
	let (Some(doc), Some(pool)) = (common::node::doc(), common::init::pool()) else {
		debug!(
			"[canon] No placement doc or no pool here, so nothing can say who holds \
			 '{dataset}' or what they hold. Plans forecast a visible copy."
		);
		return CanonSnapshot::default();
	};
	read(&doc, pool, dataset)
}

/// The same, with the doc and the pool spelled out — so what canon *is* can
/// be tested without a process-wide environment.
pub fn read(doc: &Doc, pool: &Pool, dataset: &str) -> CanonSnapshot {
	let unread = CanonSnapshot::default;

	let Some(owner) = crate::union::pen_key(doc, dataset) else {
		debug!(
			"[canon] The doc gives '{dataset}' no owner, so no box's head is canon \
			 for it. Plans forecast a visible copy."
		);
		return unread();
	};
	// Both cheap, and both before the bytes: reassembling a whole DB to then
	// find there is nobody to read it is a seal's worth of work for nothing.
	let Some(service) = crate::fed::service_of(dataset) else {
		debug!("[canon] '{dataset}' names no slepau, so canon for it is unread.");
		return unread();
	};
	let Some(intake) = common::node::Plane::current().and_then(|p| p.intake(service))
	else {
		debug!(
			"[canon] This box carries no {service}, so nothing here can read a \
			 '{dataset}' snapshot. Plans forecast a visible copy."
		);
		return unread();
	};

	let head = match pool.latest_head_by(dataset, &owner) {
		Ok(Some(head)) => head,
		Ok(None) => {
			debug!(
				"[canon] No head from the box that holds '{dataset}''s pen has reached \
				 this one yet, so canon is unread and plans forecast a visible copy."
			);
			return unread();
		},
		Err(err) => {
			warn!("[canon] Couldn't look for '{dataset}''s heads: {err}. Canon is unread.");
			return unread();
		},
	};
	let seq = head.head.seq;

	let plain = match pool.restore_head_by(&head, &owner) {
		Ok(plain) => plain,
		// The ordinary one: this box has the owner's head and not its bytes,
		// which is every box the dataset was never placed on. Not a fetch — see
		// this module's docs.
		Err(err @ PoolError::NotFound(_)) => {
			debug!(
				"[canon] '{dataset}' at seq {seq} is here as a head and not as bytes \
				 ({err}), so canon is unread. Plans forecast a visible copy."
			);
			return unread();
		},
		// Everything else is a signature that doesn't verify, a byte whose
		// address is wrong, or a format from the future — and every one of those
		// is a human's problem rather than a placement fact.
		Err(err) => {
			warn!(
				"[canon] '{dataset}' at seq {seq} is the owner's newest word here and \
				 this box can't reassemble it: {err}. Canon is unread; nothing is \
				 guessed."
			);
			return unread();
		},
	};

	let Some(canon) = intake.canon(&plain) else {
		// `Intake::canon` has already said what was wrong with the bytes.
		return unread();
	};
	debug!(
		"[canon] '{dataset}' read at seq {seq}: {} bytes of {service}, sealed by the \
		 box the doc says holds the pen.",
		plain.len()
	);
	canon
}

#[cfg(test)]
mod tests;
