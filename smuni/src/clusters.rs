//! The near-dup ladder (`docs/smuni.md`; `docs/lanli.md`, "Evidence"/seam
//! 8), cheapest rung first:
//!
//! 0. **Hamming near-dup pictures** — a burst, a retake, a resave: same
//!    owner, different bytes, dHashes a few bits apart ([`Member::phash`],
//!    which the caller's prober states). Catches what neither rung below
//!    can: two photos never share a name and are rarely close in size,
//!    but a burst's frames are visually identical. Free, no model, gated
//!    to pairs sharing an owner so two households' unrelated photos never
//!    fold into one. Found by a multi-index probe over six blocks of the
//!    hash, not by a pair loop: one person's 150k rasters are 1.1e10
//!    pairs, and this rung re-runs every cycle.
//! 1. **Exact dup** — already solved before this call: same hash, one row.
//! 2. **Name-stem clustering** — free, deterministic: normalize the stem
//!    (strip `_final`, `_v2`, `(1)`, `copy`, case), group within kind.
//!    This alone catches `resume_final_v2.docx` × 14 literal renames —
//!    no model, no vectors, and it works on a box that never loaded one.
//! 3. **Embedding near-dup** — same document re-exported, re-saved:
//!    different bytes, same meaning. Cosine over candidates gated to the
//!    same owner and kind and similar sizes, threshold + union-find.
//!    Candidates are a size-sorted sliding window bounded by
//!    [`SIZE_WINDOW`], so the scan never goes quadratic on the whole
//!    corpus — not even on 50k notes that all happen to be one size.
//!
//! **Every rung shares one owner gate**: two members only ever fold when
//! they share an owner. A cluster folds to one row on the timeline and
//! lends its representative's look to the rest, so a cluster spanning
//! two people would hide one's photo behind a row the other owns and
//! caption it with a picture they never took.
//!
//! The gate is pairwise and union-find is transitive, though, so a
//! co-owned file bridges — anna's photo to a shared one, the shared one
//! to bob's, and the component names all three. So the components are
//! **cut back per owner** before they leave ([`cluster`]): a member
//! several people own turns up in each of their groups, and no group
//! ever names a file its owner cannot see.
//!
//! All three rungs land in the same union-find, so a document caught by
//! its stem and a photo caught by its dHash come out of [`cluster`] as one
//! undifferentiated list of groups — the caller names and stores them the
//! same way regardless of which rung found them.
//!
//! Pure — the vector lookup comes in as a closure, so the whole ladder is
//! testable with fixture vectors and no file, no model, no service.

use std::collections::{BTreeSet, HashMap, hash_map::Entry};

use lazy_static::lazy_static;
use regex::Regex;

use crate::vectors::{dot, normalize};

/// Two rasters are the same shot — a burst frame, a retake, a resave —
/// when their 64-bit dHashes differ in at most this many bits. Get it
/// wrong low and a burst's own frames scatter back into separate looks
/// and separate timeline rows — the very budget this rung exists to
/// save. Get it wrong high and two genuinely different photos fold into
/// one row and one look; not destructive (folding is a render, and every
/// member still answers for itself — `docs/lanli.md`, seam 8's gate),
/// just a mislabeled contact sheet until
/// a person opens it. 10 of 64 bits sits well inside the usual gap
/// between "the same picture, re-encoded" (single digits) and "two
/// different pictures of the same subject" (20+).
pub const HAMMING_BITS: u32 = 10;

/// Rung 0's split of the 64-bit dHash, as `(shift, width)`: six blocks
/// of 11/11/11/11/10/10 bits. Six is exactly what [`HAMMING_BITS`] pays
/// for — if all six blocks of a pair carried two or more flipped bits
/// the distance would be at least 12, so a pair inside the budget always
/// matches its partner *exactly* in some block, or one bit away from it.
/// Asking each block for its own value and its ≤ 11 one-bit neighbours —
/// 70 lookups a raster — therefore finds every pair the all-pairs scan
/// found, and the popcount still decides which are real.
///
/// Narrower blocks, more of them, is the tempting trade and it is a
/// trap: eleven blocks of six bits would pigeonhole a *zero*-error
/// block and need no flips at all, but 2⁶ is 64 buckets and a
/// household's whole photo roll lands in every one of them — the probe
/// would hand back the quadratic scan it was built to replace.
const HAMMING_BLOCKS: [(u32, u32); 6] =
	[(0, 11), (11, 11), (22, 11), (33, 11), (44, 10), (54, 10)];

/// Two same-kind, similar-sized files are one document when their
/// embeddings agree this hard. MiniLM-class text vectors put true
/// re-exports well above it and mere same-topic documents below.
pub const COSINE_THRESHOLD: f32 = 0.92;

/// The candidate gate's size band: pairs are only compared while the
/// bigger is at most twice the smaller — a re-export moves size a little,
/// a different document usually a lot.
pub const SIZE_BAND: u64 = 2;

