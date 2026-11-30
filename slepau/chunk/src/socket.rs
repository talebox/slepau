use std::{
	collections::HashSet,
	net::SocketAddr,
	sync::{Arc, Mutex},
	time::Duration,
};

use auth::UserClaims;
use axum::{
	Extension,
	extract::{ConnectInfo, State, WebSocketUpgrade},
	response::Response,
};
use client::journal::Journal;
use common::{
	client_ip::ClientIp,
	fenced::Fence,
	resource::Hit,
	socket::{
		MessageType, ResourceMessage, SEALED, SocketCtx, SocketMessage, SocketOpts,
		upgrade_socket,
	},
	stage::Verdict,
	utils::{DbError, LockedAtomic, MutexRecover},
	vreji::log_actor_id,
};
use log::warn;
use serde_json::{Value, json};
use tokio::sync::{Notify, watch};

use crate::{
	db::{
		self, DB,
		chunk::{Chunk as ChunkRecord, ChunkId},
		conflict,
		dbchunk::{self, DBChunk},
		def::Landed,
		ops::{OpId, OpOutcome, Outcome},
		user_access::Access,
		view::{CONFLICT_OF, ChunkValue, ChunkVec, ChunkView, SortType, ViewType},
	},
	serve::{AppState, conf},
	unhealable,
};

/// This node's stage journal, when a human elected shared-stage mode.
///
/// `None` on every ordinary box — which is every box, unless somebody put
/// this one in a glovebox and drove it to a campsite. See
/// [`common::stage`], and `serve::build` for where the `Some` comes from.
pub type Staging = Option<Arc<Mutex<Journal>>>;

pub async fn websocket_handler(
	ws: WebSocketUpgrade,
	State(app): State<AppState>,
	Extension(user): Extension<UserClaims>,
	ip: ClientIp,
	ConnectInfo(address): ConnectInfo<SocketAddr>,
) -> Response {
	let AppState {
		db,
		resource_tx,
		shutdown_rx,
		fence,
		staging,
		..
	} = app;
	let opts = socket_opts(&user);
	upgrade_socket(
		ws,
		user.user.clone(),
		address,
		resource_tx,
		shutdown_rx,
		opts,
		// The same [`Fence`] the router's `fence_writes` layer holds, and
		// the same decision — now with the stage's third answer in it. A
		// write to a dataset this node no longer owns is refused here
		// before dispatch ever sees it, in the wording `Fenced`'s
		// `Display` gives the HTTP door too, *unless* this box is a stage
		// and the owner is unreachable, in which case dispatch is told
		// whose pen it is holding the write for.
		move |m, ctx| {
			let staged = match m.resource.split('/').next() {
				// The union edge asks the fence by name, inside the arm
				// (`crate::union`): pickup and offer are reads that *carry* a
				// value — the offer rides in it — and `verdict_socket` reads any
				// value as a write, which would fence a pocket off the entries a
				// stage exists to hand it. And cargo, the one real write of the
				// three, must never be `Staged`: taking it would make this box a
				// second carrier.
				Some("union") => None,
				_ => match fence.verdict_socket(&m) {
					Verdict::Write => None,
					Verdict::Fenced(fenced) => return Err(fenced.into()),
					Verdict::Staged { owner } => Some(owner),
				},
			};
			dispatch(m, ctx, &db, &user, ip, &staging, staged, &fence)
		},
	)
}

common::resources! {
	/// **What chunk answers on its socket**, and the shape of every name it
	/// pushes under.
	///
	/// Dispatch below matches on these variants, so a resource that gains a
	/// row and no arm is a compile error rather than a `Resource '…' not
	/// recognized` a user finds. The wire strings are exactly the ones chunk
	/// has always spoken — a tab that hasn't reloaded is talking to this
	/// table — and `resources_ts` writes them into the browser's copy.
	///
	/// Order matters: [`common::resource::find`] takes the first row that
	/// matches, so the specific paths come before the catch-alls that end
	/// each family. `the_table_is_well_formed` refuses a table where that
	/// stops being true.
	pub enum Chunk {
		/// Your set of notes changed — re-ask the views you are holding.
		Chunks = "chunks" (Push),
		/// One note, as the editor reads it.
		Note = "chunks/{id}" (Read),
		/// Its text: read without a value, written with one.
		Value = "chunks/{id}/value" (ReadWrite),
		/// An edit, as a diff, to everyone still holding the old text.
		ValueDiff = "chunks/{id}/value/diff" (Push),
		/// Anything else under a value — refused by name, so a client can't
		/// take a push for an answer.
		ValueUnder = "chunks/{id}/value/{under}" (Refused),
		/// A field edit — title, body, parents, access — with the note's own
		/// block kept: the web and the app write fields, never text
		/// (`docs/notes.md`, "Writes are field-shaped").
		Patch = "chunks/{id}/patch" (Write),
		/// The steps back this note has.
		History = "chunks/{id}/history" (Read),
		/// One step back: its text, or — with a value — a restore.
		HistoryStep = "chunks/{id}/history/{n}" (ReadWrite),
		/// A step back has nothing under it.
		HistoryUnder = "chunks/{id}/history/{n}/{under}" (Refused),
		/// A third segment a note doesn't answer.
		NoteUnder = "chunks/{id}/{under}" (Refused),
		/// **The screens that are up** (`docs/vidni.md` §7.1): the fresh
		/// `stage/{device}` rows — the hand's picker, and the only device
		/// directory there is (a row that is fresh is what makes a screen say so).
		Stages = "stage" (Read),
		/// **A screen's row: the room's state** — `{at, by, age_ms?, name?, idle,
		/// bed, show, error?}` (`docs/vidni.md` §7.1). Read without a value;
		/// written with one, and a write is an **act**: `{at, by, …only the groups
		/// it changes}` — `bed`, `show`, `idle`, `name` (plus the device's own
		/// `error`), each patched in and **stamped with the box's own
		/// clock** on arrival: the row's and a group's `at` are the box's order, a
		/// sample's `sampled_at` the device's own. A device's clock also names the
		/// body it was read from (`bed.body`, `show.body`, a guard and never a
		/// stored value): a sample about a body the row no longer holds has its
		/// clock fields left aside, because arrival is the order and the standing
		/// row is the answer. The write answers with the row that now stands,
		/// `age_ms` included. **Two of the groups are durable facts of the device**
		/// — a hand's `name` and the screen's own `idle` — so they survive a box
		/// restart and come back with the screen's first echo, while `bed`, `show`,
		/// `error` and the stamps are live (`docs/persistence.md`, "The room's
		/// durable facts").
		Stage = "stage/{device}" (ReadWrite),
		/// **A device's own word about its own hardware** — `{word, at, by}`
		/// (`docs/vidni.md` §1, §7.10) and **the one home of the pose**: the device is
		/// its only author (a hand cannot write *another* device's row — its own is
		/// changed from its own settings row — and the box refuses a foreign
		/// one), it reads this row, and it has no field on `stage/{device}` to answer
		/// with. Later wins by `(at, by)` on the device's own clock; this row is never
		/// the room's state.
		Pose = "pose/{device}" (ReadWrite),
		/// Every note this user can see, newest first.
		ViewNotes = "views/notes" (Read),
		/// The conflicts inbox: every copy the user can see.
		ViewConflicts = "views/conflicts" (Read),
		/// What they deleted lately, still inside the window.
		ViewTrash = "views/trash" (Read),
		/// The well, from a root or from theirs.
		ViewWell = "views/well/{root?}" (Read),
		/// The graph, same two shapes.
		ViewGraph = "views/graph/{root?}" (Read),
		/// **This member's own mark** — what they have read
		/// (`docs/notes.md`, "What is new for me"): their place, and one row per
		/// note they have opened, keyed by note. The member's alone: it comes off
		/// the caller's own claims and no other view reads it. **A row answers for
		/// itself**, so nothing folds this — `views/notes`, `views/well` and the
		/// rest carry their own `unread`, and home's gear clears off those. This is
		/// where a device that wrote a read elsewhere sees it land: the box pings
		/// it at the member's own devices, and the door is `GET /chunk/since`'s own
		/// truth (the place), answered live.
		ViewMark = "views/mark" (Read),
		/// A view with no name, or a name there is no view for.
		Views = "views/{name?}" (Refused),
		/// This member's claims, with their note counts folded in.
		User = "user" (Read),
		/// How far this node's pool has caught up with its DB.
		Sealed = "sealed" (Read),
		/// The stage hands a pocket what it may carry.
		UnionPickup = "union/pickup" (Ask),
		/// …and hears what the pocket already holds.
		UnionOffer = "union/offer" (Ask),
		/// A pocket lands what it carried.
		UnionCargo = "union/cargo" (Ask),
		/// The devices a peer should trust.
		UnionRegisters = "union/registers" (Ask),
		/// …and the blobs behind them.
		UnionBlobs = "union/blobs" (Ask),
	}
}

/// The table's own pins — the half of W1 that stops a silent rename.
#[cfg(test)]
mod table {
	use common::resource::{key_of, table_ok, write_ts};

	use super::*;

	#[test]
	fn the_table_is_well_formed() { table_ok(Chunk::TABLE).unwrap() }

	/// **Every name a client sends today still resolves, to the same row.**
	///
	/// This list is the wire, harvested from the app stores
	/// (`web/apps/chunk/store.js`, `pages/Well.svelte`, `pages/Graph.svelte`),
	/// the client core and dacru. A tab that hasn't reloaded is talking to
	/// this dispatch, so a rename that doesn't break this list is a rename
	/// that reaches a person as a blank panel.
	#[test]
	fn every_name_a_client_sends_still_resolves() {
		let sends: &[(&str, Chunk)] = &[
			("chunks", Chunk::Chunks),
			("chunks/babab_dabab", Chunk::Note),
			("chunks/babab_dabab/value", Chunk::Value),
			("chunks/babab_dabab/value/diff", Chunk::ValueDiff),
			("chunks/babab_dabab/patch", Chunk::Patch),
			("chunks/babab_dabab/history", Chunk::History),
			("chunks/babab_dabab/history/0", Chunk::HistoryStep),
			("views/notes", Chunk::ViewNotes),
			("views/conflicts", Chunk::ViewConflicts),
			("views/trash", Chunk::ViewTrash),
			("views/well", Chunk::ViewWell),
			("views/well/babab_dabab", Chunk::ViewWell),
			("views/graph", Chunk::ViewGraph),
			("views/graph/babab_dabab", Chunk::ViewGraph),
			("views/mark", Chunk::ViewMark),
			("user", Chunk::User),
			("sealed", Chunk::Sealed),
			("union/pickup", Chunk::UnionPickup),
			("union/offer", Chunk::UnionOffer),
			("union/cargo", Chunk::UnionCargo),
			("union/registers", Chunk::UnionRegisters),
			("union/blobs", Chunk::UnionBlobs),
		];
		for (resource, kind) in sends {
			let hit = Chunk::find(resource)
				.unwrap_or_else(|| panic!("'{resource}' is no longer a resource chunk knows"));
			assert_eq!(hit.kind, *kind, "'{resource}' moved rows");
		}
	}

	/// The refusals that have a reason written down keep answering, so the
	/// table's catch-alls are reachable and not decoration.
	#[test]
	fn the_named_refusals_are_still_named() {
		let cases = [
			("chunks/babab_dabab/value/anything", Chunk::ValueUnder),
			("chunks/babab_dabab/history/0/anything", Chunk::HistoryUnder),
			("chunks/babab_dabab/anything", Chunk::NoteUnder),
			("stage", Chunk::Stages),
			("stage/nunup_batum", Chunk::Stage),
			("pose/nunup_batum", Chunk::Pose),
			("views", Chunk::Views),
			("views/nope", Chunk::Views),
		];
		for (resource, kind) in cases {
			assert_eq!(Chunk::find(resource).unwrap().kind, kind, "{resource}");
		}
		assert!(Chunk::find("nonsense").is_none());
		assert!(Chunk::find("").is_none());
	}

	/// `sealed` is `common`'s constant, not a second spelling of it: the
	/// loop pushes under [`SEALED`] and dispatch answers a poll for the same
	/// name, and those must be one string.
	#[test]
	fn sealed_is_the_wire_constant() { assert_eq!(Chunk::Sealed.path(), SEALED) }

	/// The browser's copy of this table, rewritten and checked.
	///
	/// The app stores held these names as bare literals with nothing tying
	/// them to the service; now the table writes them. The file is committed
	/// (`web/common/stores/resources/chunk.ts`) — a module the bundle imports
	/// must not make a fresh clone's `build web` wait on a cargo test — and
	/// this fails when it is stale, with the new text already written.
	#[test]
	fn the_browsers_copy_is_fresh() {
		write_ts(
			concat!(
				env!("CARGO_MANIFEST_DIR"),
				"/../../web/common/stores/resources/chunk.ts"
			),
			"CHUNK",
			"chunk's socket surface, from `slepau/chunk/src/socket.rs`'s table.\n\
			 \n\
			 Every name the notes app sends, and every name chunk pushes under.\n\
			 A key is the Rust variant in snake case; a path with `{…}` segments\n\
			 is a function of them.",
			Chunk::TABLE,
		)
		.unwrap()
	}

	/// A key is derived from the variant, so the two sides cannot end up with
	/// two names for one resource.
	#[test]
	fn the_keys_are_the_variants() {
		assert_eq!(key_of(Chunk::ValueDiff.row().name), "value_diff");
		assert_eq!(key_of(Chunk::ViewWell.row().name), "view_well");
	}
}

/// Chunks this user has a staged write held for, as ids.
///
/// Read once per message and handed to every view built from it, so a
/// list badges in one lock rather than one per row. Empty is the answer
/// on an ordinary box, and it costs a `None` check to get there.
fn staged_ids(staging: &Staging, user: &str) -> HashSet<ChunkId> {
	let Some(journal) = staging else {
		return HashSet::new();
	};
	let Ok(journal) = journal.lock() else {
		return HashSet::new();
	};
	journal
		.carried(user)
		.iter()
		// `chunks/<id>/value` — the same shape `client::proto` re-mints
		.filter_map(|resource| resource.split('/').nth(1))
		.filter_map(|id| id.parse::<ChunkId>().ok())
		.collect()
}

/// Resource dispatch: turns a request into a reply, or an error reason
///
/// `staged` is the owner this node is holding writes for, when the fence's
/// verdict was [`Verdict::Staged`] — `None` on every ordinary write, which
/// is every write on a box that holds its own pen.
// One argument per fact a socket call rides in with; grouping them would
// only hide which door needs what.
#[allow(
	clippy::too_many_arguments,
	reason = "one argument per fact a socket call rides in with — the door's own shape"
)]
fn dispatch(
	m: SocketMessage,
	ctx: &SocketCtx,
	db: &LockedAtomic<DB>,
	user_claims: &UserClaims,
	ip: ClientIp,
	staging: &Staging,
	staged: Option<String>,
	fence: &Fence,
) -> Result<Option<SocketMessage>, String> {
	let user = &user_claims.user;
	// Reads at a stage include its pending writes — campers must see each
	// other's notes — and every one of them says so.
	let badges = staged_ids(staging, user);
	// The member's own read rows, read once and handed to every view built
	// below — each row's `unread` asks `ReadState::floor`, and the rows of
	// one listing share one member. Cloned, not borrowed, so the DB guard
	// is let go before a single view is built.
	let reads = db::read(db).read_state(user);
	// Every listing below is built from one snapshot with no lock held: the
	// guard lives for the length of `snapshot()`, and a save landing on
	// another task while the views are built neither waits on this one nor
	// tears it (`db::graph`'s module doc)
	let get_notes = || {
		let snap = db::read(db).snapshot();
		let mut chunks: ChunkVec = snap.get_chunks(user).into();
		chunks.sort(&snap, SortType::Modified);
		let chunks = chunks
			.0
			.iter()
			.map(|v| {
				ChunkView::from((&*snap, v, user.as_str(), ViewType::Notes, Some(&reads)))
					.badge(&badges)
			})
			.collect::<Vec<_>>();
		json!(chunks)
	};

	// [[parent,parent], [child,child]]
	let get_subtree = |root: Option<ChunkId>, view_type: ViewType| {
		let snap = db::read(db).snapshot();
		let root = root.and_then(|id| snap.get_chunk(id, user));
		let subtree = snap.subtree(
			root.as_ref(),
			&user.as_str().into(),
			&|v| {
				let mut vec = ChunkVec::from(v);
				vec.sort(&snap, SortType::ModifiedDynamic(user.as_str().into()));
				vec.0
			},
			&|v| {
				json!(
					ChunkView::from((&*snap, v, user.as_str(), view_type, Some(&reads)))
						.badge(&badges)
				)
			},
			1,
		);
		json!(subtree)
	};

	// The conflicts inbox: every copy the user can see, newest first.
	// A conflict nobody surfaces is a conflict that rots unseen.
	let get_conflicts = || {
		let snap = db::read(db).snapshot();
		let mut chunks: ChunkVec = snap
			.get_chunks(user)
			.into_iter()
			.filter(|v| v.get_prop::<String>(CONFLICT_OF).is_some())
			.collect::<Vec<_>>()
			.into();
		chunks.sort(&snap, SortType::Modified);
		json!(
			chunks
				.0
				.iter()
				.map(|v| {
					ChunkView::from((&*snap, v, user.as_str(), ViewType::Well, Some(&reads)))
						.badge(&badges)
				})
				.collect::<Vec<_>>()
		)
	};

	let Some(hit) = Chunk::find(&m.resource) else {
		return Err(format!("Resource '{}' not recognized", m.resource));
	};

	match hit.kind {
		// A ping and nothing else: "the set of notes you can see changed".
		// A request for it was never served and still isn't.
		Chunk::Chunks => Ok(None),

		Chunk::Note => {
			let id = chunk_id(&hit)?;
			let snap = db::read(db).snapshot();
			let Some(v) = snap.get_chunk(id, user) else {
				return not_found();
			};
			log_actor_id("chunk_view", ip.0, user, id.inner().into());
			Ok(Some(
				(&ChunkView::from((&*snap, &v, user.as_str(), ViewType::Edit, Some(&reads)))
					.badge(&badges))
					.into(),
			))
		},

		Chunk::Value => {
			let id = chunk_id(&hit)?;
			let Some(value) = m.value else {
				// Request for "chunks/<id>/value"
				let Some(v) = db::read(db).get_chunk(id, user) else {
					return not_found();
				};
				// Socket reads were the unlogged majority — without this the
				// Alive story undercounts the very thing it narrates.
				log_actor_id("chunk_view", ip.0, user, id.inner().into());
				return Ok(Some((&ChunkValue::from(&v)).into()));
			};
			// A journaled write (op and/or base present) gets idempotent
			// replay, client-minted creates and conflict copies. Today's
			// browser sends neither field and keeps exactly the behavior
			// below.
			if m.op.is_some() || m.base.is_some() {
				// The outcome is a value; this is the one place that turns it
				// into the reply a socket reads. A relayed entry takes the
				// same value down a different road (`crate::relay`).
				return match write_journaled(
					Write {
						id,
						// The resource exactly as it arrived: what the stage
						// journal replays home, and what the owner will see.
						resource: m.resource.clone(),
						value,
						op: m.op,
						base: m.base.clone(),
						// A whole value names its base on the entry, so the two
						// are one.
						signed_base: m.base,
						// A whole value is what it is: nothing to assemble
						applied: None,
						device: m.device,
						sig: m.sig,
						at: m.at,
					},
					ctx,
					db,
					user,
					ip,
					staging,
					staged,
					&badges,
				)? {
					Journaled::Landed(outcome) => outcome_reply(&outcome),
					Journaled::Refused(why) => error_reply(&why),
				};
			}
			// User wants to change a value
			if let Some(why) = dbchunk::claim_error(&value, id) {
				log_actor_id("chunk_edit_error", ip.0, user, id.inner().into());
				return Ok(Some((MessageType::Error, &why).into()));
			}
			let db_chunk: DBChunk = (id, value.as_str()).into();
			// Bound to the `let`: a `match` on the write's result keeps
			// the guard alive for the whole arm, and the echo's view walk
			// would then hold every reader on the box
			let landed = db::write(db).update_chunk(db_chunk, user);
			match landed {
				Ok(landed) => {
					broadcast_edit(ctx, landed, user, &badges);
					conf().notify_saved();
					log_actor_id("chunk_edit", ip.0, user, id.inner().into());
					Ok(Some(MessageType::Ok.into()))
				},
				Err(err) => {
					log_actor_id("chunk_edit_error", ip.0, user, id.inner().into());
					Ok(Some((MessageType::Error, &reason(&err)).into()))
				},
			}
		},

		// `…/value/diff` is a name this box *pushes* under (`broadcast_edit`),
		// never one it answers: a request for it fell through to the value's,
		// and a client took the whole value for a diff — the editor garbled.
		// Anything past `value` is refused by name, reads and writes alike.
		Chunk::ValueDiff | Chunk::ValueUnder => {
			let id = chunk_id(&hit)?;
			let extra = hit.param("under").unwrap_or("diff");
			Err(format!(
				"'{extra}' is not something a value answers; ask for chunks/{id}/value"
			))
		},

		// **A field-shaped write** (`docs/notes.md`, "Writes are
		// field-shaped"). The web and the app never assemble a note: they send
		// the fields they changed and the base they changed them from, the
		// server splices them into the note the value already is, and what
		// goes down the write path is an ordinary value write — same journal,
		// same base check, same conflict copy. Nothing an editor never held
		// can be lost by it, because the block it never saw was never sent.
		Chunk::Patch => {
			let id = chunk_id(&hit)?;
			let Some(raw) = m.value.clone() else {
				return Err(format!(
					"A patch to {id} carries the fields to change; this one carried \
					 none."
				));
			};
			// The one assembly, shared with the pen's other entrance for a
			// patch — a carried entry, [`crate::relay::Relay::take`].
			let (value, base) = assemble_patch(db, user, id, &raw, m.base.as_deref())?;
			match write_journaled(
				Write {
					id,
					// The entry as it arrived — the patch, and the proof that
					// covers it — and the value it assembles to beside it.
					resource: m.resource.clone(),
					value: raw,
					applied: Some(value),
					op: m.op,
					// The version the patch edits from, resolved out of its own
					// fields — what the write is judged against.
					base,
					// The entry keeps the base the author signed, which for a patch
					// is whatever the wire carried (nothing, from the app): the
					// proof covers the fields as they arrived, not as they resolve.
					signed_base: m.base,
					device: m.device,
					sig: m.sig,
					at: m.at,
				},
				ctx,
				db,
				user,
				ip,
				staging,
				staged,
				&badges,
			)? {
				Journaled::Landed(outcome) => outcome_reply(&outcome),
				Journaled::Refused(why) => error_reply(&why),
			}
		},

		// The steps back: `chunks/<id>/history` lists them, `…/<n>` reads
		// one's value, and `…/<n>` with any value restores it — a new version
		// through the ordinary edit door, never a rewrite of what came before
		// (`db::history`)
		Chunk::History => {
			let id = chunk_id(&hit)?;
			match db::read(db).history_views(id, user) {
				Ok(views) => Ok(Some((&json!(views)).into())),
				Err(err) => Ok(Some((MessageType::Error, &reason(&err)).into())),
			}
		},

		Chunk::HistoryStep => {
			let id = chunk_id(&hit)?;
			let n = step_back(&hit)?;
			if m.value.is_none() {
				let db = db::read(db);
				return match db.history(id, user) {
					Ok(steps) => match steps.get(n) {
						Some(step) => Ok(Some((&json!(step.was.value)).into())),
						None => not_found(),
					},
					Err(err) => Ok(Some((MessageType::Error, &reason(&err)).into())),
				};
			}
			let landed = db::write(db).restore_chunk(id, n, user);
			match landed {
				Ok(landed) => {
					broadcast_edit(ctx, landed, user, &badges);
					conf().notify_saved();
					log_actor_id("chunk_restore", ip.0, user, id.inner().into());
					Ok(Some(MessageType::Ok.into()))
				},
				Err(err) => {
					log_actor_id("chunk_restore_error", ip.0, user, id.inner().into());
					Ok(Some((MessageType::Error, &reason(&err)).into()))
				},
			}
		},

		// Same as past `value`: a step back has nothing under it
		Chunk::HistoryUnder => {
			chunk_id(&hit)?;
			step_back(&hit)?;
			let extra = hit.param("under").unwrap_or_default();
			Err(format!("'{extra}' is not something a step back answers"))
		},

		// A third segment that is neither `value` nor `history`. The note may
		// well exist; this is not a name it answers.
		Chunk::NoteUnder => {
			chunk_id(&hit)?;
			not_found()
		},

		// **The screens that are up** — the hand's picker (`docs/vidni.md` §7.1,
		// §7.4): no directory read, because there is none in this tree; the
		// screens themselves echo their `stage` row, and a row that went quiet
		// is a screen that went away. `now` is the box's clock, the one that
		// receives the rows, so freshness is judged by one clock rather than a
		// picker's — and every row is served with the box's own `age_ms`
		// (`Stage::json_at`), so the picker can age it without ever subtracting its
		// own clock from a writer's.
		Chunk::Stages => {
			let rows = roster(db, common::utils::get_ms());
			Ok(Some((&json!(rows)).into()))
		},

		// **A screen's row — the room's state** (`docs/vidni.md` §7.1): reading it is
		// what a hand's strip draws; writing it is an **act**, and every write is the
		// same shape whatever it does (`skip`, `pause`, `load`, a beat). The box
		// **owns the merge**: each group the act names is stamped with the box's own
		// clock (`db::cue::Cues::apply`), so two machines' clocks are never compared
		// and a press cannot lose to a faster group's writer. **A write's notice carries
		// the row it is about** (`stage/{device}`), and the writer's own socket skips
		// it (`common/src/socket.rs`) because its reply is that same row — so a hand
		// applies its own act in the push frame instead of re-reading a row it already
		// holds. **The picker's list (`stage`) is a list, not a clock**: when the row a
		// picker **draws** moved (`db::cue::StageWrite::listed`) its notice carries the
		// roster itself — the same rows `Chunk::Stages` reads ([`roster`]) — and, unlike
		// the row's, it reaches its author (`SocketCtx::broadcast`), because a hand that
		// pauses a screen is exactly who must see that screen's picker change. A write
		// that only re-stamped a group notices the row and no roster. **And a burst
		// is one frame per resource** ([`NOTICE_FOLD`]): the hand's press and the
		// screen's own echo of it are two applied writes 2 ms apart in the owner's
		// trace, so the row and the roster are held for the window and the last value
		// each moved leaves once, instead of ~1 KB twice to every socket.
		Chunk::Stage => {
			let device = hit.param("device").unwrap_or_default();
			let Some(raw) = m.value else {
				let row = db::read(db).stage(device).map(|stage| stage.json_at(common::utils::get_ms()));
				return Ok(Some((&row).into()));
			};
			if user == "public" {
				return Err("A stage is family state; this socket is nobody's.".into());
			}
			// The act is the writer's clock and its words; the **box's** clock is what
			// each group it lands is stamped with, and there is no skew to refuse any
			// more (`docs/vidni.md` §6: freshness is an age, not a difference).
			let act = crate::db::cue::Act::parse(&raw)?;
			let now = common::utils::get_ms();
			// A patch that merges into a group nobody could draw is refused here, with
			// the row exactly as it stood.
			let wrote = db::write(db).stage_act(device, act, now)?;
			// The row that stands, whether this act was the one that moved it or not —
			// a redelivered act is answered the row it is already in, in the place it
			// asked (`age_ms` says how old the box's stamp is). **Built once**: the same
			// row rides the notice and is the reply, so a subscriber's store holds
			// exactly what the writer's reply gave it.
			let row = db::read(db).stage(device).map(|stage| stage.json_at(common::utils::get_ms()));
			if wrote.applied {
				// **The fold** ([`Notices`], [`NOTICE_FOLD`]): the row is claimed — its
				// writer's reply is that same row, so that one connection skips it — and
				// the roster is not: a list goes to everyone, its author included. The
				// last write inside the window is the one whose value and whose claim
				// leave (the reasoning is on [`Notices`]).
				let notices = db::read(db).notices();
				notices.hold(
					authored(
						ResourceMessage::from(format!("stage/{device}").as_str()).carrying(&row),
						user,
					),
					ctx,
					true,
				);
				// **The roster is a list, not a clock** (§7.1): a screen appearing in
				// it, or changing a fact a picker draws — its `name`, `playing`,
				// `idle`, what it plays — is the only thing that moves this notice, and
				// the list it carries is built once, here, from the read's own helper.
				// **It reaches its author** (`common/src/socket.rs::SocketCtx::broadcast`):
				// a reply carries one row; a picker draws the list.
				if wrote.listed {
					let rows = roster(db, common::utils::get_ms());
					notices.hold(
						authored(ResourceMessage::from("stage").carrying(&rows), user),
						ctx,
						false,
					);
				}
			}
			Ok(Some((&row).into()))
		},

		// **A device's own pose word** (`docs/vidni.md` §1, §7.10): the one row about
		// this device's hardware, `pose/{device}` = `{word, at, by}`, and **only the
		// device writes it** — no hand changes *another* device's pose (its own is
		// changed from its own settings row). Later wins by
		// `(at, by)`. There is no `pose` field on the stage row, so the row can never
		// be the roster's: it pings itself and nothing else.
		Chunk::Pose => {
			let device = hit.param("device").unwrap_or_default();
			let Some(raw) = m.value else {
				// A read: this device's own word, or `null` for a device that never said
				return Ok(Some((&db::read(db).pose(device)).into()));
			};
			if user == "public" {
				return Err("A pose is family state; this socket is nobody's.".into());
			}
			let pose = crate::db::cue::Pose::parse(&raw)?;
			// **A hand cannot pose a device** (`docs/vidni.md` §1): the row is this
			// device's own word, so a write naming any other author is refused here —
			// before the map — and is never stored or echoed. The device's own clock
			// orders its own words (`Pose::later_than`), so there is no skew refusal on
			// top (§6).
			if pose.by != device {
				return Err(format!(
					"A pose is the device's own word: {device} writes pose/{device}, and {} is another device.",
					pose.by
				));
			}
			if db::write(db).pose_apply(device, pose) {
				ctx.notify(authored(
					ResourceMessage::from(format!("pose/{device}").as_str()),
					user,
				));
			}
			// **The word that stands, either way**: a write that was not later is
			// handed the row it lost to.
			Ok(Some((&db::read(db).pose(device)).into()))
		},

		Chunk::ViewNotes => Ok(Some((&get_notes()).into())),
		Chunk::ViewConflicts => Ok(Some((&get_conflicts()).into())),
		// What the user deleted lately, still within the window
		Chunk::ViewTrash => Ok(Some((&json!(db::read(db).trash(user))).into())),
		Chunk::ViewWell => Ok(Some((&get_subtree(root_id(&hit)?, ViewType::Well)).into())),
		Chunk::ViewGraph => Ok(Some((&get_subtree(root_id(&hit)?, ViewType::Graph)).into())),
		// **The member's own mark and reads** — the legacy place and their
		// per-note rows, and nothing else. `place` is `null` when they have
		// never marked, which every reader takes as "everything is new",
		// exactly as `GET /chunk/since` does (`db/mark.rs::DB::since`);
		// `reads` is keyed by the note's quint (`db/mark.rs::Reads`). A
		// client bolds off each view row's own `unread` now, not off this;
		// `views/mark` answers the member's own read state, live.
		Chunk::ViewMark => {
			let db = db::read(db);
			let place = db.marked(user);
			let reads = db.reads_of(user).cloned().unwrap_or_default();
			Ok(Some((&json!({"place": place, "reads": reads})).into()))
		},
		Chunk::Views => Err("View needs a name".into()),

		Chunk::User => {
			let mut user = json!(user_claims);
			if let Value::Object(mut user_o) = user {
				let chunks = db::read(db).get_chunks(&user_claims.user);
				user_o.insert("notes_visible".into(), chunks.len().into());
				user_o.insert(
					"notes_owned".into(),
					chunks
						.iter()
						.filter(|chunk| chunk.chunk().owner == user_claims.user)
						.count()
						.into(),
				);
				user_o.insert(
					"notes_owned_public".into(),
					chunks
						.iter()
						.filter(|chunk| {
							chunk.chunk().owner == user_claims.user
								&& chunk.has_access(&"public".into())
						})
						.count()
						.into(),
				);
				user = json!(user_o);
			}
			Ok(Some((&user).into()))
		},

		// How far this node's pool has caught up with its DB, pollable on
		// connect. `common::socket` pushes the same value on every seal;
		// `null` from a node that doesn't seal.
		//
		// Not for a logged-out socket: a public reader gets exactly what a
		// logged-out HTTP request gets, and there is no HTTP route that
		// hands out this node's sealed sequence. The safety screen asks for
		// it with a token carrying `status:read`.
		Chunk::Sealed => {
			if user == "public" {
				return Err(format!("'{SEALED}' needs an account"));
			}
			Ok(Some((&json!(conf().sealed())).into()))
		},

		// Peer union, the client edge. The fence was deliberately *not* asked
		// on the way in — `verdict_socket` reads any `value` as a write, and
		// all three of these carry one — so the arms ask it themselves, by
		// name. See `crate::union`.
		//
		// The name comes off the row rather than out of a literal here, so
		// the five live in the table with everything else even though the
		// arms behind them are `crate::union`'s.
		Chunk::UnionPickup
		| Chunk::UnionOffer
		| Chunk::UnionCargo
		| Chunk::UnionRegisters
		| Chunk::UnionBlobs => crate::union::dispatch(
			hit.row.path.rsplit('/').next(),
			&m,
			ctx,
			db,
			user,
			staging,
			fence,
		),
	}
}

