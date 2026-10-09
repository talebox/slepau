//! **What a box says about where it is, cached.** A [`SignedReach`] card is
//! a box's own word — signed by the box itself under `talebox-reach-v1`,
//! answered unchanged under [`SignedReach::verify`] beside the record's key
//! — and the client keeps the newest one per full 32-byte key. It is
//! consulted only when the record's seeds for that box have all failed:
//! cards are *addresses to dial, never URLs to fetch*, and the record in
//! force still decides who is in the family (`docs/family.md`, "Finding a
//! family").
//!
//! This module is the **cache and its rules**, not the dial plan:
//!
//! - anything read off disk or offered over the wire is verified and bounds-
//!   checked before it is held (`ReachCard::verify` does both);
//! - a card is held only for a key the record names, and one for a stranger
//!   is refused by name;
//! - the newer `secs` wins; an equal or older card is ignored, never merged;
//! - the client never signs one.
//!
//! [`roads`] is the pure half the dialer reads: the record's `at` entries in
//! order, then — only once every one of them has already failed this cycle —
//! the cached card's addresses, then its relay. A record entry with no `at`
//! at all has every seed spent by definition, so a card is its only road —
//! the NAT'd household W7's relay fills. So does a seed nobody can parse as
//! a target: nothing will ever try it, so it cannot hold the card back. F3's
//! live loop is what actually dials.

use std::{collections::BTreeMap, fs, path::PathBuf};

use log::debug;

use super::{
	Target,
	store::{self, StoreError},
};
use crate::{reach::SignedReach, record::Record};

/// The cards this client holds, one per full box key. Cards for keys the
/// record no longer names stay until the file is rewritten, but nothing
/// dials them: [`roads`] and [`ReachCache::accept`] both consult the record.
pub struct ReachCache {
	path: PathBuf,
	cards: BTreeMap<[u8; 32], SignedReach>,
}

impl ReachCache {
	/// Reads the cache, dropping anything that doesn't verify, isn't within
	/// bounds, or names a key the record doesn't — a torn or hostile file
	/// costs cards, never trust. A missing file is an empty cache.
	pub fn open(path: impl Into<PathBuf>, record: &Record) -> Self {
		let path = path.into();
		let mut cards = BTreeMap::new();
		let held: BTreeMap<String, SignedReach> = fs::read_to_string(&path)
			.ok()
			.and_then(|text| serde_json::from_str(&text).ok())
			.unwrap_or_default();
		for (hex_key, card) in held {
			let Some(key) = key_from_hex(&hex_key) else {
				debug!("Dropping a reach card filed under '{hex_key}': not a 32-byte key.");
				continue;
			};
			if let Err(err) = card.verify(&key) {
				debug!("Dropping a reach card for {hex_key}: {err}");
				continue;
			}
			if !names(record, &key) {
				debug!("Dropping a reach card for {hex_key}: the record doesn't name it.");
				continue;
			}
			cards.insert(key, card);
		}
		Self { path, cards }
	}

	/// The card held for a box key, if any. Dialing reads [`roads`], which
	/// gates on the record; this is the raw cache.
	pub fn get(&self, key: &[u8; 32]) -> Option<&SignedReach> { self.cards.get(key) }

	/// Offers a card — from a beacon, the directory, anywhere. Verifies it,
	/// refuses one for a key the record doesn't name, keeps it only if its
	/// `secs` is newer than what is held, and persists the win. `Ok(true)`
	/// means the cache moved.
	///
	/// The production callers are [`crate::family::FamilyCell::accept_card`]
	/// and its [`crate::family::FamilyCell::take_cards`], which the dialer's
	/// dead-seed repair runs: a directory's `GET /f/{key}/at`, verified here
	/// and gated on the record. The rule is this function's, not the
	/// caller's — a card for a stranger is refused by name and an older card
	/// never beats a newer one held, whichever road it arrived by.
	pub fn accept(
		&mut self,
		card: SignedReach,
		record: &Record,
	) -> Result<bool, CardError> {
		let key = card.card.key;
		card.verify(&key).map_err(CardError::Reach)?;
		if !names(record, &key) {
			return Err(CardError::NotInRecord { key });
		}
		if let Some(held) = self.cards.get(&key)
			&& held.card.secs >= card.card.secs
		{
			return Ok(false);
		}
		self.cards.insert(key, card);
		self.persist()?;
		Ok(true)
	}

