//! Tier 3's near-dup ladder (`docs/lanli.md`, "Tier 3"), cheapest rung
//! first:
//!
//! 1. **Exact dup** — already solved: same hash, one `facts` row.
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
//! Pure — the vector lookup comes in as a closure, so the whole ladder is
//! testable with fixture vectors and no file, no model, no service.

use std::collections::{BTreeSet, HashMap};

use lazy_static::lazy_static;
use regex::Regex;

use crate::vectors::cosine;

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

/// One clusterable content — a projection of a `facts` row.
pub struct Member<'a> {
	pub b3: &'a str,
	pub kind: &'a str,
	pub name: &'a str,
	pub size: u64,
}

struct UnionFind(Vec<usize>);
impl UnionFind {
	fn new(n: usize) -> Self { Self((0..n).collect()) }
	fn find(&mut self, i: usize) -> usize {
		if self.0[i] != i {
			let root = self.find(self.0[i]);
			self.0[i] = root;
		}
		self.0[i]
	}
	fn union(&mut self, a: usize, b: usize) {
		let (a, b) = (self.find(a), self.find(b));
		if a != b {
			self.0[a.max(b)] = a.min(b);
		}
	}
}

/// The whole ladder: rung 2 (stems) always, rung 3 (cosine) wherever
/// `vector` answers. Returns groups of ≥ 2 members, deterministically
/// ordered.
pub fn cluster(
	members: &[Member],
	vector: impl Fn(&str) -> Option<Vec<f32>>,
	threshold: f32,
) -> Vec<BTreeSet<String>> {
	let mut uf = UnionFind::new(members.len());

	// Rung 2: same kind, same normalized stem — free
	let mut by_stem: HashMap<(&str, String), usize> = HashMap::new();
	for (i, m) in members.iter().enumerate() {
		let stem = norm_stem(m.name);
		if stem.is_empty() {
			continue;
		}
		match by_stem.entry((m.kind, stem)) {
			std::collections::hash_map::Entry::Occupied(first) => uf.union(*first.get(), i),
			std::collections::hash_map::Entry::Vacant(slot) => {
				slot.insert(i);
			},
		}
	}

	// Rung 3: same kind, sizes within the band, embeddings agree.
	// Vectors are fetched once per member, lazily — most members have
	// none and cost nothing.
	let mut vecs: Vec<Option<Option<Vec<f32>>>> = vec![None; members.len()];
	let mut vec_of = |i: usize, vecs: &mut Vec<Option<Option<Vec<f32>>>>| -> bool {
		if vecs[i].is_none() {
			vecs[i] = Some(vector(members[i].b3));
		}
		vecs[i].as_ref().unwrap().is_some()
	};
	let mut by_kind: HashMap<&str, Vec<usize>> = HashMap::new();
	for (i, m) in members.iter().enumerate() {
		by_kind.entry(m.kind).or_default().push(i);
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
				if !vec_of(i, &mut vecs) || !vec_of(j, &mut vecs) {
					continue;
				}
				let (va, vb) = (
					vecs[i].as_ref().unwrap().as_ref().unwrap(),
					vecs[j].as_ref().unwrap().as_ref().unwrap(),
				);
				if cosine(va, vb) >= threshold {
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

	fn member<'a>(b3: &'a str, kind: &'a str, name: &'a str, size: u64) -> Member<'a> {
		Member {
			b3,
			kind,
			name,
			size,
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
}
