//! `read` — **the model's own read of the household's library**, one record
//! or several at once (the owner's ask: *the tools … shouldn't be handing the
//! model an entire file's contents uncapped (it should be only when the model
//! asks for it)*).
//!
//! The ask is an array — `ids`, one or more media ids or `/kurji/<id>` urls —
//! and the answer is per id, **in the order asked**: one unreadable record
//! answers with its own error beside the records that read, and never
//! silences them. Every per-read knob (`all`, a slice, a page, one `field`)
//! applies to each id in the ask; a `b3` hashes one record and answers only
//! for the record it names. Reading many at once is bounded
//! too: one ask reads at most [`MAX_IDS`] records and returns at most
//! [`TOTAL_TEXT`] bytes of text across them, and whatever the bound leaves out
//! is named rather than silently dropped.
//!
//! A named record — a file someone attached, a photo a search found, a note
//! in the transcript — is read the one way [`crate::read`] defines, and no
//! wider: **words** come back as the default read (the first 80 lines or
//! 8 KiB, whichever cap is hit first, and an outline of what was left), and
//! the model asks for more with a slice, `all`, a page, or one named field.
//! **A picture, a video, a song** are never handed back as bytes: the answer
//! is what the household already knows about the record.
//!
//! Everything is asked of the doors that already answer it, with the asking
//! user's own token — never a second path, never a privilege of this tool:
//!
//! - **kurji's record route** (`HEAD /kurji/{id}`, and `GET …?raw=true` /
//!   `?type=text/plain` for the bytes) says the type, the size and a
//!   document's page count — the same three the resolver reads.
//! - **lanli's `/about?b3=`** says what the household knows by looking and
//!   listening: the caption, the tags, the text seen in a picture, the heard
//!   minute, and what people told it. It answers by b3 (the hash
//!   `find_photos` hands beside the id), which is why a read by b3 also names
//!   the record: `about` says the media id.
//!
//! Nothing is invented. A field no door answers — a record's width, a clip's
//! duration — is simply not offered, because the only way to add it would be
//! a second copy of kurji's probe or a door that does not exist.

use std::io::Read;

use serde_json::{Map, Value, json};

use super::{http_client, lanli_client::get_json};
use crate::{engine::context::ToolContext, read, types::media_id};

/// The fields the record's own route answers, before the librarian is asked.
const OWN_FIELDS: [&str; 4] = ["kind", "mime", "size", "pages"];

/// The most one fetch of a record's bytes takes — [`read::MAX_FETCH`]'s own
/// bound, named here because this is where the wire call happens.
const FETCH: usize = read::MAX_FETCH;

/// The most records one ask reads. A record's own metadata is small, but a
/// thousand ids would still be a thousand `HEAD`s and a reply nobody asked
/// for; the rest of an over-long ask are named in their own entries.
const MAX_IDS: usize = 32;

/// The most text one ask returns across all the records it names — the same
/// byte count the resolver takes a default read by ([`read::READ_BYTES`]),
/// so a batch cannot cost the prompt more than a handful of single reads.
/// Only an ask with several ids is bounded here: a lone record keeps its own
/// bound (the default read, or [`read::MAX_FETCH`] for an explicit ask).
const TOTAL_TEXT: usize = read::READ_BYTES;

