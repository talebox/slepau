//! The mount's read doors (docs/anchor.md, M2 — "the union, mounted"):
//! the tree walk and the blob fetch dacru's `hosts/` room reads through.
//! All GET, all logged-in like the ingest doors they mirror — the tree
//! walk additionally answers the librarian (`crate::librarian`, docs/
//! lanli.md ask #1; the blob door deliberately does not) — registered
//! bare and `/kurji`-prefixed like everything else:
//!
//! - `GET /tree/{id}` — one entry, statted. `{id}` is a quint, or `root`
//!   (the fixed top every walk starts from).
//! - `GET /tree/{id}/list?after=&limit=` — one page of a directory,
//!   sorted by name: names + kinds + sizes + mtimes + ids + hashes in one
//!   call, ≤[`MAX_PAGE`] rows per page — a 100k-file dir is ten calls,
//!   not 100k. `after` is the last name of the previous page. Dir rows
//!   carry their corridor folded ([`Row::tail`]): the lone-subfolder
//!   chain below, so a UI can skip the hallways without guessing. Every
//!   row lists for anyone logged in; the *hash* on it is scoped to
//!   whoever journaled the entry or holds a record for the bytes
//!   ([`Asker`]) — a path is no secret, an address is. `hosts/` is the
//!   one room scoped whole ([`visible`]): a machine root answers only
//!   its owning account (rule 3, `docs/anchor.md`).
//! - `GET /tree/{id}/lookup?name=x` — one child, by name.
//! - `GET /{id}/spots` — where a media record's bytes sit in the
//!   `hosts/` trees: machine, folders, name, entry id — the lightbox's
//!   "From anna-laptop › Documents/taxes/" line. Owner-scoped like the
//!   record's own door. See [`spots`].
//! - `GET /blob/{hash}?name=` — the bytes behind a full blake3, for a user
//!   who owns a record of them (kept or curated — the attic and the
//!   gallery both count; a claim doesn't). Single ranges honored, like the
//!   media door's. `name` is the mount's courtesy to a browser tab: the
//!   answer wears it as `Content-Disposition` and a `Content-Type` read
//!   from its extension ([`mime_of_name`] — pdfs and text open instead of
//!   downloading; the default stays octet-stream).
//! - `GET /blob/{hash}/thumb?max=` — a small look at the same bytes (docs/
//!   anchor.md, M2b): derived on first ask through the planner's
//!   on-demand lane, cached as a version, `204` for kinds that have
//!   none. A cold grid ask (a rung below the door's default) is queued
//!   and answered `202 + Retry-After` — a cell never holds a connection
//!   for its build. Same gate as the blob door. `max` is roughly how wide
//!   the look should be, for a grid that paints its thumbs tiny. See
//!   [`thumb`] and [`thumb_version`]. A page of *facts* — the room's
//!   field, whose cells are this door's clients — queues the smallest
//!   rung for the ids it is about to render before the grid asks
//!   ([`prewarm_thumbs`]), so the common look is warm rather than a cold
//!   derive per cell.
//!
//! Shaped for a FUSE client on purpose: a listing row carries everything
//! `readdir` *and* the `stat`s behind it need, so a file manager opening
//! a directory costs pages, not round trips per file.

use auth::UserClaims;
use axum::{
	Extension, Json,
	body::Body,
	extract::{Path, Query, State},
	http::{HeaderMap, HeaderValue, header},
	response::{IntoResponse, Response},
};
use axum_extra::{TypedHeader, headers};
use common::{
	client_ip::ClientIp,
	utils::{LockRecover, LockedAtomic},
	vreji::log_actor_id_bytes,
};
use hyper::StatusCode;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

use crate::{
	db::{
		DB, Media, MediaId, blobs as store,
		meta::BlobHash,
		plan,
		probe::SourceKind,
		task::Task,
		tree::{Entry, EntryId, EntryKind, Tree, Version},
		version::{VersionPath, VersionReference, VersionString},
		wait::{self, Wait, Waited},
	},
	ends::{building_response, logged_in},
};

/// Rows per `list` page, and its cap — one bite, like the ingest doors.
const MAX_PAGE: usize = 10_000;

/// The tree walk's gate: a person, or the librarian (`docs/lanli.md`,
/// ask #1) — lanli reads the same views a mount does, read-only, and
/// scopes its own answers per asker. The blob door stays owners-only:
/// the librarian never holds a byte.
///
/// Answers who is asking, for the rows' sake ([`Asker`]).
fn reader<'a>(
	user_claims: &'a UserClaims,
	headers: &HeaderMap,
) -> Result<Asker<'a>, (StatusCode, String)> {
	let librarian = crate::librarian::is_librarian(user_claims, headers);
	if !librarian {
		logged_in(user_claims, "browse your files")?;
	}
	Ok(Asker {
		user: &user_claims.user,
		librarian,
	})
}

/// Who is reading a listing — and so which rows get to carry their hash.
///
/// Paths are not the secret here; the hash is the capability (the
/// hardening plan's D1). A row in the tree at the mount's root lists for
/// anyone logged in, and its `blake3` rides only where it is already
/// known: the entry this person journaled, or bytes they hold a record
/// for — the same provenance scoping [`spots`] has always had. Under
/// `hosts/` even the path is scoped: a machine root is its owner's to
/// read, and [`visible`] is that gate (rule 3, `docs/anchor.md`).
///
/// The librarian is the exception, and not much of one: it reads the
/// whole tree by design (`docs/lanli.md`, ask #1 — the hashes are how it
/// tells a file's spots from its record) and it holds no bytes, because
/// the blob door below is owners-only and a service owns nothing
/// (`docs/kurji.md`, "The household stance").
struct Asker<'a> {
	user: &'a str,
	librarian: bool,
}
impl Asker<'_> {
	/// May this asker be told what these bytes are called?
	fn knows(&self, e: &Entry, media_id: Option<MediaId>, db: &DB) -> bool {
		self.librarian
			|| e.provenance == self.user
			|| media_id.is_some_and(|id| db.is_owner(id, self.user))
	}

	/// The same scoping for a *prior* state, whose bytes may have left every
	/// record since. Stricter than the current row's, and deliberately: the
	/// entry's provenance names who holds it *now*, and the state a write
	/// displaced was held by [`Version::by`] — so the address rides to
	/// whoever held it, whoever holds a record for those exact bytes, or
	/// the librarian. The entry's current writer is not told the bytes they
	/// never held.
	fn knows_bytes(&self, version: &Version, db: &DB) -> bool {
		self.librarian
			|| version.by == self.user
			|| db
				.id_by_hash(&version.blob)
				.is_some_and(|id| db.is_owner(id, self.user))
	}
}

/// 404, and nothing more: whether an entry exists is its owner's business.
pub(crate) fn nothing() -> (StatusCode, String) {
	(StatusCode::NOT_FOUND, "Nothing there.".into())
}

/// The one "couldn't read it" for a file already open — metadata, a
/// seek, a rewind: every read door's 500.
pub(crate) fn could_not_read(e: std::io::Error) -> (StatusCode, String) {
	(
		StatusCode::INTERNAL_SERVER_ERROR,
		format!("Couldn't read the file: {e}"),
	)
}

/// The blake3 a byte door read off its path: one parse, one sentence for
/// what isn't one.
fn hash_of(hash: &str) -> Result<BlobHash, (StatusCode, String)> {
	hash.parse().map_err(|_| {
		(
			StatusCode::BAD_REQUEST,
			"Send the file's blake3 — 64 hex characters.".into(),
		)
	})
}

/// Open a file for a read door and take its size in the same breath. A
/// file that isn't there is the caller's own refusal to say
/// (`open_error`): `nothing` for a cache artifact, the door's own name
/// for anything else.
pub(crate) async fn open_sized(
	path: &std::path::Path,
	open_error: impl FnOnce() -> (StatusCode, String),
) -> Result<(tokio::fs::File, u64), (StatusCode, String)> {
	let file = tokio::fs::File::open(path)
		.await
		.map_err(|_| open_error())?;
	let size = file.metadata().await.map_err(could_not_read)?.len();
	Ok((file, size))
}

/// `{id}`: a quint, or `root` — so a client can start walking without
/// knowing how the root spells itself.
fn entry_id(id: &str) -> Result<EntryId, (StatusCode, String)> {
	if id == "root" {
		return Ok(Tree::root());
	}
	id.parse().map_err(|_| {
		(
			StatusCode::BAD_REQUEST,
			format!("'{id}' isn't an entry id — a quint, or 'root'."),
		)
	})
}

/// The machine root an entry sits under, if it sits under one: walk the
/// slot chain up until the parent is the `hosts/` room — O(depth), one
/// point lookup per hop, never a scan. `None` for everything else,
/// including `hosts/` itself, which is nobody's machine.
pub(crate) fn machine_root_of(tree: &Tree, mut id: EntryId) -> Option<EntryId> {
	let hosts = tree.hosts()?;
	loop {
		let (parent, _) = tree.slot_of(id)?;
		if parent == hosts {
			return Some(id);
		}
		if parent == Tree::root() {
			return None;
		}
		id = parent;
	}
}

/// Whether this asker may read the entry **at all**. `hosts/` lists *your*
/// machines (rule 3, `docs/anchor.md`, "The machine is a key"): an entry
/// at or under another account's machine root is [`nothing`] to everyone
/// but the librarian, who reads the whole tree by design. The rest of the
/// tree — the user's own root, served by these same doors — stays as it
/// was: any logged-in asker reads it, hash scoping and all ([`Asker`]).
fn visible(tree: &Tree, asker: &Asker, id: EntryId) -> bool {
	if asker.librarian {
		return true;
	}
	match machine_root_of(tree, id) {
		Some(root) => tree.stat(root).is_some_and(|e| e.provenance == asker.user),
		None => true,
	}
}

/// One entry as a mount reads it: everything `readdir` + `stat` need.
/// `name` is the edge's, empty on a stat-by-id (names live on edges,
/// not entries).
#[derive(Serialize, Deserialize, Debug)]
pub struct Row {
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub name: String,
	pub id: EntryId,
	pub kind: EntryKind,
	pub size: u64,
	/// Nanoseconds since epoch, as the source machine reported it.
	pub mtime: u64,
	/// The bytes' address — **only for an asker who already knows it**
	/// ([`Asker::knows`]): they journaled this entry, or they own a record
	/// for the content. A row from somebody else's ingest still lists (a
	/// path is not a secret) with its hash left off.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub blake3: Option<BlobHash>,
	/// The media record holding these exact bytes, when one exists
	/// (`DB::id_by_hash`) — the bridge to `/kurji/{id}` and its doors.
	/// Not scoped: an id opens nothing on its own, every door behind it
	/// asks who is knocking.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub media_id: Option<MediaId>,
	/// The nice name a machine root wears (the hostname, never a path) —
	/// display metadata on the `hosts/` dir entry (docs/anchor.md, "The
	/// machine is a key"): the tree is keyed by the device id and this is
	/// the name beside it, which is what the mount shows. Empty — and so
	/// absent — on everything else.
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub label: String,
	/// The corridor under a folder, folded: an ingested tree is mostly
	/// hallway (`home/rubend/Documents/…`), and a folder holding exactly
	/// one subfolder and nothing else offers no choice — so a listing
	/// names the whole chain down to the first real room up front, and a
	/// client can draw one row that walks straight to its end. Only on
	/// `list` dir rows; empty everywhere else.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub tail: Vec<Hop>,
}
impl Row {
	fn of(name: &str, e: &Entry, db: &DB, asker: &Asker) -> Self {
		let media_id = e.blob.as_ref().and_then(|b3| db.id_by_hash(b3));
		Self {
			name: name.into(),
			id: e.id,
			kind: e.kind,
			size: e.size,
			mtime: e.mtime,
			blake3: asker.knows(e, media_id, db).then_some(e.blob).flatten(),
			media_id,
			label: e.label.clone(),
			tail: Vec::new(),
		}
	}
}

/// One hop of a folded corridor: the lone subfolder's name and id — the
/// id so a client can keep walking from the chain's end without
/// re-looking-up every hop it was already told about.
#[derive(Serialize, Deserialize, Debug)]
pub struct Hop {
	pub name: String,
	pub id: EntryId,
}

/// The longest corridor a row folds — past this a chain is pathological,
/// and the client just walks the remainder the ordinary way.
const MAX_TAIL: usize = 32;

/// The lone-subfolder chain under `id`, ended at the first room where a
/// choice exists (anything besides exactly one subfolder). Each hop is
/// two point lookups on in-memory maps — a page of dir rows stays cheap.
fn tail_of(tree: &Tree, mut id: EntryId) -> Vec<Hop> {
	let mut tail = Vec::new();
	while tail.len() < MAX_TAIL {
		let mut kids = tree.readdir(id);
		let Some((name, e)) = kids.next() else { break };
		if e.kind != EntryKind::Dir || kids.next().is_some() {
			break;
		}
		id = e.id;
		tail.push(Hop {
			name: name.into(),
			id,
		});
	}
	tail
}

/// One prior version of an entry's bytes, as the rewind door answers it —
/// newest first, `n` counted back from now.
#[derive(Serialize, Debug)]
pub struct VersionRow {
	/// Steps back from now: `0` is the newest — what a restore counts by.
	pub n: usize,
	/// When the write that displaced it landed, seconds since epoch.
	pub at: u64,
	/// Who held that state when it was displaced.
	pub by: String,
	pub size: u64,
	/// Nanoseconds since epoch, as the source machine reported it.
	pub mtime: u64,
	/// The bytes' address — scoped like [`Row::blake3`] ([`Asker`]): only to
	/// an asker who could already name it.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub blake3: Option<BlobHash>,
}

/// The rewind door's answer (docs/dacru.md §History): what
/// `dacru versions <path>` lists. `versions` is always an array —
/// "nothing's replaced it lately" is an empty one, never an absent field.
#[derive(Serialize, Debug)]
pub struct Versions {
	pub id: EntryId,
	pub versions: Vec<VersionRow>,
}

