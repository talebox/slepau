//! The counter's client (docs/dacru.md §The media room) — how a mount
//! lists the gallery's records and hands it new ones.
//!
//! media keeps no HTTP door for "what have I got": the listing is the
//! socket view the gallery itself renders, `views/all/paged`
//! (`slepau/media/src/socket.rs`), curated wing only, newest first, one
//! page at a time. So this client is request/reply over that socket, the
//! way [`crate::facets`] speaks to lanli — except that a room is many
//! pages, so the pages ride **one** connection: connect, ask until the
//! counter stops adding rows, hang up.
//!
//! - [`records`] — every record the person can see, flat.
//! - [`record`] — one by id (`media/<id>`), for a verb that was handed a
//!   path and needs the hash behind it.
//! - [`post`] — a birth: the same `POST /media/media` the gallery's
//!   uploads use, with the file's name on it, answering the record the
//!   node made.
//!
//! The bytes behind a record come from the blob door by `b3`
//! ([`crate::hosts::blob`]), like everything else the mount faults in.

use serde::Deserialize;

/// Where media's stream is on a monolithic node, like [`crate::hosts`]'s
/// doors.
pub const STREAM: &str = "/media/stream";
/// The gallery's own upload door — a birth is not a special one.
pub const POST: &str = "/media/media";

/// Rows per page. media caps a page at 100 (`MAX_PAGE_LIMIT`), so asking
/// for more only makes the counter shorten it.
pub const PAGE: usize = 100;

/// How many pages one listing will walk before it calls the counter
/// hostile. 100k records is far past a household's counter, and a door
/// that pages forever must not become a mount that lists forever.
const MAX_PAGES: usize = 1_000;

/// What a record's bytes are — media's own `meta`.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct Meta {
	#[serde(default)]
	pub size: u64,
	/// The mime the node inferred; empty when it couldn't tell.
	#[serde(default, rename = "type")]
	pub mime: String,
	/// Full blake3, hex — where the original lives in the blob store.
	/// `None` on a record whose bytes predate the store.
	#[serde(default)]
	pub b3: Option<String>,
}

/// When a photo was taken, off media's date ladder.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
pub struct Taken {
	/// Seconds since epoch.
	pub ts: i64,
}

/// One record, as the counter's view answers it. Everything else on the
/// wire (tiers, versions, probes, arrival) is the gallery's business —
/// a room needs a name, a size, a hash and a date.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct Record {
	pub id: String,
	#[serde(default)]
	pub name: String,
	#[serde(default)]
	pub meta: Meta,
	/// When the record was made, seconds since epoch.
	#[serde(default)]
	pub created: u64,
	/// When it was captured, when anybody knows.
	#[serde(default)]
	pub taken: Option<Taken>,
}

impl Record {
	/// The timestamp a `stat` should show: when it was taken, if that's
	/// known — a photo's date is the one a person means — and when the
	/// record was made otherwise. Nanoseconds, the mount's unit.
	pub fn mtime_ns(&self) -> u64 {
		let secs = self
			.taken
			.map(|t| t.ts.max(0) as u64)
			.filter(|ts| *ts > 0)
			.unwrap_or(self.created);
		secs.saturating_mul(1_000_000_000)
	}
}

/// One page of the counter's view.
#[derive(Debug, Default, Deserialize)]
struct Paged {
	#[serde(default)]
	data: Vec<Record>,
}

/// What the upload door said, once it said anything. The distinction a
/// drain lives by, the same one [`crate::canon::Reply`] draws: the outer
/// `Err` is nobody answered (retry), [`Reply::Refused`] is an answer that
/// won't change (surface it, let the line go).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
	/// The node took the bytes and made (or already had) this record.
	Took(Record),
	/// It will never take them as asked — the node's reason, verbatim.
	Refused(String),
}

/// The `content-disposition` a birth carries, so the record wears the
/// file's own name. RFC 5987's extended form, percent-encoded whole, so a
/// name with quotes, semicolons or umlauts can never break the header
/// (`crate::hosts::query_escape` escapes everything but the unreserved
/// set, which is more than the form needs and exactly as legal).
pub fn disposition(name: &str) -> String {
	format!(
		"attachment; filename*=UTF-8''{}",
		crate::hosts::query_escape(name)
	)
}

