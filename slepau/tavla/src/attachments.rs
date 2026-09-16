//! Attachments: what a message carried, as the model reads it.
//!
//! A message's files are *references* (`types::Attachment`): the bytes are a
//! media record in kurji, put there by the person who attached them, and kept
//! alive by the conversation's claim on the id. This module is the one place
//! a reference becomes content — per turn, for the prompt, and only for the
//! prompt. Nothing here touches the tree, the file, or a device.
//!
//! **What a file is, kurji says.** A name is the uploader's word, and an
//! `image_url` part has no name at all, so the box that holds the bytes is
//! asked (a `HEAD`: the type and the size, no body), and its answer decides:
//!
//! - **A picture, when the model can see it** (`models.vision`): the rung a
//!   vision model reads is asked for — JPEG, bounded, `strict` so a WebP is
//!   never handed over as one (llama.cpp hallucinates over WebP; lanli's
//!   `look` learned that first) — and inlined as a data-URL part, the shape
//!   every OpenAI-compatible vision endpoint takes. Not the original: a phone
//!   photo is megabytes, and history re-sends it on every turn of the
//!   conversation.
//! - **Words**: a text file is fetched as it was uploaded and inlined, so a
//!   model with no eyes can still read a note, a log, or a csv. Bytes that
//!   aren't UTF-8 are not words, and are named instead.
//! - **Anything else** (a pdf, a zip, a movie): named, with its route. The
//!   model is told what it wasn't handed rather than sent something the
//!   backend would refuse the whole request over.
//!
//! Every step is bounded — bytes per file, files per message, a deadline per
//! fetch — because a prompt is not a filesystem: what would cost more than the
//! box is willing to spend gets named instead of inlined.

use std::{
	collections::HashMap,
	sync::{Arc, Mutex},
	time::Duration,
};

use common::utils::MutexRecover;
use futures::{StreamExt, future::join_all};
use serde_json::{Value, json};

use crate::{
	proxy::format_size,
	types::{Attachment, ChatRequest, Message, media_id},
};

/// The most of one picture that rides a prompt, before base64's own third.
/// Past this it is named: the rung asked for is a few hundred KB, so this is
/// the backstop for a box that hands back something enormous.
pub const MAX_IMAGE_BYTES: usize = 4 * 1024 * 1024;

/// The most of one text file that is inlined, and the most of all of them
/// together in one prompt.
pub const MAX_TEXT_BYTES: usize = 64 * 1024;
pub const MAX_TEXT_TOTAL: usize = 256 * 1024;

/// The most files one message hands the model. Past this they are still in
/// the transcript, and still named to the model — the *content* of the ones
/// that fit is what a message is allowed to spend.
pub const MAX_FILES: usize = 8;

/// How long one file has to answer. A turn waits for all of them at once, and
/// none of them for longer than this: a wedged kurji is a sentence in the
/// prompt, not a turn nobody can stop.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(20);

/// The rung a picture is fetched at: the size the gallery's own ladder already
/// shares (`1000_2`, an area), the type a llama.cpp image loader decodes
/// honestly, and `strict` so a WebP original is never served in its place.
const PICTURE_QUERY: &str = "type=image/jpeg&max=1000_2&strict=1";

/// The original bytes, for a file whose words are wanted as they were written.
const ORIGINAL_QUERY: &str = "raw=true";

/// What one attachment turned out to be, once kurji was asked.
pub enum Resolved {
	/// A picture a vision model reads: bytes bounded, and the type kurji
	/// served them as — its word, not a filename's.
	Picture { mime: String, bytes: Arc<Vec<u8>> },
	/// Words: a text file's own bytes.
	Words(Arc<Vec<u8>>),
	/// Nothing this box hands a model — a document, a movie, a picture nobody
	/// can see, or a fetch that failed. `why` is the note the model gets
	/// beside the link, empty when the link is all there is to say.
	Named { why: String },
}

/// What was resolved this turn, by media id — including the ones that came to
/// nothing, because "this file is a pdf" is an answer too, and a tool loop
/// asks the same question every round. Per turn on purpose: a cache that
/// outlived the turn would be one user's bytes answering another's fetch.
/// (`sees_images` is part of what a resolution *is*, and is fixed per turn.)
#[derive(Default)]
pub struct Cache(Mutex<HashMap<String, Arc<Resolved>>>);

