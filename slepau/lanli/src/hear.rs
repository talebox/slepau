//! The listen — the librarian's ears (`docs/lanli.md`, "The look, told
//! facts and search"): every audio file, and every video's soundtrack,
//! sent once to a transcriber as the first **ten minutes** the box renders
//! for it (a 16 kHz mono WAV, read in process), for its words. A song comes
//! back as its lyrics, a hearing as its opening lines — the one evidence
//! that tells two tracks with strange names apart before anyone plays them.
//!
//! A recording longer than one request's worth is heard in **spans** — one
//! model call each, appended into one WebVTT artifact with running offsets
//! — but only when a person asks for the whole of it ([`version_of`]`(true)`
//! against the excerpt's `@hear:<HEAR_VERSION>`). The automatic listen never
//! walks a two-hour recording on its own.
//!
//! The honesty rules, the look's:
//!
//! - **cached by a capability and a content hash** — blake3([`models::HEAR`]
//!   ‖ NUL ‖ the contract ([`version_of`]) ‖ NUL ‖ b3): the input *is* the
//!   sound, and it can't change under its hash. One listen forever, on any
//!   machine — and the key names the capability, never the row behind it:
//!   which row answers `models.hear` today is a mutable binding, and a swap
//!   must not re-key the house. The contract carries **which listen** it is,
//!   so a ten-minute excerpt is never read as a whole recording.
//! - **budgeted** — `kurji.hearings_per_task` listens per
//!   sweep, spoken-about first, the gallery before the attic, newest
//!   first; metered as `lanli_hear`.
//! - **refusals are named** — nothing to hear ([`NO_SOUND`]: the door
//!   said 415), words that never came ([`NOTHING_HEARD`]: silence, or an
//!   instrumental excerpt) and an excerpt past [`EXCERPT_BYTES_MAX`] are
//!   final; an excerpt that isn't there yet (404), a transcriber's answer
//!   past the reply's own cap ([`REPLY_TOO_BIG`]) or a reply that isn't
//!   the shape cools off for [`smuni::judgment::REFUSAL_TTL_SECS`] and is
//!   asked again. Never a made-up transcript.
//! - **the door is the transcriber's own** — whisper.cpp's `POST
//!   /inference` and OpenAI's `/v1/audio/transcriptions` take the same
//!   multipart (`file`, `response_format=vtt`, a `model` when one is
//!   named); the row's URL is the whole address (`common::models::ask`,
//!   `models.hear`).
//!
//! Everything here is pure (hashing, parsing, finality); the HTTP half
//! lives in `slepau/kurji/src/derive/pass.rs`, where the budget is spent.

use common::models;
use serde_json::{Value, json};
use smuni::judgment::Judgment;

use crate::db::B3;

/// The contract's version — the cache key's first half. Changing the
/// excerpt's length, the door's format or what counts as a word must bump
/// this: an old artifact is not read as a new one.
///
/// **v3 is the door's own change** (2026-11-02): the box's `models.hear` binding
/// moved off the whisper.cpp `/inference` machine and onto a `tiny-asr` door, and
/// the v2 artifacts are whisper's — including the ones it *invented* over music
/// (a repeated line per cue through an instrumental passage, then fabricated
/// lyrics; `docs/transcription.md`). A listen's words are only worth keeping
/// while the thing that heard them is the thing that would hear them now, so v3
/// re-asks every recording rather than leaving a hallucination standing under a
/// door that would not have said it.
///
/// **And a bump here re-reads every track it re-heard.** A sound read's
/// key carries the words it read (`crate::look::key_of`'s sound arm), so
/// the caption, tags and "Read as" a record wears follow its transcript
/// instead of outliving it — v3's real lyrics took the whisper-era
/// caption with them, which is what v1 of the read's key could not do.
/// A re-hear that answers the very same words re-reads nothing.
pub const HEAR_VERSION: &str = "lanli-hear-v3";

