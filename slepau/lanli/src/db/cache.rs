//! The model-output cache — `judgments` and the moods around it.
//!
//! Same input, same judgment, zero tokens, on any machine: every row here
//! is keyed by the hash of what the model was shown, so a re-sweep, a
//! second box or a dropped spine rebuild the same answers for free.
//! The look and the listen are reads *out* of this table, which is why
//! they live here and not with the facts they end up on.

use std::collections::{BTreeMap, HashSet};

use serde_json::Value;
use smuni::judgment::Judgment;

use super::{B3, DB, DirInfo, Facts, spine};
use crate::{
	hear::{self, Listened},
	judge::{self, Verdict},
	look::{self, Look, Looked},
	tier2,
};

/// The card fields every judged reply carries, whichever tier wrote it:
/// the verdict an old directory judgment named, how sure the model was,
/// and the one sentence a person reads. The row itself is
/// [`smuni::judgment::Judgment`] — the cache's discipline is smuni's, the
/// contract's vocabulary is lanli's.
pub trait Card {
	/// The verdict, when this row is a judgment at all (a look or a
	/// refusal has no verdict). A row from before verdicts existed carries
	/// a label and nothing else: a filing.
	fn verdict(&self) -> Option<Verdict>;
	/// How sure the model said it was, 0 to 1.
	fn confidence(&self) -> Option<f64>;
	/// The one sentence a person reads, when the model gave one.
	fn reason(&self) -> Option<&str>;
}

impl Card for Judgment {
	fn verdict(&self) -> Option<Verdict> {
		if self.refused().is_some() {
			return None;
		}
		match self.output.get("verdict").and_then(Value::as_str) {
			Some(v) => Verdict::parse(v),
			None if self.output.get("label").is_some() => Some(Verdict::File),
			None => None,
		}
	}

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

	/// The cache under the current key — else the answer still standing
	/// under an older version's (`older`, newest first), flagged `true`.
	/// A refusal never stands: it was no answer
	/// ([`smuni::judgment::standing`] holds the rule; this dataset is the
	/// store it reads).
	pub fn judgment_standing(&self, key: &B3, older: &[B3]) -> Option<(&Judgment, bool)> {
		// The rule is [`smuni::judgment::standing`]'s and belongs there — a
		// refusal never stands, and never shadows the older answer under it.
		// It is transcribed rather than called because that signature takes
		// its keys as `&str`/`&[String]`, and handing it hex would mean
		// spelling out a `Vec<String>` of standing keys per candidate row,
		// per pass — the allocation this whole change exists to delete.
		// Making it generic over the key is a three-line change in smuni;
		// until then the two must be read together.
		if let Some(j) = self.judgments.get(key) {
			return Some((j, false));
		}
		older
			.iter()
			.find_map(|k| self.judgments.get(k).filter(|j| j.refused().is_none()))
			.map(|j| (j, true))
	}

	/// Tier 2's answer for one walked dir, current or standing — derived
	/// from the listing handed in, whoever composed it.
	///
	/// For one of the dirs this box actually walked, ask
	/// [`Self::tier2_standing`] instead: it reads the same answer off the
	/// memo and skips the sort, the ~10 KB canonical listing and the four
	/// blake3s this pays every single call.
	pub fn tier2_judgment(&self, path: &str, dir: &DirInfo) -> Option<(&Judgment, bool)> {
		let listing = tier2::canonical_listing(path, dir);
		self.judgment_standing(
			&tier2::input_hash(&listing),
			&tier2::standing_hashes(&listing),
		)
	}

	/// Tier 2's answer for one **walked** dir, off the memoized keys —
	/// [`Self::tier2_judgment`]'s answer for `dirs[path]`, without
	/// re-deriving what the keys are. `None` for a path this box never
	/// walked.
	///
	/// This is the read every shelf question makes once per group, three
	/// times over, per request (`crate::resolve`'s `shelved`, through
	/// `left_places` and `group_judgment`).
	pub(super) fn tier2_standing(&self, path: &str) -> Option<(&Judgment, bool)> {
		let (key, older) = self.tier2_keys.get(path)?;
		self.judgment_standing(key, older)
	}

