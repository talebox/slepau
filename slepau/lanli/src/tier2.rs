//! Tier 2 — directory-listing classification (`docs/lanli.md`, "Tier 2").
//!
//! The funnel's tuning: the unit of intuition is the directory. One model
//! call labels a whole ambiguous subtree; a few thousand calls cover what
//! two million files could never be individually judged for.
//!
//! The contract, versioned as part of every cache key:
//!
//! - **In:** the directory's relative path and a listing — child names,
//!   sizes, dates, subdirectory count — sampled deterministically to
//!   [`LISTING_CAP`] entries (first N, name-sorted). **Never contents.**
//! - **Out:** strict JSON — `{ label, confidence, reason, date_range? }`.
//! - **Cached by** blake3([`PROMPT_VERSION`] ‖ canonical listing): same
//!   dir content on a second machine is the same listing is a cache hit,
//!   zero tokens. A judgment is invalidated by its input changing, never
//!   by time — and bumping the version invalidates the lot at once.
//!
//! Everything here is pure (canonicalization, hashing, parsing); the HTTP
//! half lives in [`crate::pass`], where the budget is spent.

use serde_json::{Value, json};

use crate::{
	db::{DirInfo, Judgment},
	rules::civil_ymd,
};

/// The prompt contract's version — the cache key's first half. Changing a
/// word of [`SYSTEM_PROMPT`] or the listing's shape must bump this, so old
/// judgments go stale instead of quietly mixing vintages.
pub const PROMPT_VERSION: &str = "lanli-tier2-v2";

/// The doc's ~200 entries, deterministically the first N sorted by name.
pub const LISTING_CAP: usize = 200;

/// How long a refusal (malformed model output) stays cached before the
/// question may be asked again: long enough that one bad reply isn't
/// re-asked every sweep, short enough that a flaky model gets another go.
pub const REFUSAL_TTL_SECS: u64 = 3600;

/// The confidence gate: at or above, the judgment renders as a `label/…`
/// facet; below, it stays cached evidence for the tiers that come later.
pub const LABEL_CONFIDENCE: f64 = 0.6;

/// The system prompt, verbatim — part of the contract [`PROMPT_VERSION`]
/// versions.
pub const SYSTEM_PROMPT: &str = "\
You are a household archive's librarian. You will be shown one directory \
listing: its path, child names, sizes, dates and subdirectory count - \
never file contents. Say what this directory holds by calling \
judge_directory.";

/// The one tool tier 2 hands the model — the reply's shape, typed by the
/// box. Part of the contract [`PROMPT_VERSION`] versions.
pub fn tool() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "judge_directory",
			"description": "Say what this directory holds.",
			"parameters": {
				"type": "object",
				"properties": {
					"label": {
						"type": "string",
						"description": "A short tree path fragment, e.g. home/apartment-2021.",
					},
					"confidence": { "type": "number", "description": "0 to 1." },
					"reason": {
						"type": "string",
						"description": "One short sentence a person can read in an inbox.",
					},
					"date_range": {
						"type": "array",
						"items": { "type": "string" },
						"description": "[\"YYYY-MM\", \"YYYY-MM\"], only when the dates clearly bound the directory's period.",
					},
				},
				"required": ["label", "confidence", "reason"],
			},
		},
	})
}

/// The exact text the model sees (and the second half of the cache key):
///
/// ```text
/// dir: hosts/anna-old-laptop/Documents/stuff
/// subdirs: 2
/// files: 214
/// Mietvertrag.pdf\t48213\t2021-03-02
/// photos/\t-\t-
/// ```
///
/// Entries arrive name-sorted from the sweep; the cap is re-applied here
/// so the text is deterministic no matter who built the [`DirInfo`].
pub fn canonical_listing(path: &str, dir: &DirInfo) -> String {
	let mut out = format!(
		"dir: {path}\nsubdirs: {}\nfiles: {}\n",
		dir.subdirs, dir.total_files
	);
	let mut entries: Vec<_> = dir.entries.iter().collect();
	entries.sort_by(|a, b| a.name.cmp(&b.name));
	for e in entries.into_iter().take(LISTING_CAP) {
		if e.dir {
			out.push_str(&format!("{}/\t-\t-\n", e.name));
		} else {
			let (y, m, d) = civil_ymd(e.mtime_secs);
			out.push_str(&format!("{}\t{}\t{y:04}-{m:02}-{d:02}\n", e.name, e.size));
		}
	}
	out
}

/// The judgment cache's key: blake3(version ‖ NUL ‖ listing), hex.
pub fn input_hash(listing: &str) -> String {
	input_hash_versioned(PROMPT_VERSION, listing)
}