/// One point lookup: the entry behind an id.
pub async fn stat(
	Path(id): Path<String>,
	headers: HeaderMap,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Row>, (StatusCode, String)> {
	let asker = reader(&user_claims, &headers)?;
	let id = entry_id(&id)?;
	let db = db.rlock();
	let tree = db.tree();
	let entry = tree.stat(id).ok_or_else(nothing)?;
	if !visible(tree, &asker, id) {
		return Err(nothing());
	}
	Ok(Json(Row::of("", entry, &db, &asker)))
}

/// `GET /tree/{id}/versions` — the prior versions behind one entry's
/// bytes, newest first (docs/dacru.md §History): the pointers
/// `dacru versions` lists and `POST /tree/restore` picks from. Empty is
/// honest — nothing's replaced it lately. Scoped like every tree read:
/// `hosts/` answers only its machine's owner ([`visible`]), and each
/// row's address only to an asker who already knows it
/// ([`Asker::knows_bytes`]).
#[allow(
	clippy::unused_async,
	reason = "every door here is an axum handler, async by the framework's shape"
)]
pub async fn versions(
	Path(id): Path<String>,
	headers: HeaderMap,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Versions>, (StatusCode, String)> {
	let asker = reader(&user_claims, &headers)?;
	let id = entry_id(&id)?;
	let db = db.rlock();
	let tree = db.tree();
	let entry = tree.stat(id).ok_or_else(nothing)?;
	if !visible(tree, &asker, id) {
		return Err(nothing());
	}
	let versions = entry
		.history
		.iter()
		.enumerate()
		.map(|(n, version)| VersionRow {
			n,
			at: version.at,
			by: version.by.clone(),
			size: version.size,
			mtime: version.mtime,
			blake3: asker.knows_bytes(version, &db).then_some(version.blob),
		})
		.collect();
	Ok(Json(Versions { id, versions }))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ListQuery {
	/// The last name of the previous page — resume just past it.
	after: String,
	limit: Option<usize>,
}
#[derive(Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Page {
	pub entries: Vec<Row>,
	/// Another page follows — ask again with `after` = the last name here.
	pub more: bool,
}

/// One page of a directory, sorted by name.
pub async fn list(
	Path(id): Path<String>,
	Query(query): Query<ListQuery>,
	headers: HeaderMap,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Page>, (StatusCode, String)> {
	let asker = reader(&user_claims, &headers)?;
	let id = entry_id(&id)?;
	let limit = query.limit.unwrap_or(MAX_PAGE).clamp(1, MAX_PAGE);
	let db = db.rlock();
	let tree = db.tree();
	let dir = tree.stat(id).ok_or_else(nothing)?;
	if !visible(tree, &asker, id) {
		return Err(nothing());
	}
	if dir.kind != EntryKind::Dir {
		return Err((
			StatusCode::BAD_REQUEST,
			"That's a file, not a folder.".into(),
		));
	}
	// One extra row answers "is there more?" without a count query —
	// and the filter runs before the page is cut, so a hidden machine is
	// neither a row nor a phantom next page (`hosts/`'s own listing).
	let mut entries: Vec<Row> = tree
		.readdir_after(id, &query.after)
		.filter(|(_, e)| visible(tree, &asker, e.id))
		.take(limit + 1)
		.map(|(name, e)| Row::of(name, e, &db, &asker))
		.collect();
	let more = entries.len() > limit;
	entries.truncate(limit);
	// Dir rows carry their corridor folded (see `Row::tail`)
	for row in entries.iter_mut().filter(|r| r.kind == EntryKind::Dir) {
		row.tail = tail_of(tree, row.id);
	}
	Ok(Json(Page { entries, more }))
}

#[derive(Deserialize)]
pub struct LookupQuery {
	name: String,
}

/// One child of a directory, by name — the `lookup` syscall's shape.
pub async fn lookup(
	Path(id): Path<String>,
	Query(query): Query<LookupQuery>,
	headers: HeaderMap,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Row>, (StatusCode, String)> {
	let asker = reader(&user_claims, &headers)?;
	let id = entry_id(&id)?;
	let db = db.rlock();
	let tree = db.tree();
	let child = tree.lookup(id, &query.name).ok_or_else(nothing)?;
	let entry = tree.stat(child).ok_or_else(nothing)?;
	if !visible(tree, &asker, id) || !visible(tree, &asker, child) {
		return Err(nothing());
	}
	Ok(Json(Row::of(&query.name, entry, &db, &asker)))
}

/// The most spots one ask answers — plenty for a lightbox's provenance
/// line and its "where else" list.
const MAX_SPOTS: usize = 12;

/// One place a record's bytes sit in the ingested trees: the machine,
/// the folders under it (the `hosts/<host>` prefix and the filename
/// excluded), the file's name, and the tree entry behind it — a
/// deep-link key into the tree walk above.
#[derive(Serialize, Deserialize, Debug)]
pub struct Spot {
	pub host: String,
	pub dirs: Vec<String>,
	pub name: String,
	pub entry: EntryId,
}
#[derive(Serialize, Deserialize, Default, Debug)]
pub struct Spots {
	pub spots: Vec<Spot>,
}

/// Where a record's bytes came from (`GET /{id}/spots`): every `hosts/`
/// entry holding its exact blake3 that the asker journaled — what lets
/// a lightbox say "From anna-laptop › Documents/taxes/".
///
/// Owner-scoped, and 404 on a miss either way: whether an id exists is
/// its owner's business, like the tree walk's [`nothing`]. `.receipts`
/// subtrees are machine matter and never answer. Capped at
/// [`MAX_SPOTS`], smallest paths first — lanli's "smallest path wins"
/// instinct, so the cut is deterministic.
///
/// One point lookup on the blob index ([`Tree::entries_of`]) and a
/// parent-chain walk per name it answers — bounded by how many places
/// these exact bytes sit, not by how big the trees are. It used to walk
/// every `hosts/` tree whole on every ask, back when the tree kept no
/// `blob → entry` direction.
pub async fn spots(
	Path(id): Path<MediaId>,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<Spots>, (StatusCode, String)> {
	logged_in(&user_claims, "browse your files")?;
	let db = db.rlock();
	if !db.is_owner(id, &user_claims.user) {
		return Err(nothing());
	}
	let b3 = db.get(id).ok_or_else(nothing)?.rlock().meta.b3();
	let tree = db.tree();
	let mut spots = Vec::new();
	if let Some(b3) = b3 {
		for entry in tree.entries_of(&b3) {
			// Only what this person journaled: a housemate's copy of the
			// same bytes on their machine is their spot, not ours
			if tree.stat(entry).map(|e| e.provenance.as_str()) != Some(&user_claims.user) {
				continue;
			}
			// `hosts/<machine>/<dirs…>/<name>` — anything else is not a spot
			let Some(path) = tree.path_of(entry) else {
				continue;
			};
			let mut parts = path.split('/');
			if parts.next() != Some("hosts") {
				continue;
			}
			let Some(slot) = parts.next() else { continue };
			let mut dirs: Vec<String> = parts.map(str::to_string).collect();
			let Some(name) = dirs.pop() else { continue };
			// Receipts are the ingest's audit trail, not a place
			if dirs.iter().any(|d| d == ".receipts") {
				continue;
			}
			// The tree is keyed by the device id; a person names the
			// machine by its nice name (the slot when there is none).
			let host = machine_root_of(tree, entry)
				.and_then(|root| tree.machine_label(root))
				.unwrap_or_else(|| slot.to_string());
			spots.push(Spot {
				host,
				dirs,
				name,
				entry,
			});
		}
	}
	spots.sort_by(|a, b| {
		(a.dirs.len(), &a.host, &a.dirs, &a.name).cmp(&(
			b.dirs.len(),
			&b.host,
			&b.dirs,
			&b.name,
		))
	});
	spots.truncate(MAX_SPOTS);
	Ok(Json(Spots { spots }))
}

/// What a name's extension says the bytes are — the browser-tab courtesy.
///
/// A conservative allowlist: types a tab can render *safely* on this
/// origin. Script-capable types (html, svg, xml) stay octet-stream on
/// purpose — a blob is anyone's bytes, and this door must never let them
/// run here. Everything unknown stays octet-stream too.
pub(crate) fn mime_of_name(name: &str) -> &'static str {
	let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
	match ext.as_deref() {
		Some("pdf") => "application/pdf",
		Some("txt" | "md" | "log" | "csv" | "toml" | "ini" | "conf" | "rs" | "py" | "sh") => {
			"text/plain; charset=utf-8"
		},
		Some("json") => "application/json",
		Some("png") => "image/png",
		Some("jpg" | "jpeg") => "image/jpeg",
		Some("webp") => "image/webp",
		Some("gif") => "image/gif",
		Some("avif") => "image/avif",
		Some("bmp") => "image/bmp",
		Some("mp4" | "m4v") => "video/mp4",
		Some("webm") => "video/webm",
		Some("mov") => "video/quicktime",
		Some("mp3") => "audio/mpeg",
		Some("m4a") => "audio/mp4",
		Some("ogg" | "opus") => "audio/ogg",
		Some("flac") => "audio/flac",
		Some("wav") => "audio/wav",
		_ => "application/octet-stream",
	}
}

/// `inline; filename=…` for the given (sanitized) name — RFC 5987's
/// `filename*` form when the name isn't plain ASCII.
fn content_disposition(name: &str) -> HeaderValue {
	let name = crate::ends::sanitize_filename(name);
	if name.is_ascii()
		&& !name.contains(['"', '\\'])
		&& let Ok(v) = HeaderValue::from_str(&format!("inline; filename=\"{name}\""))
	{
		return v;
	}
	let mut enc = String::with_capacity(name.len() * 3);
	for b in name.bytes() {
		match b {
			b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
				enc.push(b as char)
			},
			_ => enc.push_str(&format!("%{b:02X}")),
		}
	}
	HeaderValue::from_str(&format!("inline; filename*=UTF-8''{enc}"))
		.expect("percent-encoded ASCII is always a valid header")
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct BlobQuery {
	/// What to call the bytes in a browser tab — sets `Content-Disposition`
	/// and infers the `Content-Type` from the extension.
	name: Option<String>,
}

/// Streams an opened blob: single ranges honored (FUSE reads are offsets,
/// and a mount that wants less than the file shouldn't get all of it),
/// multi/impossible ranges answer 416, whole-file ranges fall through to
/// the plain answer. `headers` arrives carrying the content-type (and
/// whatever else the door decided); `log` is told how many bytes moved.
/// Shared by the owner's blob door and the librarian's byte lease.
///
/// `checked` is the name an *original* was fetched under — its path and
/// its blake3 — and only a whole-file answer can be held to it: a range
/// moves a slice, and a hash of part of a file says nothing about the
/// file. The whole-file arm wraps the reader in [`store::Checking`], which
/// hashes the bytes already on their way out (no extra read) and answers
/// a mismatch exactly as a missing blob is answered ([`store::rot`]).
/// `None` for an artifact — a cache name hashes the request, not the
/// content — and for every door that doesn't serve an original.
pub(crate) async fn stream_blob(
	mut file: tokio::fs::File,
	file_size: u64,
	range: Option<headers::Range>,
	mut headers: HeaderMap,
	checked: Option<(BlobHash, std::path::PathBuf)>,
	log: impl Fn(u64),
) -> Result<Response, (StatusCode, String)> {
	headers.insert(
		header::CACHE_CONTROL,
		HeaderValue::from_static("private, max-age=31536000, immutable"),
	);
	headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
	headers.insert(header::CONTENT_LENGTH, HeaderValue::from(file_size));

	const BUF: usize = 64 * 1024;
	if let Some(range) = range {
		use std::ops::Bound::{Excluded, Included, Unbounded};
		let last_byte = file_size.saturating_sub(1);
		let bounds: Vec<(u64, u64)> = range
			.satisfiable_ranges(file_size)
			.map(|(a, b)| {
				(
					match a {
						Unbounded => 0,
						Included(v) => v,
						Excluded(v) => v.saturating_add(1),
					},
					match b {
						Unbounded => last_byte,
						Included(v) => v.min(last_byte),
						Excluded(v) => v.saturating_sub(1).min(last_byte),
					},
				)
			})
			.collect();
		// Whole-file ranges fall through to the plain answer; multi-range
		// and impossible ranges answer 416 the caller can recover from
		// (`satisfiable_ranges` only vets suffix ranges — see media_get)
		if !(bounds.is_empty() || (bounds[0].0 == 0 && bounds[0].1 == last_byte)) {
			if bounds.len() > 1 || bounds[0].0 > bounds[0].1 {
				return Ok(
					(StatusCode::RANGE_NOT_SATISFIABLE, [(
						header::CONTENT_RANGE,
						format!("bytes */{file_size}"),
					)])
						.into_response(),
				);
			}
			let (start, end) = bounds[0];
			let len = end - start + 1;
			file
				.seek(std::io::SeekFrom::Start(start))
				.await
				.map_err(could_not_read)?;
			headers.insert(
				header::CONTENT_RANGE,
				HeaderValue::from_str(&format!("bytes {start}-{end}/{file_size}"))
					.expect("Range header is always valid ASCII"),
			);
			headers.insert(header::CONTENT_LENGTH, HeaderValue::from(len));
			log(len);
			let body = Body::from_stream(ReaderStream::with_capacity(file.take(len), BUF));
			return Ok((StatusCode::PARTIAL_CONTENT, headers, body).into_response());
		}
	}

	log(file_size);
	// The whole copy, so it can be held to its name ([`store::Checking`]):
	// a body a client drains to the end is the one read that gets this for
	// free, and a body nobody drains verifies nothing (never wrongly).
	let body = match checked {
		Some((b3, blob)) => Body::from_stream(ReaderStream::with_capacity(
			store::Checking::new(file, b3, blob),
			BUF,
		)),
		None => Body::from_stream(ReaderStream::with_capacity(file, BUF)),
	};
	Ok((StatusCode::OK, headers, body).into_response())
}

/// The bytes behind a full blake3, for a user who owns them.
///
/// An address is not a credential: the caller must hold a record for the
/// content (kept or curated — dedup means several people can). 404 and not
/// 403 for everyone else, because whether bytes exist here is their
/// owner's business.
pub async fn blob(
	Path(hash): Path<String>,
	Query(query): Query<BlobQuery>,
	range: Option<TypedHeader<headers::Range>>,
	ip: ClientIp,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Response, (StatusCode, String)> {
	logged_in(&user_claims, "browse your files")?;
	let b3 = hash_of(&hash)?;

	// The dedup index is keyed on the full hash (M0b) — a hit is exact by
	// construction, no post-check needed.
	let owned = {
		let db = db.rlock();
		db.get_by_hash(&b3)
			.map(|m| m.rlock().id)
			.filter(|id| db.is_owner(*id, &user_claims.user))
	};
	let Some(media_id) = owned else {
		return Err(nothing());
	};

	let path = store::path(&b3);
	let (file, file_size) = open_sized(&path, nothing).await?;

	let mut headers = HeaderMap::new();
	// A blob is addressed by its content — the type is the caller's to
	// know. A caller who names the bytes gets a tab-friendly answer; the
	// address never changes meaning either way.
	match &query.name {
		Some(name) => {
			headers.insert(
				header::CONTENT_TYPE,
				HeaderValue::from_static(mime_of_name(name)),
			);
			headers.insert(header::CONTENT_DISPOSITION, content_disposition(name));
		},
		None => {
			headers.insert(
				header::CONTENT_TYPE,
				HeaderValue::from_static("application/octet-stream"),
			);
		},
	}

	let user = user_claims.user.clone();
	stream_blob(
		file,
		file_size,
		range.map(|TypedHeader(r)| r),
		headers,
		// An original, fetched by the name of its own bytes
		Some((b3, path)),
		|bytes| log_actor_id_bytes("media_blob", ip.0, &user, media_id.inner(), bytes),
	)
	.await
}

/// The attic's one thumbnail ask per source kind — the planner's second
/// customer (docs/anchor.md, M2b).
///
/// This closes the parked lift-as-crate vs minimal-resizer question, in
/// favor of the planner path: the converters (ffmpeg, the in-process
/// raster pass) are already here, the version map already has a cache,
/// a cap and an eviction story, and the conversion service already
/// bounds parallelism by a cpu budget — a standalone resizer (the
/// `image` crate alone) would re-grow all three, for stills only, and
/// still couldn't grab a video frame. Nothing lifts out either: the
/// attic lives in this crate, so the second customer is a caller, not
/// a crate boundary.
///
/// Unasked, image kinds share the gallery's own thumb key (`max=500_2`
/// is what the gallery asks every media for), so a later promotion finds
/// the artifact already built; video grabs the `ss=1` frame the curated
/// poster uses (frame 0 of real-world video is routinely black).
/// `None` is "this kind has no thumb" — audio and documents stay
/// glyphs in the attic for now — and the door answers [`no_thumb`].
///
/// `max` is how wide the look is wanted, and exists because that one key
/// serves surfaces three sizes apart: the browse flow's rows are 170–270
/// px tall and want every one of those pixels, while the attic's 40px
/// rows and the field's 34–46px cells were each decoding a 500² raster
/// — up to 60× the pixels they paint, all of them held decoded for as
/// long as the grid is on screen. Snapped *down* to the planner's own
/// ladder ([`plan::rung_at_most`]) and never above the default, so the
/// door builds rungs the rest of the system already shares (`125_2`,
/// `250_2`, `500_2`) and no ask of it costs more than it used to.
pub(crate) fn thumb_version(kind: SourceKind, max: Option<u32>) -> Option<VersionString> {
	let side = thumb_rung(max);
	match kind {
		SourceKind::Raster | SourceKind::Raw | SourceKind::Vector => {
			Some(format!("type=image/webp&max={side}_2").as_str().into())
		},
		SourceKind::Video => {
			Some(format!("type=image/webp&max={side}_2&ss=1").as_str().into())
		},
		_ => None,
	}
}

/// The biggest look the thumb door makes, and what it makes unasked — the
/// gallery's key, which is what this door always answered.
const THUMB_MAX: u32 = 500;

/// The bottom rung of the ladder, and the one a dense cell asks —
/// `web/apps/kurji/attic.js`'s `THUMB_SMALL`, mirrored: the field's 34–46px
/// cells (`Field.svelte`), the attic's own rows (`Attic.svelte`) and the
/// tree's minis ask `thumb?max=125`. Named here because the pre-warm names
/// it too — the facts door queues it for the ids a page is about to render
/// ([`prewarm_thumbs`]) and the policy carries it as a rung of its own
/// (`db::INITIAL_VERSIONS`), so the cell's ask is warm rather than a cold
/// derive the first time anything looks at the cell.
pub(crate) const THUMB_SMALL: u32 = 125;

/// The ladder rung an ask's `max` lands on, in pixels — snapped *down* to
/// the planner's own ladder ([`plan::rung_at_most`]) and never above the
/// door's default, so an ask can't be talked into minting a key nothing
/// else shares or into building something heavier than the door always
/// did.
fn thumb_rung(max: Option<u32>) -> usize {
	plan::rung_at_most(max.unwrap_or(THUMB_MAX).min(THUMB_MAX) as usize)
}

/// What kind of source these bytes are — the probe's verdict when the sweep
/// has been by, the mime otherwise. The door's own decision ([`thumb`]),
/// shared with the pre-warm so the two can't disagree about whether a thumb
/// exists at all.
fn kind_of(media: &Media) -> SourceKind {
	media
		.meta
		.probe
		.as_ref()
		.map(|p| p.kind)
		.unwrap_or_else(|| SourceKind::from_mime(&media.meta._type))
}

/// Queue the smallest rung for the ids a page is about to render — this
/// door's own pre-warm, and the one door that sends it is the facts door
/// ([`crate::views::facts_mine`]): the room's snapshot is the field's every
/// cell, and a cell the counter doesn't hold is a picture asked of this
/// door, by content hash, at [`THUMB_SMALL`] (`web/apps/kurji/Field.svelte`).
///
/// **On demand is not a tick.** The page answer is the demand signal, the ids
/// are the ones about to be on screen, and the key is the door's own
/// ([`thumb_version`] at [`THUMB_SMALL`]) — the very ask the cell is about to
/// make, so the two can't drift. Nothing is built here: a reference enters
/// the queue only where the planner says the artifact is missing, and at the
/// pre-warm's own priority (priority `0` — nobody is waiting; the cell's own
/// ask merges into that task and promotes it, [`DB::queue`]). A page whose
/// rungs are all built takes no write lock at all
/// ([`crate::socket::prewarm_page`]'s discipline, and its test).
///
/// A record with no thumb for its kind (audio, a document — [`thumb_version`]
/// answers `None`) and one whose bytes no hash names (the door's URL is
/// `/blob/{b3}/thumb`, and a cell hides itself without a `b3`) are skipped
/// rather than queued: neither would ever be asked for.
pub(crate) fn prewarm_thumbs(db: &LockedAtomic<DB>, ids: &[MediaId]) {
	let mut queue: Vec<VersionReference> = Vec::new();
	{
		let db = db.rlock();
		for id in ids {
			// Which rung applies is decided up front, with the record's own
			// read guard scoped to that decision.
			let wanted = db.get(*id).and_then(|media| {
				let m = media.rlock();
				m.meta
					.b3()
					.and_then(|_| thumb_version(kind_of(&m), Some(THUMB_SMALL)))
			});
			let Some(version) = wanted else { continue };
			// Not readily servable, so this is the reference to build — the
			// planner's own, never the asker's string, since a request
			// normalizes into the key the artifact lands under.
			if let VersionPath::Queue(_ref) = db.version_path((*id, version).into()) {
				queue.push(_ref);
			}
		}
	}
	if queue.is_empty() {
		return;
	}
	let mut db = db.wlock();
	for _ref in queue {
		db.queue_build(0, _ref);
	}
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ThumbQuery {
	/// About how wide the look should be, in pixels: `max=125` for a dense
	/// grid's cell, nothing for the browse flow's own look. See
	/// [`thumb_version`] — the value lands on a ladder rung, and bigger
	/// than the default is not a thing a thumbnail door offers.
	max: Option<u32>,
}

/// `204`: "this file has no thumbnail" — an answer, not an error, so the
/// UI falls back to its glyph without console noise. `no-cache` because
/// the answer can improve: a converter installed at the next boot, a
/// recorded failure healed.
fn no_thumb() -> Response {
	(StatusCode::NO_CONTENT, [(
		header::CACHE_CONTROL,
		"no-cache",
	)])
		.into_response()
}

/// A thumbnail for the bytes behind a full blake3 — same gate as the
/// blob door (owner-only, 404 for everyone else), derived on first ask
/// and cached as a version under the existing per-media cap: evictable,
/// regenerable, and — like everything on a `kept` record — invisible to
/// the quota.
///
/// On demand is not a tick: the door itself pre-warms nothing and the
/// record enters no background queue from an ask — the one build queued is
/// the one this request asked for, at a viewer's priority, through the
/// service's wake channel so a browsed dir warms what it shows now rather
/// than at the next poll. (The *door's* rung does get pre-warmed, but by the
/// page that is about to show the cells — [`prewarm_thumbs`], sent by the
/// facts door — never by this one.) Bursts stay polite by the service's own
/// discipline: the queue merges same asks and only what fits the cpu budget
/// runs at once. If the asker hangs up mid-build, the build still finishes
/// and caches — the next visitor gets it free.
///
/// The ask itself never holds: a grid cell is one of hundreds on the same
/// six connections, so *every* cold look — the door's own 500 default
/// included — is queued and answered `202 + Retry-After` ([`Wait::Cell`])
/// for the client to ask again. The grid's felt wait is the queue, and a
/// held connection cannot show it; a picture a person opened waits at
/// `media_get` instead ([`db::wait::media_wait`]).
///
/// Kinds without a thumb answer `204` ([`no_thumb`]); so does a failed
/// build — for a thumbnail, "couldn't" and "won't" both mean "show the
/// glyph". A record whose bytes aren't there (or aren't the asker's)
/// stays the blob door's bare `404`.
pub async fn thumb(
	Path(hash): Path<String>,
	Query(query): Query<ThumbQuery>,
	ip: ClientIp,
	State(db): State<LockedAtomic<DB>>,
	State(task_tx): State<tokio::sync::mpsc::Sender<Task>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Response, (StatusCode, String)> {
	logged_in(&user_claims, "browse your files")?;
	let b3 = hash_of(&hash)?;

	let owned = {
		let db = db.rlock();
		db.get_by_hash(&b3)
			.map(|m| m.rlock().id)
			.filter(|id| db.is_owner(*id, &user_claims.user))
	};
	let Some(media_id) = owned else {
		return Err(nothing());
	};

	// What the file is decides whether a thumb even exists: the probe when
	// the sweep has been by, the mime otherwise ([`kind_of`], the pre-warm's
	// rule too)
	let kind = {
		let db = db.rlock();
		let Some(media) = db.get(media_id) else {
			return Err(nothing());
		};
		kind_of(&media.rlock())
	};
	let Some(version) = thumb_version(kind, query.max) else {
		return Ok(no_thumb());
	};
	// **The door is a grid's own, at every rung.** A browse cell, a field
	// tile, an attic row, a mini: one ask each, hundreds of them sharing the
	// browser's six connections. So no ask here ever holds a connection for
	// its build — the one wait is `Wait::Cell` ([`wait`]): the build is
	// queued at a viewer's priority and the cold answer is
	// `202 + Retry-After`, which the client (and `docs/room.md` §6) expects.
	// The widest cell's look (the door's own `THUMB_MAX` default) queues like
	// the smallest; a picture a person opened waits at `media_get` instead.
	let wait = Wait::Cell;

	let _ref = VersionReference::from((media_id, version));
	// Bound first so the read guard drops before any await (media_get's rule)
	let resolved = db.rlock().version_path(_ref.clone());
	let path = match resolved {
		VersionPath::Ready(path) => path,
		VersionPath::Failed(_) => return Ok(no_thumb()),
		VersionPath::Queue(_ref) => {
			// The one wait, shared with media_get's versioned path (see
			// [`Wait`]): a grid cell's ask never holds its connection — the
			// door queues the build at a viewer's priority and answers
			// `202 + Retry-After`, and the client asks again.
			match wait::build_or_come_back(&db, &task_tx, _ref.clone(), wait).await {
				Ok(Waited::ComeBack(eta)) => return Ok(building_response(eta)),
				Ok(Waited::Built) => {},
				// Nothing to build it (shutting down), a delete mid-build, a
				// build that failed: for a thumbnail they all mean the glyph,
				// not an error.
				Err(_) => return Ok(no_thumb()),
			}
			match db.rlock().version_path(_ref) {
				VersionPath::Ready(path) => path,
				_ => return Ok(no_thumb()),
			}
		},
	};

	let (mut file, file_size) = open_sized(&path, nothing).await?;

	// Artifacts are bare hashes on disk, and a small-enough original can
	// stand for its own thumb — sniff the type like media_get does
	let mut buf = [0u8; 64];
	let sniffed = file
		.read(&mut buf)
		.await
		.ok()
		.and_then(|_| infer::get(&buf));
	file.rewind().await.map_err(could_not_read)?;
	let mut headers = HeaderMap::new();
	headers.insert(
		header::CONTENT_TYPE,
		sniffed
			.and_then(|t| HeaderValue::from_str(t.mime_type()).ok())
			.unwrap_or_else(|| HeaderValue::from_static("application/octet-stream")),
	);

	let user = user_claims.user.clone();
	// A small-enough original can stand for its own thumb, and then this is
	// an original read too ([`stream_blob`]'s `checked`): the record's b3
	// names these bytes, so the stream can hold them to it. An artifact's
	// name hashes the request instead.
	let checked = (path == store::path(&b3)).then(|| (b3, path.clone()));
	stream_blob(file, file_size, None, headers, checked, |bytes| {
		log_actor_id_bytes("media_thumb", ip.0, &user, media_id.inner(), bytes)
	})
	.await
}

#[cfg(test)]
mod tests {
	use std::{
		fs,
		net::{IpAddr, Ipv4Addr},
		sync::{Arc, RwLock},
	};

	use kurji::media_folder;

	use super::*;
	use crate::db::{
		Media,
		tree::{MachineSpec, Stat},
	};

	fn test_ip() -> ClientIp { ClientIp(IpAddr::V4(Ipv4Addr::LOCALHOST)) }

	fn user(name: &str) -> UserClaims {
		UserClaims {
			user: name.into(),
			..Default::default()
		}
	}

	fn new_db() -> LockedAtomic<DB> {
		crate::test_env::init();
		crate::test_env::own_home();
		Arc::new(RwLock::new(DB::default()))
	}

	/// The rewind door (docs/dacru.md §History): an entry's prior versions
	/// newest first, with the pin a restore takes — and the scoping every
	/// tree read has (a `hosts/` tree answers only its owner).
	#[tokio::test]
	async fn versions_list_the_prior_pointers_newest_first_and_scoped() {
		let db = new_db();
		let first = ingested(&db, "anna", b"the first telling");
		let second = ingested(&db, "anna", b"the second telling");
		let id = {
			let mut db = db.wlock();
			let tree = db.tree_mut();
			let dir = tree
				.ensure_path(Tree::root(), ["hosts", "laptop"], "anna")
				.unwrap();
			let (id, _) = tree
				.upsert(dir, "a.bin", file_stat(17, 1, Some(first)), "anna")
				.unwrap();
			tree
				.upsert(dir, "a.bin", file_stat(19, 2, Some(second)), "anna")
				.unwrap();
			id
		};
		let out = versions_of(&db, "anna", &id.to_quint()).await.unwrap();
		assert_eq!(out.versions.len(), 1, "one displaced state");
		let row = &out.versions[0];
		assert_eq!(row.n, 0, "newest first; 0 is what a restore counts");
		assert_eq!(row.blake3, Some(first), "the prior pointer");
		assert_eq!(row.size, 17);
		assert_eq!(row.by, "anna");
		assert!(row.at > 0, "when it was displaced");

		// A machine tree is its owner's: a housemate gets 404, not a list
		assert!(
			versions_of(&db, "bob", &id.to_quint()).await.is_err(),
			"hosts/ lists *your* machines"
		);
		// …and an entry nobody has replaced answers empty, honestly
		let fresh = ingested(&db, "anna", b"never replaced");
		let fresh_id = {
			let mut db = db.wlock();
			let tree = db.tree_mut();
			let hosts = tree.lookup(Tree::root(), "hosts").unwrap();
			let laptop = tree.lookup(hosts, "laptop").unwrap();
			tree
				.upsert(laptop, "b.bin", file_stat(3, 1, Some(fresh)), "anna")
				.unwrap()
				.0
		};
		let out = versions_of(&db, "anna", &fresh_id.to_quint())
			.await
			.unwrap();
		assert!(out.versions.is_empty(), "nothing's replaced it lately");
	}

	/// The address on a row rides only to an asker who could already name
	/// it — the same rule the listings have ([`Asker`]): in `tree/`, where
	/// everyone sees the file, a stranger still sees *that* a version
	/// exists.
	#[tokio::test]
	async fn a_version_row_names_its_bytes_only_to_someone_who_knows_them() {
		let db = new_db();
		let first = ingested(&db, "anna", b"hers, and hers to name");
		let second = ingested(&db, "bob", b"his own telling");
		let id = {
			let mut db = db.wlock();
			let tree = db.tree_mut();
			let dir = tree.ensure_path(Tree::root(), ["tree"], "anna").unwrap();
			let (id, _) = tree
				.upsert(dir, "shared.txt", file_stat(21, 1, Some(first)), "anna")
				.unwrap();
			// The second write is bob's, over the same slot
			tree
				.upsert(dir, "shared.txt", file_stat(15, 2, Some(second)), "bob")
				.unwrap();
			id
		};
		let hers = versions_of(&db, "anna", &id.to_quint()).await.unwrap();
		assert_eq!(
			hers.versions[0].blake3,
			Some(first),
			"her bytes, hers to name"
		);
		let his = versions_of(&db, "bob", &id.to_quint()).await.unwrap();
		assert_eq!(
			his.versions[0].blake3, None,
			"bob never held those bytes — the row lists, the address is left off"
		);
		assert_eq!(his.versions[0].size, 21, "the rest of the row still reads");
	}

	/// An id nothing is filed under is nothing here either.
	#[tokio::test]
	async fn versions_of_nothing_are_nothing() {
		let db = new_db();
		assert!(versions_of(&db, "anna", "babab_dabab").await.is_err());
	}

	async fn versions_of(
		db: &LockedAtomic<DB>,
		as_user: &str,
		id: &str,
	) -> Result<Versions, StatusCode> {
		versions(
			Path(id.to_string()),
			HeaderMap::new(),
			State(db.clone()),
			Extension(user(as_user)),
		)
		.await
		.map(|Json(v)| v)
		.map_err(|(s, _)| s)
	}

	/// A listing row names the media record behind its bytes (`media_id`,
	/// via `by_hash`), and stays quiet where none exists.
	#[tokio::test]
	async fn listings_name_the_record_behind_the_bytes() {
		let db = new_db();
		let held = ingested(&db, "keeper", b"bytes with a record");
		let media_id = db.rlock().get_by_hash(&held).unwrap().rlock().id;
		// An entry whose bytes this box never landed
		let unheld = BlobHash::from(blake3::hash(b"bytes nobody holds"));
		{
			let mut db = db.wlock();
			let tree = db.tree_mut();
			let dir = tree
				.ensure_path(Tree::root(), ["hosts", "laptop"], "keeper")
				.unwrap();
			tree
				.upsert(dir, "a.bin", file_stat(19, 1, Some(held)), "keeper")
				.unwrap();
			tree
				.upsert(dir, "b.bin", file_stat(2, 1, Some(unheld)), "keeper")
				.unwrap();
		}
		let laptop = {
			let db = db.rlock();
			let tree = db.tree();
			let hosts = tree.lookup(Tree::root(), "hosts").unwrap();
			tree.lookup(hosts, "laptop").unwrap()
		};
		let page = list_of(&db, "keeper", &laptop.to_quint(), "", None)
			.await
			.unwrap();
		let row = |name: &str| page.entries.iter().find(|r| r.name == name).unwrap();
		assert_eq!(
			row("a.bin").media_id,
			Some(media_id),
			"the bridge to /kurji/{{id}}"
		);
		assert_eq!(row("b.bin").media_id, None, "no record, no id");
		// The point lookups speak it too
		let looked = lookup_of(&db, "keeper", &laptop.to_quint(), "a.bin")
			.await
			.unwrap();
		assert_eq!(looked.media_id, Some(media_id));
	}

	/// A machine root presents its nice name: the row is the tree entry
	/// (keyed by the device id, `name`) with the label beside it — where
	/// the mount reads the name a person sees (`client::hosts::Row`).
	#[tokio::test]
	async fn a_machine_root_hands_out_its_label() {
		let db = new_db();
		let laptop = {
			let mut db = db.wlock();
			db.tree_mut()
				.note_machine(
					None,
					MachineSpec::new("babab_dabab", "aabb", "laptop", "keeper", 7),
					None,
				)
				.unwrap()
		};
		let hosts = {
			let db = db.rlock();
			db.tree().hosts().unwrap()
		};
		let page = list_of(&db, "keeper", &hosts.to_quint(), "", None)
			.await
			.unwrap();
		let row = page.entries.iter().find(|r| r.id == laptop).unwrap();
		assert_eq!(row.name, "babab_dabab", "the slot carries the id");
		let json = serde_json::to_value(row).unwrap();
		assert_eq!(json["label"].as_str(), Some("laptop"), "{json}");

		// A plain entry has no label at all.
		{
			let mut db = db.wlock();
			db.tree_mut().ensure_dir(laptop, "docs", "keeper").unwrap();
		}
		let page = list_of(&db, "keeper", &laptop.to_quint(), "", None)
			.await
			.unwrap();
		let json = serde_json::to_value(&page.entries[0]).unwrap();
		assert!(json.get("label").is_none(), "{json}");
	}

	/// D1 at the read doors: a row is a path, and a path is no secret —
	/// but the hash on it is the *address of the bytes*, and that is what
	/// the blob door and the landing doors answer to. So it rides only to
	/// someone who could already name it: whoever journaled the entry, or
	/// whoever holds a record for the content. Everybody else still sees
	/// the file is there — in the user's own tree at the mount's root,
	/// which every logged-in asker may walk. `hosts/` is the exception
	/// the ruling names (rule 3, `docs/anchor.md`): it lists *your*
	/// machines, so a housemate never reaches another's at all.
	#[tokio::test]
	async fn a_row_lists_for_anyone_and_names_its_bytes_for_their_owner() {
		let db = new_db();
		let held = ingested(&db, "anna", b"anna's bytes, in her own tree");
		let media_id = db.rlock().get_by_hash(&held).unwrap().rlock().id;
		// An entry of hers whose bytes this box never landed
		let unheld = BlobHash::from(blake3::hash(b"bytes nobody here holds"));
		let (notes, a_id);
		{
			let mut db = db.wlock();
			let tree = db.tree_mut();
			// The root tree — the user's own namespace, not a door
			notes = tree.ensure_path(Tree::root(), ["notes"], "anna").unwrap();
			a_id = tree
				.upsert(notes, "a.bin", file_stat(29, 1, Some(held)), "anna")
				.unwrap()
				.0;
			tree
				.upsert(notes, "b.bin", file_stat(23, 1, Some(unheld)), "anna")
				.unwrap();
		}
		let dir = notes.to_quint();
		let named = |page: &Page, name: &str| {
			page
				.entries
				.iter()
				.find(|r| r.name == name)
				.map(|r| r.blake3)
				.expect("the row lists")
		};

		// The housemate sees the files, and is told nothing about the bytes
		let page = list_of(&db, "bob", &dir, "", None).await.unwrap();
		assert_eq!(page.entries.len(), 2, "the rows list for anyone logged in");
		assert_eq!(named(&page, "a.bin"), None);
		assert_eq!(named(&page, "b.bin"), None);
		assert_eq!(
			page.entries[0].media_id,
			Some(media_id),
			"the record's id is not the secret — its doors ask who's knocking"
		);
		// The point doors say the same thing
		assert_eq!(
			lookup_of(&db, "bob", &dir, "a.bin").await.unwrap().blake3,
			None
		);
		assert_eq!(
			stat_of(&db, "bob", &a_id.to_quint()).await.unwrap().blake3,
			None
		);

		// The hash is not the only line `hosts/` draws: anna's machine
		// root is asker-scoped, so bob doesn't even get a page (rule 3)
		let laptop = {
			let mut db = db.wlock();
			db.tree_mut()
				.note_machine(
					None,
					MachineSpec::new("babab_dabab", "aabb", "laptop", "anna", 7),
					None,
				)
				.unwrap()
		};
		assert_eq!(
			list_of(&db, "bob", &laptop.to_quint(), "", None)
				.await
				.err(),
			Some(StatusCode::NOT_FOUND),
			"`hosts/` lists *your* machines — a housemate gets nothing"
		);

		// Anna journaled them, so they are hers to name — held or not
		let page = list_of(&db, "anna", &dir, "", None).await.unwrap();
		assert_eq!(named(&page, "a.bin"), Some(held));
		assert_eq!(named(&page, "b.bin"), Some(unheld));
		assert_eq!(
			stat_of(&db, "anna", &a_id.to_quint()).await.unwrap().blake3,
			Some(held)
		);

		// Bob sends the same file and joins its record: now he can name
		// those bytes — and still not the ones he has no record for
		db.wlock().add_owner(media_id, "bob".into());
		let page = list_of(&db, "bob", &dir, "", None).await.unwrap();
		assert_eq!(named(&page, "a.bin"), Some(held), "he holds a record now");
		assert_eq!(named(&page, "b.bin"), None);

		// The librarian reads the whole tree by design and holds no bytes
		let page = list_as(&db, librarian(), &dir).await.unwrap();
		assert_eq!(named(&page, "a.bin"), Some(held));
		assert_eq!(named(&page, "b.bin"), Some(unheld));
		assert!(
			list_as(&db, librarian(), &laptop.to_quint()).await.is_ok(),
			"a machine is in the librarian's tree too, asker-scoping and all"
		);
	}

	/// Rule 3 (`docs/anchor.md`, "The machine is a key"): `hosts/` lists
	/// *your* machines — another account cannot see your trees. So a
	/// machine root and everything under it answer `nothing` to a
	/// housemate at every read door, exactly as if it weren't there —
	/// 404, never a row, and never a 400 that would admit the file exists.
	#[tokio::test]
	async fn another_accounts_machine_is_nothing_at_all() {
		let db = new_db();
		let (laptop, docs, file);
		{
			let mut db = db.wlock();
			let tree = db.tree_mut();
			laptop = tree
				.note_machine(
					None,
					MachineSpec::new("babab_dabab", "aabb", "laptop", "anna", 7),
					None,
				)
				.unwrap();
			docs = tree.ensure_dir(laptop, "docs", "anna").unwrap();
			file = tree
				.upsert(docs, "a.bin", file_stat(3, 1, None), "anna")
				.unwrap()
				.0;
		}
		let hosts = {
			let db = db.rlock();
			db.tree().hosts().unwrap()
		};
		// Every entry from the machine root down is nothing to bob —
		// stat, list and lookup alike (list of a file answers 404, not
		// the 400 it would answer the owner: existence is the owner's).
		for (what, id) in [
			("the machine root", laptop),
			("a folder under it", docs),
			("a file under it", file),
		] {
			let quint = id.to_quint();
			assert_eq!(
				stat_of(&db, "bob", &quint).await.err(),
				Some(StatusCode::NOT_FOUND),
				"stat of {what}"
			);
			assert_eq!(
				list_of(&db, "bob", &quint, "", None).await.err(),
				Some(StatusCode::NOT_FOUND),
				"list of {what}"
			);
		}
		// Lookup reaches in by name too, and is just as quiet — at the
		// machine root and at `hosts/` itself.
		assert_eq!(
			lookup_of(&db, "bob", &laptop.to_quint(), "docs")
				.await
				.err(),
			Some(StatusCode::NOT_FOUND)
		);
		assert_eq!(
			lookup_of(&db, "bob", &hosts.to_quint(), "babab_dabab")
				.await
				.err(),
			Some(StatusCode::NOT_FOUND),
			"a stranger's machine root is nothing, even from `hosts/`"
		);
		// Anna's own machine is hers, whole — and the librarian's.
		assert!(stat_of(&db, "anna", &laptop.to_quint()).await.is_ok());
		assert!(
			list_of(&db, "anna", &laptop.to_quint(), "", None)
				.await
				.is_ok()
		);
		assert!(
			list_of(&db, "anna", &docs.to_quint(), "", None)
				.await
				.is_ok()
		);
		assert!(stat_of(&db, "anna", &file.to_quint()).await.is_ok());
		assert!(
			list_as(&db, librarian(), &laptop.to_quint()).await.is_ok(),
			"lanli reads the whole tree by design"
		);
	}

	/// The `hosts/` room itself is any logged-in asker's — it names no
	/// machine — but its listing carries only *your* machines (rule 3): a
	/// housemate's tree is omitted from the page, never a 404 for the
	/// whole room. The librarian, reading the whole tree by design, still
	/// sees every one.
	#[tokio::test]
	async fn the_hosts_listing_shows_only_your_machines() {
		let db = new_db();
		let (mine, theirs);
		{
			let mut db = db.wlock();
			let tree = db.tree_mut();
			mine = tree
				.note_machine(
					None,
					MachineSpec::new("babab_dabab", "aabb", "laptop", "anna", 7),
					None,
				)
				.unwrap();
			theirs = tree
				.note_machine(
					None,
					MachineSpec::new("dadab_babab", "ccdd", "pc", "bob", 9),
					None,
				)
				.unwrap();
		}
		let hosts = {
			let db = db.rlock();
			db.tree().hosts().unwrap()
		};
		let page = list_of(&db, "anna", &hosts.to_quint(), "", None)
			.await
			.unwrap();
		assert_eq!(
			page.entries.iter().map(|r| r.id).collect::<Vec<_>>(),
			[mine],
			"only anna's machine lists"
		);
		assert!(
			stat_of(&db, "anna", &hosts.to_quint()).await.is_ok(),
			"the room itself is nobody's machine"
		);
		// The hidden machine is not a next page either: the filter runs
		// before the page is cut.
		let page = list_of(&db, "anna", &hosts.to_quint(), "", Some(1))
			.await
			.unwrap();
		assert_eq!(page.entries.len(), 1);
		assert!(!page.more, "one visible machine is the whole page");
		let page = list_as(&db, librarian(), &hosts.to_quint()).await.unwrap();
		assert_eq!(
			page.entries.iter().map(|r| r.id).collect::<Vec<_>>(),
			[mine, theirs],
			"lanli reads every machine by design"
		);
	}

	/// A dir row folds the hallway below it: `home` holding only `rubend`
	/// holding only `Documents` answers as one row with a two-hop tail;
	/// a room where a choice exists folds nothing.
	#[tokio::test]
	async fn dir_rows_fold_their_corridors() {
		let db = new_db();
		{
			let mut db = db.wlock();
			let tree = db.tree_mut();
			// laptop/home/rubend/Documents/{pics/, notes.txt}
			let docs = tree
				.ensure_path(
					Tree::root(),
					["hosts", "laptop", "home", "rubend", "Documents"],
					"keeper",
				)
				.unwrap();
			tree.ensure_dir(docs, "pics", "keeper").unwrap();
			tree
				.upsert(docs, "notes.txt", file_stat(1, 1, None), "keeper")
				.unwrap();
		}
		let laptop = {
			let db = db.rlock();
			let tree = db.tree();
			let hosts = tree.lookup(Tree::root(), "hosts").unwrap();
			tree.lookup(hosts, "laptop").unwrap()
		};
		let page = list_of(&db, "keeper", &laptop.to_quint(), "", None)
			.await
			.unwrap();
		assert_eq!(page.entries.len(), 1);
		let home = &page.entries[0];
		assert_eq!(home.name, "home");
		assert_eq!(
			home
				.tail
				.iter()
				.map(|h| h.name.as_str())
				.collect::<Vec<_>>(),
			["rubend", "Documents"],
			"the corridor ends where the choice begins"
		);
		// The hops carry real ids — the chain's end lists without re-walking
		let end = home.tail.last().unwrap().id;
		let page = list_of(&db, "keeper", &end.to_quint(), "", None)
			.await
			.unwrap();
		assert_eq!(page.entries.len(), 2, "Documents is a real room");
		assert!(
			page.entries.iter().all(|r| r.tail.is_empty()),
			"an empty dir and a file fold nothing"
		);
	}

	/// Lands `data` in the store and births a `kept` record for `owner` —
	/// what an ingest leaves behind.
	fn ingested(db: &LockedAtomic<DB>, owner: &str, data: &[u8]) -> BlobHash {
		let b3 = BlobHash::from(blake3::hash(data));
		let temp = media_folder().join(format!("{}.part", b3.hex()));
		fs::create_dir_all(temp.parent().unwrap()).unwrap();
		fs::write(&temp, data).unwrap();
		store::settle(&store::land(&temp, &b3).unwrap()).unwrap();
		let id = db.rlock().new_id().unwrap();
		let mut meta = crate::db::meta::FileMeta::from(&data.to_vec());
		meta.set_b3(b3);
		db.wlock().add(
			Media {
				id,
				counted: false,
				meta,
				..Default::default()
			},
			owner.into(),
		);
		b3
	}

	fn file_stat(size: u64, mtime: u64, blob: Option<BlobHash>) -> Stat {
		Stat {
			kind: EntryKind::File,
			blob,
			size,
			mtime,
			pool: None,
		}
	}

	async fn stat_of(
		db: &LockedAtomic<DB>,
		as_user: &str,
		id: &str,
	) -> Result<Row, StatusCode> {
		stat(
			Path(id.to_string()),
			HeaderMap::new(),
			State(db.clone()),
			Extension(user(as_user)),
		)
		.await
		.map(|Json(v)| v)
		.map_err(|(s, _)| s)
	}

	async fn list_of(
		db: &LockedAtomic<DB>,
		as_user: &str,
		id: &str,
		after: &str,
		limit: Option<usize>,
	) -> Result<Page, StatusCode> {
		list_as_claims(db, user(as_user), id, after, limit).await
	}

	/// lanli's claims: the cap is what the tree walk reads as "the
	/// librarian" ([`crate::librarian::is_librarian`]).
	fn librarian() -> UserClaims {
		let mut claims = user("lanli");
		claims.caps = [auth::CAP_LANLI_READ.to_string()].into();
		claims
	}

	/// One whole listing, for an asker who isn't just a username.
	async fn list_as(
		db: &LockedAtomic<DB>,
		claims: UserClaims,
		id: &str,
	) -> Result<Page, StatusCode> {
		list_as_claims(db, claims, id, "", None).await
	}

	async fn list_as_claims(
		db: &LockedAtomic<DB>,
		claims: UserClaims,
		id: &str,
		after: &str,
		limit: Option<usize>,
	) -> Result<Page, StatusCode> {
		list(
			Path(id.to_string()),
			Query(ListQuery {
				after: after.into(),
				limit,
			}),
			HeaderMap::new(),
			State(db.clone()),
			Extension(claims),
		)
		.await
		.map(|Json(v)| v)
		.map_err(|(s, _)| s)
	}

	async fn lookup_of(
		db: &LockedAtomic<DB>,
		as_user: &str,
		id: &str,
		name: &str,
	) -> Result<Row, StatusCode> {
		lookup(
			Path(id.to_string()),
			Query(LookupQuery { name: name.into() }),
			HeaderMap::new(),
			State(db.clone()),
			Extension(user(as_user)),
		)
		.await
		.map(|Json(v)| v)
		.map_err(|(s, _)| s)
	}

	async fn spots_of(
		db: &LockedAtomic<DB>,
		as_user: &str,
		id: MediaId,
	) -> Result<Spots, StatusCode> {
		spots(Path(id), State(db.clone()), Extension(user(as_user)))
			.await
			.map(|Json(v)| v)
			.map_err(|(s, _)| s)
	}

	/// A record's spots name every machine holding its bytes, with the
	/// folders below the machine and the entry behind each — and only
	/// what the asker journaled: a housemate's copy of the same bytes on
	/// their machine is their spot, not ours.
	#[tokio::test]
	async fn spots_name_the_machines_holding_the_bytes() {
		let db = new_db();
		let held = ingested(&db, "anna", b"the same bytes on two machines");
		let media_id = db.rlock().get_by_hash(&held).unwrap().rlock().id;
		let (laptop_entry, pc_entry);
		{
			let mut db = db.wlock();
			let tree = db.tree_mut();
			let taxes = tree
				.ensure_path(
					Tree::root(),
					["hosts", "anna-laptop", "Documents", "taxes"],
					"anna",
				)
				.unwrap();
			laptop_entry = tree
				.upsert(taxes, "w2.pdf", file_stat(30, 1, Some(held)), "anna")
				.unwrap()
				.0;
			let backup = tree
				.ensure_path(Tree::root(), ["hosts", "pc", "backup"], "anna")
				.unwrap();
			pc_entry = tree
				.upsert(backup, "w2.pdf", file_stat(30, 1, Some(held)), "anna")
				.unwrap()
				.0;
			// Bob journaled the same bytes on his own machine
			let bobs = tree
				.ensure_path(Tree::root(), ["hosts", "bob-pc"], "bob")
				.unwrap();
			tree
				.upsert(bobs, "w2.pdf", file_stat(30, 1, Some(held)), "bob")
				.unwrap();
		}
		let Spots { spots } = spots_of(&db, "anna", media_id).await.unwrap();
		assert_eq!(spots.len(), 2, "two machines, two spots — bob's is his");
		// Smallest path first: pc/backup sits above anna-laptop/Documents/taxes
		assert_eq!(spots[0].host, "pc");
		assert_eq!(spots[0].dirs, ["backup"]);
		assert_eq!(spots[0].name, "w2.pdf");
		assert_eq!(spots[0].entry, pc_entry, "the deep-link key");
		assert_eq!(spots[1].host, "anna-laptop");
		assert_eq!(spots[1].dirs, ["Documents", "taxes"]);
		assert_eq!(spots[1].entry, laptop_entry);
	}

	/// A spot names the machine the way a person knows it: the nice name
	/// on the machine root, never the device id the tree is keyed by
	/// (`docs/anchor.md`, "The machine is a key").
	#[tokio::test]
	async fn spots_name_machines_by_their_nice_name() {
		let db = new_db();
		let held = ingested(&db, "anna", b"labelled bytes");
		let media_id = db.rlock().get_by_hash(&held).unwrap().rlock().id;
		{
			let mut db = db.wlock();
			let tree = db.tree_mut();
			let laptop = tree
				.note_machine(
					None,
					MachineSpec::new("babab_dabab", "aabb", "laptop", "anna", 7),
					None,
				)
				.unwrap();
			let dir = tree.ensure_dir(laptop, "Documents", "anna").unwrap();
			tree
				.upsert(dir, "w2.pdf", file_stat(30, 1, Some(held)), "anna")
				.unwrap();
		}
		let Spots { spots } = spots_of(&db, "anna", media_id).await.unwrap();
		assert_eq!(spots.len(), 1);
		assert_eq!(spots[0].host, "laptop", "the nice name, never the id");
		assert_eq!(spots[0].dirs, ["Documents"]);
	}

	/// Spots are the owner's business: a housemate's ask 404s, an id
	/// nobody holds 404s, the logged-out world is refused outright.
	#[tokio::test]
	async fn spots_are_the_owners_business() {
		let db = new_db();
		let held = ingested(&db, "anna", b"private bytes");
		let media_id = db.rlock().get_by_hash(&held).unwrap().rlock().id;
		{
			let mut db = db.wlock();
			let tree = db.tree_mut();
			let dir = tree
				.ensure_path(Tree::root(), ["hosts", "laptop"], "anna")
				.unwrap();
			tree
				.upsert(dir, "a.pdf", file_stat(13, 1, Some(held)), "anna")
				.unwrap();
		}
		assert_eq!(
			spots_of(&db, "bob", media_id).await.err(),
			Some(StatusCode::NOT_FOUND),
			"whether an id exists is its owner's business"
		);
		assert_eq!(
			spots_of(&db, "anna", MediaId::default()).await.err(),
			Some(StatusCode::NOT_FOUND)
		);
		assert_eq!(
			spots_of(&db, "public", media_id).await.err(),
			Some(StatusCode::FORBIDDEN)
		);
		// The owner still gets the answer
		assert_eq!(
			spots_of(&db, "anna", media_id).await.unwrap().spots.len(),
			1
		);
	}

	/// `.receipts` subtrees are the ingest's audit trail — the same bytes
	/// journaled there never answer as a spot.
	#[tokio::test]
	async fn receipts_never_answer_as_spots() {
		let db = new_db();
		let held = ingested(&db, "anna", b"receipted bytes");
		let media_id = db.rlock().get_by_hash(&held).unwrap().rlock().id;
		{
			let mut db = db.wlock();
			let tree = db.tree_mut();
			let receipts = tree
				.ensure_path(
					Tree::root(),
					["hosts", "laptop", ".receipts", "2026"],
					"anna",
				)
				.unwrap();
			tree
				.upsert(receipts, "run.json", file_stat(15, 1, Some(held)), "anna")
				.unwrap();
			let docs = tree
				.ensure_path(Tree::root(), ["hosts", "laptop", "docs"], "anna")
				.unwrap();
			tree
				.upsert(docs, "real.pdf", file_stat(15, 1, Some(held)), "anna")
				.unwrap();
		}
		let Spots { spots } = spots_of(&db, "anna", media_id).await.unwrap();
		assert_eq!(spots.len(), 1);
		assert_eq!(spots[0].dirs, ["docs"]);
		assert_eq!(spots[0].name, "real.pdf");
	}

	/// Twenty names for one blob answer as [`MAX_SPOTS`], smallest paths
	/// first — and the same twelve every time.
	#[tokio::test]
	async fn the_spots_cap_holds_smallest_first() {
		let db = new_db();
		let held = ingested(&db, "anna", b"everywhere at once");
		let media_id = db.rlock().get_by_hash(&held).unwrap().rlock().id;
		{
			let mut db = db.wlock();
			let tree = db.tree_mut();
			let top = tree
				.ensure_path(Tree::root(), ["hosts", "laptop"], "anna")
				.unwrap();
			for i in 0..8 {
				tree
					.upsert(
						top,
						&format!("copy{i:02}.bin"),
						file_stat(18, 1, Some(held)),
						"anna",
					)
					.unwrap();
			}
			let deep = tree.ensure_path(top, ["a", "b"], "anna").unwrap();
			for i in 0..12 {
				tree
					.upsert(
						deep,
						&format!("deep{i:02}.bin"),
						file_stat(18, 1, Some(held)),
						"anna",
					)
					.unwrap();
			}
		}
		let Spots { spots } = spots_of(&db, "anna", media_id).await.unwrap();
		assert_eq!(spots.len(), MAX_SPOTS);
		// The eight at the machine's top all made the cut…
		assert!(spots.iter().take(8).all(|s| s.dirs.is_empty()));
		// …and the deep ones fill the rest, in name order
		assert_eq!(spots[8].dirs, ["a", "b"]);
		assert_eq!(spots[8].name, "deep00.bin");
		let again = spots_of(&db, "anna", media_id).await.unwrap();
		assert_eq!(
			spots.iter().map(|s| s.entry).collect::<Vec<_>>(),
			again.spots.iter().map(|s| s.entry).collect::<Vec<_>>(),
			"the cut is deterministic"
		);
	}

	async fn get_blob(
		db: &LockedAtomic<DB>,
		as_user: &str,
		hash: &str,
		range: Option<headers::Range>,
	) -> Result<Response, StatusCode> {
		get_blob_named(db, as_user, hash, range, None).await
	}

	async fn get_blob_named(
		db: &LockedAtomic<DB>,
		as_user: &str,
		hash: &str,
		range: Option<headers::Range>,
		name: Option<&str>,
	) -> Result<Response, StatusCode> {
		blob(
			Path(hash.to_string()),
			Query(BlobQuery {
				name: name.map(Into::into),
			}),
			range.map(TypedHeader),
			test_ip(),
			State(db.clone()),
			Extension(user(as_user)),
		)
		.await
		.map_err(|(s, _)| s)
	}

	async fn body_of(r: Response) -> Vec<u8> {
		axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap()
			.to_vec()
	}

	/// The real conversion service, so on-demand thumbs actually build.
	/// The senders ride back: dropping the shutdown handle stops the
	/// service, so the test must hold it for as long as it converts.
	fn service(
		db: &LockedAtomic<DB>,
	) -> (
		tokio::sync::mpsc::Sender<Task>,
		tokio::sync::watch::Sender<()>,
	) {
		let (task_tx, task_rx) = tokio::sync::mpsc::channel(64);
		let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(());
		let (resource_tx, _) = tokio::sync::broadcast::channel(16);
		tokio::spawn(crate::db::task::conversion_service(
			db.clone(),
			shutdown_rx,
			resource_tx,
			task_rx,
			crate::db::task::swept(),
		));
		(task_tx, shutdown_tx)
	}

	async fn get_thumb(
		db: &LockedAtomic<DB>,
		task_tx: &tokio::sync::mpsc::Sender<Task>,
		as_user: &str,
		hash: &str,
	) -> Result<Response, StatusCode> {
		get_thumb_max(db, task_tx, as_user, hash, None).await
	}

	async fn get_thumb_max(
		db: &LockedAtomic<DB>,
		task_tx: &tokio::sync::mpsc::Sender<Task>,
		as_user: &str,
		hash: &str,
		max: Option<u32>,
	) -> Result<Response, StatusCode> {
		thumb(
			Path(hash.to_string()),
			Query(ThumbQuery { max }),
			test_ip(),
			State(db.clone()),
			State(task_tx.clone()),
			Extension(user(as_user)),
		)
		.await
		.map_err(|(s, _)| s)
	}

	/// A real png with content no encoder can compress away, so "smaller"
	/// is a fact about bytes and not about a flat colour. Deterministic:
	/// the pixel is a hash of where it sits.
	fn noisy_png(w: u32, h: u32) -> Vec<u8> {
		let mut bytes = std::io::Cursor::new(Vec::new());
		image::ImageBuffer::from_fn(w, h, |x, y| {
			let n = (x as u64)
				.wrapping_mul(2_654_435_761)
				.wrapping_add((y as u64).wrapping_mul(40_503))
				^ 0x9E37_79B9_7F4A_7C15;
			let n = n.wrapping_mul(6_364_136_223_846_793_005) >> 29;
			image::Rgb([n as u8, (n >> 8) as u8, (n >> 16) as u8])
		})
		.write_to(&mut bytes, image::ImageFormat::Png)
		.unwrap();
		bytes.into_inner()
	}

	/// A real (tiny) png, so the raster pass has something to decode.
	fn png_bytes() -> Vec<u8> {
		let mut bytes = std::io::Cursor::new(Vec::new());
		image::ImageBuffer::from_pixel(64, 32, image::Rgb([10u8, 200, 40]))
			.write_to(&mut bytes, image::ImageFormat::Png)
			.unwrap();
		bytes.into_inner()
	}

	/// A reload — what boot does — through the same conversion every load
	/// path uses, to prove nothing pre-warms on the way.
	fn reload(db: &LockedAtomic<DB>) -> DB {
		let data = crate::db::def::DBData::from(&*db.rlock());
		DB::from(data)
	}

	/// The planner's second customer, end to end (docs/anchor.md, M2b): an
	/// off-the-counter file's thumb derives on demand — the first ask is
	/// queued (`202 + Retry-After`, the grid door's own answer), the ask
	/// behind the door's eta is the picture — and it caches for the ask
	/// after that. The record never enters a pre-warm queue or the quota on
	/// the way (`docs/kurji.md`'s seam 1: conversion is demand-driven,
	/// never a schedule).
	#[tokio::test]
	async fn a_kept_thumb_derives_on_demand_and_caches() {
		let db = new_db();
		let b3 = ingested(&db, "anna", &png_bytes());
		assert_eq!(
			db.rlock().tasks_len(),
			0,
			"birth queues nothing off the counter"
		);
		assert_eq!(reload(&db).tasks_len(), 0, "not at boot either");

		let (task_tx, _shutdown) = service(&db);
		let r = get_thumb(&db, &task_tx, "anna", &b3.hex()).await.unwrap();
		assert_eq!(
			r.status(),
			StatusCode::ACCEPTED,
			"a cold ask is queued, never held — the door is a grid's own"
		);
		let (status, bytes) = thumb_after_build(&db, &task_tx, &b3.hex(), None).await;
		assert_eq!(status, StatusCode::OK);
		assert!(bytes > 0, "the ask behind the door's eta is the picture");

		// The one build was this ask's, and it's done (`drained`: the polls
		// above can leave a merged re-ask behind for a moment)
		drained(&db).await;
		assert_eq!(db.rlock().tasks_len(), 0);
		// Still off the counter: a reload still finds nothing to warm…
		assert_eq!(reload(&db).tasks_len(), 0, "on demand is not a tick");
		// …and the quota never saw the record or its new derivable
		assert_eq!(
			db.rlock().user_stats("anna").size,
			0,
			"kept stays quota-invisible, thumb included"
		);

		// Cached: the second ask is a plain read, nothing queues behind it
		let r = get_thumb(&db, &task_tx, "anna", &b3.hex()).await.unwrap();
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(r.headers().get(header::CONTENT_TYPE).unwrap(), "image/webp");
		assert!(!body_of(r).await.is_empty(), "and it is still the picture");
		assert_eq!(db.rlock().tasks_len(), 0, "a cache hit schedules nothing");

		// The blob door's gate, unchanged: strangers see nothing
		assert_eq!(
			get_thumb(&db, &task_tx, "bob", &b3.hex()).await.err(),
			Some(StatusCode::NOT_FOUND)
		);
	}

	/// Kinds without a thumb answer 204 — the glyph's cue — and never
	/// reach the planner; unknown bytes stay nobody's business.
	#[tokio::test]
	async fn thumbless_kinds_answer_a_quiet_204() {
		let db = new_db();
		// Plain words: no image kind, no thumb, no work
		let b3 = ingested(&db, "anna", b"a shopping list, not a photo");
		// A bare channel, no service: proves nothing is even asked for
		let (task_tx, mut task_rx) = tokio::sync::mpsc::channel::<Task>(4);
		let r = get_thumb(&db, &task_tx, "anna", &b3.hex()).await.unwrap();
		assert_eq!(r.status(), StatusCode::NO_CONTENT);
		assert_eq!(db.rlock().tasks_len(), 0, "no thumb means no work");
		assert!(task_rx.try_recv().is_err(), "nothing was even asked for");

		// An unknown hash is nobody's business, and the door needs a login
		let ghost = BlobHash::from(blake3::hash(b"never ingested")).hex();
		assert_eq!(
			get_thumb(&db, &task_tx, "anna", &ghost).await.err(),
			Some(StatusCode::NOT_FOUND)
		);
		assert_eq!(
			get_thumb(&db, &task_tx, "public", &b3.hex()).await.err(),
			Some(StatusCode::FORBIDDEN)
		);
	}

	/// The version keys thumbs ride: the gallery's own for images, the
	/// poster's `ss=1` for video — so a later promotion finds them built.
	#[test]
	fn thumbs_speak_the_gallerys_keys() {
		use crate::db::probe::SourceKind::*;
		for kind in [Raster, Raw, Vector] {
			assert_eq!(
				thumb_version(kind, None),
				Some("type=image/webp&max=500_2".into()),
				"{kind:?} shares the gallery's thumb key"
			);
		}
		assert_eq!(
			thumb_version(Video, None),
			Some("type=image/webp&max=500_2&ss=1".into()),
			"video skips the routinely-black frame 0"
		);
		for kind in [Audio, Document, Unknown] {
			assert_eq!(thumb_version(kind, None), None, "{kind:?} keeps its glyph");
		}
	}

	/// A dense grid's ask lands on a ladder rung, always one the planner
	/// would have quantized to itself and never bigger than the default —
	/// so the door can't be talked into minting a key nothing else shares,
	/// or into building something heavier than it always did.
	#[test]
	fn a_smaller_look_lands_on_a_rung_of_its_own() {
		use crate::db::probe::SourceKind::*;
		let key = |max| thumb_version(Raster, Some(max)).unwrap();
		// The grids' own ask: ~128px of cell, the ladder's bottom rung
		assert_eq!(key(128), "type=image/webp&max=125_2".into());
		assert_eq!(key(125), "type=image/webp&max=125_2".into());
		// Below the bottom, and above the top: the rungs at the ends
		assert_eq!(key(1), "type=image/webp&max=125_2".into());
		assert_eq!(key(4000), "type=image/webp&max=500_2".into());
		// In between, the rung under the ask — never the one over it
		assert_eq!(key(499), "type=image/webp&max=250_2".into());
		assert_eq!(key(500), "type=image/webp&max=500_2".into());
		// Video keeps its frame, whatever the size
		assert_eq!(
			thumb_version(Video, Some(128)),
			Some("type=image/webp&max=125_2&ss=1".into())
		);
		// And a kind with no picture still has none
		assert_eq!(thumb_version(Audio, Some(128)), None);
	}

	/// **The door's own pre-warm, in one pass** — the rung a dense cell asks,
	/// queued for the ids a page is about to render (`prewarm_thumbs`, sent by
	/// the facts door: the field draws a cell per row, and a cell the counter
	/// doesn't hold is this door's own client).
	///
	/// Three cases, and the two *absences* are the point: a kind the door has
	/// no thumb of answers `None` (`thumb_version`) and a record no hash names
	/// has no URL to be asked at, so neither may queue anything; and a rung
	/// that is already built is not work — the page's own read pass finds it.
	/// The second pre-warm below is the warm case, and it is the one the write
	/// lock's discipline rests on (`socket::prewarm_page`'s own test).
	#[test]
	fn a_page_prewarms_the_small_rung_its_cells_ask() {
		use crate::db::meta::FileMeta;

		let db = new_db();
		// A picture with real bytes behind it, and a record per kind a page
		// of facts can hold. `ingested` reads the mime off the bytes, so a
		// clip, a song and a paper state theirs.
		let picture = ingested(&db, "anna", &noisy_png(800, 600));
		let clipper = |bytes: &[u8], mime: &str| {
			// The store's own guard first: `ingested` lands bytes under the
			// global write lock, and `RwLock` is not reentrant.
			let b3 = ingested(&db, "anna", bytes);
			let id = db.rlock().get_by_hash(&b3).unwrap().rlock().id;
			db.rlock().get(id).unwrap().wlock().meta._type = mime.into();
			id
		};
		let clip = clipper(b"a clip's bytes", "video/mp4");
		let song = clipper(b"a song's bytes", "audio/mpeg");
		let paper = clipper(b"a paper's bytes", "application/pdf");
		let picture = db.rlock().get_by_hash(&picture).unwrap().rlock().id;
		// No blob hash: the door is reached by one (`/blob/{b3}/thumb`), so
		// no cell can ask for these bytes at all.
		let unhashed = {
			let mut meta = FileMeta::default();
			meta._type = "image/png".into();
			db.wlock()
				.add(
					Media {
						id: 9_311u64.into(),
						meta,
						..Default::default()
					},
					"anna".into(),
				)
				.rlock()
				.id
		};

		prewarm_thumbs(&db, &[picture, clip, song, paper, unhashed]);
		assert_eq!(
			db.rlock().tasks_len(),
			2,
			"the picture's 125 and the clip's 125&ss=1 — the door's own rung, \
			 and nothing else (a song and a paper have no thumb, and nothing \
			 can ask for a record with no hash)"
		);

		// Built, for real: a page whose cells are all warm queues nothing at
		// all — the read pass finds no work, so the writer's side is never
		// taken.
		let built: Vec<std::path::PathBuf> = [picture, clip]
			.into_iter()
			.map(|id| {
				let version = thumb_version(
					kind_of(&db.rlock().get(id).unwrap().rlock()),
					Some(THUMB_SMALL),
				)
				.unwrap();
				let path = VersionReference::from((id, version)).path_out();
				fs::create_dir_all(path.parent().unwrap()).unwrap();
				fs::write(&path, b"artifact").unwrap();
				path
			})
			.collect();
		prewarm_thumbs(&db, &[picture, clip, song, paper]);
		assert_eq!(
			db.rlock().tasks_len(),
			2,
			"an already-built rung queues nothing: the same two tasks, no more"
		);

		// Only the artifacts this test made: the cache folder is shared with
		// every other test in the process (see `test_env::init`).
		for path in built {
			fs::remove_file(path).ok();
		}
	}

	/// The dense grids' own look, end to end: its own rung, a fraction of
	/// the bytes, and the flow's key exactly where it always was — so a
	/// 40px row stops holding a 500² raster decoded to paint 1600 pixels.
	#[tokio::test]
	async fn the_grids_look_is_its_own_far_lighter_rung() {
		let db = new_db();
		let b3 = ingested(&db, "anna", &noisy_png(800, 600));
		let (task_tx, _shutdown) = service(&db);

		let r = get_thumb_max(&db, &task_tx, "anna", &b3.hex(), Some(125))
			.await
			.unwrap();
		assert_eq!(
			r.status(),
			StatusCode::ACCEPTED,
			"the grid's ask comes back instead of holding"
		);
		let (status, small) = thumb_after_build(&db, &task_tx, &b3.hex(), Some(125)).await;
		assert_eq!(status, StatusCode::OK);

		// The gallery's own rung, asked by a grid, is a cell's look too — it
		// queues like the rest (only the viewer's door holds, `media_get`).
		let r = get_thumb(&db, &task_tx, "anna", &b3.hex()).await.unwrap();
		assert_eq!(
			r.status(),
			StatusCode::ACCEPTED,
			"the flow's own rung queues where a browse cell asks it"
		);
		let (status, flow) = thumb_after_build(&db, &task_tx, &b3.hex(), None).await;
		assert_eq!(status, StatusCode::OK);
		assert!(
			small * 4 < flow,
			"the grid's look is a fraction of the flow's: {small} B vs {flow} B"
		);

		// Two rungs side by side: asking for a small one builds nothing else
		// and moves nothing — the gallery's own key is still there, and the
		// next ask of either is a cache hit
		let keys = {
			let db = db.rlock();
			let media = db.get_by_hash(&b3).unwrap();
			let mut keys = media
				.rlock()
				.versions
				.keys()
				.map(|k| k.to_string())
				.collect::<Vec<_>>();
			keys.sort();
			keys
		};
		assert_eq!(keys.len(), 2, "{keys:?}");
		assert!(keys.iter().any(|k| k.contains("125_2")), "{keys:?}");
		assert!(keys.iter().any(|k| k.contains("500_2")), "{keys:?}");
		let (status, _) = thumb_after_build(&db, &task_tx, &b3.hex(), Some(125)).await;
		assert_eq!(status, StatusCode::OK, "a cache hit serves bytes");
		drained(&db).await;
		assert_eq!(db.rlock().tasks_len(), 0, "a cache hit schedules nothing");
	}

	/// A cold grid ask never holds a connection: the door queues the build
	/// at a viewer's priority and answers `202 + Retry-After`, so a hundred-
	/// cell window asks its hundred cells now instead of six at a time. The
	/// client's next ask finds the bytes.
	///
	/// The felt defect this settles — a cell holding its connection for its
	/// whole queue wait — is measured in `docs/matrix.md`'s 2026-09-21
	/// entry; the harness below is that measurement.
	#[tokio::test]
	async fn a_cold_grid_ask_comes_back_instead_of_holding() {
		let db = new_db();
		// 640×480: its own bytes, so landing it can't race the 800×600 fixture
		// the rung test lands (the media folder is one per process).
		let b3 = ingested(&db, "anna", &noisy_png(640, 480));
		let (task_tx, _shutdown) = service(&db);

		let r = get_thumb_max(&db, &task_tx, "anna", &b3.hex(), Some(125))
			.await
			.unwrap();
		assert_eq!(
			r.status(),
			StatusCode::ACCEPTED,
			"a cold cell's ask is answered now, not held for its build"
		);
		let secs: u64 = r
			.headers()
			.get(header::RETRY_AFTER)
			.and_then(|v| v.to_str().ok())
			.and_then(|v| v.parse().ok())
			.expect("and says when to come back");
		assert!(secs >= 1, "an honest eta, not a bare 'later': {secs}s");
		assert_eq!(
			r.headers().get(header::CACHE_CONTROL).unwrap(),
			"no-store",
			"a not-yet must never be cached"
		);
		assert!(
			db.rlock().tasks_len() > 0,
			"and the build is queued anyway — saying 'later' is not dropping it"
		);

		// The client comes back when the door said to: the bytes are there,
		// and the ask was a plain read.
		let (status, bytes) = thumb_after_build(&db, &task_tx, &b3.hex(), Some(125)).await;
		assert_eq!(status, StatusCode::OK);
		assert!(bytes > 0, "the retry is the picture");
		// The retry queues nothing; the *polls* leave merged re-asks behind,
		// so let the service drain them before saying the queue is empty —
		// this is the tail the old 25 ms spin produced: under load its own
		// last ask was still in the queue when the assertion ran.
		drained(&db).await;
		assert_eq!(db.rlock().tasks_len(), 0, "and nothing queues behind it");
	}

	/// The door is a *grid's* own at every rung: the 500² the browse flow's
	/// widest cells paint is a cell's look like any other, so its cold ask is
	/// queued (`202 + Retry-After`) too, never held. The viewer's own holds
	/// live at `media_get`, where a person opens one picture.
	#[tokio::test]
	async fn a_grid_ask_at_the_galleries_rung_queues_too() {
		let db = new_db();
		let b3 = ingested(&db, "anna", &noisy_png(320, 240));
		let (task_tx, _shutdown) = service(&db);

		// The door's own default — what a browse cell asked by silence.
		let r = get_thumb_max(&db, &task_tx, "anna", &b3.hex(), None)
			.await
			.unwrap();
		assert_eq!(
			r.status(),
			StatusCode::ACCEPTED,
			"the widest cell's look is a cell's look: it comes back, never holds"
		);
		let secs: u64 = r
			.headers()
			.get(header::RETRY_AFTER)
			.and_then(|v| v.to_str().ok())
			.and_then(|v| v.parse().ok())
			.expect("and says when to come back");
		assert!(secs >= 1, "an honest eta, not a bare 'later': {secs}s");
		assert_eq!(
			r.headers().get(header::CACHE_CONTROL).unwrap(),
			"no-store",
			"a not-yet must never be cached"
		);
		assert!(
			db.rlock().tasks_len() > 0,
			"and the build is queued anyway — saying 'later' is not dropping it"
		);

		// The client comes back on the door's own beat: the bytes are there.
		let (status, bytes) = thumb_after_build(&db, &task_tx, &b3.hex(), None).await;
		assert_eq!(status, StatusCode::OK);
		assert!(bytes > 0, "the retry is the picture");
	}

	/// A failed thumb stays a real `204`: "show the glyph" is final, and a
	/// grid must not keep re-asking a kind that has no picture.
	#[tokio::test]
	async fn a_failed_build_still_ends_as_no_thumb() {
		let db = new_db();
		// A `kept` raster record whose bytes no decoder can read: the build
		// fails, and the door's answer for that is the same glyph as ever.
		let b3 = ingested(&db, "anna", b"this is not a png, whatever the name says");
		{
			let media = db.rlock().get_by_hash(&b3).unwrap();
			let mut media = media.wlock();
			media.meta._type = "image/png".into();
			media.meta.probe = Some(Box::new(crate::db::probe::Probe {
				kind: SourceKind::Raster,
				width: Some(4),
				height: Some(4),
				..Default::default()
			}));
		}
		let (task_tx, _shutdown) = service(&db);

		let (status, bytes) = thumb_after_build(&db, &task_tx, &b3.hex(), Some(125)).await;
		assert_eq!(
			status,
			StatusCode::NO_CONTENT,
			"a failure is a glyph, not error noise"
		);
		assert_eq!(bytes, 0);
	}

	/// Ask until the door hands bytes or a final answer: the client's own
	/// retry — the door's `Retry-After` honoured (not a fixed 25 ms spin,
	/// whose own merged re-asks were the tail this helper left under load),
	/// bounded by a wall clock generous enough that a starved build names
	/// itself as the failure instead of timing the test out.
	async fn thumb_after_build(
		db: &LockedAtomic<DB>,
		task_tx: &tokio::sync::mpsc::Sender<Task>,
		hash: &str,
		max: Option<u32>,
	) -> (StatusCode, usize) {
		let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
		loop {
			let r = get_thumb_max(db, task_tx, "anna", hash, max).await.unwrap();
			let status = r.status();
			if status != StatusCode::ACCEPTED {
				return (status, body_of(r).await.len());
			}
			let wait = r
				.headers()
				.get(header::RETRY_AFTER)
				.and_then(|v| v.to_str().ok())
				.and_then(|v| v.parse::<u64>().ok())
				.unwrap_or(1)
				.clamp(1, 20);
			if std::time::Instant::now() >= deadline {
				return (status, body_of(r).await.len());
			}
			tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
		}
	}

	/// Let the conversion service drain whatever a poll loop above left
	/// behind, so "the queue is empty" is not read off a merge in flight:
	/// an ask that lands while its build is still going is merged into it,
	/// and the service takes the pair off the queue a beat later.
	async fn drained(db: &LockedAtomic<DB>) {
		for _ in 0..200 {
			if db.rlock().tasks_len() == 0 {
				return;
			}
			tokio::time::sleep(std::time::Duration::from_millis(25)).await;
		}
	}

	#[tokio::test]
	async fn the_doors_need_a_login() {
		let db = new_db();
		let b3 = ingested(&db, "anna", b"login gate bytes");
		assert_eq!(
			stat_of(&db, "public", "root").await.err(),
			Some(StatusCode::FORBIDDEN)
		);
		// The librarian's cap opens the walk — but never the bytes
		let mut librarian = user("lanli");
		librarian.caps = [auth::CAP_LANLI_READ.to_string()].into();
		let walked = stat(
			Path("root".to_string()),
			HeaderMap::new(),
			State(db.clone()),
			Extension(librarian.clone()),
		)
		.await;
		assert!(walked.is_ok(), "the tree walk is the librarian's to read");
		let bytes = blob(
			Path(b3.hex()),
			Query(BlobQuery::default()),
			None,
			test_ip(),
			State(db.clone()),
			Extension(librarian),
		)
		.await;
		assert!(
			bytes.is_err(),
			"the blob door stays owners-only: the librarian never holds a byte"
		);
		assert_eq!(
			list_of(&db, "public", "root", "", None).await.err(),
			Some(StatusCode::FORBIDDEN)
		);
		assert_eq!(
			lookup_of(&db, "public", "root", "hosts").await.err(),
			Some(StatusCode::FORBIDDEN)
		);
		assert_eq!(
			get_blob(&db, "public", &b3.hex(), None).await.err(),
			Some(StatusCode::FORBIDDEN)
		);
	}

	#[tokio::test]
	async fn stat_walks_by_id_and_root_is_the_fixed_top() {
		let db = new_db();
		let dir = db
			.wlock()
			.tree_mut()
			.ensure_path(Tree::root(), ["hosts", "laptop"], "anna")
			.unwrap();
		let b3 = BlobHash::from(blake3::hash(b"statted"));
		let (fid, _) = db
			.wlock()
			.tree_mut()
			.upsert(dir, "a.txt", file_stat(7, 9_000_000_000, Some(b3)), "anna")
			.unwrap();

		let root = stat_of(&db, "anna", "root").await.unwrap();
		assert_eq!(root.id, Tree::root());
		assert_eq!(root.kind, EntryKind::Dir);

		let row = stat_of(&db, "anna", &fid.to_quint()).await.unwrap();
		assert_eq!((row.size, row.mtime), (7, 9_000_000_000));
		assert_eq!(row.kind, EntryKind::File);
		assert_eq!(row.blake3, Some(b3));
		assert!(row.name.is_empty(), "names live on edges, not entries");

		assert_eq!(
			stat_of(&db, "anna", &EntryId::default().to_quint())
				.await
				.err(),
			Some(StatusCode::NOT_FOUND)
		);
		assert_eq!(
			stat_of(&db, "anna", "not-an-id").await.err(),
			Some(StatusCode::BAD_REQUEST)
		);
	}

	#[tokio::test]
	async fn a_directory_lists_in_pages_sorted_by_name() {
		let db = new_db();
		let dir = db
			.wlock()
			.tree_mut()
			.ensure_path(Tree::root(), ["hosts", "pc", "docs"], "anna")
			.unwrap();
		for i in 0..25 {
			db.wlock()
				.tree_mut()
				.upsert(dir, &format!("f_{i:02}"), file_stat(i, i, None), "anna")
				.unwrap();
		}
		let dir = dir.to_quint();

		// Three pages of ten, the cursor riding the last name of each
		let mut names = Vec::new();
		let mut after = String::new();
		let mut pages = 0;
		loop {
			let page = list_of(&db, "anna", &dir, &after, Some(10)).await.unwrap();
			pages += 1;
			assert!(page.entries.len() <= 10);
			names.extend(page.entries.iter().map(|r| r.name.clone()));
			if !page.more {
				break;
			}
			after = page.entries.last().unwrap().name.clone();
		}
		assert_eq!(pages, 3);
		let expected: Vec<String> = (0..25).map(|i| format!("f_{i:02}")).collect();
		assert_eq!(names, expected, "every row once, sorted, no seams");

		// No limit: everything in one page, `more` honest
		let page = list_of(&db, "anna", &dir, "", None).await.unwrap();
		assert_eq!(page.entries.len(), 25);
		assert!(!page.more);

		// Listing a file is a category error, not an empty page
		let fid = page.entries[0].id.to_quint();
		assert_eq!(
			list_of(&db, "anna", &fid, "", None).await.err(),
			Some(StatusCode::BAD_REQUEST)
		);
		assert_eq!(
			list_of(&db, "anna", &EntryId::default().to_quint(), "", None)
				.await
				.err(),
			Some(StatusCode::NOT_FOUND)
		);
	}

	#[tokio::test]
	async fn lookup_answers_one_child_by_name() {
		let db = new_db();
		let dir = db
			.wlock()
			.tree_mut()
			.ensure_path(Tree::root(), ["hosts"], "anna")
			.unwrap();
		let (fid, _) = db
			.wlock()
			.tree_mut()
			.upsert(dir, "with space.txt", file_stat(3, 5, None), "anna")
			.unwrap();

		let row = lookup_of(&db, "anna", "root", "hosts").await.unwrap();
		assert_eq!(row.id, dir);
		assert_eq!(row.kind, EntryKind::Dir);
		assert_eq!(row.name, "hosts");

		let row = lookup_of(&db, "anna", &dir.to_quint(), "with space.txt")
			.await
			.unwrap();
		assert_eq!(row.id, fid);
		assert_eq!(row.size, 3);

		assert_eq!(
			lookup_of(&db, "anna", &dir.to_quint(), "missing")
				.await
				.err(),
			Some(StatusCode::NOT_FOUND)
		);
	}

	#[tokio::test]
	async fn the_blob_door_serves_owners_only() {
		let db = new_db();
		let data = b"the owner's bytes, whole";
		let b3 = ingested(&db, "anna", data);

		// The owner gets the bytes, byte for byte
		let r = get_blob(&db, "anna", &b3.hex(), None).await.unwrap();
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(
			r.headers().get(header::ACCEPT_RANGES).unwrap(),
			"bytes",
			"offsets are welcome"
		);
		assert_eq!(body_of(r).await, data);

		// A logged-in non-owner learns nothing — not even that it exists
		assert_eq!(
			get_blob(&db, "bob", &b3.hex(), None).await.err(),
			Some(StatusCode::NOT_FOUND)
		);
		// An address nobody anchored is the same nothing
		let unknown = blake3::hash(b"never sent").to_hex().to_string();
		assert_eq!(
			get_blob(&db, "anna", &unknown, None).await.err(),
			Some(StatusCode::NOT_FOUND)
		);
		// Garbage is named, not guessed at
		assert_eq!(
			get_blob(&db, "anna", "not-a-hash", None).await.err(),
			Some(StatusCode::BAD_REQUEST)
		);
	}

	#[tokio::test]
	async fn a_blob_range_moves_a_slice() {
		let db = new_db();
		let data = b"0123456789";
		let b3 = ingested(&db, "anna", data);

		let r = get_blob(
			&db,
			"anna",
			&b3.hex(),
			Some(headers::Range::bytes(2..5).unwrap()),
		)
		.await
		.unwrap();
		assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
		assert_eq!(
			r.headers().get(header::CONTENT_RANGE).unwrap(),
			"bytes 2-4/10"
		);
		assert_eq!(body_of(r).await, b"234");

		// A start past the end is a 416 to recover from, not a dead pipe
		let r = get_blob(
			&db,
			"anna",
			&b3.hex(),
			Some(headers::Range::bytes(50..60).unwrap()),
		)
		.await
		.unwrap();
		assert_eq!(r.status(), StatusCode::RANGE_NOT_SATISFIABLE);
	}

	#[tokio::test]
	async fn a_named_blob_answers_a_browser_tab() {
		let db = new_db();
		let data = b"%PDF-not-really, but the name says so";
		let b3 = ingested(&db, "anna", data);

		// Named: the type follows the extension, the disposition carries
		// the name inline — a pdf opens in the tab instead of downloading
		let r = get_blob_named(&db, "anna", &b3.hex(), None, Some("lease.pdf"))
			.await
			.unwrap();
		assert_eq!(
			r.headers().get(header::CONTENT_TYPE).unwrap(),
			"application/pdf"
		);
		assert_eq!(
			r.headers().get(header::CONTENT_DISPOSITION).unwrap(),
			"inline; filename=\"lease.pdf\""
		);
		assert_eq!(body_of(r).await, data);

		// Unnamed stays exactly what it was: octet-stream, no disposition
		let r = get_blob(&db, "anna", &b3.hex(), None).await.unwrap();
		assert_eq!(
			r.headers().get(header::CONTENT_TYPE).unwrap(),
			"application/octet-stream"
		);
		assert!(r.headers().get(header::CONTENT_DISPOSITION).is_none());

		// Script-capable types never render on this origin; unicode names
		// ride the RFC 5987 spelling
		assert_eq!(mime_of_name("evil.html"), "application/octet-stream");
		assert_eq!(mime_of_name("evil.svg"), "application/octet-stream");
		assert_eq!(mime_of_name("notes.TXT"), "text/plain; charset=utf-8");
		let r = get_blob_named(&db, "anna", &b3.hex(), None, Some("naïve.txt"))
			.await
			.unwrap();
		assert_eq!(
			r.headers().get(header::CONTENT_DISPOSITION).unwrap(),
			"inline; filename*=UTF-8''na%C3%AFve.txt"
		);
	}

	// ————— the cold-grid burst harness —————

	use std::time::{Duration, Instant};

	use common::utils::MutexRecover;

	/// How many cells the burst harness asks, and how many the browser would
	/// hold at once on one origin.
	const CELLS: usize = 300;
	const CONNS: usize = 6;

	/// One ask's own record, for the harness's report at the end.
	#[derive(Clone, Copy)]
	struct Ask {
		cell: usize,
		status: u16,
		retry: Option<f32>,
		latency: Duration,
		first: bool,
	}

	/// The conversion service's own lines, captured with a local logger:
	/// `cargo test` installs none, so `info!` is a no-op there — and the
	/// `Scheduled task` → `Spawned task` → `Task … success!` clock is half
	/// the measurement.
	static BURST_LOG: std::sync::Mutex<Vec<(Instant, String)>> =
		std::sync::Mutex::new(Vec::new());

	struct BurstLog;
	impl log::Log for BurstLog {
		fn enabled(&self, metadata: &log::Metadata) -> bool {
			metadata.level() <= log::Level::Info
		}
		fn log(&self, record: &log::Record) {
			BURST_LOG
				.mlock()
				.push((Instant::now(), record.args().to_string()));
		}
		fn flush(&self) {}
	}

	fn install_burst_log() {
		log::set_boxed_logger(Box::new(BurstLog)).ok();
		log::set_max_level(log::LevelFilter::Info);
	}

	/// The burst fixture's own raster: a real gradient the 125 pass has to
	/// decode whole, distinct per file so each is its own record and its own
	/// build.
	///
	/// ffmpeg draws it — the `image` crate's png encoder in this
	/// unoptimized test profile would spend minutes where a release
	/// converter binary spends seconds, and fixture drawing is not the
	/// measurement. `gradients` is deterministic and dependency-free (the
	/// box already requires converters).
	fn draw_png(path: &std::path::Path, i: usize) {
		let out = std::process::Command::new("ffmpeg")
			.args(["-y", "-v", "error", "-f", "lavfi", "-i"])
			.arg(format!("gradients=s=1600x1200:seed={}:nb_colors=6", i + 1))
			.args(["-frames:v", "1"])
			.arg(path)
			.output()
			.expect("ffmpeg draws the fixture");
		assert!(
			out.status.success(),
			"ffmpeg: {}",
			String::from_utf8_lossy(&out.stderr)
		);
	}

	/// One pass of the grid's asks, six at a time — the browser's own
	/// connections per origin — answering every ask made, the cells the door
	/// sent back, and the longest `Retry-After` any of them asked for.
	async fn ask_round(
		db: &LockedAtomic<DB>,
		task_tx: &tokio::sync::mpsc::Sender<Task>,
		hashes: Arc<Vec<BlobHash>>,
		cells: Vec<usize>,
		first: bool,
	) -> (Vec<Ask>, Vec<usize>, f32) {
		use std::sync::atomic::{AtomicUsize, Ordering};

		let cursor = Arc::new(AtomicUsize::new(0));
		let mut workers = Vec::new();
		for _ in 0..CONNS {
			let (db, task_tx, cursor, hashes, cells) = (
				db.clone(),
				task_tx.clone(),
				cursor.clone(),
				hashes.clone(),
				cells.clone(),
			);
			workers.push(tokio::spawn(async move {
				let mut out = Vec::new();
				loop {
					let n = cursor.fetch_add(1, Ordering::Relaxed);
					if n >= cells.len() {
						break;
					}
					let cell = cells[n];
					let at = Instant::now();
					let asked =
						get_thumb_max(&db, &task_tx, "anna", &hashes[cell].hex(), Some(125)).await;
					let latency = at.elapsed();
					match asked {
						Ok(r) => {
							let status = r.status().as_u16();
							let retry = r
								.headers()
								.get(header::RETRY_AFTER)
								.and_then(|v| v.to_str().ok())
								.and_then(|v| v.parse::<f32>().ok());
							// The body is the picture: only a `200` has one
							if r.status() == StatusCode::OK {
								body_of(r).await;
							}
							out.push(Ask {
								cell,
								status,
								retry,
								latency,
								first,
							});
						},
						Err(status) => out.push(Ask {
							cell,
							status: status.as_u16(),
							retry: None,
							latency,
							first,
						}),
					}
				}
				out
			}));
		}
		let mut asks: Vec<Ask> = Vec::new();
		for worker in workers {
			asks.extend(worker.await.unwrap());
		}
		let pending = asks
			.iter()
			.filter(|a| a.status == StatusCode::ACCEPTED.as_u16())
			.map(|a| a.cell)
			.collect();
		let wait = asks.iter().filter_map(|a| a.retry).fold(0.0f32, f32::max);
		(asks, pending, wait)
	}

	fn pct(v: &[Duration], p: f64) -> Duration {
		if v.is_empty() {
			return Duration::ZERO;
		}
		let mut v = v.to_vec();
		v.sort();
		v[((v.len() - 1) as f64 * p).round() as usize]
	}

	fn ms(d: Duration) -> f32 { d.as_secs_f32() * 1000. }

	/// **The cold-grid burst harness** behind `docs/matrix.md`'s 2026-09-21
	/// entry — the measurement, not an assertion.
	///
	/// 300 raster records whose `max=125_2` rung has never been built, asked
	/// six ways at once (a browser's connections per origin), each cell
	/// re-asked on the door's own `Retry-After` the way the web app's probe
	/// does. Prints per-ask p50/p95/max, how many asks were answered on the
	/// spot, the wall clock until every cell has bytes, and the queue's own
	/// throughput off the conversion service's log lines.
	///
	/// ```text
	/// CARGO_TARGET_DIR=/home/rubend/p/talebox/target \
	///   cargo test -p kurji --lib -- --ignored --nocapture the_cold_grid
	/// ```
	#[ignore = "the measurement harness — `--ignored --nocapture` runs it"]
	#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
	async fn the_cold_grid_asks_six_ways() {
		crate::test_env::init();
		crate::test_env::own_home();
		install_burst_log();

		// The fixture: 300 real gradients, ~2 MP each so the 125 pass
		// decodes real work, drawn in parallel (the fixture is not the
		// measurement) and all of them never derived.
		let dir = crate::test_env::TmpDir::new_disk("cold_grid", "fixture");
		let t_fixture = Instant::now();
		let files: Vec<std::path::PathBuf> = (0..CELLS)
			.map(|i| dir.join(format!("cell{i}.png")))
			.collect();
		{
			use std::sync::atomic::{AtomicUsize, Ordering};
			let next = AtomicUsize::new(0);
			std::thread::scope(|scope| {
				for _ in 0..14 {
					scope.spawn(|| {
						loop {
							let i = next.fetch_add(1, Ordering::Relaxed);
							if i >= CELLS {
								break;
							}
							draw_png(&files[i], i);
						}
					});
				}
			});
		}

		let db = new_db();
		let hashes: Arc<Vec<BlobHash>> = Arc::new(
			files
				.iter()
				.map(|path| {
					let data = fs::read(path).unwrap();
					ingested(&db, "anna", &data)
				})
				.collect(),
		);
		for b3 in hashes.iter() {
			let id = db.rlock().get_by_hash(b3).unwrap().rlock().id;
			let _ref: VersionReference = (id, "type=image/webp&max=125_2".into()).into();
			assert!(
				matches!(db.rlock().version_path(_ref), VersionPath::Queue(_)),
				"the fixture is cold: no 125 rung exists before the first ask"
			);
		}
		let (task_tx, _shutdown) = service(&db);
		println!(
			"\n== cold grid: {CELLS} never-derived rasters, {CONNS}-way, fixture drawn in {:.1}s ==",
			t_fixture.elapsed().as_secs_f32()
		);

		// The driver: one pass per retry round, six asks in flight like the
		// browser, every cell re-asked when the door says come back.
		let t0 = Instant::now();
		let mut asks: Vec<Ask> = Vec::new();
		let mut pending: Vec<usize> = (0..CELLS).collect();
		let mut rounds = 0;
		while !pending.is_empty() && rounds < 100 {
			rounds += 1;
			let (mut round, next, wait) =
				ask_round(&db, &task_tx, hashes.clone(), pending.clone(), rounds == 1).await;
			asks.append(&mut round);
			pending = next;
			if !pending.is_empty() {
				tokio::time::sleep(Duration::from_secs_f32(wait.clamp(0.2, 5.))).await;
			}
		}
		let wall = t0.elapsed();

		// The report.
		let firsts: Vec<&Ask> = asks.iter().filter(|a| a.first).collect();
		let now = firsts
			.iter()
			.filter(|a| a.status == StatusCode::ACCEPTED.as_u16())
			.count();
		let held = firsts
			.iter()
			.filter(|a| a.status == StatusCode::OK.as_u16())
			.count();
		let errors = firsts.iter().filter(|a| a.status >= 400).count();
		let settled: std::collections::BTreeSet<usize> = asks
			.iter()
			.filter(|a| a.status == StatusCode::OK.as_u16())
			.map(|a| a.cell)
			.collect();
		let first_lat: Vec<Duration> = firsts.iter().map(|a| a.latency).collect();
		let all_lat: Vec<Duration> = asks.iter().map(|a| a.latency).collect();
		println!(
			"asks: {} in {rounds} rounds — first asks: {now} answered now (202), {held} held for the build, {errors} errors",
			asks.len()
		);
		println!(
			"first-ask latency: p50 {:.0}ms · p95 {:.0}ms · max {:.0}ms",
			ms(pct(&first_lat, 0.5)),
			ms(pct(&first_lat, 0.95)),
			ms(pct(&first_lat, 1.0)),
		);
		println!(
			"all-ask latency:   p50 {:.0}ms · p95 {:.0}ms · max {:.0}ms",
			ms(pct(&all_lat, 0.5)),
			ms(pct(&all_lat, 0.95)),
			ms(pct(&all_lat, 1.0)),
		);
		println!(
			"until all bytes: {:.1}s — {}/{CELLS} cells settled",
			wall.as_secs_f32(),
			settled.len()
		);
		{
			let log = BURST_LOG.mlock();
			let count = |head: &str| log.iter().filter(|(_, m)| m.starts_with(head)).count();
			let scheduled = count("Scheduled task");
			let merged = count("Merged task");
			let spawned: Vec<Instant> = log
				.iter()
				.filter(|(_, m)| m.starts_with("Spawned task"))
				.map(|(t, _)| *t)
				.collect();
			let built: Vec<Instant> = log
				.iter()
				.filter(|(_, m)| m.starts_with("Task ") && m.ends_with("success!"))
				.map(|(t, _)| *t)
				.collect();
			let span = match (spawned.first(), built.last()) {
				(Some(first), Some(last)) => last.duration_since(*first).as_secs_f32().max(0.001),
				_ => 0.001,
			};
			println!(
				"queue: {scheduled} scheduled · {merged} merged · {} of {CELLS} spawned · {} succeeded — {:.1} spawns/s over {:.1}s",
				spawned.len(),
				built.len(),
				spawned.len() as f32 / span,
				span
			);
		}
	}
}
