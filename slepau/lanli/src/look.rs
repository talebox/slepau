//! The look — the librarian's eyes (`docs/lanli.md`, "The look, told
//! facts and search"): every photo shown once to the household's small
//! multimodal model, as the JPEG thumb media renders for it
//! (`/librarian/thumb/{b3}?max=…`, the same service gate as the byte
//! lease), for a caption, tags, the people count, any readable text, a
//! when-guess and what sort of picture it is.
//!
//! The honesty rules, same as the tiers before it:
//!
//! - **cached by content hash** — blake3([`LOOK_VERSION`] ‖ b3): the
//!   input *is* the picture, and a picture can't change under its hash.
//!   One look forever, on any machine.
//! - **budgeted** — `librarian.looks_per_sweep` looks per sweep,
//!   curated before kept, newest first; metered as `lanli_look`.
//! - **refusals are named** — no picture to look at ([`NO_PICTURE`]: the
//!   thumb door said 415), too big to look at ([`TOO_BIG`]) — both final;
//!   a thumb that isn't there yet (404) or a reply that isn't the shape
//!   cools off for [`smuni::judgment::REFUSAL_TTL_SECS`] and is asked
//!   again. Never a made-up caption.
//! - **JPEG, never WebP** — the llama.cpp image loader can't decode WebP
//!   and hallucinates silently; kurji's thumb door is JPEG by contract
//!   and a reply with another content type is refused ([`NOT_A_PICTURE`]).
//!
//! Everything here is pure (prompt, hashing, parsing, finality); the HTTP
//! half lives in [`crate::pass`], where the budget is spent.

use base64::Engine as _;
use serde_json::{Value, json};
use smuni::judgment::Judgment;

/// The prompt contract's version — the cache key's first half. Changing a
/// word of the prompts or the thumb size must bump this.
pub const LOOK_VERSION: &str = "lanli-look-v2";

/// The versions whose cached looks still stand while the current one
/// re-looks — newest first (`crate::tier2::PREVIOUS_VERSIONS` tells the
/// rule): a caption a person already saw stays until the fresh one lands.
pub const PREVIOUS_VERSIONS: &[&str] = &["lanli-look-v1"];

/// The thumb's longest side, pixels — what the model sees. Part of the
/// contract [`LOOK_VERSION`] versions.
pub const THUMB_MAX: u32 = 800;

/// The most bytes one thumb may weigh — past it, a named, final refusal.
pub const THUMB_BYTES_MAX: usize = 2 * 1024 * 1024;

pub const TAGS_MAX: usize = 8;
pub const TAG_LEN_MAX: usize = 40;
pub const TEXT_MAX: usize = 500;

/// What a picture can be, as the prompt spells it — anything else is
/// dropped, never invented.
pub const KINDS: [&str; 6] = ["photo", "screenshot", "document", "scan", "art", "other"];

/// The cooling-off refusal: media has no picture for this content (415)
/// — today. A converter can arrive, a document door can grow, so it's
/// asked again after [`crate::pass::NO_PICTURE_TTL_SECS`].
pub const NO_PICTURE: &str = "not a picture — nothing to look at";

/// The final refusal: the thumb outweighs [`THUMB_BYTES_MAX`].
pub const TOO_BIG: &str = "the picture is too big to look at";

/// The cooling-off refusal: the thumb wasn't there (404) — a record mid-GC,
/// a media without the door yet. Asked again after the TTL.
pub const NO_THUMB: &str = "media had no thumb for it";

/// The cooling-off refusal: the thumb came back as something other than
/// JPEG or PNG — the two formats the model reads honestly (a tiny source
/// comes back as its own PNG; WebP would be hallucinated over).
pub const NOT_A_PICTURE: &str = "the thumb wasn't a JPEG or PNG";

