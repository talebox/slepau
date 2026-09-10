//! The counter's client (docs/dacru.md §The media room) — how a mount
//! lists the gallery's records and hands it new ones.
//!
//! media keeps no HTTP door for "what have I got": the listing is the
//! socket view the gallery itself renders, `views/all/paged`
//! (`slepau/kurji/src/socket.rs`), curated wing only, newest first, one
//! page at a time. So this client is request/reply over that socket, the
//! way [`crate::facets`] speaks to lanli — except that a room is many
//! pages, so the pages ride **one** connection: connect, ask until the
//! counter stops adding rows, hang up.
//!
//! - [`records`] — every record the person can see, flat.
//! - [`record`] — one by id (`media/<id>`), for a verb that was handed a
//!   path and needs the hash behind it.
//! - [`post`] — a birth: the same `POST /kurji/kurji` the gallery's
//!   uploads use, with the file's name on it, answering the record the
//!   node made.
//!
//! The bytes behind a record come from the blob door by `b3`
//! ([`crate::hosts::blob`]), like everything else the mount faults in.
//!
//! **Views** (`docs/kurji.md` seam 4, second half — the ratified contract
//! at the phase 7 brief's `CONTRACT-views.md`) ride the same protocol:
//! [`views`] asks the bare `views` resource — the asker's own views,
//! whole, small enough for one frame — and [`records_of`] pages a named
//! view's own members off `views/{id}/paged`, **the same cursor shape**
//! [`records`] already walks against `views/all/paged`. One optional
//! parameter, not a second protocol.

use serde::Deserialize;

/// Where kurji's stream is on a monolithic node, like [`crate::hosts`]'s
/// doors.
pub const STREAM: &str = "/kurji/stream";
/// The gallery's own upload door — a birth is not a special one.
pub const POST: &str = "/kurji/kurji";

/// Rows per page. media caps a page at 100 (`MAX_PAGE_LIMIT`), so asking
/// for more only makes the counter shorten it.
pub const PAGE: usize = 100;

/// How many pages one listing will walk before it calls the counter
/// hostile. 100k records is far past a household's counter, and a door
/// that pages forever must not become a mount that lists forever.
const MAX_PAGES: usize = 1_000;

/// What a record's bytes are — kurji's own `meta`.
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

/// When a photo was taken, off kurji's date ladder.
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

/// One page of the counter's view — or a view's own. `complete` and
/// `reason` only ever carry meaning on a view's page (`views/{id}/paged`,
/// `slepau/kurji/src/socket.rs::get_view_paged`); the root listing never
/// sets them, so they default true/absent — the honest shape for a
/// listing that never needed lanli in the first place.
#[derive(Debug, Default, Deserialize)]
struct Paged {
	#[serde(default)]
	data: Vec<Record>,
	#[serde(default = "complete_default")]
	complete: bool,
	#[serde(default)]
	reason: Option<String>,
}

fn complete_default() -> bool { true }

/// A view's own layout — presentation, not a place
/// (`docs/kurji.md`, "Layout is a spec, not a place"): the shape decides
/// whether the mount groups a view's members into subdirectories, and
/// `name` decides what a member's filename is derived from.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Shape {
	Flat,
	ByDate,
	ByPerson,
	ByKind,
	/// `group-by-<label>` — the label named, not the word "label".
	GroupBy(String),
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum NameScheme {
	/// The name the file already carries.
	Given,
	/// Derived from immutable facts: taken time, extension kept, `_2` on
	/// collision, never a caption — rsync-stable forever.
	Datetime,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Layout {
	pub shape: Shape,
	pub name: NameScheme,
}

/// One of the asker's views, as the mount needs it: enough to render
/// `kurji/<view>/` and nothing of the membership/fence a rendering never
/// asks about (media resolves those; the mount just walks the paged
/// answer).
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct ViewMeta {
	pub id: String,
	pub name: String,
	pub layout: Layout,
	/// So the mount can order views stably, the way `views_of` already
	/// does — oldest first, the starter set leading.
	#[serde(default)]
	pub created: u64,
	#[serde(default)]
	pub starter: bool,
}

/// What a view's own listing carries besides its rows: whether it's the
/// honest whole, or a meaning filter (label/person/event/text) lanli
/// couldn't resolve — `docs/kurji.md`'s rule that a view never renders a
/// plausible subset silently. The root listing is always complete.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
	pub records: Vec<Record>,
	pub complete: bool,
	pub reason: Option<String>,
}

