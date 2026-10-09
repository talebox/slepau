//! **A device's echo lands once** (`docs/tavla.md` §9, P8's server half).
//!
//! A message door takes a `client_id` — the id the device minted for the
//! message it is trying to send. A reply that never arrived (a tunnel, a
//! sleeping phone, a dropped socket) makes the device send the same message
//! again; the box has to answer the retry without appending it a second time.
//!
//! **The recent ids live here, in this box's memory, and nowhere else.** They
//! are the *device's* bookkeeping, not a fact about the conversation: nothing
//! another box needs, nothing a file should carry, and nothing a replica would
//! fold. So they are a small ring, capped at [`RECENT`] ids, oldest out — "a
//! retry after a lost reply", which is a minute's worth of asking, not a
//! record.
//!
//! The residue, named: a box that restarts between the save and the retry
//! forgets the id, and the retry appends the message a second time. The log is
//! the truth and the retry is a person's words — a duplicate is a worse-shaped
//! lie than a lost one, but it is a shape the room can see and delete.

use std::{
	collections::{HashSet, VecDeque},
	sync::{Arc, Mutex},
};

use common::utils::MutexRecover;

/// How many client ids one box remembers. A household's retries within a
/// conversation, and across conversations, for as long as a device is trying;
/// the oldest fall out, so the ring cannot grow with the log.
pub const RECENT: usize = 4096;

/// The longest a client id may be before the box stops remembering it. A
/// device mints something short (a proquint, a uuid, a counter); anything
/// longer is not an id this door is asked to dedupe.
const ID_MAX: usize = 64;

#[derive(Default)]
struct Recent {
	order: VecDeque<(String, String)>,
	ids: HashSet<(String, String)>,
}

/// The ids that have already landed, per conversation — one per box.
#[derive(Default)]
pub struct Once {
	recent: Mutex<Recent>,
}

impl Once {
	pub fn new() -> Arc<Self> { Arc::new(Self::default()) }

	/// Has this id already landed in this conversation? A device retrying a
	/// message whose reply it never saw asks this and saves nothing.
	pub fn seen(&self, conversation: &str, client_id: &str) -> bool {
		self
			.recent
			.mlock()
			.ids
			.contains(&(conversation.to_string(), client_id.to_string()))
	}

	/// Remember it — called **after** the message is saved, never before, so a
	/// save that failed leaves the id free for the retry that follows.
	///
	/// A device that sends the same id twice at the same instant can land two
	/// copies: the check and the record are two calls, and a save (its fold and
	/// its file) sits between them. The retry this exists for — after a *lost
	/// reply* — is never that shape.
	pub fn remember(&self, conversation: &str, client_id: &str) {
		if !usable(client_id) {
			return;
		}
		let mut recent = self.recent.mlock();
		let key = (conversation.to_string(), client_id.to_string());
		if !recent.ids.insert(key.clone()) {
			return;
		}
		recent.order.push_back(key);
		while recent.order.len() > RECENT {
			if let Some(old) = recent.order.pop_front() {
				recent.ids.remove(&old);
			}
		}
	}
}

/// Is this an id worth remembering? Empty and oversized ids are accepted by
/// the doors (they are nobody's message id) — they just buy no dedupe.
pub fn usable(client_id: &str) -> bool {
	!client_id.is_empty() && client_id.len() <= ID_MAX
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_retry_of_a_landed_id_is_the_second_time() {
		let once = Once::new();
		assert!(!once.seen("babab_dabab", "d1"));
		once.remember("babab_dabab", "d1");
		assert!(once.seen("babab_dabab", "d1"), "the retry is a no-op");

		// Another conversation is another message: the same device id lands
		// there. (A device mints per message, and a room and a dm can collide.)
		assert!(!once.seen("dabab_babab", "d1"));
		once.remember("dabab_babab", "d1");
		assert!(once.seen("dabab_babab", "d1"));

		// Remembering the same pair twice is not two entries.
		once.remember("babab_dabab", "d1");
		assert_eq!(once.recent.mlock().order.len(), 2);
	}

	#[test]
	fn the_oldest_ids_fall_out_and_the_ring_never_grows() {
		let once = Once::new();
		for i in 0..RECENT + 10 {
			once.remember("babab_dabab", &format!("id-{i}"));
		}
		assert_eq!(once.recent.mlock().order.len(), RECENT);
		assert!(!once.seen("babab_dabab", "id-0"), "the oldest is forgotten");
		assert!(once.seen("babab_dabab", "id-4099"), "the newest is held");
	}

	#[test]
	fn an_unusable_id_buys_no_dedupe() {
		for bad in ["", &"x".repeat(ID_MAX + 1)] {
			assert!(!usable(bad));
			let once = Once::new();
			once.remember("babab_dabab", bad);
			assert!(!once.seen("babab_dabab", bad));
			assert!(once.recent.mlock().order.is_empty());
		}
		assert!(usable(&"x".repeat(ID_MAX)));
	}
}
