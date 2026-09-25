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
#[cfg(feature = "conn")]
const MAX_PAGES: usize = 1_000;

/// How many fresh walks one listing may spend when the cursor it was
/// resuming from leaves the order under it — the record deleted,
/// atticked, or re-resolved away between two pages. kurji answers that
/// page `complete: false` and empty (it has no cursor to resume from
/// either), and the walk that takes it for an end hands back a truncated
/// listing wearing a whole one's shape. One restart absorbs the ordinary
/// race; a counter that loses its cursor twice is a listing that will not
/// hold still, and this is then a fetch that failed rather than a short
/// answer that lied.
#[cfg(feature = "conn")]
const RESTARTS: usize = 1;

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
	/// The node's own word for what this is, one of [`KINDS`] — the
	/// `facts/mine` rows carry it (`slepau/kurji/src/db/facts_mine.rs`,
	/// `KindFacet::word_of`), a view's paged rows don't yet. Absent is
	/// "the door didn't say", not "unknown kind": [`Record::kind_word`] is
	/// what a renderer asks either way.
	#[serde(default)]
	pub kind: Option<String>,
	/// Where this record lives, one `hosts/<machine>/<folder>/…/<leaf>`
	/// slash path per place — several when the same bytes sit on several
	/// machines or in several folders.
	///
	/// **A view's paged rows only, and a `tree` layout only**
	/// (`slepau/kurji/src/socket.rs`'s `get_view_paged`, item 5): the door
	/// fills them off `DB::place_facts_of`, the very source the snapshot's
	/// `facts/places` door answers from, so the mount's tree and the web's
	/// cannot disagree about where a thing is — and a flat grid pays
	/// nothing for a question it doesn't ask. Sparse exactly like a places
	/// row: a record no tree names carries no key at all, which reads here
	/// as empty — a loose cell, never an empty lie. An older door's row
	/// simply has none, and the same tolerance holds.
	#[serde(default)]
	pub paths: Vec<String>,
}

/// The eight words a kind comes in (`docs/kurji.md`, item 4) — decided in
/// one place, `smuni::rules::kind_of_parts`, which this crate can't link
/// (no server deps, and it builds for Android). So: the node's own word
/// wins whenever the door sends one, and what's below is the mirror for
/// a door that doesn't — mime, then the name's extension, exactly the
/// two legs `kind_of_parts` has left once the probe is off the wire.
pub const KINDS: [&str; 8] = [
	"image", "video", "audio", "document", "text", "archive", "code", "other",
];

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

	/// What kind of thing this is, in the counter's own eight words — the
	/// record's if the door sent one it can read, derived otherwise. Never
	/// a ninth word: a kind this build doesn't know is derived like any
	/// other row, which lands it in `other` rather than minting a bucket
	/// nobody asked for (and, at a mount, a directory name off the wire).
	pub fn kind_word(&self) -> &str {
		match self.kind.as_deref() {
			Some(word) if KINDS.contains(&word) => word,
			_ => kind_from_mime(&self.meta.mime)
				.or_else(|| kind_from_name(&self.name))
				.unwrap_or("other"),
		}
	}
}

/// The mime leg of [`Record::kind_word`] — `smuni::rules`' own, verbatim:
/// the office/e-book family and the archive family first, since both live
/// under `application/`, then the type prefix.
fn kind_from_mime(mime: &str) -> Option<&'static str> {
	if mime.is_empty() {
		return None;
	}
	if mime == "application/pdf"
		|| mime.starts_with("application/msword")
		|| mime.starts_with("application/vnd.openxmlformats")
		|| mime.starts_with("application/vnd.oasis.opendocument")
		|| mime == "application/epub+zip"
	{
		return Some("document");
	}
	if matches!(
		mime,
		"application/zip"
			| "application/x-tar"
			| "application/gzip"
			| "application/x-bzip2"
			| "application/x-xz"
			| "application/x-7z-compressed"
			| "application/vnd.rar"
			| "application/x-rar-compressed"
			| "application/x-iso9660-image"
	) {
		return Some("archive");
	}
	match mime.split('/').next() {
		Some("image") => Some("image"),
		Some("video") => Some("video"),
		Some("audio") => Some("audio"),
		Some("text") => Some("text"),
		_ => None,
	}
}