/// What a status means to a birth — pure, so the taxonomy is pinned
/// without a server. 2xx parses as the record; 401/408/429 and every 5xx
/// are the outer `Err` (come back later); the rest is the node's final
/// no. The same carve-out `crate::canon::classify` makes, for the same
/// reason: a stale token is a login away, not a lost photo.
fn classify(status: u16, text: &str) -> Result<Reply, String> {
	if (200..300).contains(&status) {
		let record: Record = serde_json::from_str(text)
			.map_err(|_| "the node's answer didn't make sense".to_string())?;
		return Ok(Reply::Took(record));
	}
	if status >= 500 || matches!(status, 401 | 408 | 429) {
		return Err(format!("the node answered {status}"));
	}
	let reason = text.trim();
	Ok(Reply::Refused(if reason.is_empty() {
		format!("the node answered {status}")
	} else {
		reason.to_string()
	}))
}

/// The body of one page ask — pure, so the shape is pinned without a
/// server. `after` resumes past a page's last row.
fn page_query(after: Option<&str>, limit: usize) -> String {
	match after {
		Some(id) => {
			serde_json::json!({ "cursor": { "after": id }, "limit": limit }).to_string()
		},
		None => serde_json::json!({ "limit": limit }).to_string(),
	}
}

#[cfg(feature = "conn")]
mod wire {
	use std::time::Duration;

	use futures_util::{SinkExt, StreamExt};
	use tokio_tungstenite::{WebSocketStream, tungstenite::Message};

	use super::*;
	use crate::{
		conn::{self, Config, Stream},
		proto::{self, MessageType, SocketMessage},
	};

	/// How long one listing may take end to end — a mount must answer,
	/// never hang. The room's own patience is shorter still; this is the
	/// backstop.
	const PATIENCE: Duration = Duration::from_secs(10);

	fn garbled<E>(_: E) -> String { "the counter's answer didn't make sense".into() }

	/// A connection with a question or two on it. One socket, asks
	/// numbered in order — the counter answers each with the id it was
	/// asked under, so pages can't cross.
	struct Asking {
		ws: WebSocketStream<Stream>,
		nth: usize,
	}

	impl Asking {
		async fn open(cfg: &Config, token: Option<&str>) -> Result<Self, String> {
			Ok(Self {
				ws: conn::connect(cfg, token).await?,
				nth: 0,
			})
		}

		/// One request/reply. `Ok(None)` is the counter saying no — a
		/// resource it doesn't know, or a record that isn't there.
		async fn ask(
			&mut self,
			resource: &str,
			value: Option<String>,
		) -> Result<Option<String>, String> {
			self.nth += 1;
			let id = self.nth;
			let m = SocketMessage {
				id: Some(id),
				resource: resource.into(),
				value,
				..Default::default()
			};
			self
				.ws
				.send(Message::Text(proto::to_text(&m).into()))
				.await
				.map_err(|err| format!("couldn't ask the counter: {err}"))?;
			while let Some(frame) = self.ws.next().await {
				let m = match frame {
					Ok(Message::Text(t)) => proto::from_text(&t),
					// tungstenite answers pings for us; resource pings have no id
					Ok(_) => None,
					Err(err) => return Err(format!("the counter's socket broke: {err}")),
				};
				let Some(m) = m else { continue };
				if m.id != Some(id) {
					continue;
				}
				return Ok(match m._type {
					Some(MessageType::Error) => None,
					_ => m.value,
				});
			}
			Err("the counter hung up before answering".into())
		}

		async fn close(mut self) { self.ws.close(None).await.ok(); }
	}

	/// Every record the person can see, flat and newest first — the
	/// gallery's own view, walked to its end on one connection.
	///
	/// media's cursor is inclusive (a page begins *at* the row it was
	/// given), so the first row of every page after the first is the last
	/// row of the one before, and it's dropped here. A page that adds
	/// nothing new ends the walk: a door that pages forever must not
	/// become a mount that lists forever.
	pub async fn records(cfg: &Config, token: Option<&str>) -> Result<Vec<Record>, String> {
		tokio::time::timeout(PATIENCE, records_inner(cfg, token))
			.await
			.map_err(|_| "the counter took too long".to_string())?
	}

	async fn records_inner(
		cfg: &Config,
		token: Option<&str>,
	) -> Result<Vec<Record>, String> {
		let mut asking = Asking::open(cfg, token).await?;
		let mut out: Vec<Record> = Vec::new();
		let mut after: Option<String> = None;
		for _ in 0..MAX_PAGES {
			let body = page_query(after.as_deref(), PAGE);
			let Some(answer) = asking.ask("views/all/paged", Some(body)).await? else {
				asking.close().await;
				return Err("the counter wouldn't answer views/all/paged".into());
			};
			let page: Paged = serde_json::from_str(&answer).map_err(garbled)?;
			let fresh: Vec<Record> = page
				.data
				.into_iter()
				.skip_while(|r| Some(&r.id) == after.as_ref())
				.collect();
			let Some(last) = fresh.last().map(|r| r.id.clone()) else {
				break;
			};
			out.extend(fresh);
			after = Some(last);
		}
		asking.close().await;
		Ok(out)
	}

