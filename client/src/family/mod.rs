//! **The family a client holds: a key, a store, and the boot ladder.**
//!
//! A client is given a root public key — typed hex, a QR, an invite, or a
//! per-family build's embedded key — and never an address. [`boot`] walks
//! the ladder (`docs/family_client.md`, "Boot, key first"):
//!
//! 1. ask each [`RecordSource`] in order — a directory's `GET /f/<hex>`, a
//!    file, a box that answered;
//! 2. verify every answer against the asked key
//!    ([`SignedRecord::verify`]): envelope root, signature, body root,
//!    format;
//! 3. fence it against `family.json` ([`fence`]): a lower epoch is refused
//!    as rollback and the source is marked *behind*; one epoch is a fork,
//!    and the **lower digest wins** — the same rule `common`'s
//!    `SignedDoc::succession` spells for boxes;
//! 4. fall back to the cache when nobody answers anything usable;
//! 5. and, with neither, one sentence: [`BootError::Nowhere`] — "I have your
//!    key but nowhere to ask for it yet", never a URL prompt.
//!
//! The live loop is F3's. What lives here is the pure half it consumes:
//! [`store::Store`] owns the per-family layout, [`source`] the one way a
//! record is asked for, [`reach`] the card cache and the roads fallback.
//! [`adopt`] is the first-contact repair's one call — `conn` fetches
//! `GET /f/<root>` from the box that just answered and offers it here, under
//! the same fence, never fatally to the session.
//!
//! Nothing in here is global, sleeps, or dials in a test: boot takes its
//! sources as arguments and returns a typed outcome.

pub mod reach;
pub mod source;
pub mod store;

#[cfg(test)]
mod tests;

use std::cmp::Ordering;

use log::debug;

use self::{
	source::RecordSource,
	store::{Cached, Store, StoreError},
};
use crate::record::{Record, RecordError, SignedRecord};

/// Where the record a boot returned came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BootOrigin {
	/// The bytes in `family.json`: no source answered anything usable.
	Cache,
	/// A source that answered, by its [`RecordSource::label`].
	Source(String),
}

/// A booted family: the record in force, the bytes it came from, where it
/// was found, and the sources that answered *behind* us this time — a stale
/// source is refused and reported so the caller asks elsewhere first.
#[derive(Clone, Debug)]
pub struct Boot {
	pub signed: SignedRecord,
	pub record: Record,
	pub origin: BootOrigin,
	pub behind: Vec<String>,
}

/// What the rollback rule says about a verified candidate beside the cache.
/// The client's spelling of `common::federation::Succession`, with the
/// client's words: only [`Fence::Adopt`] ever writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fence {
	/// Nothing held, a higher epoch, or the winning half of a fork: write it.
	Adopt,
	/// Identical to what we hold: a redelivery, nothing to write.
	Same,
	/// Behind the cache: refused, keep what we hold.
	Behind,
	/// One epoch, higher digest: the held record already wins the tiebreak.
	Loses,
}

/// A candidate that verified, and what the fence decided about it.
#[derive(Clone, Debug)]
pub struct Fenced {
	/// The candidate's projection — verified, never a decision about bytes
	/// that weren't.
	pub record: Record,
	pub verdict: Fence,
}

/// The whole rollback rule, pure: verify `candidate` under the asked key,
/// then compare it with the cache.
///
/// A lower epoch is [`Fence::Behind`] — rollback, refused, stated. At one
/// epoch the **lower digest wins**, on clients as on boxes; equal digests
/// are the same record. A record that doesn't verify isn't this family and
/// is refused by name, before any comparison.
pub fn fence(
	root: &[u8; 32],
	candidate: &SignedRecord,
	cached: Option<&Cached>,
) -> Result<Fenced, RecordError> {
	let record = candidate.verify(root)?;
	let verdict = match cached {
		None => Fence::Adopt,
		Some(held) => match record.epoch.cmp(&held.record.epoch) {
			Ordering::Greater => Fence::Adopt,
			Ordering::Less => Fence::Behind,
			Ordering::Equal if candidate.digest() == held.signed.digest() => Fence::Same,
			Ordering::Equal if candidate.digest() < held.signed.digest() => Fence::Adopt,
			Ordering::Equal => Fence::Loses,
		},
	};
	Ok(Fenced { record, verdict })
}

