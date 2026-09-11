//! The pocket exchange's journal transitions: pickup, offer, cargo, and the
//! freshness bundle — no socket in sight.
//!
//! The campsite story's client half (`crate::union`) as pure transitions
//! over answers, so the session's wiring and the tests run the same code,
//! and a fake node is a few closures over `union`'s functions. The resource
//! names below are pinned with the node half in `slepau/chunk/src/socket.rs`.

use log::{error, info, warn};

use super::{
	renew::{REFRESH_WINDOW_SECS, due},
	session::unquote,
};
use crate::{
	envelope::MintRequest,
	journal::{Entry, Journal, now_secs},
	pocket::{BLOB_CARRY_MAX, Bundle, Pocket, head_applied, head_dataset, head_seq},
	union::{Cargo, Held, Landings, Want},
};

/// The campsite exchange's resources, on the journal's own socket (chunk's).
pub(super) const UNION_PICKUP: &str = "union/pickup";
pub(super) const UNION_OFFER: &str = "union/offer";
pub(super) const UNION_CARGO: &str = "union/cargo";
pub(super) const UNION_REGISTERS: &str = "union/registers";
pub(super) const UNION_BLOBS: &str = "union/blobs";

/// **Pickup, answered.** Every entry the node held for us lands in the
/// journal through [`Journal::accept`] — the author's proof verbatim, or
/// unsigned when the proof doesn't cover what it rode with (`Log::store`'s
/// rule; this is just its caller). An `Err` is ordinary — a box with
/// nothing to hand us — and the deliver leg still runs: what we carry was
/// never that answer's business.
pub(super) fn picked_up(
	failed: bool,
	value: &str,
	journal: &mut Journal,
	dataset: &mut String,
) {
	if failed {
		info!("[union] Pickup: {}", unquote(value));
		return;
	}
	let cargo: Cargo<Entry> = match serde_json::from_str(value) {
		Ok(v) => v,
		Err(err) => {
			warn!("[union] Couldn't read the pickup's cargo: {err}");
			return;
		},
	};
	// The node's name for the dataset, not ours — we sent "" because we
	// didn't know it, and the answer is authoritative.
	*dataset = cargo.dataset.clone();
	let mut took = 0;
	for carried in &cargo.entries {
		match journal.accept(&carried.user, &carried.entry) {
			Ok(()) => took += 1,
			Err(err) => warn!(
				"[union] Couldn't hold {}'s write {}: {err}",
				carried.user, carried.entry.op
			),
		}
	}
	if took > 0 {
		info!("[union] Picked up {took} write(s) from '{dataset}'.");
	}
}

/// **Offer, answered.** The `known` half lands first — an op the owner
/// already applied clears with nothing but its id crossing — then the
/// cargo for what it lacks, whole runs in the journal's own order. `None`
/// ends the exchange without a cargo leg: an `Err` (the fenced sentence,
/// say) leaves the journal untouched, and the owner said why in its own
/// words.
pub(super) fn offered(
	failed: bool,
	value: &str,
	journal: &mut Journal,
	dataset: &str,
) -> Option<Cargo<Entry>> {
	if failed {
		info!(
			"[union] The node wouldn't take the offer: {}",
			unquote(value)
		);
		return None;
	}
	let want: Want = match serde_json::from_str(value) {
		Ok(v) => v,
		Err(err) => {
			warn!("[union] Couldn't read the node's want: {err}");
			return None;
		},
	};
	match journal.landed(&want.known) {
		Ok(0) => {},
		Ok(gone) => info!("[union] {gone} write(s) the owner already had cleared for free."),
		Err(err) => error!("[union] Couldn't clear what the owner already had: {err}"),
	}
	let entries = journal.cargo(&want.want);
	if entries.is_empty() {
		return None;
	}
	Some(Cargo {
		dataset: dataset.to_owned(),
		entries,
	})
}

/// **Cargo, answered.** Every landing with an outcome clears its entry; a
/// refusal (`outcome: None`) clears nothing — a wedged entry stays visible
/// in `carried_count`, never silently dropped. An `Err` here leaves the
/// journal exactly as it was: the entries are still held, the next connect
/// offers them again, and the owner's dedupe answers `known` for any that
/// did land.
pub(super) fn delivered(failed: bool, value: &str, journal: &mut Journal) {
	if failed {
		warn!("[union] The cargo was refused: {}", unquote(value));
		return;
	}
	let landings: Landings = match serde_json::from_str(value) {
		Ok(v) => v,
		Err(err) => {
			warn!("[union] Couldn't read the landings: {err}");
			return;
		},
	};
	match journal.land(&landings.landings) {
		Ok(0) => {},
		Ok(cleared) => info!("[union] Delivered; {cleared} write(s) left the journal."),
		Err(err) => error!("[union] Couldn't land the answers: {err}"),
	}
}

