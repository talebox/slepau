//! The `tree/` write doors (docs/anchor.md, M3 — "the canonical tree,
//! writable"). `tree/` sits beside `hosts/` in the same two tables with the
//! opposite contract: human-owned, organized by hand. Four doors, all POST,
//! all logged-in, registered bare and `/kurji`-prefixed:
//!
//! - `POST /tree/mkdir` `{parent, name}` — a fresh directory.
//! - `POST /tree/mv` `{id, new_parent, new_name?}` — the O(1) rename the
//!   spine promises: one `children` row moves; a directory's children point
//!   at its id, which didn't change, so none of their rows rewrite.
//! - `POST /tree/rm` `{id}` — **a demotion from views, never a byte
//!   operation**: the entry unlinks, the blobs stay (GC's grace window owns
//!   actual collection). The delete-safety answer is checked first: content
//!   something still claims (a note's image) refuses with the claimants'
//!   names, like `media_delete` explains survivals.
//! - `POST /tree/link` `{parent, name, blake3, mtime?}` — an entry
//!   referencing already-anchored content: hardlink semantics, how the
//!   attic is organized into `tree/` without moving a byte.
//!
//! Every entry-naming field takes an id (a quint) **or** a `/`-separated
//! path under `tree/` (`""` is `tree/` itself) — the path spelling is what
//! lets an offline mount journal ops by name and drain them later.
//!
//! The doors enforce the root contract, not trusting the client: anything
//! that resolves outside `tree/` — `hosts/` above all — refuses. Bodies are
//! small and journal-shaped, the op-log (M0b) records each one, and every
//! door answers the seqs it wrote — which is what makes the fifth door
//! honest:
//!
//! - `POST /tree/undo` `{seq}` (or `{seqs: […]}`) — the history window
//!   (docs/anchor.md, M5): inverts what a journal row did. A `mv` moves
//!   back, a `link`/`mkdir` unlinks, an `rm` re-links the entry the row
//!   carries. Only the row's own actor may undo it; anything a later
//!   change touched refuses and names that change's seq; a batch is
//!   all-or-nothing (rehearsed on a copy before a row moves).

use std::collections::HashSet;

use auth::UserClaims;
use axum::{Extension, Json, extract::State};
use common::{
	client_ip::ClientIp,
	socket::{ResourceMessage, ResourceSender},
	utils::{LockRecover, LockedAtomic, get_secs},
	vreji::log_actor_id,
};
use hyper::StatusCode;
use serde::{Deserialize, Serialize};

use crate::{
	db::{
		DB, blobs as store,
		meta::BlobHash,
		oplog::{Op, OpEntry},
		tree::{EntryId, EntryKind, Pick, Stat, Tree},
	},
	ends::logged_in,
};

fn bad(msg: impl Into<String>) -> (StatusCode, String) {
	(StatusCode::BAD_REQUEST, msg.into())
}

/// What a tree door does once its rows are down: wake the debounced
/// seal, journal the actor, then ping the tree's listeners — in that
/// order. `msg` is the door's own resource message (`"tree"` where the
/// tree itself moved, the witnesses' one for `mv`).
fn tree_committed(
	tx_resource: &ResourceSender,
	ip: ClientIp,
	user: &str,
	name: &'static str,
	id: EntryId,
	msg: ResourceMessage,
) {
	crate::serve::conf().notify_saved();
	log_actor_id(name, ip.0, user, id.inner());
	tx_resource.send(msg).ok();
}

/// The root contract, in one line.
fn wrong_root() -> (StatusCode, String) {
	(
		StatusCode::FORBIDDEN,
		"That's not yours to change — hosts/ is machine-written. Organize at the root: every other folder is yours.".into(),
	)
}

/// `tree/`'s own entry under the root, created the first time a write
/// needs it.
fn tree_base(tree: &mut Tree, user: &str) -> Result<EntryId, (StatusCode, String)> {
	tree
		.ensure_dir(Tree::root(), "tree", user)
		.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))
}

/// An entry named by id or by `/`-path under `tree/` (`""`/`"/"` is the
/// base itself). Paths resolve strictly — every component must exist —
/// which is what makes a journal replay deterministic.
///
/// The id arm is strict (`Proquint::from_quint`, never
/// `Proquint::from_str`, which falls back to a decimal `u64`): a
/// top-level name of digits — a year folder, `tree/2019` — is a *name*,
/// and used to be swallowed here as `EntryId(2019)` and answered 404
/// without the path walk ever being tried (deeper paths like
/// `2019/photo.jpg` worked, which is what made the bare form's refusal
/// accidental).
fn resolve(
	tree: &Tree,
	base: EntryId,
	spec: &str,
) -> Result<EntryId, (StatusCode, String)> {
	if let Ok(id) = EntryId::from_quint(spec) {
		if tree.stat(id).is_some() {
			return Ok(id);
		}
		return Err((StatusCode::NOT_FOUND, "Nothing there.".into()));
	}
	let mut cur = base;
	for comp in spec.split('/').filter(|c| !c.is_empty() && *c != ".") {
		if comp == ".." {
			return Err(bad(format!(
				"'{spec}' isn't a path I can walk — no '..' in it."
			)));
		}
		cur = tree
			.lookup(cur, comp)
			.ok_or((StatusCode::NOT_FOUND, format!("'{spec}' isn't there.")))?;
	}
	Ok(cur)
}

/// The contract check: the resolved entry must live at-or-under `tree/`
/// (`strict` excludes the base itself — it can't be moved or removed).
fn in_tree(
	tree: &Tree,
	base: EntryId,
	id: EntryId,
	strict: bool,
) -> Result<(), (StatusCode, String)> {
	if !tree.is_under(base, id) || (strict && id == base) {
		return Err(wrong_root());
	}
	Ok(())
}

/// Every door's answer: the entry the op touched, and the journal rows the
/// op wrote — what [`undo`] takes to put exactly this change back.
#[derive(Serialize, Deserialize, Debug)]
pub struct Done {
	pub id: EntryId,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub seqs: Vec<u64>,
}

#[derive(Deserialize)]
pub struct MkdirIn {
	parent: String,
	name: String,
}

/// `POST /tree/mkdir` — a fresh directory under `tree/`.
pub async fn mkdir(
	ip: ClientIp,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	State(tx_resource): State<ResourceSender>,
	Json(body): Json<MkdirIn>,
) -> Result<Json<Done>, (StatusCode, String)> {
	logged_in(&user_claims, "organize your files")?;
	let (id, seqs) = {
		let mut db = db.wlock();
		let user = user_claims.user.clone();
		let tree = db.tree_mut();
		let base = tree_base(tree, &user)?;
		let parent = resolve(tree, base, &body.parent)?;
		in_tree(tree, base, parent, false)?;
		let id = tree
			.mkdir(parent, &body.name, &user)
			.map_err(|e| (StatusCode::CONFLICT, e))?;
		let seqs = db.flush_tree(&user);
		(id, seqs)
	};
	tree_committed(
		&tx_resource,
		ip,
		&user_claims.user,
		"media_tree_mkdir",
		id,
		"tree".into(),
	);
	Ok(Json(Done { id, seqs }))
}

#[derive(Deserialize)]
pub struct MvIn {
	id: String,
	new_parent: String,
	#[serde(default)]
	new_name: Option<String>,
}

/// `POST /tree/mv` — move and/or rename: one row, whatever the entry holds.
pub async fn mv(
	ip: ClientIp,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	State(tx_resource): State<ResourceSender>,
	Json(body): Json<MvIn>,
) -> Result<Json<Done>, (StatusCode, String)> {
	logged_in(&user_claims, "organize your files")?;
	let (id, seqs, witnesses) = {
		let mut db = db.wlock();
		let user = user_claims.user.clone();
		let tree = db.tree_mut();
		let base = tree_base(tree, &user)?;
		let id = resolve(tree, base, &body.id)?;
		let new_parent = resolve(tree, base, &body.new_parent)?;
		in_tree(tree, base, id, true)?;
		in_tree(tree, base, new_parent, false)?;
		tree
			.mv(id, new_parent, body.new_name.as_deref())
			.map_err(|e| (StatusCode::CONFLICT, e))?;
		let seqs = db.flush_tree(&user);
		// `tree/` is one shared room, not partitioned per user — every
		// household name that has ever owned a record already sees it, and
		// that's who a hand move is a told *for* (docs/lanli.md, media #7).
		// An anonymous share-link viewer never appears here, and gets nothing.
		let witnesses: HashSet<String> = db.known_users();
		(id, seqs, witnesses)
	};
	tree_committed(
		&tx_resource,
		ip,
		&user_claims.user,
		"media_tree_mv",
		id,
		ResourceMessage::from(("tree", witnesses, &user_claims.user)),
	);
	Ok(Json(Done { id, seqs }))
}