pub fn definition() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "read",
			"description": "Read one or more records from the household's library — a file someone attached, a photo a search found, a note, a report. Give `ids`: an array of media ids or /kurji/<id> urls. The answer comes back per id, in the order asked, and a bad id answers its own error without spoiling the others. Add the b3 hash find_photos handed beside an id to also get what the librarian knows (the caption, the text seen in a picture, the minute it heard) — a b3 hashes one record, so in a batch it answers for the record it names and for no other. With no other argument you get the default read: for words, the first 80 lines or 8 KiB — whichever comes first — and a note of how much was left; for a picture, a video, a song or anything else, what the household already knows about it, never the raw bytes. Ask for more with `all`, a `from_line`/`lines` slice, a `from_byte`/`bytes` slice, a `page`, or one `field`; each applies to every id in the ask. One ask reads at most 32 records and returns at most 64 KiB of their text — beyond that, what was left is named, not dropped.",
			"parameters": {
				"type": "object",
				"properties": {
					"ids": {
						"type": "array",
						"items": {"type": "string"},
						"description": "The records to read, one or more: a media id (a proquint like `hobab_dabab_kizuz_bogab`) or its `/kurji/<id>` url. Each is answered in the order given."
					},
					"b3": {
						"type": "string",
						"description": "The record's full b3 hash (find_photos gives it beside the id) — what reaches the librarian's caption, tags, and what it saw or heard in the record."
					},
					"field": {
						"type": "string",
						"enum": ["kind", "mime", "size", "pages", "caption", "tags", "seen_text", "heard", "when", "told"],
						"description": "Ask for one known thing instead of the read. The first four are the record's own; the rest are the librarian's and need a b3."
					},
					"all": {
						"type": "boolean",
						"description": "The whole text instead of the default read. A long record answers what one fetch holds and says so."
					},
					"from_line": {
						"type": "integer",
						"description": "First line of a slice, 1-based."
					},
					"lines": {
						"type": "integer",
						"description": "How many lines a slice takes (default 80)."
					},
					"from_byte": {
						"type": "integer",
						"description": "First byte of a byte slice, 0-based."
					},
					"bytes": {
						"type": "integer",
						"description": "How many bytes a byte slice takes (default 8192)."
					},
					"page": {
						"type": "integer",
						"description": "A page of a document's extracted words, 1-based."
					}
				},
				"required": []
			}
		}
	})
}

pub fn run(args: Value, ctx: &ToolContext) -> Value {
	let Some(cookie) = ctx.auth_cookie.as_deref() else {
		return json!({"error": "No session to read with."});
	};
	let ask = match Ask::parse(&args) {
		Ok(ask) => ask,
		Err(why) => return json!({"error": why}),
	};

	// The librarian's half, asked once for the whole ask: `b3` hashes one
	// record, and its answer rides beside that record alone — [`librarian`]
	// says which record that is.
	let mut reads: Option<Value> = None;
	if let Some(b3) = ask.b3.as_deref() {
		reads = Some(match about(ctx, cookie, b3) {
			Ok(v) => v,
			Err(why) => json!({"error": why}),
		});
	}

	// The records: the ids asked, or the one the librarian's answer names.
	let ids: Vec<Value> = if ask.ids.is_empty() {
		match reads
			.as_ref()
			.and_then(|r| r.get("media"))
			.and_then(Value::as_str)
		{
			Some(id) => vec![json!(id)],
			None => {
				return match reads {
					Some(reads) => json!({"records": [{"reads": reads}]}),
					None => json!({
						"error": "Name the record: its media id, its /kurji/<id> url, or its b3 hash.",
					}),
				};
			},
		}
	} else {
		ask.ids.clone()
	};

	let Some(kurji) = ctx.kurji_url.as_deref() else {
		return json!({"error": "No kurji on this box — nothing to read."});
	};
	let kurji = kurji.trim_end_matches('/');

	// A batch's text is bounded; a lone record is not (its own read is).
	let mut left = (ids.len() > 1).then_some(TOTAL_TEXT);
	let mut records = Vec::with_capacity(ids.len().min(MAX_IDS));
	for (at, raw) in ids.iter().enumerate() {
		if at >= MAX_IDS {
			records.push(json!({
				"id": raw,
				"error": format!(
					"One ask reads at most {MAX_IDS} records — ask for this one in its own read."
				),
			}));
			continue;
		}
		records.push(one(
			kurji,
			cookie,
			raw,
			&ask,
			reads.as_ref(),
			ids.len(),
			&mut left,
		));
	}
	json!({"records": records})
}

