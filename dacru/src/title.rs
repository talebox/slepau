//! Line 1 is canon; this module is the only place dacru reads or writes
//! it. The pattern is the server's own — `env!("REGEX_TITLE")`, the same
//! compile-time source `common::utils::REGEX_TITLE` reads — so what
//! parses here parses there, by construction.
//!
//! `standardize` is a twin of `common::utils::standardize` (dacru
//! deliberately doesn't link the services' crate); a dev-dependency test
//! pins the two together so they can't drift.

use std::sync::OnceLock;

use regex::Regex;

fn regex_title() -> &'static Regex {
	static RE: OnceLock<Regex> = OnceLock::new();
	RE.get_or_init(|| Regex::new(env!("REGEX_TITLE")).unwrap())
}

/// What line 1 says, when it parses
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line1 {
	pub title: String,
	/// Parent ids in text order — line 1 is text, not a set
	pub parents: Vec<String>,
}

/// Chunk's own extraction: title from group 1, parents from group 2.
pub fn parse(value: &str) -> Option<Line1> {
	let captures = regex_title().captures(value)?;
	let title = captures.get(1)?.as_str().trim().to_string();
	let parents = captures
		.get(2)
		.map(|m| {
			m.as_str()
				.split(',')
				.map(str::trim)
				.filter(|v| !v.is_empty())
				.map(String::from)
				.collect()
		})
		.unwrap_or_default();
	Some(Line1 { title, parents })
}

/// Rebuilds line 1 from its parts, exactly the shape the tidier keeps.
fn line(title: &str, parents: &[String]) -> String {
	if parents.is_empty() {
		format!("# {title}\n")
	} else {
		format!("# {title} -> {}\n", parents.join(", "))
	}
}

/// Replaces line 1 wholesale, keeping the rest of the value byte for
/// byte. `None` when the value has no parseable line 1 to replace.
fn splice(value: &str, title: &str, parents: &[String]) -> Option<String> {
	let m = regex_title().captures(value)?.get(0)?;
	let mut out = String::with_capacity(value.len() + 32);
	out.push_str(&value[..m.start()]);
	out.push_str(&line(title, parents));
	out.push_str(&value[m.end()..]);
	Some(out)
}

/// A title edit: the rename gesture, written into the text.
pub fn set_title(value: &str, title: &str) -> Option<String> {
	let l1 = parse(value)?;
	splice(value, title, &l1.parents)
}

/// Adds a parent edge, keeping the ones already named. A no-op when the
/// edge is already there.
pub fn add_parent(value: &str, id: &str) -> Option<String> {
	let l1 = parse(value)?;
	if l1.parents.iter().any(|p| p == id) {
		return Some(value.to_string());
	}
	let mut parents = l1.parents;
	parents.push(id.to_string());
	splice(value, &l1.title, &parents)
}

/// Drops one parent edge; the others keep their text order.
pub fn drop_parent(value: &str, id: &str) -> Option<String> {
	let l1 = parse(value)?;
	let parents: Vec<String> = l1.parents.into_iter().filter(|p| p != id).collect();
	splice(value, &l1.title, &parents)
}

/// Filename → title inference, at birth only: underscores → spaces, runs
/// collapsed, sentence case. `hello_4` → `Hello 4`.
pub fn seed(stem: &str) -> String {
	let words: Vec<&str> = stem
		.split(['_', ' ', '-'])
		.filter(|w| !w.is_empty())
		.collect();
	let joined = words.join(" ");
	let mut chars = joined.chars();
	match chars.next() {
		Some(first) => first.to_uppercase().chain(chars).collect(),
		None => String::new(),
	}
}

/// The seeded birth value for a `touch`ed file: line 1 from the name,
/// plus the parent the directory implies. Empty when the name seeds no
/// parseable title (then the file simply stays a draft).
pub fn seed_value(stem: &str, parent: Option<&str>) -> String {
	let title = seed(stem);
	if title.is_empty() {
		return String::new();
	}
	let parents: Vec<String> = parent.map(|p| vec![p.to_string()]).unwrap_or_default();
	let value = line(&title, &parents);
	// Only a seed that chunk will actually accept is worth writing
	if parse(&value).is_none() {
		return String::new();
	}
	value
}

/// `common::utils::standardize`'s twin — pinned to it by a test below,
/// because the filename *is* the ref and two vocabularies would be a bug.
pub fn standardize(v: &str) -> String {
	use unicode_normalization::UnicodeNormalization;
	let mut out = String::with_capacity(v.len());
	for c in v.trim().nfc().flat_map(char::to_lowercase) {
		match c {
			'-' | ' ' | '_' => {
				if !out.ends_with('_') {
					out.push('_');
				}
			},
			c if c.is_alphanumeric() => out.push(c),
			_ => {},
		}
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parse_reads_what_chunk_reads() {
		assert_eq!(
			parse("# Trip -> losab_barub, fasib_gonad\n\nBody\n"),
			Some(Line1 {
				title: "Trip".into(),
				parents: vec!["losab_barub".into(), "fasib_gonad".into()],
			})
		);
		assert_eq!(
			parse("# E-mail drafts\nBody\n"),
			Some(Line1 {
				title: "E-mail drafts".into(),
				parents: vec![],
			})
		);
		// No title, no note — the materialize gate
		assert_eq!(parse("no heading\n"), None);
		assert_eq!(parse(""), None);
		assert_eq!(
			parse("# Trip -> hello\n"),
			None,
			"parents must be proquints"
		);
	}

	#[test]
	fn line1_edits_keep_the_body_byte_for_byte() {
		let v = "# Trip -> losab_barub\n\nPack socks\n";
		assert_eq!(
			set_title(v, "Cabin trip").as_deref(),
			Some("# Cabin trip -> losab_barub\n\nPack socks\n")
		);
		assert_eq!(
			add_parent(v, "fasib_gonad").as_deref(),
			Some("# Trip -> losab_barub, fasib_gonad\n\nPack socks\n")
		);
		assert_eq!(
			drop_parent(v, "losab_barub").as_deref(),
			Some("# Trip\n\nPack socks\n")
		);
		// Dropping the absent and adding the present are no-ops
		assert_eq!(drop_parent(v, "fasib_gonad").as_deref(), Some(v));
		assert_eq!(add_parent(v, "losab_barub").as_deref(), Some(v));
	}

	#[test]
	fn seeding_infers_a_title_exactly_once_shapes() {
		assert_eq!(seed("hello_4"), "Hello 4");
		assert_eq!(seed("trip__notes"), "Trip notes");
		assert_eq!(seed("trip"), "Trip");
		assert_eq!(seed(""), "");
		assert_eq!(
			seed_value("hello_4", Some("losab_barub")),
			"# Hello 4 -> losab_barub\n"
		);
		assert_eq!(seed_value("trip", None), "# Trip\n");
		// A name that seeds nothing chunk would take stays a draft
		assert_eq!(seed_value("", None), "");
	}

	#[test]
	fn standardize_matches_the_servers_vocabulary() {
		for v in [
			"Groceries",
			"E-mail drafts",
			"2024-08 log",
			"Café résumé",
			"日記",
			"  Trip  Notes ",
			"A - B",
			"",
			"---",
		] {
			assert_eq!(
				standardize(v),
				common::utils::standardize(v),
				"the twins drifted on {v:?}"
			);
		}
	}
}
