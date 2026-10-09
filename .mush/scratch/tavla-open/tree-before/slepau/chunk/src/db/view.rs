use std::{collections::HashSet, sync::Arc};

use common::utils::fnv1a;
use serde::Serialize;
use serde_json::{Map, Value};

use super::{
	chunk,
	dbchunk::DBChunk,
	graph::Graph,
	mark::ReadState,
	user_access::{Access, UserAccess},
};

/**
 * ChunkView is meant for specific Chunk Data
 * It turns a stored note, read against a graph snapshot, into a specific View of it.
 * This will be customizable based on what the UI needs.
 */
#[derive(Serialize, Debug, Default)]
pub struct ChunkView {
	pub id: chunk::ChunkId,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub owner: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub value: Option<String>,
	/// The note's **body** — line 1 and the block taken off — because a field
	/// client is not a text client: the web and the app render a note from
	/// the fields, and neither should ever hold the block
	/// (`docs/notes.md`, "Views carry the fields").
	///
	/// Full where `value` is full, an excerpt where a list excerpts: the edit
	/// view carries the whole body (the editor is about to write it back),
	/// and a card or a search row carries the same short one `value` does.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub body: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub created: Option<u64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub modified: Option<u64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub props: Option<Value>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub props_dynamic: Option<Value>,

	#[serde(skip_serializing_if = "Option::is_none")]
	pub parents: Option<usize>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub children: Option<usize>,

	#[serde(skip_serializing_if = "Option::is_none")]
	pub access: Option<Access>,

	/// FNV-1a of the full value, as a string (u64 doesn't survive JSON
	/// numbers). Lets clients detect a desynced editor without sending
	/// the value itself. Only set on the Edit view.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub value_hash: Option<String>,

	/// Set on a conflict copy: the original this was forked from. Lifted
	/// out of `props` so a listing that carries only a title (the Notes
	/// row) can still mark a copy in place, instead of a conflict rotting
	/// unseen.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub conflict_of: Option<chunk::ChunkId>,

	/// **Provisional.** This node took the last write to this chunk for an
	/// owner it couldn't reach and is holding it in its stage journal
	/// (`common::stage`). It is in the local view because campers must see
	/// each other's notes; it is flagged because it has not been seen by
	/// the node that owns the dataset, and an edit a human believes is safe
	/// when it isn't is the only kind of staleness that hurts.
	///
	/// Lifted out of `props` for the same reason `conflict_of` is: even a
	/// title-only Notes row has to be able to badge one in place.
	#[serde(skip_serializing_if = "not")]
	pub staged: bool,

	/// **Is there anything here the member has not opened?** `true` iff this
	/// note, or anything below it, is past what *this member* has read —
	/// judged per note ([`Graph::unread`], [`ReadState`]), because only
	/// opening a note (the editor) is a read, not listing it
	/// (`docs/notes.md`, "What is new for me").
	///
	/// `None` where no member's read state rides the view — a public page, a
	/// shared `chunks/<id>` echo to a room: absent, not `false`, so a client
	/// is never told "read" about a member whose rows were not consulted.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub unread: Option<bool>,

	/// **Where a search matched**, for a row that cannot show it: one line of
	/// the body around the first matched word, `…` where it was cut. Set only
	/// by `/search`, and only for a note that held the words in its body — a
	/// title hit carries none, because the title is the where. Absent on every
	/// other view.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub snippet: Option<String>,
}

/// `skip_serializing_if` wants a predicate over a reference; `bool`'s own
/// `Not` takes it by value.
fn not(v: &bool) -> bool { !v }

impl ChunkView {
	/// Badges this view if the stage is holding a write for it.
	///
	/// Takes the whole set rather than a bool so a caller badging a list
	/// looks the journal up once, and so the call site reads the same in
	/// every view.
	pub fn badge(mut self, staged: &HashSet<chunk::ChunkId>) -> Self {
		self.staged = staged.contains(&self.id);
		self
	}
}

/// The prop a conflict copy carries, naming the chunk it forked from
pub const CONFLICT_OF: &str = "conflict_of";

#[derive(PartialEq, Eq, Clone, Copy)]
pub enum ViewType {
	Edit,
	Notes,
	Well,
	Graph,
}

/// The first ten lines or two hundred characters, whichever ends first — of
/// the *body*: a card, a search row and a notification render without the
/// block ever being in their hands (`docs/notes.md`).
fn value_short(db_chunk: &DBChunk) -> String { excerpt(&db_chunk.body()) }