/// Seconds from the top the transcriber hears, automatically. Part of the
/// contract [`HEAR_VERSION`] versions. Longer than this is heard only when
/// a person asks for the whole recording.
pub const EXCERPT_SECS: u32 = 600;

/// The excerpt **renderer's** own recipe — mono 16 kHz PCM WAV, from an
/// offset for `secs`. Names the excerpt artifact's key
/// (`@hear:excerpt:<EXCERPT_VERSION>:<offset>:<secs>`), so changing how an
/// excerpt is rendered re-renders instead of serving the old bytes.
pub const EXCERPT_VERSION: &str = "lanli-excerpt-v1";

/// Seconds one model call carries when a whole recording is walked in
/// spans. The **deadline** sets this, not the body: the loop's per-call
/// deadline is a few minutes and the door measures a few seconds per
/// audio-minute, so two minutes of sound per call leaves room to spare
/// ([`docs/transcription.md`]).
pub const SPAN_SECS: u32 = 120;

/// The most bytes one excerpt may weigh — ten minutes of 16 kHz mono PCM
/// is under twenty; past this, a named, final refusal.
pub const EXCERPT_BYTES_MAX: usize = 32 * 1024 * 1024;

/// Chars of transcript kept in the row — a bounded head, well under any
/// listen. The artifact carries the words whole ([`head`]).
pub const TEXT_MAX: usize = 1500;

/// The final refusal: media has nothing to hear in this content (415).
pub const NO_SOUND: &str = "nothing to hear";

/// The final refusal: the transcriber heard no words — silence, or an
/// excerpt with no one speaking.
pub const NOTHING_HEARD: &str = "no words in what was heard";

/// The final refusal: the excerpt outweighs [`EXCERPT_BYTES_MAX`].
pub const TOO_BIG: &str = "the excerpt is too big to send";

/// The cooling-off refusal: the transcriber answered sound with a body
/// past `slepau/kurji/src/derive/pass.rs`'s `REPLY_BYTES_MAX` — a door
/// misbehaving about *this* answer, not a fact about the sound, so it
/// cools off and is asked again rather than wearing the excerpt cap's
/// final sentence.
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

/// **Which listen** a contract names: the automatic excerpt, or the whole
/// recording a person asked for. Both are [`HEAR_VERSION`] under the same
/// capability; the suffix is what keeps a truncated listen from ever being
/// read as a whole one.
pub fn version_of(full: bool) -> String {
	if full {
		format!("{HEAR_VERSION}:full")
	} else {
		HEAR_VERSION.to_string()
	}
}

/// The judgment cache's key: blake3([`models::HEAR`] ‖ NUL ‖ the contract
/// ([`version_of`]) ‖ NUL ‖ content hash), hex. The capability rides it as
/// the knob's spelling, never the row it is bound to — a bound name is a
/// mutable binding (see [`smuni::judgment::key_for`]).
pub fn input_hash(b3: &B3, full: bool) -> B3 {
	B3::of_key(smuni::judgment::key_for(
		models::HEAR,
		&version_of(full),
		&b3.hex(),
	))
}

/// One cue of a WebVTT body — milliseconds from the recording's own top.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Cue {
	pub start_ms: u64,
	pub end_ms: u64,
	pub text: String,
}

impl Cue {
	/// This cue, placed `offset_ms` further down the recording — how the
	/// spans of a long listen become one artifact.
	pub fn shifted(&self, offset_ms: u64) -> Cue {
		Cue {
			start_ms: self.start_ms + offset_ms,
			end_ms: self.end_ms + offset_ms,
			text: self.text.clone(),
		}
	}
}

/// What a well-behaved reply parses into: the words one line, and the cues
/// when the door gave them.
#[derive(Debug, PartialEq, Default, Clone)]
pub struct Heard {
	/// The words, whitespace collapsed to one line — the whole of them, not
	/// the head. The row keeps [`head`]; the artifact keeps every char.
	pub text: String,
	/// The door's own cues. Empty when the body carried none (a json
	/// `{text}` reply, or a VTT body with no timings) — the artifact then
	/// stands as one cue over the span it answers for.
	pub cues: Vec<Cue>,
}