#[derive(Deserialize)]
pub struct RmIn {
	id: String,
}

/// `POST /tree/rm` — the unlink. A demotion from views, never a byte
/// operation; content something still claims refuses with the claimants'
/// names (the delete-safety answer, before acting instead of dangling
/// after).
pub async fn rm(
	ip: ClientIp,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	State(tx_resource): State<ResourceSender>,
	Json(body): Json<RmIn>,
) -> Result<Json<Done>, (StatusCode, String)> {
	logged_in(&user_claims, "organize your files")?;
	let (id, seqs) = {
		let mut db = db.wlock();
		let user = user_claims.user.clone();
		let base = tree_base(db.tree_mut(), &user)?;
		let id = resolve(db.tree(), base, &body.id)?;
		in_tree(db.tree(), base, id, true)?;
		// The delete-safety answer, cheap: does anything claim this content?
		if let Some(b3) = db.tree().stat(id).and_then(|e| e.blob) {
			let claimed = db
				.get_by_hash(&b3)
				.map(|m| m.rlock().id)
				.map(|media_id| db.referenced_by(media_id))
				.unwrap_or_default();
			if !claimed.is_empty() {
				let names: Vec<String> = claimed
					.iter()
					.map(|c| format!("{} {}", c.service, c.id))
					.collect();
				return Err((
					StatusCode::CONFLICT,
					format!("{} still points here — it stays.", names.join(", ")),
				));
			}
		}
		db.tree_mut()
			.rm(id)
			.map_err(|e| (StatusCode::CONFLICT, e))?;
		let seqs = db.flush_tree(&user);
		(id, seqs)
	};
	tree_committed(
		&tx_resource,
		ip,
		&user_claims.user,
		"media_tree_rm",
		id,
		"tree".into(),
	);
	Ok(Json(Done { id, seqs }))
}

#[derive(Deserialize)]
pub struct LinkIn {
	parent: String,
	name: String,
	blake3: BlobHash,
	/// Nanoseconds since epoch, as the source machine says. Optional — the
	/// entry is born now either way.
	#[serde(default)]
	mtime: u64,
}

/// `POST /tree/link` — a name in `tree/` for content already anchored
/// here. The size is the store's own answer, never the caller's.
pub async fn link(
	ip: ClientIp,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	State(tx_resource): State<ResourceSender>,
	Json(body): Json<LinkIn>,
) -> Result<Json<Done>, (StatusCode, String)> {
	logged_in(&user_claims, "organize your files")?;
	let size = std::fs::metadata(store::path(&body.blake3))
		.map(|m| m.len())
		.map_err(|_| bad("Those bytes aren't here yet — send them first."))?;
	let (id, seqs) = {
		let mut db = db.wlock();
		let user = user_claims.user.clone();
		// The manifest those bytes are sealed under, when this box holds a
		// record for them — what a later overwrite moves into the version it
		// displaces (docs/anchor.md, "Rewind is prior pointers").
		let seal = db
			.id_by_hash(&body.blake3)
			.and_then(|id| db.get(id))
			.and_then(|m| m.rlock().meta.pool());
		let tree = db.tree_mut();
		let base = tree_base(tree, &user)?;
		let parent = resolve(tree, base, &body.parent)?;
		in_tree(tree, base, parent, false)?;
		let id = tree
			.link(
				parent,
				&body.name,
				Stat {
					kind: EntryKind::File,
					blob: Some(body.blake3),
					size,
					mtime: body.mtime,
					pool: seal,
				},
				&user,
			)
			.map_err(|e| (StatusCode::CONFLICT, e))?;
		let seqs = db.flush_tree(&user);
		(id, seqs)
	};
	tree_committed(
		&tx_resource,
		ip,
		&user_claims.user,
		"media_tree_link",
		id,
		"tree".into(),
	);
	Ok(Json(Done { id, seqs }))
}

// ── the rewind — a prior version, put back ──────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct RestoreIn {
	/// The entry — the id the mount's `user.talebox.id` badge carries.
	id: String,
	/// Which version, counted back from now (`0`, the newest, is the
	/// default).
	to: Option<usize>,
	/// The version's bytes' address, or the front of it.
	b3: Option<String>,
	/// The newest version displaced at or before this time (seconds).
	at: Option<u64>,
}

/// May this person rewrite the entry where it sits? `tree/` is the shared
/// room — any logged-in hand may organize it; `hosts/` is machine-written,
/// and only its owning account may put a version back. Everything else
/// (the root, `hosts/` itself, a stranger's machine) refuses.
fn rewritable(tree: &Tree, id: EntryId, user: &str) -> Result<(), (StatusCode, String)> {
	if let Some(root) = crate::attic::machine_root_of(tree, id) {
		let mine = tree.stat(root).is_some_and(|e| e.provenance == user);
		return mine.then_some(()).ok_or_else(|| {
			(
				StatusCode::FORBIDDEN,
				"That's another account's machine — its files stay as written.".into(),
			)
		});
	}
	if tree
		.lookup(Tree::root(), "tree")
		.is_some_and(|base| tree.is_under(base, id))
	{
		return Ok(());
	}
	Err((
		StatusCode::FORBIDDEN,
		"A hand writes under tree/ or under one of its own machines.".into(),
	))
}

/// `POST /tree/restore` — **a restore is itself a normal write**
/// (docs/dacru.md §History): the picked version's state becomes the
/// entry's, the state it displaces becomes the newest version, and the
/// write is the restorer's — so an undo of an undo is where you were, and
/// the mount hears the ping like any other edit. Which version is a
/// [`Pick`]: counted back, by the bytes' address (or its front), or by
/// when the state was current.
pub async fn restore(
	ip: ClientIp,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	State(tx_resource): State<ResourceSender>,
	Json(body): Json<RestoreIn>,
) -> Result<Json<Done>, (StatusCode, String)> {
	logged_in(&user_claims, "put a file back")?;
	let (id, seqs) = {
		let mut db = db.wlock();
		let user = user_claims.user.clone();
		let id: EntryId = body
			.id
			.parse()
			.map_err(|_| bad(format!("'{}' isn't an entry id.", body.id)))?;
		let tree = db.tree_mut();
		let kind = tree
			.stat(id)
			.ok_or_else(|| (StatusCode::NOT_FOUND, "Nothing there.".into()))?
			.kind;
		if kind != EntryKind::File {
			return Err(bad("That's a folder — versions are for files."));
		}
		rewritable(tree, id, &user)?;
		let pick = match (&body.b3, body.at) {
			(Some(prefix), _) => Pick::B3(prefix.clone()),
			(None, Some(at)) => Pick::When(at),
			_ => Pick::Back(body.to.unwrap_or(0)),
		};
		let n = tree
			.restore_version(id, &pick, &user, get_secs())
			.map_err(|e| (StatusCode::CONFLICT, e))?;
		log::debug!("tree: {user} restored {id} to version {n}");
		let seqs = db.flush_tree(&user);
		(id, seqs)
	};
	tree_committed(
		&tx_resource,
		ip,
		&user_claims.user,
		"media_tree_restore",
		id,
		"tree".into(),
	);
	Ok(Json(Done { id, seqs }))
}

// ── the undo — the history window, cashed in (docs/anchor.md, M5) ────────

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct UndoIn {
	/// One change…
	seq: Option<u64>,
	/// …or a few — a just-accepted group's ops, in any order.
	seqs: Vec<u64>,
}

/// The undo's answer: what was put back (newest first, the order it
/// happened in), and the journal rows the putting-back itself wrote — an
/// undo is a change like any other, so an undo of an undo works.
#[derive(Serialize, Deserialize, Debug)]
pub struct Undone {
	pub undone: Vec<u64>,
	pub seqs: Vec<u64>,
}

/// Does this op move the entry `id` — the "what touched it since" scan.
fn touches(op: &Op, id: EntryId) -> bool {
	match op {
		Op::TreeMkdir { entry, .. }
		| Op::TreeUpsert { entry, .. }
		| Op::TreeLink { entry, .. } => entry.id == id,
		Op::TreeMv { id: moved, .. } | Op::TreeRm { id: moved, .. } => *moved == id,
		_ => false,
	}
}

