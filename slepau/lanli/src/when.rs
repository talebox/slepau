//! `POST /when` — the librarian reads a when, and a where, out of one
//! sentence a person wrote ("Diego's trip here last weekend", "put it in
//! resumes"), for the page's Save when its own parser found none. The
//! words and today's date, nothing else: no memory, no photo. What comes
//! back is a **suggestion** the person confirms — never applied on its
//! own, the same rule every date here lives by (a fabricated date is
//! worse than none, and a fabricated place is a file lost).

use common::household::{self, Tz};
use serde_json::{Value, json};

pub const SYSTEM_PROMPT: &str = "\
You read one sentence a person wrote about their files and split it in \
three: WHEN it happened, WHERE they want it filed, and the rest. The date \
is only what the words say, at their precision - a year, a month, or a \
day, never finer. Relative words (last weekend, the weekend before last, \
two summers ago, yesterday) count from today; a weekend is its Saturday. \
The place is a folder path, only when the sentence asks for one (put it \
in resumes; this goes under finances/taxes) - the person's own words for \
it, joined by /, nothing invented; null otherwise. The note is the \
sentence with the time and place words taken out and nothing else changed \
- the person's own words, their emoji included. If the sentence names no \
time, date is null; no place, place is null; the note is then the whole \
sentence.";

/// The one tool: the reading, typed by the box.
pub fn tool() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "read_when",
			"description": "Record the time and the place the sentence names (or that it names none) and the sentence without those words.",
			"parameters": {
				"type": "object",
				"properties": {
					"date": {
						"type": ["string", "null"],
						"description": "YYYY, YYYY-MM or YYYY-MM-DD - as precise as the sentence and no more - or null when it names no time.",
					},
					"place": {
						"type": ["string", "null"],
						"description": "A folder path the sentence asks for (resumes, finances/taxes), or null.",
					},
					"note": {
						"type": "string",
						"description": "The sentence with its time and place words removed, otherwise verbatim.",
					},
				},
				"required": ["date", "place", "note"],
			},
		},
	})
}

/// The request — OpenAI-compatible, non-streaming, temperature 0, today
/// in the words so "last weekend" has a from, and **the reply capped** the
/// way the look's and the judge's are: a date, a place and the person's own
/// sentence are a few dozen tokens, so this is eight times the honest reply
/// and still far inside the leash ([`crate::look::LOOK_MAX_TOKENS`] carries
/// the measurement that made every chat-shaped body here bounded).
pub fn request_body(model: &str, today: &str, text: &str) -> Value {
	json!({
		"model": model,
		"messages": [
			{ "role": "system", "content": SYSTEM_PROMPT },
			{ "role": "user", "content": format!("Today is {today}. The sentence: {text}") },
		],
		"tools": [tool()],
		"tool_choice": "required",
		"temperature": 0,
		"max_tokens": WHEN_MAX_TOKENS,
		"stream": false,
	})
}

/// A date, a place and the sentence itself — see [`request_body`].
pub const WHEN_MAX_TOKENS: u64 = 512;

/// `YYYY`, `YYYY-MM` or `YYYY-MM-DD`, on the civil calendar, 1000..=2999.
pub fn is_date(s: &str) -> bool {
	let parts: Vec<&str> = s.split('-').collect();
	if parts.is_empty() || parts.len() > 3 || parts[0].len() != 4 {
		return false;
	}
	let num = |p: &str, len: usize| {
		(p.len() == len && p.bytes().all(|b| b.is_ascii_digit()))
			.then(|| p.parse::<u32>().ok())
			.flatten()
	};
	let Some(y) = num(parts[0], 4) else {
		return false;
	};
	if !(1000..=2999).contains(&y) {
		return false;
	}
	let m = match parts.get(1) {
		None => return true,
		Some(p) => match num(p, 2) {
			Some(m) if (1..=12).contains(&m) => m,
			_ => return false,
		},
	};
	match parts.get(2) {
		None => true,
		Some(p) => match num(p, 2) {
			Some(d) => (1..=days_in(y, m)).contains(&d),
			None => false,
		},
	}
}

fn days_in(y: u32, m: u32) -> u32 {
	match m {
		1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
		4 | 6 | 9 | 11 => 30,
		_ if y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400)) => 29,
		_ => 28,
	}
}

/// One reading: the date the words named, the place they asked for, and
/// the words without either.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Reading {
	pub date: Option<String>,
	pub place: Option<String>,
	pub note: String,
}

/// The reading, out of the tool call's arguments: the date (`None` when the
/// sentence names no time) and the note; `Err` when the reply isn't the
/// shape — a named refusal, never a made-up date. An empty note falls back
/// to the sentence itself at the door.
pub fn parse_reply(text: &str) -> Result<Reading, String> {
	let text = text.trim();
	let text = text
		.strip_prefix("```")
		.map(|r| r.split_once('\n').map(|(_, b)| b).unwrap_or(r))
		.and_then(|r| r.strip_suffix("```"))
		.map(str::trim)
		.unwrap_or(text);
	let v: Value =
		serde_json::from_str(text).map_err(|_| "the reply wasn't JSON".to_string())?;
	let date = match &v["date"] {
		Value::Null => None,
		Value::String(s) => {
			let s = s.trim();
			if s.is_empty() || s.eq_ignore_ascii_case("null") || s.eq_ignore_ascii_case("none")
			{
				None
			} else if is_date(s) {
				Some(s.to_string())
			} else {
				return Err(format!("the reply's date wasn't one: {s}"));
			}
		},
		// A bare year comes back as a number from some boxes
		Value::Number(n) => match n.as_u64() {
			Some(y) if (1000..=2999).contains(&y) => Some(y.to_string()),
			_ => return Err(format!("the reply's date wasn't one: {n}")),
		},
		_ => return Err("the reply's date wasn't a string".into()),
	};
	let place = v["place"]
		.as_str()
		.map(crate::judge::clean_label)
		.filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case("null") && p.len() <= 120);
	let note = v["note"].as_str().unwrap_or_default().trim().to_string();
	Ok(Reading { date, place, note })
}