	/// Re-derives the tier-2 cache keys for every walked dir: the current
	/// prompt's, and the older ones an answer may still be standing under.
	///
	/// **The hook is `dirs` landing** — [`DB::set_dirs`] and
	/// [`DB::absorb_sweep`], the only two places it moves. The keys are a
	/// pure function of the path and its listing, so nothing else can
	/// stale them; a prompt version bump is a restart.
	pub(super) fn reindex_tier2(&mut self) {
		self.tier2_keys = self
			.dirs
			.iter()
			.map(|(path, dir)| {
				let listing = tier2::canonical_listing(path, dir);
				let keys = (
					tier2::input_hash(&listing),
					tier2::standing_hashes(&listing),
				);
				(path.clone(), keys)
			})
			.collect();
	}

	/// Caches one judgment (or refusal) under its input hash. A spined DB
	/// mints the `JudgmentCached` fact in the same transaction — the model's
	/// answer cross-boxes like everything else — while the spineless unit
	/// tests keep the row alone.
	pub fn remember(&mut self, key: B3, judgment: Judgment) {
		self.judgments.insert(key.clone(), judgment.clone());
		self.shelves_moved();
		self.commit_soon(
			spine::Rows {
				judgments_put: vec![(key.clone(), judgment.clone())],
				..Default::default()
			},
			vec![spine::Op::JudgmentCached { key, judgment }],
			crate::db::SWEEP_AUTHOR,
		);
	}

	// ── the live-key GC ─────────────────────────────────────────

	/// Every key anything on this box still reads a judgment under,
	/// recomposed from the corpus as it stands. What is **not** in here is
	/// a row nothing can ever ask for again: a caption for content that
	/// left, a directory answer for a folder nobody walks, a pile that
	/// scattered. Nothing pruned any of it before, so the table only ever
	/// grew — for the life of the box (R7).
	///
	/// **Every namespace that writes into `judgments` must be named
	/// here.** A missing one is not a leak, it is a *loss*: the GC would
	/// drop rows that cost real tokens and answer for free forever after.
	/// The five, and who reads each:
	///
	/// | namespace | the key | who reads it |
	/// |---|---|---|
	/// | the look and the read | [`look::key_of`], [`look::standing_keys_of`] | [`Self::look_of`], [`Self::look_candidates`] |
	/// | the listen | [`hear::input_hash`] | [`Self::heard_of`] |
	/// | the byte lease's cooling refusal | [`crate::pass::lease_key`] | `crate::pass::lease_pass` |
	/// | tier 2's directory answer | the `tier2_keys` memo | [`Self::tier2_standing`] |
	/// | a group's own judgment | every key a [`crate::judge::Judged`] row names, plus [`judge::input_hash`]/[`judge::standing_hashes`] over [`judge::canonical_input`] | [`Self::group_judgment`], `crate::pass::judge_pass` |
	///
	/// **Standing versions are the point, not an afterthought.** A key
	/// under a `PREVIOUS_VERSIONS` entry is not stale — it is the answer
	/// the standing rule exists to keep, borrowed for free until a fresh
	/// one is paid for. So every namespace contributes its older
	/// versions' keys too.
	///
	/// **The one thing it does not do is compose every group's input.**
	/// [`judge::canonical_input`] is a subtree walk, a member table and a
	/// blake3 over tens of kilobytes, and paying it per group per pass
	/// would put back exactly the cost P3 took out. It is built only for
	/// the groups the re-judgment rule says the standing answer no longer
	/// covers — which in a settled corpus is almost none of them. For a
	/// **covered** group the row it stands on is the one its
	/// [`crate::judge::Judged`] memory names, which is retained by name a
	/// few lines above, and the older-version keys of that same input are
	/// dead by construction: had the group been re-judged since the bump,
	/// its memory would name the fresh key instead.
	fn live_judgment_keys(&self, blob_max: u64) -> HashSet<B3> {
		let mut live: HashSet<B3> = HashSet::with_capacity(self.facts.len() * 2);
		for (b3, f) in &self.facts {
			// Both by kind, because the key is: a read and a look are two
			// contracts, and what a read may still be standing on is not
			// what a picture may (C5, [`look::standing_keys_of`]).
			live.insert(look::key_of(&f.kind, b3));
			live.extend(look::standing_keys_of(&f.kind, b3));
			if hear::hears(&f.kind) {
				live.insert(hear::input_hash(b3));
			}
			if f.kind == "text" {
				live.insert(crate::pass::lease_key(b3, blob_max));
			}
		}
		for (key, older) in self.tier2_keys.values() {
			live.insert(*key);
			live.extend(older.iter().copied());
		}
		// Every key a re-judgment memory names — the description a person
		// is looking at right now, and the refusal holding the next ask
		// back beside it (C3). Rows for group ids that are not live are
		// kept too, deliberately: `follow_regrouping` leaves a row whose
		// pile merely scattered exactly where it is, "a person's words are
		// not ours to tidy away on a guess", and the answer that row names
		// is not ours either.
		// A [`Judged`] row keeps its keys as the hex it was written with —
		// `refused_key`'s emptiness is how the row says "no refusal", and
		// there is no empty hash. So they are parsed here, and a row with no
		// refusal simply names nothing.
		for then in self.judged.values() {
			live.extend(B3::parse(&then.key));
			live.extend(B3::parse(&then.refused_key));
		}
		for g in self.groups.values() {
			let covered = self.judged.get(&g.id).is_some_and(|then| {
				B3::parse(&then.key)
					.ok()
					.and_then(|key| self.judgments.get(&key))
					.is_some_and(|j| j.refused().is_none())
					&& !judge::wants_rejudge(then, &judge::Marks::of(self, g))
			});
			if covered {
				continue;
			}
			let parent = g
				.parent
				.as_deref()
				.and_then(|p| self.groups.get(p))
				.and_then(|p| self.group_judgment(p))
				.map(|(j, _)| j);
			let input = judge::canonical_input(self, g, parent);
			live.insert(judge::input_hash(&input));
			live.extend(judge::standing_hashes(&input));
		}
		live
	}

