//! `find_photos` — the user's own photos, found in their own words
//! (docs/lanli.md: "The look, told facts and search").
//!
//! One GET to kurji's `/search` with the asking user's token — kurji
//! ranks over what the librarian saw in the pictures, what people told
//! it and the names, and only ever over content that token owns. The
//! reply is a bare array so the chat renders it as a strip of pictures
//! (the same shape `gen_image` answers with); the `id`/`b3` per row are
//! what `tell_librarian` takes next.
//!
//! **A row's `url` draws the row** — and a video's is its first frame,
//! never the mp4 (see [`VIDEO_STILL`]): the model embeds what it is
//! handed, and the owner's report (2026-10-07) is what a bare record
//! route costs a clip.

use serde_json::{Value, json};

use super::lanli_client::get_json;
use crate::engine::context::ToolContext;

const DEFAULT_LIMIT: u64 = 12;
const MAX_LIMIT: u64 = 40;

pub fn definition() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "find_photos",
			"description": "Find the user's own photos and videos by describing them in their words — 'dad laughing at the barbecue', 'the lake trip', 'tax letter'. The household's librarian has looked at every picture and remembers what people told it, so each hit comes with the caption it wrote and the `kind` of the record. Show a hit by embedding its `url` — `![what it shows](url)`; a video's url is its first frame, and a tap plays it. Their ids and b3 hashes are what tell_librarian takes.",
			"parameters": {
				"type": "object",
				"properties": {
					"query": {
						"type": "string",
						"description": "What the user is looking for, in their own words."
					},
					"limit": {
						"type": "integer",
						"description": "How many at most (default 12, up to 40).",
						"default": DEFAULT_LIMIT
					}
				},
				"required": ["query"]
			}
		}
	})
}

pub fn run(args: Value, ctx: &ToolContext) -> Value {
	let Some(kurji) = ctx.kurji_url.as_deref() else {
		return json!({"error": "No kurji on this box — nobody's looked at the photos."});
	};
	let Some(cookie) = ctx.auth_cookie.as_deref() else {
		return json!({"error": "No session to search with."});
	};
	let Some((query, limit)) = parse_args(&args) else {
		return json!({"error": "Say what to look for."});
	};
	match get_json(&search_url(kurji, &query, limit), cookie) {
		Ok(rows) => shape(&rows),
		Err(e) => json!({"error": e}),
	}
}

/// The words and the cap — `None` when there's nothing to look for.
fn parse_args(args: &Value) -> Option<(String, u64)> {
	let query = args["query"].as_str()?.trim();
	if query.is_empty() {
		return None;
	}
	let limit = args["limit"]
		.as_u64()
		.unwrap_or(DEFAULT_LIMIT)
		.clamp(1, MAX_LIMIT);
	Some((query.to_owned(), limit))
}

/// kurji's search door, the words url-encoded.
fn search_url(kurji: &str, query: &str, limit: u64) -> String {
	let q: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
	format!("{}/search?q={q}&limit={limit}", kurji.trim_end_matches('/'))
}

/// **A video's still, the route the embed's own poster takes.** The stage's
/// pre-warmed rung (`web/common/utils/media.js`'s `VIDEO_STAGE_Q`, built
/// for every video by `slepau/kurji/src/db/mod.rs`'s `INITIAL_VERSIONS`), so
/// a reference never queues a cold derive; `ss=1` seeks a second in, because
/// frame 0 of real video is routinely black (`slepau/chunk/src/format.rs`'s
/// `(video/<id>)`, whose poster these bytes are).
const VIDEO_STILL: &str = "type=image/webp&max=1000_2&ss=1";

/// kurji's rows as the chat's picture strip: an array, always, of
/// `{id, b3, name, caption, kind, url}` — `kind` the record's own
/// (`docs/tavla.md`: *the kind is the record's, not the name's*) and `url`
/// what draws the row.
///
/// **A clip's url is its first frame, not its bytes.** The bare `/kurji/<id>`
/// serves the record itself, and an `<img>` cannot draw an mp4: a video handed
/// that route came back as her `![…](/kurji/<id>)` with nothing to show (the
/// owner's report, 2026-10-07: *it doesn't render a video first frame or image
/// at all*). So a video's `url` is [`VIDEO_STILL`]: the frame draws, and a tap
/// opens kurji's player on the record (`web/apps/tavla/lib/open_pictures.js`,
/// whose `record_id` reads the id out of the query too). A picture keeps the
/// bare route it always had.
fn shape(rows: &Value) -> Value {
	let out: Vec<Value> = rows
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(|r| {
			let id = r["media"].as_str()?;
			let kind = r["kind"].as_str().unwrap_or_default();
			let url = if kind == "video" {
				format!("/kurji/{id}?{VIDEO_STILL}")
			} else {
				format!("/kurji/{id}")
			};
			Some(json!({
				"id": id,
				"b3": r["b3"],
				"name": r["name"],
				"caption": r["caption"],
				"kind": kind,
				"url": url,
			}))
		})
		.collect();
	Value::Array(out)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_words_are_required_and_the_cap_is_bounded() {
		assert!(parse_args(&json!({})).is_none());
		assert!(parse_args(&json!({"query": "  "})).is_none());
		assert_eq!(
			parse_args(&json!({"query": "dad laughing"})),
			Some(("dad laughing".into(), DEFAULT_LIMIT))
		);
		assert_eq!(parse_args(&json!({"query": "x", "limit": 0})).unwrap().1, 1);
		assert_eq!(
			parse_args(&json!({"query": "x", "limit": 500})).unwrap().1,
			MAX_LIMIT
		);
		assert_eq!(parse_args(&json!({"query": "x", "limit": 3})).unwrap().1, 3);
	}

	#[test]
	fn the_door_is_encoded_and_the_prefix_tolerated() {
		assert_eq!(
			search_url("http://l/", "dad & mum", 12),
			"http://l/search?q=dad+%26+mum&limit=12"
		);
		assert_eq!(
			search_url("http://l/kurji", "lake", 40),
			"http://l/kurji/search?q=lake&limit=40"
		);
	}

	#[test]
	fn the_reply_is_a_strip_the_chat_can_render() {
		// the rows → `{id, b3, name, caption, kind, url}`, an array even when
		// empty — and a video's url is its first frame, not the mp4.
		let rows = json!([
			{"media": "babab_dabab", "b3": "aa", "name": "IMG_1.jpg", "caption": "Dad laughing.", "kind": "image", "score": 9.5},
			{"media": "rosip_mupir_jizig_damon", "b3": "bb", "name": "clip.mp4", "caption": "Two men in a crowd.", "kind": "video"},
			{"b3": "cc", "name": "no media id: dropped"},
		]);
		let out = shape(&rows);
		assert_eq!(
			out,
			json!([
				{
					"id": "babab_dabab",
					"b3": "aa",
					"name": "IMG_1.jpg",
					"caption": "Dad laughing.",
					"kind": "image",
					"url": "/kurji/babab_dabab",
				},
				{
					"id": "rosip_mupir_jizig_damon",
					"b3": "bb",
					"name": "clip.mp4",
					"caption": "Two men in a crowd.",
					"kind": "video",
					"url": "/kurji/rosip_mupir_jizig_damon?type=image/webp&max=1000_2&ss=1",
				}
			])
		);
		assert_eq!(shape(&json!([])), json!([]));
		assert_eq!(shape(&json!({"not": "rows"})), json!([]));
	}
}