impl std::fmt::Debug for Cache {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Cache")
			.field("held", &self.0.mlock().len())
			.finish()
	}
}

impl Cache {
	fn get(&self, id: &str) -> Option<Arc<Resolved>> { self.0.mlock().get(id).cloned() }

	fn put(&self, id: &str, resolved: Arc<Resolved>) {
		self.0.mlock().insert(id.to_string(), resolved);
	}
}

/// Everything resolving one request needs, owned so it can be built beside
/// the turn's own state and awaited under a `select!` — Stop has to interrupt
/// a slow kurji, not wait for it.
pub struct Resolver {
	pub client: reqwest::Client,
	/// Where kurji answers. `None` = no media on this box: every file is
	/// named, and nothing is fetched.
	pub kurji: Option<String>,
	/// The asking user's own token. The bytes are fetched *for* them, so
	/// kurji's access rules — not this module — decide what they may read.
	pub cookie: Option<String>,
	pub cache: Arc<Cache>,
	/// Whether the model in force can see pictures (`models.vision`).
	pub sees_images: bool,
}

impl Resolver {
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

		// The ones that fit, all at once: a message can carry several files,
		// and waiting for them one after another is waiting for nothing. Each
		// *record* is asked for once — the resolves run at the same time, so
		// the cache alone would race — and the files that name it share the
		// answer.
		let (asked, rest) = message
			.attachments
			.split_at(message.attachments.len().min(MAX_FILES));
		let mut unique: Vec<&Attachment> = Vec::new();
		for file in asked {
			if !unique.iter().any(|seen| seen.id == file.id) {
				unique.push(file);
			}
		}
		let resolved = join_all(unique.iter().map(|file| self.resolve(file))).await;
		let by_id: HashMap<&str, &Arc<Resolved>> = unique
			.iter()
			.map(|file| file.id.as_str())
			.zip(resolved.iter())
			.collect();

		for file in asked {
			let done = by_id[file.id.as_str()];
			match &**done {
				Resolved::Picture { mime, bytes } => {
					images.push(json!({
						"type": "image_url",
						"image_url": { "url": data_url(mime, bytes) },
					}));
				},
				Resolved::Words(bytes) if bytes.len() <= *budget => {
					*budget -= bytes.len();
					text.push_str(&format!(
						"\n\n[{}]\n{}",
						file.name,
						String::from_utf8_lossy(bytes)
					));
				},
				// Past the turn's own allowance for words: named, and the
				// budget stays where it was for the files behind it.
				Resolved::Words(_) => note(
					&mut text,
					&format!("{} (too long to read here)", link(file)),
				),
				Resolved::Named { why } => {
					let said = if why.is_empty() {
						link(file)
					} else {
						format!("{} ({why})", link(file))
					};
					note(&mut text, &said);
				},
			}
		}
		for file in rest {
			note(
				&mut text,
				&format!(
					"{} (only {MAX_FILES} files go with one message)",
					link(file)
				),
			);
		}