/// One journal row, inverted onto `tree`. Pure tree mechanics; the actor
/// gate and the claims check live in the door. `later(id)` names the seq
/// of whatever touched `id` after this row — the polite half of a refusal.
fn invert(
	tree: &mut Tree,
	base: EntryId,
	e: &OpEntry,
	later: &dyn Fn(EntryId) -> Option<u64>,
) -> Result<(), String> {
	let moved_since = |id: EntryId| match later(id) {
		Some(seq) => format!("Change {seq} touched that since — put it back first."),
		None => "It isn't where that change left it anymore.".into(),
	};
	let in_tree = |tree: &Tree, id: EntryId| tree.is_under(base, id) && id != base;
	match &e.op.op {
		Op::TreeMkdir {
			entry,
			parent,
			name,
		}
		| Op::TreeLink {
			entry,
			parent,
			name,
		} => {
			if tree.lookup(*parent, name) != Some(entry.id) {
				return Err(moved_since(entry.id));
			}
			if !in_tree(tree, entry.id) {
				return Err("That's the attic's own record — it stays as written.".into());
			}
			tree.rm(entry.id).map(|_| ())
		},
		Op::TreeMv {
			id,
			from_parent,
			from_name,
			parent,
			name,
		} => {
			if tree.lookup(*parent, name) != Some(*id) {
				return Err(moved_since(*id));
			}
			if !in_tree(tree, *id) || !tree.is_under(base, *from_parent) {
				return Err("That's the attic's own record — it stays as written.".into());
			}
			tree.mv(*id, *from_parent, Some(from_name))
		},
		Op::TreeRm {
			id,
			parent,
			name,
			entry,
		} => {
			let Some(entry) = entry else {
				return Err("That removal is from before I kept enough to rebuild it.".into());
			};
			if !tree.is_under(base, *parent) {
				return Err("That's the attic's own record — it stays as written.".into());
			}
			if tree.stat(*id).is_some() {
				return Err(moved_since(*id));
			}
			// The re-link points at bytes a read can still produce — the
			// door checked before rehearsing (`undo`), with the same
			// question a read asks (`blobs::fare`): the store, this box's
			// pool (a read re-materializes from it), or a holder the record
			// names. Only `Missing` refuses. GC's grace
			// (`def::orphan_sweep`, `MEDIA_HISTORY_WINDOW_SECS`) is ≥ the
			// history window, so a sweep can't have taken them; a
			// last-owner delete can, and is what the check catches.
			tree.restore(entry.clone(), *parent, name)
		},
		Op::TreeUpsert { .. } => {
			Err("That's the machine's own write — nothing to put back by hand.".into())
		},
		_ => Err("That kind of change doesn't undo.".into()),
	}
}

/// **Can a read still produce these bytes?** The same decision a read
/// makes ([`blobs::fare`]): the store first, then this box's pool (the
/// record's sealed manifest, which a read re-materializes), then a holder
/// the record names. `false` is [`blobs::Fare::Missing`] — nobody this box
/// can name has them — the one answer a re-link must not paper over
/// (docs/anchor.md: a name never returns at nothing).
///
/// **Every record that names the hash, not the index's first row** —
/// [`DB::evictable`]'s walk, for the same reason: history's twins each
/// carry their own address and id, and a read of any one of them answers
/// from its own record. The store's copy answers for all of them; the
/// index's row alone must not stand in for the rest, or a twin that never
/// learned the address would refuse a re-link a read of its sibling
/// serves. A walk that couldn't read every record still counts the holders
/// it saw; one that saw none stays `false`, which is the refusing
/// direction.
///
/// A tree entry whose blob has no record has nothing but the store to
/// answer for it; the ids below only ever feed a holder URL, and a missing
/// address already ruled that out.
fn bytes_reachable(db: &DB, pool: Option<&'static pool::Pool>, b3: &BlobHash) -> bool {
	use common::node::Plane;
	let path = store::path(b3);
	if path.exists() {
		return true;
	}
	let plane = Plane::current();
	let doc = plane.and_then(|p| p.doc());
	let me = plane.and_then(|p| p.fed()).and_then(|fed| fed.me());
	let down = plane.and_then(|p| p.live_peers());
	let mut reachable = false;
	if let Err(e) = db.for_each_record(|media| {
		if reachable {
			return;
		}
		if media.meta.b3().as_ref() != Some(b3) {
			return;
		}
		let ask = store::Ask {
			local: &path,
			b3: Some(b3),
			address: media.meta.pool(),
			pool,
			doc: doc.as_deref(),
			me: me.as_deref(),
			down: down.as_deref(),
			id: media.id,
			query: None,
		};
		reachable = store::fare(&ask) != store::Fare::Missing;
	}) {
		log::error!("Couldn't look for every holder of a blob ({e}).");
	}
	reachable
}

/// `POST /tree/undo` `{seq}` / `{seqs: […]}` — puts journaled changes
/// back. Only the change's own actor may undo it; a batch is rehearsed on
/// a copy of the tree first, so a refusal half-way leaves nothing moved.
pub async fn undo(
	ip: ClientIp,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	State(tx_resource): State<ResourceSender>,
	State(pool): State<Option<&'static pool::Pool>>,
	Json(body): Json<UndoIn>,
) -> Result<Json<Undone>, (StatusCode, String)> {
	logged_in(&user_claims, "organize your files")?;
	let mut wanted = body.seqs;
	wanted.extend(body.seq);
	wanted.sort_unstable();
	wanted.dedup();
	if wanted.is_empty() {
		return Err(bad("Say which changes to put back — their seq numbers."));
	}
	let (undone, seqs) = {
		let mut db = db.wlock();
		let user = user_claims.user.clone();

		// Read every row first — the window may have let one go
		let mut entries: Vec<OpEntry> = {
			let Some(spine) = db.spine() else {
				return Err(bad("This box keeps no history — nothing to put back."));
			};
			wanted
				.iter()
				.map(|&seq| {
					spine
						.oplog_since(seq.saturating_sub(1), 1)
						.into_iter()
						.find(|e| e.seq == seq)
						.ok_or((
							StatusCode::NOT_FOUND,
							format!("Change {seq} is past what I remember."),
						))
				})
				.collect::<Result<_, _>>()?
		};
		for e in &entries {
			if e.actor != user {
				let whose = if e.actor.is_empty() {
					"the machine's".into()
				} else {
					format!("{}'s", e.actor)
				};
				return Err((
					StatusCode::FORBIDDEN,
					format!(
						"Change {} was {whose} to make — and theirs to unmake.",
						e.seq
					),
				));
			}
		}
		// Newest first: a batch unwinds like a stack
		entries.sort_by_key(|a| std::cmp::Reverse(a.seq));

		let base = db
			.tree()
			.lookup(Tree::root(), "tree")
			.ok_or_else(|| bad("Nothing under tree/ to put back."))?;

		// tree/'s own implicit birth rides the first write's flush, so its
		// seq lands in that door's answer — nobody means to unmake it.
		// Skipped, not refused, or every "undo everything I just did" that
		// happened to be the first write ever would refuse whole.
		entries
			.retain(|e| !matches!(&e.op.op, Op::TreeMkdir { entry, .. } if entry.id == base));

		// The claims check, up front: an inversion that unlinks content
		// something still points at refuses with the claimants' names, like
		// `rm` itself would
		for e in &entries {
			let linked = match &e.op.op {
				Op::TreeLink { entry, .. } => entry.blob,
				_ => None,
			};
			if let Some(b3) = linked {
				let claimed = db
					.get_by_hash(&b3)
					.map(|m| m.rlock().id)
					.map(|media_id| db.referenced_by(media_id))
					.unwrap_or_default();
				if !claimed.is_empty() {
					let names: Vec<String> = claimed
						.iter()
						.map(|c| format!("{} {}", c.service, c.id))
						.collect();
					return Err((
						StatusCode::CONFLICT,
						format!("{} still points here — it stays.", names.join(", ")),
					));
				}
			}
		}

		// The anchor's other invariant (docs/anchor.md): a record's tree
		// names return only with its bytes. A last-owner delete unfiles its
		// record's `tree/` names as journaled removals (`DB::unfile`) — and
		// takes the bytes; putting such a name back before a read could
		// produce them again would be a name at nothing, through the delete
		// door. The question is a read's own ([`blobs::fare`]): the store,
		// this box's pool (a read re-materializes), or a holder the record
		// names. `Missing` refuses; a re-upload heals it.
		for e in &entries {
			if let Op::TreeRm {
				entry: Some(entry), ..
			} = &e.op.op
				&& let Some(b3) = entry.blob
				&& !bytes_reachable(&db, pool, &b3)
			{
				return Err((
					StatusCode::CONFLICT,
					format!(
						"Change {}: its bytes aren't anywhere I can reach — bring the file back first.",
						e.seq
					),
				));
			}
		}

		// The rehearsal: every inversion on a copy, all-or-nothing
		{
			let spine = db.spine().expect("checked above");
			let mut trial = db.tree().clone();
			for e in &entries {
				let after = e.seq;
				let later = |id: EntryId| {
					spine
						.oplog_since(after, usize::MAX)
						.into_iter()
						.find(|l| touches(&l.op.op, id))
						.map(|l| l.seq)
				};
				invert(&mut trial, base, e, &later)
					.map_err(|why| (StatusCode::CONFLICT, format!("Change {}: {why}", e.seq)))?;
			}
		}

		// For real — the rehearsal proved every step, so a refusal here is a
		// bug, not a request problem
		let none = |_: EntryId| -> Option<u64> { None };
		for e in &entries {
			invert(db.tree_mut(), base, e, &none).map_err(|why| {
				(
					StatusCode::INTERNAL_SERVER_ERROR,
					format!("The rehearsal missed something: {why}"),
				)
			})?;
		}
		let seqs = db.flush_tree(&user);
		(entries.iter().map(|e| e.seq).collect::<Vec<_>>(), seqs)
	};
	crate::serve::conf().notify_saved();
	for seq in &undone {
		log_actor_id("media_tree_undo", ip.0, &user_claims.user, *seq);
	}
	tx_resource.send("tree".into()).ok();
	Ok(Json(Undone { undone, seqs }))
}

