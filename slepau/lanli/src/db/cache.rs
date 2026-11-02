//! The model-output cache — `judgments` and the moods around it.
//!
//! Same input, same judgment, zero tokens, on any machine: every row here
//! is keyed by the hash of what the model was shown, so a re-sweep, a
//! second box or a dropped spine rebuild the same answers for free.
//! The look and the listen are reads *out* of this table, which is why
//! they live here and not with the facts they end up on.

use std::collections::BTreeMap;

use common::models;
use serde_json::Value;
use smuni::judgment::{self, Judgment};

use super::{B3, DB, Facts, spine};
use crate::{
	hear::{self, Listened},
	look::{self, Look, Looked},
};

/// The card fields every judged reply carries, whichever tier wrote it:
/// how sure the model was, and the one sentence a person reads. The row
/// itself is [`smuni::judgment::Judgment`] — the cache's discipline is
/// smuni's, the contract's vocabulary is lanli's.
pub trait Card {
	/// How sure the model said it was, 0 to 1.
	fn confidence(&self) -> Option<f64>;
	/// The one sentence a person reads, when the model gave one.
	fn reason(&self) -> Option<&str>;
}

impl Card for Judgment {
	fn confidence(&self) -> Option<f64> {
		self.output.get("confidence").and_then(Value::as_f64)
	}

	fn reason(&self) -> Option<&str> {
		self
			.output
			.get("reason")
			.and_then(Value::as_str)
			.filter(|r| !r.is_empty())
	}
}

impl DB {
	// ── the judgment cache ──────────────────────────────────────

	pub fn judgments_len(&self) -> usize { self.judgments.len() }

	pub fn judgment(&self, key: &B3) -> Option<&Judgment> { self.judgments.get(key) }

	/// The row under `key`, when it is **this box's answer** for the
	/// capability `knob` — the model now in force answered it, or nothing is
	/// bound for that capability at all ([`InForce`],
	/// `smuni::judgment::in_force`).
	///
	/// **The one gate every read of a model's own row goes through.** A key
	/// names the capability, the contract and the input and never the vendor
	/// ([`smuni::judgment::key_for`]), so a box that swaps the row behind a
	/// capability finds the old answer under the very same key — and this is
	/// what refuses it: the question is asked again rather than the old words
	/// served.
	pub fn answer(&self, knob: &str, key: &B3) -> Option<&Judgment> {
		self
			.judgment(key)
			.filter(|j| judgment::in_force(j, self.in_force.of(knob)))
	}

	/// Caches one judgment (or refusal) under its input hash. A spined DB
	/// mints the `JudgmentCached` fact in the same transaction — the model's
	/// answer cross-boxes like everything else — while the spineless unit
	/// tests keep the row alone.
	pub fn remember(&mut self, key: B3, judgment: Judgment) {
		self.judgments.insert(key, judgment.clone());
		self.shelves_moved();
		self.commit_soon(
			spine::Rows {
				judgments_put: vec![(key, judgment.clone())],
				..Default::default()
			},
			vec![spine::Op::JudgmentCached { key, judgment }],
			crate::db::SWEEP_AUTHOR,
		);
	}

	/// The cached look for one content, when the model has seen it — under
	/// its own key ([`look::key_of`]: the current contract, the kind in it),
	/// else — pictures only — borrowed from a near-dup cut's own
	/// representative: twelve near-identical shots cost one look, never
	/// twelve (`smuni::clusters`, seam 8). Borrowing never touches the
	/// cache itself, so a fresh look on any single member, or the
	/// representative changing hands on a re-cluster, starts clean.
	///
	/// **The kind chooses the contract, on both sides of the cache.** A
	/// read is versioned apart from a look ([`look::key_of`]), so the key
	/// the pass writes under has a kind in it — and this read has to ask
	/// under the same one, or a text's caption goes looking in the
	/// picture look's namespace and finds nothing at all (C5).
	///
	/// **And the model chooses the answer.** The key names the capability,
	/// never the row behind it, so a look the quick model used to answer is
	/// found under the same key after a swap — and is not read: the row is
	/// a miss, and the picture is looked at again ([`Self::answer`]).
	///
	/// **And the row's words choose a track's answer.** A read of sound is
	/// keyed by the transcript it read ([`look::key_of`]'s sound arm), and
	/// the words are the row's own `heard` — the column the derive fills
	/// from the listen's cache ([`Self::fill_look`]), which is also what the
	/// pass snapshots its key from. So a re-heard recording asks a new
	/// question and never wears the caption its old words earned.
	pub fn look_of(&self, kind: &str, b3: &B3) -> Option<Look> {
		let heard = self
			.facts
			.get(b3)
			.map(|f| f.heard.as_str())
			.unwrap_or_default();
		if let Some(look) = self
			.answer(models::QUICK, &look::key_of(kind, b3, heard))
			.and_then(|j| j.look())
		{
			return Some(look);
		}
		if kind != "image" {
			return None;
		}
		self.borrowed_look(b3)?.look()
	}