/// The name leg — the honest third one, because a sniffer sees no mime at
/// all on plain text and code, and `code` has no mime family to sit in.
fn kind_from_name(name: &str) -> Option<&'static str> {
	let (stem, ext) = name.rsplit_once('.')?;
	if stem.is_empty() || ext.is_empty() || ext.len() > 9 {
		return None;
	}
	let ext = ext.to_lowercase();
	let table: &[(&'static str, &[&str])] = &[
		("image", &[
			"jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "avif", "tif", "tiff", "bmp",
			"svg", "cr2", "nef", "dng", "arw",
		]),
		("video", &[
			"mp4", "mkv", "mov", "avi", "webm", "m4v", "mts", "3gp", "wmv", "flv",
		]),
		("audio", &[
			"mp3", "flac", "wav", "ogg", "m4a", "opus", "aac", "wma", "aiff",
		]),
		("document", &[
			"pdf", "doc", "docx", "odt", "xls", "xlsx", "ods", "ppt", "pptx", "odp", "rtf",
			"epub",
		]),
		("text", &[
			"txt", "md", "markdown", "csv", "json", "toml", "yaml", "yml", "log", "ini",
		]),
		("archive", &[
			"zip", "tar", "gz", "tgz", "bz2", "xz", "7z", "rar", "iso", "dmg",
		]),
		("code", &[
			"rs", "py", "js", "ts", "jsx", "tsx", "c", "h", "cpp", "hpp", "java", "go", "rb",
			"php", "sh", "nu", "swift", "kt", "cs", "css", "html", "svelte",
		]),
	];
	table
		.iter()
		.find(|(_, exts)| exts.contains(&ext.as_str()))
		.map(|(kind, _)| *kind)
}

/// One page of the counter's view — or a view's own. `complete` and
/// `reason` are the honesty half, and they ride either page: a meaning
/// filter lanli couldn't resolve (`views/{id}/paged`,
/// `slepau/kurji/src/socket.rs::get_view_paged`), or a cursor that left
/// the order between two pages — the root listing carries them for that
/// one too, because the `[] complete: true` it used to answer reads as a
/// listing that ended. A page that needs neither omits both, and the
/// defaults are the honest shape for a listing nothing had to qualify.
///
/// The rows stay **unread** here on purpose: a page parsed whole is only
/// as readable as its worst row, and one row nobody can read must never
/// cost a person the other ninety-nine ([`read_page`]).
#[cfg(any(feature = "conn", test))]
#[derive(Debug, Default, Deserialize)]
struct Paged {
	#[serde(default)]
	data: Vec<serde_json::Value>,
	#[serde(default = "complete_default")]
	complete: bool,
	#[serde(default)]
	reason: Option<String>,
}

#[cfg(any(feature = "conn", test))]
fn complete_default() -> bool { true }

/// A view's own layout — presentation, not a place
/// (`docs/kurji.md`, "Layout is a spec, not a place"): the shape decides
/// whether the mount groups a view's members into subdirectories, and
/// `name` decides what a member's filename is derived from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shape {
	Flat,
	ByDate,
	ByPerson,
	ByKind,
	/// `group-by-<label>` — the label named, not the word "label".
	GroupBy(String),
	/// *Where these things live* (item 5) — a box per folder, boxes
	/// inside boxes, one box for the same folder name on several
	/// machines, loose cells for what's in no folder. The mount renders
	/// it as real directories (`dacru/src/kurji.rs`); the web draws it
	/// (`web/apps/kurji/tree.js`), off the same `paths` and the same
	/// rules. Same membership, same fence, both renderers.
	Tree,
	/// A shape this renderer can't draw — one a newer Talebox knows.
	/// **Degrades to [`Shape::Flat`]**, the server's own rule: a layout
	/// is a render, so a view never vanishes — and never takes the whole
	/// list with it — over one.
	Unknown,
}

/// The two wire shapes a layout comes in — a word, or the one tagged
/// object — plus everything else, which is what [`Shape::Unknown`] is
/// for. Serde's `#[serde(other)]` needs a tagged enum and this is
/// neither, so the fallback is spelled out — the same way kurji's own
/// `ShapeWire` spells it (`slepau/kurji/src/db/views.rs`), because the
/// two halves of one vocabulary must never disagree about a word.
#[derive(Deserialize)]
#[serde(untagged)]
enum ShapeWire {
	Word(String),
	Group {
		#[serde(rename = "group-by")]
		group_by: String,
	},
	Other(serde::de::IgnoredAny),
}