/// The kinds the look reaches: anything media can make a picture of — a
/// photo, a video's poster, a document's first page — and text, read by
/// its head. Nothing is left out; the order says when.
pub fn looks_at(kind: &str) -> bool {
	matches!(kind, "image" | "video" | "document" | "text")
}

/// Sound is read by its words: once the listen (`crate::hear`) has heard
/// an audio file, the transcript gets the read a text's head gets — a
/// caption and tags for a song, a memo, a hearing.
pub fn reads_sound(kind: &str, heard: &str) -> bool {
	kind == "audio" && !heard.is_empty()
}

/// The kinds whose look fields the cache refills: what the look reaches,
/// and sound, whose look is a read of its words.
pub fn refills(kind: &str) -> bool { looks_at(kind) || kind == "audio" }

/// The sound read's own contract version — its cache key's first half,
/// apart from the picture look's, so a change to how words are read
/// re-reads the tracks and never re-looks at a single photo.
pub const SOUND_VERSION: &str = "lanli-look-sound-v1";

/// The cache key of a content's look, by kind: the picture look's for
/// anything with a picture or a head, the sound read's for audio.
pub fn key_of(kind: &str, b3: &str) -> String {
	if kind == "audio" {
		input_hash_versioned(SOUND_VERSION, b3)
	} else {
		input_hash(b3)
	}
}

/// The thumb content types the model decodes for real. Anything else —
/// WebP above all — is refused, never sent.
pub fn readable(content_type: &str) -> bool {
	content_type.starts_with("image/jpeg") || content_type.starts_with("image/png")
}

pub const SYSTEM_PROMPT: &str =
	"You are a household photo librarian. Reply with strict JSON only.";

pub const USER_PROMPT: &str = "Look at this photo and record what you see.";

/// The one tool the look hands the model — the reply's shape, typed by the
/// box rather than fished out of prose. Part of the contract
/// [`LOOK_VERSION`] versions.
pub fn tool() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "record_look",
			"description": "Record what you see in the photo.",
			"parameters": {
				"type": "object",
				"properties": {
					"caption": { "type": "string", "description": "One plain sentence." },
					"tags": {
						"type": "array",
						"items": { "type": "string" },
						"description": "Up to 8 short lowercase tags.",
					},
					"people": { "type": "integer", "description": "How many people are visible." },
					"text": {
						"type": ["string", "null"],
						"description": "Any readable text in the picture, or null.",
					},
					"when": {
						"type": ["string", "null"],
						"description": "A year YYYY or a decade YYYYs guessed from visual cues, or null.",
					},
					"kind": {
						"type": "string",
						"enum": ["photo", "screenshot", "document", "scan", "art", "other"],
					},
				},
				"required": ["caption", "tags", "kind"],
			},
		},
	})
}

/// Is this cached refusal forever, or just cooling off?
pub fn final_refusal(reason: &str) -> bool { reason == TOO_BIG }

/// The judgment cache's key: blake3(version ‖ NUL ‖ content hash), hex.
pub fn input_hash(b3: &str) -> String { input_hash_versioned(LOOK_VERSION, b3) }

/// [`input_hash`] with the version explicit.
pub fn input_hash_versioned(version: &str, b3: &str) -> String {
	smuni::judgment::key(version, b3)
}

/// The keys an old look may still stand under — [`PREVIOUS_VERSIONS`],
/// newest first.
pub fn standing_hashes(b3: &str) -> Vec<String> {
	smuni::judgment::standing_keys(PREVIOUS_VERSIONS, b3)
}

/// The request body — OpenAI-compatible, non-streaming, temperature 0, the
/// thumb riding as a `data:<mime>` content part (`image/jpeg` or
/// `image/png`, see [`readable`]).
pub fn request_body(model: &str, mime: &str, picture: &[u8]) -> Value {
	let mime = mime.split(';').next().unwrap_or(mime).trim();
	let data = base64::engine::general_purpose::STANDARD.encode(picture);
	json!({
		"model": model,
		"messages": [
			{ "role": "system", "content": SYSTEM_PROMPT },
			{ "role": "user", "content": [
				{ "type": "text", "text": USER_PROMPT },
				{ "type": "image_url", "image_url": {
					"url": format!("data:{mime};base64,{data}"),
				} },
			] },
		],
		"tools": [tool()],
		"tool_choice": "required",
		"temperature": 0,
		"stream": false,
	})
}