		(text, images)
	}

	/// What one file is, asked of the box that holds it — once per turn.
	async fn resolve(&self, file: &Attachment) -> Arc<Resolved> {
		if let Some(hit) = self.cache.get(&file.id) {
			return hit;
		}
		let resolved = Arc::new(self.look(file).await);
		self.cache.put(&file.id, resolved.clone());
		resolved
	}

	/// The look itself: ask what the record is, then fetch what a model can
	/// take of it — nothing at all for a document.
	async fn look(&self, file: &Attachment) -> Resolved {
		// The door checked this on the way in, but a hand-edited file (or a
		// fact from a box we don't trust) can say anything, and this is where
		// a name becomes a route.
		if !media_id(&file.id) {
			log::warn!("attachment {:?} isn't a media id", file.id);
			return Resolved::Named {
				why: "couldn't be read".to_string(),
			};
		}
		let (mime, size) = match self.head(&file.id).await {
			Ok(v) => v,
			Err(why) => return gone(file, why),
		};
		if mime.starts_with("image/") {
			if !self.sees_images {
				// A model that can't see it doesn't pay for it: named, with
				// the route the model can quote, and not a byte fetched.
				return Resolved::Named { why: String::new() };
			}
			return self.picture(file).await;
		}
		if !is_words(&mime) {
			// A document, an archive, a movie: nothing this box turns into
			// something a model reads. Say so, and where it is.
			return Resolved::Named { why: String::new() };
		}
		if size.is_some_and(|n| n > MAX_TEXT_BYTES as u64) {
			return Resolved::Named {
				why: "too long to read here".to_string(),
			};
		}
		self.words(file).await
	}

	/// A picture, at the rung a vision model reads. The original is never
	/// sent: a screen-sized JPEG is what the model can use, and what keeps a
	/// conversation's pictures from riding every turn of it at full weight.
	async fn picture(&self, file: &Attachment) -> Resolved {
		let url = match self.at(&file.id, PICTURE_QUERY) {
			Ok(url) => url,
			Err(why) => return gone(file, why),
		};
		match self.get(url, MAX_IMAGE_BYTES).await {
			Ok((mime, Body::Read(bytes))) if mime.starts_with("image/") => Resolved::Picture {
				mime,
				bytes: Arc::new(bytes),
			},
			Ok((mime, Body::Read(_))) => {
				gone(file, format!("kurji served '{mime}' for a picture"))
			},
			Ok((_, Body::TooBig(size))) => Resolved::Named {
				why: match size {
					Some(size) => format!("{}, too big to send", format_size(size as usize)),
					None => "too big to send".to_string(),
				},
			},
			Err(why) => gone(file, why),
		}
	}

	/// A text file, as it was uploaded — and only if it really is words: a
	/// record kurji typed `text/plain` because nothing could type it better
	/// still has to survive being read.
	async fn words(&self, file: &Attachment) -> Resolved {
		let url = match self.at(&file.id, ORIGINAL_QUERY) {
			Ok(url) => url,
			Err(why) => return gone(file, why),
		};
		match self.get(url, MAX_TEXT_BYTES).await {
			Ok((_, Body::Read(bytes))) if std::str::from_utf8(&bytes).is_ok() => {
				Resolved::Words(Arc::new(bytes))
			},
			Ok((_, Body::Read(_))) => Resolved::Named {
				why: "not words this box reads".to_string(),
			},
			Ok((_, Body::TooBig(_))) => Resolved::Named {
				why: "too long to read here".to_string(),
			},
			Err(why) => gone(file, why),
		}
	}

	/// The route for one record, with the ask on it.
	fn at(&self, id: &str, query: &str) -> Result<reqwest::Url, String> {
		let base = self
			.kurji
			.as_deref()
			.ok_or_else(|| "no media on this box".to_string())?;
		let mut url =
			reqwest::Url::parse(&format!("{}/kurji/{id}", base.trim_end_matches('/')))
				.map_err(|e| format!("'{base}' isn't a URL: {e}"))?;
		if !query.is_empty() {
			url.set_query(Some(query));
		}
		Ok(url)
	}

	/// What kurji says the record is: the type it would serve, and how big
	/// the original is when it says. A `HEAD`, so nothing is fetched to find
	/// out.
	async fn head(&self, id: &str) -> Result<(String, Option<u64>), String> {
		let url = self.at(id, "")?;
		let res = self.send(reqwest::Method::HEAD, url).await?;
		Ok((served_type(&res), said_length(&res)))
	}

	/// One file's bytes, bounded: the type kurji served them as, and the body
	/// — or that there is more of it than [`Resolver`] is willing to hold.
	async fn get(&self, url: reqwest::Url, cap: usize) -> Result<(String, Body), String> {
		let res = self.send(reqwest::Method::GET, url).await?;
		let mime = served_type(&res);
		// `MEDIA_XACCEL` hands the bytes to nginx, and this box talks to
		// kurji's own port: the redirect arrives as a header, and an empty
		// body is not the file.
		if res.headers().contains_key("x-accel-redirect") {
			return Err("media is offloaded to nginx, and tavla reads it directly".to_string());
		}
		let said = said_length(&res);
		if said.is_some_and(|n| n > cap as u64) {
			return Ok((mime, Body::TooBig(said)));
		}
		let mut bytes = Vec::new();
		let mut stream = res.bytes_stream();
		while let Some(chunk) = stream.next().await {
			let chunk = chunk.map_err(|e| e.to_string())?;
			if bytes.len() + chunk.len() > cap {
				return Ok((mime, Body::TooBig(said)));
			}
			bytes.extend_from_slice(&chunk);
		}
		Ok((mime, Body::Read(bytes)))
	}

	/// One request to kurji, with the asking user's own token, under a
	/// deadline of its own.
	async fn send(
		&self,
		method: reqwest::Method,
		url: reqwest::Url,
	) -> Result<reqwest::Response, String> {
		let Some(cookie) = self.cookie.as_deref() else {
			return Err("no session to read it with".to_string());
		};
		let ask = self
			.client
			.request(method, url)
			.header(reqwest::header::COOKIE, format!("auth={cookie}"))
			// The chain is local and tavla speaks for itself
			// (`common::client_ip`).
			.header("x-real-ip", "127.0.0.1")
			.send();
		let res = tokio::time::timeout(FETCH_TIMEOUT, ask)
			.await
			.map_err(|_| format!("media didn't answer within {:?}", FETCH_TIMEOUT))?
			.map_err(|e| format!("couldn't reach media: {e}"))?;
		if !res.status().is_success() {
			return Err(format!("media answered {}", res.status()));
		}
		Ok(res)
	}
}

