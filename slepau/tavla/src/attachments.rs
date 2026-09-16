//! Attachments: what a message carried, as the model reads it.
//!
//! A message's files are *references* (`types::Attachment`): the bytes are a
//! media record in kurji, put there by the person who attached them, and kept
//! alive by the conversation's claim on the id. This module is the one place
//! a reference becomes content — per turn, for the prompt, and only for the
//! prompt. Nothing here touches the tree, the file, or a device.
//!
//! Three ways a file goes along, in the order they are tried:
//!
//! - **A picture, when the model can see it** (`models.vision`): fetched from
//!   kurji with the asking user's own token and inlined as a data-URL part —
//!   the shape every OpenAI-compatible vision endpoint takes.
//! - **A text file**: fetched and inlined as words, so a model with no eyes
//!   can still read a note, a log, or a csv.
//! - **Anything else** (a pdf, a zip, a movie): named, with its route. The
//!   model is told what it wasn't handed rather than sent something the
//!   backend would refuse the whole request over.
//!
//! Bounds are here because a prompt is not a filesystem: a past that would
//! cost more than the box is willing to spend gets named instead of inlined.

use std::{
	collections::HashMap,
	sync::{Arc, Mutex},
};

use common::utils::MutexRecover;
use serde_json::{Value, json};

use crate::{
	proxy::format_size,
	types::{Attachment, ChatRequest, Message},
};

/// The most of one picture that rides a prompt, before base64's own third.
/// Past this it is named: a vision model downsamples what it is handed
/// anyway, and the bytes are re-sent on every turn of the conversation.
pub const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

/// The most of one text file that is inlined, and the most of all of them
/// together in one turn.
pub const MAX_TEXT_BYTES: usize = 64 * 1024;
pub const MAX_TEXT_TOTAL: usize = 256 * 1024;

/// What was fetched this turn, by media id: the tool loop asks upstream once
/// per round, and the same picture would otherwise cross the wire again and
/// again. Per turn on purpose — a cache that outlived the turn would be one
/// user's bytes answering another's fetch.
#[derive(Default)]
pub struct Cache(Mutex<HashMap<String, Arc<Vec<u8>>>>);

impl std::fmt::Debug for Cache {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Cache")
			.field("held", &self.0.mlock().len())
			.finish()
	}
}

impl Cache {
	fn get(&self, id: &str) -> Option<Arc<Vec<u8>>> { self.0.mlock().get(id).cloned() }

	fn put(&self, id: &str, bytes: Arc<Vec<u8>>) {
		self.0.mlock().insert(id.to_string(), bytes);
	}
}

/// Everything resolving one request needs: where the bytes are, whose token
/// asks for them, and what the model can read.
pub struct Resolver<'a> {
	pub client: &'a reqwest::Client,
	/// Where kurji answers. `None` = no media on this box: every file is
	/// named, and nothing is fetched.
	pub kurji: Option<&'a str>,
	/// The asking user's own token. The bytes are fetched *for* them, so
	/// kurji's access rules — not this module — decide what they may read.
	pub cookie: Option<&'a str>,
	pub cache: &'a Cache,
	/// Whether the model in force can see pictures (`models.vision`).
	pub sees_images: bool,
}