	/// Does a fresh look never pay for `b3`? True once a near-dup cut
	/// lends it one — [`Self::look_of`] already stands in for it forever,
	/// so a candidate queue asking for one anyway would spend the budget
	/// this rung exists to save. False the moment the loan is refused,
	/// which is the whole of what keeps a photo that may not borrow from
	/// sitting captionless: it goes back in the queue and pays for its
	/// own look.
	pub(super) fn borrows_a_look(&self, b3: &B3) -> bool {
		self.borrowed_look(b3).is_some()
	}

	/// The cached row a near-dup cut lends `b3` — its representative's
	/// look, when there is one to lend and the loan is allowed. The one
	/// place the borrow is decided, so what [`Self::look_of`] renders and
	/// what [`Self::borrows_a_look`] takes off the look queue can never
	/// disagree.
	///
	/// **The loan is direct: the lender is a near-dup of `b3` by the
	/// ladder's own budget** —
	/// `(b3.phash ^ rep.phash).count_ones() <= clusters::HAMMING_BITS`.
	/// A cut is a union of near-dups, not a burst: the chain can walk from
	/// a chat screenshot to a wall photo (2026-09-25 — a 592-member
	/// component whose hash-smallest representative was a screenshot, its
	/// fifth hop 33 bits away, `docs/lanli.md` seam 8). Lending across the
	/// chain dressed photos in a caption written about none of them. A
	/// member with no `phash` has nothing to be measured by, so it borrows
	/// nothing and pays for its own look.
	///
	/// **A caption is lent downhill only: `rep.owners ⊇ b3.owners`** — the
	/// fold's own rule (`DB::rebuild_index`), applied to the borrow.
	/// 0.88 cosine and ten Hamming bits admit crops, overlays and
	/// re-encodes, and a cut is owner-closed but not owner-*equal*: a cut
	/// of anna's can hold a photo only she owns beside one she shares with
	/// bob, and the smaller hash decides which lends. Without the rule bob
	/// reads a sentence written about a picture he has never been shown,
	/// under a thumbnail he owns, and it ranks his searches too.
	///
	/// Every cut is asked, not just the first: a member several people own
	/// sits in one cut per owner, and the rule above means the lender —
	/// when there is a legal one at all — is a member of every one of
	/// them. The owners are read off this same generation of `facts`, the
	/// one the cuts were made from, so the rule is never applied against a
	/// set the ladder never saw. Among the cuts that offer a lender, the
	/// nearest one wins — by Hamming bits, then the cut's name, then the
	/// lending row — so the caption a member wears never depends on which
	/// cut a map happened to hand over first.
	fn borrowed_look(&self, b3: &B3) -> Option<&Judgment> {
		let facts = self.facts.get(b3)?;
		// Nothing to measure a near-dup with: no raster, no loan.
		let phash = facts.phash?;
		let owners = &facts.owners;
		self
			.dups_of(b3)
			.filter_map(|(cut, members)| {
				let rep = members.first().filter(|rep| *rep != b3)?;
				let lender = self.facts.get(rep)?;
				let bits = (phash ^ lender.phash?).count_ones();
				if bits > smuni::clusters::HAMMING_BITS {
					return None;
				}
				if !owners.is_subset(&lender.owners) {
					return None;
				}
				let j = self.answer(models::QUICK, &look::input_hash(rep))?;
				j.look().is_some().then_some((bits, cut, rep, j))
			})
			.min_by_key(|(bits, cut, rep, _)| (*bits, *cut, *rep))
			.map(|(_, _, _, j)| j)
	}

