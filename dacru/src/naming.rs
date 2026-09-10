//! The clash rule, once — for notes and for photos.
//!
//! Two rooms had grown their own copy of the same three ideas (D3): cut a
//! name to fit, suffix a loser, and remember who won so the answer doesn't
//! move under a reader's feet. `names.rs` (notes) suffixed by appending;
//! `kurji.rs` (the dock) suffixed before the extension so a file still
//! says what kind of file it is; the views tier numbered its clashes `_2`,
//! `_3`, which is right for two photos that genuinely share a timestamp.
//! All three are here, as one function with a mode rather than three
//! functions with one shape each.
//!
//! The rule from `docs/dacru.md` that matters most is the last one:
//! **the incumbent keeps the clean name.** A name that resolves to a note
//! today keeps resolving to that note tomorrow, and the arrival wears the
//! suffix — otherwise an editor's next save writes into the wrong file.
//! [`Claims`] is what remembers that, per directory, and it is fed
//! **created-ascending** so the answer is the same after a remount as
//! before one: the earliest-created holder wins, and "earliest" does not
//! depend on the order a wire happened to hand rows over.

use std::{
	collections::{HashMap, HashSet},
	hash::Hash,
};

/// Longest name, in bytes. Filesystems cap at 255; a suffixed clash still
/// has to fit under this after the suffix goes on.
pub const NAME_CAP: usize = 200;

/// How a clash is spelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
	/// `trip_babab_dabab` — the suffix appended. The notes room's shape:
	/// a stem, and the `.md` goes on above this module.
	Plain,
	/// `lake_babab_dabab.jpg` — the suffix before the extension, so the
	/// name still says what kind of file it is. The dock's shape.
	Ext,
	/// `lake_2.jpg`, `lake_3.jpg` — a plain number, for members that
	/// genuinely share a name: two different photos can honestly carry the
	/// same timestamp, and a number says that plainer than a proquint.
	Numbered,
}

/// `<base>_<id>`, cut so the whole name still fits under [`NAME_CAP`] —
/// the base gives way, never the id, because the id is what makes the
/// name unique in the first place.
///
/// `ext_aware` puts the suffix before the extension (the dock's shape);
/// without it the suffix is appended (the notes room's shape).
pub fn suffixed(base: &str, id: &str, ext_aware: bool) -> String {
	if !ext_aware {
		let room = NAME_CAP.saturating_sub(id.len() + 1);
		return format!("{}_{id}", truncate_bytes(base, room));
	}
	// A record nobody named is already called by its id; suffixing that
	// would only say the id twice.
	if base == id {
		return base.to_string();
	}
	let full = match base.rsplit_once('.') {
		Some((stem, ext)) if !stem.is_empty() => format!("{stem}_{id}.{ext}"),
		_ => format!("{base}_{id}"),
	};
	if full.len() <= NAME_CAP {
		return full;
	}
	match base.rsplit_once('.') {
		Some((stem, ext)) if !stem.is_empty() => {
			let room = NAME_CAP.saturating_sub(id.len() + ext.len() + 2);
			format!("{}_{id}.{ext}", truncate_bytes(stem, room))
		},
		_ => format!(
			"{}_{id}",
			truncate_bytes(base, NAME_CAP.saturating_sub(id.len() + 1))
		),
	}
}

/// The longest prefix of `name` that fits in `cap` bytes without cutting a
/// character in half — a name is bytes to the kernel and characters to the
/// reader, and half a character is neither.
pub fn truncate_bytes(name: &str, cap: usize) -> &str {
	if name.len() <= cap {
		return name;
	}
	let mut end = cap;
	while end > 0 && !name.is_char_boundary(end) {
		end -= 1;
	}
	&name[..end]
}

/// Who holds each clean name, per directory.
///
/// `D` is however the caller names a directory — an id, an inode, an enum.
/// Nothing here touches a filesystem or a wire: it is a table and two
/// rules.
#[derive(Debug)]
pub struct Claims<D> {
	/// `(dir, clean name)` → the id that holds it
	held: HashMap<(D, String), String>,
	/// `(dir, name)` → spoken for, clean or suffixed. What [`Mode::Numbered`]
	/// counts past.
	taken: HashSet<(D, String)>,
}