impl<'de> Deserialize<'de> for Shape {
	fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
		Ok(match ShapeWire::deserialize(d)? {
			ShapeWire::Word(w) => match w.as_str() {
				"flat" => Shape::Flat,
				"by-date" => Shape::ByDate,
				"by-person" => Shape::ByPerson,
				"by-kind" => Shape::ByKind,
				"tree" => Shape::Tree,
				_ => Shape::Unknown,
			},
			ShapeWire::Group { group_by } => Shape::GroupBy(group_by),
			ShapeWire::Other(_) => Shape::Unknown,
		})
	}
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
	/// The room's own home view — `library` (`slepau/kurji/src/db/
	/// views.rs`'s `View::root`). Every owner has exactly one; the mount
	/// renders it like any other view, and never blends it into
	/// `kurji/`'s own top level: the single-view collapse is an affordance
	/// for a lone view a person *made*, and the home view is the room's
	/// floor, not a choice (`docs/dacru.md`, the views tier).
	#[serde(default)]
	pub root: bool,
}

/// What a view's own listing carries besides its rows: whether it's the
/// honest whole, or a meaning filter (label/person/event/text) lanli
/// couldn't resolve — `docs/kurji.md`'s rule that a view never renders a
/// plausible subset silently. The root listing is always complete —
/// unless the counter sent a row nobody could read, which shortens any
/// listing and says so through these same two fields ([`read_page`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
	pub records: Vec<Record>,
	pub complete: bool,
	pub reason: Option<String>,
}

/// Which resource one page rides — the root listing's own, or a named
/// view's. Pure, so the choice is pinned without a server.
#[cfg(any(feature = "conn", test))]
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
#[cfg(any(feature = "conn", test))]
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

#[cfg(any(feature = "conn", test))]
fn garbled<E>(_: E) -> String { "the counter's answer didn't make sense".into() }

/// The views list, read **one row at a time** — pure, so the tolerance is
/// pinned without a server.
///
/// A list parsed whole is only as readable as its worst row, and this
/// list is the mount's whole `kurji/` views tier: one view carrying
/// something this build can't read used to mean no views at all, which
/// at a mount is `EIO` for every one of them. So a row that won't parse
/// is dropped with one line in the log and the rest of the list stands.
/// Only an answer that isn't a list at all is an error.
#[cfg(any(feature = "conn", test))]
fn read_views(answer: &str) -> Result<Vec<ViewMeta>, String> {
	let rows: Vec<serde_json::Value> = serde_json::from_str(answer).map_err(garbled)?;
	Ok(
		rows
			.into_iter()
			.filter_map(|row| match serde_json::from_value::<ViewMeta>(row) {
				Ok(view) => Some(view),
				Err(err) => {
					log::warn!("A view this build can't read, left out of the list: {err}");
					None
				},
			})
			.collect(),
	)
}

/// One page, read: the rows that made sense of it, where the next ask
/// resumes, and how many rows the counter sent that nobody could read.
#[cfg(any(feature = "conn", test))]
#[derive(Debug)]
struct PageRows {
	records: Vec<Record>,
	/// The door's own last row id — `None` ends the walk.
	after: Option<String>,
	dropped: usize,
	complete: bool,
	reason: Option<String>,
}

/// One page of a listing, read **one row at a time** — the tolerance
/// [`read_views`] gives the views list, one level down, and pure for the
/// same reason. A row nobody can read costs a person that row; it must
/// never cost them the view, which at a mount is `EIO` for every file in
/// it.
///
/// Three rules keep a dropped row from turning into a quiet lie:
///
/// - **The cursor comes off the door's page, not the readable part of
///   it.** `after` is the last row the counter sent that yields an id —
///   readable or not, from the row's own `id` or from the record read
///   out of it — so a drop never moves where the next page starts: no
///   row walked twice, none stepped over.
/// - **A short page is never handed back as a whole one.** Every drop is
///   counted and [`honest`] turns any count above zero into `complete:
///   false` with a reason that says so — the channel a view already has
///   for exactly this (`docs/kurji.md`: never a plausible subset,
///   silently). The count a caller sees is the rows it actually got, so
///   the count and the rows can't disagree.
/// - **An answer that isn't a page is still an error.** Only rows
///   degrade.
#[cfg(any(feature = "conn", test))]
fn read_page(answer: &str, after: Option<&str>) -> Result<PageRows, String> {
	let page: Paged = serde_json::from_str(answer).map_err(garbled)?;
	let id_of = |row: &serde_json::Value| -> Option<String> {
		row.get("id")?.as_str().map(str::to_string)
	};
	// kurji's cursor is inclusive: the first row of every page past the
	// first is the last row of the one before. Dropped by the door's own
	// id, so an unreadable row can never smuggle it back in.
	let rows: Vec<serde_json::Value> = page
		.data
		.into_iter()
		.skip_while(|row| after.is_some() && id_of(row).as_deref() == after)
		.collect();
	let mut next: Option<String> = None;
	let mut dropped = 0usize;
	let mut records = Vec::with_capacity(rows.len());
	for row in rows {
		// Where the next page resumes: this row's own `id`, or — serde
		// reads a struct out of a bare array too, so a readable row need
		// not have carried the key — the one the record read out of it.
		// Taken row by row, so "the last row of the page" means exactly
		// that, parsed or dropped.
		let id = id_of(&row);
		match serde_json::from_value::<Record>(row) {
			Ok(record) => {
				next = id.or_else(|| Some(record.id.clone()));
				records.push(record);
			},
			Err(err) => {
				dropped += 1;
				if id.is_some() {
					next = id;
				}
				log::warn!("A record this build can't read, left off the page: {err}");
			},
		}
	}
	// `next` is `None` only for an empty page — the walk's honest end —
	// or for one where no row yielded an id at all, and that one is
	// always already counted in `dropped`: a row with neither its own id
	// nor a record's is a row nothing parsed.
	Ok(PageRows {
		records,
		after: next,
		dropped,
		complete: page.complete,
		reason: page.reason,
	})
}