/// Which resource one page rides — the root listing's own, or a named
/// view's. Pure, so the choice is pinned without a server.
fn page_resource(view: Option<&str>) -> String {
	match view {
		Some(id) => format!("views/{id}/paged"),
		None => "views/all/paged".into(),
	}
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
/// without a server. 2xx parses as the record; [`crate::batch::weather`]
/// is the outer `Err` (come back later); the rest is the node's final no.
/// The same carve-out `crate::canon::classify` makes, for the same
/// reason: a stale token is a login away, not a lost photo.
fn classify(status: u16, text: &str) -> Result<Reply, String> {
	if (200..300).contains(&status) {
		let record: Record = serde_json::from_str(text)
			.map_err(|_| "the node's answer didn't make sense".to_string())?;
		return Ok(Reply::Took(record));
	}
	if crate::batch::weather(status) {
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

	/// How long **one ask** may take — the dial, or one page. A mount must
	/// answer, never hang. The room's own patience is shorter still; this
	/// is the backstop.
	///
	/// Per ask, deliberately (P5). It used to be per *listing*, and a
	/// listing is many pages: a 50k-record counter is ~500 round trips, so
	/// on any library big enough to matter the walk could not finish inside
	/// one ten seconds and the room was handed "the counter took too long"
	/// — a definitive failure, which the freshness ladder answers `EIO`
	/// for. The bigger your library, the more certainly `kurji/` looked
	/// empty.
	///
	/// The two answers a room needs are still both here, and further apart
	/// than they were:
	///
	/// - **still coming** — the walk is going, page by page, and hasn't
	///   handed anything back. Nothing fails; the fetch is simply still in
	///   flight, and the room waits on it (`EAGAIN`) and finds it landed
	///   next time.
	/// - **gave up** — one ask sat here this long with nothing on it. That
	///   is a door that stopped talking, and it comes back as the `Err` the
	///   room turns into `EIO`.
	///
	/// So the walk's own ceiling is [`MAX_PAGES`] pages, each with this
	/// much patience of its own — not one budget the pages have to share.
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
	/// kurji's cursor is inclusive (a page begins *at* the row it was
	/// given), so the first row of every page after the first is the last
	/// row of the one before, and it's dropped here. A page that adds
	/// nothing new ends the walk: a door that pages forever must not
	/// become a mount that lists forever.
	pub async fn records(cfg: &Config, token: Option<&str>) -> Result<Vec<Record>, String> {
		records_of(cfg, token, None).await.map(|l| l.records)
	}

	/// The root listing (`view: None`), or one view's own members
	/// (`view: Some(id)`) — same page walk, same cursor shape, only the
	/// resource string differs (`docs/kurji.md` seam 4: "client::counter
	/// grows one optional view parameter rather than a second protocol").
	/// A view whose meaning half lanli couldn't resolve answers one empty
	/// page with `complete: false` and `reason` set — never a walk that
	/// quietly stops early.
	pub async fn records_of(
		cfg: &Config,
		token: Option<&str>,
		view: Option<&str>,
	) -> Result<Listing, String> {
		records_within(cfg, token, view, PATIENCE).await
	}

	/// [`records_of`] with the patience named, so the pins can walk a slow
	/// counter without sitting out production's seconds. It is **one page's**
	/// patience — see [`PATIENCE`].
	pub(super) async fn records_within(
		cfg: &Config,
		token: Option<&str>,
		view: Option<&str>,
		patience: Duration,
	) -> Result<Listing, String> {
		let resource = page_resource(view);
		let mut asking = within(patience, Asking::open(cfg, token)).await?;
		let mut out: Vec<Record> = Vec::new();
		let mut after: Option<String> = None;
		let mut complete = true;
		let mut reason = None;
		// Whether the counter itself ended the walk, or we walled it
		let mut ended = false;
		for _ in 0..MAX_PAGES {
			let body = page_query(after.as_deref(), PAGE);
			let asked = within(patience, asking.ask(&resource, Some(body))).await;
			let answer = match asked {
				Ok(Some(answer)) => answer,
				Ok(None) => {
					asking.close().await;
					return Err(format!("the counter wouldn't answer {resource}"));
				},
				// This page sat there past its patience, or the socket broke
				// under it: that is a door that stopped talking, and it is
				// the one thing here the room reads as "gave up"
				Err(why) => {
					asking.close().await;
					return Err(why);
				},
			};
			let page: Paged = serde_json::from_str(&answer).map_err(garbled)?;
			complete = page.complete;
			reason = page.reason;
			let fresh: Vec<Record> = page
				.data
				.into_iter()
				.skip_while(|r| Some(&r.id) == after.as_ref())
				.collect();
			let Some(last) = fresh.last().map(|r| r.id.clone()) else {
				ended = true;
				break;
			};
			out.extend(fresh);
			after = Some(last);
		}
		asking.close().await;
		// A door that pages forever must not become a mount that lists
		// forever — and the listing it leaves may not look like the whole
		// library either, or a person is reading a plausible subset
		if !ended {
			log::warn!(
				"The counter is still paging after {MAX_PAGES} pages ({} records); \
				 stopping here.",
				out.len()
			);
			complete = false;
			reason = Some(format!(
				"there are more than {} of these; this listing stops here",
				out.len()
			));
		}
		Ok(Listing {
			records: out,
			complete,
			reason,
		})
	}

	/// One ask, with [`PATIENCE`] on it: the counter answers, or it has
	/// stopped talking. Never a wait a room can't come back from.
	async fn within<T>(
		patience: Duration,
		asking: impl Future<Output = Result<T, String>>,
	) -> Result<T, String> {
		tokio::time::timeout(patience, asking)
			.await
			.map_err(|_| "the counter took too long".to_string())?
	}

	/// The asker's own views, whole — small enough that a builder (or a
	/// mount) just asks once, no paging.
	pub async fn views(cfg: &Config, token: Option<&str>) -> Result<Vec<ViewMeta>, String> {
		let mut asking = within(PATIENCE, Asking::open(cfg, token)).await?;
		let answer = within(PATIENCE, asking.ask("views", None)).await;
		asking.close().await;
		match answer?.as_deref() {
			None | Some("null") => Ok(Vec::new()),
			Some(v) => serde_json::from_str(v).map_err(garbled),
		}
	}

	/// One record by id. `Ok(None)` when the counter holds no such thing.
	pub async fn record(
		cfg: &Config,
		token: Option<&str>,
		id: &str,
	) -> Result<Option<Record>, String> {
		let mut asking = within(PATIENCE, Asking::open(cfg, token)).await?;
		let answer = within(PATIENCE, asking.ask(&format!("media/{id}"), None)).await;
		asking.close().await;
		match answer?.as_deref() {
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
pub use wire::{post, record, records, records_of, views};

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
	fn a_view_page_rides_the_named_resource_the_root_its_own() {
		assert_eq!(page_resource(None), "views/all/paged");
		assert_eq!(
			page_resource(Some("babab_dabab")),
			"views/babab_dabab/paged"
		);
	}

	#[test]
	fn a_view_reads_the_wire_shape_media_sends() {
		let v: ViewMeta = serde_json::from_str(
			r#"{"id":"babab_dabab","name":"wedding","owner":"john",
			    "membership":{},"layout":{"shape":"by-date","name":"datetime"},
			    "fence":{},"created":7,"starter":false}"#,
		)
		.unwrap();
		assert_eq!(v.name, "wedding");
		assert_eq!(v.layout.shape, Shape::ByDate);
		assert_eq!(v.layout.name, NameScheme::Datetime);
		assert!(!v.starter);

		// The grouping shape carries its label
		let v: ViewMeta = serde_json::from_str(
			r#"{"id":"a","name":"trip","owner":"john","membership":{},
			    "layout":{"shape":{"group-by":"trip"},"name":"given"},
			    "created":1}"#,
		)
		.unwrap();
		assert_eq!(v.layout.shape, Shape::GroupBy("trip".into()));
		assert_eq!(v.layout.name, NameScheme::Given);
	}

	/// The root listing never carries an honesty half; a view's own page
	/// does, and an unresolved meaning filter says so rather than looking
	/// like an empty view.
	#[test]
	fn a_pages_honesty_half_defaults_true_and_a_view_can_say_no() {
		let root: Paged = serde_json::from_str(r#"{"query":{},"data":[]}"#).unwrap();
		assert!(root.complete && root.reason.is_none());

		let unresolved: Paged = serde_json::from_str(
			r#"{"query":{},"data":[],"complete":false,
			    "reason":"lanli isn't configured on this box"}"#,
		)
		.unwrap();
		assert!(!unresolved.complete);
		assert_eq!(
			unresolved.reason.as_deref(),
			Some("lanli isn't configured on this box")
		);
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

	/// The walk against a counter on a real port — the same socket a mount
	/// crosses, only slower and smaller.
	#[cfg(feature = "conn")]
	mod on_the_wire {
		use std::{
			sync::{
				Arc,
				atomic::{AtomicUsize, Ordering},
			},
			time::Duration,
		};

		use futures_util::{SinkExt, StreamExt};
		use tokio_tungstenite::{accept_async, tungstenite::Message};

		use crate::{
			conn::Config,
			counter::wire::records_within,
			proto::{self, MessageType, SocketMessage},
		};

		/// A counter holding `total` records, `rows` to a page, answering
		/// each ask after `per_page` on the clock — a household's library
		/// shrunk to something a test can walk. `goes_quiet` is the other
		/// door: it answers the first page and then never says anything
		/// again, which is what "gave up" has to still look like.
		///
		/// The cursor is kurji's: inclusive, so a page begins *at* the row
		/// it was given.
		async fn counter_door(
			total: usize,
			rows: usize,
			per_page: Duration,
			goes_quiet: bool,
		) -> (Config, Arc<AtomicUsize>) {
			let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
			let port = listener.local_addr().unwrap().port();
			let asked = Arc::new(AtomicUsize::new(0));
			let counted = asked.clone();
			tokio::spawn(async move {
				while let Ok((tcp, _)) = listener.accept().await {
					let ids: Vec<String> = (0..total).map(|i| format!("babab_{i:05}")).collect();
					let counted = counted.clone();
					tokio::spawn(async move {
						let Ok(mut ws) = accept_async(tcp).await else {
							return;
						};
						while let Some(Ok(frame)) = ws.next().await {
							let Message::Text(text) = frame else { continue };
							let Some(asked) = proto::from_text(&text) else {
								continue;
							};
							let nth = counted.fetch_add(1, Ordering::SeqCst);
							if goes_quiet && nth > 0 {
								std::future::pending::<()>().await;
							}
							tokio::time::sleep(per_page).await;
							let after = asked
								.value
								.as_deref()
								.and_then(|v| serde_json::from_str::<serde_json::Value>(v).ok())
								.and_then(|v| Some(v.get("cursor")?.get("after")?.as_str()?.to_owned()));
							let from = match after {
								Some(id) => ids.iter().position(|x| *x == id).unwrap_or(0),
								None => 0,
							};
							let page: Vec<serde_json::Value> = ids[from..(from + rows).min(ids.len())]
								.iter()
								.map(|id| {
									serde_json::json!({
										"id": id, "name": format!("{id}.jpg"), "created": 1,
										"meta": {"size": 1, "type": "image/jpeg"},
									})
								})
								.collect();
							let reply = SocketMessage {
								id: asked.id,
								_type: Some(MessageType::Ok),
								resource: asked.resource,
								value: Some(serde_json::json!({"query": {}, "data": page}).to_string()),
								..Default::default()
							};
							if ws
								.send(Message::Text(proto::to_text(&reply).into()))
								.await
								.is_err()
							{
								break;
							}
						}
					});
				}
			});
			let cfg = Config {
				node: format!("http://127.0.0.1:{port}"),
				stream: crate::counter::STREAM.into(),
				brotli: false,
				primary: false,
				pocket: None,
				connector: None,
			};
			(cfg, asked)
		}

		/// **P5, the one a person feels**: the patience is *per page*, not
		/// per walk.
		///
		/// A 50k-record counter is ~500 paged round trips, and one patience
		/// stretched over the whole walk meant the walk could never finish
		/// on a library big enough to matter: the room got a definitive "the
		/// counter took too long", which reads as *gave up* — so the bigger
		/// your library, the more certainly `kurji/` looked empty. Now every
		/// page gets the patience and the walk takes as long as its pages
		/// need. A walk still going is a fetch still in flight, which the
		/// room already tells apart from a failure: it waits (`EAGAIN`).
		#[tokio::test]
		async fn a_walk_may_take_longer_than_one_page_is_allowed_to() {
			// 40 records, 3 to a page: ~20 round trips, none of them slow,
			// and all of them together far past what one page may take
			let per_page = Duration::from_millis(30);
			let patience = Duration::from_millis(200);
			let (cfg, asked) = counter_door(40, 3, per_page, false).await;
			let at = std::time::Instant::now();
			let listing = records_within(&cfg, None, None, patience)
				.await
				.expect("a big counter is not a broken one");

			assert_eq!(
				listing.records.len(),
				40,
				"every record, not the first page"
			);
			assert!(listing.complete, "and the walk says it got all of them");
			assert!(
				asked.load(Ordering::SeqCst) > 10,
				"it really paged: {} asks",
				asked.load(Ordering::SeqCst)
			);
			assert!(
				at.elapsed() > patience,
				"…over longer than one page's patience, which is the point"
			);
		}

		/// …and "gave up" is still reachable: a page that never comes ends
		/// the walk with the node's own no, which is what the room turns
		/// into `EIO`. One patience, spent once — never one per remaining
		/// page.
		#[tokio::test]
		async fn a_page_that_never_comes_is_still_giving_up() {
			let patience = Duration::from_millis(150);
			let (cfg, _) = counter_door(40, 3, Duration::ZERO, true).await;
			let at = std::time::Instant::now();
			let why = records_within(&cfg, None, None, patience)
				.await
				.expect_err("a door that stops answering is a failure");
			assert!(why.contains("too long"), "{why}");
			assert!(
				at.elapsed() < patience * 4,
				"it gave up on the page, not on every page left: {:?}",
				at.elapsed()
			);
		}

		/// A door that pages forever must not become a mount that lists
		/// forever — and it must not quietly claim the truncated listing is
		/// the whole library either. The wall is honest, so the view says
		/// where it stops.
		#[tokio::test]
		async fn a_counter_that_pages_forever_stops_and_says_so() {
			// One row a page, never advancing: the cursor row is all there
			// is, so the walk only ever ends at the wall
			let (cfg, asked) =
				counter_door(super::MAX_PAGES * 4, 2, Duration::ZERO, false).await;
			let listing = records_within(&cfg, None, None, Duration::from_secs(5))
				.await
				.expect("it stopped on its own");
			assert_eq!(asked.load(Ordering::SeqCst), super::MAX_PAGES, "the wall");
			assert!(
				!listing.complete && listing.reason.is_some(),
				"a listing that stops early may never look whole: {listing:?}"
			);
		}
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
		// And it is the core's taxonomy, not a copy of it that can drift:
		// a birth waits for exactly what every other door waits for
		for status in [200, 400, 401, 403, 404, 408, 409, 413, 429, 500, 503] {
			if (200..300).contains(&status) {
				continue;
			}
			assert_eq!(
				classify(status, "").is_err(),
				crate::batch::weather(status),
				"{status} must mean the same thing here as everywhere else"
			);
		}
	}
}
