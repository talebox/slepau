//! The near-dup ladder (`docs/smuni.md`; `docs/lanli.md`, "Evidence"/seam
//! 8), cheapest rung first:
//!
//! 0. **Hamming near-dup pictures** — a burst, a retake, a resave: same
//!    owner, different bytes, dHashes a few bits apart ([`Member::phash`],
//!    which the caller's prober states). Catches what neither rung below
//!    can: two photos never share a name and are rarely close in size,
//!    but a burst's frames are visually identical. Free, no model, gated
//!    to pairs sharing an owner so two households' unrelated photos never
//!    fold into one.
//! 1. **Exact dup** — already solved before this call: same hash, one row.
//! 2. **Name-stem clustering** — free, deterministic: normalize the stem
//!    (strip `_final`, `_v2`, `(1)`, `copy`, case), group within kind.
//!    This alone catches `resume_final_v2.docx` × 14 literal renames —
//!    no model, no vectors, and it works on a box that never loaded one.
//! 3. **Embedding near-dup** — same document re-exported, re-saved:
//!    different bytes, same meaning. Cosine over candidates gated to the
//!    same kind and similar sizes, threshold + union-find. Candidates are
//!    a size-sorted sliding window, so the scan never goes quadratic on
//!    the whole corpus.
//!
//! **Every rung shares one owner gate**: two members only ever fold when
//! they share an owner. A cluster folds to one row on the timeline and
//! lends its representative's look to the rest, so a cluster spanning
//! two people would hide one's photo behind a row the other owns and
//! caption it with a picture they never took.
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

/// Two same-kind, similar-sized files are one document when their
/// embeddings agree this hard. MiniLM-class text vectors put true
/// re-exports well above it and mere same-topic documents below.
pub const COSINE_THRESHOLD: f32 = 0.92;

/// The candidate gate's size band: pairs are only compared while the
/// bigger is at most twice the smaller — a re-export moves size a little,
/// a different document usually a lot.
pub const SIZE_BAND: u64 = 2;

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

/// The whole ladder: the Hamming rung over pictures always, rung 2
/// (stems) always, rung 3 (cosine) wherever `vector` answers. Returns
/// groups of ≥ 2 members, deterministically ordered.
pub fn cluster(
	members: &[Member],
	vector: impl Fn(&str) -> Option<Vec<f32>>,
	threshold: f32,
) -> Vec<BTreeSet<String>> {
	let mut uf = UnionFind::new(members.len());

	// Rung 0: same owner, dHashes close — a burst, a retake, a resave.
	// Bucketed by owner first: both the correctness gate (never fold
	// across owners) and the whole of this rung's performance budget —
	// the comparison is quadratic in one owner's own raster count, never
	// the household's.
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

	// Rung 3: same kind, sizes within the band, embeddings agree. A pair
	// where either side has no vector can never fold here — and mid-ingest
	// that is most members — so the candidate lists carry only members
	// whose vector answers, each fetched once (the worst case the lazy
	// fetch already paid). Vectors are normalized on the way in: cosine of
	// raw vectors is dot of unit ones, so the pair loop pays one
	// multiply-add per lane and recomputes no norms. A zero vector has no
	// unit and is similar to nothing (the cosine's own rule), so it stays
	// out with the vectorless.
	let mut vecs: Vec<Option<Vec<f32>>> = Vec::with_capacity(members.len());
	let mut by_kind: HashMap<&str, Vec<usize>> = HashMap::new();
	for (i, m) in members.iter().enumerate() {
		let v = vector(m.b3).and_then(|mut v| normalize(&mut v).then_some(v));
		if v.is_some() {
			by_kind.entry(m.kind).or_default().push(i);
		}
		vecs.push(v);
	}
	for (_, mut idx) in by_kind {
		idx.sort_by_key(|i| (members[*i].size, members[*i].b3));
		for a in 0..idx.len() {
			for b in a + 1..idx.len() {
				let (i, j) = (idx[a], idx[b]);
				if members[j].size > members[i].size.max(1).saturating_mul(SIZE_BAND) {
					break; // sorted: everything further is further away
				}
				if uf.find(i) == uf.find(j) {
					continue;
				}
				// The same owner gate every other rung wears
				if members[i].owners.is_disjoint(members[j].owners) {
					continue;
				}
				// idx holds only vectored members, so both answer
				let (va, vb) = (vecs[i].as_ref().unwrap(), vecs[j].as_ref().unwrap());
				if dot(va, vb) >= threshold {
					uf.union(i, j);
				}
			}
		}
	}

	// Groups of two or more, in a stable order
	let mut groups: HashMap<usize, BTreeSet<String>> = HashMap::new();
	for i in 0..members.len() {
		let root = uf.find(i);
		groups
			.entry(root)
			.or_default()
			.insert(members[i].b3.to_string());
	}
	let mut out: Vec<BTreeSet<String>> =
		groups.into_values().filter(|g| g.len() >= 2).collect();
	out.sort_by(|a, b| a.first().cmp(&b.first()));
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
}