/// **What this pocket says on this connection** — its whole handout, plus
/// a mint-request when this device's own session is close to its cliff
/// (D7). Asked once per connect, after the entries have gone home.
pub(super) fn registers_handout(
	pocket: &mut Pocket,
	journal: &Journal,
	token: Option<&str>,
	host: &str,
) -> Bundle {
	let now = now_secs();
	pocket.sweep(now);
	// The refresh request, minted *before* the cliff: it needs a working
	// socket to ride out on, so a token allowed to expire first has missed
	// its window. Signed by this device, addressed back to this device.
	if let (Some(me), Some(key), Some(token)) = (journal.me(), journal.device_key(), token)
	{
		if due(token, now) && !host.is_empty() && !pocket.asking(key.public(), now) {
			let request = MintRequest::new(me, host, key, now, REFRESH_WINDOW_SECS);
			info!(
				"This session is near its cliff; asking for a fresh one ({}). The \
				 request rides any pocket that gets near auth's pen.",
				request.id
			);
			pocket.ask(request).ok();
		}
	}
	pocket.handout(now)
}

/// What [`registered`] found in the node's answer.
#[derive(Default)]
pub(super) struct Registered {
	/// A fresh session, unsealed from an envelope addressed to this device.
	pub(super) token: Option<String>,
	/// The carried payload bytes the node's want list asked for — the blobs
	/// leg's body, when there is one.
	pub(super) blobs: Option<Bundle>,
}

/// **The node's bundle, absorbed.** Registers and the small stuff into the
/// pocket; the heads that name this journal's dataset also clear it — the
/// owner's applied-set and seal, arriving on this authenticated socket the
/// same way a plain ack does; envelopes addressed to this device open, and
/// the receipt rides from here on.
pub(super) fn registered(
	failed: bool,
	value: &str,
	journal: &mut Journal,
	pocket: Option<&mut Pocket>,
	dataset: &str,
) -> Registered {
	let mut news = Registered::default();
	let Some(pocket) = pocket else {
		return news;
	};
	if failed {
		info!("[union] Registers: {}", unquote(value));
		return news;
	}
	let bundle: Bundle = match serde_json::from_str(value) {
		Ok(v) => v,
		Err(err) => {
			warn!("[union] Couldn't read the node's bundle: {err}");
			return news;
		},
	};
	let now = now_secs();
	if let Err(err) = pocket.absorb(&bundle, now) {
		error!("[union] Couldn't pocket the node's bundle: {err}");
	}
	// A head for *our* dataset is an ack: what its pen applied clears the
	// queue, and its seal retires the tail — same trust as the socket's own
	// acks, because this socket authenticated the node that handed it over.
	for head in &bundle.heads {
		if head_dataset(head) != Some(dataset) {
			continue;
		}
		let applied: Vec<Held> = head_applied(head)
			.into_iter()
			.map(|(user, op)| Held::new(user, op))
			.collect();
		match journal.landed(&applied) {
			Ok(0) => {},
			Ok(gone) => {
				info!("[union] A carried head cleared {gone} write(s). Nobody had to ask.")
			},
			Err(err) => error!("[union] Couldn't clear against a carried head: {err}"),
		}
		if let Some(seq) = head_seq(head) {
			journal.sealed(seq).ok();
		}
	}
	// Envelopes addressed to this device open here and nowhere else.
	if let Some(key) = journal.device_key().cloned() {
		for (id, kind, plain) in pocket.open_mine(&key, now) {
			match (kind.as_str(), String::from_utf8(plain)) {
				("token", Ok(fresh)) => {
					info!("A fresh session arrived by pocket ({id}). Nobody did anything.");
					news.token = Some(fresh);
				},
				(kind, _) => warn!("An envelope of a kind this build doesn't know: {kind}"),
			}
		}
	}
	// The payload leg, want-driven: only what this node said it lacks, of
	// what this pocket carries, bounded.
	let blobs = pocket.blobs_for(&bundle.wants, BLOB_CARRY_MAX);
	if !blobs.is_empty() {
		news.blobs = Some(Bundle {
			blobs,
			..Default::default()
		});
	}
	news
}

/// **The blobs leg, answered.** `taken` names what the node now holds, and
/// the pocket stops carrying it.
pub(super) fn blobs_taken(failed: bool, value: &str, pocket: Option<&mut Pocket>) {
	let Some(pocket) = pocket else {
		return;
	};
	if failed {
		warn!("[union] The blobs leg was refused: {}", unquote(value));
		return;
	}
	let bundle: Bundle = match serde_json::from_str(value) {
		Ok(v) => v,
		Err(err) => {
			warn!("[union] Couldn't read the blobs answer: {err}");
			return;
		},
	};
	if let Err(err) = pocket.absorb(&bundle, now_secs()) {
		error!("[union] Couldn't clear delivered blobs: {err}");
	}
}