/// [`input_hash`] with the version explicit — what makes "a prompt bump
/// invalidates the cache" testable instead of asserted.
pub fn input_hash_versioned(version: &str, listing: &str) -> String {
	blake3::Hasher::new()
		.update(version.as_bytes())
		.update(b"\x00")
		.update(listing.as_bytes())
		.finalize()
		.to_hex()
		.to_string()
}

/// The request body — OpenAI-compatible, non-streaming, temperature 0 (a
/// judgment should be as deterministic as the upstream allows).
pub fn request_body(model: &str, listing: &str) -> Value {
	json!({
		"model": model,
		"messages": [
			{ "role": "system", "content": SYSTEM_PROMPT },
			{ "role": "user", "content": listing },
		],
		"tools": [tool()],
		"tool_choice": "required",
		"temperature": 0,
		"stream": false,
	})
}

/// What a well-behaved reply parses into.
#[derive(Debug, PartialEq)]
pub struct Tier2Out {
	/// A `tree/` path fragment (`home/apartment-2021`), sanitized: no
	/// empty or `..` segments, no leading/trailing slash.
	pub label: String,
	pub confidence: f64,
	pub reason: String,
	/// `["YYYY-MM", "YYYY-MM"]`, when the model offered one.
	pub date_range: Option<[String; 2]>,
}

/// Strict-JSON parse of the model's reply. One markdown fence layer is
/// tolerated (small household models add them compulsively); everything
/// else non-conforming is a **named** refusal — never a made-up label.
pub fn parse_reply(text: &str) -> Result<Tier2Out, String> {
	let text = strip_fence(text.trim());
	let v: Value =
		serde_json::from_str(text).map_err(|_| "the reply wasn't JSON".to_string())?;
	let label = v["label"]
		.as_str()
		.map(clean_label)
		.filter(|l| !l.is_empty() && l.len() <= 120)
		.ok_or("the reply had no usable label")?;
	let confidence = v["confidence"]
		.as_f64()
		.filter(|c| (0.0..=1.0).contains(c))
		.ok_or("confidence wasn't a number in 0..1")?;
	let reason = v["reason"].as_str().unwrap_or_default().to_string();
	let date_range = match &v["date_range"] {
		Value::Null => None,
		Value::Array(range) => {
			let month = |v: &Value| {
				v.as_str()
					.filter(|s| {
						s.len() == 7
							&& s.as_bytes()[4] == b'-'
							&& s
								.bytes()
								.enumerate()
								.all(|(i, b)| i == 4 || b.is_ascii_digit())
					})
					.map(String::from)
			};
			match (range.first().and_then(month), range.get(1).and_then(month)) {
				(Some(from), Some(to)) if range.len() == 2 => Some([from, to]),
				_ => return Err("date_range wasn't [\"YYYY-MM\", \"YYYY-MM\"]".into()),
			}
		},
		_ => return Err("date_range wasn't [\"YYYY-MM\", \"YYYY-MM\"]".into()),
	};
	Ok(Tier2Out {
		label,
		confidence,
		reason,
		date_range,
	})
}

/// A label is a path fragment: keep clean segments, drop empties and any
/// attempt to walk up.
fn clean_label(label: &str) -> String {
	label
		.split('/')
		.map(str::trim)
		.filter(|s| !s.is_empty() && *s != ".." && *s != ".")
		.collect::<Vec<_>>()
		.join("/")
}

/// Drops one wrapping markdown code fence, if present. The look's parser
/// tolerates the same one layer.
pub(crate) fn strip_fence(text: &str) -> &str {
	let Some(rest) = text.strip_prefix("```") else {
		return text;
	};
	let rest = rest.split_once('\n').map(|(_, body)| body).unwrap_or(rest);
	rest.strip_suffix("```").map(str::trim_end).unwrap_or(text)
}

/// A good reply as a cache row.
pub fn judgment_of(model: &str, out: &Tier2Out, tokens: u64, when: u64) -> Judgment {
	let mut output = json!({
		"label": out.label,
		"confidence": out.confidence,
		"reason": out.reason,
	});
	if let Some(range) = &out.date_range {
		output["date_range"] = json!(range);
	}
	Judgment {
		model: model.into(),
		output,
		tokens,
		when,
	}
}

