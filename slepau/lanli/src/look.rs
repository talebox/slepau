//! The look — the librarian's eyes (`docs/lanli.md`, "The look, told
//! facts and search"): every photo shown once to the household's small
//! multimodal model, as the JPEG thumb the box renders for it (the
//! `max=<px>_2&strict=1&type=image/jpeg` version key; read
//! in process since stage 3 — the `/librarian/thumb/{b3}?max=…` door that
//! used to hand it over retired with the listener), for a caption, tags,
//! the people count, any readable text, a when-guess and what sort of
//! picture it is.
//!
//! **Two contracts live here, and they are versioned apart.** A *look*
//! is at a picture ([`LOOK_VERSION`]); a *read* is at a file's words —
//! a track's transcript, a text's head ([`READ_VERSION`]). Splitting
//! them is what keeps a reworded picture prompt from re-reading every
//! document in the house, and a change to how words are read from
//! re-looking at a single photo. A read *of sound* carries its words in
//! its key ([`sound_key`]), because a track's read is of its transcript
//! and a transcript can change under the content hash; what a read's key
//! still does *not* carry is named at [`READ_VERSION`], because the two
//! answers differ.
//!
//! The honesty rules, same as the tiers before it:
//!
//! - **cached by a capability and a content hash** —
//!   blake3([`models::QUICK`] ‖ NUL ‖ [`LOOK_VERSION`] ‖ b3): the input
//!   *is* the picture, and a picture can't change under its hash. One
//!   look forever, on any machine — and the key names the capability,
//!   never the row behind it, which is a mutable binding.
//! - **budgeted** — `librarian.looks_per_sweep` looks per sweep,
//!   curated before kept, newest first; metered as `lanli_look`.
//! - **refusals are named** — no picture to look at ([`NO_PICTURE`]: the
//!   thumb door said 415) cools off; a picture past the look's own cap
//!   ([`TOO_BIG`]) is final; a read's head past the byte lease's cap
//!   ([`READ_TOO_BIG`]) is final *at that cap* and asked again when it
//!   rises. A thumb that isn't there yet (404) or a reply that isn't the
//!   shape cools off for [`smuni::judgment::REFUSAL_TTL_SECS`] and is
//!   asked again. Never a made-up caption.
//! - **JPEG, never WebP** — the llama.cpp image loader can't decode WebP
//!   and hallucinates silently; kurji's thumb door is JPEG by contract
//!   and a reply with another content type is refused ([`NOT_A_PICTURE`]).
//!
//! Everything here is pure (prompt, hashing, parsing, finality); the HTTP
//! half lives in `slepau/kurji/src/derive/pass.rs`, where the budget is spent.

use base64::Engine as _;
use common::models;
use serde_json::{Value, json};
use smuni::judgment::Judgment;

use crate::db::B3;

/// The prompt contract's version — the cache key's first half. Changing a
/// word of the prompts or the thumb size must bump this.
pub const LOOK_VERSION: &str = "lanli-look-v2";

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
/// asked again after `NO_PICTURE_TTL_SECS`
/// (`slepau/kurji/src/derive/pass.rs`).
pub const NO_PICTURE: &str = "not a picture — nothing to look at";

/// The final refusal: the thumb outweighs [`THUMB_BYTES_MAX`].
pub const TOO_BIG: &str = "the picture is too big to look at";

/// The refusal for a **read** the byte lease wouldn't hand over at its
/// cap: final at that cap, and a raised cap is a new question — the lease
/// row that carries the answer rides the cap it was asked at
/// (`slepau/kurji/src/derive/pass.rs`'s `LEASE_TOO_BIG`), so the read is
/// asked again above it.
/// Its own sentence, because what was refused is a text's head, not a
/// picture.
pub const READ_TOO_BIG: &str = "the head of this file is too big to read";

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