	/// The words a transcriber heard in this content, from the cache — under
	/// the capability's own key, and only when the row is the one the
	/// transcriber now in force wrote.
	///
	/// **The whole recording's words win over the excerpt's**: a person who
	/// asked for a full listen wants the row's head to widen with it, and
	/// the excerpt's own key still stands beneath.
	pub fn heard_of(&self, b3: &B3) -> Option<String> {
		[true, false].into_iter().find_map(|full| {
			self
				.answer(models::HEAR, &hear::input_hash(b3, full))
				.and_then(|j| j.heard())
				.map(|h| h.text)
		})
	}

	/// Fills a derivation's look and listen fields from the cache —
	/// called on every sweep before the diff, so a re-sweep rebuilds
	/// captions from the cache and an unchanged corpus stays unchanged.
	pub fn fill_looks(&self, facts: &mut BTreeMap<B3, Facts>) {
		for (b3, f) in facts.iter_mut() {
			self.fill_look(b3, f);
		}
	}

	/// [`Self::fill_looks`] for one row — what the sweep's paged
	/// derivation calls, a row at a time, before it asks whether that row
	/// changed. The live row carries looks a fresh derivation does not, so
	/// a comparison made without this reports every row changed, every
	/// sweep: worse than the cost it was trying to save.
	pub fn fill_look(&self, b3: &B3, f: &mut Facts) {
		if look::refills(&f.kind) {
			f.set_look(self.look_of(&f.kind, b3).as_ref());
		}
		if hear::hears(&f.kind) {
			f.heard = self.heard_of(b3).unwrap_or_default();
		}
	}