#[cfg(test)]
mod tests {
	// The household's guard is a process-global lock and it is held across
	// the awaits below on purpose: it is what serializes these async tests
	// against each other. Dropping it before the await — what the lint asks —
	// is what would let two of them race over one fixture's worth of facts.
	#![allow(
		clippy::await_holding_lock,
		reason = "the fixture's process-global guard is the test isolation; holding it across the await is the point"
	)]
	use std::{
		fs,
		net::{IpAddr, Ipv4Addr},
		sync::{Arc, RwLock},
	};

	use kurji::MEDIA_FOLDER;
	use serde_json::{Value, json};

	use super::*;
	use crate::db::Media;

	fn test_ip() -> ClientIp { ClientIp(IpAddr::V4(Ipv4Addr::LOCALHOST)) }

	fn user(name: &str) -> UserClaims {
		UserClaims {
			user: name.into(),
			..Default::default()
		}
	}

	fn new_db() -> LockedAtomic<DB> {
		crate::test_env::init();
		crate::test_env::log_db();
		Arc::new(RwLock::new(DB::default()))
	}

	fn resource_tx() -> ResourceSender { tokio::sync::broadcast::channel(8).0 }

	/// Lands `data` in the store directly, like a finished ingest did.
	fn land(data: &[u8]) -> BlobHash {
		let b3 = BlobHash::from(blake3::hash(data));
		let temp =
			std::path::Path::new(MEDIA_FOLDER.as_str()).join(format!("{}.part", b3.hex()));
		fs::create_dir_all(temp.parent().unwrap()).unwrap();
		fs::write(&temp, data).unwrap();
		store::settle(&store::land(&temp, &b3).unwrap()).unwrap();
		b3
	}

	async fn call(
		db: &LockedAtomic<DB>,
		as_user: &str,
		door: &str,
		body: Value,
	) -> Result<EntryId, (StatusCode, String)> {
		call_done(db, as_user, door, body).await.map(|d| d.id)
	}

	/// [`call`], answering the whole [`Done`] — the undo tests read `seqs`.
	async fn call_done(
		db: &LockedAtomic<DB>,
		as_user: &str,
		door: &str,
		body: Value,
	) -> Result<Done, (StatusCode, String)> {
		let ext = (
			test_ip(),
			State(db.clone()),
			Extension(user(as_user)),
			State(resource_tx()),
		);
		let done = match door {
			"mkdir" => {
				mkdir(
					ext.0,
					ext.1,
					ext.2,
					ext.3,
					Json(serde_json::from_value(body).unwrap()),
				)
				.await
			},
			"mv" => {
				mv(
					ext.0,
					ext.1,
					ext.2,
					ext.3,
					Json(serde_json::from_value(body).unwrap()),
				)
				.await
			},
			"rm" => {
				rm(
					ext.0,
					ext.1,
					ext.2,
					ext.3,
					Json(serde_json::from_value(body).unwrap()),
				)
				.await
			},
			"link" => {
				link(
					ext.0,
					ext.1,
					ext.2,
					ext.3,
					Json(serde_json::from_value(body).unwrap()),
				)
				.await
			},
			_ => unreachable!(),
		};
		done.map(|Json(d)| d)
	}

	async fn undo_call(
		db: &LockedAtomic<DB>,
		as_user: &str,
		body: Value,
	) -> Result<Undone, (StatusCode, String)> {
		undo(
			test_ip(),
			State(db.clone()),
			Extension(user(as_user)),
			State(resource_tx()),
			State(None),
			Json(serde_json::from_value(body).unwrap()),
		)
		.await
		.map(|Json(d)| d)
	}

	async fn undo_call_pooled(
		db: &LockedAtomic<DB>,
		pool: &'static pool::Pool,
		as_user: &str,
		body: Value,
	) -> Result<Undone, (StatusCode, String)> {
		undo(
			test_ip(),
			State(db.clone()),
			Extension(user(as_user)),
			State(resource_tx()),
			State(Some(pool)),
			Json(serde_json::from_value(body).unwrap()),
		)
		.await
		.map(|Json(d)| d)
	}

	/// A DB with a spine, so the doors journal and the undo has a log to
	/// read. The guard keeps the redb file alive for the test's length.
	fn spined(test: &str) -> (LockedAtomic<DB>, crate::test_env::TmpDir) {
		crate::test_env::init();
		crate::test_env::log_db();
		let dir = crate::test_env::TmpDir::new("canon_undo", test);
		let mut db = DB::default();
		let spine = crate::db::spine::Spine::open(&dir.join("spine.redb")).unwrap();
		crate::db::spine::adopt(&mut db, spine);
		(Arc::new(RwLock::new(db)), dir)
	}

	#[tokio::test]
	async fn the_doors_need_a_login() {
		let db = new_db();
		for (door, body) in [
			("mkdir", json!({"parent": "", "name": "x"})),
			("mv", json!({"id": "x", "new_parent": ""})),
			("rm", json!({"id": "x"})),
			(
				"link",
				json!({"parent": "", "name": "x", "blake3": BlobHash::from(blake3::hash(b"x"))}),
			),
		] {
			let err = call(&db, "public", door, body).await.unwrap_err();
			assert_eq!(err.0, StatusCode::FORBIDDEN, "{door}");
		}
	}

	#[tokio::test]
	async fn the_root_contract_holds_hosts_refuses_tree_accepts() {
		let db = new_db();
		// A hosts/ provenance tree, the way an ingest journals one
		let (host_dir, host_file) = {
			let mut db = db.wlock();
			let tree = db.tree_mut();
			let dir = tree
				.ensure_path(Tree::root(), ["hosts", "laptop", "docs"], "anna")
				.unwrap();
			let (file, _) = tree
				.upsert(
					dir,
					"a.txt",
					Stat {
						kind: EntryKind::File,
						blob: None,
						size: 3,
						mtime: 1,
						pool: None,
					},
					"anna",
				)
				.unwrap();
			(dir, file)
		};

		// tree/ accepts the whole verb set
		let d = call(
			&db,
			"anna",
			"mkdir",
			json!({"parent": "", "name": "projects"}),
		)
		.await
		.expect("tree/ is writable");
		let deep = call(
			&db,
			"anna",
			"mkdir",
			json!({"parent": d.to_quint(), "name": "old"}),
		)
		.await
		.unwrap();
		call(
			&db,
			"anna",
			"mv",
			json!({"id": deep.to_quint(), "new_parent": "", "new_name": "archive"}),
		)
		.await
		.expect("a path or an id, either spelling moves");
		call(&db, "anna", "rm", json!({"id": "archive"}))
			.await
			.expect("an empty dir unlinks");

		// hosts/ refuses every one of them — the door holds the contract,
		// whatever the client says
		for (door, body) in [
			(
				"mkdir",
				json!({"parent": host_dir.to_quint(), "name": "sneaky"}),
			),
			("mv", json!({"id": host_file.to_quint(), "new_parent": ""})),
			(
				"mv",
				json!({"id": d.to_quint(), "new_parent": host_dir.to_quint()}),
			),
			("rm", json!({"id": host_file.to_quint()})),
			(
				"link",
				json!({"parent": host_dir.to_quint(), "name": "x", "blake3": land(b"contract bytes")}),
			),
		] {
			let err = call(&db, "anna", door, body).await.unwrap_err();
			assert_eq!(err.0, StatusCode::FORBIDDEN, "{door} into hosts/");
		}
		// …and hosts/ itself can't be moved or removed
		let hosts = db.rlock().tree().lookup(Tree::root(), "hosts").unwrap();
		let err = call(
			&db,
			"anna",
			"mv",
			json!({"id": hosts.to_quint(), "new_parent": ""}),
		)
		.await
		.unwrap_err();
		assert_eq!(err.0, StatusCode::FORBIDDEN);
	}

	#[tokio::test]
	async fn link_names_anchored_content_and_rm_is_a_demotion() {
		let db = new_db();
		let data = b"the bytes stay where they are";
		let b3 = land(data);

		// Link refuses content that isn't anchored
		let ghost = BlobHash::from(blake3::hash(b"never sent"));
		let err = call(
			&db,
			"anna",
			"link",
			json!({"parent": "", "name": "ghost.txt", "blake3": ghost}),
		)
		.await
		.unwrap_err();
		assert_eq!(err.0, StatusCode::BAD_REQUEST);

		// …and takes what is, size from the store's own answer
		let id = call(
			&db,
			"anna",
			"link",
			json!({"parent": "", "name": "kept.txt", "blake3": b3, "mtime": 7}),
		)
		.await
		.unwrap();
		{
			let db = db.rlock();
			let entry = db.tree().stat(id).unwrap();
			assert_eq!(entry.blob, Some(b3));
			assert_eq!(entry.size, data.len() as u64);
			assert_eq!(entry.mtime, 7);
		}
		// A second name over the same content is a second entry, no copy
		let twin = call(
			&db,
			"anna",
			"link",
			json!({"parent": "", "name": "same-bytes.txt", "blake3": b3}),
		)
		.await
		.unwrap();
		assert_ne!(id, twin);

		// rm unlinks the entry; the blob file never moves — GC's grace
		// window owns actual collection
		call(&db, "anna", "rm", json!({"id": "kept.txt"}))
			.await
			.unwrap();
		assert!(db.rlock().tree().stat(id).is_none());
		assert!(
			store::path(&b3).exists(),
			"rm is a demotion from views, never a byte operation"
		);
		// rm-then-recreate: the name is free again
		call(
			&db,
			"anna",
			"link",
			json!({"parent": "", "name": "kept.txt", "blake3": b3}),
		)
		.await
		.unwrap();
	}

	#[tokio::test]
	async fn rm_answers_delete_safety_with_names() {
		let db = new_db();
		let data = b"an image a note embeds";
		let b3 = land(data);
		// The content has a record (dedup's owner table) and a claim on it
		let media_id = {
			let mut w = db.wlock();
			let id = w.new_id().unwrap();
			let mut meta = crate::db::meta::FileMeta::from(&data.to_vec());
			meta.set_b3(b3);
			w.add(
				Media {
					id,
					counted: false,
					meta,
					..Default::default()
				},
				"anna".into(),
			);
			w.reconcile_claims(
				"chunk",
				[("babab_dabab".to_string(), [id].into())].into(),
				false,
			);
			id
		};
		let entry = call(
			&db,
			"anna",
			"link",
			json!({"parent": "", "name": "embedded.png", "blake3": b3}),
		)
		.await
		.unwrap();

		// The refusal names who still points here, before acting
		let err = call(&db, "anna", "rm", json!({"id": entry.to_quint()}))
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::CONFLICT);
		assert!(err.1.contains("chunk babab_dabab"), "{}", err.1);

		// The claim released, the same rm goes through
		db.wlock().reconcile_claims(
			"chunk",
			[("babab_dabab".to_string(), [].into())].into(),
			false,
		);
		assert!(db.rlock().referenced_by(media_id).is_empty());
		call(&db, "anna", "rm", json!({"id": entry.to_quint()}))
			.await
			.unwrap();
	}

	#[tokio::test]
	async fn mv_keeps_children_in_place() {
		let db = new_db();
		let dir = call(
			&db,
			"anna",
			"mkdir",
			json!({"parent": "", "name": "photos"}),
		)
		.await
		.unwrap();
		let b3 = land(b"one photo");
		let child = call(
			&db,
			"anna",
			"link",
			json!({"parent": "photos", "name": "img.jpg", "blake3": b3}),
		)
		.await
		.unwrap();

		call(
			&db,
			"anna",
			"mv",
			json!({"id": "photos", "new_parent": "", "new_name": "pictures"}),
		)
		.await
		.unwrap();
		let db = db.rlock();
		let tree = db.tree();
		// Same dir id, same child id, same edge under it: nothing rewrote
		let base = tree.lookup(Tree::root(), "tree").unwrap();
		assert_eq!(tree.lookup(base, "pictures"), Some(dir));
		assert_eq!(tree.lookup(dir, "img.jpg"), Some(child));
	}

	/// A top-level name of digits is a *name*, not an entry id: a year
	/// folder like `tree/2019` must be filed into, renamed and removed by
	/// the path walk. `resolve` tried `Proquint::from_str` first, whose
	/// decimal fallback turned "2019" into `EntryId(2019)`, found nothing
	/// and answered 404 — while a deeper path (`2019/photo.jpg`) walked
	/// fine, which is what made the bare form's refusal accidental.
	#[tokio::test]
	async fn an_all_digit_top_level_name_is_a_path_not_an_id() {
		let db = new_db();
		let b3 = land(b"a photo in the year folder");

		// Filed into…
		let folder = call(&db, "anna", "mkdir", json!({"parent": "", "name": "2019"}))
			.await
			.expect("2019 is a name");
		let child = call(
			&db,
			"anna",
			"link",
			json!({"parent": "2019", "name": "photo.jpg", "blake3": b3}),
		)
		.await
		.expect("2019 is a path a link is filed under");

		// …removed by its own name…
		call(&db, "anna", "rm", json!({"id": child.to_quint()}))
			.await
			.unwrap();
		call(&db, "anna", "rm", json!({"id": "2019"}))
			.await
			.expect("2019 is a path a folder is removed by");
		assert!(db.rlock().tree().stat(folder).is_none());

		// …and renamed
		let again = call(&db, "anna", "mkdir", json!({"parent": "", "name": "2019"}))
			.await
			.unwrap();
		let renamed = call(
			&db,
			"anna",
			"mv",
			json!({"id": "2019", "new_parent": "", "new_name": "2020"}),
		)
		.await
		.expect("2019 is a path a folder is renamed by");
		assert_eq!(renamed, again);
		let db = db.rlock();
		let tree = db.tree();
		let base = tree.lookup(Tree::root(), "tree").unwrap();
		assert_eq!(tree.lookup(base, "2020"), Some(again));
	}

	/// media #7 — a hand move is a told, and a told has an author: the
	/// mover rides the ping so lanli can credit it. `tree/` is one shared
	/// room, so scoping means "every household name that could already see
	/// it" — never an anonymous share-link reader.
	#[tokio::test]
	async fn a_move_names_its_mover_and_reaches_only_who_could_already_see_it() {
		let db = new_db();
		{
			let mut w = db.wlock();
			let id = w.new_id().unwrap();
			w.add(
				Media {
					id,
					name: "keepsake.jpg".into(),
					meta: crate::db::meta::FileMeta::from(&b"keepsake".to_vec()),
					..Default::default()
				},
				"anna".into(),
			);
			let id = w.new_id().unwrap();
			w.add(
				Media {
					id,
					name: "album.jpg".into(),
					meta: crate::db::meta::FileMeta::from(&b"album".to_vec()),
					..Default::default()
				},
				"bob".into(),
			);
		}
		let a = call(&db, "anna", "mkdir", json!({"parent": "", "name": "a"}))
			.await
			.unwrap();
		let b = call(&db, "anna", "mkdir", json!({"parent": "", "name": "b"}))
			.await
			.unwrap();

		let (tx, mut rx) = tokio::sync::broadcast::channel(8);
		let _ = mv(
			test_ip(),
			State(db.clone()),
			Extension(user("anna")),
			State(tx),
			Json(MvIn {
				id: a.to_quint(),
				new_parent: b.to_quint(),
				new_name: None,
			}),
		)
		.await
		.unwrap();

		let msg = rx.try_recv().expect("the move pings");
		assert_eq!(msg.message.resource, "tree");
		let mover: String =
			serde_json::from_str(msg.message.value.as_deref().unwrap()).unwrap();
		assert_eq!(
			mover, "anna",
			"the ping names who moved it — a told's author"
		);
		let witnesses = msg.users.expect("scoped, not a bare broadcast");
		assert!(
			witnesses.contains("anna") && witnesses.contains("bob"),
			"household names who could already see the tree get the ping: {witnesses:?}"
		);
		assert!(
			!witnesses.contains("public"),
			"an anonymous reader gets nothing"
		);
	}

	#[tokio::test]
	async fn a_name_collision_refuses_with_a_conflict() {
		let db = new_db();
		call(&db, "anna", "mkdir", json!({"parent": "", "name": "a"}))
			.await
			.unwrap();
		let b = call(&db, "anna", "mkdir", json!({"parent": "", "name": "b"}))
			.await
			.unwrap();
		let err = call(&db, "anna", "mkdir", json!({"parent": "", "name": "a"}))
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::CONFLICT);
		let err = call(
			&db,
			"anna",
			"mv",
			json!({"id": "b", "new_parent": "", "new_name": "a"}),
		)
		.await
		.unwrap_err();
		assert_eq!(err.0, StatusCode::CONFLICT);
		// …and a folder can't move into itself
		let err = call(
			&db,
			"anna",
			"mv",
			json!({"id": "b", "new_parent": b.to_quint()}),
		)
		.await
		.unwrap_err();
		assert_eq!(err.0, StatusCode::CONFLICT);
	}

	// ── the undo ──────────────────────────────────────────────────────────────

	#[tokio::test]
	async fn undo_inverts_every_human_op_kind() {
		let (db, _dir) = spined("inverts");
		let lookup = |db: &LockedAtomic<DB>, path: &[&str]| -> Option<EntryId> {
			let db = db.rlock();
			let tree = db.tree();
			let mut cur = tree.lookup(Tree::root(), "tree")?;
			for name in path {
				cur = tree.lookup(cur, name)?;
			}
			Some(cur)
		};

		// mkdir — the very first write, so its answer also carries tree/'s
		// own birth; the undo must skip that row, not choke on it
		let made = call_done(
			&db,
			"anna",
			"mkdir",
			json!({"parent": "", "name": "photos"}),
		)
		.await
		.unwrap();
		assert!(!made.seqs.is_empty(), "a journaled door answers its seqs");

		// link — a name for anchored bytes
		let b3 = land(b"a lake, at dusk");
		let linked = call_done(
			&db,
			"anna",
			"link",
			json!({"parent": "photos", "name": "lake.jpg", "blake3": b3}),
		)
		.await
		.unwrap();
		let file = linked.id;

		// mv — then undo it: back at the old slot, same id
		let moved = call_done(
			&db,
			"anna",
			"mv",
			json!({"id": "photos/lake.jpg", "new_parent": "", "new_name": "misplaced.jpg"}),
		)
		.await
		.unwrap();
		assert_eq!(lookup(&db, &["misplaced.jpg"]), Some(file));
		let put_back = undo_call(&db, "anna", json!({"seqs": moved.seqs}))
			.await
			.unwrap();
		assert_eq!(put_back.undone, moved.seqs);
		assert!(
			!put_back.seqs.is_empty(),
			"an undo is a journaled change too"
		);
		assert_eq!(lookup(&db, &["photos", "lake.jpg"]), Some(file));
		assert_eq!(lookup(&db, &["misplaced.jpg"]), None);

		// rm — then undo it: the entry is back, id, blob and all, and the
		// bytes never moved (rm was a demotion, never a byte operation)
		let removed = call_done(&db, "anna", "rm", json!({"id": "photos/lake.jpg"}))
			.await
			.unwrap();
		assert_eq!(lookup(&db, &["photos", "lake.jpg"]), None);
		assert!(store::path(&b3).exists(), "the blobs stay");
		undo_call(&db, "anna", json!({"seq": removed.seqs[0]}))
			.await
			.unwrap();
		assert_eq!(lookup(&db, &["photos", "lake.jpg"]), Some(file));
		assert_eq!(
			db.rlock().tree().stat(file).and_then(|e| e.blob),
			Some(b3),
			"the re-linked entry names the same content"
		);

		// link — undone: the name is gone again, the bytes still aren't
		undo_call(&db, "anna", json!({"seqs": linked.seqs}))
			.await
			.unwrap();
		assert_eq!(lookup(&db, &["photos", "lake.jpg"]), None);
		assert!(store::path(&b3).exists());

		// mkdir — undone last, now that the folder is empty again. The
		// tree/-birth row rides along and is skipped, not refused.
		let put_back = undo_call(&db, "anna", json!({"seqs": made.seqs}))
			.await
			.unwrap();
		assert_eq!(lookup(&db, &["photos"]), None);
		assert!(
			lookup(&db, &[]).is_some(),
			"tree/ itself stays — its implicit birth isn't anyone's to unmake"
		);
		assert_eq!(put_back.undone.len(), 1, "the birth row was skipped");
	}

	/// The anchor's invariant through the delete door: a last-owner delete
	/// unfiles its record's `tree/` names *and* takes the bytes, so the
	/// journaled removals it leaves must not undo into a name at nothing.
	/// Refused until the bytes are back; then the name returns with them.
	#[tokio::test]
	async fn undoing_the_unfiling_of_a_deleted_record_refuses_until_its_bytes_are_back() {
		let (db, _dir) = spined("unfiled");
		let data = b"a photo anna deleted";
		let b3 = land(data);
		let record = |db: &LockedAtomic<DB>, id: u64| {
			let mut meta = crate::db::meta::FileMeta::from(&data.to_vec());
			meta._type = "image/png".into();
			db.wlock()
				.add(
					crate::db::Media {
						id: id.into(),
						meta,
						..Default::default()
					},
					"anna".into(),
				)
				.rlock()
				.id
		};
		let id = record(&db, 1);
		let file = call(
			&db,
			"anna",
			"link",
			json!({"parent": "", "name": "photo.jpg", "blake3": b3}),
		)
		.await
		.unwrap();

		// The delete door: record, bytes and the tree/ name all go
		let (tx, _rx) = tokio::sync::broadcast::channel(4);
		let deleted = crate::ends::media_delete(
			axum::extract::Path(id),
			test_ip(),
			Extension(user("anna")),
			State(db.clone()),
			State(tx),
			State(None),
		)
		.await;
		assert!(deleted.is_ok());
		assert!(!store::path(&b3).exists(), "the bytes went");
		assert!(db.rlock().tree().stat(file).is_none(), "unfiled");
		let seq = db
			.rlock()
			.spine()
			.unwrap()
			.oplog_since(0, usize::MAX)
			.into_iter()
			.find(|e| matches!(&e.op.op, Op::TreeRm { id, .. } if *id == file))
			.map(|e| e.seq)
			.expect("the unfiling is journaled as a removal");

		let err = undo_call(&db, "anna", json!({"seq": seq}))
			.await
			.expect_err("a name at nothing");
		assert_eq!(err.0, StatusCode::CONFLICT);
		assert!(err.1.contains("bytes"), "{}", err.1);
		assert!(db.rlock().tree().stat(file).is_none());

		// The bytes come back (a re-upload births their record); the name follows
		assert_eq!(land(data), b3);
		record(&db, 2);
		undo_call(&db, "anna", json!({"seq": seq})).await.unwrap();
		assert_eq!(
			db.rlock().tree().stat(file).and_then(|e| e.blob),
			Some(b3),
			"the name is back, on the same bytes"
		);
	}

	/// **The pool answers where the store's copy went.** S2 gave a record
	/// two more ways to answer for its bytes — this box's sealed manifest,
	/// a holder — and S3 retires the fanout as the truth: the undo's
	/// re-link asks the question a read asks ([`blobs::fare`]), so a copy
	/// the store lost but the pool holds is not a name at nothing.
	#[tokio::test]
	async fn an_undo_relinks_when_the_pool_holds_what_the_store_lost() {
		let (db, dir) = spined("undo_pool");
		let pool: &'static pool::Pool = Box::leak(Box::new(
			pool::Pool::open_at(
				dir.join("pool"),
				&dir.join("keys/family.k"),
				&dir.join("keys/node.k"),
			)
			.unwrap(),
		));
		let data: Vec<u8> = vec![4, 2, 0, 2, 6];
		let b3 = BlobHash::from(blake3::hash(&data));
		// The spool is sealed the way a batch door seals one (S1)…
		let spool = std::path::Path::new(kurji::MEDIA_FOLDER.as_str()).join("undo_pool.part");
		fs::write(&spool, &data).unwrap();
		let (address, _) = store::seal_spool(pool, &spool).unwrap();
		fs::remove_file(&spool).unwrap();

		// …the bytes land in the store (the ingest did), and a record
		// carries their b3 and the sealed address.
		assert_eq!(land(&data), b3);
		{
			let mut db = db.wlock();
			let mut meta = crate::db::meta::FileMeta::from(&data);
			meta.set_b3(b3);
			meta.set_pool(address);
			db.add(
				Media {
					id: 1u64.into(),
					meta,
					..Default::default()
				},
				"anna".into(),
			);
		}
		let linked = call_done(
			&db,
			"anna",
			"link",
			json!({"parent": "", "name": "p.jpg", "blake3": b3}),
		)
		.await
		.unwrap();
		let removed = call_done(&db, "anna", "rm", json!({"id": "p.jpg"}))
			.await
			.unwrap();

		// The store's copy goes; the pool's manifest stays, and a read can
		// reassemble from it — so the name is not at nothing.
		fs::remove_file(store::path(&b3)).unwrap();
		assert!(!store::path(&b3).exists());
		undo_call_pooled(&db, pool, "anna", json!({"seq": removed.seqs[0]}))
			.await
			.expect("the pool can answer");
		assert_eq!(
			db.rlock().tree().stat(linked.id).and_then(|e| e.blob),
			Some(b3),
			"the name is back on bytes a read can produce"
		);
	}

	/// **A restore is a normal write through the door** (docs/dacru.md
	/// §History): the picked version is current again, the state it displaced
	/// is the newest version, the entry's provenance names the restorer —
	/// and a machine tree is only its owner's to put back.
	#[tokio::test]
	async fn the_restore_door_puts_a_version_back_as_the_restorers_write() {
		let (db, _dir) = spined("rewind_door");
		let one: BlobHash = blake3::hash(b"one").into();
		let two: BlobHash = blake3::hash(b"two").into();
		let three: BlobHash = blake3::hash(b"three").into();
		let file = |blob, size, mtime| Stat {
			kind: EntryKind::File,
			blob: Some(blob),
			size,
			mtime,
			pool: None,
		};
		let id = {
			let mut db = db.wlock();
			let tree = db.tree_mut();
			let dir = tree.ensure_path(Tree::root(), ["tree"], "anna").unwrap();
			let (id, _) = tree
				.upsert(dir, "notes.txt", file(one, 3, 1), "anna")
				.unwrap();
			tree
				.upsert(dir, "notes.txt", file(two, 3, 2), "anna")
				.unwrap();
			tree
				.upsert(dir, "notes.txt", file(three, 5, 3), "anna")
				.unwrap();
			let _ = db.flush_tree("anna");
			id
		};

		// One step back by the address's front — bob's write, over the
		// shared room, and the entry says so.
		let prefix = one.hex()[..8].to_string();
		let done = restore_call(&db, "bob", json!({"id": id.to_quint(), "b3": prefix}))
			.await
			.expect("the door restores");
		assert_eq!(done.id, id);
		assert!(!done.seqs.is_empty(), "the restore journaled its own write");
		let entry = db.rlock().tree().stat(id).unwrap().clone();
		assert_eq!(entry.blob, Some(one), "the version is current again");
		assert_eq!(
			(entry.size, entry.mtime),
			(3, 1),
			"…with its size and mtime"
		);
		assert_eq!(entry.provenance, "bob", "the write is the restorer's");
		assert_eq!(entry.history[0].blob, three, "what it displaced is step 0");
		assert_eq!(
			entry.history[0].by, "anna",
			"held by whoever held it, not the restorer"
		);
		assert_eq!(entry.history[1].blob, two, "the rest of the stack stands");

		// Counting back works too, and what isn't there refuses politely.
		restore_call(&db, "bob", json!({"id": id.to_quint(), "to": 1}))
			.await
			.expect("one step back");
		let err = restore_call(&db, "bob", json!({"id": id.to_quint(), "to": 9}))
			.await
			.expect_err("past the oldest");
		assert_eq!(err.0, StatusCode::CONFLICT, "{}", err.1);

		// A machine tree is machine-written: its owner may put a version
		// back, a housemate may not.
		let host_id = {
			let mut db = db.wlock();
			let tree = db.tree_mut();
			let dir = tree
				.ensure_path(Tree::root(), ["hosts", "laptop"], "anna")
				.unwrap();
			let (id, _) = tree.upsert(dir, "a.bin", file(one, 3, 1), "anna").unwrap();
			tree.upsert(dir, "a.bin", file(two, 3, 2), "anna").unwrap();
			let _ = db.flush_tree("anna");
			id
		};
		let err = restore_call(&db, "bob", json!({"id": host_id.to_quint(), "to": 0}))
			.await
			.expect_err("another account's machine");
		assert_eq!(err.0, StatusCode::FORBIDDEN, "{}", err.1);
		restore_call(&db, "anna", json!({"id": host_id.to_quint(), "to": 0}))
			.await
			.expect("its owner's own yes");
	}

	async fn restore_call(
		db: &LockedAtomic<DB>,
		as_user: &str,
		body: Value,
	) -> Result<Done, (StatusCode, String)> {
		restore(
			test_ip(),
			State(db.clone()),
			Extension(user(as_user)),
			State(resource_tx()),
			Json(serde_json::from_value(body).unwrap()),
		)
		.await
		.map(|Json(d)| d)
	}

	/// **A version pointer keeps its bytes in the pool** (docs/anchor.md,
	/// "Rewind is prior pointers"): the manifest of a state a write
	/// displaced is a mark in its own right (`serve::Originals`), so the
	/// sweep leaves those bytes even after the record that first named the
	/// manifest is gone. The box's trim is what finally releases them — and
	/// only then does the pool collect, after the grace.
	#[test]
	fn a_version_pointer_keeps_its_bytes_in_the_pool_until_the_trim() {
		use pool::{MarkSource, Policy};

		crate::test_env::init();
		crate::test_env::log_db();
		let dir = crate::test_env::TmpDir::new("canon_rewind", "pool_mark");
		let pool: &'static pool::Pool = Box::leak(Box::new(
			pool::Pool::open_at(
				dir.join("pool"),
				&dir.join("keys/family.k"),
				&dir.join("keys/node.k"),
			)
			.unwrap(),
		));
		// A fresh head, so gc's own freshness gate opens at all
		pool
			.snapshot("kurji", &vec![7u8; 1_000], &pool::Budget::unlimited())
			.unwrap();

		// Two tellings, sealed the way a batch door seals one (S1), each with
		// a record that names its manifest — and each telling's whole blob set
		// noted off the store (the manifest and its chunks), so the test can
		// say exactly what the sweep did.
		let mut db = DB::default();
		let mut sealed = Vec::new();
		for (n, byte) in [1u8, 2u8].into_iter().enumerate() {
			let data = vec![byte; 40_000];
			let spool =
				std::path::Path::new(MEDIA_FOLDER.as_str()).join(format!("rewind_{n}.part"));
			fs::write(&spool, &data).unwrap();
			let before: std::collections::BTreeSet<_> =
				pool.store().addresses().unwrap().into_iter().collect();
			let (address, _) = store::seal_spool(pool, &spool).unwrap();
			fs::remove_file(&spool).unwrap();
			let blobs: Vec<pool::seal::Address> = pool
				.store()
				.addresses()
				.unwrap()
				.into_iter()
				.filter(|a| !before.contains(a))
				.collect();
			assert!(blobs.contains(&address), "the manifest, with its chunks");
			assert!(blobs.len() > 1, "an original past `CHUNK_MAX` is several");
			let b3 = land(&data);
			let mut meta = crate::db::meta::FileMeta::from(&data);
			meta.set_b3(b3);
			meta.set_pool(address);
			db.add(
				Media {
					id: (n as u64 + 1).into(),
					meta,
					..Default::default()
				},
				"anna".into(),
			);
			sealed.push((b3, address, blobs));
		}
		let (b3_a, seal_a, blobs_a) = sealed[0].clone();
		let (b3_b, seal_b, _) = sealed[1].clone();

		// The entry names the first telling, then the second — the write
		// displaces the first, and its seal moves into the version row.
		let id = {
			let tree = db.tree_mut();
			let dir = tree
				.ensure_path(Tree::root(), ["hosts", "laptop"], "anna")
				.unwrap();
			let (id, _) = tree
				.upsert(
					dir,
					"a.bin",
					Stat {
						kind: EntryKind::File,
						blob: Some(b3_a),
						size: 40_000,
						mtime: 1,
						pool: Some(seal_a),
					},
					"anna",
				)
				.unwrap();
			tree
				.upsert(
					dir,
					"a.bin",
					Stat {
						kind: EntryKind::File,
						blob: Some(b3_b),
						size: 40_000,
						mtime: 2,
						pool: Some(seal_b),
					},
					"anna",
				)
				.unwrap();
			id
		};
		assert_eq!(
			db.tree().stat(id).unwrap().history[0].pool,
			Some(seal_a),
			"the displaced version kept the manifest its bytes were held under"
		);

		// The first telling's record goes (a last-owner delete): the version
		// row is now the *only* thing naming its manifest.
		db.del_named(1u64.into(), "anna").unwrap();
		assert_eq!(
			db.tree().stat(id).unwrap().history[0].pool,
			Some(seal_a),
			"the pointer outlives the record"
		);

		// The pool's marks read it
		let db = Arc::new(RwLock::new(db));
		let marks = crate::serve::Originals(db.clone()).marks().unwrap();
		assert!(marks.contains(&seal_a), "the version's manifest is a mark");
		assert!(marks.contains(&seal_b), "the live record's, as always");
		pool.set_mark_source(Arc::new(crate::serve::Originals(db.clone())));

		// Age every blob of the displaced telling past the grace, so only the
		// mark stands between them and the sweep.
		let old = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 86_400);
		for address in &blobs_a {
			fs::File::options()
				.append(true)
				.open(pool.store().path_of(address))
				.unwrap()
				.set_modified(old)
				.unwrap();
		}
		assert!(pool.scrub().unwrap().is_clean(), "reachable and present");
		let swept = pool.gc(&Policy::default(), 86_400).unwrap();
		assert!(swept.skipped.is_none(), "{swept:?}");
		assert_eq!(swept.swept, 0, "the version pointer keeps every byte");
		for address in &blobs_a {
			assert!(pool.store().has(address), "{address} was marked");
		}

		// The box's trim drops the row; the mark goes with it, and the sweep
		// may take the bytes — which have sat past the grace.
		db.wlock().tree_mut().trim_history(0, 0);
		db.wlock().flush_tree("anna");
		let marks = crate::serve::Originals(db.clone()).marks().unwrap();
		assert!(!marks.contains(&seal_a), "the trimmed pointer releases it");
		let swept = pool.gc(&Policy::default(), 86_400).unwrap();
		assert!(swept.swept > 0, "the released bytes are swept: {swept:?}");
		for address in &blobs_a {
			assert!(!pool.store().has(address), "{address} was released");
		}
	}

	/// **Any holder's answer counts, not the index's first row.** The store's
	/// copy is a cache when every holder can re-materialize it
	/// ([`DB::evictable`]); the undo's question is the same all-holders walk.
	/// History's twins each carry their own id and address, and a twin that
	/// never learned the address must not make the undo refuse a re-link a
	/// read of the address-carrying twin serves.
	#[test]
	fn bytes_are_reachable_when_any_twin_can_answer_for_them() {
		crate::test_env::init();
		let dir = crate::test_env::TmpDir::new("canon_undo", "twin_reach");
		let pool: &'static pool::Pool = Box::leak(Box::new(
			pool::Pool::open_at(
				dir.join("pool"),
				&dir.join("keys/family.k"),
				&dir.join("keys/node.k"),
			)
			.unwrap(),
		));
		let data = b"the twin's pool address".to_vec();
		let b3 = BlobHash::from(blake3::hash(&data));
		// The spool is sealed the way a batch door seals one (S1)…
		let spool = std::path::Path::new(MEDIA_FOLDER.as_str()).join("twin_reach.part");
		fs::write(&spool, &data).unwrap();
		let (address, _) = store::seal_spool(pool, &spool).unwrap();
		fs::remove_file(&spool).unwrap();
		assert!(!store::path(&b3).exists(), "nothing in the store to answer");

		// The index's row knows the bytes but never learned the address…
		let mut db = DB::default();
		let mut unsealed = crate::db::meta::FileMeta::from(&data);
		unsealed.set_b3(b3);
		db.add(
			Media {
				id: 1u64.into(),
				meta: unsealed,
				..Default::default()
			},
			"anna".into(),
		);
		assert!(
			!bytes_reachable(&db, Some(pool), &b3),
			"one row with no address has nothing to answer with"
		);

		// …history replays the twin, which carries it.
		let mut sealed = crate::db::meta::FileMeta::from(&data);
		sealed.set_b3(b3);
		sealed.set_pool(address);
		db.apply(&Op::MediaAdd {
			media: Box::new(Media {
				id: 2u64.into(),
				meta: sealed,
				..Default::default()
			}),
			owner: "bob".into(),
		});
		assert!(
			bytes_reachable(&db, Some(pool), &b3),
			"a read of the address-carrying twin can still produce them"
		);
	}

	#[tokio::test]
	async fn undo_refuses_what_a_later_change_touched_and_names_it() {
		let (db, _dir) = spined("later");
		call(&db, "anna", "mkdir", json!({"parent": "", "name": "a"}))
			.await
			.unwrap();
		let b3 = land(b"touched twice");
		let linked = call_done(
			&db,
			"anna",
			"link",
			json!({"parent": "a", "name": "f.txt", "blake3": b3}),
		)
		.await
		.unwrap();
		let moved = call_done(
			&db,
			"anna",
			"mv",
			json!({"id": "a/f.txt", "new_parent": "", "new_name": "g.txt"}),
		)
		.await
		.unwrap();

		// The link can't come back alone — the mv touched the entry since,
		// and the refusal names it
		let err = undo_call(&db, "anna", json!({"seqs": linked.seqs}))
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::CONFLICT);
		assert!(
			err.1.contains(&format!("Change {}", moved.seqs[0])),
			"the way names the seq in it: {}",
			err.1
		);

		// …and nothing moved: all-or-nothing held
		let db_r = db.rlock();
		let base = db_r.tree().lookup(Tree::root(), "tree").unwrap();
		assert!(db_r.tree().lookup(base, "g.txt").is_some());
		drop(db_r);

		// Both together unwind like a stack: mv back first, then the link
		let both: Vec<u64> = linked
			.seqs
			.iter()
			.chain(moved.seqs.iter())
			.copied()
			.collect();
		let put_back = undo_call(&db, "anna", json!({"seqs": both})).await.unwrap();
		assert_eq!(put_back.undone.len(), 2);
		let db_r = db.rlock();
		let base = db_r.tree().lookup(Tree::root(), "tree").unwrap();
		let a = db_r.tree().lookup(base, "a").unwrap();
		assert!(db_r.tree().lookup(base, "g.txt").is_none());
		assert!(db_r.tree().lookup(a, "f.txt").is_none());
	}

	#[tokio::test]
	async fn undo_is_the_actors_alone_and_a_missing_row_says_so() {
		let (db, _dir) = spined("actor");
		let made = call_done(&db, "anna", "mkdir", json!({"parent": "", "name": "hers"}))
			.await
			.unwrap();

		// bob didn't make that change — he doesn't get to unmake it
		let err = undo_call(&db, "bob", json!({"seqs": made.seqs}))
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::FORBIDDEN);
		assert!(err.1.contains("anna"), "{}", err.1);

		// A seq past the window (or never written) is named, not a panic
		let err = undo_call(&db, "anna", json!({"seq": 9999}))
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::NOT_FOUND);

		// …and a box with no journal says that, too
		let bare = new_db();
		let err = undo_call(&bare, "anna", json!({"seq": 1}))
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::BAD_REQUEST);
	}

	#[tokio::test]
	async fn an_undo_batch_is_all_or_nothing() {
		let (db, _dir) = spined("batch");
		let made = call_done(&db, "anna", "mkdir", json!({"parent": "", "name": "d"}))
			.await
			.unwrap();
		let b3 = land(b"inside d");
		let linked = call_done(
			&db,
			"anna",
			"link",
			json!({"parent": "d", "name": "f.txt", "blake3": b3}),
		)
		.await
		.unwrap();

		// The mkdir alone refuses — the folder isn't empty — and refuses
		// whole: the rehearsal ran before anything moved
		let err = undo_call(&db, "anna", json!({"seqs": made.seqs}))
			.await
			.unwrap_err();
		assert_eq!(err.0, StatusCode::CONFLICT);
		{
			let db = db.rlock();
			let base = db.tree().lookup(Tree::root(), "tree").unwrap();
			let d = db.tree().lookup(base, "d").expect("nothing moved");
			assert!(db.tree().lookup(d, "f.txt").is_some(), "nothing moved");
		}

		// Together, they unwind
		let both: Vec<u64> = made
			.seqs
			.iter()
			.chain(linked.seqs.iter())
			.copied()
			.collect();
		undo_call(&db, "anna", json!({"seqs": both})).await.unwrap();
		let db = db.rlock();
		let base = db.tree().lookup(Tree::root(), "tree").unwrap();
		assert!(db.tree().lookup(base, "d").is_none());
	}
}