/// The **read** contract's version — a read is at a file's words rather
/// than its picture, and it is versioned apart from [`LOOK_VERSION`] so
/// a reworded picture prompt never re-reads a word and a reworded read
/// never re-looks at a photo.
///
/// **A sound read's key carries the words it read.** A look is exact
/// under its content hash because the input *is* the picture, and a
/// picture cannot change under its hash. A track's read is not exact the
/// same way: its input is the **transcript**, and a transcript belongs to
/// the listen rather than to the bytes — the same FLAC is heard again
/// under a new [`crate::hear::HEAR_VERSION`], or heard whole where only
/// its excerpt stood, and the words come back different. Keyed on content
/// alone, that read answered the new transcript with the caption the old
/// words earned. That is not a thought experiment: on 2026-11-02 the
/// house's v3 re-hear replaced whisper.cpp's invented lyrics over a 41 MB
/// FLAC with the real ones, the sheet showed the right words under "Heard
/// as" — and "Read as", the caption, the tags and the year all still
/// carried the whisper-era answer, under a key that had never held a word.
/// [`sound_key`] is the spelling now; [`key_of`] is where it is chosen.
///
/// So **new words are a new question**, whatever moved them: a hear
/// contract's bump, a full listen widening the excerpt's ten minutes, a
/// re-rendered excerpt. A text's read is not: its input is the file's own
/// head, and no listen touches it. A picture's look is not even in this
/// namespace.
///
/// **What a read's key still does not carry, deliberately.**
/// [`HEARD_PROMPT`] shows the file's name and the track's own tags beside
/// the transcript, [`READ_PROMPT`] shows the name beside the head, and
/// `slepau/kurji/src/derive/pass.rs`'s `READ_HEAD_BYTES` decides how much
/// head there is. None of the three is in the key. So a rename never
/// re-reads, a corrected ID3 tag never re-reads, and neither does a
/// larger head. That is the trade, taken on purpose: a rename is the
/// commonest edit a library sees and the weakest evidence in the prompt,
/// and keying on it would re-read a whole corpus every time somebody
/// tidied their filenames, for a caption that comes back the same. The
/// words are the exception the trade is drawn around — a different
/// transcript is new evidence about what the recording *is*.
///
/// Nothing re-reads on its own — a nudge only reorders spend, and a
/// cached read is a hit however loudly it is asked for — so a bump here
/// is the one lever. It re-reads every text in the house too, so it is
/// pulled deliberately: raising `READ_HEAD_BYTES` is the change that
/// earns one, and **v2** below was the sound read's own.
///
/// **v2** (2026-11-02): a track's read keys on its words, and a read of
/// sound answers with no `text` ([`no_readable_text`]) — two halves of one
/// correction. Keys written under v1, or under the kind-blind spelling
/// before it, are not read: the queue asks the content again.
pub const READ_VERSION: &str = "lanli-look-sound-v2";

/// Does this kind get **read** rather than looked at — words in, words
/// out, with no picture anywhere near the request?
///
/// Two of them: a track's transcript ([`request_body_heard`]) and a
/// document's own head ([`request_body_text`]). Everything else the look
/// reaches goes as a thumb — a video's poster and a document's first
/// page included — and is a picture look however little it looks like a
/// photograph.
pub fn reads(kind: &str) -> bool { matches!(kind, "audio" | "text") }

/// The cache key of a content's look, by kind: the read's for words, the
/// picture look's for a picture.
///
/// **A read is versioned apart from a look** ([`READ_VERSION`]), and
/// [`reads`] is where the line falls. One contract standing for two meant
/// a reworded picture prompt re-read every text in the house and a
/// reworded read re-looked at every photo — each paying the other's
/// bumps (C5).
///
/// **And a read is keyed apart from the other read.** The head of a
/// document and a track's transcript are different questions, and the
/// kind a record wears is not stable: `kind_of` is probe, then mime,
/// then extension ([`smuni::rules`]), so one content can flip on a
/// rename or when a probe arrives, and two boxes can classify one hash
/// differently while the rows are shared. Keyed together, the first
/// answer stood for the other question, forever, and only a version bump
/// could take it back. Keys written under either older spelling are not
/// read: the queue reads the content again under this one.
///
/// **And a track's read names its words** ([`sound_key`]). The words are
/// that read's whole input, so they ride the key; a picture and a text
/// never see `heard` at all. That is what makes a re-heard recording a
/// new question and a re-looked photo not — [`READ_VERSION`] is the
/// story.
///
/// `heard` must be the very head the request will carry
/// ([`request_body_heard`]'s), never a re-cut or a prefix of it: a key
/// hashed over one spelling of the words and a body sent another answers
/// a question nobody asked. The row's own column is that head
/// (`crate::db::Facts::heard`, cut by `crate::hear::TEXT_MAX`), and the
/// pass and [`crate::db::DB::look_of`] both read it from there.
pub fn key_of(kind: &str, b3: &B3, heard: &str) -> B3 {
	if kind == "audio" {
		// the words are that read's whole input, so they ride its key
		sound_key(b3, heard)
	} else if reads(kind) {
		input_hash_versioned(&format!("{READ_VERSION}/{kind}"), b3)
	} else {
		input_hash(b3)
	}
}