/// What a finished walk owes its caller: rows it couldn't read make the
/// listing **short**, and it says so through the two fields a view
/// already carries for being short.
///
/// The choice this makes, deliberately: a dropped row rides the honesty
/// channel, not the error one. `Err` here is `EIO` at a mount — a whole
/// view unreadable over one row, the very thing the row-by-row read
/// exists to stop — and a person can't act on an `EIO`. `complete:
/// false` with a reason is the same shape a meaning filter lanli
/// couldn't resolve already answers with, and the mount already puts it
/// on the view's `.status`.
#[cfg(any(feature = "conn", test))]
fn honest(
	records: Vec<Record>,
	complete: bool,
	reason: Option<String>,
	dropped: usize,
) -> Listing {
	if dropped == 0 {
		return Listing {
			records,
			complete,
			reason,
		};
	}
	let left_out = format!("{dropped} of them came back in a shape I couldn't read");
	Listing {
		records,
		complete: false,
		// Both facts, neither lost — the door's own reason first, since a
		// half nobody could even ask for is the bigger absence.
		reason: Some(match reason {
			Some(why) => format!("{why}; {left_out}"),
			None => left_out,
		}),
	}
}

/// The body of one page ask — pure, so the shape is pinned without a
/// server. `after` resumes past a page's last row.
#[cfg(any(feature = "conn", test))]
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
	/// quietly stops early. A row the counter sends that this build can't
	/// read is left off the page the same way ([`read_page`]) and comes
	/// back through those same two fields, never as a plausible whole.
	///
	/// **A short page mid-walk is not an end.** The cursor the last page
	/// ended on can leave the order between two pages — deleted, atticked,
	/// re-resolved away — and the counter answers that page `complete:
	/// false` and empty: it has nothing to resume from, and neither does
	/// this walk. Read as an end it is a truncated listing wearing a whole
	/// one's shape (the root listing's `complete` is read here too, not
	/// only a view's), so the question starts over from the top
	/// ([`RESTARTS`]) — what a person re-opening the folder would do. A
	/// counter that loses its cursor that many times is a fetch that
	/// failed, which the room shows, rather than a short answer that lies.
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
		let mut complete = true;
		let mut reason = None;
		let mut dropped = 0usize;
		// Fresh walks spent on lost cursors ([`RESTARTS`]).
		let mut restarts = 0usize;
		'walk: loop {
			// No cursor: a walk starts at the top of the question, and a
			// page answered with nothing to resume from is the end of one —
			// unless it says it is short, which only a lost cursor does.
			let mut after: Option<String> = None;
			for _ in 0..MAX_PAGES {
				let body = page_query(after.as_deref(), PAGE);
				let asked = within(patience, asking.ask(&resource, Some(body))).await;
				let answer = match asked {
					Ok(Some(answer)) => answer,
					Ok(None) => {
						asking.close().await;
						return Err(format!("the counter wouldn't answer {resource}"));
					},
					// This page sat there past its patience, or the socket
					// broke under it: that is a door that stopped talking,
					// and it is the one thing here the room reads as "gave
					// up"
					Err(why) => {
						asking.close().await;
						return Err(why);
					},
				};
				let page = read_page(&answer, after.as_deref())?;
				if !page.complete {
					// Short is short wherever it happened: a later whole
					// page may not unsay an earlier short one.
					complete = false;
					reason = page.reason.clone().or(reason);
				}
				dropped += page.dropped;
				out.extend(page.records);
				let Some(last) = page.after else {
					// An honest end, or a page that says it is short — and a
					// short page here, mid-walk, is the cursor the last page
					// ended on leaving the order. The rows in hand end at a
					// place the counter can no longer speak to, so they are
					// not a listing: start over.
					if !page.complete && after.is_some() {
						if restarts < RESTARTS {
							restarts += 1;
							out.clear();
							dropped = 0;
							complete = true;
							reason = None;
							continue 'walk;
						}
						asking.close().await;
						return Err(format!(
							"the counter's {resource} listing moved while I read it"
						));
					}
					break 'walk;
				};
				after = Some(last);
			}
			// The wall: a door that pages forever must not become a mount
			// that lists forever — and the listing it leaves may not look
			// like the whole library either, or a person is reading a
			// plausible subset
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
			break;
		}
		asking.close().await;
		Ok(honest(out, complete, reason, dropped))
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
	/// mount) just asks once, no paging. Read row by row
	/// (`read_views`): a view this build can't read is one view
	/// missing, never the list.
	pub async fn views(cfg: &Config, token: Option<&str>) -> Result<Vec<ViewMeta>, String> {
		let mut asking = within(PATIENCE, Asking::open(cfg, token)).await?;
		let answer = within(PATIENCE, asking.ask("views", None)).await;
		asking.close().await;
		match answer?.as_deref() {
			None | Some("null") => Ok(Vec::new()),
			Some(v) => read_views(v),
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
		assert!(
			!v.root,
			"a row written before the marker existed is no home view"
		);

		// The room's own home view — `library` — says so on the wire
		let v: ViewMeta = serde_json::from_str(
			r#"{"id":"babab_babab","name":"library","owner":"john",
			    "membership":{},"layout":{"shape":"flat","name":"given"},
			    "created":9,"starter":false,"root":true}"#,
		)
		.unwrap();
		assert_eq!(v.name, "library");
		assert!(v.root);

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

	/// A shape this build can't draw is a shape, not a broken view: the
	/// server's own tolerance, mirrored (`db/views.rs`'s `ShapeWire`).
	/// `tree` is a shape this build *does* draw now (the mount renders it
	/// as directories, `dacru/src/kurji.rs`) — so it reads as itself, and
	/// the catch-all keeps its work for the words nobody knows.
	#[test]
	fn a_shape_this_build_cant_draw_still_reads() {
		let shape = |s: &str| -> Shape {
			serde_json::from_str::<ViewMeta>(&format!(
				r#"{{"id":"babab_dabab","name":"n","layout":{{"shape":{s},"name":"given"}}}}"#
			))
			.expect("a layout never refuses to parse")
			.layout
			.shape
		};
		assert_eq!(shape(r#""tree""#), Shape::Tree);
		assert_eq!(shape(r#""unknown""#), Shape::Unknown);
		assert_eq!(shape(r#""by-hologram""#), Shape::Unknown);
		// Not a word at all, and the tagged object nobody knows
		assert_eq!(shape("7"), Shape::Unknown);
		assert_eq!(shape(r#"{"cluster-by":"face"}"#), Shape::Unknown);
		// …and the five it does draw keep reading as themselves
		assert_eq!(shape(r#""flat""#), Shape::Flat);
		assert_eq!(shape(r#""by-date""#), Shape::ByDate);
		assert_eq!(shape(r#""by-kind""#), Shape::ByKind);
		assert_eq!(shape(r#""by-person""#), Shape::ByPerson);
		assert_eq!(
			shape(r#"{"group-by":"trip"}"#),
			Shape::GroupBy("trip".into())
		);
	}

	/// Stage 1 of item 5's mount half: a view's paged row may carry the
	/// places `facts/places` names, and one that doesn't — an older door,
	/// a flat layout, a record no tree names — reads as no place at all.
	#[test]
	fn a_row_carries_its_places_when_the_door_sends_them() {
		let r: Record = serde_json::from_str(
			r#"{"id":"babab_dabab","name":"a.bin","meta":{"size":3},
			    "created":9,"paths":["hosts/desktop/Downloads/a.bin",
			    "hosts/laptop/Documents/copy.bin"]}"#,
		)
		.unwrap();
		assert_eq!(r.paths, [
			"hosts/desktop/Downloads/a.bin",
			"hosts/laptop/Documents/copy.bin"
		]);

		// An older door's row simply has none — and empty means no place,
		// never a failure to parse.
		let r: Record = serde_json::from_str(
			r#"{"id":"babab_dabab","meta":{"size":3,"type":""},"created":9}"#,
		)
		.unwrap();
		assert!(r.paths.is_empty());
		let r: Record = serde_json::from_str(
			r#"{"id":"babab_dabab","paths":[],"meta":{"size":3},"created":9}"#,
		)
		.unwrap();
		assert!(r.paths.is_empty(), "an empty list is the same answer");
	}

	/// One view nobody can read is one view missing — never the list, and
	/// so never `EIO` for the mount's whole `kurji/` tier.
	#[test]
	fn one_unreadable_view_doesnt_take_the_list_down() {
		let list = r#"[
			{"id":"babab_dabab","name":"wedding",
			 "layout":{"shape":"by-date","name":"datetime"},"created":1},
			{"id":"kolab_domur","name":"headless"},
			{"id":"lusab_babad","name":"odd",
			 "layout":{"shape":"flat","name":"emoji"},"created":2},
			{"id":"parob_tinug","name":"trip",
			 "layout":{"shape":"tree","name":"given"},"created":3}
		]"#;
		let views = read_views(list).expect("a list of views is a list");
		assert_eq!(
			views.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(),
			["wedding", "trip"],
			"the two readable ones stand; the layout-less and the \
			 unknown-name-scheme ones are dropped, not the list"
		);
		// The tree one reads whole too — a shape this build *does* draw,
		// as real directories at the mount
		assert_eq!(views[1].layout.shape, Shape::Tree);
		assert_eq!(views[1].layout.name, NameScheme::Given);
		// An answer that isn't a list at all is still an error
		assert!(read_views("{\"id\":\"babab_dabab\"}").is_err());
		assert!(read_views("not json").is_err());
		assert_eq!(read_views("[]").unwrap(), Vec::new());
	}

	/// One record nobody can read is one record missing — never the view,
	/// and so never `EIO` for every file in it. The rule [`read_views`]
	/// holds for the list, one level down; and the two ways a drop could
	/// have lied instead — a cursor that moves, a short page passed off
	/// as a whole one — are pinned here too.
	#[test]
	fn one_unreadable_record_doesnt_take_the_view_down() {
		let read = read_page(
			r#"{"query":{},"data":[
			     {"id":"babab_dabab","name":"lake.jpg","meta":{"size":17}},
			     {"name":"nameless.jpg","meta":{"size":3}},
			     {"id":7},
			     {"id":"kolab_domur","name":"cabin.png","meta":{"size":9}}
			   ]}"#,
			None,
		)
		.expect("a page is a page");
		assert_eq!(
			read
				.records
				.iter()
				.map(|r| r.id.as_str())
				.collect::<Vec<_>>(),
			["babab_dabab", "kolab_domur"],
			"the two readable rows stand; the id-less ones are dropped"
		);
		assert_eq!(read.dropped, 2);
		assert_eq!(read.after.as_deref(), Some("kolab_domur"));

		// The door's honesty half rides the page read whole: the root's
		// absent half defaults complete, a view's own "no" comes through
		// untouched
		assert!(read.complete && read.reason.is_none());
		let unresolved = read_page(
			r#"{"data":[],"complete":false,
			    "reason":"lanli isn't configured on this box"}"#,
			None,
		)
		.expect("a page is a page");
		assert!(!unresolved.complete);
		assert_eq!(
			unresolved.reason.as_deref(),
			Some("lanli isn't configured on this box")
		);

		// The cursor is the *door's* last row, even when that row is the
		// one nobody could read: a drop never moves where the next page
		// starts, so no row is walked twice and none is stepped over.
		let tail = read_page(
			r#"{"data":[{"id":"babab_dabab","name":"a.jpg"},
			            {"id":"kolab_domur","created":"soon"}]}"#,
			None,
		)
		.unwrap();
		assert_eq!(tail.records.len(), 1);
		assert_eq!(tail.dropped, 1);
		assert_eq!(tail.after.as_deref(), Some("kolab_domur"));

		// The inclusive cursor's own row is still dropped exactly once,
		// by the door's id, not by whether it parsed
		let resumed = read_page(
			r#"{"data":[{"id":"babab_dabab","name":"a.jpg"},
			            {"id":"kolab_domur","name":"b.jpg"}]}"#,
			Some("babab_dabab"),
		)
		.unwrap();
		assert_eq!(
			resumed
				.records
				.iter()
				.map(|r| r.id.as_str())
				.collect::<Vec<_>>(),
			["kolab_domur"]
		);

		// A page with nothing to resume from ends the walk — and is
		// already counted, so the listing can't call itself whole
		let blind = read_page(r#"{"data":[{"nope":1},{"nope":2}]}"#, None).unwrap();
		assert!(blind.after.is_none() && blind.records.is_empty());
		assert_eq!(blind.dropped, 2);

		// A readable row that carried no `id` key still moves the cursor
		// — serde reads a record out of a bare array, and a walk that
		// stopped there would stop early while calling itself whole
		let seq = read_page(r#"{"data":[["babab_dabab","a.jpg"]]}"#, None).unwrap();
		assert_eq!(seq.dropped, 0);
		assert_eq!(seq.records.len(), 1);
		assert_eq!(seq.after.as_deref(), Some("babab_dabab"));

		// An answer that isn't a page is still an error — only rows
		// degrade
		assert!(read_page("[1,2]", None).is_err());
		assert!(read_page("not json", None).is_err());

		// …and a short walk never hands itself back as a whole one
		let whole = honest(vec![], true, None, 0);
		assert!(whole.complete && whole.reason.is_none());
		let short = honest(vec![], true, None, 2);
		assert!(!short.complete);
		assert_eq!(
			short.reason.as_deref(),
			Some("2 of them came back in a shape I couldn't read")
		);
		// Both facts, neither lost
		let both = honest(vec![], false, Some("lanli is quiet".into()), 1);
		assert!(!both.complete);
		assert_eq!(
			both.reason.as_deref(),
			Some("lanli is quiet; 1 of them came back in a shape I couldn't read")
		);
	}

	/// A record's kind is the node's own word when the door sends one,
	/// and one of the same eight derived when it doesn't — the mount's
	/// `by-kind` buckets can never be a ninth word.
	#[test]
	fn a_records_kind_is_the_nodes_word_or_the_same_eight_derived() {
		let of = |json: &str| -> String {
			serde_json::from_str::<Record>(json)
				.unwrap()
				.kind_word()
				.into()
		};
		// The door's own word wins over anything derivable
		assert_eq!(
			of(r#"{"id":"a","name":"notes.txt","kind":"code","meta":{"type":"text/plain"}}"#),
			"code"
		);
		// A ninth word is derived like any other row, never rendered
		assert_eq!(
			of(r#"{"id":"a","name":"x.jpg","kind":"hologram","meta":{"type":""}}"#),
			"image"
		);
		// mime first…
		assert_eq!(of(r#"{"id":"a","meta":{"type":"image/jpeg"}}"#), "image");
		assert_eq!(of(r#"{"id":"a","meta":{"type":"video/mp4"}}"#), "video");
		assert_eq!(of(r#"{"id":"a","meta":{"type":"audio/flac"}}"#), "audio");
		assert_eq!(
			of(r#"{"id":"a","meta":{"type":"application/pdf"}}"#),
			"document"
		);
		assert_eq!(
			of(r#"{"id":"a","meta":{"type":"application/zip"}}"#),
			"archive"
		);
		assert_eq!(of(r#"{"id":"a","meta":{"type":"text/plain"}}"#), "text");
		// …then the name, which is the only leg `code` has
		assert_eq!(
			of(r#"{"id":"a","name":"main.rs","meta":{"type":""}}"#),
			"code"
		);
		assert_eq!(
			of(r#"{"id":"a","name":"trip.tar.gz","meta":{"type":""}}"#),
			"archive"
		);
		assert_eq!(
			of(r#"{"id":"a","name":"read.me","meta":{"type":""}}"#),
			"other"
		);
		assert_eq!(
			of(r#"{"id":"a","name":"nodots","meta":{"type":""}}"#),
			"other"
		);
		// Every word it can answer is one of the eight
		for word in [
			"image", "video", "audio", "document", "text", "archive", "code", "other",
		] {
			assert!(KINDS.contains(&word));
		}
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
			let cfg = Config::at(
				format!("http://127.0.0.1:{port}"),
				crate::counter::STREAM,
				false,
				false,
			)
			.unwrap();
			(cfg, asked)
		}

		/// A counter that **loses cursors**: the first `losses` asks that
		/// carry one find their cursor gone from the listing and answer
		/// kurji's honest short page (`complete: false`, empty, a reason);
		/// every other ask is served the rows that remain. Answers
		/// `(cfg, asks, fresh asks)`, so a test can tell a restart from a
		/// stop.
		async fn cursor_losing_door(
			losses: usize,
		) -> (Config, Arc<AtomicUsize>, Arc<AtomicUsize>) {
			let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
			let port = listener.local_addr().unwrap().port();
			let asked = Arc::new(AtomicUsize::new(0));
			let fresh = Arc::new(AtomicUsize::new(0));
			let counted = asked.clone();
			let fresh_counted = fresh.clone();
			tokio::spawn(async move {
				while let Ok((tcp, _)) = listener.accept().await {
					let counted = counted.clone();
					let fresh_counted = fresh_counted.clone();
					tokio::spawn(async move {
						let Ok(mut ws) = accept_async(tcp).await else {
							return;
						};
						// The listing, walking towards older entries.
						let mut ids: Vec<String> = (0..5).map(|i| format!("babab_{i:05}")).collect();
						let mut lost = 0usize;
						while let Some(Ok(frame)) = ws.next().await {
							let Message::Text(text) = frame else { continue };
							let Some(asked) = proto::from_text(&text) else {
								continue;
							};
							counted.fetch_add(1, Ordering::SeqCst);
							let after = asked
								.value
								.as_deref()
								.and_then(|v| serde_json::from_str::<serde_json::Value>(v).ok())
								.and_then(|v| Some(v.get("cursor")?.get("after")?.as_str()?.to_owned()));
							if after.is_none() {
								fresh_counted.fetch_add(1, Ordering::SeqCst);
							}
							let (data, short): (Vec<serde_json::Value>, bool) = match &after {
								Some(id) if lost < losses => {
									lost += 1;
									ids.retain(|x| x != id);
									(Vec::new(), true)
								},
								_ => {
									let at = after
										.as_deref()
										.and_then(|id| ids.iter().position(|x| x == id))
										.unwrap_or(0);
									let page = ids[at..(at + 2).min(ids.len())]
										.iter()
										.map(|id| {
											serde_json::json!({
												"id": id, "name": format!("{id}.jpg"),
												"created": 1,
												"meta": {"size": 1, "type": "image/jpeg"},
											})
										})
										.collect();
									(page, false)
								},
							};
							let value = if short {
								serde_json::json!({
									"query": {},
									"data": [],
									"complete": false,
									"reason": "The record the last page ended on isn't in the listing any more.",
								})
							} else {
								serde_json::json!({"query": {}, "data": data})
							};
							let reply = SocketMessage {
								id: asked.id,
								_type: Some(MessageType::Ok),
								resource: asked.resource,
								value: Some(value.to_string()),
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
			let cfg = Config::at(
				format!("http://127.0.0.1:{port}"),
				crate::counter::STREAM,
				false,
				false,
			)
			.unwrap();
			(cfg, asked, fresh)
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

		/// The cursor a walk resumes from can leave the order between two
		/// pages — deleted, atticked, re-resolved away — and kurji answers
		/// that page `complete: false` and empty. Read as an end it is a
		/// truncated listing wearing a whole one's shape, so the walk starts
		/// the question over: the fresh walk answers the listing as it now
		/// stands, and not one record the person can still see is lost from
		/// it.
		#[tokio::test]
		async fn a_cursor_that_left_the_order_is_re_walked_not_read_as_the_end() {
			let (cfg, asked, fresh) = cursor_losing_door(1).await;
			let listing = records_within(&cfg, None, None, Duration::from_secs(5))
				.await
				.expect("a moving counter is not a broken one");
			assert!(listing.complete, "the re-walk answers whole: {listing:?}");
			assert_eq!(
				listing.records.len(),
				4,
				"every record the listing still holds: {listing:?}"
			);
			assert_eq!(
				fresh.load(Ordering::SeqCst),
				2,
				"the walk really started over"
			);
			assert!(
				asked.load(Ordering::SeqCst) > 4,
				"the short page was asked, and the walk went on: {}",
				asked.load(Ordering::SeqCst)
			);
		}

		/// …and a counter that loses its cursor every time is a listing that
		/// will not hold still: one restart, then a failure the room shows —
		/// never the short listing served as a whole one.
		#[tokio::test]
		async fn a_counter_that_loses_every_cursor_is_a_failure_not_a_short_listing() {
			let (cfg, asked, fresh) = cursor_losing_door(usize::MAX).await;
			let why = records_within(&cfg, None, None, Duration::from_secs(5))
				.await
				.expect_err("a listing that will not hold still is a failure");
			assert!(why.contains("listing"), "{why}");
			assert_eq!(
				fresh.load(Ordering::SeqCst),
				2,
				"one fresh walk, not a loop"
			);
			assert_eq!(asked.load(Ordering::SeqCst), 4, "no endless re-asking");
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