	fn persist(&self) -> Result<(), CardError> {
		let held: BTreeMap<String, &SignedReach> = self
			.cards
			.iter()
			.map(|(key, card)| (hex::encode(key), card))
			.collect();
		store::write_json_atomic(&self.path, &held).map_err(CardError::Store)
	}
}

/// The roads for one box, in the order the dialer walks them.
///
/// The record's `at` entries come first, minus whatever `failed` says was
/// already tried. The cached card's addresses — and then its relay — are
/// offered **only when every seed is in `failed`**, because a card is the
/// fallback, never the first word. A record entry with no `at` at all has
/// every seed spent by definition, so its card is the only road there is:
/// the NAT'd household's shape, and the one a relay-only card fills
/// (`docs/family.md`, "Reach cards"). A seed that doesn't parse as a
/// [`Target`] is spent by the same argument — [`crate::family::FamilyCell::plan`]
/// skips it, never fatally, and nothing can ever dial it — so it yields to
/// the card too. Blind and mobile boxes yield nothing (the dial plan's own
/// skips). Keys the record doesn't name yield nothing, card or no card.
pub fn roads(
	record: &Record,
	cache: &ReachCache,
	key: &[u8; 32],
	failed: &[String],
) -> Vec<String> {
	let Some(view) = record.boxes.values().find(|view| view.key == *key) else {
		return Vec::new();
	};
	if view.blind || view.mobile {
		return Vec::new();
	}
	let tried = |road: &String| failed.iter().any(|failed| failed == road);
	let mut out: Vec<String> = view.at.iter().filter(|at| !tried(at)).cloned().collect();
	// A seed nobody can parse can never be tried, so it is spent by
	// definition: it must not hold the box's card back forever. The record
	// is validated on the box side, but an older or hand-edited body can
	// carry such an `at`, and for that box the card is the only road there
	// is.
	let seeds_spent = view
		.at
		.iter()
		.all(|at| tried(at) || Target::parse(at).is_err());
	if seeds_spent && let Some(card) = cache.get(key) {
		out.extend(card.card.at.iter().filter(|at| !tried(at)).cloned());
		if !card.card.relay.is_empty() && !tried(&card.card.relay) {
			out.push(card.card.relay.clone());
		}
	}
	out
}

/// Does the record in force name this box key? The rule every card is
/// gated on.
pub fn names(record: &Record, key: &[u8; 32]) -> bool {
	record.boxes.values().any(|view| view.key == *key)
}

fn key_from_hex(hex_key: &str) -> Option<[u8; 32]> {
	let bytes = hex::decode(hex_key).ok()?;
	bytes.try_into().ok()
}

/// Why a card was refused by the cache. Kinds so the caller can log one and
/// keep dialing; the `Display` is what a person reads.
#[derive(Debug)]
pub enum CardError {
	/// The card itself: bad signature, wrong key, over a bound.
	Reach(crate::reach::ReachError),
	/// The record in force doesn't name the box the card speaks for.
	NotInRecord { key: [u8; 32] },
	/// The cache couldn't be written.
	Store(StoreError),
}

impl std::fmt::Display for CardError {
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		match self {
			Self::Reach(err) => write!(f, "{err}"),
			Self::NotInRecord { key } => write!(
				f,
				"The record doesn't name the box {} speaks for, so its card isn't \
				 held.",
				hex::encode(&key[..4])
			),
			Self::Store(err) => write!(f, "{err}"),
		}
	}
}