fn excerpt(text: &str) -> String {
	let mut line = 0;
	let mut chars = 0;
	text
		.chars()
		.take_while(|c| {
			if line >= 10 || chars >= 200 {
				return false;
			};
			if *c == '\n' {
				line += 1;
			};
			chars += 1;
			true
		})
		.collect::<String>()
}

/// A view of one note, read against the snapshot its links and counts
/// come from — no lock held, see `graph`'s module doc.
///
/// The bare tuple carries no member's read state, so `unread` is absent:
/// this is the shape a shared `chunks/<id>` echo and an old call site use.
impl From<(&Graph, &Arc<DBChunk>, &str, ViewType)> for ChunkView {
	fn from(t: (&Graph, &Arc<DBChunk>, &str, ViewType)) -> Self {
		Self::from((t.0, t.1, t.2, t.3, None))
	}
}

/// A view with the reader's read state: every row answers for its own
/// `unread` ([`Graph::unread`]). One `ReadState` is taken per listing and
/// passed by reference to every row.
impl From<(&Graph, &Arc<DBChunk>, &str, ViewType, Option<&ReadState>)> for ChunkView {
	fn from(
		(graph, db_chunk, user, view_type, reads): (
			&Graph,
			&Arc<DBChunk>,
			&str,
			ViewType,
			Option<&ReadState>,
		),
	) -> Self {
		let id = db_chunk.chunk().id;
		let ua: UserAccess = user.into();
		let unread = reads.map(|reads| graph.unread(id, &ua, reads));
		let conflict_of = db_chunk
			.get_prop::<String>(CONFLICT_OF)
			.and_then(|v| v.trim().parse().ok());
		if user == "public" {
			Self {
				id,
				props: Some(Value::Object(Map::from_iter(db_chunk.props()))),
				value: Some(db_chunk.chunk().value.clone()),
				body: Some(db_chunk.body()),
				..Default::default()
			}
		} else {
			match view_type {
				ViewType::Well => Self {
					id,

					props: Some(Value::Object(Map::from_iter(db_chunk.props()))),
					props_dynamic: Some(Value::Object(Map::from_iter(
						graph.props_dynamic(id, &ua),
					))),

					value: Some(value_short(db_chunk)),
					body: Some(value_short(db_chunk)),

					owner: Some(db_chunk.chunk().owner.clone()),
					modified: Some(db_chunk.chunk().modified),
					created: Some(db_chunk.chunk().created),

					parents: Some(graph.parents(id, Some(&ua)).len()),
					children: Some(graph.children(id, Some(&ua)).len()),

					access: db_chunk
						.highest_access(user)
						.filter(|a| a != &Access::Owner),
					value_hash: None,
					conflict_of,
					unread,
					staged: false,
					snippet: None,
				},
				ViewType::Graph => Self {
					id,
					created: Some(db_chunk.chunk().created),

					props: Some(Value::Object(Map::from_iter(db_chunk.props()))),
					props_dynamic: Some(Value::Object(Map::from_iter(
						graph.props_dynamic(id, &ua),
					))),

					parents: Some(graph.parents(id, Some(&ua)).len()),
					children: Some(graph.children(id, Some(&ua)).len()),
					conflict_of,
					unread,
					..Default::default()
				},
				ViewType::Notes => Self {
					id,
					modified: Some(db_chunk.chunk().modified),

					value: Some(value_short(db_chunk)),
					body: Some(value_short(db_chunk)),

					// **The title, the owner, and the shares.** A listing that
					// does not name its rows is not a listing: this row already pays
					// for a `body` excerpt, so it read the note and must hand the card
					// the one string that says what it is called (`props.title`) —
					// and its **owner**, because a card's corner says *whose note
					// this is* (the owner's own face, `web/apps/chunk/comps/faces.js`
					// via `ChunkCard.svelte`). `/notes` is the one grid where notes
					// from different people sit together, so the owner is not
					// optional here the way it is on a well's own cards; it is read
					// off `chunk().owner` exactly as [`ViewType::Well`] reads it.
					// `props.access` rides too — the same **expanded** list a well's
					// row carries (`dbchunk.rs::extract` inserts it only when the
					// block names a share) — because the editor's **share picker**
					// offers every name the rows it is handed mention, and this
					// cached listing is one of them
					// (`apps/chunk/pages/fields.js::row_people` via
					// `FieldEditor.svelte`'s `share_names`). The arm stays cheap:
					// the parents and every other block prop, the folded
					// `props_dynamic` a well needs and the `value_hash` a client
					// would write back are all left out of a list that can hold
					// hundreds of rows. A value whose line 1 is no heading has no
					// fields at all — no title and no shares — and the card draws
					// none.
					owner: Some(db_chunk.chunk().owner.clone()),
					props: {
						let props: Map<String, Value> = db_chunk
							.props()
							.into_iter()
							.filter(|(k, _)| k == "title" || k == "access")
							.collect();
						(!props.is_empty()).then_some(Value::Object(props))
					},

					access: db_chunk
						.highest_access(user)
						.filter(|a| a != &Access::Owner),
					conflict_of,
					unread,
					..Default::default()
				},
				ViewType::Edit => Self {
					id,
					props: Some(Value::Object(Map::from_iter(db_chunk.props()))),
					props_dynamic: Some(Value::Object(Map::from_iter(
						graph.props_dynamic(id, &ua),
					))),
					// The whole body: the editor opens on it. `value` stays out,
					// as it always has — the hash is what says whether the text
					// moved under the writer.
					body: Some(db_chunk.body()),
					value_hash: Some(fnv1a(&db_chunk.chunk().value).to_string()),
					owner: Some(db_chunk.chunk().owner.clone()),
					parents: Some(graph.parents(id, Some(&ua)).len()),
					children: Some(graph.children(id, Some(&ua)).len()),
					modified: Some(db_chunk.chunk().modified),
					created: Some(db_chunk.chunk().created),
					conflict_of,
					unread,
					..Default::default()
				},
			}
		}
	}
}
impl From<(&Graph, &Arc<DBChunk>, &str)> for ChunkView {
	fn from((graph, db_chunk, user): (&Graph, &Arc<DBChunk>, &str)) -> Self {
		Self::from((graph, db_chunk, user, ViewType::Edit, None))
	}
}