/// The reply for a note that isn't there, or isn't this user's to see.
fn not_found() -> Result<Option<SocketMessage>, String> {
	Ok(Some((MessageType::Error, &"NotFound".to_string()).into()))
}

/// The `{id}` a path carried, refused in the sentence chunk has always sent
/// for a segment that isn't one. The wording is on the wire, so it stays.
fn chunk_id(hit: &Hit<'_, Chunk>) -> Result<ChunkId, String> {
	hit.parse("id", |v| format!("'{v}' is not a ChunkId"))
}

/// **What every chunk socket mounts** — one place, so the dev build's choice is
/// one spelling.
///
/// **A debug build speaks text** (`brotli: !cfg!(debug_assertions)`): devtools
/// shows frames a person can read (`{resource, value}`) and no binary, and the
/// page understands both shapes (`web/common/stores/socket.ts::_on_message`
/// goes straight to `on_message` for a string and brotli-decompresses a binary).
/// **A debug box still reads both**: the option decides the reply, never what
/// the loop can hear (`common/src/socket.rs::run_socket`), so the talebox client
/// core — which sends brotli when its config says so — is answered by a dev box
/// too. Both crossed pairs keep working: a release box with a dev bundle (the
/// page sniffs the frame), and a debug box with a release bundle (text is always
/// understood). A release build keeps the brotli wire, which is what the format
/// is for at size.
fn socket_opts(user: &UserClaims) -> SocketOpts {
	SocketOpts {
		brotli: !cfg!(debug_assertions),
		conf: Some(conf()),
		// A stream stays open long after the request that authenticated
		// it; without this a revoked phone keeps reading until its TTL.
		valid: Some(auth::revoke::still_valid(user)),
	}
}

/// **The roster a picker draws** — every screen that is up at `now`, each row
/// served with the box's own `age_ms` ([`db::cue::Stage::json_at`]) and its
/// `device` spliced in. **One spelling for the read and the notice**
/// (`Chunk::Stages`, `Chunk::Stage`): the list a page is pushed is exactly the
/// list it would have read, so the two cannot drift.
fn roster(db: &LockedAtomic<DB>, now: u64) -> Vec<Value> {
	db::read(db)
		.screens_up(now)
		.into_iter()
		.map(|(device, stage)| {
			let mut row = stage.json_at(now);
			if let Value::Object(row) = &mut row {
				row.insert("device".into(), Value::String(device.into()));
			}
			row
		})
		.collect()
}

/// …and `{n}`, the step back.
fn step_back(hit: &Hit<'_, Chunk>) -> Result<usize, String> {
	hit.parse("n", |v| format!("'{v}' is not a step back"))
}

/// **How long one resource's notice waits for its burst to finish**
/// (`docs/vidni.md` §7.1).
///
/// The owner's trace of a pause: the hand's press and the screen's own echo of
/// it landed **2 ms apart**, each an applied write, each moving the row a picker
/// draws (`db::cue::StageWrite::listed`) — so each pushed the row *and* the
/// whole roster, ~1 KB to every socket, twice inside one blink. This window
/// folds that burst into one frame per resource: the last value wins.
///
/// **40 ms is short enough that a person cannot see it** — the row and the list
/// a page ends up holding are the ones it would have drawn — and it is orders
/// below the page's clock tick (1 s, `apps/talebox/cue_age.js::CLOCK_TICK_MS`)
/// and a screen's beat (15 s, `db::cue::STAGE_BEAT_MS`), so no notice ever
/// waits for a tick. It is long enough to swallow an echo's round trip on a
/// slow phone, which the trace's 2 ms is the fast case of. **The price is
/// named**: a notice is late by at most this much, and the read
/// (`Chunk::Stages`, `stage/{device}`'s own read) is untouched for a page that
/// cannot wait.
pub(crate) const NOTICE_FOLD: Duration = Duration::from_millis(40);

/// **One resource's notice, held for the window** — its last value and the
/// connection the last write came from.
struct Pending {
	message: ResourceMessage,
	/// The connection the write came from: the frame leaves through its
	/// `SocketCtx`, and `claim` decides whether that one connection's echo is
	/// skipped.
	writer: SocketCtx,
	/// **`true` for `stage/{device}`, `false` for the roster.** A row notice is
	/// its writer's reply in another frame, so it is claimed (`notify`); a
	/// roster is a list, and the hand that moved it must see it (`broadcast`,
	/// `c92b38d9`).
	claim: bool,
	/// When this resource's window closes. **The first write's window, never the
	/// last's**: a stream of writes cannot push a notice out forever, so the
	/// delay is bounded by [`NOTICE_FOLD`].
	due: tokio::time::Instant,
}

/// **The box-side notice coalescer** (`docs/vidni.md` §7.1): the
/// `stage/{device}` and `stage` notices of applied writes landing inside
/// [`NOTICE_FOLD`] leave as **one value frame per resource**, carrying the last
/// write's value.
///
/// **Why per database and not per connection.** A notice is not for the writer:
/// the row reaches every other screen reading that device and the roster reaches
/// every picker, *including its author*. Two writes inside one window may come
/// from two connections — the owner's hand pressed and the owner's screen echoed
/// — and a buffer owned by one connection could only fold its own writes, which
/// is exactly the pair the trace shows. So the coalescer lives where the fanout
/// does, on the DB every socket shares ([`DB::notices`]), and the tick
/// ([`notices_service`]) sends through the writer's `SocketCtx`, whose
/// `tx_resource` is the channel all of them subscribed to.
///
/// **The skip law folded across connections, and why it still holds.**
/// `common/src/socket.rs::handle_resource` skips a value-carrying message whose
/// id this connection claimed (`SocketCtx::notify`), and the claim is *per id
/// and per connection*. Folding keeps exactly one id — the **last** write's —
/// and the entry keeps **that write's** connection, so the claim is made at the
/// tick, when the frame is about to leave:
///
///   - the last writer's connection claims the id and skips the row frame: its
///     reply *is* the row the last write left, because it was the last write;
///   - an earlier writer never claimed anything (its notice never left, and an
///     id nothing sent must not be left in its set), so it hears the frame —
///     which it must, its own reply is stale by the last write;
///   - the roster is broadcast by `claim: false` and reaches every socket,
///     writer or not, which is the law `c92b38d9` gave it.
///
/// So no socket is handed a row notice about another connection's write that it
/// would have skipped: the only socket that skips is the one whose reply already
/// carried the value.
///
/// **A held notice is replaced, never queued**, and only an applied write holds
/// one (`Chunk::Stage`'s `wrote.applied`): a refused act never reaches here and a
/// redelivered act applies nothing, so a tick can only send a value some applied
/// write built — "nothing happened" cannot become a stale push. And the
/// resources are separate keys, so a `stage/{device}` window never folds another
/// device's row: two screens moving are two rows.
#[derive(Clone, Default)]
pub(crate) struct Notices(Arc<NoticesInner>);

#[derive(Default)]
struct NoticesInner {
	/// One entry per resource, in the order the box would have sent them: a
	/// replacement keeps its slot, so a write's row notice still leaves before
	/// its roster (`the_presser_reads_its_own_accept`,
	/// `the_roster_notice_carries_the_list_the_read_answers_with`).
	held: Mutex<Vec<(String, Pending)>>,
	/// Wakes [`notices_service`] when a window opens; the deadlines are in
	/// `held`, and the task asks [`Notices::next_due`] after every wake.
	wake: Notify,
}

impl Notices {
	/// Hold `message` for its resource's window, replacing whatever that
	/// resource held: the last write's value wins, and the first write's
	/// deadline stands.
	pub(crate) fn hold(&self, message: ResourceMessage, writer: &SocketCtx, claim: bool) {
		let due = tokio::time::Instant::now() + NOTICE_FOLD;
		let resource = message.message.resource.clone();
		{
			let mut held = self.0.held.mlock();
			match held.iter_mut().find(|(name, _)| *name == resource) {
				Some((_, pending)) => {
					pending.message = message;
					pending.writer = writer.clone();
					pending.claim = claim;
				},
				None => held.push((resource, Pending {
					message,
					writer: writer.clone(),
					claim,
					due,
				})),
			}
		}
		self.0.wake.notify_one();
	}

	/// **The tick**: send every notice whose window has closed at `now`, in the
	/// order the writes would have sent them. The production clock is
	/// [`notices_service`]; a cell calls it as `tick` to be the window itself
	/// (the tests below), which is the seam that keeps the fold pinnable without
	/// a wall clock.
	pub(crate) fn flush(&self, now: tokio::time::Instant) {
		let due = {
			let mut held = self.0.held.mlock();
			let mut due = Vec::new();
			let mut waiting = Vec::new();
			for (resource, pending) in held.drain(..) {
				if pending.due <= now {
					due.push(pending);
				} else {
					waiting.push((resource, pending));
				}
			}
			*held = waiting;
			due
		};
		// Outside the lock: a send wakes every socket, and none of them should
		// wait on this bookkeeping.
		for pending in due {
			if pending.claim {
				pending.writer.notify(pending.message);
			} else {
				pending.writer.broadcast(pending.message);
			}
		}
	}

	/// When the next window closes — what [`notices_service`] sleeps until.
	fn next_due(&self) -> Option<tokio::time::Instant> {
		let held = self.0.held.mlock();
		held.iter().map(|(_, pending)| pending.due).min()
	}

	/// Resolves when something was held; [`Self::next_due`] is the other half of
	/// the tick's state machine.
	async fn woken(&self) { self.0.wake.notified().await; }
}

/// **The window's clock**: sends what the fold holds when its window closes.
/// Spawned by `serve::build` beside the claims reconciler, because the
/// coalescer lives on the DB every socket shares; listed in the service's
/// tasks, so a shutdown joins it like the rest.
pub(crate) async fn notices_service(
	db: LockedAtomic<DB>,
	mut shutdown_rx: watch::Receiver<()>,
) {
	loop {
		// A pointer copy; the guard is gone before anything below waits.
		let notices = db::read(&db).notices();
		let deadline = notices.next_due();
		tokio::select! {
			_ = shutdown_rx.changed() => break,
			_ = notices.woken() => {},
			_ = async {
				match deadline {
					Some(at) => tokio::time::sleep_until(at).await,
					None => std::future::pending::<()>().await,
				}
			} => notices.flush(tokio::time::Instant::now()),
		}
	}
}

/// …and `{root?}`, which a subtree view may leave off to mean "from mine".
fn root_id(hit: &Hit<'_, Chunk>) -> Result<Option<ChunkId>, String> {
	hit.parse_opt("root", |v| format!("'{v}' is not a ChunkId"))
}

/// A ping that names the hand that caused it.
///
/// Every message chunk pushes about a person's *act* goes out through here,
/// so [`ResourceMessage::author`] is that person and `common::push::news`
/// leaves their own devices out of the wake — a note you wrote must not ring
/// your phone. A ping the box makes for itself (a fold, an import, a heal)
/// names nobody, is built without this, and stays that way: the box's own name
/// is no registry row, so there is nobody to drop and nothing it owes a
/// device.
pub(crate) fn authored(message: ResourceMessage, author: &str) -> ResourceMessage {
	let mut message = message;
	message.author = Some(author.to_owned());
	message
}

/// Tells everyone with access that a chunk's value moved: the diff for
/// anyone holding the old value, the full view to refresh the rest, and a
/// `chunks` ping for anyone whose access changed with it.
///
/// `user` is the hand that wrote it, and every ping below carries them as its
/// `author` ([`authored`]) — the rule `common::push::news` reads, so the
/// writer's own device is not rung for their own write.
///
/// Runs after the write guard is gone; the view is built from the graph
/// the write itself handed back (`Landed::graph`), so it is the state
/// this edit produced and nothing is locked while it is built.
fn broadcast_edit(
	ctx: &SocketCtx,
	landed: Landed,
	user: &str,
	badges: &HashSet<ChunkId>,
) {
	let id = landed.chunk.chunk().id;
	// The guard has to be gone by now: the view below walks the saved
	// note's subtree, and under the write guard that walk is every reader
	// on the box waiting for it. `db::writing` is this thread's own count.
	if db::writing() {
		warn!(
			"The echo for {id} was built under the write guard — every reader waited on it."
		);
		#[cfg(test)]
		tests::ECHO_UNDER_GUARD.store(true, std::sync::atomic::Ordering::Relaxed);
	}
	let users = landed.chunk.access_users();
	// The diff's echo gets skipped (we already have the value),
	// the full view does come back around to refresh everything else
	ctx.notify(authored(
		(
			format!("chunks/{}/value/diff", id).as_str(),
			users.clone(),
			&landed.diff,
		)
			.into(),
		user,
	));
	// Badged like any read: the echo that refreshes everyone else's copy
	// must not be the one message that says a staged write is settled.
	ctx
		.tx_resource
		.send(authored(
			ResourceMessage::from((
				format!("chunks/{}", id).as_str(),
				users,
				&ChunkView::from((&*landed.graph, &landed.chunk, user, ViewType::Edit))
					.badge(badges),
			)),
			user,
		))
		.ok();

	if !landed.users_to_notify.is_empty() {
		ctx
			.tx_resource
			.send(authored(
				ResourceMessage::from(("chunks", landed.users_to_notify)),
				user,
			))
			.ok();
	}
}

/// **A patch's fields, assembled into the value they make of the note at
/// `id`** — and the base the write is judged against.
///
/// One function, two entrances: the socket's [`Chunk::Patch`] arm, and
/// [`crate::relay::Relay::take`], where a patch a pocket carried is
/// assembled at the pen it was carried to. Neither may grow its own copy —
/// the day two assemblies disagree, the value two replicas store is two
/// values.
///
/// `entry_base` is the `base` the author's *entry* carried, which is the
/// field the signature covers; [`dbchunk::Patch::base`] is the version
/// named *inside* the fields. For a journaled patch the two differ (the app
/// hangs none on the entry — [`Write::signed_base`]) and two that disagree
/// are two opinions about one write, said out loud rather than guessed
/// between.
///
/// The note standing there is the caller's answer to `get_chunk(id, user)` —
/// the same lookup a `views/*` request goes through. A note this writer may
/// not read is nothing to splice: an edit naming a base for it reaches the
/// write door's own `NotFound`, never a copy assembled here.
pub(crate) fn assemble_patch(
	db: &LockedAtomic<DB>,
	user: &str,
	id: ChunkId,
	raw: &str,
	entry_base: Option<&str>,
) -> Result<(String, Option<String>), String> {
	let patch: dbchunk::Patch = serde_json::from_str(raw).map_err(|err| {
		format!(
			"That isn't a patch ({err}). A patch is {{title, body, parents, \
			 access, base}}."
		)
	})?;
	// The base: the patch's own, or the request's, and two that disagree mean
	// the client and the entry are two opinions about one write — said out
	// loud rather than guessed between.
	let base = match (&patch.base, entry_base) {
		(Some(a), Some(b)) if a != b => {
			return Err(format!(
				"This patch was made against version {a} and the write names \
				 {b}. One of them is wrong, so nothing was changed."
			));
		},
		(Some(a), _) => Some(a.clone()),
		(None, b) => b.map(str::to_owned),
	};
	let current = db::read(db)
		.get_chunk(id, user)
		.map(|chunk| chunk.chunk().value.clone());
	if current.is_some() && base.is_none() {
		return Err(format!(
			"{id} is already here, so an edit needs the base it was made \
			 against. Nothing was changed."
		));
	}
	let value = patch.apply(id, current.as_deref())?;
	Ok((value, base))
}

/// One journaled write, as it arrived
pub(crate) struct Write {
	pub id: ChunkId,
	/// `chunks/<id>/value`, verbatim. Kept whole because a stage replays
	/// the write *as it arrived*, not as it landed here: if it conflicted
	/// locally that is this replica's opinion, and the owner forms its own.
	pub resource: String,
	pub value: String,
	/// What to write, when that is not what arrived. **A field patch**
	/// (`chunks/{id}/patch`, [`dbchunk::Patch`]) rides as fields and lands
	/// as the note the server assembles from them: the author's proof covers
	/// the patch it signed, and this is the block-and-all value it becomes.
	/// `None` is the ordinary whole-value write, where the two are one.
	pub applied: Option<String>,
	pub op: Option<String>,
	/// The version this write is judged against, which for a field patch
	/// is the one named *inside* the patch ([`dbchunk::Patch::base`]).
	pub base: Option<String>,
	/// The `base` exactly as the author's entry carried it — the field the
	/// signature covers. It differs from [`Self::base`] for every journaled
	/// patch: a patch names its base in its own fields, so the app hangs
	/// none on the entry ([`client::proto`], and the app's `base_for`
	/// refuses a patch) while `base` above is the version it is edited
	/// from. Rebuilding the proof against the wrong one is the "claims a
	/// device and doesn't prove it" refusal, so the two are separate
	/// fields and neither is guessed from the other.
	pub signed_base: Option<String>,
	/// The author's proof, as it arrived: the device's public half, the
	/// signature, and the clock the signature covers. All three or none —
	/// a client that doesn't journal sends none, and gets the door it had
	/// before D1.
	pub device: Option<String>,
	pub sig: Option<String>,
	pub at: Option<u64>,
}

/// Ok reply for a journaled write. `outcome` says what the owner did;
/// `seq` says which snapshot will make it durable, and is what the
/// client's journal keys its awaiting-durable tail on. Chapter 3 upgrades
/// that sequence from "sealed locally" to "K replicas hold it" without
/// moving a field.
fn outcome_reply(v: &OpOutcome) -> Result<Option<SocketMessage>, String> {
	Ok(Some((&json!(v)).into()))
}

/// What a refused write tells the person. The sentence when there is one
/// — a loop on line 1 is something they can act on, and the editor shows
/// this text as it is — and the error's name otherwise (`NotFound`,
/// `AuthError`), which clients match on.
///
/// Both halves are [`DbError`]'s own `Display` now. They used to be a
/// match here, and a `{:?}` fallback that printed `InvalidChunk("…")` at
/// anybody the match hadn't been taught about.
fn reason(err: &DbError) -> String { err.to_string() }
fn error_reply(err: &str) -> Result<Option<SocketMessage>, String> {
	Ok(Some((MessageType::Error, &err.to_string()).into()))
}

/// What a journaled write did, before it becomes a socket reply.
///
/// [`write_journaled`] used to hand back a message, which meant the only
/// thing that could ask "what happened?" was something holding a socket to
/// answer on. An entry that arrived in somebody's pocket has no socket and
/// still needs the answer — so the outcome is the value and the reply is
/// what one caller makes of it.
pub(crate) enum Journaled {
	/// The write landed — applied, created, a conflict copy, or a
	/// duplicate the ring already had.
	Landed(OpOutcome),
	/// It didn't land, and the reason is the client's to read:
	/// `NotFound`, `IdTaken`, `AuthError`, or a db error.
	Refused(String),
}