pub const READ_PROMPT: &str = "Read the head of this file and record what it is: the caption says what the file is in one plain sentence, tags say what it is about, kind is document.";

pub const HEARD_PROMPT: &str = "These are the words heard in the first minute of an audio file. Record what the recording is: the caption says what it is in one plain sentence (a song and its singer if you know it, a voice memo, a hearing, a lecture, a podcast, a sound effect), tags say what it is about, kind is other.";

/// The request for a read of sound — the same tool, the words a
/// transcriber heard instead of a picture, with the track's own tags
/// (title, artist, album) when it has them, so a song is named right.
pub fn request_body_heard(model: &str, name: &str, tagged: &str, heard: &str) -> Value {
	let tagged = if tagged.is_empty() {
		String::new()
	} else {
		format!("\ntagged: {tagged}")
	};
	json!({
		"model": model,
		"messages": [
			{ "role": "system", "content": SYSTEM_PROMPT },
			{ "role": "user", "content": format!("{HEARD_PROMPT}\n\nfile: {name}{tagged}\n\n{heard}") },
		],
		"tools": [tool()],
		"tool_choice": "required",
		"temperature": 0,
		"stream": false,
	})
}

/// The request for a read — the same tool, the head of a text instead of
/// a picture: what the file is, in a line, and what it is about.
pub fn request_body_text(model: &str, name: &str, head: &str) -> Value {
	json!({
		"model": model,
		"messages": [
			{ "role": "system", "content": SYSTEM_PROMPT },
			{ "role": "user", "content": format!("{READ_PROMPT}\n\nfile: {name}\n\n{head}") },
		],
		"tools": [tool()],
		"tool_choice": "required",
		"temperature": 0,
		"stream": false,
	})
}

/// What a well-behaved reply parses into — every field but the caption
/// optional, and every optional one dropped rather than guessed when it
/// isn't the shape asked for.
#[derive(Debug, PartialEq, Default, Clone)]
pub struct Look {
	pub caption: String,
	/// Lowercased, at most [`TAGS_MAX`] of at most [`TAG_LEN_MAX`] chars.
	pub tags: Vec<String>,
	pub people: Option<u32>,
	/// Readable text in the picture, capped at [`TEXT_MAX`] chars.
	pub text: Option<String>,
	/// `YYYY` or `YYYYs`.
	pub when: Option<String>,
	/// One of [`KINDS`].
	pub kind: Option<String>,
}

/// Strict-JSON parse of the model's reply. One markdown fence layer is
/// tolerated; no caption is a **named** refusal — never a made-up one.
pub fn parse_reply(text: &str) -> Result<Look, String> {
	let text = crate::tier2::strip_fence(text.trim());
	let v: Value =
		serde_json::from_str(text).map_err(|_| "the reply wasn't JSON".to_string())?;
	let caption = v["caption"]
		.as_str()
		.map(|c| c.split_whitespace().collect::<Vec<_>>().join(" "))
		.filter(|c| !c.is_empty())
		.ok_or("the reply had no caption")?;
	let caption = cap_chars(&caption, TEXT_MAX);
	let mut tags: Vec<String> = v["tags"]
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(Value::as_str)
		.map(|t| t.trim().to_lowercase())
		.filter(|t| !t.is_empty() && t.chars().count() <= TAG_LEN_MAX)
		.collect();
	tags.dedup();
	tags.truncate(TAGS_MAX);
	let people = v["people"].as_u64().map(|n| n.min(u32::MAX as u64) as u32);
	let text = v["text"]
		.as_str()
		.map(str::trim)
		.filter(|t| !t.is_empty())
		.map(|t| cap_chars(t, TEXT_MAX));
	let when = v["when"]
		.as_str()
		.map(str::trim)
		.filter(|w| is_when(w))
		.map(String::from);
	let kind = v["kind"]
		.as_str()
		.map(|k| k.trim().to_lowercase())
		.filter(|k| KINDS.contains(&k.as_str()));
	Ok(Look {
		caption,
		tags,
		people,
		text,
		when,
		kind,
	})
}