impl Resolver<'_> {
	/// The request as upstream reads it: the tree's shape, with every
	/// attachment resolved into content.
	///
	/// A message whose files all became words stays a *string*: parts arrays
	/// are for pictures, and a backend that never signed up for vision has no
	/// reason to meet one.
	pub async fn body(&self, request: &ChatRequest) -> Value {
		let mut out = serde_json::to_value(request).unwrap_or_default();
		if !request.messages.iter().any(|m| !m.attachments.is_empty()) {
			return out;
		}
		let Some(messages) = out.get_mut("messages").and_then(Value::as_array_mut) else {
			return out;
		};
		let mut budget = MAX_TEXT_TOTAL;
		for (message, value) in request.messages.iter().zip(messages.iter_mut()) {
			if message.attachments.is_empty() {
				continue;
			}
			let (text, images) = self.parts(message, &mut budget).await;
			value["content"] = if images.is_empty() {
				Value::String(text)
			} else {
				let mut parts = Vec::new();
				if !text.is_empty() {
					parts.push(json!({ "type": "text", "text": text }));
				}
				parts.extend(images);
				Value::Array(parts)
			};
			// The references are ours: the model got the content they stood
			// for, and a backend reading a message it never signed up for is
			// one more thing that can refuse the request.
			if let Some(object) = value.as_object_mut() {
				object.remove("attachments");
			}
		}
		out
	}

	/// One message's content: its own words (with whatever the files had to
	/// say in words), and the picture parts.
	async fn parts(&self, message: &Message, budget: &mut usize) -> (String, Vec<Value>) {
		let mut text = message.content.clone().unwrap_or_default();
		let mut images = Vec::new();
		for file in &message.attachments {
			if file.is_image() && self.sees_images {
				match self.bytes(&file.id).await {
					Ok(bytes) if bytes.len() <= MAX_IMAGE_BYTES => {
						images.push(json!({
							"type": "image_url",
							"image_url": { "url": data_url(file.mime(), &bytes) },
						}));
						continue;
					},
					Ok(bytes) => note(
						&mut text,
						&format!(
							"{} ({}, too big to send)",
							link(file),
							format_size(bytes.len())
						),
					),
					Err(why) => {
						log::warn!("attachment {}: {why}", file.id);
						note(&mut text, &format!("{} (couldn't be read)", link(file)));
					},
				}
				continue;
			}
			if file.is_text() {
				match self.bytes(&file.id).await {
					Ok(bytes) if bytes.len() <= MAX_TEXT_BYTES && bytes.len() <= *budget => {
						*budget -= bytes.len();
						text.push_str(&format!(
							"\n\n[{}]\n{}",
							file.name,
							String::from_utf8_lossy(&bytes)
						));
					},
					Ok(_) => note(
						&mut text,
						&format!("{} (too long to read here)", link(file)),
					),
					Err(why) => {
						log::warn!("attachment {}: {why}", file.id);
						note(&mut text, &format!("{} (couldn't be read)", link(file)));
					},
				}
				continue;
			}
			// A document, an archive, a movie: nothing this box can turn
			// into something a model reads. Say so, and where it is.
			note(&mut text, &link(file));
		}

		// Nothing here: the words went into `text` as they were found, and the
		// caller decides between a string and a parts array.
		(text, images)
	}

	/// The bytes behind one attachment, fetched once per turn.
	async fn bytes(&self, id: &str) -> Result<Arc<Vec<u8>>, String> {
		if let Some(hit) = self.cache.get(id) {
			return Ok(hit);
		}
		let Some(base) = self.kurji else {
			return Err("no media on this box".to_string());
		};
		let Some(cookie) = self.cookie else {
			return Err("no session to read it with".to_string());
		};
		// `raw=true`: the bytes as they were uploaded, not a display variant.
		let url = format!("{}/kurji/{}?raw=true", base.trim_end_matches('/'), id);
		let res = self
			.client
			.get(&url)
			.header(reqwest::header::COOKIE, format!("auth={cookie}"))
			// The chain is local and tavla speaks for itself
			// (`common::client_ip`).
			.header("x-real-ip", "127.0.0.1")
			.send()
			.await
			.map_err(|e| format!("couldn't reach media: {e}"))?;
		if !res.status().is_success() {
			return Err(format!("media answered {}", res.status()));
		}
		let bytes = res.bytes().await.map_err(|e| e.to_string())?;
		if bytes.len() > MAX_IMAGE_BYTES.max(MAX_TEXT_BYTES) {
			// Nothing this module would inline is this big; don't hold it
			// for the rest of the turn either.
			return Err(format!("{} is too big to read", format_size(bytes.len())));
		}
		let bytes = Arc::new(bytes.to_vec());
		self.cache.put(id, bytes.clone());
		Ok(bytes)
	}
}

/// The model-facing name of one file: markdown, so a model that cannot see it
/// still knows it is a picture, and can quote it back in an answer.
fn link(file: &Attachment) -> String {
	let bang = if file.is_image() { "!" } else { "" };
	format!("{bang}[{}]({})", file.name, file.url())
}

/// Add a note about one file to the message's text, on its own line.
fn note(text: &mut String, what: &str) {
	if !text.is_empty() {
		text.push_str("\n\n");
	}
	text.push_str(what);
}