impl<D> Default for Claims<D> {
	fn default() -> Self {
		Self {
			held: HashMap::new(),
			taken: HashSet::new(),
		}
	}
}

impl<D: Clone + Eq + Hash> Claims<D> {
	pub fn new() -> Self { Self::default() }

	/// The name `id` wears in `dir`, given everyone already placed there.
	///
	/// **Feed members created-ascending.** The first caller for a base
	/// takes it and keeps it; every later one wears a suffix. That is what
	/// makes the answer survive a remount: the order is the notes' own
	/// creation order, not the order a listing arrived in.
	pub fn place(&mut self, dir: &D, base: &str, id: &str, mode: Mode) -> String {
		let key = (dir.clone(), base.to_string());
		match self.held.get(&key) {
			// Unclaimed, or claimed by this very id: the clean name
			None => {
				self.held.insert(key.clone(), id.to_string());
				self.taken.insert(key);
				base.to_string()
			},
			Some(holder) if holder == id => base.to_string(),
			Some(_) => {
				let name = match mode {
					Mode::Plain => suffixed(base, id, false),
					Mode::Ext => suffixed(base, id, true),
					Mode::Numbered => {
						let mut n: u32 = 2;
						loop {
							let candidate = suffixed(base, &n.to_string(), true);
							if !self.taken.contains(&(dir.clone(), candidate.clone())) {
								break candidate;
							}
							n += 1;
						}
					},
				};
				self.taken.insert((dir.clone(), name.clone()));
				name
			},
		}
	}

	/// Assigns one directory's whole membership at once — `(id, base)`
	/// pairs, **created-ascending** — and returns `(id, name)`.
	///
	/// The difference from calling [`place`](Self::place) in a loop is that
	/// this frees a claim whose holder is no longer here: a note that was
	/// deleted, reparented or retitled stops holding a name it can't use,
	/// and the name goes back to whoever is now earliest. A claim held by
	/// somebody still in the listing is untouched, which is the incumbency
	/// promise.
	pub fn relist(
		&mut self,
		dir: &D,
		members: &[(String, String)],
		mode: Mode,
	) -> Vec<(String, String)> {
		// One dir at a time: this listing is the whole truth about it
		self.taken.retain(|(at, _)| at != dir);
		self.held.retain(|(at, base), holder| {
			at != dir
				|| members
					.iter()
					.any(|(id, b)| id.as_str() == holder.as_str() && b == base)
		});
		let mut out = Vec::with_capacity(members.len());
		// Incumbents first, in the order given, so a holder still present
		// keeps its base before any arrival can take it
		for (id, base) in members {
			if self.held.get(&(dir.clone(), base.clone())) == Some(id) {
				self.taken.insert((dir.clone(), base.clone()));
			}
		}
		for (id, base) in members {
			let name = self.place(dir, base, id, mode);
			out.push((id.clone(), name));
		}
		out
	}

	/// Who holds `base` in `dir` — the question a room asks when it wants
	/// to know whether a name is still its own.
	pub fn holder(&self, dir: &D, base: &str) -> Option<&str> {
		self
			.held
			.get(&(dir.clone(), base.to_string()))
			.map(|id| id.as_str())
	}