	/// The cached answers nothing can reach any more, named — the read
	/// half of the GC. [`Self::live_judgment_keys`] is the whole of the
	/// rule and carries the reasoning.
	///
	/// **A spined DB collects nothing.** The plan's conservative rule
	/// (`docs/family_services.md`, lanli): a `JudgmentCached` whose fact set
	/// has since moved is still a row — the cache is a cache, and the sweep
	/// re-derives only what it must. Deletes have no tombstone in the
	/// vocabulary, so a GC'd row would come back on the next adoption
	/// anyway; the box that holds the log holds the rows, and the price of
	/// a token paid once is a row of a few hundred bytes.
	///
	/// `blob_max` is the byte lease's current cap: half of its own cache
	/// key, since a raised cap is a new question and the rows taken at the
	/// old one answer a question nobody asks any more.
	///
	/// **It is a list of keys, not a retention predicate, and that is the
	/// point.** Recomposing the live set is a hundred milliseconds at
	/// sixty thousand records — three blake3s and a string per record —
	/// and doing it behind the *write* guard would make every door on the
	/// box wait through the whole of it, once a pass, to collect nothing
	/// most of the time. Named here under the read guard, dropped by name
	/// under the write one ([`Self::forget_judgments`]), the writer's
	/// share is one removal per row that actually goes. It is also the
	/// safe way round: a judgment written between the two is not on the
	/// list, so it cannot be collected before anyone has read it.
	pub fn doomed_judgments(&self, blob_max: u64) -> Vec<B3> {
		if self.spine.is_some() {
			return Vec::new();
		}
		let live = self.live_judgment_keys(blob_max);
		self
			.judgments
			.keys()
			.filter(|key| !live.contains(*key))
			.cloned()
			.collect()
	}