/// **One note, on the way out of the house.** Promise 9's *"leaving is
/// trivial, forever"*, at the service door.
///
/// Not a [`ViewType`], because it is not a view an app renders: no `access`
/// badge, no parent/child counts, no `props_dynamic` — none of which mean
/// anything to a family reading a folder in five years. What it does carry is
/// the whole `value`, which every app-facing view either truncates
/// ([`ViewType::Well`], [`ViewType::Notes`]) or omits in favour of a hash
/// ([`ViewType::Edit`]), because a client is expected to ask again. An export
/// has nobody to ask.
#[derive(Serialize, Debug)]
pub struct ChunkExport {
	pub id: chunk::ChunkId,
	pub owner: String,
	pub created: u64,
	pub modified: u64,
	/// The words the family typed, in full and as text — the bar
	/// `exit_readable.rs` holds the CLI export to.
	pub value: String,
	/// The extracted statics (title, refs), so a reader has the same handles
	/// on a note that the app had.
	pub props: Value,
}

impl From<&Arc<DBChunk>> for ChunkExport {
	fn from(db_chunk: &Arc<DBChunk>) -> Self {
		let chunk = db_chunk.chunk();
		Self {
			id: chunk.id,
			owner: chunk.owner.clone(),
			created: chunk.created,
			modified: chunk.modified,
			value: chunk.value.clone(),
			props: Value::Object(Map::from_iter(db_chunk.props())),
		}
	}
}

/**
 * ChunkId is meant for Views
 * It turns a stored note to an Id String
 */
#[derive(Serialize)]
pub struct ChunkId(chunk::ChunkId);
impl From<&Arc<DBChunk>> for ChunkId {
	fn from(db_chunk: &Arc<DBChunk>) -> Self { Self(db_chunk.chunk().id) }
}
/**
 * ChunkValue
 * It turns a stored note to a Value String
 */
#[derive(Serialize)]
pub struct ChunkValue(String);
impl From<&Arc<DBChunk>> for ChunkValue {
	fn from(db_chunk: &Arc<DBChunk>) -> Self { Self(db_chunk.chunk().value.clone()) }
}
pub enum SortType {
	Modified,
	ModifiedDynamic(UserAccess),
}
pub struct ChunkVec(pub Vec<Arc<DBChunk>>);
impl ChunkVec {
	/// Newest first. The dynamic sort reads the graph, so it takes the
	/// snapshot the list came from.
	pub fn sort(&mut self, graph: &Graph, t: SortType) {
		self.0.sort_by_cached_key(|v| {
			-(match &t {
				SortType::Modified => v.chunk().modified,
				SortType::ModifiedDynamic(ua) => graph.modified_dynamic(v.chunk().id, ua),
			} as i64)
		})
	}
}
impl From<Vec<Arc<DBChunk>>> for ChunkVec {
	fn from(v: Vec<Arc<DBChunk>>) -> Self { Self(v) }
}