/// A write that landed, before `write_journaled`'s `record` stamps it
/// with the sequence that will seal it.
fn landed(outcome: Outcome, id: ChunkId, conflict_id: Option<ChunkId>) -> OpOutcome {
	OpOutcome {
		outcome,
		id,
		conflict_id,
		seq: None,
		staged: false,
	}
}

/// A write that came out of a client journal:
///
/// 1. op already applied → hand back what we did then (idempotent);
/// 1. id unknown, no base → create with the client-minted id;
/// 1. id known, no base → `IdTaken`, the client re-mints (creates never
///    conflict);
/// 1. base matches the current value → apply, as today;
/// 1. base stale → a conflict copy; the original is never touched.
///
/// Before any of them: **who wrote this?** An entry that carries a
/// signature is checked against `auth`'s registry, and an *unknown* device
/// is not a refusal — a member writing at a box that has never met their
/// phone is a Saturday at the campsite, not an intrusion, and the token is
/// still what says who they are. A proof that is *wrong* is the other
/// thing entirely: a signature that doesn't cover what it rode with, or a
/// key this box knows belongs to somebody else. Those are the two cheats a
/// carrier could try, and both are refused before anything is touched
/// (`auth::device::attribute`).
///
/// At a **stage** (`common::stage`) all five rules still run — the local
/// view is the point of the exercise, and a camper's note has to appear.
/// Two things change, and only two: the write is appended to this node's
/// stage journal on its way through, and the ack comes back marked
/// `staged` with **no sequence**. See [`OpOutcome::staged`] for why those
/// two go together and can never come apart.
///
/// An entry that arrived in somebody's pocket rather than on a socket
/// comes through here too, unchanged ([`crate::relay`]). What it does not
/// get is a second set of rules.
// The write's own context, one argument per fact it commits.
#[allow(
	clippy::too_many_arguments,
	reason = "the write's own context, one argument per fact it commits"
)]
pub(crate) fn write_journaled(
	w: Write,
	ctx: &SocketCtx,
	db: &LockedAtomic<DB>,
	user: &str,
	ip: ClientIp,
	staging: &Staging,
	staged: Option<String>,
	badges: &HashSet<ChunkId>,
) -> Result<Journaled, String> {
	let Write {
		id,
		resource,
		value,
		applied,
		op,
		base,
		signed_base,
		device,
		sig,
		at,
	} = w;

	// A verdict of `Staged` with nowhere to put the write is not a lesser
	// version of staging, it is silent loss. Refuse instead — `serve::build`
	// makes this unreachable by only electing the stage once the journal is
	// open, and the day that stops being true this says so.
	if staged.is_some() && staging.is_none() {
		return Err(
			"This node is a stage with no journal open, so it cannot take a write \
			 it would have to replay. Nothing was changed."
				.into(),
		);
	}
	// The write about to be taken is staged too, and the echo that refreshes
	// everyone else's copy must not be the one message that looks settled.
	let mut badges = badges.clone();
	if staged.is_some() {
		badges.insert(id);
	}
	// The op id ends up in the dedupe ring and in a chunk's title, so it
	// can't be arbitrary client-supplied text
	if let Some(op) = &op
		&& op.parse::<OpId>().is_err()
	{
		return Err(format!("'{op}' is not an op id"));
	}

	// Whose write is this, before we touch anything. The entry has to be
	// the author's byte for byte — the payload they signed is these fields
	// and a resource we tidied would verify against nothing.
	let entry = client::journal::Entry {
		op: op.clone().unwrap_or_default(),
		resource,
		value,
		// What the author signed, never the patch's resolved version.
		base: signed_base,
		queued_at: at.unwrap_or_default(),
		device,
		sig,
	};
	let signed = auth::device::attribute(&entry, user)?;
	let client::journal::Entry {
		resource,
		value,
		device,
		sig,
		..
	} = entry;

	// What is about to be written: the value itself, or — for a field patch
	// — the note the patch assembles to. The two differ, and every use below
	// says which it wants: the *entry* is what the author signed, and the
	// *applied* value is what the note becomes.
	let patched = applied.is_some();
	let applied = applied.unwrap_or_else(|| value.clone());

	// 1. A replay: the recorded outcome, relabelled so the client knows
	// this attempt changed nothing while still learning where it landed
	if let Some(op) = &op
		&& let Some(recorded) = db::read(db).op_seen(user, op)
	{
		log_actor_id("chunk_replay", ip.0, user, id.inner().into());
		// `..recorded` carries the *original* sequence: the replay is a
		// no-op, so waiting on a fresh one would be waiting on a seal
		// this write was never going to be in
		return Ok(Journaled::Landed(OpOutcome {
			outcome: Outcome::Duplicate,
			..recorded
		}));
	}

	// **Every stored note names its own id** (`docs/notes.md`, "Identity"),
	// and here is where every write that carries a value passes. The replay
	// door is above on purpose: an entry that already landed answers what it
	// answered then. What is checked is the bytes about to be stored — for a
	// patch, the note it assembled to.
	if let Some(why) = dbchunk::claim_error(&applied, id) {
		return Ok(Journaled::Refused(why));
	}

	// Stamps a landed write with the sequence that will seal it, records
	// it against the op, and wakes the seal loop so "seconds" is the RPO.
	//
	// The sequence is read *after* the write has committed, and that order
	// is the whole correctness of durable-ack: a seal that lands between
	// the commit and here snapshots a DB that already holds the write, so
	// the number handed back names a seal it is genuinely in. Read a
	// moment earlier and it could name the seal it just missed.
	//
	// The staged half is the same order for the same reason: the write is
	// journaled after it has landed locally and before the client is told
	// anything. A crash in that window loses the entry here, and the
	// client's own journal — which has had no ack — sends it again.
	//
	// The op the *fact* will carry: the author's own when the write was
	// journaled, and a minted one otherwise — a base-carrying write with no
	// op still needs a name for its fact, or a union would re-deliver it
	// forever.
	let fact_op = op.clone().unwrap_or_else(common::socket::mint_op);
	let journal_base = base.clone();
	// What the stage journal holds, when that is not the entry as it arrived.
	// A patch's proof covers the patch's own bytes, and what the owner needs
	// replayed is not those bytes but the note they assembled to — under the
	// name the owner knows it by. Wearing the patch's signature on a different
	// value would hand the owner an entry its own proof refuses, so a patched
	// write rides home unattributed: what has to land is the write.
	let (held_resource, held_value, held_device, held_sig) = if patched {
		(format!("chunks/{id}/value"), applied.clone(), None, None)
	} else {
		let device = device.clone();
		(resource.clone(), value.clone(), device, sig.clone())
	};
	let record = |db: &LockedAtomic<DB>, mut outcome: OpOutcome| {
		match (&staged, staging) {
			(Some(owner), Some(journal)) => {
				outcome.staged = true;
				// Deliberately not `pending_seq()`. A sequence is this node
				// promising a seal of its own will cover the write, and a stage's
				// seals cover nothing: it never publishes the head that would
				// make one true.
				outcome.seq = None;
				if let Some(op) = &op {
					// **The one guard in this crate that does not recover, on
					// purpose.** `accept_write` appends to a file: a panic under
					// this guard can leave a torn record, and recovering to
					// append *after* it would hand the owner an unreplayable
					// journal while the client clears its copy on our ack —
					// promise 2's silent loss, with a signature on it. Refusing
					// is right. What was wrong is that the refusal was silent:
					// once poisoned this stage declines every staged write for
					// everyone until a restart, and the only signal was the text
					// handed to whoever happened to write next.
					let held = journal
						.lock()
						.map_err(|_| {
							log::error!(
								"The stage journal is poisoned; this stage refuses staged \
								 writes until it is restarted."
							);
						})
						.and_then(|mut j| {
							// The author's proof rides along verbatim, clock included: a
							// stage that dropped it would hand the owner an entry nobody
							// can attribute, signed by nothing and carried by a Pi.
							j.accept_write(
								user,
								op,
								&held_resource,
								&held_value,
								journal_base.as_deref(),
								held_device.as_deref(),
								held_sig.as_deref(),
								at,
							)
							.map_err(|err| {
								warn!("Stage journal refused {op} for {user}: {err}");
							})
						});
					if held.is_err() {
						// The write is in the local view and nowhere durable. Say so
						// rather than acking it: an entry the client clears on our
						// word and we cannot replay is exactly the silent loss
						// promise 2 refuses.
						return Err(format!(
							"This node took '{resource}' for {owner}, which it can't \
							 reach, but couldn't write it to its stage journal. The \
							 edit is on screen and is NOT held — keep it in your own \
							 journal."
						));
					}
				}
			},
			_ => outcome.seq = conf().pending_seq(),
		}
		if let Some(op) = &op {
			db::write(db).op_record(user, op, outcome.clone());
		}
		// Provenance, once per landed write: the id column here is the
		// *device*, not the chunk — which note it was is already in the
		// `chunk_put`/`chunk_edit`/`chunk_conflict` beside it, and what this
		// record answers is which phone put it there.
		if let Some(device) = &signed {
			log_actor_id(
				"chunk_signed",
				ip.0,
				user,
				client::secret::device_num(device).unwrap_or(0) as u64,
			);
		}
		conf().notify_saved();
		Ok(outcome)
	};

	// 2. Create with the id the client minted. The insert is the check
	// (`DB::create`, one `&mut self`): looked up a moment earlier, an id
	// landing in the gap turned the create into an update. An id taken by
	// anyone's note is taken.
	let Some(base) = base else {
		let db_chunk = DBChunk::from((Some(id), applied.as_str(), user));
		let created = db::write(db).create_journaled(db_chunk, user, &fact_op);
		return match created {
			Ok(Some(users_to_notify)) => {
				ctx
					.tx_resource
					.send(authored(
						ResourceMessage::from(("chunks", users_to_notify)),
						user,
					))
					.ok();
				log_actor_id("chunk_put", ip.0, user, id.inner().into());
				Ok(Journaled::Landed(record(
					db,
					landed(Outcome::Created, id, None),
				)?))
			},
			// 3. A create whose id someone else got to first
			Ok(None) => Ok(Journaled::Refused("IdTaken".into())),
			Err(err) => Ok(Journaled::Refused(reason(&err))),
		};
	};
	// A base names a note the writer has seen; one we've never had is
	// nothing to fork from, and `fast_forward` answers `NotFound` for it
	// where it checks the base.

	// 4. Fast-forward: the writer had the current value, as today. The
	// base is checked where the value is applied, under the one write
	// guard (`DB::fast_forward`) — checked under a read lock a moment
	// earlier, a write landing in between was silently overwritten.
	// Bound the guard to this statement: recording the op below wants
	// the same lock.
	let db_chunk: DBChunk = (id, applied.as_str()).into();
	let updated = db::write(db).fast_forward_journaled(db_chunk, user, &base, &fact_op);
	match updated {
		Ok(Some(applied)) => {
			broadcast_edit(ctx, applied, user, &badges);
			log_actor_id("chunk_edit", ip.0, user, id.inner().into());
			return Ok(Journaled::Landed(record(
				db,
				landed(Outcome::Applied, id, None),
			)?));
		},
		// Stale: the conflict path below
		Ok(None) => {},
		// Taken by a note this user can't see: same answer as missing
		Err(DbError::NotFound) => return Ok(Journaled::Refused("NotFound".into())),
		Err(err) => {
			log_actor_id("chunk_edit_error", ip.0, user, id.inner().into());
			return Ok(Journaled::Refused(reason(&err)));
		},
	}

	// 5. Stale base. Nothing is merged and nothing is lost: the write
	// lands beside the original, as a copy the writer owns. The copy's id
	// is derived from the op that lost, so every replica that folds this
	// write computes the same one (`db::conflict`); the fact the log keeps
	// is the loser itself, which is what lets a fold reproduce the copy
	// without ever seeing a local choice.
	//
	// Readers don't get a copy — offline or not, they were never allowed
	// to write, and a copy would be a write we invented for them.
	let writable = db::read(db)
		.get_chunk(id, user)
		.is_some_and(|v| v.has_access(&(user.to_owned(), Access::Write).into()));
	if !writable {
		log_actor_id("chunk_edit_error", ip.0, user, id.inner().into());
		return Ok(Journaled::Refused("AuthError".into()));
	}

	// The write as it would have stood: the record the detail comes from,
	// whole — owner, stamps and all — so the copy is a function of a fact,
	// not of this box's clock.
	let now = common::utils::get_secs();
	let loser = ChunkRecord {
		id,
		value: applied.clone(),
		owner: user.to_owned(),
		created: now,
		modified: now,
	};
	let copy = DBChunk::from(conflict::copy_of(&loser, user, &fact_op));
	let conflict_id = copy.chunk().id;
	let mut users = copy.access_users();
	let users_to_notify =
		match db::write(db).land_conflict(&loser, copy, &base, &fact_op, user) {
			Ok(v) => v,
			Err(err) => return Ok(Journaled::Refused(reason(&err))),
		};
	users.extend(users_to_notify);
	// Everyone who can see either side hears about it, the writer included
	// (they're the one with an inbox to refresh)
	if let Some(original) = db::read(db).get_chunk_(id) {
		users.extend(original.access_users());
	}
	ctx
		.tx_resource
		.send(authored(ResourceMessage::from(("chunks", users)), user))
		.ok();

	log_actor_id("chunk_conflict", ip.0, user, id.inner().into());
	// The row above says one fork happened. A note that keeps forking is a
	// different fact and nothing else carries it: the inbox is scoped to a
	// member, and the screen's count of these rows is all-time telemetry
	// (`slepau/vreji/src/safety.rs::Conflicts`). Said once, in the log.
	unhealable::forked(id.inner().into());
	log_actor_id("chunk_put", ip.0, user, conflict_id.inner().into());
	// A conflict copy *is* the write landing, as a copy — so it seals like
	// any other write, and the entry waits for that seal like any other
	Ok(Journaled::Landed(record(
		db,
		landed(Outcome::Conflict, id, Some(conflict_id)),
	)?))
}

#[cfg(test)]
mod tests {
	use std::{
		collections::HashSet,
		net::{IpAddr, Ipv4Addr},
		sync::{
			Arc, RwLock,
			atomic::{AtomicBool, Ordering},
		},
	};

	use client::secret::DeviceKey;
	use common::utils::{LockRecover, fnv1a};
	use tokio::sync::broadcast;

	use super::*;
	use crate::{db::conflict::conflict_value, test_env::note};

	/// The note `test_setup` seeds: john's, shared with nina. Every write in
	/// these tests that means "that note, changed" is this fixture with the
	/// change on it — [`crate::test_env::note`] has the format's rules, and a
	/// hand-written literal here would be a second copy of them.
	fn seeded() -> crate::test_env::Fixture { note("Notes").share("nina r") }

	/// Set by `broadcast_edit` if an echo was ever built with the write
	/// guard still held — see `an_edit_echo_is_built_after_the_guard`.
	pub(super) static ECHO_UNDER_GUARD: AtomicBool = AtomicBool::new(false);

	fn test_ip() -> ClientIp { ClientIp(IpAddr::V4(Ipv4Addr::LOCALHOST)) }

	/// An ordinary node's dispatch: it holds its own pen, so no stage and
	/// no journal. Shadows the real one so every test that isn't about
	/// shared-stage mode reads exactly as it did before there was one.
	/// The fence the shadow dispatch and the staged one hold: a box named
	/// kilim that holds `chunk` and fences nothing — which is every test box
	/// except the one in `flipped` below.
	fn fence() -> Fence { Fence::solo("kilim", "chunk") }

	fn dispatch(
		m: SocketMessage,
		ctx: &SocketCtx,
		db: &LockedAtomic<DB>,
		user_claims: &UserClaims,
		ip: ClientIp,
	) -> Result<Option<SocketMessage>, String> {
		let out = in_window(m, ctx, db, user_claims, ip);
		// The window closes behind a write the cell is not about: what a box with
		// a little time in it would have sent. A cell about the burst itself
		// dispatches with [`in_window`] twice and ends it with [`tick`].
		tick(db);
		out
	}

	/// **The box's dispatch with the fold's tick *not* fired**: two of these in a
	/// row are two writes inside one window, which is the burst the fold is for
	/// (`NOTICE_FOLD`). End the window with [`tick`].
	fn in_window(
		m: SocketMessage,
		ctx: &SocketCtx,
		db: &LockedAtomic<DB>,
		user_claims: &UserClaims,
		ip: ClientIp,
	) -> Result<Option<SocketMessage>, String> {
		super::dispatch(m, ctx, db, user_claims, ip, &None, None, &fence())
	}

	/// **The window's tick, as a cell**: every held notice is due one
	/// [`NOTICE_FOLD`] after it was held, so the cell passes that moment — the
	/// timer without a wall clock.
	fn tick(db: &LockedAtomic<DB>) {
		db.rlock().notices().flush(tokio::time::Instant::now() + NOTICE_FOLD);
	}

	/// DB with one chunk owned by john, readable by nina, invisible to poca
	fn test_setup() -> (
		LockedAtomic<DB>,
		SocketCtx,
		broadcast::Receiver<ResourceMessage>,
	) {
		// The home first: test vreji logging stays out of the dev database, and
		// enrolments out of whatever registry the dev box reads — the box's own
		// home is emptied once per process, so the table is wiped before any
		// test in this binary can enrol into it.
		crate::test_env::own_home();

		let (tx_resource, rx_resource) = broadcast::channel(16);
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		db.wlock()
			.set_chunk(seeded().chunk("john"), "john")
			.unwrap();
		(db, SocketCtx::new(tx_resource), rx_resource)
	}

	fn user(name: &str) -> UserClaims {
		UserClaims {
			user: name.into(),
			..Default::default()
		}
	}

	fn msg(resource: &str) -> SocketMessage {
		SocketMessage {
			resource: resource.into(),
			..Default::default()
		}
	}

	/// The id of the one seeded chunk
	fn seed_id(db: &LockedAtomic<DB>) -> ChunkId {
		db.rlock().get_chunks("john").first().unwrap().chunk().id
	}

	/// **A screen's beat, as `stage/{device}` carries it** (`docs/vidni.md` §7.1):
	/// one act naming **only the clock the device owns** — `position`, `duration`,
	/// `playing` (when the element's own state changed) and the device's own
	/// `sampled_at` anchor beside them. A beat that restated `kind`/`source`/
	/// `index` would be a hand's fields written by the device, which is the one
	/// restatement §7.1 forbids and the bug this pass removes.
	fn stage_act(at: u64, position: f64, playing: bool) -> String {
		stage_sample(at, at, position, playing)
	}

	/// A beat with an explicit **device sample clock** — a cell that wants the row's
	/// `sampled_at` to move independently of the act's own clock (`db::cue::ListedRow`
	/// draws it, so an anchor is a fact a picker reads).
	fn stage_sample(at: u64, sampled_at: u64, position: f64, playing: bool) -> String {
		json!({
			"at": at,
			"by": "nunup_batum",
			"bed": {
				"position": position,
				"duration": 242.0,
				"playing": playing,
				"sampled_at": sampled_at,
			},
		})
		.to_string()
	}

	/// Parses a reply's value as JSON
	fn value_json(r: &SocketMessage) -> Value {
		serde_json::from_str(r.value.as_deref().unwrap()).unwrap()
	}

	/// A journaled write, the way the app's journal sends one
	fn write(
		id: ChunkId,
		value: &str,
		op: Option<&str>,
		base: Option<&str>,
	) -> SocketMessage {
		SocketMessage {
			resource: format!("chunks/{id}/value"),
			value: Some(value.into()),
			op: op.map(Into::into),
			base: base.map(Into::into),
			..Default::default()
		}
	}

	/// The same write, signed — the way a phone that has a key sends one.
	/// Built as the entry the author journals, because that is the thing a
	/// signature covers.
	fn signed_write(
		id: ChunkId,
		value: &str,
		op: &str,
		base: Option<&str>,
		key: &DeviceKey,
	) -> SocketMessage {
		let mut entry = client::journal::Entry {
			op: op.into(),
			resource: format!("chunks/{id}/value"),
			value: value.into(),
			base: base.map(Into::into),
			queued_at: 1_700_000_000,
			..Default::default()
		};
		entry.sign(key);
		SocketMessage::write(&entry)
	}

	/// A device this box knows is `user`'s
	fn device_of(user: &str) -> DeviceKey {
		let key = DeviceKey::mint();
		auth::device::enroll(key.public(), user);
		key
	}

	/// The base marker a client holds for a chunk: its `value_hash`
	fn base_of(db: &LockedAtomic<DB>, id: ChunkId) -> String {
		fnv1a(&value_of(db, id)).to_string()
	}

	fn value_of(db: &LockedAtomic<DB>, id: ChunkId) -> String {
		db.rlock().get_chunk_(id).unwrap().chunk().value.clone()
	}

	/// **The echo of an edit is built after the write guard.** The Edit
	/// view walks the saved note's subtree; built inside the guard, every
	/// reader on the box waits for that walk on every plain save. `Landed`
	/// carries the post-write graph precisely so the guard can be dropped
	/// first — and a `match` on the write's result keeps it alive for the
	/// whole arm. All three doors: the plain edit, a restore, a journaled
	/// fast-forward.
	#[test]
	fn an_edit_echo_is_built_after_the_guard() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		ECHO_UNDER_GUARD.store(false, Ordering::Relaxed);
		let m = SocketMessage {
			resource: format!("chunks/{id}/value"),
			value: Some(seeded().under(id).body("one\n").value()),
			..Default::default()
		};
		let r = dispatch(m, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(r._type, Some(MessageType::Ok));
		let m = SocketMessage {
			resource: format!("chunks/{id}/history/0"),
			value: Some("".into()),
			..Default::default()
		};
		let r = dispatch(m, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(r._type, Some(MessageType::Ok));
		let base = base_of(&db, id);
		let r = dispatch(
			write(
				id,
				&seeded().under(id).body("two\n").value(),
				Some("babab_dabab"),
				Some(&base),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r)["outcome"], "applied");
		assert!(
			!ECHO_UNDER_GUARD.load(Ordering::Relaxed),
			"an echo was built with the write guard still held"
		);
	}

	/// **A loop is refused in a sentence, on both doors.** The editor
	/// shows the reply's text as it is, so it has to name the parent that
	/// loops and read like a person wrote it — not a debug print of the
	/// error enum.
	#[test]
	fn a_loop_is_refused_in_a_sentence() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let before = value_of(&db, id);
		let child = ChunkId::default();
		dispatch(
			write(
				child,
				&note("Child").under(child).parent(id).value(),
				Some("babab_dabab"),
				None,
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		let looped = seeded().under(id).parent(child).value();

		// The plain door
		let m = SocketMessage {
			resource: format!("chunks/{id}/value"),
			value: Some(looped.clone()),
			..Default::default()
		};
		let r = dispatch(m, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));
		let why = r.value.clone().unwrap_or_default();
		assert!(
			why.contains(&child.to_quint()),
			"names the parent that loops: {why}"
		);
		assert!(
			!why.contains("InvalidChunk(") && !why.contains("Custom("),
			"a sentence, not a debug print: {why}"
		);

		// The journaled door says the same
		let base = base_of(&db, id);
		let r = dispatch(
			write(id, &looped, Some("dabab_babab"), Some(&base)),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));
		assert_eq!(r.value.unwrap_or_default(), why, "both doors say the same");
		assert_eq!(value_of(&db, id), before, "nothing moved");
	}

