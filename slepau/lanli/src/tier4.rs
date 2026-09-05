//! Tier 4 — per-file judgment with content (`docs/anchor.md`, the
//! funnel's last row): the final ambiguous files, after tiers 0–3 spent
//! everything cheaper. Content arrives through media's size-capped byte
//! lease, the question goes to the household's big model
//! (`LANLI_UPSTREAM_URL` — the landlord clause: a cloud URL here is the
//! household's own config choice, and lanli treats it as a URL and meters
//! it visibly).
//!
//! The honesty rules, same as tier 2's:
//!
//! - **budgeted** — [`crate::pass::DEFAULT_TIER4_BUDGET`] calls per sweep,
//!   conservative on purpose: this is the expensive tier.
//! - **cached by content hash** — the input *is* the content, and content
//!   can't change under its hash: blake3([`PROMPT_VERSION`] ‖ b3), one
//!   judgment forever, on any machine.
//! - **refusals are named** — what can't be judged says why. Non-text
//!   content is honestly [`UNJUDGEABLE`] (no pretending a JPEG reads as
//!   prose); over-lease content is [`TOO_BIG`]. Both are final — the
//!   content can't change — while a malformed reply stays askable again
//!   after [`crate::tier2::REFUSAL_TTL_SECS`].
//!
//! Everything here is pure (prompt, hashing, finality); the HTTP half
//! lives in [`crate::pass`], where the budget is spent.

use serde_json::{Value, json};

/// The prompt contract's version — the cache key's first half. Changing a
/// word of [`SYSTEM_PROMPT`] or the excerpt shape must bump this.
pub const PROMPT_VERSION: &str = "lanli-tier4-v2";

/// How much content the prompt carries, in bytes of lossy UTF-8. The byte
/// lease already caps the fetch; this caps what a judgment costs.
pub const EXCERPT_CAP: usize = 8 * 1024;

/// The final refusal for content that has no text to read.
pub const UNJUDGEABLE: &str = "not text — unjudgeable at tier 4";

/// The final refusal for content the byte lease wouldn't hand over whole.
pub const TOO_BIG: &str = "content too big for the byte lease";

/// The facts kinds whose bytes read as text. Everything else is
/// [`UNJUDGEABLE`] — honestly, not silently.
pub fn text_representable(kind: &str) -> bool { matches!(kind, "text" | "code") }

/// Is this cached refusal forever, or just cooling off? Finality follows
/// from the input being content-addressed: what can't be judged *because
/// of what it is* never becomes judgeable under the same hash.
pub fn final_refusal(reason: &str) -> bool { reason == UNJUDGEABLE || reason == TOO_BIG }

/// The system prompt, verbatim — part of the contract [`PROMPT_VERSION`]
/// versions. Same output shape as tier 2, so one parser serves both.
pub const SYSTEM_PROMPT: &str = "\
You are a household archive's librarian. You will be shown ONE file: its \
name, where it currently sits, and its text content (possibly truncated). \
Say where in the household's tree it belongs by calling judge_file.";

/// The one tool tier 4 hands the model — the reply's shape, typed by the
/// box. Part of the contract [`PROMPT_VERSION`] versions.
pub fn tool() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "judge_file",
			"description": "Say where in the household's tree this file belongs.",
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
				},
				"required": ["label", "confidence", "reason"],
			},
		},
	})
}

/// The judgment cache's key: blake3(version ‖ NUL ‖ content hash), hex.
/// The content hash is the whole input — the excerpt derives from it.
pub fn input_hash(b3: &str) -> String {
	blake3::Hasher::new()
		.update(PROMPT_VERSION.as_bytes())
		.update(b"\x00")
		.update(b3.as_bytes())
		.finalize()
		.to_hex()
		.to_string()
}

/// The exact text the model sees. `text` is capped at [`EXCERPT_CAP`]
/// bytes on a char boundary — deterministic, so the same content is the
/// same question everywhere.
pub fn prompt(name: &str, from: &str, text: &str) -> String {
	let mut cap = EXCERPT_CAP.min(text.len());
	while cap < text.len() && !text.is_char_boundary(cap) {
		cap += 1;
	}
	format!(
		"file: {name}\nsits at: {from}\ncontent:\n{}{}",
		&text[..cap],
		if cap < text.len() {
			"\n[truncated]"
		} else {
			""
		}
	)
}

/// The request body — OpenAI-compatible, non-streaming, temperature 0.
pub fn request_body(model: &str, prompt: &str) -> Value {
	json!({
		"model": model,
		"messages": [
			{ "role": "system", "content": SYSTEM_PROMPT },
			{ "role": "user", "content": prompt },
		],
		"tools": [tool()],
		"tool_choice": "required",
		"temperature": 0,
		"stream": false,
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_cache_key_is_the_content_and_the_version() {
		let b3 = "ab".repeat(32);
		assert_eq!(input_hash(&b3), input_hash(&b3), "same content, same key");
		assert_ne!(input_hash(&b3), input_hash(&"cd".repeat(32)));
		assert_ne!(
			input_hash(&b3),
			crate::tier2::input_hash(&b3),
			"tier 4 questions never collide with tier 2's"
		);
	}

	#[test]
	fn the_excerpt_caps_on_a_char_boundary_and_says_so() {
		let short = prompt("a.txt", "hosts/x", "hello");
		assert!(short.contains("hello") && !short.contains("[truncated]"));

		// A multi-byte char straddling the cap must not split
		let mut text = "x".repeat(EXCERPT_CAP - 1);
		text.push('é'); // 2 bytes: byte EXCERPT_CAP is mid-char
		text.push_str("tail");
		let p = prompt("a.txt", "hosts/x", &text);
		assert!(p.contains('é'));
		assert!(p.contains("[truncated]"));
		assert!(!p.contains("tail"));
	}

	#[test]
	fn finality_is_about_what_the_content_is() {
		assert!(final_refusal(UNJUDGEABLE));
		assert!(final_refusal(TOO_BIG));
		assert!(
			!final_refusal("the reply wasn't JSON"),
			"a flaky model gets another go"
		);
		assert!(text_representable("text"));
		assert!(text_representable("code"));
		assert!(!text_representable("image"));
		assert!(
			!text_representable("document"),
			"a PDF's bytes aren't prose"
		);
	}
}