/// `YYYY` or `YYYYs` — a year or a decade, nothing looser.
fn is_when(w: &str) -> bool {
	let digits = w.strip_suffix('s').unwrap_or(w);
	digits.len() == 4 && digits.bytes().all(|b| b.is_ascii_digit())
}

fn cap_chars(s: &str, max: usize) -> String { s.chars().take(max).collect() }

/// A good look as a cache row.
pub fn judgment_of(model: &str, look: &Look, tokens: u64, when: u64) -> Judgment {
	let mut output = json!({ "caption": look.caption, "tags": look.tags });
	if let Some(n) = look.people {
		output["people"] = json!(n);
	}
	if let Some(t) = &look.text {
		output["text"] = json!(t);
	}
	if let Some(w) = &look.when {
		output["when"] = json!(w);
	}
	if let Some(k) = &look.kind {
		output["kind"] = json!(k);
	}
	Judgment {
		model: model.into(),
		output,
		tokens,
		when,
	}
}

/// What the look wrote, read back off a cached row
/// ([`smuni::judgment::Judgment`]).
pub trait Looked {
	/// The look this row carries, when it is one (and not a refusal).
	fn look(&self) -> Option<Look>;
}

impl Looked for Judgment {
	fn look(&self) -> Option<Look> {
		let caption = self.output.get("caption")?.as_str()?.to_string();
		let s = |k: &str| self.output.get(k).and_then(Value::as_str).map(String::from);
		Some(Look {
			caption,
			tags: self.output["tags"]
				.as_array()
				.into_iter()
				.flatten()
				.filter_map(Value::as_str)
				.map(String::from)
				.collect(),
			people: self.output["people"].as_u64().map(|n| n as u32),
			text: s("text"),
			when: s("when"),
			kind: s("kind"),
		})
	}
}

#[cfg(test)]
mod tests {
	use smuni::judgment::refusal;

	use super::*;

	const GOOD: &str = r#"{"caption": "A paddle boat floats on a lake in front of a bridge in a park.", "tags": ["lake","bridge","paddle boat","park","trees","people","water","nature"], "people": 30, "text": null, "when": "1990s", "kind": "photo"}"#;

	#[test]
	fn a_good_reply_parses_bare_or_fenced() {
		let look = parse_reply(GOOD).unwrap();
		assert!(look.caption.starts_with("A paddle boat"));
		assert_eq!(look.tags.len(), 8);
		assert_eq!(look.tags[2], "paddle boat");
		assert_eq!(look.people, Some(30));
		assert_eq!(look.text, None);
		assert_eq!(look.when.as_deref(), Some("1990s"));
		assert_eq!(look.kind.as_deref(), Some("photo"));

		let fenced = format!("```json\n{GOOD}\n```");
		assert_eq!(parse_reply(&fenced).unwrap(), look, "one fence tolerated");

		// The cache row round-trips whole
		let j = judgment_of("small", &look, 9, 7);
		assert_eq!(j.look(), Some(look));
		assert_eq!(j.refused(), None);
	}