/// A `data:` URL, for a part a vision model reads.
fn data_url(mime: &str, bytes: &[u8]) -> String {
	use base64::Engine;

	format!(
		"data:{mime};base64,{}",
		base64::engine::general_purpose::STANDARD.encode(bytes)
	)
}

#[cfg(test)]
mod tests {
	use std::sync::atomic::{AtomicUsize, Ordering};

	use axum::{
		Router,
		extract::{Path, State},
		http::{StatusCode, header},
		response::{IntoResponse, Response},
		routing::get,
	};

	use super::*;
	use crate::{sync_contract::serve_router, types::ChatRequest};

	const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfake pixels";
	const NOTE: &[u8] = b"the lake trip was 2019";

	const PIC: &str = "hobab_dabab_kizuz_bogab";
	const DOC: &str = "hobab_dabab_kizuz_bodab";
	const NOTE_ID: &str = "hobab_dabab_kizuz_bofab";

	/// What the mock media was asked for, and how often.
	#[derive(Default)]
	struct Fetches(AtomicUsize);

	/// A stand-in kurji: one picture, one pdf-ish blob, one note.
	async fn media(
		State(fetches): State<Arc<Fetches>>,
		Path(id): Path<String>,
	) -> Response {
		fetches.0.fetch_add(1, Ordering::SeqCst);
		match id.as_str() {
			PIC => ([(header::CONTENT_TYPE, "image/png")], PNG).into_response(),
			NOTE_ID => ([(header::CONTENT_TYPE, "text/plain")], NOTE).into_response(),
			DOC => (
				[(header::CONTENT_TYPE, "application/pdf")],
				b"%PDF-1.4".as_slice(),
			)
				.into_response(),
			_ => (StatusCode::NOT_FOUND, "no such record").into_response(),
		}
	}

	/// The mock's base URL, and its fetch counter.
	async fn kurji() -> (String, Arc<Fetches>) {
		let fetches = Arc::new(Fetches::default());
		let base = serve_router(
			Router::new()
				.route("/kurji/{id}", get(media))
				.with_state(fetches.clone()),
		)
		.await;
		(base, fetches)
	}

	fn file(name: &str, id: &str) -> Attachment {
		Attachment {
			id: id.to_string(),
			name: name.to_string(),
		}
	}

	/// The request a client would send: one user message, carrying `files`.
	fn request(content: &str, files: Vec<Attachment>) -> ChatRequest {
		ChatRequest {
			messages: vec![Message::user(content).with_attachments(files)],
			tools: None,
			conversation: Some("babab_babab".into()),
			anchor: None,
			detach: true,
			extra: serde_json::Map::new(),
		}
	}