/// The head the row keeps — the first [`TEXT_MAX`] chars of the words.
pub fn head(text: &str) -> String { text.chars().take(TEXT_MAX).collect() }

/// How many spans a recording of `secs` takes when a person asks for the
/// whole of it. Always at least one.
pub fn span_count(secs: f32) -> u32 { ((secs / SPAN_SECS as f32).ceil() as u32).max(1) }

/// Where span `i` starts, in seconds from the recording's top.
pub fn span_offset(i: u32) -> u32 { i * SPAN_SECS }

/// Strict parse of the transcriber's reply.
///
/// The door is asked `response_format=vtt`, so the shape is a WebVTT body
/// whose cue texts are the words. The parse is honest about the two bodies
/// a door may actually answer:
///
/// - a **VTT body with cues** — the cues are kept, the joined cue texts are
///   the words; a `WEBVTT` header with no `-->` at all is a body with no
///   cues; and
/// - a **json `{text}` body** — whisper.cpp's `/inference` ignores the
///   format and answers this; read as one cue-less run of words.
///
/// Whitespace collapses to one line; a stage direction standing alone
/// (`[BLANK_AUDIO]`, `(music)`) is no words, and no words is a **named**
/// refusal — never a made-up transcript.
pub fn parse_reply(body: &str) -> Result<Heard, String> {
	let body = body.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
	let heard = if body.starts_with("WEBVTT") {
		parse_vtt(body)
	} else if let Ok(v) = serde_json::from_str::<Value>(body) {
		// A json body must carry `text`; the whisper.cpp shape. Anything
		// else json is not an answer about words.
		let text = v
			.get("text")
			.and_then(Value::as_str)
			.ok_or("the reply had no text")?;
		Heard {
			text: collapse(text),
			cues: Vec::new(),
		}
	} else {
		// Neither shape: the door answered something that is neither the
		// WebVTT it was asked for nor whisper.cpp's own `{text}`. Refused
		// by name — never read as words, which is how a garbled body
		// becomes a made-up transcript.
		return Err("the reply wasn't webvtt".into());
	};
	if heard.text.is_empty() || is_stage_direction(&heard.text) {
		return Err(NOTHING_HEARD.into());
	}
	Ok(heard)
}

/// A WebVTT body: the cues when it has them, the words either way.
fn parse_vtt(body: &str) -> Heard {
	let mut cues: Vec<Cue> = Vec::new();
	let mut loose: Vec<String> = Vec::new();
	for block in body.split("\n\n") {
		let mut lines = block.lines().filter(|l| !l.trim().is_empty());
		let Some(first) = lines.next() else { continue };
		let first = first.trim();
		if first.starts_with("WEBVTT")
			|| first.starts_with("NOTE")
			|| first.starts_with("STYLE")
			|| first.starts_with("REGION")
		{
			// The header and its blocks are not words. A `WEBVTT` line
			// carrying header metadata is still the header.
			continue;
		}
		// A cue: `start --> end [settings]`, then its text lines.
		if let Some((start, end)) = timing(first) {
			let text = collapse(&lines.collect::<Vec<_>>().join(" "));
			if !text.is_empty() {
				cues.push(Cue {
					start_ms: start,
					end_ms: end,
					text,
				});
			}
		} else {
			// No timing: a body with no cues. Keep every line as words.
			loose.push(first.to_string());
			for line in lines {
				loose.push(line.to_string());
			}
		}
	}
	if cues.is_empty() {
		let text = collapse(&loose.join(" "));
		// The header alone, or a cue-less body: no cues, just the words.
		return Heard { text, cues };
	}
	let text = collapse(
		&cues
			.iter()
			.map(|c| c.text.as_str())
			.collect::<Vec<_>>()
			.join(" "),
	);
	Heard { text, cues }
}