/// How many size-nearest neighbours one member is compared against in
/// rung 3, at most. [`SIZE_BAND`] is a band, not a bound: 50k notes all
/// within 2× of each other is 1.25e9 pairs and minutes of a core, every
/// cycle, and small text files are exactly the corpus that happens to.
///
/// This is a recall trade and it is the honest one. Candidates are
/// walked size-nearest first, a true re-export sits within a few percent
/// of its original, and what falls off the end of the window is the far
/// edge of the band where a fold was already the unlikely answer.
/// Union-find still chains, so a long run of gradually-growing near-dups
/// folds whole even when its ends are further apart than this.
pub const SIZE_WINDOW: usize = 200;

lazy_static! {
	/// One trailing version marker, separators included — applied
	/// repeatedly, so `resume_final_v2` sheds `_v2` then `_final`.
	static ref VERSION_TAIL: Regex =
		Regex::new(r"(?i)[-_ .]*(?:\(\d+\)|copy[-_ .]*\d*|final|draft|v\d+)$").unwrap();
}

/// The doc's normalization: lowercase, extension off, version markers
/// stripped from the tail. `IMG_1234` keeps its counter — only *named*
/// markers strip, so two distinct photos never collapse by accident.
pub fn norm_stem(name: &str) -> String {
	let stem = match name.rsplit_once('.') {
		Some((stem, _)) if !stem.is_empty() => stem,
		_ => name,
	};
	let mut s = stem.to_lowercase();
	while let Some(m) = VERSION_TAIL.find(&s) {
		if m.start() == 0 {
			break; // a name that *is* a marker ("final.docx") stays itself
		}
		s.truncate(m.start());
	}
	s.trim_end_matches(['-', '_', ' ', '.']).to_string()
}

/// One clusterable content — a projection of the caller's own row.
pub struct Member<'a> {
	/// The content's address, and the only name [`cluster`] answers in.
	pub b3: &'a str,
	/// [`crate::rules`]' kind. Rungs 2 and 3 only ever compare within one.
	pub kind: &'a str,
	/// The display name the stem rung normalizes.
	pub name: &'a str,
	/// Bytes — rung 3's candidate band.
	pub size: u64,
	/// The raster's dHash, when it has one — the Hamming rung's whole
	/// input. `None` skips the rung entirely (nothing to compare).
	pub phash: Option<u64>,
	/// Who may see this content — every rung's gate: two members fold
	/// only when they share an owner (`docs/lanli.md`'s scoping invariant
	/// carried into a derived render, not just query time). Nobody's
	/// content folds with nothing, which is the honest answer.
	pub owners: &'a BTreeSet<String>,
}

struct UnionFind(Vec<usize>);
impl UnionFind {
	fn new(n: usize) -> Self { Self((0..n).collect()) }
	/// Two passes, no recursion: walk to the root, then walk the same
	/// path again pointing every node straight at it. Min-index union
	/// plus this compression keeps the observed chains a few links long,
	/// but "observed" is not a bound and this runs on a blocking thread
	/// with a 2 MB stack — a loop needs no proof.
	fn find(&mut self, i: usize) -> usize {
		let mut root = i;
		while self.0[root] != root {
			root = self.0[root];
		}
		let mut node = i;
		while self.0[node] != node {
			let next = self.0[node];
			self.0[node] = root;
			node = next;
		}
		root
	}
	/// The smaller index always wins, and that is the determinism
	/// device, not an accident: a component's root ends up being its
	/// minimum member no matter what order the rungs offered its edges
	/// in, so a corpus folds the same way on every run and every
	/// machine — and an index may hand the same pair over twice.
	fn union(&mut self, a: usize, b: usize) {
		let (a, b) = (self.find(a), self.find(b));
		if a != b {
			self.0[a.max(b)] = a.min(b);
		}
	}
}