/// The librarian's answer **for this record**, or nothing. A `b3` hashes one
/// record, so an ask naming several must never read one record's caption off
/// another's: the answer says which record it is about (`media`), and an
/// answer that names none belongs to the lone record of a one-record ask —
/// the shape this tool has always had.
fn librarian<'a>(reads: Option<&'a Value>, id: &str, ids: usize) -> Option<&'a Value> {
	let reads = reads?;
	match reads.get("media").and_then(Value::as_str) {
		Some(named) => (named == id).then_some(reads),
		None => (ids == 1).then_some(reads),
	}
}

/// One record of an ask: its own metadata, the librarian's answer when it has
/// one, and its words — or its own error, which travels with this entry and
/// no other.
fn one(
	kurji: &str,
	cookie: &str,
	raw: &Value,
	ask: &Ask,
	reads: Option<&Value>,
	ids: usize,
	left: &mut Option<usize>,
) -> Value {
	let Some(raw) = raw.as_str().map(str::trim).filter(|s| !s.is_empty()) else {
		return json!({"error": "Every id must be a media id or a /kurji/<id> url."});
	};
	let Some(id) = media_of(raw) else {
		return json!({
			"id": raw,
			"error": format!("'{raw}' isn't a media id or a /kurji/<id> url."),
		});
	};
	let reads = librarian(reads, &id, ids);

	// A field the librarian alone answers needs no record route
	if let Some(field) = ask.field.as_deref()
		&& !OWN_FIELDS.contains(&field)
	{
		return match reads.and_then(|r| r.get(field)).cloned() {
			Some(value) => json!({"id": id, "field": field, "value": value}),
			None => json!({
				"id": id,
				"error": format!(
					"'{field}' is the librarian's — give the record's b3 hash (find_photos hands it)."
				),
			}),
		};
	}

	let (mime, size, pages) = match head(&format!("{kurji}/kurji/{id}"), cookie) {
		Ok(v) => v,
		Err(why) => return json!({"id": id, "error": why}),
	};
	let kind = kind_of(&mime);

	if let Some(field) = ask.field.as_deref() {
		let value = match field {
			"kind" => json!(kind),
			"mime" => json!(mime),
			"size" => json!(size),
			"pages" => json!(pages),
			_ => Value::Null,
		};
		return json!({"id": id, "field": field, "value": value});
	}

	let mut out = Map::new();
	out.insert("id".into(), json!(id));
	out.insert("kind".into(), json!(kind));
	out.insert("mime".into(), json!(mime));
	if let Some(size) = size {
		out.insert("size".into(), json!(size));
	}
	if let Some(pages) = pages {
		out.insert("pages".into(), json!(pages));
	}
	if let Some(reads) = reads {
		out.insert("reads".into(), reads.clone());
	}

	// Only a text-bearing record has bytes to read: a picture, a video, a
	// song, an archive answer with what is known, never with their body.
	match text_of(kurji, cookie, &id, kind, ask, size) {
		Ok(None) => {},
		Ok(Some(text)) => match left {
			// The record fits what is left of the ask's text: take it whole.
			Some(remaining) if text.len() <= *remaining => {
				*remaining -= text.len();
				out.insert("text".into(), json!(text));
			},
			// …and a record the ask has no room for is named, not dropped.
			Some(_) => {
				out.insert(
					"left_out".into(),
					json!(format!(
						"the ask's {TOTAL_TEXT} bytes of text were spent on the records before this one — read it alone for its {} bytes",
						text.len(),
					)),
				);
			},
			None => {
				out.insert("text".into(), json!(text));
			},
		},
		Err(why) => {
			out.insert("error".into(), json!(why));
		},
	}
	Value::Object(out)
}