	fn resolver<'a>(
		client: &'a reqwest::Client,
		cache: &'a Cache,
		base: &'a str,
		sees: bool,
	) -> Resolver<'a> {
		Resolver {
			client,
			kurji: Some(base),
			cookie: Some("a session"),
			cache,
			sees_images: sees,
		}
	}

	#[tokio::test]
	async fn a_picture_rides_a_prompt_when_the_model_can_see() {
		let (base, fetches) = kurji().await;
		let client = reqwest::Client::new();
		let cache = Cache::default();
		let body = resolver(&client, &cache, &base, true)
			.body(&request("what is this?", vec![file("cat.png", PIC)]))
			.await;

		let content = &body["messages"][0]["content"];
		let parts = content.as_array().expect("a parts array");
		assert_eq!(parts[0]["type"], "text");
		assert_eq!(parts[0]["text"], "what is this?");
		assert_eq!(parts[1]["type"], "image_url");
		let url = parts[1]["image_url"]["url"].as_str().unwrap();
		assert!(url.starts_with("data:image/png;base64,"), "{url}");

		// …and the bytes are the bytes: decoded back, the record's own.
		use base64::Engine;
		let encoded = url.trim_start_matches("data:image/png;base64,");
		assert_eq!(
			base64::engine::general_purpose::STANDARD
				.decode(encoded)
				.unwrap(),
			PNG
		);
		assert_eq!(fetches.0.load(Ordering::SeqCst), 1);
	}

	#[tokio::test]
	async fn a_text_file_is_read_even_when_nothing_can_see() {
		let (base, _fetches) = kurji().await;
		let client = reqwest::Client::new();
		let cache = Cache::default();
		let body = resolver(&client, &cache, &base, false)
			.body(&request("when was the trip?", vec![file(
				"trip.txt", NOTE_ID,
			)]))
			.await;

		// Words, not parts: a backend with no vision meets no parts array.
		let content = body["messages"][0]["content"].as_str().unwrap();
		assert!(content.starts_with("when was the trip?"), "{content}");
		assert!(content.contains("[trip.txt]"), "{content}");
		assert!(content.contains("the lake trip was 2019"), "{content}");
	}

	#[tokio::test]
	async fn a_picture_nobody_can_see_is_a_link_it_can_quote() {
		let (base, fetches) = kurji().await;
		let client = reqwest::Client::new();
		let cache = Cache::default();
		let body = resolver(&client, &cache, &base, false)
			.body(&request("look!", vec![file("cat.png", PIC)]))
			.await;

		let content = body["messages"][0]["content"].as_str().unwrap();
		assert!(
			content.contains(&format!("![cat.png](/kurji/{PIC})")),
			"{content}"
		);
		assert_eq!(
			fetches.0.load(Ordering::SeqCst),
			0,
			"a model that can't see it doesn't pay for it"
		);
	}

	#[tokio::test]
	async fn a_document_the_box_cannot_read_is_named() {
		let (base, _fetches) = kurji().await;
		let client = reqwest::Client::new();
		let cache = Cache::default();
		let body = resolver(&client, &cache, &base, true)
			.body(&request("summarize it", vec![file("report.pdf", DOC)]))
			.await;

		let content = body["messages"][0]["content"].as_str().unwrap();
		assert!(
			content.contains(&format!("[report.pdf](/kurji/{DOC})")),
			"the model is told where it is, not handed something it can't read: {content}"
		);
	}

	#[tokio::test]
	async fn a_fetch_that_fails_names_the_file_instead_of_failing_the_turn() {
		let (base, _fetches) = kurji().await;
		let client = reqwest::Client::new();
		let cache = Cache::default();
		let gone = "hobab_dabab_kizuz_bogag";
		let body = resolver(&client, &cache, &base, true)
			.body(&request("what is this?", vec![file("cat.png", gone)]))
			.await;

		let content = body["messages"][0]["content"].as_str().unwrap();
		assert!(content.contains("couldn't be read"), "{content}");
		assert!(content.contains(gone), "{content}");
	}

	#[tokio::test]
	async fn a_text_file_past_the_budget_is_named_not_inlined() {
		let (base, _fetches) = kurji().await;
		let client = reqwest::Client::new();
		let cache = Cache::default();
		// Every text file shares one budget for the turn.
		let mut r = resolver(&client, &cache, &base, false);
		r.cookie = Some("a session");
		let mut budget = 10;
		let message =
			Message::user("read this").with_attachments(vec![file("trip.txt", NOTE_ID)]);
		let (text, images) = r.parts(&message, &mut budget).await;
		assert!(images.is_empty());
		assert!(text.contains("too long to read here"), "{text}");
		assert!(!text.contains("the lake trip"), "{text}");
		assert_eq!(budget, 10, "nothing was spent");
	}

	#[tokio::test]
	async fn one_fetch_serves_every_round_of_a_turn() {
		let (base, fetches) = kurji().await;
		let client = reqwest::Client::new();
		let cache = Cache::default();
		let ask = request("what is this?", vec![file("cat.png", PIC)]);
		let resolver = resolver(&client, &cache, &base, true);
		resolver.body(&ask).await;
		resolver.body(&ask).await;
		assert_eq!(
			fetches.0.load(Ordering::SeqCst),
			1,
			"the tool loop re-asks upstream; media is asked once"
		);
	}

	#[tokio::test]
	async fn a_message_with_nothing_attached_goes_out_untouched() {
		let client = reqwest::Client::new();
		let cache = Cache::default();
		let body = resolver(&client, &cache, "http://nowhere", true)
			.body(&request("just words", vec![]))
			.await;
		assert_eq!(body["messages"][0]["content"], "just words");
	}
}
