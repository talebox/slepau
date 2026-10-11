//! The listen — the librarian's ears (`docs/lanli.md`, "The look, told
//! facts and search"): every audio file, and every video's soundtrack,
//! sent once to a transcriber as the first minute the box renders for it
//! (a 16 kHz mono WAV, read in process since stage 3 — the
//! `/librarian/hear/{b3}?secs=…` door retired with the listener), for its
//! words. A song comes back as its lyrics, a hearing as its
//! opening lines — the one evidence that tells two tracks with strange
//! names apart before anyone plays them.
//!
//! The honesty rules, the look's:
//!
//! - **cached by a capability and a content hash** — blake3([`models::HEAR`]
//!   ‖ NUL ‖ [`HEAR_VERSION`] ‖ NUL ‖ b3): the input *is* the sound, and it
//!   can't change under its hash. One listen forever, on any machine — and
//!   the key names the capability, never the row behind it: which row
//!   answers `models.hear` today is a mutable binding, and a swap must
//!   not re-key the house.
//! - **budgeted** — `kurji.hearings_per_task` listens per
//!   sweep, spoken-about first, the gallery before the attic, newest
//!   first; metered as `lanli_hear`.
//! - **refusals are named** — nothing to hear ([`NO_SOUND`]: the door
//!   said 415), words that never came ([`NOTHING_HEARD`]: silence, or an
//!   instrumental minute) and an excerpt past [`EXCERPT_BYTES_MAX`] are
//!   final; an excerpt that isn't there yet (404), a transcriber's answer
//!   past the reply's own cap ([`REPLY_TOO_BIG`]) or a reply that isn't
//!   the shape cools off for [`smuni::judgment::REFUSAL_TTL_SECS`] and is
//!   asked again. Never a made-up transcript.
//! - **the door is the transcriber's own** — whisper.cpp's `POST
//!   /inference` and OpenAI's `/v1/audio/transcriptions` take the same
//!   multipart (`file`, `response_format=json`, a `model` when one is
//!   named) and answer the same `{text}`; the row's URL is the whole address
//!   (`common::models::ask`, `models.hear`).
//!
//! Everything here is pure (hashing, parsing, finality); the HTTP half
//! lives in `slepau/kurji/src/derive/pass.rs`, where the budget is spent.

use common::models;
use serde_json::{Value, json};
use smuni::judgment::Judgment;

use crate::db::B3;

/// The contract's version — the cache key's first half. Changing the
/// excerpt's length or what counts as a word must bump this.
pub const HEAR_VERSION: &str = "lanli-hear-v1";

/// Seconds from the top the transcriber hears. Part of the contract
/// [`HEAR_VERSION`] versions.
pub const EXCERPT_SECS: u32 = 60;

/// The most bytes one excerpt may weigh — a minute of 16 kHz mono PCM is
/// under two; past this, a named, final refusal.
pub const EXCERPT_BYTES_MAX: usize = 8 * 1024 * 1024;

/// Chars of transcript kept — a minute of speech is well under it.
pub const TEXT_MAX: usize = 1500;

/// The final refusal: media has nothing to hear in this content (415).
pub const NO_SOUND: &str = "nothing to hear";

/// The final refusal: the transcriber heard no words — silence, or a
/// minute with no one speaking.
pub const NOTHING_HEARD: &str = "no words in the first minute";

/// The final refusal: the excerpt outweighs [`EXCERPT_BYTES_MAX`].
pub const TOO_BIG: &str = "the excerpt is too big to send";

/// The cooling-off refusal: the transcriber answered a minute of sound
/// with a body past `slepau/kurji/src/derive/pass.rs`'s `REPLY_BYTES_MAX`
/// — a door misbehaving
/// about *this* answer, not a fact about the sound, so it cools off and is
/// asked again rather than wearing the excerpt cap's final sentence.
pub const REPLY_TOO_BIG: &str = "the transcriber's answer was too big to keep";

/// The cooling-off refusal: the excerpt wasn't there (404) — a record
/// mid-GC, a media without the door yet. Asked again after the TTL.
pub const NO_EXCERPT: &str = "media had no excerpt for it";

/// The kinds the listen reaches: sound, and the sound in a video.
pub fn hears(kind: &str) -> bool { matches!(kind, "audio" | "video") }

/// Is this cached refusal forever, or just cooling off?
pub fn final_refusal(reason: &str) -> bool {
	matches!(reason, NO_SOUND | NOTHING_HEARD | TOO_BIG)
}

/// The judgment cache's key: blake3([`models::HEAR`] ‖ NUL ‖
/// [`HEAR_VERSION`] ‖ NUL ‖ content hash), hex. The capability rides it as
/// the knob's spelling, never the row it is bound to — a bound name is a
/// mutable binding (see [`smuni::judgment::key_for`]).
pub fn input_hash(b3: &B3) -> B3 {
	B3::of_key(smuni::judgment::key_for(
		models::HEAR,
		HEAR_VERSION,
		&b3.hex(),
	))
}