/// One WebVTT timing line → `(start_ms, end_ms)`, settings ignored.
fn timing(line: &str) -> Option<(u64, u64)> {
	let (start, rest) = line.split_once("-->")?;
	let end = rest.split_whitespace().next()?;
	Some((parse_time(start.trim())?, parse_time(end.trim())?))
}

/// `HH:MM:SS.mmm`, `MM:SS.mmm` or `SS.mmm` → milliseconds.
fn parse_time(s: &str) -> Option<u64> {
	let (hms, frac) = match s.split_once('.') {
		Some((hms, frac)) => (hms, frac),
		None => (s, ""),
	};
	let ms: u64 = match frac {
		"" => 0,
		_ => {
			let mut digits = frac.chars().take(3).collect::<String>();
			while digits.len() < 3 {
				digits.push('0');
			}
			digits.parse().ok()?
		},
	};
	let parts: Vec<&str> = hms.split(':').collect();
	let (h, m, sec) = match parts.as_slice() {
		[h, m, s] => (
			h.parse::<u64>().ok()?,
			m.parse::<u64>().ok()?,
			s.parse::<u64>().ok()?,
		),
		[m, s] => (0, m.parse::<u64>().ok()?, s.parse::<u64>().ok()?),
		[s] => (0, 0, s.parse::<u64>().ok()?),
		_ => return None,
	};
	Some(((h * 3600 + m * 60 + sec) * 1000) + ms)
}

/// `HH:MM:SS.mmm` for a WebVTT cue line.
pub fn vtt_time(ms: u64) -> String {
	format!(
		"{:02}:{:02}:{:02}.{:03}",
		ms / 3_600_000,
		(ms / 60_000) % 60,
		(ms / 1000) % 60,
		ms % 1000
	)
}

/// The canonical artifact: a WebVTT body from cues. The one place bytes a
/// player can use are minted.
pub fn vtt(cues: &[Cue]) -> String {
	let mut out = String::from("WEBVTT\n\n");
	for cue in cues {
		out.push_str(&format!(
			"{} --> {}\n{}\n\n",
			vtt_time(cue.start_ms),
			vtt_time(cue.end_ms),
			cue.text
		));
	}
	out
}

/// The plain-text **projection** of a canonical: the same words, timings
/// dropped. One cue of the canonical a line. Never a second model call.
pub fn text_of(cues: &[Cue]) -> String {
	let mut out = String::new();
	for cue in cues {
		out.push_str(&cue.text);
		out.push('\n');
	}
	out
}

/// Whitespace (and the newlines a transcriber sprinkles) collapsed to one
/// line, trimmed.
fn collapse(s: &str) -> String { s.split_whitespace().collect::<Vec<_>>().join(" ") }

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

/// A good listen as a cache row. The row keeps the **head** ([`head`]);
/// the artifact the pass lands keeps the words whole.
pub fn judgment_of(model: &str, heard: &Heard, when: u64) -> Judgment {
	Judgment {
		model: model.into(),
		output: json!({ "heard": head(&heard.text) }),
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
		Some(Heard {
			text,
			cues: Vec::new(),
		})
	}
}

#[cfg(test)]
mod tests {
	use smuni::judgment::refusal;

	use super::*;
	use crate::db::b3;