/// Today with its weekday — "Saturday, 2026-09-05" — **on the household's
/// clock** (`common::household`): the date-line the reader counts "last
/// weekend" back from, and it is the day the family is living in while the
/// box's own UTC day is already tomorrow (the owner's report, 2026-10-04 — the
/// assistant's sense of *now* ran five hours ahead of the person asking).
///
/// The zone is handed in rather than read here, so the cell says the same thing
/// on a laptop in New York and a build box in UTC — the way
/// `slepau/tavla/src/proxy.rs::current_time_context` takes its instant.
pub fn today_line(zone: Tz, secs: u64) -> String {
	household::at(zone, secs).format("%A, %Y-%m-%d").to_string()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn read(d: Option<&str>, n: &str) -> Reading {
		Reading {
			date: d.map(String::from),
			place: None,
			note: n.into(),
		}
	}

	#[test]
	fn a_reading_carries_the_place_the_words_asked_for() {
		let r =
			parse_reply(r#"{"date": null, "place": "resumes", "note": "put it"}"#).unwrap();
		assert_eq!(r.place.as_deref(), Some("resumes"));
		let r = parse_reply(r#"{"date": null, "place": " /finances/taxes/ ", "note": ""}"#)
			.unwrap();
		assert_eq!(
			r.place.as_deref(),
			Some("finances/taxes"),
			"tidied like a label"
		);
		let r =
			parse_reply(r#"{"date": "1999", "place": null, "note": "the lake"}"#).unwrap();
		assert_eq!(r.place, None);
		let r = parse_reply(r#"{"date": null, "place": "null", "note": "x"}"#).unwrap();
		assert_eq!(r.place, None, "a spelled-out null is none");
	}

	#[test]
	fn a_reading_is_a_date_at_the_sentences_precision_and_the_rest() {
		assert_eq!(
			parse_reply(r#"{"date": "1999-07", "note": "the lake"}"#),
			Ok(read(Some("1999-07"), "the lake"))
		);
		assert_eq!(
			parse_reply(r#"{"date": "2026-08-29", "note": "Diego's trip here :)"}"#),
			Ok(read(Some("2026-08-29"), "Diego's trip here :)"))
		);
		assert_eq!(
			parse_reply(r#"{"date": null, "note": "my cats"}"#),
			Ok(read(None, "my cats"))
		);
		assert_eq!(parse_reply(r#"{"date": "none"}"#), Ok(read(None, "")));
		assert_eq!(
			parse_reply(
				"```json
{\"date\": \"1999\", \"note\": \"\"}
```"
			),
			Ok(read(Some("1999"), ""))
		);
		assert_eq!(
			parse_reply(r#"{"date": 1999, "note": "the lake"}"#),
			Ok(read(Some("1999"), "the lake"))
		);
		assert!(parse_reply(r#"{"date": "the 90s"}"#).is_err());
		assert!(parse_reply(r#"{"date": "1999-13"}"#).is_err());
		assert!(parse_reply("Sure! It was in 1999.").is_err());
	}

	#[test]
	fn the_calendar_is_civil() {
		assert!(is_date("2000-02-29"));
		assert!(!is_date("1999-02-29"));
		assert!(!is_date("1999-04-31"));
		assert!(!is_date("99"));
		assert!(!is_date("1999-7"));
	}

	#[test]
	fn today_reads_off_the_households_clock() {
		let utc: Tz = "UTC".parse().unwrap();
		let ny: Tz = "America/New_York".parse().unwrap();
		assert_eq!(today_line(utc, 0), "Thursday, 1970-01-01");
		assert_eq!(today_line(utc, 1_788_573_397), "Saturday, 2026-09-05");
		// The instant this whole change is about — the box's own line,
		// `2026-10-04T01:20Z` — is still Saturday the 3rd at the family's table,
		// and Sunday the 4th only on the machine's UTC clock.
		assert_eq!(today_line(ny, 1_791_076_800), "Saturday, 2026-10-03");
		assert_eq!(today_line(utc, 1_791_076_800), "Sunday, 2026-10-04");
	}

	#[test]
	fn the_request_carries_today_and_the_tool() {
		let b = request_body("big", "Saturday, 2026-09-05", "Diego's trip last weekend");
		assert_eq!(b["tools"][0]["function"]["name"], "read_when");
		assert_eq!(b["tool_choice"], "required");
		assert!(
			b["messages"][1]["content"]
				.as_str()
				.unwrap()
				.starts_with("Today is Saturday, 2026-09-05.")
		);
	}
}