/// What a well-behaved reply parses into: the words, one line.
#[derive(Debug, PartialEq, Default, Clone)]
pub struct Heard {
	pub text: String,
}

/// Strict-JSON parse of the transcriber's reply — `{text}`. Whitespace
/// collapses to one line; a stage direction standing alone
/// (`[BLANK_AUDIO]`, `(music)`) is no words, and no words is a **named**
/// refusal — never a made-up transcript.
pub fn parse_reply(text: &str) -> Result<Heard, String> {
	let v: Value =
		serde_json::from_str(text.trim()).map_err(|_| "the reply wasn't JSON".to_string())?;
	let words = v["text"]
		.as_str()
		.ok_or("the reply had no text")?
		.split_whitespace()
		.collect::<Vec<_>>()
		.join(" ");
	if words.is_empty() || is_stage_direction(&words) {
		return Err(NOTHING_HEARD.into());
	}
	Ok(Heard {
		text: words.chars().take(TEXT_MAX).collect(),
	})
}

/// `[BLANK_AUDIO]`, `(music)`, `[ Silence ]` — a transcriber's way of
/// saying nothing was said, in brackets, and nothing outside them.
fn is_stage_direction(words: &str) -> bool {
	let mut depth = 0i32;
	for c in words.chars() {
		match c {
			'[' | '(' => depth += 1,
			']' | ')' => depth -= 1,
			c if depth <= 0 && !c.is_whitespace() => return false,
			_ => {},
		}
	}
	true
}

/// A good listen as a cache row.
pub fn judgment_of(model: &str, heard: &Heard, when: u64) -> Judgment {
	Judgment {
		model: model.into(),
		output: json!({ "heard": heard.text }),
		tokens: 0,
		when,
	}
}

/// What the listen heard, read back off a cached row
/// ([`smuni::judgment::Judgment`]).
pub trait Listened {
	/// The listen this row carries, when it is one (and not a refusal).
	fn heard(&self) -> Option<Heard>;
}

impl Listened for Judgment {
	fn heard(&self) -> Option<Heard> {
		let text = self.output.get("heard")?.as_str()?.to_string();
		Some(Heard { text })
	}
}

#[cfg(test)]
mod tests {
	use smuni::judgment::refusal;

	use super::*;
	use crate::db::b3;

	#[test]
	fn words_come_back_as_one_line_and_silence_is_a_named_refusal() {
		let heard = parse_reply(
			r#"{"text":" Our next case is Google versus Singular.\n May it please the court.\n"}"#,
		)
		.unwrap();
		assert_eq!(
			heard.text,
			"Our next case is Google versus Singular. May it please the court."
		);
		assert_eq!(parse_reply(r#"{"text":"  "}"#), Err(NOTHING_HEARD.into()));
		assert_eq!(
			parse_reply(r#"{"text":"[BLANK_AUDIO]"}"#),
			Err(NOTHING_HEARD.into())
		);
		assert_eq!(
			parse_reply(r#"{"text":" (music) [ Silence ]"}"#),
			Err(NOTHING_HEARD.into())
		);
		assert!(parse_reply(r#"{"text":"(music) then a word"}"#).is_ok());
		assert_eq!(parse_reply("not json"), Err("the reply wasn't JSON".into()));
		assert_eq!(
			parse_reply(r#"{"words":"x"}"#),
			Err("the reply had no text".into())
		);
		let long = format!(r#"{{"text":"{}"}}"#, "a ".repeat(2000));
		assert_eq!(parse_reply(&long).unwrap().text.chars().count(), TEXT_MAX);
	}

	#[test]
	fn a_listen_rides_the_cache_and_a_refusal_is_not_one() {
		let row = judgment_of(
			"whisper",
			&Heard {
				text: "hello".into(),
			},
			5,
		);
		assert_eq!(row.heard().unwrap().text, "hello");
		assert!(refusal("whisper", NO_SOUND, 5).heard().is_none());
		assert!(final_refusal(NO_SOUND) && final_refusal(NOTHING_HEARD));
		assert!(final_refusal(TOO_BIG), "past the excerpt cap, for good");
		assert!(
			!final_refusal(REPLY_TOO_BIG),
			"an oversized answer is the door's, not the excerpt's — asked again"
		);
		assert_ne!(TOO_BIG, REPLY_TOO_BIG);
		assert!(!final_refusal(NO_EXCERPT));
		assert_ne!(input_hash(&b3("aa")), input_hash(&b3("ab")));
		assert!(hears("audio") && hears("video") && !hears("image"));
	}
}