	#[test]
	fn a_vtt_body_becomes_cues_and_words_and_a_json_body_is_one_run() {
		// The door's own answer: what a model asked for `response_format=vtt`
		// hands back. Its cues are the model's windows, and the words are
		// their joined text.
		let heard = parse_reply(
			"WEBVTT\n\n\
			 00:00:00.000 --> 00:00:28.000\nOur next case is Google versus Singular.\n\n\
			 00:00:28.000 --> 00:00:56.000 align:start\nMay it please the court.\n",
		)
		.unwrap();
		assert_eq!(
			heard.text,
			"Our next case is Google versus Singular. May it please the court."
		);
		assert_eq!(heard.cues.len(), 2);
		assert_eq!(heard.cues[0].start_ms, 0);
		assert_eq!(heard.cues[1].end_ms, 56_000);
		// A cue-less VTT body is words with no cues
		let bare = parse_reply("WEBVTT\n\na run of words\non two lines\n").unwrap();
		assert_eq!(bare.text, "a run of words on two lines");
		assert!(bare.cues.is_empty());
		// …and a json `{text}` body — whisper.cpp's own shape — is one run
		let json = parse_reply(r#"{"text":" A hearing.\n"}"#).unwrap();
		assert_eq!(json.text, "A hearing.");
		assert!(json.cues.is_empty());
	}

	#[test]
	fn words_come_back_as_one_line_and_silence_is_a_named_refusal() {
		assert_eq!(parse_reply(r#"{"text":"  "}"#), Err(NOTHING_HEARD.into()));
		assert_eq!(
			parse_reply(r#"{"text":"[BLANK_AUDIO]"}"#),
			Err(NOTHING_HEARD.into())
		);
		assert_eq!(
			parse_reply(r#"{"text":" (music) [ Silence ]"}"#),
			Err(NOTHING_HEARD.into())
		);
		assert_eq!(
			parse_reply("WEBVTT\n\n00:00:00.000 --> 00:00:30.000\n[ Silence ]\n"),
			Err(NOTHING_HEARD.into())
		);
		assert!(parse_reply(r#"{"text":"(music) then a word"}"#).is_ok());
		assert_eq!(
			parse_reply("not json"),
			Err("the reply wasn't webvtt".into())
		);
		assert_eq!(
			parse_reply(r#"{"words":"x"}"#),
			Err("the reply had no text".into()),
			"json without a text field is not the shape"
		);
		// The words are whole; the head is what is bounded
		let long = "a ".repeat(2000);
		let heard = parse_reply(&format!(r#"{{"text":"{long}"}}"#)).unwrap();
		assert_eq!(heard.text.chars().count(), 3999);
		assert_eq!(head(&heard.text).chars().count(), TEXT_MAX);
	}

	#[test]
	fn a_cue_can_be_placed_further_down_and_rendered_as_vtt_or_text() {
		let cue = Cue {
			start_ms: 0,
			end_ms: 28_000,
			text: "hello there".into(),
		};
		let moved = cue.shifted(120_000);
		assert_eq!((moved.start_ms, moved.end_ms), (120_000, 148_000));
		assert_eq!(moved.text, "hello there");
		let body = vtt(&[cue.clone(), moved.clone()]);
		assert!(body.starts_with("WEBVTT\n\n"));
		assert!(body.contains("00:00:00.000 --> 00:00:28.000\nhello there"));
		assert!(body.contains("00:02:00.000 --> 00:02:28.000\nhello there"));
		assert_eq!(text_of(&[cue, moved]), "hello there\nhello there\n");
	}

	#[test]
	fn a_ten_minute_excerpt_is_spans_of_the_whole_recording() {
		assert_eq!(EXCERPT_SECS, 600);
		assert_eq!(span_count(1.0), 1);
		assert_eq!(span_count(600.0), 5, "120s spans");
		assert_eq!(span_count(7200.0), 60, "a two-hour hearing is sixty calls");
		assert_eq!(span_offset(40), 4800);
	}

	#[test]
	fn a_listen_rides_the_cache_and_a_refusal_is_not_one() {
		let row = judgment_of(
			"whisper",
			&Heard {
				text: "hello".into(),
				cues: vec![],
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
		assert_ne!(input_hash(&b3("aa"), false), input_hash(&b3("ab"), false));
		assert_ne!(
			input_hash(&b3("aa"), false),
			input_hash(&b3("aa"), true),
			"the excerpt's key is not the whole recording's"
		);
		assert!(hears("audio") && hears("video") && !hears("image"));
	}
}