/// Rung 0: same owner, dHashes close — a burst, a retake, a resave.
///
/// Bucketed by owner first: that is both the correctness gate (never
/// fold across owners) and the shape the index below is built inside —
/// a bucket's real key is `(owner, block, bits)`, and the owner half is
/// the loop.
///
/// Inside one owner it is multi-index hashing, not a pair loop. One
/// person can hold a household's whole photo roll — 150k rasters is
/// 1.1e10 pairs, a minute of a core, and this rung re-runs every cycle.
/// So every raster is filed under each of its [`HAMMING_BLOCKS`], and
/// then asks each of its own blocks — and their one-bit neighbours —
/// who else is filed there. ~70 lookups instead of n comparisons, and
/// the pigeonhole makes it exhaustive rather than approximate.
fn hamming_rung(members: &[Member], uf: &mut UnionFind) {
	let mut by_owner: HashMap<&str, Vec<(u64, usize)>> = HashMap::new();
	for (i, m) in members.iter().enumerate() {
		let Some(phash) = m.phash else { continue };
		for owner in m.owners {
			by_owner.entry(owner.as_str()).or_default().push((phash, i));
		}
	}
	for bucket in by_owner.into_values() {
		// One entry per *distinct* hash. Ten frames of a locked-off shot
		// share a dHash exactly: fold them here at distance 0 and carry
		// one of them into the index, because whatever is inside the
		// budget of one is inside it of all. Without this a roll of blank
		// scans — every dHash 0 — files the whole roll into one bucket
		// and hands the quadratic scan straight back.
		let mut reps: Vec<(u64, usize)> = Vec::new();
		let mut first: HashMap<u64, usize> = HashMap::new();
		for (phash, i) in bucket {
			match first.entry(phash) {
				Entry::Occupied(seen) => uf.union(*seen.get(), i),
				Entry::Vacant(slot) => {
					slot.insert(i);
					reps.push((phash, i));
				},
			}
		}
		let mut index: HashMap<(usize, u64), Vec<usize>> = HashMap::new();
		for (p, &(phash, _)) in reps.iter().enumerate() {
			for (b, &(shift, width)) in HAMMING_BLOCKS.iter().enumerate() {
				let bits = (phash >> shift) & ((1 << width) - 1);
				index.entry((b, bits)).or_default().push(p);
			}
		}
		for (p, &(phash, i)) in reps.iter().enumerate() {
			for (b, &(shift, width)) in HAMMING_BLOCKS.iter().enumerate() {
				let bits = (phash >> shift) & ((1 << width) - 1);
				let probes = std::iter::once(bits).chain((0..width).map(|f| bits ^ (1 << f)));
				for probe in probes {
					let Some(filed) = index.get(&(b, probe)) else {
						continue;
					};
					for &q in filed {
						// Forward only: the pigeonhole is symmetric, so every
						// pair is offered from its lower side as well
						if q <= p {
							continue;
						}
						let (other, j) = reps[q];
						if (phash ^ other).count_ones() <= HAMMING_BITS {
							uf.union(i, j);
						}
					}
				}
			}
		}
	}
}

/// The whole ladder: the Hamming rung over pictures always, rung 2
/// (stems) always, rung 3 (cosine) wherever `vector` answers. Returns
/// groups of ≥ 2 members, deterministically ordered.
///
/// Every rung gates on a shared owner pairwise, and then the components
/// are cut back to owner-closed groups before they leave — a co-owned
/// file otherwise bridges two people's near-dups into one group naming
/// files neither of them fully owns. So a member several people own can
/// appear in more than one group here, once per owner whose share of its
/// component differs.
pub fn cluster(
	members: &[Member],
	vector: impl Fn(&str) -> Option<Vec<f32>>,
	threshold: f32,
) -> Vec<BTreeSet<String>> {
	ladder(members, vector, threshold, hamming_rung)
}