	/// Forgets one directory entirely — a room that no longer holds it.
	pub fn forget(&mut self, dir: &D) {
		self.held.retain(|(at, _), _| at != dir);
		self.taken.retain(|(at, _)| at != dir);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_suffix_goes_before_the_extension_only_when_asked() {
		assert_eq!(
			suffixed("lake.jpg", "babab_dabab", true),
			"lake_babab_dabab.jpg"
		);
		assert_eq!(
			suffixed("lake.jpg", "babab_dabab", false),
			"lake.jpg_babab_dabab"
		);
		// No extension, either way
		assert_eq!(suffixed("trip", "bbbbb", true), "trip_bbbbb");
		assert_eq!(suffixed("trip", "bbbbb", false), "trip_bbbbb");
		// A dot-name has no stem to suffix, so the name takes it whole
		assert_eq!(suffixed(".env", "bbbbb", true), ".env_bbbbb");
		// A record already called by its id doesn't say it twice
		assert_eq!(suffixed("babab_dabab", "babab_dabab", true), "babab_dabab");
	}

	#[test]
	fn a_suffixed_name_still_fits_and_the_id_never_gives_way() {
		let long = "a".repeat(300);
		let plain = suffixed(&long, "bbbbb", false);
		assert!(plain.len() <= NAME_CAP);
		assert!(plain.ends_with("_bbbbb"));
		let with_ext = suffixed(&format!("{long}.jpg"), "bbbbb", true);
		assert!(with_ext.len() <= NAME_CAP, "{}", with_ext.len());
		assert!(with_ext.ends_with("_bbbbb.jpg"));
	}

	#[test]
	fn truncation_lands_on_char_boundaries() {
		let v = format!("{}é", "x".repeat(9));
		assert_eq!(truncate_bytes(&v, 10), "x".repeat(9));
		assert_eq!(truncate_bytes("short", 10), "short");
	}

	#[test]
	fn the_earliest_holder_keeps_the_clean_name() {
		let mut c: Claims<u64> = Claims::new();
		// Created-ascending: aaaaa first
		assert_eq!(c.place(&1, "lake.jpg", "aaaaa", Mode::Ext), "lake.jpg");
		assert_eq!(
			c.place(&1, "lake.jpg", "bbbbb", Mode::Ext),
			"lake_bbbbb.jpg"
		);
		// And asking again doesn't move it
		assert_eq!(c.place(&1, "lake.jpg", "aaaaa", Mode::Ext), "lake.jpg");
		// Another dir is another namespace
		assert_eq!(c.place(&2, "lake.jpg", "bbbbb", Mode::Ext), "lake.jpg");
	}

	#[test]
	fn same_named_members_can_take_plain_numbers() {
		let mut c: Claims<u64> = Claims::new();
		assert_eq!(
			c.place(&1, "2019-07-04.jpg", "a", Mode::Numbered),
			"2019-07-04.jpg"
		);
		assert_eq!(
			c.place(&1, "2019-07-04.jpg", "b", Mode::Numbered),
			"2019-07-04_2.jpg"
		);
		assert_eq!(
			c.place(&1, "2019-07-04.jpg", "c", Mode::Numbered),
			"2019-07-04_3.jpg"
		);
	}

	/// The remount promise: the same members in the same created order give
	/// the same names, and a re-listing that arrives in a different order
	/// does not shuffle them.
	#[test]
	fn a_relisting_keeps_every_name_where_it_was() {
		let mut c: Claims<u64> = Claims::new();
		let members = [
			("aaaaa".to_string(), "lake.jpg".to_string()),
			("bbbbb".to_string(), "lake.jpg".to_string()),
		];
		let first = c.relist(&1, &members, Mode::Ext);
		assert_eq!(first[0].1, "lake.jpg");
		assert_eq!(first[1].1, "lake_bbbbb.jpg");
		let again = c.relist(&1, &members, Mode::Ext);
		assert_eq!(again, first);
	}

	#[test]
	fn a_departed_holder_frees_the_name() {
		let mut c: Claims<u64> = Claims::new();
		let both = [
			("aaaaa".to_string(), "lake.jpg".to_string()),
			("bbbbb".to_string(), "lake.jpg".to_string()),
		];
		c.relist(&1, &both, Mode::Ext);
		// aaaaa is gone; bbbbb is now the earliest one here
		let left = [("bbbbb".to_string(), "lake.jpg".to_string())];
		assert_eq!(c.relist(&1, &left, Mode::Ext)[0].1, "lake.jpg");
		assert_eq!(c.holder(&1, "lake.jpg"), Some("bbbbb"));
		c.forget(&1);
		assert_eq!(c.holder(&1, "lake.jpg"), None);
	}
}