/// The type kurji served a record as, bare of its `charset` and case — the
/// only word about a file's kind this box trusts.
fn served_type(res: &reqwest::Response) -> String {
	res
		.headers()
		.get(reqwest::header::CONTENT_TYPE)
		.and_then(|v| v.to_str().ok())
		.unwrap_or_default()
		.split(';')
		.next()
		.unwrap_or_default()
		.trim()
		.to_ascii_lowercase()
}

/// How many bytes kurji says the answer is — read off the header rather than
/// the body's own size hint, which a `HEAD` answers with the empty body it
/// was stripped down to.
fn said_length(res: &reqwest::Response) -> Option<u64> {
	res
		.headers()
		.get(reqwest::header::CONTENT_LENGTH)
		.and_then(|v| v.to_str().ok())
		.and_then(|v| v.parse().ok())
}

/// What came back for one file: the bytes, or — with the length when kurji
/// said it — that they are more than this box will hold.
enum Body {
	Read(Vec<u8>),
	TooBig(Option<u64>),
}

/// The bytes didn't come: the model hears the file's name and that it
/// couldn't be read, and the reason goes to the log, where a person can act
/// on it.
fn gone(file: &Attachment, why: String) -> Resolved {
	log::warn!("attachment {}: {why}", file.id);
	Resolved::Named {
		why: "couldn't be read".to_string(),
	}
}