	/// `chunks/<id>/value/diff` is the name a diff is *pushed* under, never
	/// one a socket can ask for: a request for it was answered with the
	/// whole value under the diff's name, and a client applying that as a
	/// diff garbles its editor. Anything past `value` is refused by name,
	/// reads and writes alike — and the same for a step back.
	#[test]
	fn a_request_past_value_is_refused_not_answered_with_the_value() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);

		let why = dispatch(
			msg(&format!("chunks/{id}/value/diff")),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.expect_err("a refusal, not the value");
		assert!(why.contains("diff"), "names what was asked for: {why}");
		assert!(!why.contains("Notes"), "never the value: {why}");

		// A write past `value` is refused the same way, and nothing moves
		let before = value_of(&db, id);
		let m = SocketMessage {
			resource: format!("chunks/{id}/value/diff"),
			value: Some("# Overwritten\n".into()),
			..Default::default()
		};
		dispatch(m, &ctx, &db, &user("john"), test_ip())
			.expect_err("a write past value is refused");
		assert_eq!(value_of(&db, id), before, "nothing moved");

		// The sibling: a step back with something after it
		dispatch(
			msg(&format!("chunks/{id}/history/0/diff")),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.expect_err("a request past a step back is refused");
	}

	// Journaled writes: op-id dedupe, client-minted creates, conflicts

	#[test]
	fn a_create_uses_the_client_minted_id() {
		let (db, ctx, mut rx) = test_setup();
		let id = ChunkId::default();
		let value = note("Offline").under(id).value();
		let r = dispatch(
			write(id, &value, Some("babab_dabab"), None),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(
			value_json(&r),
			json!({"outcome": "created", "id": id.to_quint()})
		);
		assert_eq!(value_of(&db, id), value);
		// Access changed for john, so his views get a ping
		let ping = rx.try_recv().unwrap();
		assert_eq!(ping.message.resource, "chunks");
	}

	#[test]
	fn a_replayed_op_applies_once() {
		let (db, ctx, _rx) = test_setup();
		let id = ChunkId::default();
		let offline = note("Offline").under(id).value();
		let m = write(id, &offline, Some("babab_dabab"), None);
		dispatch(m.clone(), &ctx, &db, &user("john"), test_ip()).unwrap();

		// The retry after an ambiguous failure carries the same op. Even
		// with a different value it must not apply again.
		let r = dispatch(
			write(
				id,
				&note("Sent twice").under(id).value(),
				Some("babab_dabab"),
				None,
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		// Relabelled, but still says where the write landed
		assert_eq!(
			value_json(&r),
			json!({"outcome": "duplicate", "id": id.to_quint()})
		);
		assert_eq!(value_of(&db, id), offline);
	}

	#[test]
	fn a_replay_reports_the_sequence_it_was_recorded_under() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		// What a node that seals recorded for this op the first time round
		db.wlock().op_record("john", "babab_dabab", OpOutcome {
			outcome: Outcome::Applied,
			id,
			conflict_id: None,
			seq: Some(5),
			staged: false,
		});
		let r = dispatch(
			write(
				id,
				&seeded().under(id).body("twice\n").value(),
				Some("babab_dabab"),
				Some("1"),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		// A fresh sequence here would have the client waiting on a seal this
		// write was never going to be in
		assert_eq!(
			value_json(&r),
			json!({"outcome": "duplicate", "id": id.to_quint(), "seq": 5})
		);
	}

	#[test]
	fn a_node_that_doesnt_seal_promises_nothing() {
		let (db, ctx, _rx) = test_setup();
		// No seal loop in this process, so the resource answers `null` and
		// an outcome carries no sequence: the client's entry clears at ack
		let r = dispatch(msg("sealed"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r), json!(null));

		let id = ChunkId::default();
		let r = dispatch(
			write(
				id,
				&note("Offline").under(id).value(),
				Some("babab_dabab"),
				None,
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(
			value_json(&r),
			json!({"outcome": "created", "id": id.to_quint()})
		);
	}

	#[test]
	fn an_op_is_only_a_replay_for_its_own_user() {
		let (db, ctx, _rx) = test_setup();
		let id = ChunkId::default();
		dispatch(
			write(
				id,
				&note("John's").under(id).value(),
				Some("babab_dabab"),
				None,
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap();
		// nina minting the same op id is a different write entirely; the id
		// is taken, so she re-mints
		let r = dispatch(
			write(
				id,
				&note("Nina's").under(id).value(),
				Some("babab_dabab"),
				None,
			),
			&ctx,
			&db,
			&user("nina"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));
		assert_eq!(value_json(&r), json!("IdTaken"));
	}

	#[test]
	fn a_create_on_a_taken_id_is_refused() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let before = value_of(&db, id);
		let r = dispatch(
			write(
				id,
				&note("Mine now").under(id).value(),
				Some("babab_dabab"),
				None,
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r), json!("IdTaken"));
		assert_eq!(value_of(&db, id), before);
		// Refused writes aren't recorded: the client re-mints and retries
		assert_eq!(db.rlock().op_seen("john", "babab_dabab"), None);
	}

	#[test]
	fn an_edit_against_an_unknown_id_is_not_found() {
		let (db, ctx, _rx) = test_setup();
		let id = ChunkId::default();
		let r = dispatch(
			write(
				id,
				&note("Ghost").under(id).value(),
				Some("babab_dabab"),
				Some("1"),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r), json!("NotFound"));
	}

	#[test]
	fn a_matching_base_fast_forwards() {
		let (db, ctx, mut rx) = test_setup();
		let id = seed_id(&db);
		let value = seeded().under(id).body("Hello :)\n").value();
		let r = dispatch(
			write(id, &value, Some("babab_dabab"), Some(&base_of(&db, id))),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(
			value_json(&r),
			json!({"outcome": "applied", "id": id.to_quint()})
		);
		assert_eq!(value_of(&db, id), value);
		// Same broadcasts as a plain edit: diff then full view
		assert_eq!(
			rx.try_recv().unwrap().message.resource,
			format!("chunks/{id}/value/diff")
		);
		assert_eq!(
			rx.try_recv().unwrap().message.resource,
			format!("chunks/{id}")
		);
	}

	#[test]
	fn a_stale_base_makes_a_conflict_copy() {
		let (db, ctx, mut rx) = test_setup();
		let id = seed_id(&db);
		let original = value_of(&db, id);

		let r = dispatch(
			write(
				id,
				&seeded().under(id).body("written on the train\n").value(),
				Some("babab_dabab"),
				Some(&fnv1a("something else").to_string()),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();

		let v = value_json(&r);
		assert_eq!(v["outcome"], "conflict");
		assert_eq!(v["id"], id.to_quint());
		let copy_id: ChunkId = v["conflict_id"].as_str().unwrap().parse().unwrap();

		// The original is untouched: nothing merged, nothing lost
		assert_eq!(value_of(&db, id), original);

		// The copy is the writer's, carries the marker, keeps their text,
		// and hangs off the original so it surfaces in place
		let copy = db.rlock().get_chunk(copy_id, "john").unwrap();
		assert_eq!(copy.chunk().owner, "john");
		assert!(copy.chunk().value.contains("written on the train"));
		assert_eq!(
			crate::db::dbchunk::claim_of(&copy.chunk().value).as_deref(),
			Some(copy_id.to_quint().as_str()),
			"the copy names itself, never the note it forked from"
		);
		assert_eq!(
			copy.get_prop::<String>(CONFLICT_OF).as_deref(),
			Some(id.to_quint().as_str())
		);
		assert_eq!(
			copy
				.get_prop::<String>("title")
				.map(|v| v.trim().to_owned()),
			Some("Notes (babab_dabab)".to_owned())
		);
		assert_eq!(
			db.rlock().parents(copy_id, None)[0].chunk().id,
			id,
			"the copy is a child of the original"
		);

		// Both sides' authors hear about it, the writer included: they're
		// the one with an inbox to refresh
		let ping = rx.try_recv().unwrap();
		assert_eq!(ping.message.resource, "chunks");
		assert_eq!(
			ping.users,
			Some(HashSet::from(["john".to_string(), "nina".to_string()]))
		);
	}

	#[test]
	fn a_second_stale_write_is_a_second_copy() {
		// Coalescing keeps this to one copy per resource per reunion, but
		// two genuinely separate ops must not overwrite each other
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let stale = fnv1a("something else").to_string();
		for op in ["babab_dabab", "lusab_babad"] {
			dispatch(
				write(
					id,
					&seeded().under(id).body("draft\n").value(),
					Some(op),
					Some(&stale),
				),
				&ctx,
				&db,
				&user("john"),
				test_ip(),
			)
			.unwrap();
		}
		let r = dispatch(msg("views/conflicts"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r).as_array().unwrap().len(), 2);
	}

	#[test]
	fn a_reader_gets_an_error_not_a_copy() {
		// A copy for someone who was never allowed to write would be a
		// write we invented for them
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let r = dispatch(
			write(
				id,
				&seeded().under(id).body("nina was here\n").value(),
				Some("babab_dabab"),
				Some(&fnv1a("something else").to_string()),
			),
			&ctx,
			&db,
			&user("nina"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r), json!("AuthError"));
		assert_eq!(db.rlock().get_chunks("nina").len(), 1);
	}

	#[test]
	fn a_bad_op_id_is_refused() {
		let (db, ctx, _rx) = test_setup();
		// The op lands in the dedupe ring and in a copy's title, so it
		// can't be arbitrary client text
		let id = seed_id(&db);
		assert_eq!(
			dispatch(
				write(
					id,
					&note("x").under(id).value(),
					Some("../../etc/passwd"),
					None
				),
				&ctx,
				&db,
				&user("john"),
				test_ip()
			),
			Err("'../../etc/passwd' is not an op id".into())
		);
	}

	#[test]
	fn a_base_without_an_op_still_conflicts() {
		// Base checking doesn't require journaling; only dedupe does
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let r = dispatch(
			write(
				id,
				&seeded().under(id).body("stale\n").value(),
				None,
				Some(&fnv1a("something else").to_string()),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r)["outcome"], "conflict");
	}

	// Signed writes: the signature buys provenance, and refuses the two
	// things a carrier could try

	#[test]
	fn a_signed_write_lands_like_any_other() {
		let (db, ctx, _rx) = test_setup();
		let key = device_of("john");
		let id = seed_id(&db);
		let base = base_of(&db, id);
		let r = dispatch(
			signed_write(
				id,
				&seeded().under(id).body("tent\n").value(),
				"babab_dabab",
				Some(&base),
				&key,
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(
			value_json(&r)["outcome"],
			"applied",
			"a proof buys provenance, never a different code path"
		);
		assert!(value_of(&db, id).contains("tent"));
	}

	#[test]
	fn a_forged_signature_is_refused() {
		let (db, ctx, _rx) = test_setup();
		let key = device_of("john");
		let id = seed_id(&db);
		let before = value_of(&db, id);
		let mut m = signed_write(
			id,
			&seeded().under(id).body("tent\n").value(),
			"babab_dabab",
			Some(&base_of(&db, id)),
			&key,
		);
		// Somebody rewrites the note on the way home. The signature covers
		// the value, so it stops covering this one.
		m.value = Some(seeded().under(id).body("no tent\n").value());

		let err = dispatch(m, &ctx, &db, &user("john"), test_ip()).unwrap_err();
		assert!(err.contains("prove"), "{err}");
		assert_eq!(value_of(&db, id), before, "nothing was changed");
		assert!(
			db.rlock().op_seen("john", "babab_dabab").is_none(),
			"and the op is still unspent, so the real write can still land"
		);
	}

	#[test]
	fn a_device_that_is_someone_elses_is_refused() {
		let (db, ctx, _rx) = test_setup();
		let key = device_of("nina");
		let id = seed_id(&db);
		let before = value_of(&db, id);
		// John's token, nina's phone: one of them is lying, and the box
		// doesn't have to guess which to know it isn't taking this.
		let err = dispatch(
			signed_write(
				id,
				&seeded().under(id).body("tent\n").value(),
				"babab_dabab",
				Some(&base_of(&db, id)),
				&key,
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap_err();
		assert!(err.contains("nina"), "{err}");
		assert_eq!(value_of(&db, id), before, "nothing was changed");
	}

	#[test]
	fn a_device_this_box_has_never_seen_still_writes() {
		let (db, ctx, _rx) = test_setup();
		// Minted, never enrolled here: john's phone at a box it has never
		// logged into is a Saturday at the campsite, not an intrusion.
		let key = DeviceKey::mint();
		let id = seed_id(&db);
		let r = dispatch(
			signed_write(
				id,
				&seeded().under(id).body("tent\n").value(),
				"babab_dabab",
				Some(&base_of(&db, id)),
				&key,
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r)["outcome"], "applied");
		assert!(value_of(&db, id).contains("tent"));
	}

	#[test]
	fn an_unsigned_write_is_the_one_it_was_before_d1() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		// No device, no signature, no clock — today's browser, and the token
		// is still the whole of what says who this is.
		let r = dispatch(
			write(
				id,
				&seeded().under(id).body("tent\n").value(),
				Some("babab_dabab"),
				Some(&base_of(&db, id)),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r)["outcome"], "applied");
		assert!(value_of(&db, id).contains("tent"));
	}

	#[test]
	fn views_conflicts_only_lists_copies() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let r = dispatch(msg("views/conflicts"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r).as_array().unwrap().len(), 0);

		dispatch(
			write(
				id,
				&seeded().under(id).body("stale\n").value(),
				Some("babab_dabab"),
				Some(&fnv1a("something else").to_string()),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap();

		let r = dispatch(msg("views/conflicts"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(v.as_array().unwrap().len(), 1);
		assert_eq!(v[0]["conflict_of"], id.to_quint());

		// The copy carries the writer's text verbatim, share line included,
		// so the collaborator who has to help resolve it sees it too
		let r = dispatch(msg("views/conflicts"), &ctx, &db, &user("nina"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r).as_array().unwrap().len(), 1);

		// Someone with no access to either side sees nothing
		let r = dispatch(msg("views/conflicts"), &ctx, &db, &user("poca"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r).as_array().unwrap().len(), 0);
	}

	#[test]
	fn conflict_value_keeps_existing_parents() {
		let original: ChunkId = "lusab_babad".parse().unwrap();
		let copy: ChunkId = "dabab_babab".parse().unwrap();
		let kajir: ChunkId = "kajir_kajir".parse().unwrap();
		let v = conflict_value(
			&note("Note")
				.parent(kajir)
				.body("body\n")
				.under(original)
				.value(),
			original,
			copy,
			"babab_dabab",
		);
		assert_eq!(
			v,
			note("Note (babab_dabab)")
				.under(copy)
				.parents(&[kajir, original])
				.body("body\n")
				.conflict_of(original)
				.value()
		);
		// A value with no title line still gets a parent, a claim and a marker
		let v = conflict_value("just text", original, copy, "babab_dabab");
		assert_eq!(
			v,
			note("Conflict (babab_dabab)")
				.under(copy)
				.parent(original)
				.body("just text")
				.conflict_of(original)
				.value()
		);
	}

	// The claim: every stored note names its own id (`docs/notes.md`,
	// "Identity"), on every door that carries a value.

	/// **A write that doesn't name its note is refused, loudly.** A value
	/// with no claim and a claim for somebody else's note are two different
	/// mistakes and both get a sentence; neither moves a byte, and neither
	/// spends the op, so the client can fix it and send it again.
	#[test]
	fn a_write_that_doesnt_name_its_note_is_refused() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let before = value_of(&db, id);

		// No claim, on the plain door
		let m = SocketMessage {
			resource: format!("chunks/{id}/value"),
			value: Some("# Notes\nno claim at all\n".into()),
			..Default::default()
		};
		let r = dispatch(m, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));
		let why = r.value.clone().unwrap_or_default();
		assert!(why.contains("doesn't say which note it is"), "{why}");
		assert!(
			why.contains(&id.to_quint()),
			"and says which id it wanted: {why}"
		);

		// …and the journaled one, in the same words
		let r = dispatch(
			write(
				id,
				"# Notes\nno claim\n",
				Some("babab_dabab"),
				Some(&base_of(&db, id)),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));
		assert_eq!(r.value.unwrap_or_default(), why, "both doors say the same");

		// A claim that disagrees with the note being written
		let other = ChunkId::default();
		let r = dispatch(
			write(
				id,
				&note("Notes").under(other).value(),
				Some("dabab_babab"),
				Some(&base_of(&db, id)),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));
		let why = r.value.unwrap_or_default();
		assert!(why.contains(&other.to_quint()), "names the claim: {why}");
		assert!(why.contains(&id.to_quint()), "and the note: {why}");

		assert_eq!(value_of(&db, id), before, "nothing moved");
		assert_eq!(
			db.rlock().op_seen("john", "babab_dabab"),
			None,
			"a refused write is not recorded — the client fixes it and re-sends"
		);
	}

	// **The field patch** (`chunks/{id}/patch`, `docs/notes.md`, "Writes are
	// field-shaped"): the fields a client changed, and the block it never saw
	// kept the way it was.

	/// One patch, as a socket message
	fn patch(id: ChunkId, fields: Value) -> SocketMessage {
		SocketMessage {
			resource: format!("chunks/{id}/patch"),
			value: Some(fields.to_string()),
			..Default::default()
		}
	}

	/// **A patch edits the fields and nothing else.** The title, the body and
	/// the parents are the client's; the claim, the shares and every prop the
	/// editor was never shown come through untouched.
	#[test]
	fn a_patch_edits_the_fields_and_keeps_the_block() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let start = note("Notes")
			.share("nina r")
			.under(id)
			.prop("album", "v1")
			.body("the old words\n");
		let base = start.value();
		dispatch(
			SocketMessage {
				resource: format!("chunks/{id}/value"),
				value: Some(base.clone()),
				..Default::default()
			},
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap();

		let span: ChunkId = "kajir_kajir".parse().unwrap();
		let r = dispatch(
			patch(
				id,
				json!({
					"title": "Notes for the trip",
					"parents": [span.to_quint()],
					"base": fnv1a(&base).to_string(),
				}),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r)["outcome"], "applied");

		let after = value_of(&db, id);
		assert!(after.starts_with("# Notes for the trip\n"), "{after}");
		for kept in [
			"the old words",
			"share: nina r",
			&format!("id: {id}"),
			&format!("parents: {span}"),
			"album: v1",
		] {
			assert!(after.contains(kept), "'{kept}' was lost:\n{after}");
		}
		// The body is a field like any other, and replacing it never reflows
		// what it didn't come for
		let r = dispatch(
			patch(
				id,
				json!({
					"body": "the new words\n",
					"base": fnv1a(&after).to_string(),
				}),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r)["outcome"], "applied");
		let after = value_of(&db, id);
		assert!(after.contains("the new words"), "{after}");
		assert!(!after.contains("the old words"), "{after}");
		for kept in ["share: nina r", "album: v1", &format!("id: {id}")] {
			assert!(after.contains(kept), "'{kept}' was lost:\n{after}");
		}

		// …and the view hands a client the fields, never the block
		let r = dispatch(
			msg(&format!("chunks/{id}")),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		let v = value_json(&r);
		assert_eq!(v["body"], json!("the new words\n"));
		assert_eq!(v["props"]["title"], json!("Notes for the trip"));
		assert_eq!(v["props"]["parents"], json!([span.to_quint()]));
		assert_eq!(v["props"]["album"], json!("v1"));
	}

	/// **A patch of a version that moved on is a conflict copy**, exactly as a
	/// whole-value write would be: the base is what decides, not the shape of
	/// the request.
	#[test]
	fn a_stale_patch_makes_a_conflict_copy() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let r = dispatch(
			patch(
				id,
				json!({
					"title": "Mine",
					"base": fnv1a("something else").to_string(),
				}),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		let out = value_json(&r);
		assert_eq!(out["outcome"], "conflict");
		let copy: ChunkId = out["conflict_id"].as_str().unwrap().parse().unwrap();
		let copy = db.rlock().get_chunk(copy, "john").unwrap();
		assert!(copy.chunk().value.starts_with("# Mine ("));
		assert!(
			copy.chunk().value.contains("share: nina r"),
			"the copy is assembled from the note, shares and all: {}",
			copy.chunk().value
		);
		assert_eq!(
			crate::db::dbchunk::claim_of(&copy.chunk().value),
			Some(copy.chunk().id.to_quint())
		);
	}

	/// **A patch can be a birth.** A field editor creating a note sends the
	/// fields and the id it minted (the path names it); the block the note is
	/// born with is built, claim and all.
	#[test]
	fn a_patch_on_an_unknown_id_is_a_create() {
		let (db, ctx, _rx) = test_setup();
		let id = ChunkId::default();
		let r = dispatch(
			patch(id, json!({"title": "New", "body": "from the app\n"})),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r)["outcome"], "created");
		assert_eq!(
			value_of(&db, id),
			note("New").under(id).body("from the app\n").value()
		);
	}

	/// **A patch names who a note is shared with.** The owner moves the share
	/// set, and the claim, the body and every prop stay byte for byte: access
	/// is one more block splice, not a rebuild.
	#[test]
	fn a_patch_names_who_a_note_is_shared_with() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let before = value_of(&db, id);
		let r = dispatch(
			patch(
				id,
				json!({
					"access": [
						{"user": "nina", "access": "Admin"},
						{"user": "poca", "access": "Read"},
					],
					"base": base_of(&db, id),
				}),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r)["outcome"], "applied");
		let after = value_of(&db, id);
		assert!(after.contains("share: nina a, poca r"), "{after}");
		// The one thing it changed is the share line
		assert_eq!(
			before.replace("share: nina r\n", "share: nina a, poca r\n"),
			after
		);
	}

	/// **Access is the owner's and an admin's to move, and the fence stands
	/// where the write lands.** A `w` holder may edit the words — that is what
	/// `w` grants — but naming a *different* share set is refused with the
	/// boundary word clients match on, and the value does not move.
	#[test]
	fn a_write_holders_patch_may_not_move_access() {
		let (db, ctx, _rx) = test_setup();
		let id = ChunkId::default();
		db.wlock()
			.set_chunk(
				note("Notes").under(id).share("nina w").chunk("john"),
				"john",
			)
			.unwrap();

		// The same holder's patch *without* access lands
		let r = dispatch(
			patch(
				id,
				json!({"body": "nina's words\n", "base": base_of(&db, id)}),
			),
			&ctx,
			&db,
			&user("nina"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r)["outcome"], "applied");

		// Naming a new share set is refused, and nothing moves
		let before = value_of(&db, id);
		let r = dispatch(
			patch(
				id,
				json!({
					"access": [{"user": "poca", "access": "Read"}],
					"base": base_of(&db, id),
				}),
			),
			&ctx,
			&db,
			&user("nina"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));
		assert!(
			r.value.as_deref().unwrap_or_default().contains("AuthError"),
			"the boundary word clients match on is the answer: {:?}",
			r.value
		);
		assert_eq!(value_of(&db, id), before);
	}

	/// **A moved access set wakes the users it moved.** The patch goes down the
	/// ordinary journaled path, so `put_chunk`'s `access_diff` finds the users
	/// who gained access and the resource push is sent — the same door a
	/// whole-value write uses (`ends.rs`).
	#[test]
	fn a_patch_that_moves_access_wakes_the_users_it_moved() {
		let (db, ctx, mut rx) = test_setup();
		let id = seed_id(&db);
		dispatch(
			patch(
				id,
				json!({
					"access": [
						{"user": "nina", "access": "Read"},
						{"user": "poca", "access": "Read"},
					],
					"base": base_of(&db, id),
				}),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		let mut woke_poca = false;
		while let Ok(m) = rx.try_recv() {
			if m.message.resource == "chunks" {
				woke_poca = m.users.as_ref().is_some_and(|u| u.contains("poca"));
			}
		}
		assert!(woke_poca, "the user who gained access was not woken");
	}

	/// **`deny_unknown_fields` still refuses a made-up field by name.**
	#[test]
	fn a_patch_refuses_a_field_this_door_doesnt_have() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let before = value_of(&db, id);
		let r = dispatch(
			patch(id, json!({"acl": "nina r", "base": base_of(&db, id)})),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.expect_err("an unknown field is refused by name");
		assert!(r.contains("acl"), "{r}");
		assert_eq!(value_of(&db, id), before);
	}

	/// What a patch refuses, and it refuses all of it: a body that isn't a
	/// patch at all, a field this door doesn't know, a parent that isn't an id,
	/// an edit that names no version, and a note with no title to be born with.
	#[test]
	fn a_patch_that_asks_for_something_else_is_refused() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let before = value_of(&db, id);
		let base = base_of(&db, id);

		// Not JSON at all
		let r = dispatch(
			SocketMessage {
				resource: format!("chunks/{id}/patch"),
				value: Some("just words".into()),
				..Default::default()
			},
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.expect_err("a patch is a JSON object; anything else is refused");
		assert!(r.contains("patch"), "{r}");

		// A field this door doesn't have: `id` is the server's to keep, and a
		// client that thinks otherwise is told so by name
		let r = dispatch(
			patch(id, json!({"id": "babab_dabab", "base": base})),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.expect_err("an unknown field is refused by name");
		assert!(r.contains("id"), "{r}");

		// A parent that is not an id
		let r = dispatch(
			patch(id, json!({"parents": ["nina"], "base": base})),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.expect_err("parents are ids");
		assert!(r.contains("nina"), "{r}");

		// An edit that names no version
		let r = dispatch(
			patch(id, json!({"title": "Overwrite"})),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.expect_err("an edit needs the base it was made against");
		assert!(r.contains("base"), "{r}");

		// A birth with no title
		let r = dispatch(
			patch(
				ChunkId::default(),
				json!({"body": "words without a line 1\n"}),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.expect_err("a new note needs a title");
		assert!(r.contains("title"), "{r}");

		assert_eq!(value_of(&db, id), before, "nothing moved");
	}

	/// **A patch is a write like any other** — it lands in the history, in the
	/// dedupe ring and in the echo, because what goes down the write path is a
	/// value write and not a second kind of edit.
	#[test]
	fn a_patch_seals_and_echoes_like_any_write() {
		let (db, ctx, mut rx) = test_setup();
		let id = seed_id(&db);
		let r = dispatch(
			SocketMessage {
				op: Some("babab_dabab".into()),
				..patch(id, json!({"title": "Renamed", "base": base_of(&db, id)}))
			},
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r)["outcome"], "applied");
		let diff = rx.try_recv().unwrap();
		assert_eq!(diff.message.resource, format!("chunks/{id}/value/diff"));
		let view = rx.try_recv().unwrap();
		assert_eq!(view.message.resource, format!("chunks/{id}"));
		assert_eq!(value_json(&view.message)["props"]["title"], "Renamed");

		// It is a step back, and the op is spent
		let guard = db.rlock();
		let steps = guard.history(id, "john").unwrap();
		assert_eq!(steps.len(), 1, "the value it replaced is one step back");
		assert!(guard.op_seen("john", "babab_dabab").is_some());
		drop(guard);

		// …and re-sending it is a duplicate, not a second edit
		let r = dispatch(
			SocketMessage {
				op: Some("babab_dabab".into()),
				..patch(
					id,
					json!({"title": "Renamed twice", "base": base_of(&db, id)}),
				)
			},
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r)["outcome"], "duplicate");
	}

	#[test]
	fn unknown_resource_errors() {
		let (db, ctx, _rx) = test_setup();
		assert_eq!(
			dispatch(msg("nope"), &ctx, &db, &user("john"), test_ip()),
			Err("Resource 'nope' not recognized".into())
		);
	}

	#[test]
	fn bare_chunks_is_not_served() {
		let (db, ctx, _rx) = test_setup();
		assert_eq!(
			dispatch(msg("chunks"), &ctx, &db, &user("john"), test_ip()),
			Ok(None)
		);
	}

	#[test]
	fn invalid_chunk_id_errors() {
		let (db, ctx, _rx) = test_setup();
		assert_eq!(
			dispatch(
				msg("chunks/nope/value"),
				&ctx,
				&db,
				&user("john"),
				test_ip()
			),
			Err("'nope' is not a ChunkId".into())
		);
	}

	#[test]
	fn get_chunk_view() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let r = dispatch(
			msg(&format!("chunks/{id}")),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		let v = value_json(&r);
		assert_eq!(v["owner"], "john");
		// The Edit view doesn't include the value itself, just its hash — and
		// the body, as a field, because the editor opens on it
		assert!(v.get("value").is_none());
		assert_eq!(v["body"], json!(""));
		assert_eq!(v["props"]["title"], json!("Notes"));
		assert_eq!(
			v["value_hash"],
			json!(common::utils::fnv1a(&value_of(&db, id)).to_string())
		);
	}

	#[test]
	fn get_chunk_value() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		for (who, expected) in [("john", true), ("nina", true), ("poca", false)] {
			let r = dispatch(
				msg(&format!("chunks/{id}/value")),
				&ctx,
				&db,
				&user(who),
				test_ip(),
			)
			.unwrap()
			.unwrap();
			if expected {
				assert_eq!(
					serde_json::from_str::<String>(r.value.as_deref().unwrap()).unwrap(),
					value_of(&db, id),
					"{who} should read the value"
				);
			} else {
				// No access looks exactly like a missing chunk
				assert_eq!(r._type, Some(MessageType::Error));
				assert_eq!(r.value.as_deref(), Some("\"NotFound\""));
			}
		}
	}

	/// Socket reads were the unlogged majority; `chunk_view` is the fix.
	/// Both read arms (`chunks/<id>` and `chunks/<id>/value`) must leave a
	/// record — so each one is read by a *different* user, and both have to
	/// show up. Counting records instead would pass with one arm logging
	/// twice, or with another test in this binary reading the same id.
	#[test]
	fn socket_reads_log_chunk_view() {
		let (db, ctx, _rx) = test_setup();
		let since = common::test_env::own_home_since();
		let id = seed_id(&db);
		let id_quint = id.to_quint();

		// Edit-view read (`chunks/<id>`), by the owner
		dispatch(
			msg(&format!("chunks/{id}")),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap();
		// Value read (`chunks/<id>/value`), by the reader it's shared with
		dispatch(
			msg(&format!("chunks/{id}/value")),
			&ctx,
			&db,
			&user("nina"),
			test_ip(),
		)
		.unwrap();

		let readers: Vec<_> = common::test_env::logged_since("chunk_view", since)
			.into_iter()
			.filter(|v| v.id.as_deref() == Some(&id_quint))
			.filter_map(|v| v.user)
			.collect();
		assert!(
			readers.iter().any(|u| u == "john"),
			"the edit-view read should log chunk_view, got {readers:?}"
		);
		assert!(
			readers.iter().any(|u| u == "nina"),
			"the value read should log chunk_view, got {readers:?}"
		);
	}

	#[test]
	fn edit_broadcasts_diff_and_view() {
		let (db, ctx, mut rx) = test_setup();
		let id = seed_id(&db);
		let everyone = Some(HashSet::from(["john".to_string(), "nina".to_string()]));
		let value = seeded().under(id).body("Hello :)\n").value();

		let m = SocketMessage {
			resource: format!("chunks/{id}/value"),
			value: Some(value.clone()),
			..Default::default()
		};
		let r = dispatch(m, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(r._type, Some(MessageType::Ok));

		// DB was updated
		assert_eq!(value_of(&db, id), value);

		// First broadcast: the diff, scoped to users with access
		let diff = rx.try_recv().unwrap();
		assert_eq!(diff.message.resource, format!("chunks/{id}/value/diff"));
		assert_eq!(diff.users, everyone);
		let ops = serde_json::from_str::<Vec<String>>(&diff.message.value.unwrap()).unwrap();
		assert!(
			ops.contains(&"AHello :)".to_string()),
			"the new body line is the one insert: {ops:?}"
		);
		assert!(
			!ops
				.iter()
				.any(|op| op.starts_with('A') && op.contains("id:")),
			"the block never moved: {ops:?}"
		);

		// Second broadcast: the full view, same scoping, with the new value's hash
		let view = rx.try_recv().unwrap();
		assert_eq!(view.message.resource, format!("chunks/{id}"));
		assert_eq!(view.users, everyone);
		let v: Value = serde_json::from_str(&view.message.value.unwrap()).unwrap();
		assert_eq!(
			v["value_hash"],
			json!(common::utils::fnv1a(&value_of(&db, id)).to_string())
		);
		assert_eq!(v["body"], json!("Hello :)\n"));

		// Access didn't change, so no "chunks" list ping
		assert!(rx.try_recv().is_err());
	}

	/// **A note carries the hand that wrote it.** `common::push::news` wakes
	/// everyone a ping names but its `author`, so that rule only holds where
	/// the emitter puts the writer on the wire. Chunk left `author` unset, so a
	/// writer's own phone was armed by their own note and only the client hid
	/// it — this pins the emit boundary the audit found open.
	#[test]
	fn a_persons_write_names_its_author() {
		let (db, ctx, mut rx) = test_setup();
		let id = seed_id(&db);
		let m = SocketMessage {
			resource: format!("chunks/{id}/value"),
			value: Some(seeded().under(id).body("Hello :)\n").value()),
			..Default::default()
		};
		dispatch(m, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();

		// Both frames an edit pushes — the diff and the full view — are john's
		// act, and the emitter has to name john on each.
		for _ in 0..2 {
			let ping = rx.try_recv().unwrap();
			assert_eq!(
				ping.author.as_deref(),
				Some("john"),
				"the writer must be the author on the wire"
			);
			match common::push::news(&ping) {
				Some(common::push::Audience::Users(users)) => {
					assert!(!users.contains("john"), "your own note never wakes you");
					assert!(users.contains("nina"), "everyone else still hears it");
				},
				other => panic!("a person's write is news for the rest: {other:?}"),
			}
		}
	}

	/// The steps back over the socket: the list, one step's value, and a
	/// restore that broadcasts like any edit — the mount refreshes the
	/// file the same way it does for every other write.
	#[test]
	fn history_lists_reads_and_restores_over_the_socket() {
		let (db, ctx, mut rx) = test_setup();
		let id = seed_id(&db);
		let before = value_of(&db, id);
		let edit = SocketMessage {
			resource: format!("chunks/{id}/value"),
			value: Some(seeded().under(id).body("Hello :)\n").value()),
			..Default::default()
		};
		dispatch(edit, &ctx, &db, &user("john"), test_ip()).unwrap();
		while rx.try_recv().is_ok() {}

		// The list, newest first — nina reads it too
		let r = dispatch(
			msg(&format!("chunks/{id}/history")),
			&ctx,
			&db,
			&user("nina"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		let steps = value_json(&r);
		assert_eq!(steps.as_array().unwrap().len(), 1);
		assert_eq!(steps[0]["n"], json!(0));
		assert_eq!(steps[0]["by"], json!("john"));
		assert_eq!(steps[0]["title"], json!("Notes"));

		// One step's value, the way `chunks/<id>/value` answers
		let r = dispatch(
			msg(&format!("chunks/{id}/history/0")),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r), json!(before));

		// Nobody else sees it at all
		let r = dispatch(
			msg(&format!("chunks/{id}/history")),
			&ctx,
			&db,
			&user("poca"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));

		// A restore: any value on the step's resource
		let restore = SocketMessage {
			resource: format!("chunks/{id}/history/0"),
			value: Some("".into()),
			..Default::default()
		};
		let r = dispatch(restore, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(r._type, Some(MessageType::Ok));
		assert_eq!(value_of(&db, id), before);
		// …broadcast like the edit it is: the diff, then the view
		let diff = rx.try_recv().unwrap();
		assert_eq!(diff.message.resource, format!("chunks/{id}/value/diff"));
		let view = rx.try_recv().unwrap();
		assert_eq!(view.message.resource, format!("chunks/{id}"));
		// …and it is itself a step back now
		let r = dispatch(
			msg(&format!("chunks/{id}/history")),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r).as_array().unwrap().len(), 2);
	}

	/// `views/trash`: a delete is the newest step of a note that is gone,
	/// listed for its owner, and gone from the list once it is back.
	#[test]
	fn views_trash_lists_what_was_deleted() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let before = value_of(&db, id);
		let r = dispatch(msg("views/trash"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r), json!([]));

		db.wlock().del_chunk(HashSet::from([id]), "john").unwrap();
		let r = dispatch(msg("views/trash"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let rows = value_json(&r);
		assert_eq!(rows.as_array().unwrap().len(), 1);
		assert_eq!(rows[0]["id"], json!(id.to_quint()));
		assert_eq!(rows[0]["title"], json!("Notes"));
		// nina could read it; the trash is still john's own
		let r = dispatch(msg("views/trash"), &ctx, &db, &user("nina"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r), json!([]));

		let restore = SocketMessage {
			resource: format!("chunks/{id}/history/0"),
			value: Some("".into()),
			..Default::default()
		};
		let r = dispatch(restore, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(r._type, Some(MessageType::Ok));
		assert_eq!(value_of(&db, id), before);
		let r = dispatch(msg("views/trash"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r), json!([]));
	}

	#[test]
	fn edit_without_access_errors() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let before = value_of(&db, id);
		let m = SocketMessage {
			resource: format!("chunks/{id}/value"),
			value: Some(seeded().under(id).body("hacked\n").value()),
			..Default::default()
		};
		let r = dispatch(m, &ctx, &db, &user("poca"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));
		// And the value is untouched
		assert_eq!(value_of(&db, id), before);
	}

	#[test]
	fn views_notes() {
		let (db, ctx, _rx) = test_setup();
		let r = dispatch(msg("views/notes"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let rows = value_json(&r);
		assert_eq!(rows.as_array().unwrap().len(), 1);
		assert_eq!(
			rows[0]["unread"], true,
			"john has read nothing, so his one note is unread"
		);

		let r = dispatch(msg("views/notes"), &ctx, &db, &user("poca"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r).as_array().unwrap().len(), 0);
	}

	/// **A `views/notes` row names its note and its owner.** A listing that does
	/// not name its rows is not a listing — and this row already pays for a
	/// `body` excerpt, so it read the note and then refused the one string that
	/// says what it is called. The title rides in `props`, beside the people a
	/// card's corner draws (`views_notes_carries_its_people` below); the row is
	/// otherwise what it always was: the short excerpt, `modified`, `unread`,
	/// its `owner` (the card's corner says *whose note this is*,
	/// `comps/faces.js`), and neither `value_hash` (a client is not writing this
	/// row back) nor `props_dynamic` (the folded `modified` a well needs).
	///
	/// A value whose line 1 is no heading has no fields at all — no title to
	/// carry, and the card draws none. That shape predates the title and is
	/// pinned so it does not drift.
	#[test]
	fn views_notes_names_its_rows() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);

		// A draft: line 1 is no heading, so no fields and no title.
		let draft = DBChunk::from((ChunkId::default(), "just words, no heading\n", "john"));
		let draft_id = draft.chunk().id;
		db.wlock().set_chunk(draft, "john").unwrap();

		let r = dispatch(msg("views/notes"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let rows = value_json(&r);
		let row = |id: ChunkId| {
			rows
				.as_array()
				.unwrap()
				.iter()
				.find(|row| row["id"] == json!(id))
				.cloned()
				.unwrap_or_else(|| panic!("no views/notes row for {id:?}"))
		};

		let note = row(id);
		assert_eq!(note["owner"], "john", "the row names the note's owner");
		assert_eq!(note["props"]["title"], "Notes", "the row names its note");
		assert_eq!(note["body"], "", "the seeded note's body, as an excerpt");
		assert!(note["modified"].is_u64(), "modified still rides the row");
		assert_eq!(note["unread"], true, "and so does unread");
		assert!(note.get("value_hash").is_none(), "no hash to write back");
		assert!(note.get("props_dynamic").is_none(), "no folded modified");

		let draft = row(draft_id);
		assert!(
			draft["props"]["title"].as_str().unwrap_or("").is_empty(),
			"a heading-less value has no title to name it with"
		);
	}

	/// **A `views/notes` row carries the owner its corner draws — and the
	/// shares the share picker names.** The card's corner says *whose note this
	/// is* — the owner's one face, read off `owner` (`ChunkCard.svelte` via
	/// `comps/faces.js`); this arm once carried the title alone, so a note
	/// shared with anyone but its owner drew an empty corner (the owner,
	/// 2026-10-06: *how come no faces show up in Notes view?*). The shares ride
	/// so the editor's share picker can offer every name the rows it is handed
	/// mention (`apps/chunk/pages/fields.js::row_people` via
	/// `FieldEditor.svelte`'s `share_names`), in the very shape a well's row
	/// carries them (`dbchunk.rs::extract`, the *expanded* list: `w` implies
	/// `r`). A `public` share rides with them; a note with no `share:` line
	/// carries no `access` at all.
	#[test]
	fn views_notes_carries_its_people() {
		let (db, ctx, _rx) = test_setup();
		let seeded_id = seed_id(&db);

		let public = note("Announced").share("public r");
		let public_id = public.id();
		db.wlock().set_chunk(public.chunk("john"), "john").unwrap();

		let private = note("Private");
		let private_id = private.id();
		db.wlock().set_chunk(private.chunk("john"), "john").unwrap();

		let r = dispatch(msg("views/notes"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let rows = value_json(&r);
		let row = |id: ChunkId| {
			rows
				.as_array()
				.unwrap()
				.iter()
				.find(|row| row["id"] == json!(id))
				.cloned()
				.unwrap_or_else(|| panic!("no views/notes row for {id:?}"))
		};
		// The access list as sorted `(user, level)` pairs: the JSON array is a
		// `HashSet`'s, so its order is not the assertion.
		let shares = |row: &Value| -> Vec<(String, String)> {
			let mut pairs: Vec<(String, String)> = row["props"]["access"]
				.as_array()
				.expect("the row carries its shares")
				.iter()
				.map(|e| {
					(
						e["user"].as_str().unwrap().to_string(),
						e["access"].as_str().unwrap().to_string(),
					)
				})
				.collect();
			pairs.sort();
			pairs
		};

		// The seeded note is john's, shared with nina read (`seeded()`).
		assert_eq!(
			shares(&row(seeded_id)),
			vec![("nina".to_string(), "Read".to_string())],
			"nina's share rides the row, expanded"
		);
		// A public share rides with the people — the corner's mark reads it.
		assert_eq!(
			shares(&row(public_id)),
			vec![("public".to_string(), "Read".to_string())],
			"the public share rides too"
		);
		// And a note nobody else can see carries no access at all.
		let private = row(private_id);
		assert_eq!(
			private["props"]["title"], "Private",
			"its title still rides"
		);
		assert!(
			private["props"].get("access").is_none(),
			"no shares, no access key — the corner names the owner alone"
		);
	}

	/// **The member's own mark and reads, over the socket** — the member's
	/// alone. A member who has never marked is answered `place: null`, which
	/// the client reads as "everything is new" (`docs/notes.md`, "What is new
	/// for me"); `reads` is their per-note rows, keyed by quint.
	#[test]
	fn views_mark_is_the_members_own() {
		let (db, ctx, _rx) = test_setup();
		let r = dispatch(msg("views/mark"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(v["place"], Value::Null, "nothing marked yet");
		assert_eq!(v["reads"], json!({}), "and nothing read yet");

		// A place and a read ride their own rows.
		let id = seed_id(&db);
		db.wlock().mark("john", 100);
		db.wlock().read_note("john", id, 100);
		let r = dispatch(msg("views/mark"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(v["place"], 100, "the place john wrote");
		assert_eq!(
			v["reads"][id.to_quint()],
			100,
			"and john's read for the note he opened"
		);

		// Anna's page reads her own, never john's.
		let r = dispatch(msg("views/mark"), &ctx, &db, &user("poca"), test_ip())
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(v["place"], Value::Null, "a mark is only its own");
		assert_eq!(v["reads"], json!({}), "and so are its reads");
	}

	#[test]
	fn views_well() {
		let (db, ctx, _rx) = test_setup();
		let r = dispatch(msg("views/well"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		// GraphView serializes as [value, children?]
		assert_eq!(value_json(&r)[1].as_array().unwrap().len(), 1);
	}

	#[test]
	fn views_needs_a_name() {
		let (db, ctx, _rx) = test_setup();
		assert_eq!(
			dispatch(msg("views"), &ctx, &db, &user("john"), test_ip()),
			Err("View needs a name".into())
		);
	}

	#[test]
	fn user_resource_has_note_stats() {
		let (db, ctx, _rx) = test_setup();
		let r = dispatch(msg("user"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(v["user"], "john");
		assert_eq!(v["notes_visible"], 1);
		assert_eq!(v["notes_owned"], 1);
		assert_eq!(v["notes_owned_public"], 0);
	}

	// The public tier over the socket. A logged-out socket must answer
	// exactly what a logged-out HTTP request answers — no more.

	/// Seeds a chunk shared with `public`, returns its id
	fn seed_public(db: &LockedAtomic<DB>) -> ChunkId {
		let fixture = note("Public").body("Hello world\n").share("public r");
		let id = fixture.id();
		db.wlock().set_chunk(fixture.chunk("john"), "john").unwrap();
		id
	}

	#[test]
	fn a_logged_out_socket_reads_a_shared_chunk_by_id() {
		let (db, ctx, _rx) = test_setup();
		// john's unshared note, before a second one muddies `seed_id`
		let id_private = seed_id(&db);
		let id_public = seed_public(&db);

		let r = dispatch(
			msg(&format!("chunks/{id_public}")),
			&ctx,
			&db,
			&user("public"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r)["id"], json!(id_public.to_quint()));

		let r = dispatch(
			msg(&format!("chunks/{id_public}/value")),
			&ctx,
			&db,
			&user("public"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert!(value_json(&r).as_str().unwrap().contains("Hello world"));

		// Anything not shared is NotFound, same as over HTTP
		let r = dispatch(
			msg(&format!("chunks/{id_private}")),
			&ctx,
			&db,
			&user("public"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));
	}

	#[test]
	fn a_logged_out_socket_gets_no_views_and_no_writes() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_public(&db);
		let before = value_of(&db, id);

		// No listing, no graph, no inbox
		for view in ["views/notes", "views/conflicts"] {
			let r = dispatch(msg(view), &ctx, &db, &user("public"), test_ip())
				.unwrap()
				.unwrap();
			assert_eq!(
				value_json(&r).as_array().unwrap().len(),
				0,
				"'{view}' must stay empty for a logged-out socket"
			);
		}
		let r = dispatch(msg("views/well"), &ctx, &db, &user("public"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(
			value_json(&r),
			json!([null]),
			"the well has no children to walk for public"
		);

		// A plain edit, and a journaled one, both refused
		let r = dispatch(
			SocketMessage {
				resource: format!("chunks/{id}/value"),
				value: Some(
					note("Public")
						.under(id)
						.body("defaced\n")
						.share("public r")
						.value(),
				),
				..Default::default()
			},
			&ctx,
			&db,
			&user("public"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));

		let base = base_of(&db, id);
		let r = dispatch(
			write(
				id,
				&note("Public").under(id).body("defaced\n").value(),
				Some("babab_dabab"),
				Some(&base),
			),
			&ctx,
			&db,
			&user("public"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));

		// A create, too — an unknown id is the one write that doesn't need
		// access to anything that already exists
		let theirs = ChunkId::default();
		let r = dispatch(
			write(
				theirs,
				&note("Theirs").under(theirs).value(),
				Some("babab_dabaf"),
				None,
			),
			&ctx,
			&db,
			&user("public"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));

		assert_eq!(value_of(&db, id), before, "nothing public sent landed");
		assert_eq!(db.rlock().get_chunks("public").len(), 0);
	}

	#[test]
	fn a_logged_out_socket_is_told_nothing_about_the_pool() {
		let (db, ctx, _rx) = test_setup();
		assert!(
			dispatch(msg(SEALED), &ctx, &db, &user("public"), test_ip()).is_err(),
			"the node's sealed sequence isn't public"
		);
		assert!(dispatch(msg(SEALED), &ctx, &db, &user("john"), test_ip()).is_ok());
	}

	// ── the Pi at the campsite ───────────────────────────────────────
	//
	// The fence's verdict is `common::stage`'s business and is pinned
	// there; what these pin is what chunk *does* with a `Staged` one — the
	// write lands, the journal holds it, and the ack says provisional.

	/// A stage's dispatch: a scratch journal and a foreign owner.
	fn staging_at(what: &str) -> (Staging, std::path::PathBuf) {
		let dir =
			std::env::temp_dir().join(format!("chunk_stage_{}_{what}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		let journal = Journal::open(&dir).unwrap();
		(Some(Arc::new(Mutex::new(journal))), dir)
	}

	fn staged_dispatch(
		m: SocketMessage,
		ctx: &SocketCtx,
		db: &LockedAtomic<DB>,
		user_claims: &UserClaims,
		staging: &Staging,
	) -> Result<Option<SocketMessage>, String> {
		super::dispatch(
			m,
			ctx,
			db,
			user_claims,
			test_ip(),
			staging,
			Some("kilim".to_string()),
			&fence(),
		)
	}

	#[test]
	fn a_staged_write_is_acked_provisional_never_durable() {
		let (db, ctx, _rx) = test_setup();
		let (staging, dir) = staging_at("provisional");
		let id = seed_id(&db);
		let base = base_of(&db, id);

		let r = staged_dispatch(
			write(
				id,
				&note("Packing list").under(id).body("tent\n").value(),
				Some("babab_dabab"),
				Some(&base),
			),
			&ctx,
			&db,
			&user("john"),
			&staging,
		)
		.unwrap()
		.unwrap();
		let out = value_json(&r);

		assert_eq!(out["outcome"], json!("applied"), "campers see their notes");
		assert_eq!(
			out["staged"],
			json!(true),
			"editing home-owned history is provisional and badged"
		);
		assert_eq!(
			out.get("seq"),
			None,
			"a sequence is this node promising a seal of its own will cover the \
			 write, and a stage never publishes the head that would make one \
			 true: {out}"
		);
		assert!(
			value_of(&db, id).contains("tent"),
			"the optimistic local view is the whole point"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn a_staged_write_is_held_for_the_drive_home() {
		let (db, ctx, _rx) = test_setup();
		let (staging, dir) = staging_at("held");
		let id = seed_id(&db);
		let base = base_of(&db, id);

		staged_dispatch(
			write(
				id,
				&note("Packing list").under(id).body("tent\n").value(),
				Some("babab_dabab"),
				Some(&base),
			),
			&ctx,
			&db,
			&user("john"),
			&staging,
		)
		.unwrap();

		// On disk, under this camper's name, as it arrived — the resource and
		// base the *owner* will judge, not the one this replica landed on.
		let held = Journal::open(&dir).unwrap();
		let tail = held.tail("john");
		assert_eq!(tail.len(), 1);
		assert_eq!(tail[0].op, "babab_dabab");
		assert_eq!(tail[0].resource, format!("chunks/{id}/value"));
		assert_eq!(tail[0].base.as_deref(), Some(base.as_str()));
		assert!(tail[0].value.contains("tent"));
		std::fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn reads_at_a_stage_include_the_pending_writes_badged() {
		let (db, ctx, _rx) = test_setup();
		let (staging, dir) = staging_at("badge");
		let id = seed_id(&db);
		let base = base_of(&db, id);

		let before = dispatch(msg("views/notes"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(
			value_json(&before)[0].get("staged"),
			None,
			"an ordinary note carries no badge and no extra bytes"
		);

		staged_dispatch(
			write(
				id,
				&note("Packing list").under(id).body("tent\n").value(),
				Some("babab_dabab"),
				Some(&base),
			),
			&ctx,
			&db,
			&user("john"),
			&staging,
		)
		.unwrap();

		let after = super::dispatch(
			msg("views/notes"),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
			&staging,
			None,
			&fence(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(
			value_json(&after)[0]["staged"],
			json!(true),
			"campers see each other's notes, and see that they aren't home yet"
		);

		// The single-chunk view a phone opens to edit says it too.
		let edit = super::dispatch(
			msg(&format!("chunks/{id}")),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
			&staging,
			None,
			&fence(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&edit)["staged"], json!(true));
		std::fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn a_stage_holds_the_campers_own_proof() {
		let (db, ctx, _rx) = test_setup();
		let (staging, dir) = staging_at("signed");
		let key = device_of("john");
		let id = seed_id(&db);
		let base = base_of(&db, id);

		staged_dispatch(
			signed_write(
				id,
				&seeded().under(id).body("tent\n").value(),
				"babab_dabab",
				Some(&base),
				&key,
			),
			&ctx,
			&db,
			&user("john"),
			&staging,
		)
		.unwrap();

		// What comes off the disk still proves itself, clock and all. The
		// owner attributes the note to the camper who wrote it, not to the Pi
		// that drove it home.
		let held = Journal::open(&dir).unwrap();
		let tail = held.tail("john");
		assert_eq!(tail.len(), 1);
		assert_eq!(tail[0].signed_by(), Some(key.public()));
		std::fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn a_stage_with_no_journal_refuses_rather_than_eats_the_write() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let before = value_of(&db, id);
		let err = super::dispatch(
			write(
				id,
				&note("Nowhere").under(id).value(),
				Some("babab_dabab"),
				Some(&base_of(&db, id)),
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
			&None,
			Some("kilim".into()),
			&fence(),
		)
		.unwrap_err();
		assert!(err.contains("journal"), "{err}");
		assert_eq!(
			value_of(&db, id),
			before,
			"a write it cannot replay is a write it must not take"
		);
	}

	// ── peer union, the client edge ──────────────────────────────────
	//
	// `client::union` pins the types and their wire format; what these pin
	// is what this box *does* with them on a token-authenticated socket —
	// including the one check the node-to-node edge never needed: vouching.

	use client::union::{Cargo, Carried, Held, Landings, Offer};

	/// A union message, the way the client's driver sends one: the payload
	/// in `value`, nothing else set.
	fn union_msg(resource: &str, body: &impl serde::Serialize) -> SocketMessage {
		SocketMessage {
			resource: resource.into(),
			value: Some(serde_json::to_string(body).unwrap()),
			..Default::default()
		}
	}

	/// A union reply's payload, parsed.
	fn body_as<T: serde::de::DeserializeOwned>(r: &SocketMessage) -> T {
		serde_json::from_str(r.value.as_deref().unwrap()).unwrap()
	}

	/// What `name` picks up from `staging`.
	fn pickup_as(
		db: &LockedAtomic<DB>,
		ctx: &SocketCtx,
		staging: &Staging,
		name: &str,
		offer: &Offer,
	) -> Cargo<client::journal::Entry> {
		let r = super::dispatch(
			union_msg("union/pickup", offer),
			ctx,
			db,
			&user(name),
			test_ip(),
			staging,
			None,
			&fence(),
		)
		.unwrap()
		.unwrap();
		body_as(&r)
	}

	/// One carried write, signed by `key` when there is one.
	fn carried(
		user: &str,
		id: ChunkId,
		op: &str,
		value: &str,
		key: Option<&DeviceKey>,
	) -> Carried<client::journal::Entry> {
		let mut entry = client::journal::Entry {
			op: op.into(),
			resource: format!("chunks/{id}/value"),
			value: value.into(),
			queued_at: 1_700_000_000,
			..Default::default()
		};
		if let Some(key) = key {
			entry.sign(key);
		}
		Carried {
			user: user.into(),
			entry,
		}
	}

	/// One carried write, a **patch** — the shape the app's own journal
	/// holds for a field edit (`docs/offline.md`: in the app a create is
	/// what an edit always was, sent to `chunks/<id>/patch`), and the one
	/// shape a stage never holds
	/// (`a_stage_holds_a_field_edit_as_an_unsigned_whole_value`).
	fn carried_patch(
		user: &str,
		id: ChunkId,
		op: &str,
		fields: Value,
		key: Option<&DeviceKey>,
	) -> Carried<client::journal::Entry> {
		let mut entry = client::journal::Entry {
			op: op.into(),
			resource: format!("chunks/{id}/patch"),
			value: fields.to_string(),
			queued_at: 1_700_000_000,
			..Default::default()
		};
		if let Some(key) = key {
			entry.sign(key);
		}
		Carried {
			user: user.into(),
			entry,
		}
	}

	/// What this box answered to one cargo arriving on `name`'s token.
	fn cargo_as(
		db: &LockedAtomic<DB>,
		ctx: &SocketCtx,
		name: &str,
		cargo: &Cargo<client::journal::Entry>,
	) -> Landings {
		let r = super::dispatch(
			union_msg("union/cargo", cargo),
			ctx,
			db,
			&user(name),
			test_ip(),
			&None,
			None,
			&fence(),
		)
		.unwrap()
		.unwrap();
		body_as(&r)
	}

	/// **A field edit made on a device lands.** The app queues a note's
	/// fields as a patch (`docs/offline.md`): the entry is
	/// `chunks/<id>/patch` with the base it was edited from *inside* its own
	/// JSON, so the entry itself carries `base: None` and that is what the
	/// device signed. The write lands — it must not be refused as a proof
	/// that covers nothing, which is what rebuilding the entry against the
	/// patch's resolved base did (`Write::signed_base`).
	#[test]
	fn a_journaled_field_edit_lands_even_though_its_base_rides_the_patch() {
		use client::journal::Journal;
		let (db, ctx, _rx) = test_setup();
		let key = device_of("john");
		let id = ChunkId::from(203u32);
		let dir = std::env::temp_dir().join(format!("chunk_edit_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		let mut j = Journal::open(&dir).unwrap().signed_by(Arc::new(key));
		// A create (no base at all) is a birth.
		let op0 = j
			.push(
				&format!("chunks/{id}/patch"),
				&json!({"title": "Notes", "body": "tent\n"}).to_string(),
				None,
			)
			.unwrap();
		let create = j.iter().find(|e| e.op == op0).unwrap().clone();
		let r = dispatch(
			SocketMessage::write(&create),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r)["outcome"], json!("created"), "{r:?}");
		j.ack(&op0, client::journal::Outcome::Created, None)
			.unwrap();
		// An edit carries the base it was made against, in the patch itself.
		let base = base_of(&db, id);
		let op1 = j
			.push(
				&format!("chunks/{id}/patch"),
				&json!({"body": "tent and car\n", "base": base}).to_string(),
				None,
			)
			.unwrap();
		let edit = j.iter().find(|e| e.op == op1).unwrap().clone();
		assert!(
			edit.signed_by().is_some(),
			"the device's own queue proves itself: {edit:?}"
		);
		assert_eq!(edit.base, None, "a patch names its base in its fields");
		let r = dispatch(
			SocketMessage::write(&edit),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap_or_else(|why| panic!("the field edit was refused: {why}"))
		.unwrap();
		assert_eq!(value_json(&r)["outcome"], json!("applied"), "{r:?}");
		assert!(
			value_of(&db, id).contains("tent and car"),
			"the edit is the note now"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **A stage holds a field edit as a whole value nobody signed.** The
	/// patch's proof covers the patch's bytes, and what the owner must
	/// replay is the note they assembled to — under the name the owner
	/// knows it by. Wearing the patch's signature on a different value would
	/// hand the owner an entry its own proof refuses, so the held entry is
	/// `chunks/<id>/value` with no `device` (the stage wrote nothing).
	#[test]
	fn a_stage_holds_a_field_edit_as_an_unsigned_whole_value() {
		let (db, ctx, _rx) = test_setup();
		let (staging, dir) = staging_at("patch_value");
		let id = ChunkId::from(202u32);
		let key = device_of("john");
		let mut entry = client::journal::Entry {
			op: "babab_dabab".into(),
			resource: format!("chunks/{id}/patch"),
			value: json!({"title": "Notes", "body": "tent\n"}).to_string(),
			queued_at: 1_700_000_000,
			..Default::default()
		};
		entry.sign(&key);
		let r = staged_dispatch(
			SocketMessage::write(&entry),
			&ctx,
			&db,
			&user("john"),
			&staging,
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r)["outcome"], json!("created"), "{r:?}");
		let held = Journal::open(&dir).unwrap();
		let tail = held.tail("john");
		assert_eq!(tail.len(), 1);
		assert_eq!(tail[0].resource, format!("chunks/{id}/value"), "{tail:?}");
		assert_eq!(tail[0].device, None, "no proof rides a different value");
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **A field edit a pocket carries home lands at the pen.** The design's
	/// route, end to end: a device writes the fields at a stage, the stage
	/// assembles them into the one value the carried set is allowed to hold
	/// (`union/pickup`), the pocket hands that value on over
	/// `union/cargo`, and the pen takes it — nothing signed by the wrong
	/// value, nothing refused.
	#[test]
	fn a_field_edit_a_device_made_is_carried_home_by_a_pocket_and_lands() {
		let (stage_db, ctx, _rx) = test_setup();
		let (pen_db, pen_ctx, _pen_rx) = test_setup();
		let (staging, dir) = staging_at("carried_edit");
		let id = ChunkId::from(204u32);
		let key = device_of("john");
		let mut entry = client::journal::Entry {
			op: "lusab_babad".into(),
			resource: format!("chunks/{id}/patch"),
			value: json!({"title": "Notes", "body": "tent\n"}).to_string(),
			queued_at: 1_700_000_000,
			..Default::default()
		};
		entry.sign(&key);
		staged_dispatch(
			SocketMessage::write(&entry),
			&ctx,
			&stage_db,
			&user("john"),
			&staging,
		)
		.unwrap();

		// The pocket picks up what the stage holds for him (his own write,
		// now the assembled whole value), then delivers it to the pen.
		let picked = pickup_as(&stage_db, &ctx, &staging, "john", &Offer::default());
		assert_eq!(picked.entries.len(), 1, "the stage holds his field edit");
		assert_eq!(
			picked.entries[0].entry.resource,
			format!("chunks/{id}/value")
		);
		assert_eq!(picked.entries[0].entry.device, None);
		let landings = cargo_as(&pen_db, &pen_ctx, "john", &Cargo {
			dataset: String::new(),
			entries: picked.entries,
		});
		assert_eq!(
			landings.landings[0].outcome,
			Some(client::journal::Outcome::Created),
			"refused: {:?}",
			landings.landings[0].why
		);
		assert!(
			pen_db
				.rlock()
				.get_chunk_(id)
				.is_some_and(|c| c.chunk().value.contains("tent")),
			"the field edit is the note at the pen"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **A field edit queued as a patch, carried home by a pocket, lands.**
	/// A stage assembles a patch into a whole value before a pocket ever
	/// sees it (the test above), but the app's *own* journal holds the patch
	/// — and that is the shape that rides `union/cargo`: an edit, whose base
	/// rides inside its fields, and a create, which is the same write with
	/// none (`docs/offline.md`). The pen assembles both through the socket's
	/// own patch door (`socket::assemble_patch`), so the note moves and
	/// nothing is refused for being the wrong shape.
	#[test]
	fn a_field_edit_queued_as_a_patch_is_carried_home_by_a_pocket_and_lands() {
		let (db, ctx, _rx) = test_setup();
		let id = seed_id(&db);
		let key = device_of("john");
		let base = base_of(&db, id);
		// An edit of the note standing there, and a birth of one that isn't.
		let born: ChunkId = "lusab-babad".parse().unwrap();
		let entries = vec![
			carried_patch(
				"john",
				id,
				"lusab_babad",
				json!({
					"title": "Notes from the tent",
					"body": "tent and car\n",
					"base": base
				}),
				Some(&key),
			),
			carried_patch(
				"john",
				born,
				"lusab_babab",
				json!({"title": "Kindling", "body": "dry wood\n"}),
				Some(&key),
			),
		];
		assert_eq!(
			entries[0].entry.base, None,
			"a patch names its base in its fields"
		);
		let landings = cargo_as(&db, &ctx, "john", &Cargo {
			dataset: String::new(),
			entries,
		});
		assert_eq!(
			landings.landings[0].outcome,
			Some(client::journal::Outcome::Applied),
			"refused: {:?}",
			landings.landings[0].why
		);
		let value = value_of(&db, id);
		assert!(
			value.starts_with("# Notes from the tent"),
			"the title moved on the pen: {value}"
		);
		assert!(
			value.contains("tent and car"),
			"and so did the body: {value}"
		);
		assert!(
			value.contains("share: nina r"),
			"and the block nobody edited survived: {value}"
		);
		assert_eq!(
			landings.landings[1].outcome,
			Some(client::journal::Outcome::Created),
			"a patch with no base is a birth, refused: {:?}",
			landings.landings[1].why
		);
		assert!(
			value_of(&db, born).starts_with("# Kindling"),
			"the create a phone made is a note at the pen"
		);
	}

	/// **A carried patch for a note this box does not have is refused, and
	/// the carrier keeps it.** The patch names a base, so it is an edit and
	/// never a birth: the pen answers the edit door's own `NotFound`, the
	/// landing carries no outcome — which is the whole of what a carrier
	/// reads to know it must keep holding — and nothing was created.
	#[test]
	fn a_carried_patch_for_a_note_this_box_does_not_have_is_refused() {
		let (db, ctx, _rx) = test_setup();
		let id: ChunkId = "lusab-babad".parse().unwrap();
		assert!(
			db.rlock().get_chunk_(id).is_none(),
			"nothing there to patch"
		);
		let landings = cargo_as(&db, &ctx, "john", &Cargo {
			dataset: String::new(),
			entries: vec![carried_patch(
				"john",
				id,
				"lusab_babad",
				json!({
					"title": "Notes",
					"body": "tent\n",
					"base": fnv1a("a version this box never held").to_string(),
				}),
				None,
			)],
		});
		let landing = &landings.landings[0];
		assert_eq!(landing.outcome, None, "refused, so the carrier keeps it");
		let why = landing.why.as_deref().unwrap_or_default();
		assert!(why.contains("NotFound"), "refused by name: {why}");
		assert!(
			db.rlock().get_chunk_(id).is_none(),
			"a carried patch is never a birth"
		);
	}

	#[test]
	fn a_pocket_carries_only_what_it_may_read() {
		let (db, ctx, _rx) = test_setup();
		let (staging, dir) = staging_at("campsite");
		let (shared, private) = (ChunkId::from(41u32), ChunkId::from(42u32));

		// Anna writes two notes at the Pi: one she shares with John, one hers
		// alone.
		staged_dispatch(
			write(
				shared,
				&note("Trip")
					.under(shared)
					.share("john r")
					.body("tent\n")
					.value(),
				Some("babab_dabaf"),
				None,
			),
			&ctx,
			&db,
			&user("anna"),
			&staging,
		)
		.unwrap();
		staged_dispatch(
			write(
				private,
				&note("Diary").under(private).body("mine alone\n").value(),
				Some("babab_dabag"),
				None,
			),
			&ctx,
			&db,
			&user("anna"),
			&staging,
		)
		.unwrap();

		// John picks up: the shared note rides his pocket, the diary never
		// does.
		let cargo = pickup_as(&db, &ctx, &staging, "john", &Offer::default());
		assert_eq!(
			cargo.dataset, "chunk",
			"the node echoes the name it answered for"
		);
		assert_eq!(
			cargo.entries.len(),
			1,
			"only what John may read: {:?}",
			cargo.entries
		);
		assert_eq!(cargo.entries[0].user, "anna");
		assert_eq!(
			cargo.entries[0].entry.resource,
			format!("chunks/{shared}/value")
		);
		assert!(cargo.entries[0].entry.value.contains("tent"));

		// Anna picks up: her own writes are hers to carry, shared or not.
		let cargo = pickup_as(&db, &ctx, &staging, "anna", &Offer::default());
		assert_eq!(
			cargo.entries.len(),
			2,
			"a camper carries her own queue home"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn a_box_with_no_stage_hands_back_an_empty_cargo() {
		let (db, ctx, _rx) = test_setup();
		let cargo = pickup_as(&db, &ctx, &None, "john", &Offer::default());
		assert_eq!(cargo.dataset, "chunk");
		assert!(
			cargo.entries.is_empty(),
			"nothing to pick up from — an answer, not an error"
		);
	}

	#[test]
	fn a_second_helping_is_not_the_first_one_handed_over_again() {
		let (db, ctx, _rx) = test_setup();
		let (staging, dir) = staging_at("seconds");
		let id = ChunkId::from(43u32);
		staged_dispatch(
			write(
				id,
				&note("Trip")
					.under(id)
					.share("john r")
					.body("tent\n")
					.value(),
				Some("babab_dabaf"),
				None,
			),
			&ctx,
			&db,
			&user("anna"),
			&staging,
		)
		.unwrap();

		let offer = Offer {
			dataset: String::new(),
			held: vec![Held::new("anna", "babab_dabaf")],
		};
		let cargo = pickup_as(&db, &ctx, &staging, "john", &offer);
		assert!(
			cargo.entries.is_empty(),
			"John already holds it — re-handing it is how one note becomes two"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn an_offer_is_answered_out_of_the_one_ring() {
		let (db, ctx, _rx) = test_setup();
		let id = ChunkId::from(47u32);
		dispatch(
			write(
				id,
				&note("Offline").under(id).value(),
				Some("babab_dabaf"),
				None,
			),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap();

		let offer = Offer {
			dataset: String::new(),
			held: vec![
				Held::new("john", "babab_dabaf"),
				Held::new("john", "babab_dabag"),
				Held::new("anna", "babab_dabaf"),
			],
		};
		let r = dispatch(
			union_msg("union/offer", &offer),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		let want: client::union::Want = body_as(&r);
		assert_eq!(
			want.known,
			vec![Held::new("john", "babab_dabaf")],
			"the ring is per user, and so is this answer"
		);
		assert_eq!(want.want, vec![
			Held::new("john", "babab_dabag"),
			Held::new("anna", "babab_dabaf")
		]);
	}

	#[test]
	fn a_carried_write_claiming_somebody_else_needs_that_somebodys_proof() {
		let (db, ctx, _rx) = test_setup();
		let (johns, annas) = (device_of("john"), device_of("anna"));
		let id = ChunkId::from(44u32);

		// Unsigned: John's token vouches for John, not for Anna.
		let landings = cargo_as(&db, &ctx, "john", &Cargo {
			dataset: String::new(),
			entries: vec![carried("anna", id, "babab_dabaf", "# Forged\n", None)],
		});
		assert_eq!(
			landings.landings[0].outcome, None,
			"refused: nothing proves it is hers"
		);
		assert!(
			landings.landings[0]
				.why
				.as_deref()
				.unwrap()
				.contains("anna")
		);
		assert!(db.rlock().get_chunk_(id).is_none(), "and nothing landed");

		// Signed — by the carrier's own device. The proof is real, and it is
		// his, not hers.
		let landings = cargo_as(&db, &ctx, "john", &Cargo {
			dataset: String::new(),
			entries: vec![carried(
				"anna",
				id,
				"babab_dabag",
				"# Forged\n",
				Some(&johns),
			)],
		});
		assert_eq!(landings.landings[0].outcome, None);
		assert!(
			landings.landings[0]
				.why
				.as_deref()
				.unwrap()
				.contains("john")
		);
		assert!(db.rlock().get_chunk_(id).is_none());

		// Signed by Anna's enrolled device: the entry vouches for itself, and
		// lands as her write — whoever carried it.
		let landings = cargo_as(&db, &ctx, "john", &Cargo {
			dataset: String::new(),
			entries: vec![carried(
				"anna",
				id,
				"babab_dabah",
				&note("Notes").under(id).value(),
				Some(&annas),
			)],
		});
		assert_eq!(
			landings.landings[0].outcome,
			Some(client::journal::Outcome::Created)
		);
		let chunk = db.rlock().get_chunk_(id).unwrap();
		assert_eq!(
			chunk.chunk().owner,
			"anna",
			"it landed as Anna's write, not as her carrier's"
		);
	}

	#[test]
	fn a_carriers_own_entries_land_as_a_journaled_socket_write_would() {
		let (db, ctx, _rx) = test_setup();
		let id = ChunkId::from(45u32);
		let value = note("Mine").under(id).value();
		let cargo = Cargo {
			dataset: String::new(),
			entries: vec![carried("john", id, "babab_dabaf", &value, None)],
		};
		let landings = cargo_as(&db, &ctx, "john", &cargo);
		assert_eq!(
			landings.landings[0].outcome,
			Some(client::journal::Outcome::Created)
		);
		assert_eq!(value_of(&db, id), value);

		// Re-sent after an ambiguous failure, the same op is a duplicate —
		// the dedupe is the socket's own ring, not a union-shaped second one.
		let landings = cargo_as(&db, &ctx, "john", &cargo);
		assert_eq!(
			landings.landings[0].outcome,
			Some(client::journal::Outcome::Duplicate)
		);
	}

	/// The flip, as a doc: this box owns `chunk` no longer — the node at
	/// `south.example` does. The same doc `serve.rs`'s fence tests sign.
	fn flipped(dir: &std::path::Path) -> Fence {
		use common::federation::{BoxEntry, DatasetEntry, Doc, Fed, Write};
		use pool::release::RootKey;
		let (kilim, south) = (Doc::node_name(&[1u8; 32]), Doc::node_name(&[2u8; 32]));
		let mut doc = Doc::bootstrap(&kilim, [1u8; 32], "kilim");
		doc.boxes.insert(south.clone(), BoxEntry {
			key: [2u8; 32],
			household: "south".into(),
			share: 1,
			at: vec!["https://south.example:4000".into()],
			root: false,
			blind: false,
			mobile: false,
			pin: vec![],
		});
		doc.datasets.insert("chunk".into(), DatasetEntry {
			write: Some(Write::Boxes(vec![south])),
			..Default::default()
		});
		let root = RootKey::from_bytes([7u8; 32]);
		let fed = Arc::new(Fed::open(dir, root.public()).unwrap().as_node([1u8; 32]));
		fed.sign(&root, &doc).unwrap();
		Fence::of(fed, "chunk")
	}

	#[test]
	fn a_box_without_the_pen_refuses_the_whole_batch() {
		let (db, ctx, _rx) = test_setup();
		let dir =
			std::env::temp_dir().join(format!("chunk_union_{}_fenced", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		let fence = flipped(&dir);
		let id = ChunkId::from(46u32);

		// A carried entry is a whole value or a patch, and the fence is asked
		// before either is read: a box that does not hold this pen takes
		// neither, and nothing is assembled here.
		let fields = json!({
			"title": "Notes",
			"body": "tent\n",
			"base": fnv1a("elsewhere").to_string(),
		});
		let err = super::dispatch(
			union_msg("union/cargo", &Cargo {
				dataset: String::new(),
				entries: vec![carried_patch("john", id, "babab_dabaf", fields, None)],
			}),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
			&None,
			None,
			&fence,
		)
		.unwrap_err();
		assert!(err.contains("owned by"), "the fence's own sentence: {err}");
		assert!(
			err.contains("south.example:4000"),
			"and where the pen went: {err}"
		);
		assert!(
			db.rlock().get_chunk_(id).is_none(),
			"nothing taken — a second carrier is how one refusal becomes three copies"
		);

		// The two reads, meanwhile, are served exactly as reads always are.
		let r = super::dispatch(
			union_msg("union/pickup", &Offer::default()),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
			&None,
			None,
			&fence,
		)
		.unwrap()
		.unwrap();
		assert!(
			body_as::<Cargo<client::journal::Entry>>(&r)
				.entries
				.is_empty()
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// The same doc as [`flipped`], but the dataset is member-writable:
	/// any enrolled, non-blind box may write it, so no box is "not the pen".
	fn member_writable(dir: &std::path::Path) -> Fence {
		use common::federation::{BoxEntry, DatasetEntry, Doc, Fed, Write};
		use pool::release::RootKey;
		let (kilim, south) = (Doc::node_name(&[1u8; 32]), Doc::node_name(&[2u8; 32]));
		let mut doc = Doc::bootstrap(&kilim, [1u8; 32], "kilim");
		doc.boxes.insert(south, BoxEntry {
			key: [2u8; 32],
			household: "south".into(),
			share: 1,
			at: vec!["https://south.example:4000".into()],
			root: false,
			blind: false,
			mobile: false,
			pin: vec![],
		});
		doc.datasets.insert("chunk".into(), DatasetEntry {
			write: Some(Write::Member),
			..Default::default()
		});
		let root = RootKey::from_bytes([7u8; 32]);
		let fed = Arc::new(Fed::open(dir, root.public()).unwrap().as_node([1u8; 32]));
		fed.sign(&root, &doc).unwrap();
		Fence::of(fed, "chunk")
	}

	/// **Several writers, not one pen.** On a member-writable dataset a
	/// fact lands at the box it arrives at — the fold is what makes that
	/// safe — and this box then holds it as news it can carry onward. The
	/// one-writer refusal above is not weakened: it is the same fence
	/// asked of a dataset that names one writer.
	#[test]
	fn a_member_writable_dataset_is_taken_where_it_lands() {
		let (db, ctx, _rx) = test_setup();
		let dir =
			std::env::temp_dir().join(format!("chunk_union_{}_member", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		let fence = member_writable(&dir);
		let id = ChunkId::from(47u32);

		let r = super::dispatch(
			union_msg("union/cargo", &Cargo {
				dataset: String::new(),
				entries: vec![carried(
					"john",
					id,
					"babab_dabaf",
					&note("Notes").under(id).value(),
					None,
				)],
			}),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
			&None,
			None,
			&fence,
		)
		.unwrap()
		.unwrap();
		let landings: Landings = body_as(&r);
		assert_eq!(
			landings.landings[0].outcome,
			Some(client::journal::Outcome::Created),
			"the write landed where it arrived"
		);
		assert!(db.rlock().get_chunk_(id).is_some());
		assert!(
			db.rlock().op_seen("john", "babab_dabaf").is_some(),
			"and this box now holds it as news it can carry onward"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	// ── the freshness exchange, on the same socket ───────────────────

	use client::pocket::Bundle;

	#[test]
	fn a_pocket_bundle_spools_and_a_receipt_clears_it() {
		let (db, ctx, _rx) = test_setup();
		let key = DeviceKey::mint();
		let now = common::utils::get_secs();
		let request =
			client::envelope::MintRequest::new("anna", "tale.box", &key, now, 3_600);
		let id = request.id.clone();

		// John's pocket hands the box Anna's mint-request. No plane, no pool,
		// no minter in a unit test — the box spools it for whoever comes next.
		let r = dispatch(
			union_msg("union/registers", &Bundle {
				requests: vec![request],
				..Default::default()
			}),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		let answer: Bundle = body_as(&r);
		assert_eq!(answer.requests.len(), 1, "spooled, and offered onward");

		// A receipt arrives in somebody else's pocket: the spool drops its
		// copy, and the receipt itself rides on.
		let r = dispatch(
			union_msg("union/registers", &Bundle {
				received: vec![id.clone()],
				..Default::default()
			}),
			&ctx,
			&db,
			&user("nina"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		let answer: Bundle = body_as(&r);
		assert!(answer.requests.is_empty(), "answered requests stop riding");
		assert!(answer.received.contains(&id), "the receipt rides on");
	}

	#[test]
	fn the_blobs_arm_takes_nothing_a_box_with_no_pool_could_hold() {
		let (db, ctx, _rx) = test_setup();
		let r = dispatch(
			union_msg("union/blobs", &Bundle {
				blobs: vec![client::pocket::Blob {
					address: "aa".repeat(32),
					b64: "bm9wZQ==".into(),
				}],
				..Default::default()
			}),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		let answer: Bundle = body_as(&r);
		assert!(
			answer.taken.is_empty(),
			"no pool, nothing taken, nothing lied about"
		);
	}
	/// **The row is state and a write is an act, end to end on a real chunk**
	/// (`docs/vidni.md` §2, §7.1): a hand writes `stage/{device}` naming only the
	/// group it changes, the screen reads its own row, a late act still lands for the
	/// group it names and is handed the row that won — and the row is **no
	/// record**: the seeded note is still the only note, with the same history it
	/// had.
	#[test]
	fn a_hand_writes_an_act_a_screen_reads_and_no_note_appears() {
		let (db, ctx, mut rx) = test_setup();
		let seeded_id = seed_id(&db);
		let steps = db::read(&db)
			.history_views(seeded_id, "john")
			.map(|v| v.len())
			.unwrap_or(0);
		let now = common::utils::get_ms();

		// a hand casts: the bed, and nothing else
		let mut write = msg("stage/nunup_batum");
		write.value = Some(
			json!({"at": now, "by": "hahad_bodok", "bed": {
				"kind": "album",
				"source": "[\"Mira Vane\",\"Night Ferry\"]",
				"index": 1,
				"position": 0.0,
				"duration": 242.0,
				"playing": true
			}})
			.to_string(),
		);
		let reply = dispatch(write, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let row = value_json(&reply);
		assert_eq!(
			row["by"], "hahad_bodok",
			"a write answers with the room as it now stands"
		);
		assert_eq!(row["bed"]["index"], json!(1));
		assert_eq!(
			row["idle"],
			json!("gear"),
			"a group the act did not name is what it was"
		);
		assert_eq!(
			row["show"],
			Value::Null,
			"nothing is up, and the row says so"
		);

		// one write, one ping each: the row moved, and the screen appeared in the picker
		let mut pings = Vec::new();
		while let Ok(ping) = rx.try_recv() {
			pings.push(ping.message.resource);
		}
		assert!(
			pings.iter().any(|r| r == "stage/nunup_batum"),
			"the row's own watcher"
		);
		assert!(
			pings.iter().any(|r| r == "stage"),
			"a screen appearing moves the roster"
		);

		// the screen reads its own row
		let read = dispatch(
			msg("stage/nunup_batum"),
			&ctx,
			&db,
			&user("john"),
			test_ip(),
		)
		.unwrap()
		.unwrap();
		assert_eq!(
			value_json(&read)["bed"]["source"],
			"[\"Mira Vane\",\"Night Ferry\"]"
		);

		// **the box is the order**: a second hand's act with an earlier *writer's*
		// clock lands anyway — comparing the two machines' clocks was what lost a
		// hand's press whenever the group's last writer was ahead. Arrival is the
		// later word, and the box's answer is the row that stands.
		let mut old = msg("stage/nunup_batum");
		old.value =
			Some(json!({"at": now - 1, "by": "tilit_fosop", "bed": {"index": 9}}).to_string());
		let reply = dispatch(old, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(
			value_json(&reply)["bed"]["index"],
			json!(9),
			"the later arrival landed, whatever its writer's clock said"
		);

		// **No record was made**: one note, one row, one history.
		let read = db::read(&db);
		assert_eq!(
			read.get_chunks("john").len(),
			1,
			"a stage row is not a note"
		);
		assert_eq!(read.stage("nunup_batum").unwrap().bed.index, 9);
		assert_eq!(read.counts(), (1, 0), "one row, and no pose word");
		assert_eq!(
			read
				.history_views(seeded_id, "john")
				.map(|v| v.len())
				.unwrap_or(0),
			steps,
			"a row writes no step back"
		);
	}

	/// **There are no verbs on the wire** (`docs/vidni.md` §7.1, replacing the old
	/// closed verb list): a row that is not an act — no clock, no author, no group,
	/// a `verb` where a group should be, a `pose` where none is a group at all (its
	/// home is `pose/{device}`), or a word outside one of the closed sets — is
	/// refused in a sentence rather than stored.
	#[test]
	fn a_screen_refuses_a_row_that_is_no_act() {
		let (db, ctx, _rx) = test_setup();
		for bad in [
			"not json",
			r#"{"at":1,"by":"a"}"#,
			r#"{"by":"a","show":null}"#,
			r#"{"at":1,"show":null}"#,
			r#"{"at":1,"by":"a","verb":"play"}"#,
			r#"{"at":1,"by":"a","verb":"skip"}"#,
			// a stage row has no `pose` group: the word has a row of its own
			r#"{"at":1,"by":"a","pose":"hand"}"#,
			r#"{"at":1,"by":"a","error":"TypeError: x is undefined"}"#,
			r#"{"at":1,"by":"a","idle":"mantelpiece"}"#,
			r#"{"at":1,"by":"a","bed":{"position":-1}}"#,
		] {
			let mut write = msg("stage/nunup_batum");
			write.value = Some(bad.into());
			assert!(
				dispatch(write, &ctx, &db, &user("john"), test_ip()).is_err(),
				"'{bad}' is no act"
			);
		}
		assert!(
			db::read(&db).stage("nunup_batum").is_none(),
			"nothing was stored"
		);
	}

	/// **One act lands whole, and the row pings only what moved** (`docs/vidni.md`
	/// §7.1): a `load` is one act naming both groups — a reader never sees a new
	/// song under a dead picture — a position tick is a row and not a list, a
	/// `name` is both, and a redelivered act is silent. The row-count witnesses are
	/// the box's own: one row, no word.
	#[test]
	fn one_act_lands_whole_and_the_row_pings_only_what_moved() {
		let (db, ctx, mut rx) = test_setup();
		let now = common::utils::get_ms();

		// a note is up over a bed the screen is playing
		let mut present = msg("stage/nunup_batum");
		present.value = Some(
			json!({"at": now, "by": "nunup_batum", "bed": {
				"record": "babab_dabab", "index": 0, "position": 2.0,
				"duration": 242.0, "playing": true
			}, "show": {"record": "babab_daccc", "kind": "note"}})
			.to_string(),
		);
		dispatch(present, &ctx, &db, &user("john"), test_ip()).unwrap();
		while rx.try_recv().is_ok() {}
		assert!(
			db::read(&db).stage("nunup_batum").unwrap().show.is_some(),
			"the note is up"
		);

		// **the load**: a bed patch and a `show: null`, one act, one clock. The bed is a
		// *patch*, so the lone record it holds is cleared in the same words that name
		// the list — otherwise the merged bed would be both at once, and refused. (A
		// `load` no longer carries the `show: null`: a new bed names the bed alone, so
		// what is on top stays up over it — `act_of`'s cell. This act names both
		// groups, which is what this cell is about: it lands whole.)
		let mut load = msg("stage/nunup_batum");
		load.value = Some(
			json!({
				"at": now + 1_000, "by": "hahad_bodok",
				"bed": {"record": null, "kind": "playlist", "source": "playlist:night",
					"index": 0, "position": 0.0, "duration": 30.0, "playing": true},
				"show": null,
			})
			.to_string(),
		);
		let reply = dispatch(load, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let row = value_json(&reply);
		assert_eq!(row["bed"]["source"], "playlist:night", "the new bed landed");
		assert_eq!(
			row["show"],
			Value::Null,
			"and the note came down in the same breath"
		);
		let mut pings = Vec::new();
		while let Ok(ping) = rx.try_recv() {
			pings.push(ping.message.resource);
		}
		assert!(
			pings.iter().any(|r| r == "stage/nunup_batum"),
			"the row moved"
		);
		assert_eq!(
			pings.iter().filter(|r| *r == "stage").count(),
			1,
			"one listing write, one roster ping: {pings:?}"
		);

		// **the first device sample is the beat's own liveness and the picker's
		// clock**: the row's second and anchor move, so the roster re-lists — and a
		// picker that never heard it would age the row out of its own list
		let mut tick = msg("stage/nunup_batum");
		tick.value = Some(stage_sample(now + 2_000, 15_000, 2.0, true));
		let reply = dispatch(tick, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(
			value_json(&reply)["bed"]["position"],
			2.0,
			"the row answered back"
		);
		let mut pings = Vec::new();
		while let Ok(ping) = rx.try_recv() {
			pings.push(ping.message.resource);
		}
		assert!(
			pings.iter().any(|r| r == "stage/nunup_batum"),
			"the row still pings"
		);
		assert_eq!(
			pings.iter().filter(|r| *r == "stage").count(),
			1,
			"the first sample is the beat's own re-list, and it is one ping: {pings:?}"
		);

		// **a beat re-lists because it moved the clock** — the same screen, playing
		// the same thing, further into the same item
		let mut beat = msg("stage/nunup_batum");
		beat.value = Some(stage_sample(now + 15_000, 30_000, 3.5, true));
		dispatch(beat, &ctx, &db, &user("john"), test_ip()).unwrap();
		let mut pings = Vec::new();
		while let Ok(ping) = rx.try_recv() {
			pings.push(ping.message.resource);
		}
		assert_eq!(
			pings.iter().filter(|r| *r == "stage").count(),
			1,
			"one beat, one re-list: the picker keeps hearing the screen is up: {pings:?}"
		);

		// **a fact the picker draws moves both**: a name (§7.4), and a play→pause
		let mut named = msg("stage/nunup_batum");
		named.value = Some(
			json!({"at": now + 3_000, "by": "hahad_bodok", "name": "the kitchen"}).to_string(),
		);
		dispatch(named, &ctx, &db, &user("john"), test_ip()).unwrap();
		let mut pings = Vec::new();
		while let Ok(ping) = rx.try_recv() {
			pings.push(ping.message.resource);
		}
		assert!(pings.iter().any(|r| r == "stage/nunup_batum"));
		assert!(
			pings.iter().any(|r| r == "stage"),
			"a name is a picker's change"
		);

		let mut paused = msg("stage/nunup_batum");
		paused.value = Some(stage_sample(now + 4_000, 30_000, 2.0, false));
		dispatch(paused, &ctx, &db, &user("john"), test_ip()).unwrap();
		let mut pings = Vec::new();
		while let Ok(ping) = rx.try_recv() {
			pings.push(ping.message.resource);
		}
		assert!(
			pings.iter().any(|r| r == "stage"),
			"playing is drawn by the picker"
		);

		// **the redelivery is silent**: the same act again is the same row
		let mut again = msg("stage/nunup_batum");
		again.value = Some(stage_sample(now + 4_000, 30_000, 2.0, false));
		dispatch(again, &ctx, &db, &user("john"), test_ip()).unwrap();
		let mut pings = Vec::new();
		while let Ok(ping) = rx.try_recv() {
			pings.push(ping.message.resource);
		}
		assert!(
			pings.is_empty(),
			"a redelivered act changes nothing, so it pings nothing: {pings:?}"
		);

		// **The row is one row**, and it is no note
		let read = db::read(&db);
		assert_eq!(read.counts(), (1, 0), "one row, and no word");
		let stage = read.stage("nunup_batum").unwrap();
		assert_eq!(
			(stage.bed.position, stage.bed.duration, stage.bed.playing),
			(2.0, 242.0, false),
			"the bed is the element's real clock"
		);
		assert_eq!(stage.name.as_deref(), Some("the kitchen"));
		assert_eq!(read.get_chunks("john").len(), 1, "a row is not a note");
	}

	/// **A `show: null` takes the picture down, and a bed-only act never does**
	/// (`docs/vidni.md` §7.2, §7.3): the group an act does not name is the group it
	/// cannot touch, so a new bed plays on under a note that is up — and the explicit
	/// null is what a `dismiss`, a `stop` or a `pin` says.
	#[test]
	fn an_act_naming_show_null_takes_the_picture_down_with_the_bed() {
		let (db, ctx, _rx) = test_setup();
		let now = common::utils::get_ms();

		let up = json!({
			"at": now, "by": "hahad_bodok",
			"bed": {"kind": "album", "source": "album:k", "index": 0,
				"position": 0.0, "duration": 242.0, "playing": true},
			"show": {"record": "babab_daccc", "kind": "note", "at": now},
		});
		let mut echo = msg("stage/nunup_batum");
		echo.value = Some(up.to_string());
		dispatch(echo, &ctx, &db, &user("john"), test_ip()).unwrap();
		{
			let read = db::read(&db);
			let stage = read.stage("nunup_batum").unwrap();
			assert_eq!(
				stage.show.as_ref().unwrap().record,
				"babab_daccc",
				"a note is up"
			);
		}

		// a bed action never dismisses a note (§7.3)
		let mut bed_only = msg("stage/nunup_batum");
		bed_only.value = Some(
			json!({"at": now + 1_000, "by": "hahad_bodok", "bed": {
				"kind": "album", "source": "album:other", "index": 3,
				"position": 0.0, "duration": 200.0, "playing": true
			}})
			.to_string(),
		);
		dispatch(bed_only, &ctx, &db, &user("john"), test_ip()).unwrap();
		assert!(
			db::read(&db).stage("nunup_batum").unwrap().show.is_some(),
			"a bed action never dismisses a note"
		);

		// …and the load that does name it
		let mut down = msg("stage/nunup_batum");
		down.value = Some(
			json!({"at": now + 2_000, "by": "hahad_bodok", "bed": {
				"kind": "album", "source": "album:other", "index": 3,
				"position": 0.0, "duration": 200.0, "playing": true
			}, "show": null})
			.to_string(),
		);
		dispatch(down, &ctx, &db, &user("john"), test_ip()).unwrap();
		let read = db::read(&db);
		let stage = read.stage("nunup_batum").unwrap();
		assert!(
			stage.show.is_none(),
			"the box does not remember what the act took down"
		);
		assert_eq!(
			(
				stage.bed.source.as_str(),
				stage.bed.index,
				stage.bed.playing
			),
			("album:other", 3, true),
			"the bed survived the clearing"
		);
		assert_eq!(
			stage.to_json()["show"],
			Value::Null,
			"and the wire says it with null"
		);
	}

	/// **A load is one act naming both groups, and the list is a reference**
	/// (`docs/vidni.md` §7.1, §7.2): the bed names its list's owner-resolved key
	/// and the box stores no items of its own — it cannot say what track 3 is,
	/// which is the point. The verbs that used to carry a session are gone: a row
	/// naming one changes no group, and is refused.
	#[test]
	fn a_load_is_one_act_naming_both_groups_and_the_list_is_a_reference() {
		let (db, ctx, _rx) = test_setup();
		let now = common::utils::get_ms();

		let load = json!({
			"at": now, "by": "hahad_bodok",
			"bed": {"kind": "album", "source": "[\"Mira Vane\",\"Night Ferry\"]",
				"index": 1, "position": 0.0, "duration": 30.0, "playing": true},
			"show": null,
			"idle": {"kind": "reel", "source": "reel:ferry"},
			"name": "Kitchen",
		});
		let mut write = msg("stage/nunup_batum");
		write.value = Some(load.to_string());
		let reply = dispatch(write, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let row = value_json(&reply);
		assert_eq!(
			row["bed"]["source"], "[\"Mira Vane\",\"Night Ferry\"]",
			"the key round-trips"
		);
		assert_eq!(row["bed"]["index"], json!(1));
		assert_eq!(
			row["idle"],
			json!({"kind": "reel", "source": "reel:ferry"}),
			"the idle is a reference to a list too"
		);
		assert_eq!(row["name"], "Kitchen");
		assert!(
			row.get("items").is_none(),
			"the box holds no catalogue: {row}"
		);

		// a later load replaces the bed whole, and leaves the groups it did not name
		let mut second = msg("stage/nunup_batum");
		second.value = Some(
			json!({"at": now + 1, "by": "hahad_bodok", "bed": {
				"kind": "playlist", "source": "playlist:night", "index": 0,
				"position": 0.0, "duration": 10.0, "playing": true
			}})
			.to_string(),
		);
		dispatch(second, &ctx, &db, &user("john"), test_ip()).unwrap();
		let held = db::read(&db).stage("nunup_batum").unwrap().clone();
		assert_eq!(
			held.bed.kind, "playlist",
			"no merging: the old album's key is gone"
		);
		assert_eq!(held.bed.source, "playlist:night");
		assert_eq!(
			held.name.as_deref(),
			Some("Kitchen"),
			"…and the name it did not name is still there"
		);

		// **the verbs are gone**: a row that says `skip` instead of a bed changes
		// nothing, and the box says so rather than guessing
		let mut verb = msg("stage/nunup_batum");
		verb.value =
			Some(json!({"at": now + 2, "by": "hahad_bodok", "verb": "skip"}).to_string());
		let why = dispatch(verb, &ctx, &db, &user("john"), test_ip()).unwrap_err();
		assert!(why.contains("state, not verbs"), "{why}");
		assert_eq!(
			db::read(&db).stage("nunup_batum").unwrap().bed.index,
			0,
			"nothing moved"
		);
	}

	/// **A screen whose clock is wrong still reports, and the box stamps its own**
	/// (`docs/vidni.md` §6, the one-clock pass): the old refusal is gone with the
	/// comparison it protected. An act an hour ahead and one an hour behind both
	/// land; the row's `at` is the **box's** clock (the age is the box's too), and
	/// the writer's clock rides only as the sample anchor beside its seconds. A
	/// skewed screen therefore cannot freeze its row, cannot age out of a picker,
	/// and cannot lose a press to a faster machine.
	#[test]
	fn a_skewed_screen_lands_and_the_box_stamps_its_own_clock() {
		let (db, ctx, _rx) = test_setup();
		let before = common::utils::get_ms();
		let hour = before + 3_600_000;
		let slow = before - 3_600_000;

		// an hour ahead: stored, and stamped with the box's clock
		let mut echo = msg("stage/nunup_batum");
		echo.value = Some(stage_act(hour, 0.0, false));
		let reply = dispatch(echo, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let row = value_json(&reply);
		assert!(
			row["at"].as_u64().unwrap() >= before,
			"the row is stamped by the box, not the writer: {row}"
		);
		assert_eq!(
			row["bed"]["sampled_at"],
			json!(hour),
			"…and the writer's clock is the sample anchor"
		);
		assert_eq!(row["age_ms"].as_u64().unwrap() <= 5, true, "served with its age: {row}");

		// an hour behind: the same, and still a screen the picker lists
		let mut echo = msg("stage/nunup_batum");
		echo.value = Some(stage_act(slow, 1.0, false));
		dispatch(echo, &ctx, &db, &user("john"), test_ip()).unwrap();
		let read = db::read(&db);
		let held = read.stage("nunup_batum").unwrap();
		assert!(held.at >= before, "the box's stamp moved, not to the writer's");
		assert_eq!(held.bed.sampled_at, slow, "the writer's own anchor");
		assert!(
			!held.stale(before),
			"a slow clock is not an old row: age is the box's"
		);
		assert!(read.screens_up(before).iter().any(|(d, _)| *d == "nunup_batum"));
		drop(read);

		// the pose is the device's own word: its clock ahead is still its word
		let mut word = msg("pose/nunup_batum");
		word.value =
			Some(json!({"word": "hand", "at": hour, "by": "nunup_batum"}).to_string());
		dispatch(word, &ctx, &db, &user("john"), test_ip()).unwrap();
		assert_eq!(
			db::read(&db).pose("nunup_batum").unwrap().word,
			"hand",
			"a device's own clock ahead is still its own word"
		);
	}

	/// **A clock sample names the body it was read from** (`docs/vidni.md` §7.1) —
	/// the wire's half of `db/cue.rs::Body`. A beat composed before a `skip`'s
	/// answer and delivered after it names item 0, so the box leaves its clock
	/// fields aside and **answers with the row that stands** (the skip's own
	/// second). It is not an error — a stale sample is not the writer's fault — and
	/// a writer that does not send `body` (every client before the field) still
	/// lands its clock exactly as before.
	#[test]
	fn a_sample_about_another_body_is_answered_with_the_row_that_stands() {
		let (db, ctx, _rx) = test_setup();
		let now = common::utils::get_ms();

		// a hand casts item 0 of a list, then skips to item 1: the box stands on 1
		let mut load = msg("stage/nunup_batum");
		load.value = Some(
			json!({"at": now, "by": "hahad_bodok", "bed": {
				"kind": "playlist", "source": "playlist:night", "record": null, "index": 0,
				"position": 0.0, "duration": 190.0, "playing": true
			}})
			.to_string(),
		);
		dispatch(load, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let mut skip = msg("stage/nunup_batum");
		skip.value = Some(
			json!({"at": now + 1, "by": "hahad_bodok", "bed": {
				"index": 1, "position": 0.0, "duration": 0.0, "playing": true
			}})
			.to_string(),
		);
		dispatch(skip, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();

		// the device's beat, composed before that answer and delivered after it
		let mut stale = msg("stage/nunup_batum");
		stale.value = Some(
			json!({"at": now + 2, "by": "nunup_batum", "bed": {
				"body": {"kind": "playlist", "source": "playlist:night", "index": 0},
				"position": 185.0, "duration": 190.0, "playing": false, "sampled_at": now + 2
			}})
			.to_string(),
		);
		let reply = dispatch(stale, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.expect("a stale sample is no error: the standing row is the answer");
		let row = value_json(&reply);
		assert_eq!(row["bed"]["index"], json!(1), "the skip's item stands");
		assert_eq!(
			row["bed"]["position"].as_f64(),
			Some(0.0),
			"…and its own second, not the old body's: {row}"
		);
		assert_eq!(row["bed"]["playing"], json!(true), "…and its play state");
		assert_eq!(row["bed"]["duration"].as_f64(), Some(0.0));

		// **the same sample about the body that stands is applied**
		let mut fresh = msg("stage/nunup_batum");
		fresh.value = Some(
			json!({"at": now + 3, "by": "nunup_batum", "bed": {
				"body": {"kind": "playlist", "source": "playlist:night", "index": 1},
				"position": 3.0, "duration": 200.0, "playing": true, "sampled_at": now + 3
			}})
			.to_string(),
		);
		let reply = dispatch(fresh, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&reply)["bed"]["position"].as_f64(), Some(3.0));

		// **a client that does not know the field keeps working**: a beat with no
		// `body` is the one this tree wrote before the field existed
		let mut old = msg("stage/nunup_batum");
		old.value = Some(stage_sample(now + 4, now + 4, 9.0, true));
		let reply = dispatch(old, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&reply)["bed"]["position"].as_f64(), Some(9.0));
	}

	/// **A pose row is the device's own word, and its one home** (`docs/vidni.md`
	/// §1, §7.10): the device writes `pose/{device}` = `{word, at, by}`, **a hand
	/// cannot write another device's pose** and is refused, the row pings itself
	/// and never the picker's list, and there is **no `pose` field on the stage
	/// row** to answer on — the second, writable copy the re-audit found
	/// (`docs/vidni.reaudit.md` §1) is gone.
	#[test]
	fn a_pose_row_is_the_devices_own_word_and_leaves_the_room_alone() {
		let (db, ctx, mut rx) = test_setup();
		let now = common::utils::get_ms();

		// the screen is up and playing, and its row is what a hand reads
		let mut echo = msg("stage/nunup_batum");
		echo.value = Some(stage_act(now, 12.5, true));
		dispatch(echo, &ctx, &db, &user("john"), test_ip()).unwrap();
		while rx.try_recv().is_ok() {}

		// the device writes its own word
		let mut word = msg("pose/nunup_batum");
		word.value =
			Some(json!({"word": "hand", "at": now + 1, "by": "nunup_batum"}).to_string());
		let reply = dispatch(word, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(
			value_json(&reply)["word"],
			"hand",
			"the word rides the row back"
		);
		assert_eq!(value_json(&reply)["by"], "nunup_batum");

		// **a hand cannot pose a device** (§1): a write naming any other author
		// is refused, and the row that stood stands
		let mut foreign = msg("pose/nunup_batum");
		foreign.value =
			Some(json!({"word": "screen", "at": now + 2, "by": "hahad_bodok"}).to_string());
		let refused = dispatch(foreign, &ctx, &db, &user("john"), test_ip()).unwrap_err();
		assert!(
			refused.contains("device's own word"),
			"the refusal says the rule: {refused}"
		);
		assert_eq!(
			db::read(&db).pose("nunup_batum").unwrap().by,
			"nunup_batum",
			"a foreign author stores nothing"
		);

		// one row each, and the screen's row is untouched: a pose is not the room
		{
			let read = db::read(&db);
			assert_eq!(read.counts(), (1, 1), "one row and one word");
			let stage = read.stage("nunup_batum").unwrap();
			assert_eq!(
				(stage.bed.position, stage.bed.playing),
				(12.5, true),
				"the row is where it stood"
			);
			assert!(
				stage.to_json().get("pose").is_none(),
				"a pose is no field of the row"
			);
			assert_eq!(read.get_chunks("john").len(), 1, "a pose is no note either");
		}
		// the word pings its own row, never the picker's list
		let mut pings = Vec::new();
		while let Ok(ping) = rx.try_recv() {
			pings.push(ping.message.resource);
		}
		assert!(pings.iter().any(|r| r == "pose/nunup_batum"));
		assert!(
			!pings.iter().any(|r| r == "stage"),
			"a word does not move the directory"
		);

		// a word that is not a pose is refused, and the standing row is unchanged
		for bad in ["square", "SCREEN", ""] {
			let mut write = msg("pose/nunup_batum");
			write.value =
				Some(json!({"word": bad, "at": now + 4, "by": "nunup_batum"}).to_string());
			assert!(
				dispatch(write, &ctx, &db, &user("john"), test_ip()).is_err(),
				"'{bad}' is not a pose word"
			);
		}
		assert_eq!(
			db::read(&db).pose("nunup_batum").unwrap().by,
			"nunup_batum",
			"a refused row stores nothing"
		);

		// **there is no second home for the pose**: a device cannot answer on its own
		// row, because `stage/{device}` has no `pose` group — an act that names only
		// one names no group at all, and is refused with the row as it stood
		let stood = db::read(&db).stage("nunup_batum").unwrap().clone();
		let mut answer = msg("stage/nunup_batum");
		answer.value =
			Some(json!({"at": now + 3, "by": "nunup_batum", "pose": "hand"}).to_string());
		assert!(
			dispatch(answer, &ctx, &db, &user("john"), test_ip()).is_err(),
			"a pose is no stage group"
		);
		{
			let read = db::read(&db);
			let stage = read.stage("nunup_batum").unwrap();
			assert!(
				stage.to_json().get("pose").is_none(),
				"the served row has no pose key to fill: {:?}",
				stage.to_json()
			);
			assert_eq!(stage, stood, "and the refused act stamped nothing");
		}
	}

	/// **The picker is the fresh rows, and a stale row drops out while the device's
	/// own word survives** (`docs/vidni.md` §7.1, §7.4) — a screen that went quiet is
	/// not offered, and the word it left is still the row a woken device reads.
	#[test]
	fn the_directory_lists_fresh_stage_rows_only() {
		let (db, ctx, _rx) = test_setup();
		let now = common::utils::get_ms();

		// a device's own word against a device that never echoed: not a screen
		// that is up
		let mut own = msg("pose/hahad_bodok");
		own.value = Some(json!({"word": "hand", "at": now, "by": "hahad_bodok"}).to_string());
		dispatch(own, &ctx, &db, &user("john"), test_ip()).unwrap();

		// a fresh screen, and one the box accepted 46 s ago — freshness is the
		// **box's age**, so a stale row is one the box stamped long ago, not one whose
		// writer's clock was wrong
		let mut echo = msg("stage/nunup_batum");
		echo.value = Some(stage_act(now, 0.0, false));
		dispatch(echo, &ctx, &db, &user("john"), test_ip()).unwrap();
		let stale = crate::db::cue::Act::parse(&stage_act(now, 0.0, false)).unwrap();
		db::write(&db)
			.stage_act("nunup_bunup", stale, now - 46_000)
			.unwrap();

		let mut quiet = msg("pose/nunup_bunup");
		quiet.value = Some(
			json!({"word": "screen", "at": now - 46_000, "by": "nunup_bunup"}).to_string(),
		);
		dispatch(quiet, &ctx, &db, &user("john"), test_ip()).unwrap();

		let up = dispatch(msg("stage"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let rows = value_json(&up);
		assert_eq!(rows.as_array().map(Vec::len), Some(1), "one fresh row");
		assert_eq!(rows[0]["device"], "nunup_batum");
		assert!(
			rows[0]["age_ms"].as_u64().unwrap() <= 45_000,
			"every listed row carries the box's own age: {rows}"
		);

		// the stale screen is gone from the directory; its word still stands
		let read = db::read(&db);
		assert!(
			read.stage("nunup_bunup").is_some(),
			"the row is held for its window"
		);
		assert_eq!(
			read.pose("nunup_bunup").unwrap().by,
			"nunup_bunup",
			"a screen that went quiet does not take its own word with it"
		);
		assert_eq!(
			read.pose("hahad_bodok").unwrap().word,
			"hand",
			"a word is not a screen"
		);
		drop(read);

		// **held for a window, not forever** (§7.1): a write the box accepts later
		// than fresh+stale prunes a row the picker would no longer list, and leaves
		// the word alone
		let later = now + 120_000;
		let fresh = crate::db::cue::Act::parse(&stage_act(now + 1, 0.0, false)).unwrap();
		db::write(&db)
			.stage_act("nunup_batum", fresh, later)
			.unwrap();
		let read = db::read(&db);
		assert!(
			read.stage("nunup_bunup").is_none(),
			"the stale row is pruned by the next write"
		);
		assert_eq!(
			read.pose("nunup_bunup").unwrap().word,
			"screen",
			"…and pruning a screen never takes the word"
		);
		assert_eq!(
			read.counts(),
			(1, 2),
			"one fresh row, and both devices' words"
		);
	}

	/// **The presser reads its own accept** — the other half of the self-ping pass
	/// (`docs/vidni.md` §7.1; `common/src/socket.rs` skips only a message that
	/// carries a **value** it sent, never a bare ping). A write is answered with the
	/// standing row, and a read of the same resource straight after says the same
	/// thing: one row, one merge stamp, one age — and the notice carries that same
	/// row, so the writer's own socket skips it and needs no read at all.
	#[test]
	fn the_presser_reads_its_own_accept() {
		let (db, ctx, mut rx) = test_setup();
		let now = common::utils::get_ms();
		// a screen an hour fast: the answer is still the **box's** row, with the
		// device's own anchor riding beside the seconds it measured
		let writer = now + 3_600_000;
		let mut beat = msg("stage/nunup_batum");
		beat.value = Some(stage_act(writer, 12.0, true));
		let answered = dispatch(beat, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let answer = value_json(&answered);
		assert!(
			answer["at"].as_u64().unwrap() >= now,
			"the merge stamp is the box's clock, not the writer's: {answer}"
		);
		assert_eq!(
			answer["bed"]["sampled_at"].as_u64(),
			Some(writer),
			"the sample anchor is the device's own clock"
		);
		assert_eq!(answer["bed"]["position"].as_f64(), Some(12.0));
		assert!(
			answer["age_ms"].as_u64().unwrap() <= 5,
			"the answer is a row served now: {answer}"
		);

		// **the storm audit, as a cell** (`docs/vidni.md` §6): the write sends two
		// notices that carry their own answers — the row, and the roster's list —
		// and a **read notifies nothing**, so a reader that applies them re-pings
		// nothing and cannot feed itself. Two notices, then silence.
		let notice = rx.try_recv().expect("the write's own row notice");
		assert_eq!(notice.message.resource, "stage/nunup_batum");
		assert!(
			notice.message.value.is_some(),
			"the notice carries the row, not a bare ping"
		);
		let roster = rx.try_recv().expect("the roster's own notice");
		assert_eq!(roster.message.resource, "stage");
		assert!(
			roster.message.value.is_some(),
			"the roster's notice carries the list"
		);
		assert!(rx.try_recv().is_err(), "and nothing else");

		// the presser's own read follows its accept, and is the same row
		let read = dispatch(msg("stage/nunup_batum"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert!(
			rx.try_recv().is_err(),
			"a read is not a write: it notifies nothing, so no presser can loop"
		);
		let row = value_json(&read);
		assert_eq!(row["at"], answer["at"], "one row, one merge stamp");
		assert_eq!(row["bed"], answer["bed"], "and one set of groups");
		assert_eq!(row["by"], "nunup_batum");
		assert!(
			row["age_ms"].as_u64().unwrap() <= 5,
			"the same row, a moment older: {row}"
		);
	}

	/// **A notice carries the row it is about** (`docs/vidni.md` §7.1): an applied
	/// act's `stage/{device}` push holds exactly the row its reply holds — shape and
	/// `age_ms` included — so a page that missed the reply fills its store from the
	/// push, and the writer's own socket skips it because its reply is that row
	/// (`common/src/socket.rs`). **Built once**: the two are one string.
	#[test]
	fn an_acts_notice_carries_the_row_it_is_about() {
		let (db, ctx, mut rx) = test_setup();
		let now = common::utils::get_ms();
		let mut beat = msg("stage/nunup_batum");
		beat.value = Some(stage_act(now, 12.5, true));
		let reply = dispatch(beat, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();

		let notice = rx.try_recv().expect("the applied act is noticed");
		assert_eq!(notice.message.resource, "stage/nunup_batum");
		assert_eq!(
			notice.message.value.as_deref(),
			reply.value.as_deref(),
			"the notice is the reply's row, not a second reading of it"
		);
		// the shape a subscriber's store now holds, checked field by field
		let carried: Value =
			serde_json::from_str(notice.message.value.as_deref().unwrap()).unwrap();
		let answered = value_json(&reply);
		assert_eq!(carried, answered, "one row, whichever frame a page heard");
		assert_eq!(carried["bed"]["position"].as_f64(), Some(12.5));
		assert_eq!(carried["by"], "nunup_batum");
		assert!(
			carried["age_ms"].as_u64().is_some(),
			"served with the box's own age: {carried}"
		);
	}

	/// **A refused act notifies nothing** (`docs/vidni.md` §7.1): a patch that names
	/// no group the row can take is refused before the map, so the row stands and no
	/// page is told it moved.
	#[test]
	fn a_refused_act_notifies_nothing() {
		let (db, ctx, mut rx) = test_setup();
		let now = common::utils::get_ms();
		let mut answer = msg("stage/nunup_batum");
		// `pose` is not a stage group (`docs/vidni.md` §7.10): the act names nothing
		answer.value =
			Some(json!({"at": now, "by": "nunup_batum", "pose": "hand"}).to_string());
		assert!(
			dispatch(answer, &ctx, &db, &user("john"), test_ip()).is_err(),
			"an act that names no group is refused"
		);
		assert!(
			rx.try_recv().is_err(),
			"a refused act stores nothing, so it notices nobody"
		);
		assert!(db::read(&db).stage("nunup_batum").is_none());
	}

	/// **An act that applied nothing sends no notice** (`docs/vidni.md` §7.1): a
	/// redelivered act is answered the row it is already in, and the row did not move
	/// — one landing, one notice.
	#[test]
	fn a_redelivered_act_sends_no_notice() {
		let (db, ctx, mut rx) = test_setup();
		let now = common::utils::get_ms();
		let act = stage_act(now, 3.0, false);
		let mut first = msg("stage/nunup_batum");
		first.value = Some(act.clone());
		let landed = dispatch(first, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		while rx.try_recv().is_ok() {}

		let mut again = msg("stage/nunup_batum");
		again.value = Some(act);
		let answered = dispatch(again, &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		assert_eq!(
			value_json(&answered),
			value_json(&landed),
			"the same words are answered with the same row"
		);
		assert!(
			rx.try_recv().is_err(),
			"a redelivery moved nothing: no row notice and no roster ping"
		);
	}

	/// **A burst of acts leaves one row and one list** (`docs/vidni.md` §7.1, and the
	/// owner's trace of a pause): the hand's press and the screen's own echo of it
	/// landed 2 ms apart, two applied writes that each moved the row a picker draws —
	/// so each pushed the row *and* the whole roster, ~1 KB to every socket, twice
	/// inside one blink. The fold holds them for [`NOTICE_FOLD`] and the window's
	/// last value wins: one row (the echo's) and one list, not four frames.
	#[test]
	fn a_burst_of_acts_leaves_one_row_and_one_list() {
		let (db, ctx, mut rx) = test_setup();
		let now = common::utils::get_ms();
		// the hand's press: pause the screen where it stands — an intent, so no
		// sample anchor (a `position` with no `sampled_at` clears it, `BedPatch::onto`)
		let mut press = msg("stage/nunup_batum");
		press.value = Some(
			json!({
				"at": now, "by": "babab_dabab",
				"bed": {"position": 23.0, "playing": false},
			})
			.to_string(),
		);
		in_window(press, &ctx, &db, &user("john"), test_ip()).unwrap();
		// the screen's own echo of the row it adopted, 2 ms later
		std::thread::sleep(std::time::Duration::from_millis(2));
		let mut echo = msg("stage/nunup_batum");
		echo.value = Some(stage_sample(now + 1_000, now + 1_000, 23.0, false));
		in_window(echo, &ctx, &db, &user("john"), test_ip()).unwrap();
		assert!(
			rx.try_recv().is_err(),
			"inside the window nothing goes out per write"
		);

		tick(&db);
		let row = rx.try_recv().expect("one row notice for the burst");
		assert_eq!(row.message.resource, "stage/nunup_batum");
		let carried = value_json(&row.message);
		assert_eq!(carried["bed"]["position"].as_f64(), Some(23.0));
		assert_eq!(carried["bed"]["playing"].as_bool(), Some(false));
		assert_eq!(
			carried["bed"]["sampled_at"].as_u64(),
			Some(now + 1_000),
			"the window's last value wins: the echo's row"
		);
		let list = rx.try_recv().expect("one roster notice for the burst");
		assert_eq!(list.message.resource, "stage");
		let rows: Vec<Value> =
			serde_json::from_str(list.message.value.as_deref().unwrap()).unwrap();
		assert_eq!(rows.len(), 1, "one screen");
		assert_eq!(
			rows[0]["bed"]["sampled_at"].as_u64(),
			Some(now + 1_000),
			"the list carries the final row too"
		);
		assert!(rx.try_recv().is_err(), "two writes, two value frames");
		assert!(
			(30..=60).contains(&(NOTICE_FOLD.as_millis() as u64)),
			"a person cannot see the window, and it is far below a beat: {NOTICE_FOLD:?}"
		);
	}

	/// **Two writes outside the window leave two of each** (`docs/vidni.md` §7.1): a
	/// window that has closed is a frame already sent, so the next write opens a new
	/// one — the fold is a burst law, not a rate limit on what a page hears.
	#[test]
	fn two_writes_outside_the_window_leave_two_rows_and_two_lists() {
		let (db, ctx, mut rx) = test_setup();
		let now = common::utils::get_ms();
		let mut first = msg("stage/nunup_batum");
		first.value = Some(stage_sample(now, now, 12.0, true));
		// `dispatch` closes the window after the write, as a box with time in it does
		dispatch(first, &ctx, &db, &user("john"), test_ip()).unwrap();
		let row = rx.try_recv().expect("the first write's row");
		assert_eq!(row.message.resource, "stage/nunup_batum");
		let list = rx.try_recv().expect("the first write's list");
		assert_eq!(list.message.resource, "stage");
		assert!(rx.try_recv().is_err());

		let mut second = msg("stage/nunup_batum");
		second.value = Some(stage_sample(now + 1_000, now + 1_000, 20.0, false));
		dispatch(second, &ctx, &db, &user("john"), test_ip()).unwrap();
		let row = rx.try_recv().expect("the second write's row");
		assert_eq!(
			value_json(&row.message)["bed"]["position"].as_f64(),
			Some(20.0)
		);
		let list = rx.try_recv().expect("the second write's list");
		assert_eq!(list.message.resource, "stage");
		assert!(rx.try_recv().is_err(), "two windows, two of each");
	}

	/// **The last writer of a burst skips the row, and both hear the list**
	/// (`docs/vidni.md` §7.1): two writes inside one window from **two connections**
	/// — the hand's press, then the screen's echo. The trailing row is the echo's,
	/// so the screen's reply already carries it and only the screen skips that
	/// frame; the hand's reply is stale by the echo, so the hand must hear it. The
	/// roster is nobody's echo: it is broadcast, and reaches both.
	#[test]
	fn the_last_writer_of_a_burst_skips_its_row_and_both_hear_the_list() {
		let (db, hand, mut rx) = test_setup();
		// the screen is a second connection on the same box, and a picker a third
		let screen = SocketCtx::new(hand.tx_resource.clone());
		let picker = SocketCtx::new(hand.tx_resource.clone());
		let now = common::utils::get_ms();
		let mut press = msg("stage/nunup_batum");
		press.value = Some(
			json!({
				"at": now, "by": "babab_dabab",
				"bed": {"position": 23.0, "playing": false},
			})
			.to_string(),
		);
		in_window(press, &hand, &db, &user("john"), test_ip()).unwrap();
		std::thread::sleep(std::time::Duration::from_millis(2));
		let mut echo = msg("stage/nunup_batum");
		echo.value = Some(stage_sample(now + 1_000, now + 1_000, 23.0, false));
		in_window(echo, &screen, &db, &user("john"), test_ip()).unwrap();
		tick(&db);

		let row = rx.try_recv().expect("one row notice for the burst");
		let roster = rx.try_recv().expect("one roster notice for the burst");
		assert!(rx.try_recv().is_err(), "two writes, two value frames");
		// the screen wrote last: its reply is the final row, so the row frame is the
		// one its author skips — and an earlier writer's never-claimed id is not in
		// its set, so it hears the frame it needs
		assert_eq!(
			common::socket::handle_resource("john", &screen, row.clone()),
			Ok(None),
			"the last writer holds the row its reply carried"
		);
		let Ok(Some(text)) = common::socket::handle_resource("john", &hand, row.clone())
		else {
			panic!("the earlier writer's reply is stale, so it must hear the last write's row")
		};
		let heard: SocketMessage = serde_json::from_str(&text).unwrap();
		assert_eq!(
			value_json(&heard)["bed"]["sampled_at"].as_u64(),
			Some(now + 1_000)
		);
		// a socket that wrote nothing hears both; the roster reaches its authors too
		assert!(matches!(
			common::socket::handle_resource("john", &picker, row),
			Ok(Some(_))
		));
		for ctx in [&hand, &screen, &picker] {
			assert!(
				matches!(
					common::socket::handle_resource("john", ctx, roster.clone()),
					Ok(Some(_))
				),
				"a hand's own press must move its picker"
			);
		}
	}

	/// **Two screens moving in one window are two rows** (`docs/vidni.md` §7.1):
	/// `stage/{device}` windows are per device, so folding never puts one screen's
	/// row under another's name; the roster is one resource, so it leaves once.
	#[test]
	fn two_screens_moving_in_one_window_are_two_rows() {
		let (db, ctx, mut rx) = test_setup();
		let now = common::utils::get_ms();
		let beats = [("nunup_batum", 1.0), ("nunup_bunup", 2.0)];
		for (device, position) in beats {
			let mut beat = msg(&format!("stage/{device}"));
			beat.value = Some(
				json!({
					"at": now, "by": device,
					"bed": {"position": position, "duration": 242.0, "playing": true, "sampled_at": now},
				})
				.to_string(),
			);
			in_window(beat, &ctx, &db, &user("john"), test_ip()).unwrap();
		}
		tick(&db);
		let mut moved = Vec::new();
		let mut list = None;
		while let Ok(frame) = rx.try_recv() {
			if frame.message.resource == "stage" {
				list = Some(frame);
			} else {
				moved.push(frame.message.resource);
			}
		}
		moved.sort();
		assert_eq!(
			moved,
			["stage/nunup_batum", "stage/nunup_bunup"],
			"two screens moving are two rows"
		);
		let list = list.expect("one roster, however many rows it holds");
		let rows: Vec<Value> =
			serde_json::from_str(list.message.value.as_deref().unwrap()).unwrap();
		assert_eq!(rows.len(), 2, "both screens are in the one list");
		assert!(rx.try_recv().is_err(), "one list for the window");
	}

	/// **A redelivery inside an open window neither flushes nor doubles the burst**
	/// (`docs/vidni.md` §7.2): the same act again applies nothing and holds nothing,
	/// so the notice the first write opened is still the one that leaves — nothing
	/// is turned into a stale push, and nothing is sent early.
	#[test]
	fn a_redelivery_inside_the_window_does_not_flush_or_double_the_notice() {
		let (db, ctx, mut rx) = test_setup();
		let now = common::utils::get_ms();
		let act = stage_sample(now, now, 3.0, false);
		let mut first = msg("stage/nunup_batum");
		first.value = Some(act.clone());
		in_window(first, &ctx, &db, &user("john"), test_ip()).unwrap();
		let mut again = msg("stage/nunup_batum");
		again.value = Some(act);
		in_window(again, &ctx, &db, &user("john"), test_ip()).unwrap();
		tick(&db);
		let row = rx.try_recv().expect("the applied act's row");
		assert_eq!(
			value_json(&row.message)["bed"]["position"].as_f64(),
			Some(3.0)
		);
		let list = rx.try_recv().expect("the applied act's list");
		assert_eq!(list.message.resource, "stage");
		assert!(
			rx.try_recv().is_err(),
			"a redelivery adds no frame and flushes nothing stale"
		);
	}

	/// **The window closes on its own clock** (`NOTICE_FOLD`): the tick is not a
	/// cell's convenience — [`notices_service`] sleeps until the first window
	/// closes, sends what it held, and waits again. Pinned against a real (short)
	/// clock, because the seam the cells above use is only honest if the task it
	/// stands in for works.
	#[tokio::test]
	async fn the_window_closes_on_its_own_clock() {
		let (db, ctx, mut rx) = test_setup();
		let now = common::utils::get_ms();
		let mut beat = msg("stage/nunup_batum");
		beat.value = Some(stage_act(now, 0.0, false));
		in_window(beat, &ctx, &db, &user("john"), test_ip()).unwrap();
		assert!(rx.try_recv().is_err(), "held, not sent per write");

		let (stop, shutdown_rx) = watch::channel(());
		let tick = tokio::spawn(notices_service(db.clone(), shutdown_rx));
		let row = tokio::time::timeout(Duration::from_secs(2), rx.recv())
			.await
			.expect("the window closes on its own")
			.expect("the row notice arrives");
		assert_eq!(row.message.resource, "stage/nunup_batum");
		let list = tokio::time::timeout(Duration::from_secs(2), rx.recv())
			.await
			.expect("the roster follows in the same drain")
			.expect("the roster arrives");
		assert_eq!(list.message.resource, "stage");

		stop.send(()).unwrap();
		tick.await.unwrap();
	}

	/// **The roster notice carries the list** (`docs/vidni.md` §7.1): a write that
	/// moved the row a picker draws sends the *same* rows `Chunk::Stages` answers
	/// with — one helper, so the list a page is pushed and the list it would read
	/// cannot drift. Each row is served with its `device` and the box's own
	/// `age_ms` (`Stage::json_at`).
	#[test]
	fn the_roster_notice_carries_the_list_the_read_answers_with() {
		let (db, ctx, mut rx) = test_setup();
		let now = common::utils::get_ms();
		// a screen appearing is a listing write
		let mut beat = msg("stage/nunup_batum");
		beat.value = Some(stage_act(now, 0.0, false));
		dispatch(beat, &ctx, &db, &user("john"), test_ip()).unwrap();
		let row = rx.try_recv().expect("the row's notice");
		assert_eq!(row.message.resource, "stage/nunup_batum");
		let notice = rx.try_recv().expect("the roster's notice");
		assert_eq!(notice.message.resource, "stage");
		let rows: Vec<Value> =
			serde_json::from_str(notice.message.value.as_deref().unwrap()).unwrap();
		assert_eq!(rows.len(), 1, "one screen is up");
		assert_eq!(rows[0]["device"], "nunup_batum", "each row says its screen");
		assert!(
			rows[0]["age_ms"].is_u64(),
			"served with the box's own age: {}",
			rows[0]
		);
		// the notice's own `now`, off the row the helper folded: the read below is
		// taken a few milliseconds later, so its `age_ms` is the only number that
		// may have moved
		let served = rows[0]["at"].as_u64().unwrap() + rows[0]["age_ms"].as_u64().unwrap();
		assert_eq!(roster(&db, served), rows, "one helper, one list");

		// the read answers the same rows — the same content and the same age field
		let read = dispatch(msg("stage"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let answered = value_json(&read);
		assert_eq!(answered.as_array().unwrap().len(), 1);
		assert_eq!(answered[0]["device"], "nunup_batum");
		assert!(answered[0]["age_ms"].is_u64(), "the read serves the age too");
		let content = |row: &Value| {
			let mut row = row.clone();
			row.as_object_mut().unwrap().remove("age_ms");
			row
		};
		assert_eq!(
			content(&answered[0]),
			content(&rows[0]),
			"the read and the notice are one row"
		);
	}

	/// **A beat that does not move the drawn row notices only the row**
	/// (`docs/vidni.md` §7.1): a re-stamp lands (`applied`) and a picker could not
	/// see a difference (`listed` is false — `db/cue.rs::drawn` leaves the stamps
	/// out), so no roster is sent. A hand that paused a screen must not be handed a
	/// list that did not change.
	#[test]
	fn a_beat_that_does_not_move_the_drawn_row_sends_no_roster() {
		let (db, ctx, mut rx) = test_setup();
		let now = common::utils::get_ms();
		let mut first = msg("stage/nunup_batum");
		first.value = Some(stage_sample(now, now, 2.0, true));
		dispatch(first, &ctx, &db, &user("john"), test_ip()).unwrap();
		while rx.try_recv().is_ok() {}
		// the group's stamp is the **box's** clock: give it a millisecond, or a
		// second write in the same one re-stamps nothing and `applied` is false
		std::thread::sleep(std::time::Duration::from_millis(2));

		// the same sample again under a new act clock: the group is re-stamped and
		// the row notices, and nothing a picker draws moved
		let mut again = msg("stage/nunup_batum");
		again.value = Some(stage_sample(now + 1_000, now, 2.0, true));
		dispatch(again, &ctx, &db, &user("john"), test_ip()).unwrap();
		let row = rx.try_recv().expect("the row was re-stamped, so the row is noticed");
		assert_eq!(row.message.resource, "stage/nunup_batum");
		assert!(row.message.value.is_some(), "the row rides its notice");
		assert!(rx.try_recv().is_err(), "a re-stamp re-lists nothing");
	}

	/// **The list reaches its writer, the row does not** (`docs/vidni.md` §7.1): a
	/// reply carries one row, and the writer holds it — but a picker draws the
	/// list, and a hand's own press is exactly when that list must move. So the
	/// roster goes out through `SocketCtx::broadcast` (no id claimed) and the row
	/// through `notify` (claimed), and the loop's own filter is what says so.
	#[test]
	fn the_roster_notice_reaches_its_author_and_the_row_notice_does_not() {
		let (db, ctx, mut rx) = test_setup();
		let now = common::utils::get_ms();
		let mut beat = msg("stage/nunup_batum");
		beat.value = Some(stage_act(now, 0.0, false));
		dispatch(beat, &ctx, &db, &user("john"), test_ip()).unwrap();
		let row = rx.try_recv().unwrap();
		let roster = rx.try_recv().unwrap();
		assert_eq!(
			common::socket::handle_resource("john", &ctx, row.clone()),
			Ok(None),
			"the writer's own socket holds the row from its reply"
		);
		let Ok(Some(text)) = common::socket::handle_resource("john", &ctx, roster.clone()) else {
			panic!("a hand's own press must move its picker")
		};
		let heard: SocketMessage = serde_json::from_str(&text).unwrap();
		assert_eq!(heard.resource, "stage");
		assert!(heard.value.is_some(), "the roster rides its notice");
		// another socket still hears the row (`handle_resource` is per socket)
		let other = SocketCtx::new(ctx.tx_resource.clone());
		assert!(
			matches!(
				common::socket::handle_resource("nina", &other, row),
				Ok(Some(_))
			),
			"the row reaches every socket but its writer's"
		);
	}

	/// **The roster read is still a read** (`docs/vidni.md` §7.1): asking for
	/// `stage` answers the list and notifies nobody — a read feeds no loop.
	#[test]
	fn the_roster_read_is_still_a_read() {
		let (db, ctx, mut rx) = test_setup();
		let now = common::utils::get_ms();
		let mut present = msg("stage/nunup_batum");
		present.value = Some(stage_act(now, 0.0, false));
		dispatch(present, &ctx, &db, &user("john"), test_ip()).unwrap();
		while rx.try_recv().is_ok() {}

		let read = dispatch(msg("stage"), &ctx, &db, &user("john"), test_ip())
			.unwrap()
			.unwrap();
		let rows = value_json(&read);
		assert_eq!(rows[0]["device"], "nunup_batum");
		assert!(rx.try_recv().is_err(), "a read is answered, never pushed");
	}

	/// **A debug box speaks text, a release box speaks brotli** — the wire's two
	/// shapes, chosen by the build (`socket_opts`). The page reads both
	/// (`web/common/stores/socket.ts::_on_message`): a string goes straight to
	/// `on_message`, a binary is brotli-decompressed. So a debug build's devtools
	/// shows readable `{resource, value}` frames and no binary, and both crossed
	/// pairs — a release box with a dev bundle, a debug box with a release bundle
	/// — still work. `cargo test` is a debug build unless asked otherwise, so this
	/// cell pins the side it can see; the other is the same expression read the
	/// other way.
	#[test]
	fn a_debug_box_speaks_text_and_a_release_box_speaks_brotli() {
		let opts = socket_opts(&user("john"));
		assert_eq!(opts.brotli, !cfg!(debug_assertions), "the build decides the shape");
		// the frame a developer sees, in the shape the page parses: a JSON object
		// with `resource` and a `value` the page hands on — never a binary
		let frame = SocketMessage::from(("stage", &json!([{"device": "nunup_batum"}])));
		let parsed: Value = serde_json::from_str(&client::proto::to_text(&frame)).unwrap();
		assert_eq!(parsed["resource"], "stage");
		assert!(parsed["value"].is_string(), "the value rides as a string");
	}
}