/// The words of a text-bearing record, as the ask wants them: the default
/// read, a slice, `all`, or one page. `Ok(None)` for a record that is not
/// text; `Err` when the record's own bytes could not be read.
fn text_of(
	kurji: &str,
	cookie: &str,
	id: &str,
	kind: &str,
	ask: &Ask,
	size: Option<u64>,
) -> Result<Option<String>, String> {
	let query = match kind {
		"text" => "raw=true",
		"document" => "type=text/plain",
		_ => return Ok(None),
	};
	let url = format!("{kurji}/kurji/{id}?{query}");
	let (bytes, more) = fetch(&url, cookie)?;
	let text = String::from_utf8_lossy(&bytes).into_owned();
	Ok(Some(match ask.want {
		Want::All => {
			if more {
				format!(
					"{text}\n\n(all: {} of {} bytes — more than one read takes)",
					text.len(),
					size.unwrap_or(bytes.len() as u64),
				)
			} else {
				text
			}
		},
		Want::Page(page) => read::page_of(&text, page)
			.unwrap_or_else(|| format!("(no page {page} — the record has fewer)")),
		Want::Bytes { from, count } => read::slice_bytes(&text, from, count),
		Want::Lines { from, count } => read::slice_lines(&text, from, count),
		Want::Default => {
			// A document's words are not its bytes: the outline says "and
			// there is more" rather than printing the pdf's size
			let total = (kind != "document").then_some(size).flatten();
			read::default_read(&bytes, more, total)
		},
	}))
}

/// What the ask wants of the text, checked once.
#[derive(Debug, PartialEq)]
enum Want {
	Default,
	All,
	Page(usize),
	Bytes { from: usize, count: usize },
	Lines { from: usize, count: usize },
}

/// The parsed arguments.
#[derive(Debug, PartialEq)]
struct Ask {
	ids: Vec<Value>,
	b3: Option<String>,
	field: Option<String>,
	want: Want,
}

impl Ask {
	fn parse(args: &Value) -> Result<Self, String> {
		let b3 = args["b3"]
			.as_str()
			.map(str::trim)
			.filter(|s| !s.is_empty())
			.map(str::to_owned);
		if let Some(b3) = &b3
			&& !is_b3(b3)
		{
			return Err(format!("'{b3}' isn't a full b3 hash — 64 hex characters."));
		}
		// Every id is kept raw: one that names no record is that entry's own
		// error, never the whole ask's — a bad id must not silence its
		// neighbours.
		let ids = match args.get("ids") {
			None | Some(Value::Null) => Vec::new(),
			Some(Value::Array(items)) => items.clone(),
			Some(_) => {
				return Err("`ids` is an array of media ids or /kurji/<id> urls.".into());
			},
		};
		if ids.is_empty() && b3.is_none() {
			return Err(
				"Name the record: its media id, its /kurji/<id> url, or its b3 hash.".into(),
			);
		}
		let field = args["field"]
			.as_str()
			.map(str::trim)
			.filter(|s| !s.is_empty())
			.map(str::to_owned);
		let want = if args["all"].as_bool() == Some(true) {
			Want::All
		} else if let Some(page) = args["page"].as_u64() {
			Want::Page(page as usize)
		} else if args.get("from_byte").is_some() || args.get("bytes").is_some() {
			Want::Bytes {
				from: args["from_byte"].as_u64().unwrap_or(0) as usize,
				count: args["bytes"].as_u64().unwrap_or(read::HEAD_BYTES as u64) as usize,
			}
		} else if args.get("from_line").is_some() || args.get("lines").is_some() {
			Want::Lines {
				from: args["from_line"].as_u64().unwrap_or(1) as usize,
				count: args["lines"].as_u64().unwrap_or(read::HEAD_LINES as u64) as usize,
			}
		} else {
			Want::Default
		};
		Ok(Self {
			ids,
			b3,
			field,
			want,
		})
	}
}

/// The record's own id off whatever the model named: a bare media id, or a
/// `/kurji/<id>` url (with any query after it, as `find_photos` hands one).
fn media_of(raw: &str) -> Option<String> {
	let raw = raw.strip_prefix("/kurji/").unwrap_or(raw);
	let id = raw.split(['?', '#']).next().unwrap_or_default();
	media_id(id).then(|| id.to_string())
}

