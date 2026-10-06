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
//! asked (a `HEAD`: the type, the size, a document's page count — no body),
//! and its answer decides:
//!
//! - **A picture, when the thinking row can see** (its `image>text` cap): the
//!   rung a vision model reads is asked for — **jpeg or png, ever**, the only
//!   types a llama.cpp image loader decodes honestly ([`for_model`] is that
//!   rule) — bounded, and `strict` so a WebP is never handed over as one
//!   (llama.cpp hallucinates over WebP; lanli's `look` learned that first).
//!   It is inlined as a data-URL part, the shape every OpenAI-compatible
//!   vision endpoint takes, and a box that serves anything else is named with
//!   its format, never sent. Not the original: a phone photo is megabytes, and
//!   history re-sends it on every turn of the conversation.
//! - **Words**: a text file is fetched as it was uploaded and inlined, so a
//!   model with no eyes can still read a note, a log, or a csv. Bytes that
//!   aren't UTF-8 are not words, and are named instead.
//! - **A document** (a pdf): its *words* — read out of it by the box
//!   (`type=text/plain`, poppler's `pdftotext`), bounded by the turn's word
//!   budget and cut at a page, with the pages that rode said in the prompt
//!   (`pages 1-8 of 40`). A scan has no words to read, so it becomes its
//!   first pages as pictures — the same `image>text` gate every picture
//!   meets — and a file neither path opens is named.
//! - **Anything else** (a zip, a movie): named, with its route. The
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

/// The most pages of one document that ride a prompt as pictures. A scan is
/// read the way a person flips through one: its beginning, bounded — and a
/// document is *one* file, so [`MAX_FILES`] doesn't bound these.
pub const MAX_PAGES: usize = 8;

/// The least text a page of a document has to carry before the extraction is
/// the document's words at all.
///
/// A scanned page yields nothing, a page number, or a stamp — under twenty
/// characters. A page of a document yields a line of writing or more. The
/// floor sits between the two, and the two mistakes are not symmetrical: a
/// scan read as words is a model answering about a document it never opened,
/// while a thin document looked at as pictures at least shows what is on it.
const WORDS_PER_PAGE: usize = 24;

/// poppler's page marker: `pdftotext` writes a form feed after every page of
/// a document. It is what makes a head of a document's text a whole number of
/// pages, and how a reader knows which pages it kept.
const PAGE_BREAK: u8 = 0x0c;

/// How long one file has to answer. A turn waits for all of them at once, and
/// none of them for longer than this: a wedged kurji is a sentence in the
/// prompt, not a turn nobody can stop.
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(20);

/// The rung a picture is fetched at: the size the gallery's own ladder already
/// shares (`1000_2`, an area), the type a llama.cpp image loader decodes
/// honestly ([`for_model`]'s `Err` target), and `strict` so a WebP — the
/// original or a sibling rung of the same transform — is never served in its
/// place.
const PICTURE_QUERY: &str = "type=image/jpeg&max=1000_2&strict=1";

/// The original bytes, for a file whose words are wanted as they were written.
const ORIGINAL_QUERY: &str = "raw=true";

/// A document's words — the whole thing, as the box's reader wrote it. A pdf
/// has no viewing default of its own (browsers render one natively), so this
/// is the only version of it this module ever asks for.
///
/// `text/plain` is the one text kurji writes a document's words as
/// (`extract::TYPE_TEXT`), which is why the ask needs no reader named on it.
const DOCUMENT_QUERY: &str = "type=text/plain";

/// The header kurji rides every answer for a document with: how many pages it
/// has, off the record's own probe.
///
/// A box without `pdfinfo` sends none, and is still read and looked at — the
/// sentence about pages then says which ones without the "of N".
const DOC_PAGES: &str = "x-doc-pages";