	/// …and the write half: drops the rows [`Self::doomed_judgments`]
	/// named, and answers how many went.
	///
	/// A **pure retention** — nothing is rewritten, nothing is re-keyed,
	/// and a row that survives means exactly what it meant. What leaves is
	/// only ever re-derivable at the price it was first paid, which is the
	/// cache's own promise read backwards. A spined DB collects nothing
	/// here either, for the reason [`Self::doomed_judgments`] spells out.
	pub fn forget_judgments(&mut self, doomed: &[B3]) -> usize {
		if self.spine.is_some() {
			return 0;
		}
		let mut gone = 0;
		for key in doomed {
			gone += self.judgments.remove(key).is_some() as usize;
		}
		if gone > 0 {
			// A tier-2 answer that left is a shelf that moved
			self.shelves_moved();
		}
		gone
	}

	/// Both halves, for a caller holding the whole DB anyway — the tests
	/// and nothing else. The pass takes the two guards separately.
	#[cfg(test)]
	pub fn gc_judgments(&mut self, blob_max: u64) -> usize {
		let doomed = self.doomed_judgments(blob_max);
		self.forget_judgments(&doomed)
	}

	/// How many answers are borrowed from an older prompt version right
	/// now — the groups standing on the old directory prompt, the look's
	/// pictures.
	pub fn standing_count(&self) -> u64 {
		let groups = self
			.groups
			.values()
			.filter(|g| self.group_judgment(g).is_some_and(|(_, s)| s))
			.count();
		let looks = self
			.facts
			.iter()
			.filter(|(b3, f)| look::looks_at(&f.kind) && self.look_standing(&f.kind, b3))
			.count();
		(groups + looks) as u64
	}

	// ── the look ───────────────────────────────────────────────────

	/// The cached look for one content, when the model has seen it — under
	/// the current prompt, else the one still standing from an older one,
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
	pub fn look_of(&self, kind: &str, b3: &B3) -> Option<Look> {
		if let Some((j, _)) =
			self.judgment_standing(&look::key_of(kind, b3), &look::standing_keys_of(kind, b3))
			&& let Some(look) = j.look()
		{
			return Some(look);
		}
		if kind != "image" {
			return None;
		}
		self.borrowed_look(b3)?.look()
	}

	/// Is this content's caption borrowed from an older contract's key?
	pub(super) fn look_standing(&self, kind: &str, b3: &B3) -> bool {
		self
			.judgment_standing(&look::key_of(kind, b3), &look::standing_keys_of(kind, b3))
			.is_some_and(|(j, standing)| standing && j.look().is_some())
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
				let (j, _) =
					self.judgment_standing(&look::input_hash(rep), &look::standing_hashes(rep))?;
				j.look().is_some().then_some((bits, cut, rep, j))
			})
			.min_by_key(|(bits, cut, rep, _)| (*bits, *cut, *rep))
			.map(|(_, _, _, j)| j)
	}

	/// The words a transcriber heard in this content, from the cache.
	pub fn heard_of(&self, b3: &B3) -> Option<String> {
		self
			.judgments
			.get(&hear::input_hash(b3))
			.and_then(|j| j.heard())
			.map(|h| h.text)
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
	pub(crate) fn fill_look(&self, b3: &B3, f: &mut Facts) {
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
	pub fn adopt_looks(&mut self) -> bool {
		let mut changed = false;
		let looks: Vec<(B3, Option<Look>)> = self
			.facts
			.iter()
			.filter(|(_, f)| look::refills(&f.kind))
			.map(|(b3, f)| (b3.clone(), self.look_of(&f.kind, b3)))
			.collect();
		for (b3, look) in looks {
			let Some(f) = self.facts.get_mut(&b3) else {
				continue;
			};
			let mut next = f.clone();
			next.set_look(look.as_ref());
			if next != *f {
				*f = next;
				changed = true;
			}
		}
		let heards: Vec<(B3, String)> = self
			.facts
			.iter()
			.filter(|(_, f)| hear::hears(&f.kind))
			.map(|(b3, _)| (b3.clone(), self.heard_of(b3).unwrap_or_default()))
			.collect();
		for (b3, heard) in heards {
			if let Some(f) = self.facts.get_mut(&b3) {
				if f.heard != heard {
					f.heard = heard;
					changed = true;
				}
			}
		}
		changed
	}
}