/// Whether a record's type is one this box reads as words.
///
/// A record kurji couldn't type is served as `text/plain` (`infer` finds
/// nothing in a note, a csv, a patch), so the bare prefix covers what people
/// actually attach; the UTF-8 check in [`Resolver::words`] covers what it
/// doesn't.
fn is_words(mime: &str) -> bool {
	mime.starts_with("text/") || mime == "application/json"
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
	use std::sync::Mutex;

	use axum::{
		Router,
		extract::{Path, State},
		http::{HeaderValue, Method, StatusCode, Uri, header},
		response::{IntoResponse, Response},
		routing::get,
	};

	use super::*;
	use crate::{sync_contract::serve_router, types::ChatRequest};

	/// The original bytes of the mock's picture, and what its rung serves:
	/// different on purpose, so a test can tell which one was asked for.
	const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfake pixels";
	const JPEG: &[u8] = b"\xFF\xD8\xFFrung pixels";
	const NOTE: &[u8] = b"the lake trip was 2019";
	const HUGE: u64 = 900 * 1024 * 1024;

	const PIC: &str = "hobab_dabab_kizuz_bogab";
	const DOC: &str = "hobab_dabab_kizuz_bodab";
	const NOTE_ID: &str = "hobab_dabab_kizuz_bofab";
	const BIG_ID: &str = "hobab_dabab_kizuz_bogag";
	const CHUNKED_ID: &str = "hobab_dabab_kizuz_bogam";
	const GONE_ID: &str = "hobab_dabab_kizuz_bogaz";

	/// Every request the mock was asked for, as `(method, query)`.
	#[derive(Default)]
	struct Asked(Mutex<Vec<(String, String)>>);

	impl Asked {
		fn push(&self, method: &Method, uri: &Uri) {
			self.0.lock().unwrap().push((
				method.to_string(),
				uri.query().unwrap_or_default().to_string(),
			));
		}

		fn count(&self) -> usize { self.0.lock().unwrap().len() }

		/// How many requests carried this query, of any method.
		fn with(&self, query: &str) -> usize {
			self
				.0
				.lock()
				.unwrap()
				.iter()
				.filter(|(_, q)| q == query)
				.count()
		}
	}

	/// A stand-in kurji: one picture, one pdf-ish blob, one note, one record
	/// too long to read, and a head that answers without a body.
	async fn media(
		State(asked): State<Arc<Asked>>,
		method: Method,
		uri: Uri,
		Path(id): Path<String>,
	) -> Response {
		asked.push(&method, &uri);
		let query = uri.query().unwrap_or_default();
		match id.as_str() {
			PIC if query == PICTURE_QUERY => {
				([(header::CONTENT_TYPE, "image/jpeg")], JPEG).into_response()
			},
			PIC => [(header::CONTENT_TYPE, "image/png")].into_response(),
			NOTE_ID => {
				([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], NOTE).into_response()
			},
			DOC => (
				[(header::CONTENT_TYPE, "application/pdf")],
				b"%PDF-1.4".as_slice(),
			)
				.into_response(),
			// Kurji answers a HEAD with the record's real length; the body here
			// is short because nobody may read it.
			BIG_ID => {
				let mut res =
					([(header::CONTENT_TYPE, "text/plain")], b"".as_slice()).into_response();
				res
					.headers_mut()
					.insert(header::CONTENT_LENGTH, HeaderValue::from(HUGE));
				res
			},
			// A body with no length said up front: the bound has to hold on
			// what arrives, not on what was promised (a chunked answer).
			CHUNKED_ID => {
				let chunks = futures::stream::iter([Ok::<_, std::io::Error>(
					bytes::Bytes::from_static(NOTE),
				)]);
				(
					[(header::CONTENT_TYPE, "text/plain")],
					axum::body::Body::from_stream(chunks),
				)
					.into_response()
			},
			_ => (StatusCode::NOT_FOUND, "no such record").into_response(),
		}
	}

	/// The mock's base URL and its request log.
	async fn kurji() -> (String, Arc<Asked>) {
		let asked = Arc::new(Asked::default());
		let base = serve_router(
			Router::new()
				.route("/kurji/{id}", get(media))
				.with_state(asked.clone()),
		)
		.await;
		(base, asked)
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

	fn resolver(
		client: &reqwest::Client,
		cache: &Arc<Cache>,
		base: &str,
		sees: bool,
	) -> Resolver {
		Resolver {
			client: client.clone(),
			kurji: Some(base.to_string()),
			cookie: Some("a session".to_string()),
			cache: cache.clone(),
			sees_images: sees,
		}
	}

	/// A resolver, its client and its per-turn cache.
	async fn ready(sees: bool) -> (Resolver, Arc<Asked>) {
		let (base, asked) = kurji().await;
		let cache = Arc::new(Cache::default());
		(
			resolver(&reqwest::Client::new(), &cache, &base, sees),
			asked,
		)
	}

	#[tokio::test]
	async fn a_picture_rides_a_prompt_when_the_model_can_see() {
		let (r, asked) = ready(true).await;
		let body = r
			.body(&request("what is this?", vec![file("cat.png", PIC)]))
			.await;

		let content = &body["messages"][0]["content"];
		let parts = content.as_array().expect("a parts array");
		assert_eq!(parts[0]["type"], "text");
		assert_eq!(parts[0]["text"], "what is this?");
		assert_eq!(parts[1]["type"], "image_url");
		let url = parts[1]["image_url"]["url"].as_str().unwrap();
		assert!(url.starts_with("data:image/jpeg;base64,"), "{url}");

		// The rung, not the original: a phone photo's own bytes are megabytes,
		// and history re-sends them every turn.
		use base64::Engine;
		let encoded = url.trim_start_matches("data:image/jpeg;base64,");
		assert_eq!(
			base64::engine::general_purpose::STANDARD
				.decode(encoded)
				.unwrap(),
			JPEG
		);
		assert_eq!(asked.with(ORIGINAL_QUERY), 0, "the original stays home");
		assert_eq!(asked.with(PICTURE_QUERY), 1);
	}

	/// The part says picture; the *record* is what decides. A client whose
	/// names are bare ids (every OpenAI vision client there is) still works.
	#[tokio::test]
	async fn a_picture_with_no_name_at_all_is_still_a_picture() {
		let (r, _asked) = ready(true).await;
		let m: Message = serde_json::from_value(serde_json::json!({
			"role": "user",
			"content": [{ "type": "image_url",
				"image_url": { "url": format!("/kurji/{PIC}") } }],
		}))
		.unwrap();
		let mut ask = request("", vec![]);
		ask.messages = vec![m];
		let body = r.body(&ask).await;
		assert!(
			body["messages"][0]["content"].is_array(),
			"a picture part, not a link: {}",
			body["messages"][0]["content"]
		);
	}

	#[tokio::test]
	async fn a_text_file_is_read_even_when_nothing_can_see() {
		let (r, _asked) = ready(false).await;
		let body = r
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
		let (r, asked) = ready(false).await;
		let body = r.body(&request("look!", vec![file("cat.png", PIC)])).await;

		let content = body["messages"][0]["content"].as_str().unwrap();
		assert!(
			content.contains(&format!("![cat.png](/kurji/{PIC})")),
			"{content}"
		);
		assert_eq!(
			asked.with(PICTURE_QUERY),
			0,
			"a model that can't see it doesn't pay for it"
		);
		assert_eq!(asked.with(ORIGINAL_QUERY), 0);
	}

	#[tokio::test]
	async fn a_document_the_box_cannot_read_is_named() {
		let (r, asked) = ready(true).await;
		let body = r
			.body(&request("summarize it", vec![file("report.pdf", DOC)]))
			.await;

		let content = body["messages"][0]["content"].as_str().unwrap();
		assert!(
			content.contains(&format!("[report.pdf](/kurji/{DOC})")),
			"the model is told where it is, not handed something it can't read: {content}"
		);
		assert_eq!(asked.with(ORIGINAL_QUERY), 0, "a pdf is not fetched");
	}

	#[tokio::test]
	async fn a_fetch_that_fails_names_the_file_instead_of_failing_the_turn() {
		let (r, _asked) = ready(true).await;
		let body = r
			.body(&request("what is this?", vec![file("cat.png", GONE_ID)]))
			.await;

		let content = body["messages"][0]["content"].as_str().unwrap();
		assert!(content.contains("couldn't be read"), "{content}");
		assert!(content.contains(GONE_ID), "{content}");
	}

	/// A record too long to read is named, and its bytes are never fetched.
	#[tokio::test]
	async fn a_text_file_kurji_says_is_huge_is_named_unread() {
		let (r, asked) = ready(false).await;
		let body = r
			.body(&request("what does it say?", vec![file("log.txt", BIG_ID)]))
			.await;

		let content = body["messages"][0]["content"].as_str().unwrap();
		assert!(content.contains("too long to read here"), "{content}");
		assert_eq!(asked.with(ORIGINAL_QUERY), 0, "nothing was fetched");
		assert_eq!(asked.with(""), 1, "one question asked, one HEAD");
	}

	#[tokio::test]
	async fn a_text_file_past_the_budget_is_named_not_inlined() {
		let (r, _asked) = ready(false).await;
		// Every text file shares one budget for the turn.
		let mut budget = 10;
		let message =
			Message::user("read this").with_attachments(vec![file("trip.txt", NOTE_ID)]);
		let (text, images) = r.parts(&message, &mut budget).await;
		assert!(images.is_empty());
		assert!(text.contains("too long to read here"), "{text}");
		assert!(!text.contains("the lake trip"), "{text}");
		assert_eq!(budget, 10, "nothing was spent");
	}

	/// A message with more files than one prompt may carry: the first ones
	/// ride, the rest are named — and nothing past the cap is even asked for.
	#[tokio::test]
	async fn a_message_names_the_files_it_cannot_carry() {
		let (r, asked) = ready(false).await;
		let files: Vec<Attachment> = (0..MAX_FILES + 2)
			.map(|_| file("log.txt", NOTE_ID))
			.collect();
		let (text, _) = r
			.parts(
				&Message::user("read all").with_attachments(files),
				&mut MAX_TEXT_TOTAL,
			)
			.await;
		assert!(
			text.contains(&format!("only {MAX_FILES} files go with one message")),
			"{text}"
		);
		// One fetch for the lot: the same record asked twice is the same
		// record, and `Cache` is why the tool loop doesn't pay for it either.
		assert_eq!(asked.with(ORIGINAL_QUERY), 1);
	}

	#[tokio::test]
	async fn one_fetch_serves_every_round_of_a_turn() {
		let (r, asked) = ready(true).await;
		let ask = request("what is this?", vec![file("cat.png", PIC)]);
		r.body(&ask).await;
		r.body(&ask).await;
		assert_eq!(
			asked.with(PICTURE_QUERY),
			1,
			"the tool loop re-asks upstream; media is asked once"
		);
	}

	#[tokio::test]
	async fn a_message_with_nothing_attached_goes_out_untouched() {
		let (base, asked) = kurji().await;
		let cache = Arc::new(Cache::default());
		let r = resolver(&reqwest::Client::new(), &cache, &base, true);
		let body = r.body(&request("just words", vec![])).await;
		assert_eq!(body["messages"][0]["content"], "just words");
		assert_eq!(asked.count(), 0, "and nothing was asked of kurji");
	}

	/// A box with no kurji, or a file written by a hand we don't trust: the
	/// model hears about the file, and no route is built out of it.
	#[tokio::test]
	async fn nothing_is_fetched_for_a_route_that_is_not_a_media_id() {
		let (base, asked) = kurji().await;
		let cache = Arc::new(Cache::default());
		let r = resolver(&reqwest::Client::new(), &cache, &base, true);
		let body = r
			.body(&request("look", vec![file("stats.txt", "../../stats")]))
			.await;
		let content = body["messages"][0]["content"].as_str().unwrap();
		assert!(content.contains("couldn't be read"), "{content}");
		assert_eq!(asked.count(), 0, "not one request left this box");
	}

	/// The size kurji says a record is decides before anything is fetched.
	#[tokio::test]
	async fn the_head_is_what_the_decision_is_made_on() {
		let (r, asked) = ready(false).await;
		r.body(&request("read it", vec![file("trip.txt", NOTE_ID)]))
			.await;
		let log = asked.0.lock().unwrap().clone();
		assert_eq!(
			log.iter().map(|(m, _)| m.as_str()).collect::<Vec<_>>(),
			["HEAD", "GET"],
			"the type first, then the bytes: {log:?}"
		);
		assert_eq!(log[1].1, ORIGINAL_QUERY, "{log:?}");
	}

	/// With no length promised, the bound is kept on the way in: what arrives
	/// past the cap is dropped, and the file is named.
	#[tokio::test]
	async fn a_body_past_the_cap_is_dropped_as_it_arrives() {
		let (base, _asked) = kurji().await;
		let cache = Arc::new(Cache::default());
		let r = resolver(&reqwest::Client::new(), &cache, &base, false);
		let url = r.at(CHUNKED_ID, ORIGINAL_QUERY).unwrap();
		match r.get(url, NOTE.len() - 1).await.unwrap().1 {
			Body::Read(bytes) => panic!("{} bytes got through the cap", bytes.len()),
			Body::TooBig(_) => {},
		}
	}
}