	#[test]
	fn loose_fields_are_dropped_never_guessed() {
		// A when that isn't a year or decade goes; an unlisted kind goes;
		// tags are lowercased, deduped and capped at eight
		let look = parse_reply(
			r#"{"caption": "  Two   dogs. ", "when": "sometime in summer", "kind": "selfie",
			    "tags": ["Dog", "dog", "a", "b", "c", "d", "e", "f", "g", "h"],
			    "people": -1, "text": "   "}"#,
		)
		.unwrap();
		assert_eq!(look.caption, "Two dogs.", "whitespace squashed");
		assert_eq!(look.when, None);
		assert_eq!(look.kind, None);
		assert_eq!(look.people, None, "a negative count isn't one");
		assert_eq!(look.text, None, "blank text is no text");
		assert_eq!(look.tags.len(), TAGS_MAX);
		assert_eq!(look.tags[0], "dog");
		assert_eq!(look.tags[1], "a", "…deduped after lowercasing");

		let year = parse_reply(r#"{"caption": "x", "when": "2004"}"#).unwrap();
		assert_eq!(year.when.as_deref(), Some("2004"));
		let long_tag = parse_reply(&format!(
			r#"{{"caption": "x", "tags": ["{}", "ok"]}}"#,
			"t".repeat(TAG_LEN_MAX + 1)
		))
		.unwrap();
		assert_eq!(long_tag.tags, ["ok"], "an over-long tag is dropped");
		// Readable text is capped, on a char boundary
		let text = parse_reply(&format!(
			r#"{{"caption": "x", "text": "{}"}}"#,
			"é".repeat(TEXT_MAX + 5)
		))
		.unwrap();
		assert_eq!(text.text.unwrap().chars().count(), TEXT_MAX);
	}

	#[test]
	fn no_caption_is_a_named_refusal_and_finality_follows_the_picture() {
		for (reply, why) in [
			("A lovely lake scene with a boat.", "prose"),
			(r#"{"tags": ["lake"]}"#, "no caption"),
			(r#"{"caption": ""}"#, "empty caption"),
			(r#"{"caption": 7}"#, "caption not a string"),
		] {
			assert!(parse_reply(reply).is_err(), "{why}: {reply}");
		}
		let j = refusal("small", "the reply had no caption", 7);
		assert_eq!(j.look(), None, "a refusal never captions");
		assert!(!final_refusal(NO_PICTURE), "a box can gain a converter");
		assert!(final_refusal(TOO_BIG));
		assert!(!final_refusal(NO_THUMB), "a missing thumb is asked again");
		assert!(!final_refusal(NOT_A_PICTURE));
		assert!(!final_refusal("the reply wasn't JSON"));
	}

	#[test]
	fn the_cache_key_is_the_content_and_the_version() {
		let b3 = "ab".repeat(32);
		assert_eq!(input_hash(&b3), input_hash(&b3));
		assert_ne!(input_hash(&b3), input_hash(&"cd".repeat(32)));
		assert_ne!(
			input_hash(&b3),
			crate::judge::input_hash(&b3),
			"a look never collides with a judgment"
		);
	}

	#[test]
	fn the_request_carries_the_thumb_as_a_data_url() {
		assert!(readable("image/jpeg") && readable("image/png"));
		assert!(
			!readable("image/webp"),
			"webp is hallucinated over, never sent"
		);
		let png = request_body("small", "image/png", b"\x89PNG");
		let url = png["messages"][1]["content"][1]["image_url"]["url"]
			.as_str()
			.unwrap();
		assert!(url.starts_with("data:image/png;base64,"), "{url}");
		assert_eq!(png["tools"][0]["function"]["name"], "record_look");
		assert_eq!(png["tool_choice"], "required");
		let body = request_body("small", "image/jpeg; charset=binary", b"\xFF\xD8\xFF");
		assert_eq!(body["temperature"], 0);
		let parts = body["messages"][1]["content"].as_array().unwrap();
		assert_eq!(parts[0]["text"], USER_PROMPT);
		let url = parts[1]["image_url"]["url"].as_str().unwrap();
		assert!(url.starts_with("data:image/jpeg;base64,"), "{url}");
		assert!(url.ends_with("/9j/"), "{url}");
	}
}