/// The key of a read of **sound**: the content and the words the read was
/// of, hashed under the read's version and the kind.
///
/// This is the whole of the fix that spelling needed. A picture cannot
/// change under its hash, but a transcript is not the bytes: the same file
/// re-heard — under a new [`crate::hear::HEAR_VERSION`], or heard whole
/// where only an excerpt stood — comes back with other words, and a read
/// keyed on content alone answered them with the caption the old words
/// earned. A key with the words in it is a new question the moment they
/// move, and the same question while they don't — so a re-hear that
/// repeats a transcript exactly re-reads nothing, which is the exactness
/// a version-only lever cannot give.
fn sound_key(b3: &B3, heard: &str) -> B3 {
	let words = blake3::hash(heard.as_bytes());
	input_hash_versioned(&format!("{READ_VERSION}/audio/{}", words.to_hex()), b3)
}

/// The thumb content types the model decodes for real. Anything else —
/// WebP above all — is refused, never sent.
pub fn readable(content_type: &str) -> bool {
	content_type.starts_with("image/jpeg") || content_type.starts_with("image/png")
}

pub const SYSTEM_PROMPT: &str =
	"You are a household photo librarian. Reply with strict JSON only.";

pub const USER_PROMPT: &str = "Look at this photo and record what you see.";

/// **The cap on every reply one of these three bodies asks for.** The judge
/// has one ([`crate::judge::REPLY_MAX_TOKENS`]) and its doc says why; the look
/// was never given one, and on 2026-10-14 that cost a GPU half an hour.
///
/// The measured shape of the failure: the same picture, the same body —
/// `prompt_tokens: 1076`, a 1 Mpx screenshot of a terminal full of log text —
/// answered **321 tokens in 37 s** with a clean tool call when the request
/// carried a cap, and ran **35,361 tokens in 1800 s** (the client's own leash,
/// `finish=cancelled`, nothing cached) when it did not. Greedy decoding at
/// temperature 0 is not deterministic across a changed prompt cache, so the
/// same question sometimes reads the picture and sometimes repeats it; the cap
/// is what makes the bad arm a bounded reply instead of a lost half hour.
///
/// 3072 is deliberate: an honest reply is a sentence, up to eight tags and the
/// picture's text — the one above came back at 321 tokens with a summarised
/// 439-character `text`, and a *full* transcription of that same screenshot
/// (nine thousand characters) is about 2,500 — so this leaves room to capture
/// everything a picture holds and still stops a ramble well inside the leash.
/// A reply that hits it is a **named refusal**, never a trimmed answer
/// (`LookSpend::land`).
pub const LOOK_MAX_TOKENS: u64 = 3072;

/// Is this reply one the cap stopped, rather than one the model finished?
/// `choices[0].finish_reason == "length"` is the door's own word for it, and a
/// body cut mid-JSON parses as nothing — so the box says which it was.
pub fn cut_off(reply: &Value) -> bool {
	reply["choices"][0]["finish_reason"].as_str() == Some("length")
}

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
					// **An optional field is declared `anyOf`, never the array
					// form.** The decoder this box talks to answers the *string*
					// `"null"` for `"type": ["string", "null"]` — a schema
					// the model does not obey is a schema that lies, and a
					// validator downstream then re-asks the same photo for ever.
					// `anyOf` is the form it answers with a real `null`, and
					// `parse_reply` still drops the word either way
					// ([`said_nothing`]).
					"text": {
						"anyOf": [{ "type": "string" }, { "type": "null" }],
						"description": "Any readable text in the picture, or null.",
					},
					"when": {
						"anyOf": [{ "type": "string" }, { "type": "null" }],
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

/// The judgment cache's key: blake3([`models::QUICK`] ‖ NUL ‖ version ‖
/// NUL ‖ content hash), hex. The capability rides the key as the knob's
/// spelling — the look is the quick job's — and never the row bound to it,
/// which is a mutable binding (`smuni::judgment::key_for`).
pub fn input_hash(b3: &B3) -> B3 { input_hash_versioned(LOOK_VERSION, b3) }

/// [`input_hash`] with the version explicit.
pub fn input_hash_versioned(version: &str, b3: &B3) -> B3 {
	B3::of_key(smuni::judgment::key_for(models::QUICK, version, &b3.hex()))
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
		"max_tokens": LOOK_MAX_TOKENS,
		"stream": false,
	})
}