	/// One record by id. `Ok(None)` when the counter holds no such thing.
	pub async fn record(
		cfg: &Config,
		token: Option<&str>,
		id: &str,
	) -> Result<Option<Record>, String> {
		let answer = tokio::time::timeout(PATIENCE, async {
			let mut asking = Asking::open(cfg, token).await?;
			let answer = asking.ask(&format!("media/{id}"), None).await;
			asking.close().await;
			answer
		})
		.await
		.map_err(|_| "the counter took too long".to_string())??;
		match answer.as_deref() {
			None | Some("null") => Ok(None),
			Some(v) => serde_json::from_str(v).map(Some).map_err(garbled),
		}
	}

	/// A birth: the gallery's own upload door, with the file's name on it.
	pub async fn post(
		cfg: &Config,
		token: Option<&str>,
		name: &str,
		mime: &str,
		bytes: &[u8],
	) -> Result<Reply, String> {
		let mime = if mime.is_empty() {
			"application/octet-stream"
		} else {
			mime
		};
		let (status, text) = conn::post_raw_with(
			cfg,
			POST,
			token,
			mime,
			&[("content-disposition", disposition(name).as_str())],
			bytes,
		)
		.await?;
		classify(status, &text)
	}
}

#[cfg(feature = "conn")]
pub use wire::{post, record, records};

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_record_reads_the_counters_shape() {
		let r: Record = serde_json::from_str(
			r#"{"id":"babab_dabab","name":"lake.jpg","kept":false,
			    "meta":{"hash":"kolab_domur","b3":"aa","size":17,"type":"image/jpeg"},
			    "versions":{},"created":1700000000,
			    "taken":{"ts":1500000000,"confidence":"exif"}}"#,
		)
		.unwrap();
		assert_eq!(
			(r.id.as_str(), r.name.as_str()),
			("babab_dabab", "lake.jpg")
		);
		assert_eq!((r.meta.size, r.meta.mime.as_str()), (17, "image/jpeg"));
		assert_eq!(r.meta.b3.as_deref(), Some("aa"));
		// The date a person means wins over the day it was uploaded
		assert_eq!(r.mtime_ns(), 1_500_000_000_000_000_000);

		// A record from before the blob store, and one nobody dated
		let r: Record = serde_json::from_str(
			r#"{"id":"babab_dabab","meta":{"size":3,"type":""},"created":9}"#,
		)
		.unwrap();
		assert!(r.meta.b3.is_none() && r.name.is_empty() && r.taken.is_none());
		assert_eq!(r.mtime_ns(), 9_000_000_000);
	}

	#[test]
	fn a_page_asks_the_gallerys_own_query() {
		assert_eq!(page_query(None, 100), r#"{"limit":100}"#);
		assert_eq!(
			page_query(Some("babab_dabab"), 100),
			r#"{"cursor":{"after":"babab_dabab"},"limit":100}"#
		);
	}

	#[test]
	fn a_name_rides_the_header_escaped() {
		assert_eq!(
			disposition("lake.jpg"),
			"attachment; filename*=UTF-8''lake.jpg"
		);
		// Quotes, semicolons and newlines can never break the header
		assert_eq!(
			disposition("a\"; drop\r\n.png"),
			"attachment; filename*=UTF-8''a%22%3B%20drop%0D%0A.png"
		);
		assert_eq!(
			disposition("café.jpg"),
			"attachment; filename*=UTF-8''caf%C3%A9.jpg"
		);
	}

	#[test]
	fn a_birth_knows_a_refusal_from_a_come_back_later() {
		let took = classify(
			200,
			r#"{"id":"babab_dabab","name":"a.png","meta":{"size":2}}"#,
		);
		assert!(matches!(took, Ok(Reply::Took(r)) if r.id == "babab_dabab"));
		// The node's final no, verbatim
		assert_eq!(
			classify(413, "Body > 100 MB"),
			Ok(Reply::Refused("Body > 100 MB".into()))
		);
		assert_eq!(
			classify(403, "You've reached your limit of 500 MB."),
			Ok(Reply::Refused(
				"You've reached your limit of 500 MB.".into()
			))
		);
		// …and the three that mean come back later, like every 5xx
		for status in [401, 408, 429, 500, 503] {
			assert!(
				classify(status, "").is_err(),
				"{status} must keep the birth queued"
			);
		}
	}
}