/// A named refusal as a cache row — kept briefly ([`REFUSAL_TTL_SECS`]) so
/// a malformed reply isn't re-asked every sweep, and never a made-up label.
pub fn refusal(model: &str, reason: &str, when: u64) -> Judgment {
	Judgment {
		model: model.into(),
		output: json!({ "refused": reason }),
		tokens: 0,
		when,
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::db::DirEntry;

	fn entry(name: &str, size: u64, mtime_secs: u64, dir: bool) -> DirEntry {
		DirEntry {
			name: name.into(),
			size,
			mtime_secs,
			dir,
		}
	}

	const JULY4: u64 = 1_562_198_400; // 2019-07-04

	#[test]
	fn the_listing_is_canonical_capped_and_content_free() {
		let dir = DirInfo {
			entries: vec![
				// Deliberately unsorted: canonicalization must not depend
				// on who built the DirInfo
				entry("zebra.txt", 9, JULY4, false),
				entry("apartment", 0, 0, true),
				entry("lease.pdf", 48_213, JULY4 + 86_400, false),
			],
			subdirs: 1,
			total_files: 2,
			..Default::default()
		};
		let listing = canonical_listing("hosts/anna/Documents/stuff", &dir);
		assert_eq!(
			listing,
			"dir: hosts/anna/Documents/stuff\n\
			 subdirs: 1\n\
			 files: 2\n\
			 apartment/\t-\t-\n\
			 lease.pdf\t48213\t2019-07-05\n\
			 zebra.txt\t9\t2019-07-04\n"
		);
		// The cap: 250 entries in, first 200 (sorted) out
		let big = DirInfo {
			entries: (0..250)
				.map(|i| entry(&format!("f{i:03}.txt"), i, JULY4, false))
				.collect(),
			subdirs: 0,
			total_files: 250,
			..Default::default()
		};
		let listing = canonical_listing("x", &big);
		assert_eq!(listing.lines().count(), 3 + LISTING_CAP);
		assert!(listing.contains("f199.txt"));
		assert!(!listing.contains("f200.txt"), "sampled, deterministically");
	}

	#[test]
	fn the_cache_key_is_stable_and_the_version_rides_it() {
		let listing = "dir: a\nsubdirs: 0\nfiles: 1\nb.txt\t1\t2019-07-04\n";
		assert_eq!(
			input_hash(listing),
			input_hash(listing),
			"same in, same key"
		);
		assert_ne!(
			input_hash(listing),
			input_hash("dir: a\nsubdirs: 0\nfiles: 1\nb.txt\t2\t2019-07-04\n"),
			"any listing change is a new question"
		);
		// The bump: a new prompt version orphans every cached judgment
		assert_eq!(
			input_hash(listing),
			input_hash_versioned(PROMPT_VERSION, listing)
		);
		assert_ne!(
			input_hash_versioned("lanli-tier2-v99", listing),
			input_hash(listing)
		);
	}

	#[test]
	fn good_replies_parse_fenced_or_bare() {
		let out = parse_reply(
			r#"{"label": "home/apartment-2021", "confidence": 0.85,
			    "reason": "Lease and utility scans from one move.",
			    "date_range": ["2021-02", "2021-06"]}"#,
		)
		.unwrap();
		assert_eq!(out.label, "home/apartment-2021");
		assert_eq!(out.confidence, 0.85);
		assert_eq!(
			out.date_range,
			Some(["2021-02".to_string(), "2021-06".to_string()])
		);

		// A fence is tolerated; date_range and reason are optional
		let out =
			parse_reply("```json\n{\"label\": \"misc\", \"confidence\": 0.4}\n```").unwrap();
		assert_eq!((out.label.as_str(), out.confidence), ("misc", 0.4));
		assert_eq!(out.date_range, None);

		// Labels come back as clean path fragments
		let out = parse_reply(r#"{"label": "/home//../taxes/", "confidence": 1}"#).unwrap();
		assert_eq!(out.label, "home/taxes");
	}

	#[test]
	fn malformed_replies_are_named_refusals_never_labels() {
		for (reply, why) in [
			("This directory looks like tax documents.", "prose"),
			(r#"{"confidence": 0.9}"#, "no label"),
			(r#"{"label": "", "confidence": 0.9}"#, "empty label"),
			(
				r#"{"label": "../..", "confidence": 0.9}"#,
				"an escape, not a label",
			),
			(
				r#"{"label": "a", "confidence": 1.5}"#,
				"confidence out of range",
			),
			(
				r#"{"label": "a", "confidence": "high"}"#,
				"confidence not a number",
			),
			(
				r#"{"label": "a", "confidence": 0.5, "date_range": ["2021"]}"#,
				"a broken date_range",
			),
		] {
			assert!(parse_reply(reply).is_err(), "{why}: {reply}");
		}
		// …and the refusal row carries the reason, zero tokens
		let j = refusal("small", "the reply wasn't JSON", 7);
		assert_eq!(j.refused(), Some("the reply wasn't JSON"));
		assert_eq!((j.tokens, j.when), (0, 7));
		assert_eq!(j.label(), None, "a refusal never labels");
	}
}