/// A read of a text's head. Part of the contract [`READ_VERSION`] names
/// — though the head this is shown alongside is still keyed under
/// [`LOOK_VERSION`]; see [`key_of`].
pub const READ_PROMPT: &str = "Read the head of this file and record what it is: the caption says what the file is in one plain sentence, tags say what it is about, kind is document.";

/// A read of a track's words. Part of the contract [`READ_VERSION`]
/// versions, together with the `file:`/`tagged:` lines
/// [`request_body_heard`] wraps them in.
///
/// **And it asks for no `text`.** The tool's `text` is what a *picture*
/// has written in it; a track has no readable text, and a model handed a
/// transcript with a `text` field on offer echoes the transcript back
/// into it — the whisper-era hallucination that stood under "Read as" on
/// a record sheet. The words of a song are what was *heard*, and the row
/// already carries them in their own field; the prompt says so here and
/// [`no_readable_text`] is what makes it so whatever the model says.
pub const HEARD_PROMPT: &str = "These are the words heard in the first minute of an audio file. Record what the recording is: the caption says what it is in one plain sentence (a song and its singer if you know it, a voice memo, a hearing, a lecture, a podcast, a sound effect), tags say what it is about, kind is other, and text is null — a track has no readable text in it.";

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
		"max_tokens": LOOK_MAX_TOKENS,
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
		"max_tokens": LOOK_MAX_TOKENS,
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
	/// Readable text in the picture, capped at [`TEXT_MAX`] chars — or the
	/// head of a document. **Never a track's**: the words of a song are
	/// what was *heard* ([`crate::db::Facts::heard`]), so a read of sound
	/// clears this ([`no_readable_text`]).
	pub text: Option<String>,
	/// `YYYY` or `YYYYs`.
	pub when: Option<String>,
	/// One of [`KINDS`].
	pub kind: Option<String>,
}

/// **The model's own word for nothing is the string `"null"`.** Asked for an
/// optional field, it says so — and a word that means nothing is no fact: a
/// picture whose readable text is the word `null` is a picture nobody can
/// find, and a `when` of `null` is a decade nobody was in.
fn said_nothing(word: &str) -> bool { word.trim().eq_ignore_ascii_case("null") }