/// [`cluster`] with rung 0 handed in. An index standing in for a scan of
/// every pair is only worth having if it folds *exactly* what the scan
/// folded, and the only honest proof of that is running both over the
/// same corpus and demanding the same answer — so the rung is a
/// parameter, the property test passes the old quadratic scan, and every
/// other line of the ladder is shared rather than transcribed.
fn ladder(
	members: &[Member],
	vector: impl Fn(&str) -> Option<Vec<f32>>,
	threshold: f32,
	hamming: impl Fn(&[Member], &mut UnionFind),
) -> Vec<BTreeSet<String>> {
	let mut uf = UnionFind::new(members.len());

	hamming(members, &mut uf);

	// Rung 2: same owner, same kind, same normalized stem — free.
	// Owner-keyed like rung 0, and for the same reason: two cameras both
	// emitting `IMG_1234.jpg` are not one document, and a cluster that
	// spans owners folds one person's photo under a representative they
	// cannot see — the one thing "folding is a render, never a hiding"
	// (`docs/lanli.md`, seam 8) forbids.
	//
	// The stem is derived once per member and borrowed once per owner: a
	// file the whole household can see was otherwise one `String` clone
	// per person, for a key that is read and dropped.
	let stems: Vec<String> = members.iter().map(|m| norm_stem(m.name)).collect();
	let mut by_stem: HashMap<(&str, &str, &str), usize> = HashMap::new();
	for (i, m) in members.iter().enumerate() {
		if stems[i].is_empty() {
			continue;
		}
		for owner in m.owners {
			match by_stem.entry((owner.as_str(), m.kind, stems[i].as_str())) {
				Entry::Occupied(first) => uf.union(*first.get(), i),
				Entry::Vacant(slot) => {
					slot.insert(i);
				},
			}
		}
	}

	// Rung 3: same owner, same kind, sizes within the band, embeddings
	// agree. A pair where either side has no vector can never fold here —
	// and mid-ingest that is most members — so the candidate lists carry
	// only members whose vector answers, each fetched once (the worst
	// case the lazy fetch already paid). Vectors are normalized on the way
	// in: cosine of raw vectors is dot of unit ones, so the pair loop pays
	// one multiply-add per lane and recomputes no norms. A zero vector has
	// no unit and is similar to nothing (the cosine's own rule), so it
	// stays out with the vectorless.
	//
	// Owner-keyed like rungs 0 and 2, which is a saving twice over: the
	// gate stops being a set intersection paid per pair, and one person's
	// documents are the only quadratic surface left.
	let mut vecs: Vec<Option<Vec<f32>>> = Vec::with_capacity(members.len());
	let mut by_owner_kind: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
	for (i, m) in members.iter().enumerate() {
		let v = vector(m.b3).and_then(|mut v| normalize(&mut v).then_some(v));
		if v.is_some() {
			for owner in m.owners {
				by_owner_kind
					.entry((owner.as_str(), m.kind))
					.or_default()
					.push(i);
			}
		}
		vecs.push(v);
	}
	for mut idx in by_owner_kind.into_values() {
		idx.sort_by_key(|i| (members[*i].size, members[*i].b3));
		for a in 0..idx.len() {
			let window = idx.len().min(a + 1 + SIZE_WINDOW);
			for b in a + 1..window {
				let (i, j) = (idx[a], idx[b]);
				if members[j].size > members[i].size.max(1).saturating_mul(SIZE_BAND) {
					break; // sorted: everything further is further away
				}
				if uf.find(i) == uf.find(j) {
					continue;
				}
				// The owner gate is this bucket's own key now
				// idx holds only vectored members, so both answer
				let (va, vb) = (vecs[i].as_ref().unwrap(), vecs[j].as_ref().unwrap());
				if dot(va, vb) >= threshold {
					uf.union(i, j);
				}
			}
		}
	}

	// The components, cut back to owner-closed groups.
	//
	// Every rung's gate is pairwise, but union-find is transitive, and a
	// co-owned file bridges: anna's photo folds with one from a shared
	// album, the shared one folds with bob's, and the component names all
	// three — so anna's file would fold under a representative bob owns
	// and bob's under one anna owns. The gate exists precisely to forbid
	// that, so the cut happens here rather than in the caller.
	//
	// What leaves is, per owner, the members of a component that owner
	// can see — the *whole* component's share, not only the part
	// reachable through that owner's own edges. That is the simplest cut
	// that keeps the promise the gate is for: every member of an emitted
	// group shares that group's owner, so nobody is ever folded under a
	// representative they cannot see. It does let a fold's evidence run
	// through a bridge only its owners saw — but a shared album is
	// exactly that bridge, the ladder already folds transitively through
	// files a person *can* see, and the alternative (re-running every
	// rung once per owner) buys a narrower answer for a much larger bill.
	//
	// A member several people own therefore appears in each of their
	// groups; two owners whose share of one component is the same set
	// emit it once.
	let mut components: HashMap<usize, Vec<usize>> = HashMap::new();
	for i in 0..members.len() {
		let root = uf.find(i);
		components.entry(root).or_default().push(i);
	}
	let mut out: Vec<BTreeSet<String>> = Vec::new();
	for part in components.into_values() {
		if part.len() < 2 {
			continue;
		}
		// A household's people, never a corpus: this stays a handful
		let mut owners: BTreeSet<&str> = BTreeSet::new();
		for &i in &part {
			owners.extend(members[i].owners.iter().map(String::as_str));
		}
		for owner in owners {
			let group: BTreeSet<String> = part
				.iter()
				.filter(|&&i| members[i].owners.contains(owner))
				.map(|&i| members[i].b3.to_string())
				.collect();
			if group.len() >= 2 {
				out.push(group);
			}
		}
	}
	// Sorted whole rather than by first member alone: two owners' cuts of
	// one component can now start at the same file, and a total order is
	// what makes "deterministic" mean something. It refines the old one —
	// first member still decides first.
	out.sort();
	out.dedup();
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn stems_normalize_the_docs_shapes_and_nothing_more() {
		for (name, stem) in [
			("resume_final_v2.docx", "resume"),
			("Resume FINAL.docx", "resume"),
			("resume (1).docx", "resume"),
			("resume copy 2.docx", "resume"),
			("resume-draft.docx", "resume"),
			("resume.docx", "resume"),
			("IMG_1234.jpg", "img_1234"), // a counter is not a version
			("final.docx", "final"),      // a name that IS a marker stays
			(".hidden", ".hidden"),
			("no_ext_v3", "no_ext"),
		] {
			assert_eq!(norm_stem(name), stem, "{name}");
		}
		assert_ne!(norm_stem("IMG_1234.jpg"), norm_stem("IMG_1235.jpg"));
	}

	lazy_static! {
		/// One person's own corpus — every rung is owner-gated, so a
		/// fixture with nobody's name on it would never fold at all.
		static ref ANNA: BTreeSet<String> = ["anna".to_string()].into();
	}

	fn member<'a>(b3: &'a str, kind: &'a str, name: &'a str, size: u64) -> Member<'a> {
		Member {
			b3,
			kind,
			name,
			size,
			phash: None,
			owners: &ANNA,
		}
	}

	#[test]
	fn fourteen_renames_are_one_cluster_with_zero_model_calls() {
		let names: Vec<String> = (0..14)
			.map(|i| match i % 4 {
				0 => format!("resume_final_v{i}.docx"),
				1 => format!("resume ({i}).docx"),
				2 => "resume copy.docx".to_string(),
				_ => "Resume_FINAL.docx".to_string(),
			})
			.collect();
		let b3s: Vec<String> = (0..14).map(|i| format!("{i:02}").repeat(32)).collect();
		let members: Vec<Member> = (0..14)
			.map(|i| member(&b3s[i], "document", &names[i], 20_000 + i as u64))
			.collect();
		// The vector lookup answers nothing: rung 2 alone does this
		let groups = cluster(&members, |_| None, COSINE_THRESHOLD);
		assert_eq!(groups.len(), 1);
		assert_eq!(groups[0].len(), 14, "one family, fourteen renames");
	}

	#[test]
	fn embeddings_catch_the_renamed_re_export_and_respect_the_gates() {
		let b3: Vec<String> = (0..4).map(|i| format!("a{i}").repeat(32)).collect();
		let members = vec![
			// A document and its renamed re-export: no shared stem, close
			// sizes, near-identical vectors
			member(&b3[0], "text", "cv.txt", 10_000),
			member(&b3[1], "text", "resume-2021.txt", 11_000),
			// Same topic-space, different document
			member(&b3[2], "text", "notes.txt", 10_500),
			// A byte-twin vector in another kind: the gate must hold
			member(&b3[3], "document", "cv.pdf", 10_000),
		];
		let vecs: std::collections::HashMap<&str, Vec<f32>> = [
			(b3[0].as_str(), vec![1.0, 0.02, 0.0]),
			(b3[1].as_str(), vec![0.99, 0.05, 0.01]),
			(b3[2].as_str(), vec![0.1, 1.0, 0.3]),
			(b3[3].as_str(), vec![1.0, 0.02, 0.0]),
		]
		.into();
		let lookup = |b3: &str| vecs.get(b3).cloned();

		let groups = cluster(&members, lookup, COSINE_THRESHOLD);
		assert_eq!(groups.len(), 1, "{groups:?}");
		let expect: BTreeSet<String> = [b3[0].clone(), b3[1].clone()].into();
		assert_eq!(groups[0], expect, "the re-export found its original");

		// Below the threshold: no cluster
		let cold: std::collections::HashMap<&str, Vec<f32>> = [
			(b3[0].as_str(), vec![1.0, 0.0, 0.0]),
			(b3[1].as_str(), vec![0.6, 0.8, 0.0]), // cosine 0.6
		]
		.into();
		let groups = cluster(&members[..2], |b3| cold.get(b3).cloned(), COSINE_THRESHOLD);
		assert!(groups.is_empty(), "same topic is not the same document");

		// Outside the size band: never even compared
		let twins = [
			member(&b3[0], "text", "a.txt", 1_000),
			member(&b3[1], "text", "b.txt", 50_000),
		];
		let same = |_: &str| Some(vec![1.0, 0.0, 0.0]);
		assert!(cluster(&twins, same, COSINE_THRESHOLD).is_empty());
	}

	fn picture<'a>(
		b3: &'a str,
		name: &'a str,
		phash: u64,
		owners: &'a BTreeSet<String>,
	) -> Member<'a> {
		Member {
			b3,
			kind: "image",
			name,
			size: 4_000_000,
			phash: Some(phash),
			owners,
		}
	}

	/// **Seam 8's gate, half one**: a burst of twelve near-identical shots
	/// — one bit flipped each time, well under [`HAMMING_BITS`] — is one
	/// cluster, with no name, no size and no model in common to have
	/// caught it.
	#[test]
	fn a_burst_of_twelve_near_identical_shots_is_one_cluster() {
		let anna: BTreeSet<String> = ["anna".to_string()].into();
		let b3s: Vec<String> = (0..12).map(|i| format!("{i:02}").repeat(32)).collect();
		let members: Vec<Member> = (0..12)
			.map(|i| picture(&b3s[i], "burst.jpg", i as u64, &anna)) // i flipped low bits
			.collect();
		let groups = cluster(&members, |_| None, COSINE_THRESHOLD);
		assert_eq!(groups.len(), 1, "{groups:?}");
		assert_eq!(
			groups[0].len(),
			12,
			"one look would have covered all twelve"
		);
	}

	#[test]
	fn near_dup_pictures_never_fold_across_owners() {
		let anna: BTreeSet<String> = ["anna".to_string()].into();
		let bob: BTreeSet<String> = ["bob".to_string()].into();
		let (a1, b1) = ("a1".repeat(32), "b1".repeat(32));
		let members = vec![
			picture(&a1, "img1.jpg", 0, &anna),
			// Identical dHash, a different household member: dedup already
			// caught the one true exact match; a coincidence across owners
			// is never this rung's to fold
			picture(&b1, "img2.jpg", 0, &bob),
		];
		assert!(
			cluster(&members, |_| None, COSINE_THRESHOLD).is_empty(),
			"never fold across owners"
		);
	}

	fn named<'a>(
		b3: &'a str,
		name: &'a str,
		size: u64,
		owners: &'a BTreeSet<String>,
	) -> Member<'a> {
		Member {
			b3,
			kind: "image",
			name,
			size,
			phash: None,
			owners,
		}
	}

	/// Two cameras both emit `IMG_1234.jpg` and two people each own one.
	/// The stem rung keyed on `(kind, stem)` alone, so they came out one
	/// cluster — and a cluster folds to one timeline row and lends one
	/// look to the rest, which means one person's photo hidden behind a
	/// row the other owns, captioned with a picture they never took.
	/// Rung 0's gate is every rung's gate.
	#[test]
	fn two_owners_sharing_a_filename_are_never_one_cluster() {
		let anna: BTreeSet<String> = ["anna".to_string()].into();
		let bob: BTreeSet<String> = ["bob".to_string()].into();
		let (a1, b1) = ("a1".repeat(32), "b1".repeat(32));
		assert!(
			cluster(
				&[
					named(&a1, "IMG_1234.jpg", 3_000_000, &anna),
					named(&b1, "IMG_1234.jpg", 3_100_000, &bob),
				],
				|_| None,
				COSINE_THRESHOLD,
			)
			.is_empty(),
			"two cameras, one counter — not one document"
		);
		// …and one person's own two still fold, exactly as before
		assert_eq!(
			cluster(
				&[
					named(&a1, "IMG_1234.jpg", 3_000_000, &anna),
					named(&b1, "IMG_1234 copy.jpg", 3_100_000, &anna),
				],
				|_| None,
				COSINE_THRESHOLD,
			)
			.len(),
			1
		);
	}

	/// The embedding rung wears it too: a housemate's near-identical
	/// re-export is not this person's document.
	#[test]
	fn embeddings_never_fold_across_owners_either() {
		let anna: BTreeSet<String> = ["anna".to_string()].into();
		let bob: BTreeSet<String> = ["bob".to_string()].into();
		let (a1, b1) = ("a1".repeat(32), "b1".repeat(32));
		let same = |_: &str| Some(vec![1.0, 0.0, 0.0]);
		assert!(
			cluster(
				&[
					named(&a1, "cv.txt", 10_000, &anna),
					named(&b1, "resume.txt", 11_000, &bob),
				],
				same,
				COSINE_THRESHOLD,
			)
			.is_empty()
		);
	}

	#[test]
	fn a_hamming_distance_past_the_bit_budget_never_clusters() {
		let anna: BTreeSet<String> = ["anna".to_string()].into();
		let (c1, c2) = ("c1".repeat(32), "c2".repeat(32));
		let members = vec![
			picture(&c1, "a.jpg", 0, &anna),
			// Differs in 11 low bits — one past HAMMING_BITS
			picture(&c2, "b.jpg", 0b0111_1111_1111, &anna),
		];
		assert!(cluster(&members, |_| None, COSINE_THRESHOLD).is_empty());
	}

	/// The bridge the pairwise gate can't see on its own: anna's photo, a
	/// shared album's, and bob's, each pair inside the bit budget with
	/// its neighbour and anna's 16 bits from bob's. Every union is
	/// owner-gated and every union is right — but the component names all
	/// three, and a cluster folds to one timeline row lending one look,
	/// so anna's photo would sit behind a row bob owns. The cut is per
	/// owner: two groups, and neither one names a stranger.
	#[test]
	fn a_shared_album_never_bridges_two_strangers_into_one_group() {
		let anna: BTreeSet<String> = ["anna".to_string()].into();
		let bob: BTreeSet<String> = ["bob".to_string()].into();
		let both: BTreeSet<String> = ["anna".to_string(), "bob".to_string()].into();
		let (a, b, c) = ("a1".repeat(32), "b1".repeat(32), "c1".repeat(32));
		let members = vec![
			picture(&a, "hers.jpg", 0x0000, &anna),
			picture(&b, "ours.jpg", 0x00FF, &both),
			picture(&c, "his.jpg", 0xFFFF, &bob),
		];
		let groups = cluster(&members, |_| None, COSINE_THRESHOLD);
		assert_eq!(groups.len(), 2, "{groups:?}");
		assert_eq!(groups[0], [a.clone(), b.clone()].into(), "anna's share");
		assert_eq!(groups[1], [b.clone(), c.clone()].into(), "bob's share");
		// …and the promise itself, stated as the check it is
		for group in &groups {
			for x in group {
				for y in group {
					let ox = members.iter().find(|m| m.b3 == x.as_str()).unwrap().owners;
					let oy = members.iter().find(|m| m.b3 == y.as_str()).unwrap().owners;
					assert!(!ox.is_disjoint(oy), "{x} folded with {y}, nobody in common");
				}
			}
		}
	}

	/// The same promise over random households, where the bridges are
	/// accidental rather than constructed: no group anywhere names two
	/// files with nobody in common.
	#[test]
	fn no_group_ever_names_two_files_with_nobody_in_common() {
		let mut checked = 0;
		for n in [7, 31, 200, 2_000] {
			for seed in 0..4u64 {
				let c = corpus(seed * 31 + 7, n);
				let members = c.members();
				let lookup = |b3: &str| c.vectors.get(b3).cloned();
				for group in cluster(&members, lookup, COSINE_THRESHOLD) {
					let mut shared: Option<BTreeSet<String>> = None;
					for b3 in &group {
						let i = members.iter().position(|m| m.b3 == b3.as_str()).unwrap();
						let owners = &c.owners[i];
						shared = Some(match shared {
							None => owners.clone(),
							Some(so_far) => so_far.intersection(owners).cloned().collect(),
						});
					}
					assert!(
						shared.is_some_and(|s| !s.is_empty()),
						"n={n} seed={seed}: {group:?} shares nobody"
					);
					checked += 1;
				}
			}
		}
		println!("owner-closure held over {checked} groups");
		assert!(checked > 0, "the corpora folded nothing to check");
	}

	/// What [`SIZE_WINDOW`] costs, stated so it can never become an
	/// accident: a shelf of same-size notes where only the first and the
	/// last are re-exports of each other. Inside the window they still
	/// find each other; one candidate further apart and they never do.
	/// The trade is deliberate — a re-export sits *near* its original in
	/// size, and the alternative is minutes of a core on a corpus of
	/// uniformly small text.
	#[test]
	fn the_candidate_window_is_a_bound_and_not_only_a_band() {
		// Everyone gets their own axis, so the only pair above the
		// threshold is the one we plant: the last note repeats the first
		let twins_apart = |gap: usize| -> bool {
			let n = gap + 1;
			let b3: Vec<String> = (0..n).map(|i| format!("{i:06}").repeat(10)).collect();
			let names: Vec<String> = (0..n).map(|i| format!("note_{i}_x.txt")).collect();
			let members: Vec<Member> = (0..n)
				.map(|i| Member {
					b3: &b3[i],
					kind: "text",
					name: &names[i],
					size: 10_000,
					phash: None,
					owners: &ANNA,
				})
				.collect();
			let vecs: HashMap<String, Vec<f32>> = (0..n)
				.map(|i| {
					let mut v = vec![0.0; n];
					v[if i == n - 1 { 0 } else { i }] = 1.0;
					(b3[i].clone(), v)
				})
				.collect();
			let lookup = |b3: &str| vecs.get(b3).cloned();
			!cluster(&members, lookup, COSINE_THRESHOLD).is_empty()
		};
		assert!(
			twins_apart(SIZE_WINDOW),
			"inside the window, the pair folds"
		);
		assert!(
			!twins_apart(SIZE_WINDOW + 1),
			"one past it, the window is the bound — the documented trade"
		);
	}

	// ── the index, against the scan it replaced ────────────────────────

	/// Rung 0 as it stood: every pair of one owner's rasters, popcount
	/// and all. Kept because it is the property test's reference — the
	/// probe above is worth having only if it folds exactly this.
	fn hamming_rung_quadratic(members: &[Member], uf: &mut UnionFind) {
		let mut by_owner: HashMap<&str, Vec<usize>> = HashMap::new();
		for (i, m) in members.iter().enumerate() {
			if m.phash.is_none() {
				continue;
			}
			for owner in m.owners {
				by_owner.entry(owner.as_str()).or_default().push(i);
			}
		}
		for idx in by_owner.into_values() {
			for a in 0..idx.len() {
				for b in a + 1..idx.len() {
					let (i, j) = (idx[a], idx[b]);
					if uf.find(i) == uf.find(j) {
						continue;
					}
					let (Some(pi), Some(pj)) = (members[i].phash, members[j].phash) else {
						continue;
					};
					if (pi ^ pj).count_ones() <= HAMMING_BITS {
						uf.union(i, j);
					}
				}
			}
		}
	}

	/// SplitMix64 in nine lines. A corpus generator needs a stream of
	/// bits, not a dependency (`docs/smuni.md`'s refusal), and a seed is
	/// what makes a failing case reproducible.
	struct Rng(u64);
	impl Rng {
		fn bits(&mut self) -> u64 {
			self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
			let mut z = self.0;
			z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
			z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
			z ^ (z >> 31)
		}
		fn below(&mut self, n: usize) -> usize { (self.bits() % n as u64) as usize }
	}

	/// A household's worth of noise, owned so the [`Member`]s can borrow
	/// it: a few people with overlapping albums, a handful of scenes each
	/// re-shot with a random number of bits flipped (landing on both
	/// sides of [`HAMMING_BITS`]), names that sometimes share a stem,
	/// sizes that sometimes share a band, vectors for about half of it —
	/// and, now and then, a file nobody owns.
	struct Corpus {
		b3: Vec<String>,
		kind: Vec<&'static str>,
		name: Vec<String>,
		size: Vec<u64>,
		phash: Vec<Option<u64>>,
		owners: Vec<BTreeSet<String>>,
		vectors: HashMap<String, Vec<f32>>,
	}

	impl Corpus {
		fn members(&self) -> Vec<Member<'_>> {
			(0..self.b3.len())
				.map(|i| Member {
					b3: &self.b3[i],
					kind: self.kind[i],
					name: &self.name[i],
					size: self.size[i],
					phash: self.phash[i],
					owners: &self.owners[i],
				})
				.collect()
		}
	}

	fn corpus(seed: u64, n: usize) -> Corpus {
		let mut r = Rng(seed);
		let people = ["anna", "bob", "cleo", "dev"];
		let stems = ["resume", "notes", "img_1234", "trip", "scan"];
		let kinds = ["image", "text", "document"];
		let scenes: Vec<u64> = (0..6).map(|_| r.bits()).collect();
		let mut c = Corpus {
			b3: vec![],
			kind: vec![],
			name: vec![],
			size: vec![],
			phash: vec![],
			owners: vec![],
			vectors: HashMap::new(),
		};
		for i in 0..n {
			c.b3.push(format!("{i:06}").repeat(10));
			c.kind.push(kinds[r.below(kinds.len())]);
			let stem = stems[r.below(stems.len())];
			c.name.push(match r.below(4) {
				0 => format!("{stem}_final_v{}.docx", r.below(9)),
				1 => format!("{stem} ({}).docx", r.below(9)),
				2 => format!("{stem}_{i}.jpg"),
				_ => format!("{stem}.txt"),
			});
			c.size.push(match r.below(3) {
				0 => 10_000, // a crowd that shares one size exactly
				1 => 10_000 + r.below(4_000) as u64,
				_ => 1 + r.below(4_000_000) as u64,
			});
			c.phash.push(if r.below(3) == 0 {
				None
			} else {
				let mut h = scenes[r.below(scenes.len())];
				for _ in 0..r.below(17) {
					h ^= 1u64 << r.below(64);
				}
				Some(h)
			});
			let mut owners = BTreeSet::new();
			for _ in 0..1 + r.below(2) {
				owners.insert(people[r.below(people.len())].to_string());
			}
			if r.below(20) == 0 {
				owners.clear(); // nobody's file folds with nothing
			}
			c.owners.push(owners);
			if r.below(2) == 0 {
				let base = r.below(8);
				let v: Vec<f32> = (0..8)
					.map(|d| {
						let core = if d == base { 6.0 } else { 0.0 };
						let noise = (r.below(200) as f32 - 100.0) / 100.0;
						if r.below(30) == 0 { 0.0 } else { core + noise }
					})
					.collect();
				c.vectors.insert(c.b3[i].clone(), v);
			}
		}
		c
	}

	/// The gate on [`hamming_rung`]: the index and the scan it replaced
	/// fold the same corpus into the same groups — not similar, *equal*.
	/// Random households, overlapping albums, scenes re-shot with noise
	/// on both sides of the bit budget, sizes 0 through 2000. Every other
	/// rung is literally the same code in both runs, so a difference here
	/// can only be rung 0's.
	#[test]
	fn the_multi_index_probe_folds_exactly_what_the_pair_scan_folds() {
		let mut folded = 0;
		for n in [0, 1, 2, 3, 7, 31, 200, 2_000] {
			for seed in 0..6u64 {
				let c = corpus(seed * 977 + n as u64, n);
				let members = c.members();
				let lookup = |b3: &str| c.vectors.get(b3).cloned();
				let fast = ladder(&members, &lookup, COSINE_THRESHOLD, hamming_rung);
				let slow = ladder(&members, &lookup, COSINE_THRESHOLD, hamming_rung_quadratic);
				assert_eq!(fast, slow, "n={n} seed={seed}");
				folded += fast.len();
			}
		}
		assert!(folded > 0, "the corpora never folded anything to compare");
	}

	/// Rung 0's number for the record (the plan's scale model puts one
	/// owner at ~150k rasters). 20k here so a debug build stays a test
	/// and not a coffee break — the pair scan this replaced is 2e8
	/// comparisons at *this* size, and 1.1e10 at the model's.
	#[test]
	fn twenty_thousand_rasters_cluster_in_about_a_blink() {
		let n = 20_000;
		let mut r = Rng(0x5EED);
		let scenes: Vec<u64> = (0..n / 8).map(|_| r.bits()).collect();
		let b3: Vec<String> = (0..n).map(|i| format!("{i:06}").repeat(10)).collect();
		let names: Vec<String> = (0..n).map(|i| format!("img_{i}.jpg")).collect();
		let phash: Vec<Option<u64>> = (0..n)
			.map(|_| {
				let mut h = scenes[r.below(scenes.len())];
				for _ in 0..r.below(9) {
					h ^= 1u64 << r.below(64);
				}
				Some(h)
			})
			.collect();
		let members: Vec<Member> = (0..n)
			.map(|i| Member {
				b3: &b3[i],
				kind: "image",
				name: &names[i],
				size: 4_000_000,
				phash: phash[i],
				owners: &ANNA,
			})
			.collect();
		let start = std::time::Instant::now();
		let groups = cluster(&members, |_| None, COSINE_THRESHOLD);
		let took = start.elapsed();
		let start = std::time::Instant::now();
		let same = ladder(&members, |_| None, COSINE_THRESHOLD, hamming_rung_quadratic);
		let scan = start.elapsed();
		println!(
			"cluster: {n} rasters over {} scenes, one owner — {took:?} \
			 ({} groups); the pair scan: {scan:?}",
			scenes.len(),
			groups.len()
		);
		assert_eq!(groups, same, "the same folds, both ways");
		assert!(!groups.is_empty(), "a re-shot scene should fold");
		// Loose on purpose: this is a number for the record, not a
		// threshold. The shape it guards is "seconds, not minutes".
		assert!(took.as_secs() < 60, "rung 0 took {took:?}");
	}
}