	/// Re-fills every image's look fields from the cache — the pass calls
	/// it after new looks land, so captions show without waiting for the
	/// next sweep. Answers whether any row changed.
	///
	/// **And writes the rows that moved through the store** (`facts_landed`).
	/// A memory-only adopt is invisible to the sweep's own diff — that
	/// compares a fresh derivation against the memory this just moved — so
	/// the derived columns would never reach a spine anywhere but here, and
	/// a box whose store is kurji's (`docs/lanli.md`) would answer
	/// `/about` with no caption at all the moment its own process went away.
	/// The row carries the head; the head is written where the store is.
	pub fn adopt_looks(&mut self) -> bool {
		let mut changed = false;
		let mut landed: Vec<(B3, Facts)> = Vec::new();
		let looks: Vec<(B3, Option<Look>)> = self
			.facts
			.iter()
			.filter(|(_, f)| look::refills(&f.kind))
			.map(|(b3, f)| (*b3, self.look_of(&f.kind, b3)))
			.collect();
		for (b3, look) in looks {
			let Some(f) = self.facts.get_mut(&b3) else {
				continue;
			};
			let mut next = f.clone();
			next.set_look(look.as_ref());
			if next != *f {
				*f = next.clone();
				landed.push((b3, next));
				changed = true;
			}
		}
		let heards: Vec<(B3, String)> = self
			.facts
			.iter()
			.filter(|(_, f)| hear::hears(&f.kind))
			.map(|(b3, _)| (*b3, self.heard_of(b3).unwrap_or_default()))
			.collect();
		for (b3, heard) in heards {
			let row = {
				let Some(f) = self.facts.get_mut(&b3) else {
					continue;
				};
				if f.heard == heard {
					continue;
				}
				f.heard = heard;
				f.clone()
			};
			landed.push((b3, row));
			changed = true;
		}
		self.facts_landed(landed);
		changed
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{
		db::{InForce, b3},
		hear, judge,
		look::{self, Look},
	};

	/// **A derived key names the capability, never the vendor.** The three
	/// keys a box mints for one content — its look, its listen and its
	/// judgment — are three keys even with the input in common, and the
	/// capability each site passes is a `models.*` knob's **spelling**:
	/// `common::models`' own constants, held to the words here so a renamed
	/// knob cannot quietly mint a second namespace.
	#[test]
	fn every_capability_mints_its_own_key() {
		assert_eq!(
			[models::QUICK, models::HEAR, models::JUDGE, models::EMBED],
			[
				"models.quick",
				"models.hear",
				"models.judge",
				"models.embed"
			]
		);
		let content = b3("ab");
		let hex = content.hex();
		let keys = [
			look::input_hash(&content),
			hear::input_hash(&content, false),
			judge::input_hash(&hex),
		];
		for (i, a) in keys.iter().enumerate() {
			for b in &keys[i + 1..] {
				assert_ne!(a, b, "two capabilities over one input are two questions");
			}
		}
		// The same capability, the same contract and the same input are the
		// same key — every time, in every process (the literal half of that
		// claim is `smuni::judgment`'s own).
		assert_eq!(look::input_hash(&content), look::input_hash(&content));
		assert_ne!(
			hear::input_hash(&content, false),
			hear::input_hash(&content, true),
			"an excerpt and a whole recording are two questions"
		);
	}

	/// The capability → model map, one arm per knob. A read asks by the
	/// knob's spelling, so a mis-wired arm would guard the wrong capability —
	/// and `models.embed` is deliberately not a judgment capability at all
	/// (the sidecar is keyed by the embedded model's own identity).
	#[test]
	fn of_names_the_model_in_force_by_the_knobs_spelling() {
		let in_force = InForce {
			quick: "q".into(),
			hear: "h".into(),
			judge: "j".into(),
		};
		assert_eq!(in_force.of(models::QUICK), "q");
		assert_eq!(in_force.of(models::HEAR), "h");
		assert_eq!(in_force.of(models::JUDGE), "j");
		assert_eq!(in_force.of(models::EMBED), "");
		assert_eq!(InForce::default().of(models::QUICK), "", "nothing in force");
	}

	/// **A changed model invalidates, never inherits.** The key names the
	/// capability and never the row behind it, so a box that swaps the row
	/// finds the old answer under the very same key — and the read is what
	/// refuses it: not an answer, so the question is asked again rather than
	/// the old words served.
	#[test]
	fn a_row_another_model_answered_is_not_read() {
		let mut db = DB::default();
		let content = b3("aa");
		let key = look::key_of("image", &content, "");
		db.remember(key, look::judgment_of("small-a", &Look::default(), 1, 7));

		// **Nothing in force bites nobody**: a box with no mind for a
		// capability is not inheriting anything, and the whole unit-test
		// corpus reads its own rows back this way.
		assert!(db.answer(models::QUICK, &key).is_some());
		assert!(db.look_of("image", &content).is_some());

		db.set_in_force(InForce {
			quick: "small-a".into(),
			..Default::default()
		});
		assert!(
			db.look_of("image", &content).is_some(),
			"its own model's words are the answer"
		);

		db.set_in_force(InForce {
			quick: "small-b".into(),
			..Default::default()
		});
		assert!(
			db.look_of("image", &content).is_none(),
			"another model's words are not served"
		);
		assert!(
			db.judgment(&key).is_some(),
			"…and the key did not move with the binding: the vendor never rides it"
		);

		db.set_in_force(InForce {
			quick: "small-a".into(),
			..Default::default()
		});
		assert!(
			db.look_of("image", &content).is_some(),
			"bound back, the same row is read again"
		);
	}

	/// **A refusal keeps its own TTL semantics** — the guard decides whose
	/// row it is, and nothing else. Under the model that refused, the row is
	/// still there, still cooling; another model's refusal is no answer.
	#[test]
	fn a_refusal_is_guarded_like_an_answer_and_cools_like_a_refusal() {
		let mut db = DB::default();
		let content = b3("cd");
		let key = hear::input_hash(&content, false);
		db.remember(key, judgment::refusal("ears-a", hear::NOTHING_HEARD, 100));

		db.set_in_force(InForce {
			hear: "ears-a".into(),
			..Default::default()
		});
		let row = db
			.answer(models::HEAR, &key)
			.expect("its own transcriber's row");
		assert_eq!(row.refused(), Some(hear::NOTHING_HEARD));
		assert!(
			row.cooling(120, judgment::REFUSAL_TTL_SECS),
			"a refusal still cools off as it always did"
		);
		// A refusal is no answer either (`heard_of` wants words), and the
		// guard does not change that.
		assert!(db.heard_of(&content).is_none());

		db.set_in_force(InForce {
			hear: "ears-b".into(),
			..Default::default()
		});
		assert!(
			db.answer(models::HEAR, &key).is_none(),
			"another transcriber's refusal is not this box's row"
		);
	}
}