/// Strict-JSON parse of the model's reply. One markdown fence layer is
/// tolerated; no caption is a **named** refusal — never a made-up one.
pub fn parse_reply(text: &str) -> Result<Look, String> {
	let text = crate::judge::strip_fence(text.trim());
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
		.filter(|t| !t.is_empty() && !said_nothing(t))
		.map(|t| cap_chars(t, TEXT_MAX));
	let when = v["when"]
		.as_str()
		.map(str::trim)
		.filter(|w| !said_nothing(w) && is_when(w))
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

/// **A track has no readable text, so a read of sound records none.**
/// `text` is what a *picture* has written in it (or a document's head);
/// a song's words are what was *heard*, and the row already carries them
/// in their own field (`crate::db::Facts::heard`, drawn as "Heard as").
/// Handed a transcript and asked for anything it can read, a model echoes
/// the words back into `text` — which is how whisper.cpp's invented
/// lyrics came to be drawn under "Read as" on a record sheet
/// (`docs/transcription.md`): a quote of the words wearing the name of
/// something read. The prompt asks for `null` there; this is what makes
/// it so, whatever the reply says.
pub fn no_readable_text(look: &mut Look) { look.text = None; }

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
	use crate::db::b3;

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
	fn the_word_null_is_no_fact() {
		// The model's own word for an empty optional field, however it is
		// cased or padded: nothing said is nothing recorded, and the
		// picture is not left wearing the word.
		for word in ["null", "NULL", " null "] {
			let look = parse_reply(&format!(
				r#"{{"caption": "x", "text": "{word}", "when": "{word}"}}"#
			))
			.unwrap();
			assert_eq!(look.text, None, "{word:?} is no readable text");
			assert_eq!(look.when, None, "{word:?} is no date");
		}
		// …and a real word is still the fact it is.
		let look =
			parse_reply(r#"{"caption": "x", "text": "Golf 2", "when": "2004"}"#).unwrap();
		assert_eq!(look.text.as_deref(), Some("Golf 2"));
		assert_eq!(look.when.as_deref(), Some("2004"));
	}

	#[test]
	fn an_optional_field_is_declared_the_way_the_model_obeys() {
		// `anyOf`, never `"type": ["string", "null"]`: the array form is one
		// the decoder answers with the *string* `null`, which is how a
		// validating client came to re-ask the same photo for ever.
		let props = tool()["function"]["parameters"]["properties"].clone();
		for field in ["text", "when"] {
			let anyof = props[field]["anyOf"]
				.as_array()
				.unwrap_or_else(|| panic!("{field} is not declared as anyOf: {}", props[field]));
			assert_eq!(anyof.len(), 2, "{field} is string or null");
			assert!(
				props[field]["type"].is_null(),
				"{field} wears no array type"
			);
		}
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
		assert!(
			!final_refusal(READ_TOO_BIG),
			"the byte lease's cap can rise, so the read is asked again"
		);
		assert!(!final_refusal(NO_THUMB), "a missing thumb is asked again");
		assert!(!final_refusal(NOT_A_PICTURE));
		assert!(!final_refusal("the reply wasn't JSON"));
	}

	#[test]
	fn the_cache_key_is_the_content_and_the_version() {
		let one = b3("ab");
		assert_eq!(input_hash(&one), input_hash(&one));
		assert_ne!(input_hash(&one), input_hash(&b3("cd")));
		assert_ne!(
			input_hash(&one),
			crate::judge::input_hash(&one.to_string()),
			"a look never collides with a judgment"
		);
	}

	/// The split, pinned: a look and a read are two contracts, and a bump
	/// to one must not touch what the other has already answered.
	#[test]
	fn a_read_and_a_look_are_versioned_apart() {
		let b3 = b3("ab");
		let words = "may it please the court";
		assert_ne!(READ_VERSION, LOOK_VERSION, "two contracts, two versions");
		assert_ne!(
			key_of("audio", &b3, words),
			key_of("image", &b3, ""),
			"the same file's words and its picture are two questions"
		);
		assert_ne!(
			key_of("audio", &b3, words),
			key_of("text", &b3, ""),
			"a track's transcript and a document's head are two questions too"
		);
		// A picture-prompt bump moves every look and no read…
		assert_ne!(
			input_hash_versioned("lanli-look-v99", &b3),
			key_of("image", &b3, "")
		);
		assert_ne!(
			input_hash_versioned("lanli-look-v99", &b3),
			key_of("audio", &b3, words),
			"…which is the whole point of keeping them apart"
		);
		// …and a read is not one of the look's keys, so neither contract
		// can ever borrow the other's answer
		assert_ne!(
			key_of("audio", &b3, words),
			input_hash(&b3),
			"a look never stands on a read"
		);
	}

	/// **A track's read is a new question whenever its words are new
	/// words.** The old spelling keyed the content and nothing else, so a
	/// re-hear — the real lyrics where whisper.cpp had invented them — was
	/// answered by the caption the old words earned, for ever
	/// ([`READ_VERSION`]).
	#[test]
	fn a_tracks_read_moves_with_the_words_it_read() {
		let b3 = b3("ab");
		let old = "I'm gonna go to the next step";
		let new = "This is the real lyric, and its words are its own";
		assert_eq!(
			key_of("audio", &b3, new),
			key_of("audio", &b3, new),
			"the same words are the same question, however often asked"
		);
		assert_ne!(
			key_of("audio", &b3, old),
			key_of("audio", &b3, new),
			"a re-heard track is a new read"
		);
		assert_ne!(
			key_of("audio", &b3, new),
			key_of("audio", &b3, ""),
			"…and no words at all is another"
		);
		// A full listen widens the head; the head is the key, so hearing
		// more of the recording re-reads it too — no version bump needed.
		assert_ne!(
			key_of("audio", &b3, "the first line"),
			key_of("audio", &b3, "the first line\nand the second"),
		);
		// The spellings before this one held no word, so neither is this
		// question: what they answered is never served over real lyrics.
		assert_ne!(
			key_of("audio", &b3, new),
			input_hash_versioned("lanli-look-sound-v1/audio", &b3)
		);
		assert_ne!(
			key_of("audio", &b3, new),
			input_hash_versioned("lanli-look-sound-v1", &b3),
			"nor the kind-blind key before it"
		);
	}

	/// **A hear moves tracks and nothing else.** A picture's look is the
	/// content hash — no listen can re-look at the household's photographs —
	/// and a text's read is the file's own head, which no listen touches.
	/// Only the `audio` arm reads the words at all.
	#[test]
	fn a_hear_bump_re_looks_at_no_picture_and_re_reads_no_text() {
		let b3 = b3("cd");
		let words = "the words a listen would have heard";
		assert_eq!(
			key_of("image", &b3, words),
			key_of("image", &b3, ""),
			"a picture is looked at once, whatever was heard"
		);
		assert_eq!(
			key_of("text", &b3, words),
			key_of("text", &b3, ""),
			"a document's read is its head, not a transcript"
		);
		assert_eq!(key_of("image", &b3, words), input_hash(&b3));
		assert_eq!(
			key_of("text", &b3, words),
			input_hash_versioned(&format!("{READ_VERSION}/text"), &b3),
			"and the words never reach the text's key"
		);
	}

	/// **A read of sound answers with no readable text.** `text` is a
	/// picture's (or a document head's); a track's words are what was
	/// *heard*, and a model handed the transcript echoes it back into
	/// `text` — the quote the record sheet drew under "Read as".
	#[test]
	fn a_sound_read_records_no_readable_text() {
		let mut look = parse_reply(
			r#"{"caption": "Mudvayne - Dig, a song", "tags": ["metal"],
			    "text": "I'm gonna go to the next step", "when": "2000",
			    "kind": "other"}"#,
		)
		.unwrap();
		assert_eq!(look.text.as_deref(), Some("I'm gonna go to the next step"));
		no_readable_text(&mut look);
		assert_eq!(look.text, None, "a song has nothing written in it");
		let j = judgment_of("small", &look, 1, 1);
		assert!(
			j.output.get("text").is_none(),
			"and the row carries no text either: {j:?}"
		);
		assert_eq!(j.look().unwrap().text, None);
		// What the words do support is kept whole.
		assert_eq!(look.caption, "Mudvayne - Dig, a song");
		assert_eq!(look.tags, ["metal"]);
		assert_eq!(look.when.as_deref(), Some("2000"));
	}

	/// **An older spelling is not read.** A look cached under a previous
	/// picture contract, or a read cached under the kind-blind key this
	/// fix replaced, is simply not there: [`crate::db::DB::look_of`] reads
	/// only the current [`key_of`], and the queue looks the content again.
	#[test]
	fn a_look_under_an_older_spelling_is_not_read() {
		use std::collections::BTreeMap;

		use crate::db::{DB, Facts};
		let b3 = b3("ab");
		let mut db = DB::default();
		db.replace_facts(
			[(b3, Facts {
				kind: "image".into(),
				name: "a.jpg".into(),
				media: "id_a".into(),
				owners: ["anna".to_string()].into(),
				..Default::default()
			})]
			.into_iter()
			.collect::<BTreeMap<_, _>>(),
		);
		let look = parse_reply(GOOD).unwrap();
		db.remember(
			input_hash_versioned("lanli-look-v1", &b3),
			judgment_of("small", &look, 1, 1),
		);
		assert_eq!(
			db.look_of("image", &b3),
			None,
			"the previous contract's key is not read"
		);
		db.remember(
			input_hash_versioned("lanli-look-sound-v1", &b3),
			judgment_of("small", &look, 1, 1),
		);
		assert_eq!(
			db.look_of("text", &b3),
			None,
			"the kind-blind read key before the kind was in it is not read"
		);
		assert!(
			db.look_candidates().contains(&b3),
			"so the queue reaches the content again"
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

	/// **Every body here asks for a bounded reply.** Unbounded, the same
	/// request that answers in 321 tokens can also repeat itself for 35,361
	/// (measured, 2026-10-14: thirty minutes of a household GPU, cancelled by
	/// the client's leash, nothing cached, the queue's head asked again next
	/// sweep). A reply the cap stops is named, not trimmed
	/// (`LookSpend::land`).
	#[test]
	fn every_body_the_look_asks_caps_the_reply() {
		let picture = request_body("small", "image/jpeg", b"\xFF\xD8");
		let text = request_body_text("small", "notes.txt", "the head of it");
		let heard = request_body_heard("small", "track.mp3", "", "the words heard");
		for body in [&picture, &text, &heard] {
			assert_eq!(
				body["max_tokens"].as_u64(),
				Some(LOOK_MAX_TOKENS),
				"a look waits for the model, but never for an unbounded one: {body}"
			);
		}
		// The door's own word for a body it stopped, not one the model ended.
		let finished = json!({ "choices": [{ "finish_reason": "tool_calls" }] });
		let cut = json!({ "choices": [{ "finish_reason": "length" }] });
		assert!(!cut_off(&finished));
		assert!(cut_off(&cut));
		assert!(
			!cut_off(&json!({})),
			"a body with no choices is not a claim about the cap"
		);
	}
}
