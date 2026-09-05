//! `find_photos` — the user's own photos, found in their own words
//! (docs/lanli.md: "The look, told facts and search").
//!
//! One GET to lanli's `/search` with the asking user's token — lanli
//! ranks over what it saw in the pictures, what people told it and the
//! names, and only ever over content that token owns. The reply is a
//! bare array so the chat renders it as a strip of pictures (the same
//! shape `gen_image` answers with); the `id`/`b3` per row are what
//! `tell_librarian` takes next.

use serde_json::{Value, json};

use super::review_filing::get_json;
use crate::engine::context::ToolContext;

const DEFAULT_LIMIT: u64 = 12;
const MAX_LIMIT: u64 = 40;

pub fn definition() -> Value {
	json!({
		"type": "function",
		"function": {
			"name": "find_photos",
			"description": "Find the user's own photos by describing them in their words — 'dad laughing at the barbecue', 'the lake trip', 'tax letter'. The household's librarian has looked at every picture and remembers what people told it, so each hit comes with the caption it wrote. Results render as pictures; their ids and b3 hashes are what tell_librarian takes.",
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
	let Some(lanli) = ctx.lanli_url.as_deref() else {
		return json!({"error": "No librarian on this box — nobody's looked at the photos."});
	};
	let Some(cookie) = ctx.auth_cookie.as_deref() else {
		return json!({"error": "No session to search with."});
	};
	let Some((query, limit)) = parse_args(&args) else {
		return json!({"error": "Say what to look for."});
	};
	match get_json(&search_url(lanli, &query, limit), cookie) {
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

/// lanli's search door, the words url-encoded.
fn search_url(lanli: &str, query: &str, limit: u64) -> String {
	let q: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
	format!("{}/search?q={q}&limit={limit}", lanli.trim_end_matches('/'))
}

/// lanli's rows as the chat's picture strip: an array, always, of
/// `{id, b3, name, caption, url}` — `url` the same relative media route
/// `gen_image` answers with.
fn shape(rows: &Value) -> Value {
	let out: Vec<Value> = rows
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(|r| {
			let id = r["media"].as_str()?;
			Some(json!({
				"id": id,
				"b3": r["b3"],
				"name": r["name"],
				"caption": r["caption"],
				"url": format!("/media/{id}"),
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
			search_url("http://l/lanli", "lake", 40),
			"http://l/lanli/search?q=lake&limit=40"
		);
	}

	#[test]
	fn the_reply_is_a_strip_the_chat_can_render() {
		// lanli's rows → `{id, b3, name, caption, url}`, an array even when empty
		let rows = json!([
			{"media": "babab_dabab", "b3": "aa", "name": "IMG_1.jpg", "caption": "Dad laughing.", "score": 9.5},
			{"b3": "bb", "name": "no media id: dropped"},
		]);
		let out = shape(&rows);
		assert_eq!(
			out,
			json!([{
				"id": "babab_dabab",
				"b3": "aa",
				"name": "IMG_1.jpg",
				"caption": "Dad laughing.",
				"url": "/media/babab_dabab",
			}])
		);
		assert_eq!(shape(&json!([])), json!([]));
		assert_eq!(shape(&json!({"not": "rows"})), json!([]));
	}
}