/// A blake3, spelled out: 64 hex digits (the same rule `tell_librarian` and
/// `about` spell).
fn is_b3(s: &str) -> bool { s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) }

/// The librarian's `/about` for one hash, with the asking user's own token.
fn about(ctx: &ToolContext, cookie: &str, b3: &str) -> Result<Value, String> {
	let Some(lanli) = ctx.lanli_url.as_deref() else {
		return Err("No librarian on this box — nobody's looked at it.".into());
	};
	get_json(
		&format!("{}/about?b3={b3}", lanli.trim_end_matches('/')),
		cookie,
	)
}

/// What kurji says a record is: the type it would serve, how big it is when
/// it says, and a document's page count — a `HEAD`, so no body is fetched to
/// find out. The same three the resolver reads off the same route.
fn head(url: &str, cookie: &str) -> Result<(String, Option<u64>, Option<u32>), String> {
	let res = http_client()
		.head(url)
		.header(reqwest::header::COOKIE, format!("auth={cookie}"))
		.header("x-real-ip", "127.0.0.1")
		.send()
		.map_err(|e| format!("Couldn't reach the library: {e}"))?;
	if !res.status().is_success() {
		return Err(format!(
			"The library answered {} for that record.",
			res.status()
		));
	}
	let mime = res
		.headers()
		.get(reqwest::header::CONTENT_TYPE)
		.and_then(|v| v.to_str().ok())
		.unwrap_or_default()
		.split(';')
		.next()
		.unwrap_or_default()
		.trim()
		.to_ascii_lowercase();
	let pages = res
		.headers()
		.get("x-doc-pages")
		.and_then(|v| v.to_str().ok())
		.and_then(|v| v.parse().ok());
	// The length the box said, read off the header — never the body's own size
	// hint, which a `HEAD` answers with the empty body it was stripped to.
	let size = res
		.headers()
		.get(reqwest::header::CONTENT_LENGTH)
		.and_then(|v| v.to_str().ok())
		.and_then(|v| v.parse().ok());
	Ok((mime, size, pages))
}

/// A record's bytes, bounded: the type it was served as, the body, and
/// whether the box had more than [`FETCH`].
fn fetch(url: &str, cookie: &str) -> Result<(Vec<u8>, bool), String> {
	let res = http_client()
		.get(url)
		.header(reqwest::header::COOKIE, format!("auth={cookie}"))
		.header("x-real-ip", "127.0.0.1")
		.send()
		.map_err(|e| format!("Couldn't read that record: {e}"))?;
	if !res.status().is_success() {
		return Err(format!("The library answered {} for it.", res.status()));
	}
	let said = res
		.headers()
		.get(reqwest::header::CONTENT_LENGTH)
		.and_then(|v| v.to_str().ok())
		.and_then(|v| v.parse::<u64>().ok());
	let mut bytes = Vec::new();
	res
		.take(FETCH as u64 + 1)
		.read_to_end(&mut bytes)
		.map_err(|e| format!("The read stopped: {e}"))?;
	let more = bytes.len() > FETCH || said.is_some_and(|n| n > FETCH as u64);
	bytes.truncate(FETCH);
	Ok((bytes, more))
}

/// What a record is, from the type kurji serves — the one kind list the tool
/// and the resolver share the words of (`docs/tavla.md`: *the kind is the
/// record's, not the name's*).
fn kind_of(mime: &str) -> &'static str {
	match mime.split('/').next().unwrap_or_default() {
		"image" => "image",
		"video" => "video",
		"audio" => "audio",
		_ if mime == "application/pdf" => "document",
		_ if mime.starts_with("text/") || mime == "application/json" => "text",
		_ => "unknown",
	}
}

#[cfg(test)]
mod tests;