/// What one attachment turned out to be, once kurji was asked.
pub enum Resolved {
	/// A picture a vision model reads: bytes bounded, and the type kurji
	/// served them as — its word, not a filename's.
	Picture { mime: String, bytes: Arc<Vec<u8>> },
	/// A document's own pages, for a document the words don't describe (a
	/// scan): the first [`MAX_PAGES`] of them, and how long the document is
	/// when the box counted — the sentence `pages 1-8 of 40` comes from the
	/// pair.
	Pages {
		mime: String,
		pages: Vec<Arc<Vec<u8>>>,
		total: Option<u32>,
	},
	/// Words: a text file's own bytes.
	Words(Arc<Vec<u8>>),
	/// A document's words, as the box read them out.
	Document {
		text: Arc<Vec<u8>>,
		/// How many pages the document has, when the box counted them
		/// (the `x-doc-pages` header, off its own probe).
		total: Option<u32>,
		/// Did the read itself stop short of the document's end? Then what
		/// is here is its first pages however the budget trims below.
		more: bool,
	},
	/// Nothing this box hands a model — an archive, a movie, a picture nobody
	/// can see, a document whose words didn't come, or a fetch that failed.
	/// `why` is the note the model gets beside the link, empty when the link
	/// is all there is to say.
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
	/// Whether the model in force can see pictures — the thinking row's own
	/// `image>text` cap (`tavla::config::model_sees_images`).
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
				Resolved::Picture { mime, bytes } => match image_part(mime, bytes) {
					Some(part) => images.push(part),
					None => note(&mut text, &unreadable(file, mime)),
				},
				// A scan: the model is told which pages these are — and which
				// ones it isn't getting — before it looks at them
				Resolved::Pages { mime, pages, total } => {
					if for_model(mime).is_ok() {
						note(
							&mut text,
							&format!(
								"[{} — {}]",
								file.name,
								pages_note(pages.len() as u32, *total)
							),
						);
						for page in pages {
							if let Some(part) = image_part(mime, page) {
								images.push(part);
							}
						}
					} else {
						note(&mut text, &unreadable(file, mime));
					}
				},
				Resolved::Words(bytes) if bytes.len() <= *budget => {
					*budget -= bytes.len();
					text.push_str(&format!(
						"\n\n[{}]\n{}",
						file.name,
						String::from_utf8_lossy(bytes)
					));
				},
				// A document's words: as many whole pages as the turn's budget
				// holds, and the pages that rode said in the prompt
				Resolved::Document {
					text: words,
					total,
					more,
				} => {
					let room = (*budget).min(words.len());
					match head_of(words, room) {
						Some(head) => {
							*budget -= head.len();
							let kept = pages_kept(head);
							// The model has the document's own first pages only when
							// nothing was left behind — what the box's read stopped at,
							// or what the budget just cut
							let name = if *more || head.len() < words.len() {
								format!("{} — {}", file.name, pages_note(kept, *total))
							} else {
								file.name.clone()
							};
							text.push_str(&format!("\n\n[{name}]\n{}", String::from_utf8_lossy(head)));
						},
						// Not even one page fits what is left of the turn's
						// words: the link is the honest answer, as it is for a
						// text file past the budget
						None => note(
							&mut text,
							&format!("{} (too long to read here)", link(file)),
						),
					}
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
	/// take of it — words for a note, a picture for a picture, and a
	/// document's own shape for a document.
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
		let (mime, size, pages) = match self.head(&file.id).await {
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
		// A document: the box reads its words where it has any, and its pages
		// where it hasn't — the two halves of the path a pdf takes
		if is_document(&mime) {
			return self.document(file, pages).await;
		}
		if !is_words(&mime) {
			// An archive, a movie: nothing this box turns into something a
			// model reads. Say so, and where it is.
			return Resolved::Named { why: String::new() };
		}
		if size.is_some_and(|n| n > MAX_TEXT_BYTES as u64) {
			return Resolved::Named {
				why: "too long to read here".to_string(),
			};
		}
		self.words(file).await
	}

	/// A pdf, as the model can take it: its words when the box reads any out
	/// of it, its first pages when it doesn't and the model can see, and its
	/// name when neither path opens it.
	///
	/// Which of the two a document is, is *read*, not guessed: a born-digital
	/// pdf yields its text, a scan yields a page number at best (see
	/// [`has_words`]).
	async fn document(&self, file: &Attachment, total: Option<u32>) -> Resolved {
		let words = match self.text(file).await {
			Ok(words) => Some(words),
			Err(why) => {
				// A box with no reader, or a fetch that failed: the pictures
				// below are still worth a look, so this is not the end
				log::warn!("the words of {} didn't come: {why}", file.id);
				None
			},
		};
		if let Some((text, more)) =
			words.filter(|(text, _)| has_words(text, total, self.sees_images))
		{
			return Resolved::Document {
				text: Arc::new(text),
				total,
				more,
			};
		}
		// Nothing worth reading: a scan, whose pages are pictures with a page
		// number on them — or a box with no reader at all. A model that can't
		// see doesn't pay for a look it can't use.
		if !self.sees_images {
			return Resolved::Named { why: String::new() };
		}
		self.pages(file, total).await
	}

	/// A document's words, as the box read them out: whole pages, and whether
	/// there is more of the document than came back.
	async fn text(&self, file: &Attachment) -> Result<(Vec<u8>, bool), String> {
		let url = self.at(&file.id, DOCUMENT_QUERY)?;
		match self.get(url, MAX_TEXT_BYTES, true).await? {
			(_, Body::Read(text)) => Ok((whole_pages(text), false)),
			// The box's answer was longer than this one will hold: what fits
			// is still the document's *first pages*, cut at a page break so
			// what the model reads ends where a page ended
			(_, Body::TooBig { head, .. }) => Ok((whole_pages(head), true)),
		}
	}

	/// A scan's pages, as pictures — the first [`MAX_PAGES`] of them, and
	/// never past the document's own end when the box counted it.
	async fn pages(&self, file: &Attachment, total: Option<u32>) -> Resolved {
		let count = total.map_or(MAX_PAGES as u32, |total| total.min(MAX_PAGES as u32));
		let mut mime = String::new();
		let mut pages: Vec<Arc<Vec<u8>>> = Vec::new();
		for page in 0..count {
			match self.page(file, page).await {
				Ok((served, bytes)) => {
					mime = served;
					pages.push(Arc::new(bytes));
				},
				// Past the end of a document nobody counted, or a page that
				// wouldn't build: the pages already here are its beginning,
				// and that is what the model gets
				Err(why) => {
					log::warn!("page {} of {}: {why}", page + 1, file.id);
					break;
				},
			}
		}
		if pages.is_empty() {
			return gone(file, "no page of it could be read".to_string());
		}
		Resolved::Pages { mime, pages, total }
	}

	/// One page of a document, at the rung a vision model reads — the same ask
	/// a picture gets, plus which page.
	async fn page(
		&self,
		file: &Attachment,
		page: u32,
	) -> Result<(String, Vec<u8>), String> {
		let url = self.at(&file.id, &format!("{PICTURE_QUERY}&page={page}"))?;
		match self.get(url, MAX_IMAGE_BYTES, false).await? {
			(mime, Body::Read(bytes)) if mime.starts_with("image/") => Ok((mime, bytes)),
			(mime, Body::Read(_)) => Err(format!("kurji served '{mime}' for a page")),
			(_, Body::TooBig { size, .. }) => Err(match size {
				Some(size) => format!("{}, too big to send", format_size(size as usize)),
				None => "too big to send".to_string(),
			}),
		}
	}

	/// A picture, at the rung a vision model reads. The original is never
	/// sent: a screen-sized JPEG is what the model can use, and what keeps a
	/// conversation's pictures from riding every turn of it at full weight.
	async fn picture(&self, file: &Attachment) -> Resolved {
		let url = match self.at(&file.id, PICTURE_QUERY) {
			Ok(url) => url,
			Err(why) => return gone(file, why),
		};
		match self.get(url, MAX_IMAGE_BYTES, false).await {
			Ok((mime, Body::Read(bytes))) if mime.starts_with("image/") => Resolved::Picture {
				mime,
				bytes: Arc::new(bytes),
			},
			Ok((mime, Body::Read(_))) => {
				gone(file, format!("kurji served '{mime}' for a picture"))
			},
			Ok((_, Body::TooBig { size, .. })) => Resolved::Named {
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
		match self.get(url, MAX_TEXT_BYTES, false).await {
			Ok((_, Body::Read(bytes))) if std::str::from_utf8(&bytes).is_ok() => {
				Resolved::Words(Arc::new(bytes))
			},
			Ok((_, Body::Read(_))) => Resolved::Named {
				why: "not words this box reads".to_string(),
			},
			Ok((_, Body::TooBig { .. })) => Resolved::Named {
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

	/// What kurji says the record is: the type it would serve, how big the
	/// original is when it says, and — for a document — how many pages it has
	/// (`x-doc-pages`, off its own probe). A `HEAD`, so nothing is fetched to
	/// find out.
	async fn head(&self, id: &str) -> Result<(String, Option<u64>, Option<u32>), String> {
		let url = self.at(id, "")?;
		let res = self.send(reqwest::Method::HEAD, url).await?;
		Ok((served_type(&res), said_length(&res), doc_pages(&res)))
	}

	/// One file's bytes, bounded: the type kurji served them as, and the body
	/// — or that there is more of it than [`Resolver`] is willing to hold.
	///
	/// `keep_head` is for a reader that can use a long body's beginning: past
	/// the cap, the bytes that fit come back as [`Body::TooBig`]'s `head`
	/// instead of being dropped, and the caller decides what they are (a
	/// document's first pages are worth more than its name; half a picture is
	/// nothing at all).
	async fn get(
		&self,
		url: reqwest::Url,
		cap: usize,
		keep_head: bool,
	) -> Result<(String, Body), String> {
		let res = self.send(reqwest::Method::GET, url).await?;
		let mime = served_type(&res);
		// `MEDIA_XACCEL` hands the bytes to nginx, and this box talks to
		// kurji's own port: the redirect arrives as a header, and an empty
		// body is not the file.
		if res.headers().contains_key("x-accel-redirect") {
			return Err("media is offloaded to nginx, and tavla reads it directly".to_string());
		}
		let said = said_length(&res);
		if said.is_some_and(|n| n > cap as u64) && !keep_head {
			return Ok((mime, Body::TooBig {
				head: Vec::new(),
				size: said,
			}));
		}
		let mut bytes = Vec::new();
		let mut stream = res.bytes_stream();
		while let Some(chunk) = stream.next().await {
			let chunk = chunk.map_err(|e| e.to_string())?;
			if bytes.len() + chunk.len() > cap {
				// The head is what fits of this chunk, not nothing: a body
				// arrives in whatever pieces the wire and the server chose,
				// and one piece past the cap must not throw the answer away
				if keep_head {
					bytes.extend_from_slice(&chunk[..cap - bytes.len()]);
				} else {
					bytes.clear();
				}
				return Ok((mime, Body::TooBig {
					head: bytes,
					size: said,
				}));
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

/// How many pages kurji says a document has, off the header that rides every
/// answer for one. `None` for anything that isn't a document, and for a
/// document no probe counted — a box without `pdfinfo` still reads and
/// renders one, it just can't say how long it was.
fn doc_pages(res: &reqwest::Response) -> Option<u32> {
	res
		.headers()
		.get(DOC_PAGES)
		.and_then(|v| v.to_str().ok())
		.and_then(|v| v.parse().ok())
}

/// What came back for one file: the bytes, or — with the length when kurji
/// said it — that there are more of them than this box will hold.
///
/// `head` carries the beginning of a long body for the callers that asked to
/// keep one ([`Resolver::get`]), and is empty for the ones that didn't.
enum Body {
	Read(Vec<u8>),
	TooBig { head: Vec<u8>, size: Option<u64> },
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

/// Is this a document the box can read — and look at?
///
/// A pdf, because that is the one kind kurji calls a document: `pdftoppm`
/// renders its pages, `pdftotext` reads them, and its records carry the page
/// count. The list lives there, not here (`SourceKind::Document`); this is
/// the line that follows it the day the registry grows a second kind.
fn is_document(mime: &str) -> bool { mime == "application/pdf" }

/// Is an extraction the document's *words*, or a scan's residue?
///
/// A scan's page yields nothing at all, a page number, or a stamp — under
/// twenty characters. A page of a document yields a line of writing. The
/// floor sits between the two, and it only decides anything for a model that
/// can see: one that cannot is handed whatever words there are, however thin
/// — a stamp beats a bare link, which is all the other path would have left
/// it. For a model that *can* see, the two mistakes are not symmetrical: a
/// scan read as words is a model answering about a document it never opened,
/// while a thin document shown as pictures at least shows what is on it.
fn has_words(text: &[u8], pages: Option<u32>, sees: bool) -> bool {
	// A page break is whitespace too, so this counts the *marks* a page left:
	// one word a page will not do
	let marks = text.iter().filter(|b| !b.is_ascii_whitespace()).count();
	if !sees {
		return marks > 0;
	}
	marks >= WORDS_PER_PAGE * pages.unwrap_or(1).max(1) as usize
}

/// A document's text, cut back to its last whole page.
///
/// The reader writes a form feed after every page, so a body that stops
/// anywhere else stopped *inside* a page — and half a page is a sentence the
/// model can't place. Text with no page break at all is one page (or a reader
/// that writes none), and is taken whole.
fn whole_pages(text: Vec<u8>) -> Vec<u8> {
	match text.iter().rposition(|b| *b == PAGE_BREAK) {
		Some(last) if last + 1 < text.len() => text[..=last].to_vec(),
		_ => text,
	}
}

/// The head of a document's words that fits `room`, cut at a page break.
///
/// `None` when not even one whole page fits: a page is the smallest unit of a
/// document, and the callers name the file rather than hand over a fragment.
fn head_of(text: &[u8], room: usize) -> Option<&[u8]> {
	if text.len() <= room {
		return Some(text);
	}
	let cut = text.get(..room)?.iter().rposition(|b| *b == PAGE_BREAK)?;
	text.get(..=cut)
}

/// How many pages a document's text covers: one form feed a page, which is
/// how `pdftotext` writes it and what the reader's own count is worth.
fn pages_kept(text: &[u8]) -> u32 {
	text.iter().filter(|b| **b == PAGE_BREAK).count() as u32
}

/// Which pages of a document came, in the words the model reads: `pages 1-8
/// of 40` when the document holds more, `pages 1-8` when nobody counted it,
/// and `page 1 of 40` when one page is the whole of it.
///
/// The total is the box's own (the page count that rides its answers), and
/// the sentence is the one a person hears back too: "I've read pages 1-8 of
/// the 40".
fn pages_note(kept: u32, total: Option<u32>) -> String {
	let kept = kept.max(1);
	let range = if kept == 1 {
		"page 1".to_string()
	} else {
		format!("pages 1-{kept}")
	};
	match total.filter(|total| *total > kept) {
		Some(total) => format!("{range} of {total}"),
		None => range,
	}
}

/// May a picture's bytes ride a model prompt, and if not, what is the one form
/// to ask the box for in its place? — **an image to a model is jpeg or png,
/// ever.**
///
/// `Ok(())`: a llama.cpp image loader decodes these bytes honestly, and they
/// may ride a `data:` part as they are. `Err(target)`: it does not — a WebP
/// above all is hallucinated over, an answer about a picture the model never
/// decoded — and the box is asked for `target` in its place (what
/// [`PICTURE_QUERY`] names). Bytes that come back in any other type are
/// refused with [`unreadable`], never sent.
///
/// lanli's `look::readable` is the same rule, learned first; the same loader,
/// so the same rule.
fn for_model(mime: &str) -> Result<(), &'static str> {
	let mime = mime.split(';').next().unwrap_or(mime).trim();
	if mime == "image/jpeg" || mime == "image/png" {
		Ok(())
	} else {
		Err("image/jpeg")
	}
}

/// One picture, as the part every OpenAI-compatible vision endpoint takes —
/// or `None` for a type the model can't read ([`for_model`]), which the caller
/// names with [`unreadable`] instead.
fn image_part(mime: &str, bytes: &[u8]) -> Option<Value> {
	let url = data_url(mime, bytes)?;
	Some(json!({
		"type": "image_url",
		"image_url": { "url": url },
	}))
}

/// What the model is told about a picture this box won't hand it — the file's
/// link, the type kurji served, and the rule it broke, named. Never a silent
/// drop (see [`for_model`]).
fn unreadable(file: &Attachment, mime: &str) -> String {
	format!(
		"{} ({mime} — a model is handed jpeg or png only, so this stayed here)",
		link(file)
	)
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

/// A `data:` URL, for a part a vision model reads — `None` for a type it can't
/// ([`for_model`]). The rule sits here, at the one door a picture leaves
/// through, so a WebP or a gif reaches a prompt only by a caller that stopped
/// using this function.
fn data_url(mime: &str, bytes: &[u8]) -> Option<String> {
	use base64::Engine;

	for_model(mime).ok()?;
	Some(format!(
		"data:{mime};base64,{}",
		base64::engine::general_purpose::STANDARD.encode(bytes)
	))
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

	/// What the mock's picture rung serves, and what a text record says: kept
	/// different from the original's own bytes so a test can tell which one was
	/// asked for.
	const JPEG: &[u8] = b"\xFF\xD8\xFFrung pixels";
	const NOTE: &[u8] = b"the lake trip was 2019";
	const HUGE: u64 = 900 * 1024 * 1024;

	const PIC: &str = "hobab_dabab_kizuz_bogab";
	const DOC: &str = "hobab_dabab_kizuz_bodab";
	const SCAN: &str = "hobab_dabab_kizuz_bodam";
	const TINY_SCAN: &str = "hobab_dabab_kizuz_bodap";
	const LONG: &str = "hobab_dabab_kizuz_bodat";
	const NOTE_ID: &str = "hobab_dabab_kizuz_bofab";
	const BIG_ID: &str = "hobab_dabab_kizuz_bogag";
	const CHUNKED_ID: &str = "hobab_dabab_kizuz_bogam";
	const GONE_ID: &str = "hobab_dabab_kizuz_bogaz";
	const WEBP: &str = "hobab_dabab_kizuz_bogav";
	const RAW_WEBP: &str = "hobab_dabab_kizuz_bogar";

	/// The pages of the mock's text pdf, a line each: the pages a trimmed read
	/// names are the pages a test can look for.
	const DOC_TEXT: [&str; 4] = [
		"the lake trip was 2019 and we stayed a week",
		"the second page says something else entirely",
		"page three is the one with the numbers on it",
		"the last page is the one that signs it off",
	];
	/// How many pages the mock's scans claim — the second is longer than
	/// [`MAX_PAGES`], the third shorter, which is the whole difference between
	/// `pages 1-8 of 40` and `pages 1-3`.
	const SCAN_PAGES: u32 = 40;
	const TINY_PAGES: u32 = 3;
	const LONG_PAGES: u32 = 3;

	/// A pdf's text, as poppler writes it: every page's words, then a form
	/// feed — the page marker a trimmed read counts.
	fn extraction() -> Vec<u8> {
		let mut text = String::new();
		for page in DOC_TEXT {
			text.push_str(page);
			text.push('\n');
			text.push(PAGE_BREAK as char);
		}
		text.into_bytes()
	}

	/// A scan: one page break a page and not one word — what the reader makes of
	/// a document that is pictures.
	fn no_words(pages: u32) -> Vec<u8> { vec![PAGE_BREAK; pages as usize] }

	/// A document whose words are longer than this box reads in one go: three
	/// pages of 30 KB, so the fetch's own cap lands inside the third.
	fn long_extraction() -> Vec<u8> {
		let mut text = String::new();
		for page in 1..=LONG_PAGES {
			text.push_str(&format!("page {page} begins "));
			text.push_str(&"x".repeat(30_000));
			text.push('\n');
			text.push(PAGE_BREAK as char);
		}
		text.into_bytes()
	}

	/// Every request the mock was asked for, as `(method, query)`.
	#[derive(Default)]
	struct Asked(Mutex<Vec<(String, String)>>);

	impl Asked {
		fn push(&self, method: &Method, uri: &Uri) {
			self.0.mlock().push((
				method.to_string(),
				uri.query().unwrap_or_default().to_string(),
			));
		}

		fn count(&self) -> usize { self.0.mlock().len() }

		/// How many requests carried this query, of any method.
		fn with(&self, query: &str) -> usize {
			self.0.mlock().iter().filter(|(_, q)| q == query).count()
		}

		/// How many requests carried a query *starting* with this — a
		/// document's pages are one ask a page.
		fn matching(&self, prefix: &str) -> usize {
			self
				.0
				.mlock()
				.iter()
				.filter(|(_, q)| q.starts_with(prefix))
				.count()
		}
	}

	/// A stand-in kurji: one picture, the documents, one note, one record too
	/// long to read, and a head that answers without a body.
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
			DOC => document(DOC_TEXT.len() as u32, extraction(), query),
			SCAN => document(SCAN_PAGES, no_words(SCAN_PAGES), query),
			TINY_SCAN => document(TINY_PAGES, no_words(TINY_PAGES), query),
			LONG => document(LONG_PAGES, long_extraction(), query),
			NOTE_ID => {
				([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], NOTE).into_response()
			},
			// A record kurji typed webp: asked strictly for jpeg, the
			// conversion a real box makes (`raster_format` reads webp and
			// encodes jpeg).
			WEBP if query == PICTURE_QUERY => {
				([(header::CONTENT_TYPE, "image/jpeg")], JPEG).into_response()
			},
			WEBP => ([(header::CONTENT_TYPE, "image/webp")], b"RIFF....WEBP").into_response(),
			// A box that hands back webp even asked strictly for jpeg — the
			// answer [`for_model`] refuses rather than send.
			RAW_WEBP => {
				([(header::CONTENT_TYPE, "image/webp")], b"RIFF....WEBP").into_response()
			},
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

	/// One document, as kurji answers for one: the record itself (its type, and
	/// the page count that rides every answer for it), the text version (its
	/// words), and a page render (that page's picture — past the end, the
	/// honest 400).
	fn document(pages: u32, text: Vec<u8>, query: &str) -> Response {
		if query.is_empty() {
			let mut res = (
				[(header::CONTENT_TYPE, "application/pdf")],
				b"%PDF-1.4".as_slice(),
			)
				.into_response();
			res
				.headers_mut()
				.insert("x-doc-pages", HeaderValue::from(pages));
			return res;
		}
		if query == DOCUMENT_QUERY {
			return ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], text)
				.into_response();
		}
		let page = query
			.strip_prefix(PICTURE_QUERY)
			.and_then(|rest| rest.strip_prefix("&page="))
			.and_then(|page| page.parse::<u32>().ok());
		match page {
			Some(page) if page < pages => {
				([(header::CONTENT_TYPE, "image/jpeg")], JPEG).into_response()
			},
			Some(_) => (StatusCode::BAD_REQUEST, "Page past the end.").into_response(),
			None => (StatusCode::NOT_FOUND, "no such version").into_response(),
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
			client_id: None,
			members: None,
			assistant: None,
			title: None,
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

	/// A pdf is *read*: the box's own extraction rides the prompt, page breaks
	/// and all — and a model with no eyes gets it just the same, because words
	/// are words.
	#[tokio::test]
	async fn a_document_is_read_for_its_words() {
		let (r, asked) = ready(false).await;
		let body = r
			.body(&request("summarize it", vec![file("report.pdf", DOC)]))
			.await;

		let content = body["messages"][0]["content"].as_str().unwrap();
		assert!(content.contains("[report.pdf]"), "{content}");
		assert!(content.contains(DOC_TEXT[0]), "{content}");
		assert!(content.contains(DOC_TEXT[3]), "{content}");
		assert!(
			!content.contains("pages"),
			"nothing was left out: {content}"
		);
		assert_eq!(asked.with(DOCUMENT_QUERY), 1, "one read of the document");
		assert_eq!(
			asked.with(ORIGINAL_QUERY),
			0,
			"the pdf itself is never fetched"
		);
	}

	/// A document longer than the turn's words: whole pages ride, and the model
	/// is told which ones — the sentence the person hears back too.
	#[tokio::test]
	async fn a_document_past_the_word_budget_is_trimmed_at_a_page() {
		let (r, _asked) = ready(false).await;
		let message =
			Message::user("read this").with_attachments(vec![file("report.pdf", DOC)]);
		// Room for the first two pages and their breaks, not for a third
		let mut budget = DOC_TEXT[0].len() + DOC_TEXT[1].len() + 4;
		let (text, images) = r.parts(&message, &mut budget).await;
		assert!(images.is_empty(), "a document with words rides as words");
		assert!(text.contains("pages 1-2 of 4"), "{text}");
		assert!(
			text.contains(DOC_TEXT[0]) && text.contains(DOC_TEXT[1]),
			"{text}"
		);
		assert!(!text.contains(DOC_TEXT[2]), "{text}");
		assert!(
			budget < DOC_TEXT[0].len(),
			"what rode came out of the budget"
		);
	}

	/// A document whose own words outrun what this box reads in one go still
	/// rides as its first pages — the head is cut at a page, and the pages it
	/// is are said.
	#[tokio::test]
	async fn a_long_document_rides_as_the_pages_that_fit() {
		let (r, asked) = ready(false).await;
		let body = r
			.body(&request("summarize it", vec![file("book.pdf", LONG)]))
			.await;

		let content = body["messages"][0]["content"].as_str().unwrap();
		assert!(content.contains("pages 1-2 of 3"), "{content}");
		assert!(content.contains("page 1 begins"), "{content}");
		assert!(!content.contains("page 3 begins"), "{content}");
		assert_eq!(asked.with(DOCUMENT_QUERY), 1, "read once, however long");
	}

	/// The rule in one place: jpeg and png pass, and everything else — a webp
	/// above all — is asked of the box as jpeg, never sent as itself.
	#[test]
	fn only_jpeg_or_png_goes_to_a_model() {
		for ok in ["image/jpeg", "image/png", "image/jpeg; charset=binary"] {
			assert!(for_model(ok).is_ok(), "{ok} is a type a model reads");
		}
		for no in [
			"image/webp",
			"image/gif",
			"image/avif",
			"image/heic",
			"image/tiff",
		] {
			assert_eq!(
				for_model(no),
				Err("image/jpeg"),
				"{no} is converted, never sent"
			);
		}
		// And the door itself: no `data:` URL, no part, for a type the model
		// can't read.
		assert!(data_url("image/jpeg", b"\xFF\xD8").is_some());
		assert!(data_url("image/png", b"\x89PNG").is_some());
		assert!(data_url("image/webp", b"RIFF").is_none());
		assert!(image_part("image/gif", b"GIF89a").is_none());
	}

	/// A record kurji typed webp comes out of the picture rung as jpeg: the
	/// ask is strict, so a box-held webp is converted, not forwarded.
	#[tokio::test]
	async fn a_box_held_webp_is_asked_for_as_jpeg() {
		let (r, asked) = ready(true).await;
		let body = r
			.body(&request("what is this?", vec![file("cat.webp", WEBP)]))
			.await;

		let parts = body["messages"][0]["content"]
			.as_array()
			.expect("a parts array");
		assert_eq!(parts[1]["type"], "image_url");
		let url = parts[1]["image_url"]["url"].as_str().unwrap();
		assert!(url.starts_with("data:image/jpeg;base64,"), "{url}");
		assert_eq!(asked.with(PICTURE_QUERY), 1, "the strict jpeg ask");
	}

	/// A box that hands back webp even asked for jpeg: the bytes never ride a
	/// prompt, and the model is told which type it wasn't given.
	#[tokio::test]
	async fn a_type_the_model_cannot_read_is_named_not_sent() {
		let (r, _asked) = ready(true).await;
		let body = r
			.body(&request("what is this?", vec![file("cat.webp", RAW_WEBP)]))
			.await;

		let content = &body["messages"][0]["content"];
		assert!(
			!content.to_string().contains("data:image"),
			"no part carried the webp: {content}"
		);
		let said = content.as_str().expect("words, with the link");
		assert!(said.contains("image/webp"), "{said}");
		assert!(said.contains(&format!("/kurji/{RAW_WEBP}")), "{said}");
	}

	/// A scan has no words to read, so it becomes its first pages as pictures —
	/// and only a model that can see pays for them.
	#[tokio::test]
	async fn a_scan_becomes_pages_when_the_model_can_see() {
		let (r, asked) = ready(true).await;
		let body = r
			.body(&request("what does it say?", vec![file("scan.pdf", SCAN)]))
			.await;

		let parts = body["messages"][0]["content"]
			.as_array()
			.expect("a parts array");
		assert_eq!(parts[0]["type"], "text");
		let said = parts[0]["text"].as_str().unwrap();
		assert!(said.contains("pages 1-8 of 40"), "{said}");
		let images = parts[1..]
			.iter()
			.filter(|part| part["type"] == "image_url")
			.count();
		assert_eq!(images, MAX_PAGES, "the first pages of it, bounded");
		assert_eq!(
			asked.matching(&format!("{PICTURE_QUERY}&page=")),
			MAX_PAGES,
			"one ask a page, and none past the cap"
		);
	}

	/// A scan with fewer pages than the cap: every page comes, so the sentence
	/// claims no head — and nothing is asked for past the end.
	#[tokio::test]
	async fn a_short_scan_is_the_whole_of_it() {
		let (r, asked) = ready(true).await;
		let body = r
			.body(&request("read it", vec![file("card.pdf", TINY_SCAN)]))
			.await;

		let parts = body["messages"][0]["content"].as_array().unwrap();
		let said = parts[0]["text"].as_str().unwrap();
		assert!(said.contains("pages 1-3"), "{said}");
		assert!(!said.contains(" of "), "all of it came: {said}");
		assert_eq!(
			asked.matching(&format!("{PICTURE_QUERY}&page=")),
			TINY_PAGES as usize
		);
	}

	/// The same scan with a model that can't see: a link it can quote, and not
	/// one byte fetched to look at.
	#[tokio::test]
	async fn a_scan_nobody_can_see_is_a_link() {
		let (r, asked) = ready(false).await;
		let body = r
			.body(&request("read it", vec![file("scan.pdf", SCAN)]))
			.await;

		let content = body["messages"][0]["content"].as_str().unwrap();
		assert!(
			content.contains(&format!("[scan.pdf](/kurji/{SCAN})")),
			"{content}"
		);
		assert_eq!(asked.matching(&format!("{PICTURE_QUERY}&page=")), 0);
	}

	/// The trimmers and the sentence, on their own: a page is the smallest unit
	/// of a document, and what the model is told about is what it got.
	#[test]
	fn a_documents_words_are_cut_at_a_page() {
		// A head that stops mid-page is cut back to the break
		let text = extraction();
		let cut = whole_pages(text[..text.len() - 4].to_vec());
		assert_eq!(cut.len(), extraction().len() - DOC_TEXT[3].len() - 2);
		assert_eq!(pages_kept(&cut), 3);
		// …and one that ends where a page ended is left alone
		assert_eq!(whole_pages(text.clone()), text);

		// Room for exactly two pages, and the break that ends the second
		let two = DOC_TEXT[0].len() + DOC_TEXT[1].len() + 4;
		let head = head_of(&text, two).unwrap();
		assert_eq!(pages_kept(head), 2);
		assert_eq!(head.len(), two);
		// Room for less than a page: nothing, so the caller names the file
		assert_eq!(head_of(&text, 3), None);
		// Everything fits, and is taken whole
		assert_eq!(head_of(&text, text.len()), Some(&text[..]));

		assert_eq!(pages_note(8, Some(40)), "pages 1-8 of 40");
		assert_eq!(pages_note(8, None), "pages 1-8");
		assert_eq!(pages_note(3, Some(3)), "pages 1-3");
		assert_eq!(pages_note(1, Some(9)), "page 1 of 9");
	}

	/// A scan's residue is not the document's words: a page number or a stamp
	/// is under a line of writing, and a model that can see is better served by
	/// the pages themselves. A model that can't see takes whatever there is.
	#[test]
	fn a_scans_residue_is_not_words() {
		let scan = no_words(40);
		assert!(!has_words(&scan, Some(40), true));
		assert!(
			!has_words(&scan, Some(40), false),
			"nothing at all, either way"
		);

		let stamped = b"CONFIDENTIAL\x0cCONFIDENTIAL\x0c".to_vec();
		assert!(!has_words(&stamped, Some(2), true));
		assert!(
			has_words(&stamped, Some(2), false),
			"thin beats a bare link"
		);

		let words = extraction();
		assert!(has_words(&words, Some(4), true));
		assert!(has_words(&words, Some(4), false));
		// Nobody counted the pages: a page's worth of words is the floor
		assert!(has_words(&words, None, true));
		assert!(!has_words(b"CONFIDENTIAL".to_vec().as_slice(), None, true));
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
		// A budget nothing can exhaust: this cell is about the file cap.
		let mut budget = MAX_TEXT_TOTAL;
		let (text, _) = r
			.parts(
				&Message::user("read all").with_attachments(files),
				&mut budget,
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
		let log = asked.0.mlock().clone();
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
		match r.get(url, NOTE.len() - 1, false).await.unwrap().1 {
			Body::Read(bytes) => panic!("{} bytes got through the cap", bytes.len()),
			Body::TooBig { head, .. } => {
				assert!(head.is_empty(), "a caller that asked for none")
			},
		}
	}
}