/// Verify a candidate, fence it beside the cache, and write it down if it
/// takes. The first-contact repair's one call: a box answered
/// `GET /f/<root>`, and this decides whether the answer moves the family.
/// Returns the record **in force after the attempt** and the verdict, so a
/// caller that keeps holding a stale candidate still sees what the family
/// now says.
pub fn adopt(
	root: &[u8; 32],
	store: &Store,
	candidate: &SignedRecord,
) -> Result<(Record, Fence), BootError> {
	let cached = store.cached(root);
	let fenced = fence(root, candidate, cached.as_ref()).map_err(BootError::Refused)?;
	let in_force = match fenced.verdict {
		Fence::Adopt => {
			store
				.save_record(root, candidate, &fenced.record)
				.map_err(BootError::Store)?;
			fenced.record
		},
		_ => cached.map(|held| held.record).unwrap_or(fenced.record),
	};
	Ok((in_force, fenced.verdict))
}

/// Walk the ladder: ask each source in order, verify and fence every answer
/// against the cache, and fall back to the cache when nobody answers
/// anything usable. `Err(BootError::Nowhere)` is the key with no road — the
/// sentence the app shows instead of a URL prompt.
pub fn boot(
	root: &[u8; 32],
	store: &Store,
	sources: &[Box<dyn RecordSource>],
) -> Result<Boot, BootError> {
	let cached = store.cached(root);
	let mut behind = Vec::new();
	for source in sources {
		let candidate = match source.record(root) {
			Ok(candidate) => candidate,
			Err(err) => {
				debug!(
					"{} didn't answer for {}: {err}",
					source.label(),
					hex::encode(root)
				);
				continue;
			},
		};
		match fence(root, &candidate, cached.as_ref()) {
			Err(err) => {
				debug!("{} answered a non-record: {err}", source.label());
			},
			Ok(fenced) => match fenced.verdict {
				Fence::Adopt => {
					store
						.save_record(root, &candidate, &fenced.record)
						.map_err(BootError::Store)?;
					return Ok(Boot {
						signed: candidate,
						record: fenced.record,
						origin: BootOrigin::Source(source.label()),
						behind,
					});
				},
				Fence::Same => {
					return Ok(Boot {
						signed: candidate,
						record: fenced.record,
						origin: BootOrigin::Source(source.label()),
						behind,
					});
				},
				Fence::Behind => {
					debug!(
						"{} is behind the cache ({}) — asking elsewhere first.",
						source.label(),
						hex::encode(root)
					);
					behind.push(source.label());
				},
				Fence::Loses => {
					debug!(
						"{} holds the losing half of a fork at one epoch — keeping \
						 the cache.",
						source.label()
					);
				},
			},
		}
	}
	match cached {
		Some(held) => Ok(Boot {
			signed: held.signed,
			record: held.record,
			origin: BootOrigin::Cache,
			behind,
		}),
		None => Err(BootError::Nowhere { behind }),
	}
}

/// Why a family didn't boot. Kinds, because the app draws a different
/// screen for each; the `Display` is what a person reads.
#[derive(Debug)]
pub enum BootError {
	/// The candidate wasn't this family, or wasn't a record at all.
	Refused(RecordError),
	/// The store couldn't be read or written.
	Store(StoreError),
	/// No source answered and no cache held — the key with no road yet.
	Nowhere {
		/// The sources that did answer, behind the cache.
		behind: Vec<String>,
	},
}

impl std::fmt::Display for BootError {
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		match self {
			Self::Refused(err) => write!(f, "{err}"),
			Self::Store(err) => write!(f, "{err}"),
			Self::Nowhere { .. } => {
				write!(f, "I have your key but nowhere to ask for it yet.")
			},
		}
	}
}
