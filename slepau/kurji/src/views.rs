//! The view doors (`docs/kurji.md`'s seam 2; the ratified contract at
//! the phase 7 brief's `CONTRACT-views.md`): list/one/create/edit/delete
//! over [`crate::db::views`] — read-only membership resolution against
//! the asker's own corpus, gated the same way `timeline`/`breakdown` are.
//!
//! **A save that changes nothing is not a write** (2026-09-23): `PATCH
//! /kurji/views/{id}` answers the record and pings nobody when every field
//! it names already holds that value ([`DB::edit_view`]), and the fence's
//! erasing verbs (`out`/`unin`/`unout`) answer `Ok` even when the view
//! moved under the plan — taking something back can never be stale. Only
//! a commit that carries `added` ids keeps the `409`
//! ([`fence_flow`]).

use auth::UserClaims;
use axum::{
	Extension, Json,
	extract::{Path, Query, State},
	http::{HeaderMap, StatusCode},
	response::{IntoResponse, Response},
};
use common::{
	socket::ResourceSender,
	utils::{LockRecover, LockedAtomic},
};
use serde::{Deserialize, Serialize};

use crate::db::{
	DB, MediaId,
	facts::MAX_PAGE,
	views::{
		Buckets, Clock, Edge, Edit, FenceInResult, Filter, HOME_VIEW_STAYS, IdsFor, Layout,
		MAX_CANDIDATE_IDS, MeaningAnswers, Membership, ON_RECORD_NOT_HELD, Order, Refusal,
		Told, VIEW_MOVED, View, ViewId, answered, auth_cookie, lanli_resolve,
		lanli_resolve_now, lanli_say, lanli_unsay, meaning_of, meaning_of_edge,
	},
};

fn refuse(status: StatusCode, msg: impl Into<String>) -> Response {
	(status, msg.into()).into_response()
}

/// Every door here needs a login — a view is one person's, and `public`
/// has none.
fn login_required(user: &UserClaims) -> Option<Response> {
	if user.user == "public" {
		Some(refuse(
			StatusCode::UNAUTHORIZED,
			"You need to be logged in to see your views.",
		))
	} else {
		None
	}
}

fn not_found(e: String) -> Response { refuse(StatusCode::NOT_FOUND, e) }

/// `GET /kurji/views` — the asker's views, whole (they are small). Mints
/// the room's home view — `library` — for **every** owner the first
/// time this person touches their views, and the starter set for a
/// person who has none; `POST /kurji/views` mints them too, so a person
/// who builds their own view first still meets the worked examples.
///
/// **The read comes first.** Listing is a read; only the mint is a write,
/// and a person mints once. Taking the global write lock per listing —
/// which is what every chrome render did — was a queued writer in front
/// of every reader on the box for the sake of a check that almost always
/// answers "nothing to do" ([`DB::views_of_read`]).
pub async fn views_list(
	State(db): State<LockedAtomic<DB>>,
	Extension(user): Extension<UserClaims>,
) -> Result<impl IntoResponse, Response> {
	if let Some(r) = login_required(&user) {
		return Err(r);
	}
	let listed = db.rlock().views_of_read(&user.user);
	Ok(Json(match listed {
		Some(views) => views,
		None => db.wlock().views_of(&user.user),
	}))
}

/// A page of a view's own resolved ids is cheap here because the count
/// already resolved them — a REST caller with no socket (tavla's HTTP
/// client, `docs/kurji.md`'s "views are the sharing unit") gets a listing
/// without a second door mirroring `views/{id}/paged`.
const MEMBERS_PAGE_LIMIT: usize = 200;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ViewGetQuery {
	/// The last id the previous page ended on — exclusive, like
	/// `timeline`'s `before`. `resolve_view`'s `BTreeSet` gives a stable
	/// order to page over without a socket.
	after: Option<MediaId>,
	/// `?count=0` (or `false`) — don't resolve the view at all. Absent,
	/// or anything else, counts as before.
	count: Option<String>,
}

impl ViewGetQuery {
	fn wants_count(&self) -> bool {
		!matches!(self.count.as_deref(), Some("0") | Some("false"))
	}
}

#[derive(Serialize)]
pub struct ViewAnswer {
	#[serde(flatten)]
	view: View,
	/// The resolved count, or `null` when a meaning filter needed lanli
	/// and it couldn't answer — the honest-absent line
	/// (`docs/kurji.md`), never a guessed number. **Left out of the
	/// answer entirely** (not `null`) when the caller asked `?count=0`:
	/// "you didn't ask" and "it couldn't be had" are different answers.
	#[serde(skip_serializing_if = "Option::is_none")]
	count: Option<Option<usize>>,
	/// Up to [`MEMBERS_PAGE_LIMIT`] resolved ids past `after`, ascending —
	/// the same two absences as `count` (`null` for "lanli couldn't
	/// answer", gone for "`?count=0`"), never a guessed subset. Through
	/// [`DB::resolve_view`] (fence-aware, seam 3), so a page here can
	/// only ever hold ids the asker's own corpus and fence already say
	/// are theirs to see.
	#[serde(skip_serializing_if = "Option::is_none")]
	members: Option<Option<Vec<MediaId>>>,
	/// `true` when `members` stopped at the page limit, not the view's
	/// own end — pass the last id back as `after` for the next page.
	#[serde(skip_serializing_if = "std::ops::Not::not")]
	more: bool,
}

/// `GET /kurji/views/{id}[?after=<id>][&count=0]` — one view, its
/// resolved count, and a page of its own members (`docs/kurji.md`'s
/// seam 2). The count is `null`, not `0`, when the meaning half of the
/// membership couldn't be resolved — `0` would read as "empty view",
/// which is a lie; `members` carries the same honesty. `after` pages a
/// large view without a socket — ascending id order, exclusive cursor,
/// same shape as `timeline`'s `before`.
///
/// `?count=0` (or `count=false`) is the escape for a caller that only
/// wants the record — a save, a rename, a fence tap, anything that then
/// re-reads the view to show its name and membership back. Resolving a
/// view means walking the corpus and, for a meaning membership, a lanli
/// round trip; `count=0` skips all of it, and `count`/`members` are then
/// **absent from the answer** rather than `null`. Anything else, or no
/// `count` at all, behaves exactly as before.
pub async fn views_get(
	Path(id): Path<ViewId>,
	State(db): State<LockedAtomic<DB>>,
	Extension(user): Extension<UserClaims>,
	headers: HeaderMap,
	Query(query): Query<ViewGetQuery>,
) -> Result<impl IntoResponse, Response> {
	if let Some(r) = login_required(&user) {
		return Err(r);
	}
	// The view first, under a lock that is dropped before lanli is asked
	// anything: the meaning half is resolved over the network, and no DB
	// lock may be held across that (the blind hunt's first red).
	let view = db
		.rlock()
		.get_view(id, &user.user)
		.ok_or_else(|| not_found("No view like that — it may have been deleted.".into()))?;
	if !query.wants_count() {
		return Ok(Json(ViewAnswer {
			view,
			count: None,
			members: None,
			more: false,
		}));
	}
	let token = auth_cookie(&headers).unwrap_or_default();
	let meaning = lanli_resolve(&token, &meaning_of(&view.membership)).await;
	let resolved = match &meaning {
		Err(_) => None,
		Ok(answers) => db
			.rlock()
			.resolve_view(&user.user, &view, &answered(answers))
			.ok(),
	};
	let count = resolved.as_ref().map(|ids| ids.len());
	let (members, more) = match &resolved {
		None => (None, false),
		Some(ids) => {
			// One past the limit, so its mere presence answers `more`
			// without a second pass over the set.
			let mut page: Vec<MediaId> = ids
				.iter()
				.filter(|id| query.after.is_none_or(|after| **id > after))
				.copied()
				.take(MEMBERS_PAGE_LIMIT + 1)
				.collect();
			let more = page.len() > MEMBERS_PAGE_LIMIT;
			page.truncate(MEMBERS_PAGE_LIMIT);
			(Some(page), more)
		},
	};
	Ok(Json(ViewAnswer {
		view,
		count: Some(count),
		members: Some(members),
		more,
	}))
}

#[derive(Deserialize)]
pub struct ViewCreate {
	name: String,
	#[serde(default)]
	membership: Membership,
	layout: Layout,
	/// What comes first (item 9) — absent is `newest`, which is what
	/// every view was before the field existed.
	#[serde(default)]
	order: Order,
	/// Which clock the question reads when its membership names none
	/// (`docs/room.md` §3's `clock`) — absent is `taken`, the same default.
	#[serde(default)]
	clock: Option<Clock>,
}

fn clean_name(name: &str) -> Result<String, Response> {
	let name = name.trim();
	if name.is_empty() {
		return Err(refuse(StatusCode::BAD_REQUEST, "A view needs a name."));
	}
	Ok(name.to_string())
}

/// `POST /kurji/views` — create; `{name, membership, layout, order,
/// clock}`, every field after the name optional. Mints the home view and
/// the starter set first, on a person who has neither
/// ([`DB::mint_views`]); a created view is never the home view — the flag
/// is the room's to set, never a body's.
pub async fn views_post(
	State(db): State<LockedAtomic<DB>>,
	Extension(user): Extension<UserClaims>,
	Json(body): Json<ViewCreate>,
) -> Result<impl IntoResponse, Response> {
	if let Some(r) = login_required(&user) {
		return Err(r);
	}
	let name = clean_name(&body.name)?;
	let view = {
		let mut db = db.wlock();
		// First, so a person whose very first act is building a view of
		// their own still meets the worked examples: the mint's own rule
		// is "a person who already holds a view has met them", and this
		// door used to be the one way to hold one without ever having
		// listed. The home view is minted in the same breath, for every
		// owner — it is the one view whose absence is never a state this
		// room serves.
		db.mint_views(&user.user);
		db.create_view_with_clock(
			user.user.clone(),
			name,
			body.membership,
			body.layout,
			body.order,
			body.clock.unwrap_or_default(),
		)
	};
	Ok(Json(view))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ViewEdit {
	/// The [`View::edits`] this question was written from. `Some` refuses
	/// the write when the view has moved since — `409` with
	/// [`VIEW_MOVED`], the fence's own two-phase guard
	/// (`DB::fence_plan`/`DB::fence_commit`), because a stale `PATCH`
	/// overwriting a newer question is exactly what that guard is for.
	/// `None` is an older client, which knows nothing of the version: it
	/// means last-writer-wins, exactly as before the field existed.
	at: Option<u64>,
	name: Option<String>,
	membership: Option<Membership>,
	layout: Option<Layout>,
	/// The mode the person picks and the view remembers — never a side
	/// effect of tapping a chip.
	order: Option<Order>,
	/// The question's clock when its membership names none (`View::clock`).
	clock: Option<Clock>,
}

/// `PATCH /kurji/views/{id}` — edit membership/layout/order/clock/name;
/// absent fields are untouched, exactly like `media_patch`. Broadcasts
/// `views` (scoped to the owner — a view is one person's,
/// `CONTRACT-views.md`) so a second tab or the mount re-asks instead of
/// showing a stale rename or membership — and pings **only when a write
/// happened**: an edit that asks for exactly what the record already
/// holds is no write, answers that record unchanged, and pings nobody
/// (`DB::edit_view`), so a second tab's untouched autosave can never
/// churn the first tab's `at`.
///
/// **A version the writer holds travels with every write.** `at` is the
/// [`View::edits`] the question was written from; a view that has moved
/// since refuses the whole `PATCH` — nothing is written — with `409` and
/// [`VIEW_MOVED`], the same answer [`views_fence`] gives a stale plan.
/// The guard runs first, so a stale body is refused whether or not it is
/// unchanged. A body with no `at` is an older client and lands as it
/// always did (last-writer-wins), because a writer that makes no claim
/// can't be refused.
pub async fn views_patch(
	Path(id): Path<ViewId>,
	State(db): State<LockedAtomic<DB>>,
	State(tx_resource): State<ResourceSender>,
	Extension(user): Extension<UserClaims>,
	Json(body): Json<ViewEdit>,
) -> Result<impl IntoResponse, Response> {
	if let Some(r) = login_required(&user) {
		return Err(r);
	}
	let name = match body.name {
		Some(n) => Some(clean_name(&n)?),
		None => None,
	};
	let (view, wrote) = db
		.wlock()
		.edit_view(id, &user.user, Edit {
			at: body.at,
			name,
			membership: body.membership,
			layout: body.layout,
			order: body.order,
			clock: body.clock,
		})
		.map_err(|why| {
			// A view that moved is a conflict with a sentence, never a
			// missing view: the thing to do about it is the thing the
			// person was already doing.
			if why == VIEW_MOVED {
				refuse(StatusCode::CONFLICT, why)
			} else {
				not_found(why)
			}
		})?;
	// An edit that asked for nothing pings nobody: there is no change for a
	// second tab or the mount to re-ask about, and a ping here would be
	// churn off a timer nobody is watching.
	if wrote {
		tx_resource
			.send(("views", [user.user.clone()].into()).into())
			.ok();
	}
	Ok(Json(view))
}

/// `DELETE /kurji/views/{id}` — a starter deletes like any other; the
/// **home view** ([`View::root`], `library`) does not delete at all.
/// Broadcasts `views`, same as [`views_patch`], so a gone view stops
/// rendering everywhere the asker has it open.
///
/// A refusal is answered as itself, never as a missing view: the delete
/// that names the home view comes back `409` with one sentence
/// ([`HOME_VIEW_STAYS`]) — the view plainly exists, and `404` would be a
/// lie about it. This is [`DB::fence_plan`]'s own rule for a moved view,
/// applied to the other way a delete can be turned down.
pub async fn views_delete(
	Path(id): Path<ViewId>,
	State(db): State<LockedAtomic<DB>>,
	State(tx_resource): State<ResourceSender>,
	Extension(user): Extension<UserClaims>,
) -> Result<impl IntoResponse, Response> {
	if let Some(r) = login_required(&user) {
		return Err(r);
	}
	db.wlock().delete_view(id, &user.user).map_err(|why| {
		if why == HOME_VIEW_STAYS {
			refuse(StatusCode::CONFLICT, why)
		} else {
			not_found(why)
		}
	})?;
	tx_resource
		.send(("views", [user.user.clone()].into()).into())
		.ok();
	Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct FenceBody {
	#[serde(rename = "in")]
	in_: Vec<MediaId>,
	out: Vec<MediaId>,
	/// Undo of a drop-in: take these ids back off `fence.in_`.
	unin: Vec<MediaId>,
	/// Undo of a drag-out: take these ids back off `fence.out`.
	unout: Vec<MediaId>,
}

/// `POST /kurji/views/{id}/fence` — the fence's verbs
/// (`docs/kurji.md`'s write-semantics table). Body, every field
/// optional, every one a list of media ids:
///
/// ```json
/// {"in": [], "out": [], "unin": [], "unout": []}
/// ```
///
/// - `in` — drop-in. Tells lanli what would make the membership true,
///   as the person, and refuses one sentence at a time when nothing can.
///   The told is recorded in `fence.in_`, but the **question is the whole
///   rule**: `added` names only ids the view actually holds afterwards,
///   and one the question still leaves out is answered in `refused` (its
///   told stays said, its entry stays written — `unin` is the undo, not
///   an unsay).
/// - `out` — drag-out. Always works, for every filter kind, always — and
///   it is never stale: a view that moved under the plan still takes it,
///   because erasure says nothing about the question.
/// - `unout` — **undo of a drag-out**: erases the entry, so the record
///   goes back to whatever the membership says. Nothing is told, and no
///   sentence is written in the person's voice. This is what a "Taken
///   out — Undo" toast calls; the old way round (dropping it back in)
///   asserted a told the person never said.
/// - `unin` — undo of a drop-in: erases the `fence.in_` entry. It does
///   **not** unsay the told the drop-in wrote (that is lanli's, in the
///   person's voice) — so a record can still be a member on the
///   membership's own terms afterwards. See [`DB::fence_commit`].
///
/// Answers `{view, added, refused, out, unin, unout}`: `added` are the
/// ids that landed **and the question holds** — a `fence.in_` entry is
/// the record of a told, never a membership claim — `refused` is
/// `[{id, why}]` with one sentence each (never a silent no-op), and the
/// last three echo what was asked so a caller can pair a toast with its
/// undo.
///
/// **Every verb can be refused, one id at a time**, and `refused` is
/// where all four of them answer. A drag-out for something that isn't
/// the asker's or isn't there any more writes an entry that would
/// subtract a row nobody ever had; an `unin`/`unout` for an id that was
/// on neither list undoes nothing; either side of the fence can be full
/// (`FENCE_CAP`). None of those is a silent no-op here — they are
/// dropped from the write and answered for.
///
/// The mechanism is [`DB::fence_plan`] (what each id would need said)
/// and [`DB::fence_commit`] (what landed and what was erased), with the
/// telling in between and no lock held across it — see [`fence_flow`],
/// which also takes the tolds back when the commit refuses.
/// **`409`** is that refusal, and it is the **adding** half's: a commit
/// whose ids' tolds landed was planned against a question that has moved
/// since (a rename, a re-questioning, a delete), nothing was written, and
/// the answer is the one sentence saying so — [`fence_flow`] has already
/// taken the tolds back. The erasing verbs are never stale: an
/// `out`/`unin`/`unout` — or a call whose every told failed, leaving it
/// erasure-only — applies against whatever the view has become and
/// answers `Ok` with `{view, added: [], refused: [...], out/unin/unout:
/// ...}`.
/// Broadcasts `views`, same as [`views_patch`], so a drop-in, drag-out
/// or undo reaches a second tab or the mount without a re-ask. A flow
/// that answered at all pings — a per-id refusal is an answer too, and
/// the caller re-reads either way; only a no-op `PATCH` writes nothing
/// and pings nobody (`views_patch`'s own rule).
pub async fn views_fence(
	Path(id): Path<ViewId>,
	State(db): State<LockedAtomic<DB>>,
	State(tx_resource): State<ResourceSender>,
	Extension(user): Extension<UserClaims>,
	headers: HeaderMap,
	Json(body): Json<FenceBody>,
) -> Result<impl IntoResponse, Response> {
	if let Some(r) = login_required(&user) {
		return Err(r);
	}
	let pen = Lanli(auth_cookie(&headers).unwrap_or_default());
	fence_flow(db, tx_resource, &user.user, id, body, &pen)
		.await
		.map(Json)
}

/// The two lanli doors a fence flow needs, behind one seam — the same
/// reason `crate::db::views::TellLanli` is a closure on the synchronous
/// side: this crate's own tests have no librarian to answer them, and the
/// take-back is the half that only shows itself when a told *did* land.
///
/// `+ Send` on both futures is load-bearing: [`views_fence`] is an axum
/// handler, and a handler's future has to be `Send` all the way down.
trait Pen {
	/// Says one told, as the person, answering the told's id.
	/// `Ok(None)` — it landed, but this lanli didn't name it, so nothing
	/// here can ever take it back.
	fn say(
		&self,
		b3s: &[String],
		told: &Told,
	) -> impl Future<Output = Result<Option<String>, String>> + Send;
	/// [`Pen::say`]'s inverse: takes one told back off lanli.
	fn unsay(&self, told_id: &str) -> impl Future<Output = Result<(), String>> + Send;
	/// Asks the membership's meaning filters, the way a resolve does —
	/// but **after** a fence commit, because `added` is a claim about
	/// the view and the question is the only thing that can answer it
	/// ([`crate::db::views::ON_RECORD_NOT_HELD`]).
	fn resolve(
		&self,
		filters: &[Filter],
	) -> impl Future<Output = Result<MeaningAnswers, String>> + Send;
}

/// The real pair — lanli's own doors, reached with the person's own
/// cookie, because both the word and the taking back of it are theirs.
struct Lanli(String);

impl Pen for Lanli {
	async fn say(&self, b3s: &[String], told: &Told) -> Result<Option<String>, String> {
		lanli_say(&self.0, b3s, told).await
	}
	async fn unsay(&self, told_id: &str) -> Result<(), String> {
		lanli_unsay(&self.0, told_id).await
	}
	async fn resolve(&self, filters: &[Filter]) -> Result<MeaningAnswers, String> {
		lanli_resolve_now(&self.0, filters)
	}
}

/// One sentence this flow put into lanli in the person's voice, and the
/// handle to take it back with. `told` is `None` when lanli didn't name
/// the row — the one case nothing here can undo, and therefore the one
/// case that has to be said out loud.
struct Said {
	media: MediaId,
	told: Option<String>,
	text: String,
}

/// [`views_fence`]'s whole flow, with lanli behind [`Pen`].
///
/// Plan under a read lock, say the tolds with **none** held, commit under
/// a write lock — a drop-in's told is a network hop, and the door that
/// used to make it underneath `db.write()` blocked every other writer on
/// the box for as long as lanli took to answer.
///
/// The gap that buys is real, though, and this is where it is paid for.
/// A plan is decided about the view as it was; between the plan and the
/// commit the view can be renamed, re-questioned, patched or deleted, and
/// [`DB::fence_commit`] refuses while it has ([`View::edits`]) — for a
/// commit that still carries additions, the tolds' half. A refusal then
/// leaves sentences standing in the person's own voice for a membership
/// that never happened — so every told this flow wrote that nothing came
/// of is **taken back** ([`unsay_all`]), and what can't be taken back is
/// logged loud.
///
/// …and an **erasure-only** commit is never refused for a moved
/// generation: with no `added` ids left (the body erased, or every told
/// failed), the commit applies that erasure against whatever the view has
/// become and this flow answers `Ok` — `{view, added: [], refused: [...],
/// out/unin/unout: ...}` — because a drag-out that raced another tab must
/// land, not be answered with a sentence about a question it never asked.
///
/// …and a commit that *did* land is not the last word on membership: the
/// question is asked once more over the committed view, because `added`
/// is a claim about the view while `fence.in_` is only the record of the
/// told. An id the question still leaves out is refused in words
/// ([`ON_RECORD_NOT_HELD`]) and keeps its told — the person said it, and
/// `unin` is the verb that takes the entry back. A lanli that can't
/// answer leaves the claim standing: honest-absent is not a denial.
async fn fence_flow<P: Pen>(
	db: LockedAtomic<DB>,
	tx_resource: ResourceSender,
	user: &str,
	id: ViewId,
	body: FenceBody,
	pen: &P,
) -> Result<serde_json::Value, Response> {
	let plan = db
		.rlock()
		.fence_plan(user, id, &body.in_)
		.map_err(not_found)?;
	let mut result = FenceInResult::default();
	// Every sentence that actually landed, whatever became of its drop —
	// this is the list the flow has to be able to take back.
	let mut said: Vec<Said> = Vec::new();
	for outcome in plan.drops {
		match outcome {
			Err(refusal) => result.refused.push(refusal),
			Ok(drop) => {
				let b3s = [drop.b3.clone()];
				let mut failed = None;
				for told in &drop.tolds {
					match pen.say(&b3s, told).await {
						Ok(id) => said.push(Said {
							media: drop.id,
							told: id,
							text: told.text.clone(),
						}),
						Err(why) => {
							failed = Some(why);
							break;
						},
					}
				}
				match failed {
					// A drop whose second told couldn't be said is refused —
					// and the first one is no more meant than a refused
					// commit's are, so it goes back too, below.
					Some(why) => result.refused.push(Refusal { id: drop.id, why }),
					None => result.added.push(drop.id),
				}
			},
		}
	}
	let commit = db.wlock().fence_commit(
		user,
		id,
		Some(plan.at),
		&result.added,
		&body.out,
		&body.unin,
		&body.unout,
	);
	let (view, refused) = match commit {
		Ok(ok) => ok,
		Err(why) => {
			// Nothing landed, so nothing anyone said may stand.
			unsay_all(pen, id, &said).await;
			let status = if why == VIEW_MOVED {
				StatusCode::CONFLICT
			} else {
				StatusCode::NOT_FOUND
			};
			return Err(refuse(status, why));
		},
	};
	// The committed view is the one authority on what landed — an id the
	// commit itself turned down (the ceiling) never joined the fence, and
	// neither did one this same call then dragged straight back out. What
	// didn't land isn't `added`, and its sentences are unmeant.
	result.added.retain(|id| view.fence.in_.contains(id));
	said.retain(|s| !view.fence.in_.contains(&s.media));
	unsay_all(pen, id, &said).await;
	result.refused.extend(refused);
	// **`added` is a claim about the view, not about the fence** (the
	// owner's ruling: the filters interact, and a drop-in is not an
	// exemption). The question is asked once more over the committed
	// view, and an id it still leaves out is answered for in words — its
	// told stays said, because that told is the record of what the person
	// grew (`unsay_all` above only takes back sentences whose id never
	// joined the fence at all). A lanli that can't answer proves nothing:
	// those ids stay `added`, because honest-absent is not a denial. A
	// call that added nothing — a drag-out, an undo — asks nothing.
	if !result.added.is_empty() {
		match pen.resolve(&meaning_of(&view.membership)).await {
			Err(_) => {},
			Ok(answers) => {
				if let Ok(held) = db.rlock().resolve_view(user, &view, &answered(&answers)) {
					let mut kept: Vec<MediaId> = Vec::new();
					for id in std::mem::take(&mut result.added) {
						if held.contains(&id) {
							kept.push(id);
						} else {
							result.refused.push(Refusal {
								id,
								why: ON_RECORD_NOT_HELD.into(),
							});
						}
					}
					result.added = kept;
				}
			},
		}
	}
	tx_resource
		.send(("views", [user.to_string()].into()).into())
		.ok();
	Ok(serde_json::json!({
		"view": view,
		"added": result.added,
		"refused": result.refused,
		"out": body.out,
		"unin": body.unin,
		"unout": body.unout,
	}))
}

/// Takes back every sentence a fence flow wrote that nothing came of.
///
/// A drop-in's told is written in the person's own voice, and a drop that
/// didn't happen must not leave one behind — that is the whole of it.
/// What can't be taken back is said **loud** instead, with the view and
/// the words: `told: None` means lanli never named the row, and a failing
/// take-back means it can't be reached. Either way there is a sentence in
/// someone's library that nobody meant, and the only honest thing left is
/// to make it findable.
async fn unsay_all<P: Pen>(pen: &P, view: ViewId, said: &[Said]) {
	for s in said {
		let why = match &s.told {
			None => "lanli didn't name it".to_string(),
			Some(told) => match pen.unsay(told).await {
				Ok(()) => continue,
				Err(why) => why,
			},
		};
		log::error!(
			"Couldn't take a told back off view {view} — {why}. It still says: {:?}",
			s.text
		);
	}
}

/// `GET /kurji/views/{id}/edge` — the honesty line: `{in, close, near}`.
/// `null` fields are the same honest-absent line the view's own count
/// carries, never a guessed number (`docs/kurji.md`, "What must not
/// happen"). See [`DB::view_edge`] for the mechanism and the per-filter
/// near-miss definitions.
///
/// …and a `reason` beside them when they are absent, because this was the
/// one honest-absent door that said nothing about why: `{in: null,
/// close: null, near: []}` reads identically whether the librarian
/// couldn't be reached or the question simply can't be asked here, and an
/// asker who can't tell those apart can't act on either. The paged door
/// has answered its own `reason` all along ([`crate::socket`]); this is
/// the same sentence, from the same failures.
pub async fn views_edge(
	Path(id): Path<ViewId>,
	State(db): State<LockedAtomic<DB>>,
	Extension(user): Extension<UserClaims>,
	headers: HeaderMap,
) -> Result<impl IntoResponse, Response> {
	if let Some(r) = login_required(&user) {
		return Err(r);
	}
	let view = db
		.rlock()
		.get_view(id, &user.user)
		.ok_or_else(|| not_found("No view like that — it may have been deleted.".into()))?;
	let token = auth_cookie(&headers).unwrap_or_default();
	// Same order as `views_get`: the meaning half asked with no lock held,
	// including the near-miss band's own extra ask (`meaning_of_edge`).
	let edge = match lanli_resolve(&token, &meaning_of_edge(&view.membership)).await {
		Err(why) => Edge::unaskable(why),
		Ok(answers) => db
			.rlock()
			.view_edge(&user.user, &view, &answered(&answers))
			.unwrap_or_else(Edge::unaskable),
	};
	Ok(Json(edge))
}

/// `POST /kurji/views/counts`'s body — a membership, the chips to price
/// against it, optionally the When strip's shape, and optionally the one
/// chip to answer the *records* behind, not just the number.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct CountsBody {
	membership: Membership,
	candidates: Vec<Filter>,
	buckets: Option<Buckets>,
	ids_for: Option<IdsFor>,
}

/// How many chips one request may price. A rail is sixty; a caller
/// sending thousands is asking this box to walk its corpus thousands of
/// times over, which is the cost the whole door exists to remove.
const MAX_CANDIDATES: usize = 256;

/// `POST /kurji/views/counts` — **the door the builder's feel depends
/// on** (`docs/kurji.md`, item 6). One request, one pass: every candidate
/// filter's count *given the rest of the question*, the `add` it would
/// bring, what each clock costs, and the When strip's shape.
///
/// ```json
/// {"membership": {…}, "candidates": [{"type":"label","value":"dog"}],
///  "buckets": {"clock": "taken", "n": 48}}
/// ```
///
/// It **reads and never writes** — the builder it replaces PATCHed the
/// real view once per candidate, eight spine writes to read seven counts,
/// which is why a rail of sixty chips was never going to work. One
/// request for a whole rail, and the client debounces.
///
/// **`ids_for` is the half a chip needs to paint** (`docs/kurji.md`,
/// item 6's other end): *a strip is a lens before it's a filter* — hover
/// paints, tap commits. A strip paints from the page alone, because a
/// record carries its own clocks and its own kind; a chip can't, because
/// "which of these carry the word *dog*" is lanli's to answer.
///
/// ```json
/// {"membership": {…}, "candidates": [ … ],
///  "ids_for": {"filter": {"type":"label","value":"dog"},
///              "of": ["losab_barub", …]}}
/// ```
///
/// One candidate per request, and the answer's `ids`/`add` are collected
/// in the same pass as that candidate's `count`/`add` numbers — so the
/// paint and the pill cannot disagree, which is the one way this would
/// be worse than no paint at all. Naming the page in `of` is the shape a
/// paint wants: the answer is then exact and costs the page rather than
/// the corpus. Without it the walk is the whole corpus, capped at
/// [`crate::db::views::MAX_CANDIDATE_IDS`] with `more: true` when it
/// cuts.
///
/// **The client debounces.** Nothing here throttles a caller — kurji has
/// no per-IP rate limit — and a hover fires far faster than a corpus walk
/// wants to be asked. The rail already debounces at 400 ms; a hover
/// should ride the same beat — settle first, then ask once, and remember
/// the answer, because the membership doesn't change while a pointer
/// moves along a rail.
///
/// See [`DB::view_counts`] for the scoping rule and the honesty rules;
/// `null` anywhere in the answer means "I couldn't ask", never "nothing".
pub async fn views_counts(
	State(db): State<LockedAtomic<DB>>,
	Extension(user): Extension<UserClaims>,
	headers: HeaderMap,
	Json(body): Json<CountsBody>,
) -> Result<impl IntoResponse, Response> {
	if let Some(r) = login_required(&user) {
		return Err(r);
	}
	if body.candidates.len() > MAX_CANDIDATES {
		return Err(refuse(
			StatusCode::BAD_REQUEST,
			format!("That's more than {MAX_CANDIDATES} filters to price at once."),
		));
	}
	if body
		.ids_for
		.as_ref()
		.is_some_and(|w| w.of.len() > MAX_CANDIDATE_IDS)
	{
		return Err(refuse(
			StatusCode::BAD_REQUEST,
			format!("That's more than {MAX_CANDIDATE_IDS} records to ask about at once."),
		));
	}
	// The membership's meaning half and every candidate's, asked together
	// in one lanli round trip, with no lock held — the "one request before
	// the scan" half of one pass. A filter this build can't read rides
	// past lanli entirely (`Filter::unreadable` is its whole answer, and
	// its count is a `null` with the sentence).
	let mut asks = meaning_of(&body.membership);
	for f in body
		.candidates
		.iter()
		.chain(body.ids_for.as_ref().map(|w| &w.filter))
	{
		if !f.is_local() && f.unreadable().is_none() && !asks.contains(f) {
			asks.push(f.clone());
		}
	}
	let token = auth_cookie(&headers).unwrap_or_default();
	let answers = lanli_resolve(&token, &asks).await;
	let ask = |asked: &[Filter]| match &answers {
		Ok(answers) => answered(answers)(asked),
		Err(why) => Err(why.clone()),
	};
	let counts = db.rlock().view_counts(
		&user.user,
		&body.membership,
		&body.candidates,
		body.buckets,
		body.ids_for.as_ref(),
		&ask,
	);
	Ok(Json(counts))
}

/// The snapshot doors' one query shape: resume strictly past `after`
/// (a media id), `limit` rows at most (default and cap: the facts
/// feed's page).
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct FactsMineQuery {
	after: Option<MediaId>,
	limit: Option<usize>,
}

/// `GET /kurji/facts/mine?after=<id>&limit=` — every owned record's
/// local facts, paged (`docs/room.md` §2): the snapshot the room's
/// engine evaluates local filters over, so a hover never rides the
/// network. Ordinary login, like the views — the librarian's own feed
/// (`GET /facts`) stays whole-box and gated.
///
/// `arriving` and the run view (`runs`, `docs/ingest_status.md` §5, phase
/// 1) ride the **first** page only — both are questions about everything
/// the asker owns, off one shared pass, and the client keeps what page one
/// said. An old box's answer simply has no `runs` key and an old client
/// cannot notice it.
pub async fn facts_mine(
	Query(query): Query<FactsMineQuery>,
	State(db): State<LockedAtomic<DB>>,
	Extension(user): Extension<UserClaims>,
) -> Result<impl IntoResponse, Response> {
	if let Some(r) = login_required(&user) {
		return Err(r);
	}
	let limit = query.limit.unwrap_or(MAX_PAGE);
	Ok(Json(db.rlock().facts_mine_page(
		&user.user,
		query.after,
		limit,
	)))
}

/// `GET /kurji/facts/places?after=<id>&limit=` — where the asker's
/// records live and when a machine last wrote them (`docs/room.md` §2):
/// the tree layout, the machine strip, the mtime clock and the resolve
/// readout.
///
/// A page is the `limit` ids after `after`, and rows exist only for the
/// ones a tree names — so it can answer fewer rows than `limit`, or none,
/// and still have pages after it ([`DB::facts_places_page`]). Resume from
/// `next`, the last id examined, while `more`.
pub async fn facts_places(
	Query(query): Query<FactsMineQuery>,
	State(db): State<LockedAtomic<DB>>,
	Extension(user): Extension<UserClaims>,
) -> Result<impl IntoResponse, Response> {
	if let Some(r) = login_required(&user) {
		return Err(r);
	}
	let limit = query.limit.unwrap_or(MAX_PAGE);
	Ok(Json(db.rlock().facts_places_page(
		&user.user,
		query.after,
		limit,
	)))
}

#[cfg(test)]
mod tests {
	use std::sync::{Arc, RwLock};

	use axum::body::to_bytes;
	use common::utils::MutexRecover;
	use serde_json::{Value, json};

	use super::*;
	use crate::db::views::{Filter, NameScheme, Shape};

	fn user(name: &str) -> UserClaims {
		UserClaims {
			user: name.into(),
			..Default::default()
		}
	}

	fn test_db() -> LockedAtomic<DB> { Arc::new(RwLock::new(DB::default())) }

	async fn body_json(r: Response) -> Value {
		let bytes = to_bytes(r.into_body(), usize::MAX).await.unwrap();
		serde_json::from_slice(&bytes).unwrap()
	}

	fn flat_layout() -> Layout {
		Layout {
			shape: Shape::Flat,
			name: NameScheme::Given,
		}
	}

	/// The list mints the home view and the starter set on first ask, and a
	/// logged-out request never sees anyone's views.
	#[tokio::test]
	async fn views_list_mints_starters_and_refuses_public() {
		let db = test_db();
		let r = views_list(State(db.clone()), Extension(user("john")))
			.await
			.map(IntoResponse::into_response)
			.unwrap();
		let v = body_json(r).await;
		let items = v.as_array().unwrap();
		assert_eq!(items.len(), 4, "the library and the three worked examples");
		let home: Vec<&Value> = items
			.iter()
			.filter(|v| v["root"].as_bool() == Some(true))
			.collect();
		assert_eq!(
			home.len(),
			1,
			"exactly one home view, and it rides the wire"
		);
		assert_eq!(home[0]["name"], "library");
		assert_eq!(home[0]["starter"], false, "no worked example, no migration");
		assert!(
			home[0]["membership"]["all_of"]
				.as_array()
				.unwrap()
				.is_empty()
				&& home[0]["membership"]["folders"]
					.as_array()
					.unwrap()
					.is_empty(),
			"the blank question: {}",
			home[0]["membership"]
		);

		let err = views_list(State(db), Extension(user("public")))
			.await
			.map(IntoResponse::into_response)
			.unwrap_err();
		assert_eq!(err.status(), StatusCode::UNAUTHORIZED);
	}

	/// …and a person whose *first* act is building a view of their own
	/// still meets them: the starters used to mint on the listing alone,
	/// so anyone who created before they listed never saw a worked
	/// example again (`ensure_starters` bails the moment a person holds
	/// any view at all).
	#[tokio::test]
	async fn creating_before_ever_listing_still_mints_the_starters() {
		let db = test_db();
		views_post(
			State(db.clone()),
			Extension(user("john")),
			Json(ViewCreate {
				name: "mine".into(),
				membership: Membership::default(),
				layout: flat_layout(),
				order: Default::default(),
				clock: None,
			}),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let listed = views_list(State(db), Extension(user("john")))
			.await
			.map(IntoResponse::into_response)
			.unwrap();
		let listed = body_json(listed).await;
		let names: Vec<&str> = listed
			.as_array()
			.unwrap()
			.iter()
			.map(|v| v["name"].as_str().unwrap())
			.collect();
		assert_eq!(
			names.len(),
			5,
			"the library, the three worked examples, and mine: {names:?}"
		);
		for expected in [
			"library",
			"timeline",
			"added by hand",
			"recent arrivals",
			"mine",
		] {
			assert!(
				names.contains(&expected),
				"{expected} missing from {names:?}"
			);
		}
	}

	/// Create, then read it back with its resolved count.
	#[tokio::test]
	async fn create_then_get_answers_the_view_and_its_count() {
		let db = test_db();
		db.wlock().add(
			crate::db::Media {
				id: 1u64.into(),
				meta: crate::db::meta::FileMeta::from(&vec![1u8]),
				..Default::default()
			},
			"john".into(),
		);
		let created = views_post(
			State(db.clone()),
			Extension(user("john")),
			Json(ViewCreate {
				name: "  everything  ".into(),
				membership: Membership::default(),
				layout: flat_layout(),
				order: Default::default(),
				clock: None,
			}),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let created = body_json(created).await;
		assert_eq!(created["name"], "everything", "trimmed");
		let id: ViewId = created["id"].as_str().unwrap().parse().unwrap();

		let got = views_get(
			Path(id),
			State(db),
			Extension(user("john")),
			HeaderMap::new(),
			Query(ViewGetQuery::default()),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let got = body_json(got).await;
		assert_eq!(got["count"], json!(1));
		assert_eq!(
			got["members"],
			json!([MediaId::from(1u64).to_quint()]),
			"a page of the view's own members rides along with the count"
		);
		assert_eq!(
			got["more"],
			Value::Null,
			"one member, nothing past the page"
		);
	}

	/// `after` pages ascending id order without a socket — the same
	/// exclusive-cursor shape `timeline`'s `before` uses. tavla's HTTP
	/// tool (no socket) is the caller this earns its keep for.
	#[tokio::test]
	async fn views_get_pages_members_with_after() {
		let db = test_db();
		for id in [1u64, 2, 3] {
			db.wlock().add(
				crate::db::Media {
					id: id.into(),
					meta: crate::db::meta::FileMeta::from(&vec![id as u8]),
					..Default::default()
				},
				"john".into(),
			);
		}
		let view = db.wlock().create_view(
			"john".into(),
			"everything".into(),
			Membership::default(),
			flat_layout(),
			Order::default(),
		);
		let page = |after: Option<u64>| {
			let db = db.clone();
			async move {
				let got = views_get(
					Path(view.id),
					State(db),
					Extension(user("john")),
					HeaderMap::new(),
					Query(ViewGetQuery {
						after: after.map(MediaId::from),
						..Default::default()
					}),
				)
				.await
				.map(IntoResponse::into_response)
				.unwrap();
				body_json(got).await
			}
		};
		let ids = |v: &Value| -> Vec<String> {
			v["members"]
				.as_array()
				.unwrap()
				.iter()
				.map(|s| s.as_str().unwrap().to_string())
				.collect()
		};
		let quint = |id: u64| MediaId::from(id).to_quint();

		let first = page(None).await;
		assert_eq!(ids(&first), vec![quint(1), quint(2), quint(3)]);
		assert_eq!(first["more"], Value::Null);

		let rest = page(Some(1)).await;
		assert_eq!(
			ids(&rest),
			vec![quint(2), quint(3)],
			"excludes the cursor itself"
		);

		let none_left = page(Some(3)).await;
		assert!(ids(&none_left).is_empty());
	}

	/// A meaning filter with no lanli configured leaves `members` (and
	/// `count`) honestly absent — never a plausible subset
	/// (`docs/kurji.md`, "What must not happen").
	#[tokio::test]
	async fn views_get_members_are_honestly_absent_when_meaning_cant_resolve() {
		let db = test_db();
		let view = db.wlock().create_view(
			"john".into(),
			"wedding".into(),
			Membership {
				all_of: vec![crate::db::views::Filter::Label("wedding".into())],
				..Default::default()
			},
			flat_layout(),
			Order::default(),
		);
		let got = views_get(
			Path(view.id),
			State(db),
			Extension(user("john")),
			HeaderMap::new(),
			Query(ViewGetQuery::default()),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let got = body_json(got).await;
		assert_eq!(got["count"], Value::Null, "no guessed count");
		assert_eq!(got["members"], Value::Null, "no guessed subset either");
	}

	/// `?count=0` is the escape for a caller that only wants the record:
	/// no resolve, no lanli round trip, and `count`/`members` left out of
	/// the answer entirely — *absent*, which is a different thing from
	/// the `null` that means "asked, and it couldn't be answered". The
	/// default is untouched.
	#[tokio::test]
	async fn count_zero_skips_the_resolve_and_leaves_the_fields_out() {
		let db = test_db();
		db.wlock().add(
			crate::db::Media {
				id: 1u64.into(),
				meta: crate::db::meta::FileMeta::from(&vec![1u8]),
				..Default::default()
			},
			"john".into(),
		);
		let view = db.wlock().create_view(
			"john".into(),
			"everything".into(),
			Membership::default(),
			flat_layout(),
			Order::default(),
		);
		let get = |count: Option<&str>| {
			let (db, count) = (db.clone(), count.map(str::to_string));
			async move {
				let r = views_get(
					Path(view.id),
					State(db),
					Extension(user("john")),
					HeaderMap::new(),
					Query(ViewGetQuery { after: None, count }),
				)
				.await
				.map(IntoResponse::into_response)
				.unwrap();
				body_json(r).await
			}
		};

		let cheap = get(Some("0")).await;
		assert_eq!(cheap["name"], "everything", "the record itself still comes");
		assert!(
			cheap.get("count").is_none(),
			"absent, not null: {cheap:#} — a caller that didn't ask isn't \
			 being told the count couldn't be had"
		);
		assert!(cheap.get("members").is_none(), "{cheap:#}");

		let default = get(None).await;
		assert_eq!(default["count"], json!(1), "the default is unchanged");
		assert_eq!(default["members"], json!([MediaId::from(1u64).to_quint()]));
		let on = get(Some("1")).await;
		assert_eq!(on["count"], json!(1), "anything but 0/false still counts");
	}

	/// **The honesty line finally says why.** `{in: null, close: null,
	/// near: []}` reads exactly the same whether nothing came close or
	/// the librarian couldn't be reached, and an asker who can't tell
	/// those apart can't act on either — this was the one honest-absent
	/// door with no reason on it. And a door that *can* answer says
	/// nothing extra: the reason is **absent**, not `null`, which is the
	/// same "you didn't ask" / "it couldn't be had" line every other
	/// field here keeps.
	#[tokio::test]
	async fn an_edge_that_cant_ask_says_why() {
		let db = test_db();
		let unanswerable = db.wlock().create_view(
			"john".into(),
			"wedding".into(),
			Membership {
				all_of: vec![Filter::Label("wedding".into())],
				..Default::default()
			},
			flat_layout(),
			Order::default(),
		);
		let got = views_edge(
			Path(unanswerable.id),
			State(db.clone()),
			Extension(user("john")),
			HeaderMap::new(),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let got = body_json(got).await;
		assert_eq!(got["in"], Value::Null, "no guessed count");
		assert_eq!(got["close"], Value::Null);
		assert_eq!(got["near"], json!([]));
		let why = got["reason"]
			.as_str()
			.expect("the edge says why it couldn't answer");
		assert!(why.contains("lanli"), "{why}");

		// A question this box can answer on its own carries no excuse.
		let answerable = db.wlock().create_view(
			"john".into(),
			"everything".into(),
			Membership::default(),
			flat_layout(),
			Order::default(),
		);
		let got = views_edge(
			Path(answerable.id),
			State(db),
			Extension(user("john")),
			HeaderMap::new(),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let got = body_json(got).await;
		assert_eq!(got["in"], json!(0));
		assert!(
			got.get("reason").is_none(),
			"an answer needs no excuse for itself"
		);
	}

	/// A blank name refuses instead of minting an unnamed view.
	#[tokio::test]
	async fn a_blank_name_is_refused() {
		let db = test_db();
		let err = views_post(
			State(db),
			Extension(user("john")),
			Json(ViewCreate {
				name: "   ".into(),
				membership: Membership::default(),
				layout: flat_layout(),
				order: Default::default(),
				clock: None,
			}),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap_err();
		assert_eq!(err.status(), StatusCode::BAD_REQUEST);
	}

	fn resource_tx() -> ResourceSender { tokio::sync::broadcast::channel(8).0 }

	/// Edit changes only what it names; delete then makes the id 404. Both
	/// broadcast `views`, scoped to the owner, so a second tab or the mount
	/// re-asks (item 2, phase 7's `CONTRACT-views.md`).
	#[tokio::test]
	async fn edit_touches_only_named_fields_then_delete_removes_it() {
		let db = test_db();
		let tx = resource_tx();
		let mut rx = tx.subscribe();
		let view = db.wlock().create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			flat_layout(),
			Order::default(),
		);

		let edited = views_patch(
			Path(view.id),
			State(db.clone()),
			State(tx.clone()),
			Extension(user("john")),
			Json(ViewEdit {
				membership: Some(Membership {
					all_of: vec![Filter::Kind(crate::db::view::KindFacet::Image)],
					..Default::default()
				}),
				..Default::default()
			}),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let edited = body_json(edited).await;
		assert_eq!(edited["name"], "mine", "untouched");
		let ping = rx.try_recv().expect("the edit pings");
		assert_eq!(ping.message.resource, "views");
		assert_eq!(ping.users, Some(["john".to_string()].into()));

		let deleted = views_delete(
			Path(view.id),
			State(db.clone()),
			State(tx.clone()),
			Extension(user("john")),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
		let ping = rx.try_recv().expect("the delete pings too");
		assert_eq!(ping.message.resource, "views");

		let err = views_get(
			Path(view.id),
			State(db),
			Extension(user("john")),
			HeaderMap::new(),
			Query(ViewGetQuery::default()),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap_err();
		assert_eq!(err.status(), StatusCode::NOT_FOUND);
	}

	/// The home view's delete at the door: `409` with one sentence — not
	/// the `404` the shared `.map_err(not_found)` used to answer, which
	/// would be a lie about a view the same request can plainly read — and
	/// nothing moves: no write, no `views` ping. A starter still deletes
	/// like any other.
	#[tokio::test]
	async fn deleting_the_home_view_is_a_conflict_not_a_missing_view() {
		let db = test_db();
		let tx = resource_tx();
		let mut rx = tx.subscribe();
		let views = db.wlock().views_of("john");
		let home = views
			.iter()
			.find(|v| v.root)
			.cloned()
			.expect("the minted home view");
		let starter = views.iter().find(|v| v.starter).cloned().unwrap();

		let err = views_delete(
			Path(home.id),
			State(db.clone()),
			State(tx.clone()),
			Extension(user("john")),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap_err();
		assert_eq!(
			err.status(),
			StatusCode::CONFLICT,
			"the view exists; the delete is what's refused"
		);
		let body = to_bytes(err.into_body(), usize::MAX).await.unwrap();
		assert_eq!(String::from_utf8_lossy(&body), HOME_VIEW_STAYS);
		assert!(
			db.rlock().get_view(home.id, "john").is_some(),
			"a refused delete changes nothing"
		);
		assert!(rx.try_recv().is_err(), "and pings nobody");

		let gone = views_delete(
			Path(starter.id),
			State(db.clone()),
			State(tx.clone()),
			Extension(user("john")),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		assert_eq!(gone.status(), StatusCode::NO_CONTENT);
		let ping = rx.try_recv().expect("a real delete pings");
		assert_eq!(ping.message.resource, "views");
		assert!(db.rlock().get_view(starter.id, "john").is_none());
	}

	/// A drag-out always works (`docs/kurji.md`'s write-semantics table)
	/// and pings `views` too, so the fence door isn't the one that reaches
	/// nobody.
	#[tokio::test]
	async fn fence_drag_out_pings_views() {
		let db = test_db();
		let tx = resource_tx();
		let mut rx = tx.subscribe();
		let media_id: MediaId = 1u64.into();
		db.wlock().add(
			crate::db::Media {
				id: media_id,
				meta: crate::db::meta::FileMeta::from(&vec![1u8]),
				..Default::default()
			},
			"john".into(),
		);
		let view = db.wlock().create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			flat_layout(),
			Order::default(),
		);

		let fenced = views_fence(
			Path(view.id),
			State(db.clone()),
			State(tx.clone()),
			Extension(user("john")),
			HeaderMap::new(),
			Json(FenceBody {
				out: vec![media_id],
				..Default::default()
			}),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		assert_eq!(fenced.status(), StatusCode::OK);
		let ping = rx.try_recv().expect("a fence edit pings");
		assert_eq!(ping.message.resource, "views");
		assert_eq!(ping.users, Some(["john".to_string()].into()));
	}

	/// …and the door offers a real "never mind": `unout` erases the
	/// drag-out (the record comes back on the membership's own terms) and
	/// `unin` erases a drop-in's entry — neither writes a told, and the
	/// answer echoes both so a toast can pair itself with its undo.
	#[tokio::test]
	async fn fence_unout_takes_a_drag_out_back() {
		let db = test_db();
		let tx = resource_tx();
		let media_id: MediaId = 1u64.into();
		db.wlock().add(
			crate::db::Media {
				id: media_id,
				meta: crate::db::meta::FileMeta::from(&vec![1u8]),
				..Default::default()
			},
			"john".into(),
		);
		let view = db.wlock().create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			flat_layout(),
			Order::default(),
		);
		let fence = |body: FenceBody| {
			let (db, tx) = (db.clone(), tx.clone());
			async move {
				let r = views_fence(
					Path(view.id),
					State(db),
					State(tx),
					Extension(user("john")),
					HeaderMap::new(),
					Json(body),
				)
				.await
				.map(IntoResponse::into_response)
				.unwrap();
				body_json(r).await
			}
		};

		let out = fence(FenceBody {
			out: vec![media_id],
			..Default::default()
		})
		.await;
		assert_eq!(out["view"]["fence"]["out"].as_array().unwrap().len(), 1);

		let back = fence(FenceBody {
			unout: vec![media_id],
			..Default::default()
		})
		.await;
		assert_eq!(
			back["view"]["fence"]["out"],
			json!([]),
			"the drag-out is erased, not answered with a told"
		);
		assert_eq!(
			back["view"]["fence"]["in"],
			json!([]),
			"undo never asserts membership"
		);
		assert_eq!(
			back["unout"],
			json!([media_id.to_quint()]),
			"the answer echoes the undo so a toast can pair with it"
		);

		let dropped = fence(FenceBody {
			in_: vec![media_id],
			..Default::default()
		})
		.await;
		assert_eq!(dropped["added"], json!([media_id.to_quint()]));
		let unin = fence(FenceBody {
			unin: vec![media_id],
			..Default::default()
		})
		.await;
		assert_eq!(unin["view"]["fence"]["in"], json!([]));
		assert_eq!(unin["unin"], json!([media_id.to_quint()]));
	}

	/// The told that couldn't be said doesn't take the drag-out with it.
	/// A commit counts as *adding* only for the ids whose tolds actually
	/// landed: a failed tell leaves the call erasure-only, and an erasure is
	/// never stale — it lands against whatever the view has become, answers
	/// `Ok`, and pings. Before the erasing verbs were exempt the same call
	/// was a whole-call `409` and the person's drag-out silently never
	/// happened.
	#[tokio::test]
	async fn a_failed_tell_does_not_take_the_drag_out_with_it() {
		/// A pen that renames the view while the told is in flight — the
		/// generation under the plan goes stale — and then refuses the told.
		struct Renaming {
			db: LockedAtomic<DB>,
			view: ViewId,
		}
		impl Pen for Renaming {
			async fn say(&self, _: &[String], _: &Told) -> Result<Option<String>, String> {
				self
					.db
					.wlock()
					.edit_view(self.view, "john", Edit {
						name: Some("renamed".into()),
						..Default::default()
					})
					.unwrap();
				Err("lanli didn't answer.".into())
			}
			async fn unsay(&self, _: &str) -> Result<(), String> { Ok(()) }
			async fn resolve(&self, _: &[Filter]) -> Result<MeaningAnswers, String> {
				Ok(Vec::new())
			}
		}

		let db = test_db();
		let tx = resource_tx();
		let mut rx = tx.subscribe();
		let drop_id: MediaId = 1u64.into();
		let out_id: MediaId = 2u64.into();
		{
			let mut db = db.wlock();
			db.add(
				crate::db::Media {
					id: drop_id,
					meta: crate::db::meta::FileMeta::from(&vec![1u8]),
					..Default::default()
				},
				"john".into(),
			);
			db.add(
				crate::db::Media {
					id: out_id,
					meta: crate::db::meta::FileMeta::from(&vec![2u8]),
					..Default::default()
				},
				"john".into(),
			);
		}
		let view = db.wlock().create_view(
			"john".into(),
			"wedding".into(),
			Membership {
				all_of: vec![Filter::Label("wedding".into())],
				..Default::default()
			},
			flat_layout(),
			Order::default(),
		);
		let pen = Renaming {
			db: db.clone(),
			view: view.id,
		};

		let answer = fence_flow(
			db.clone(),
			tx,
			"john",
			view.id,
			FenceBody {
				in_: vec![drop_id],
				out: vec![out_id],
				..Default::default()
			},
			&pen,
		)
		.await
		.unwrap_or_else(|r| panic!("a drag-out is never stale — got {}", r.status()));

		assert_eq!(
			answer["view"]["fence"]["out"],
			json!([out_id.to_quint()]),
			"the drag-out landed: {answer:#}"
		);
		assert_eq!(
			answer["added"],
			json!([]),
			"the told never landed: {answer:#}"
		);
		assert_eq!(answer["out"], json!([out_id.to_quint()]));
		assert_eq!(
			db.rlock().get_view(view.id, "john").unwrap().fence.out,
			vec![out_id]
		);
		assert!(rx.try_recv().is_ok(), "the commit pings");
	}

	/// A pen that answers like lanli does, and moves the view out from
	/// under the plan the instant the told lands — the told-then-commit
	/// race, made exact.
	struct Moving {
		db: LockedAtomic<DB>,
		view: ViewId,
		said: std::sync::Mutex<Vec<String>>,
		unsaid: std::sync::Mutex<Vec<String>>,
	}

	impl Pen for Moving {
		async fn say(&self, _: &[String], told: &Told) -> Result<Option<String>, String> {
			self.said.mlock().push(told.text.clone());
			self
				.db
				.wlock()
				.edit_view(self.view, "john", Edit {
					name: Some("renamed".into()),
					..Default::default()
				})
				.unwrap();
			Ok(Some("told_1".into()))
		}
		async fn unsay(&self, told_id: &str) -> Result<(), String> {
			self.unsaid.mlock().push(told_id.to_string());
			Ok(())
		}
		// The commit refuses this view before any resolve is reached.
		async fn resolve(&self, _: &[Filter]) -> Result<MeaningAnswers, String> {
			Ok(Vec::new())
		}
	}

	/// The told-then-commit gap, closed (S2). A drop-in says its sentence
	/// with no lock held; if the view moves before the commit — a rename
	/// from another tab, a re-questioning, a delete — the commit refuses,
	/// and the sentence the person never got the membership for is
	/// **taken back off lanli** instead of standing there in their voice.
	#[tokio::test]
	async fn a_refused_commit_unsays_its_tolds() {
		let db = test_db();
		let tx = resource_tx();
		let media_id: MediaId = 1u64.into();
		db.wlock().add(
			crate::db::Media {
				id: media_id,
				meta: crate::db::meta::FileMeta::from(&vec![1u8]),
				..Default::default()
			},
			"john".into(),
		);
		let view = db.wlock().create_view(
			"john".into(),
			"wedding".into(),
			Membership {
				all_of: vec![Filter::Label("wedding".into())],
				..Default::default()
			},
			flat_layout(),
			Order::default(),
		);
		let pen = Moving {
			db: db.clone(),
			view: view.id,
			said: Default::default(),
			unsaid: Default::default(),
		};

		let err = fence_flow(
			db.clone(),
			tx,
			"john",
			view.id,
			FenceBody {
				in_: vec![media_id],
				..Default::default()
			},
			&pen,
		)
		.await
		.unwrap_err();

		assert_eq!(
			err.status(),
			StatusCode::CONFLICT,
			"a view that moved is a conflict, not a missing view"
		);
		assert_eq!(pen.said.mlock().len(), 1, "the told did land");
		assert_eq!(
			pen.unsaid.mlock().as_slice(),
			["told_1"],
			"…and was taken straight back off lanli"
		);
		assert!(
			db.rlock()
				.get_view(view.id, "john")
				.unwrap()
				.fence
				.in_
				.is_empty(),
			"and nothing joined the fence"
		);
	}

	/// A pen that says the told and then answers the question the way
	/// lanli does after reading `/correct` — here, the view's own
	/// `none_of` still denies the record. The async half of the honest
	/// `added`: the sentence stays said, the fence entry stays written,
	/// and the answer refuses the membership.
	struct Denying {
		said: std::sync::Mutex<Vec<String>>,
		unsaid: std::sync::Mutex<Vec<String>>,
		answers: Result<MeaningAnswers, String>,
	}

	impl Pen for Denying {
		async fn say(&self, _: &[String], told: &Told) -> Result<Option<String>, String> {
			self.said.mlock().push(told.text.clone());
			Ok(Some("told_1".into()))
		}
		async fn unsay(&self, told_id: &str) -> Result<(), String> {
			self.unsaid.mlock().push(told_id.to_string());
			Ok(())
		}
		async fn resolve(&self, _: &[Filter]) -> Result<MeaningAnswers, String> {
			self.answers.clone()
		}
	}

	/// `added` is a claim about the view, not about the fence — the async
	/// flow's half of the same rule ([`crate::db::views::fence_view`] pins
	/// the sync one). A drop whose told made half the question true, into
	/// a view whose other half still denies it, comes back refused in
	/// words: the told is *not* unsaid (it is the record of what the
	/// person grew), and the fence entry stays written.
	#[tokio::test]
	async fn a_drop_the_question_denies_is_refused_and_its_told_stays_said() {
		let db = test_db();
		let tx = resource_tx();
		let media_id: MediaId = 1u64.into();
		db.wlock().add(
			crate::db::Media {
				id: media_id,
				meta: crate::db::meta::FileMeta::from(&vec![1u8]),
				..Default::default()
			},
			"john".into(),
		);
		let view = db.wlock().create_view(
			"john".into(),
			"wedding, no dogs".into(),
			Membership {
				all_of: vec![Filter::Label("wedding".into())],
				none_of: vec![Filter::Label("dog".into())],
				..Default::default()
			},
			flat_layout(),
			Order::default(),
		);
		let pen = Denying {
			said: Default::default(),
			unsaid: Default::default(),
			answers: Ok(vec![
				// The told landed: lanli answers the wedding alone.
				(Filter::Label("wedding".into()), [(media_id, 1.0)].into()),
				// …and the view's own `none_of` still denies the record.
				(Filter::Label("dog".into()), [(media_id, 1.0)].into()),
			]),
		};

		let answer = fence_flow(
			db.clone(),
			tx.clone(),
			"john",
			view.id,
			FenceBody {
				in_: vec![media_id],
				..Default::default()
			},
			&pen,
		)
		.await
		.expect("the view is reachable");

		assert_eq!(
			answer["added"],
			json!([]),
			"the question leaves it out: {answer:#}"
		);
		assert_eq!(
			answer["refused"][0]["why"].as_str(),
			Some(ON_RECORD_NOT_HELD)
		);
		assert_eq!(
			answer["view"]["fence"]["in"],
			json!([media_id.to_quint()]),
			"the fence entry is the record of the told, and it stays"
		);
		assert_eq!(
			pen.said.mlock().as_slice(),
			["This wears the wedding label."],
			"the told landed"
		);
		assert!(
			pen.unsaid.mlock().is_empty(),
			"and nothing took it back — the person did say it"
		);

		// …and an ask that can't answer proves nothing: the same drop
		// against a lanli that refuses to answer stays `added` —
		// honest-absent is not a denial.
		let deaf = Denying {
			said: Default::default(),
			unsaid: Default::default(),
			answers: Err("lanli didn't answer.".into()),
		};
		let answer = fence_flow(
			db.clone(),
			tx,
			"john",
			view.id,
			FenceBody {
				in_: vec![media_id],
				..Default::default()
			},
			&deaf,
		)
		.await
		.expect("the view is reachable");
		assert_eq!(
			answer["added"],
			json!([media_id.to_quint()]),
			"no proof, no refusal: {answer:#}"
		);
		assert_eq!(answer["refused"], json!([]));
	}

	/// The audit's first loss, at the door: a `PATCH` written from a question
	/// another tab has already moved past is refused with `409` and the
	/// sentence, never applied over the newer question. `at` is the
	/// [`View::edits`] the patch was written from — the shape the fence door
	/// already had (`DB::fence_plan`/`DB::fence_commit`).
	#[tokio::test]
	async fn a_stale_patch_answers_409_and_leaves_the_newer_question() {
		let db = test_db();
		let tx = resource_tx();
		let mut rx = tx.subscribe();
		let view = db.wlock().create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			flat_layout(),
			Order::default(),
		);
		// Two clones of one view: tab A and tab B both hold this generation.
		let at = view.edits;

		// Tab A re-asks the question.
		let body: ViewEdit = serde_json::from_value(json!({
			"at": at,
			"membership": {"all_of": [{"type": "kind", "value": "image"}]},
		}))
		.unwrap();
		let first = views_patch(
			Path(view.id),
			State(db.clone()),
			State(tx.clone()),
			Extension(user("john")),
			Json(body),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		assert_eq!(first.status(), StatusCode::OK);
		assert_eq!(
			body_json(first).await["edits"],
			2,
			"the write moves the view on (`create_view` landed at 1)"
		);

		// Tab B's patch was written from the same generation.
		let body: ViewEdit = serde_json::from_value(json!({
			"at": at,
			"membership": {"all_of": [{"type": "kind", "value": "video"}]},
		}))
		.unwrap();
		let stale = views_patch(
			Path(view.id),
			State(db.clone()),
			State(tx.clone()),
			Extension(user("john")),
			Json(body),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap_err();
		assert_eq!(
			stale.status(),
			StatusCode::CONFLICT,
			"the view exists; the write is what's refused"
		);
		let body = to_bytes(stale.into_body(), usize::MAX).await.unwrap();
		assert_eq!(String::from_utf8_lossy(&body), VIEW_MOVED);
		let stored = db.rlock().get_view(view.id, "john").unwrap();
		assert_eq!(
			stored.membership.all_of,
			vec![Filter::Kind(crate::db::view::KindFacet::Image)],
			"the newer question is intact"
		);
		assert_eq!(stored.edits, 2, "a refused write writes nothing");
		assert!(rx.try_recv().is_ok(), "tab A's write pings");
		assert!(rx.try_recv().is_err(), "the refused one pings nobody");
	}

	/// An older client knows nothing of `at`: a versionless `PATCH` means
	/// exactly what every `PATCH` meant before the field existed —
	/// last-writer-wins, with no claim about what the writer holds. It still
	/// lands, and that is said rather than assumed.
	#[tokio::test]
	async fn a_patch_without_at_still_lands_like_it_always_did() {
		let db = test_db();
		let tx = resource_tx();
		let view = db.wlock().create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			flat_layout(),
			Order::default(),
		);
		let body: ViewEdit = serde_json::from_value(json!({
			"membership": {"all_of": [{"type": "kind", "value": "image"}]},
		}))
		.unwrap();
		let edited = views_patch(
			Path(view.id),
			State(db.clone()),
			State(tx.clone()),
			Extension(user("john")),
			Json(body),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		assert_eq!(edited.status(), StatusCode::OK);
		let stored = db.rlock().get_view(view.id, "john").unwrap();
		assert_eq!(stored.membership.all_of.len(), 1);
		assert_eq!(stored.edits, 2, "`create_view` landed at 1, the PATCH at 2");
	}

	/// An unchanged `PATCH` answers the record and pings nobody: there is
	/// nothing for a second tab or the mount to re-ask about, and the
	/// generation it answers with is the one the writer already holds — so
	/// the next real edit from that generation still lands.
	#[tokio::test]
	async fn an_unchanged_patch_answers_the_record_and_pings_nobody() {
		let db = test_db();
		let tx = resource_tx();
		let mut rx = tx.subscribe();
		let view = db.wlock().create_view(
			"john".into(),
			"mine".into(),
			Membership {
				all_of: vec![Filter::Kind(crate::db::view::KindFacet::Image)],
				..Default::default()
			},
			flat_layout(),
			Order::default(),
		);

		let body: ViewEdit = serde_json::from_value(json!({
			"at": view.edits,
			"membership": {"all_of": [{"type": "kind", "value": "image"}]},
		}))
		.unwrap();
		let same = views_patch(
			Path(view.id),
			State(db.clone()),
			State(tx.clone()),
			Extension(user("john")),
			Json(body),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		assert_eq!(same.status(), StatusCode::OK);
		let same = body_json(same).await;
		assert_eq!(same["edits"], view.edits, "the generation did not move");
		assert!(
			rx.try_recv().is_err(),
			"a save that changed nothing pings nobody"
		);

		// …and a real edit, from the same generation, still lands and pings.
		let body: ViewEdit = serde_json::from_value(json!({
			"at": view.edits,
			"membership": {"all_of": [{"type": "kind", "value": "video"}]},
		}))
		.unwrap();
		let edited = views_patch(
			Path(view.id),
			State(db.clone()),
			State(tx.clone()),
			Extension(user("john")),
			Json(body),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		assert_eq!(edited.status(), StatusCode::OK);
		assert_eq!(
			body_json(edited).await["edits"],
			view.edits + 1,
			"a real edit bumps it"
		);
		assert!(rx.try_recv().is_ok(), "a real edit pings");
	}

	/// The clock is part of the question (`docs/room.md` §3's
	/// `{membership, q, clock, order, layout}`), so it rides the record: a
	/// When-clock pick with no date filter used to read as "saved" and
	/// reset on reload (the audit's item 4b). A date filter's own clock
	/// still wins when one exists — this is the fallback the question reads
	/// when nothing names a clock.
	#[tokio::test]
	async fn the_questions_clock_rides_the_record() {
		let db = test_db();
		let tx = resource_tx();
		let created: ViewCreate = serde_json::from_value(json!({
			"name": "clocks",
			"membership": {},
			"layout": {"shape": "flat", "name": "given"},
			"clock": "mtime",
		}))
		.unwrap();
		let made = views_post(State(db.clone()), Extension(user("john")), Json(created))
			.await
			.map(IntoResponse::into_response)
			.unwrap();
		let made = body_json(made).await;
		assert_eq!(
			made["clock"], "mtime",
			"the mint keeps the clock it was named with"
		);
		let id = ViewId::from_quint(made["id"].as_str().unwrap()).unwrap();

		let body: ViewEdit = serde_json::from_value(json!({
			"at": made["edits"].as_u64(),
			"clock": "created",
		}))
		.unwrap();
		let edited = views_patch(
			Path(id),
			State(db.clone()),
			State(tx.clone()),
			Extension(user("john")),
			Json(body),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		assert_eq!(body_json(edited).await["clock"], "created");
		assert_eq!(
			serde_json::to_value(db.rlock().get_view(id, "john").unwrap()).unwrap()["clock"],
			"created"
		);
	}

	/// A stranger's edit/delete never touches someone else's view, and
	/// never pings either — nothing happened for a ping to announce.
	#[tokio::test]
	async fn strangers_cannot_edit_or_delete_someone_elses_view() {
		let db = test_db();
		let tx = resource_tx();
		let mut rx = tx.subscribe();
		let view = db.wlock().create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			flat_layout(),
			Order::default(),
		);
		let err = views_patch(
			Path(view.id),
			State(db.clone()),
			State(tx.clone()),
			Extension(user("mallory")),
			Json(ViewEdit::default()),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap_err();
		assert_eq!(err.status(), StatusCode::NOT_FOUND);
		let err = views_delete(
			Path(view.id),
			State(db.clone()),
			State(tx.clone()),
			Extension(user("mallory")),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap_err();
		assert!(rx.try_recv().is_err(), "a refused edit/delete pings nobody");
		assert_eq!(err.status(), StatusCode::NOT_FOUND);
		assert!(db.rlock().get_view(view.id, "john").is_some());
	}

	/// `POST /kurji/views/counts` — one request, a whole rail. The chip
	/// already in the question counts its own share and adds nothing; the
	/// other chip in the same dimension is priced with that dimension
	/// lifted out, which is what makes a rail of sixty readable.
	///
	/// And it **writes nothing**: the builder this replaces PATCHed the
	/// real view once per candidate.
	#[tokio::test]
	async fn the_counts_door_prices_a_rail_in_one_read_only_request() {
		let db = test_db();
		let add = |id: u64, name: &str, mime: &str| {
			let mut m = crate::db::Media {
				id: id.into(),
				name: name.into(),
				meta: crate::db::meta::FileMeta::from(&vec![id as u8]),
				..Default::default()
			};
			m.meta._type = mime.into();
			db.wlock().add(m, "john".into());
		};
		add(1, "a.jpg", "image/jpeg");
		add(2, "b.jpg", "image/jpeg");
		add(3, "c.pdf", "application/pdf");
		add(4, "d.rs", "");

		let before = db.wlock().views_of("john").len();
		let body = serde_json::json!({
			"membership": {"all_of": [{"type": "kind", "value": "image"}]},
			"candidates": [
				{"type": "kind", "value": "image"},
				{"type": "kind", "value": "document"},
				{"type": "kind", "value": "code"},
			],
		});
		let r = views_counts(
			State(db.clone()),
			Extension(user("john")),
			HeaderMap::new(),
			Json(serde_json::from_value(body).unwrap()),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let v = body_json(r).await;
		assert_eq!(v["total"], json!(2), "two photos");
		assert_eq!(v["complete"], json!(true));
		let counts = v["counts"].as_array().unwrap();
		assert_eq!(counts[0]["count"], json!(2), "its own share");
		assert_eq!(counts[0]["add"], json!(0), "already asked for");
		assert_eq!(
			counts[1]["count"],
			json!(1),
			"the document chip is priced with `kind` lifted out"
		);
		assert_eq!(counts[1]["add"], json!(1), "and it would let one in");
		assert_eq!(
			counts[2]["count"],
			json!(1),
			"code is its own kind now, not part of `other`"
		);
		assert_eq!(
			v["undated"],
			json!({"taken": 2, "created": 0, "mtime": 2}),
			"what each clock costs, before anyone picks one"
		);
		assert!(
			v.get("histogram").is_none(),
			"nobody asked for the strip: absent, not null"
		);
		assert_eq!(
			db.wlock().views_of("john").len(),
			before,
			"the counts door writes nothing — not even a view"
		);
	}

	/// **The wire the paint rides on.** One chip named in `ids_for`, and
	/// the answer carries the records behind its own numbers — the pill
	/// and the paint out of one pass, so a hover can light the grid
	/// instead of only counting it.
	#[tokio::test]
	async fn the_counts_door_answers_the_records_behind_one_chip() {
		let db = test_db();
		let img = |id: u64, name: &str, mime: &str| {
			let mut m = crate::db::Media {
				id: id.into(),
				name: name.into(),
				..Default::default()
			};
			m.meta._type = mime.into();
			m
		};
		db.wlock().add(img(1, "a.jpg", "image/jpeg"), "john".into());
		let pdf = db
			.wlock()
			.add(img(2, "b.pdf", "application/pdf"), "john".into())
			.rlock()
			.id;

		let body = json!({
			"membership": {"all_of": [{"type": "kind", "value": "image"}]},
			"candidates": [{"type": "kind", "value": "document"}],
			"ids_for": {"filter": {"type": "kind", "value": "document"}},
		});
		let r = views_counts(
			State(db.clone()),
			Extension(user("john")),
			HeaderMap::new(),
			Json(serde_json::from_value(body).unwrap()),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let v = body_json(r).await;
		assert_eq!(v["counts"][0]["count"], json!(1));
		assert_eq!(v["counts"][0]["add"], json!(1));
		assert_eq!(
			v["ids"],
			json!({
				"filter": {"type": "kind", "value": "document"},
				"ids": [pdf.to_quint()],
				"add": [pdf.to_quint()],
			}),
			"the same record the two numbers counted, named"
		);

		// Nobody asked: absent, not null — the same line `histogram`
		// holds one field up.
		let r = views_counts(
			State(db),
			Extension(user("john")),
			HeaderMap::new(),
			Json(CountsBody::default()),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		assert!(body_json(r).await.get("ids").is_none());
	}

	/// The same door, logged out, and with an unreasonable rail.
	#[tokio::test]
	async fn the_counts_door_needs_a_login_and_bounds_the_rail() {
		let db = test_db();
		let err = views_counts(
			State(db.clone()),
			Extension(user("public")),
			HeaderMap::new(),
			Json(CountsBody::default()),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap_err();
		assert_eq!(err.status(), StatusCode::UNAUTHORIZED);

		let err = views_counts(
			State(db),
			Extension(user("john")),
			HeaderMap::new(),
			Json(CountsBody {
				candidates: vec![Filter::Batch("b".into()); MAX_CANDIDATES + 1],
				..Default::default()
			}),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap_err();
		assert_eq!(err.status(), StatusCode::BAD_REQUEST);

		// …and a paint asked over more records than a grid could hold.
		let err = views_counts(
			State(test_db()),
			Extension(user("john")),
			HeaderMap::new(),
			Json(CountsBody {
				ids_for: Some(IdsFor {
					filter: Filter::Batch("b".into()),
					of: vec![MediaId::from(1u64); MAX_CANDIDATE_IDS + 1],
				}),
				..Default::default()
			}),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap_err();
		assert_eq!(err.status(), StatusCode::BAD_REQUEST);
	}

	// ── the snapshot doors (`docs/room.md` §2) ──────────────────────

	/// Two owned records — a hand drop and a stowed ingest with a tree
	/// path — and a neighbour's, which must never show: the fixture both
	/// door tests read.
	fn snapshot_db() -> LockedAtomic<DB> {
		use crate::db::tree::{EntryKind, Stat, Tree};
		let db = test_db();
		{
			let mut db = db.wlock();
			db.add(
				crate::db::Media {
					id: 1u64.into(),
					name: "photo.jpg".into(),
					meta: crate::db::meta::FileMeta::from(&vec![1u8]),
					arrival: Some(Box::new(crate::db::Arrival::dropped("b1"))),
					..Default::default()
				},
				"john".into(),
			);
			db.add(
				crate::db::Media {
					id: 2u64.into(),
					name: "notes.txt".into(),
					meta: crate::db::meta::FileMeta::from(&vec![2u8]),
					counted: false,
					arrival: Some(Box::new(crate::db::Arrival::ingested("r1"))),
					..Default::default()
				},
				"john".into(),
			);
			db.add(
				crate::db::Media {
					id: 3u64.into(),
					meta: crate::db::meta::FileMeta::from(&vec![3u8]),
					..Default::default()
				},
				"bob".into(),
			);
			// The ingest's spot in the tree: 7 s, in the entry's nanoseconds.
			let b3 = db.get(2u64.into()).unwrap().rlock().meta.b3().unwrap();
			let dir = db
				.tree_mut()
				.ensure_path(Tree::root(), ["hosts", "laptop", "notes"], "john")
				.unwrap();
			db.tree_mut()
				.upsert(
					dir,
					"notes.txt",
					Stat {
						kind: EntryKind::File,
						blob: Some(b3),
						size: 1,
						mtime: 7 * 1_000_000_000,
					},
					"john",
				)
				.unwrap();
		}
		db
	}

	/// `GET /facts/mine`: every owned record's local facts, ascending by
	/// id, the shapes of `docs/room.md` §2 — and nobody else's rows.
	#[tokio::test]
	async fn facts_mine_answers_own_rows_in_room_shape() {
		let db = snapshot_db();
		let page = |after: Option<u64>, limit: Option<usize>, who: &'static str| {
			let db = db.clone();
			async move {
				let r = facts_mine(
					Query(FactsMineQuery {
						after: after.map(MediaId::from),
						limit,
					}),
					State(db),
					Extension(user(who)),
				)
				.await
				.map(IntoResponse::into_response)
				.unwrap();
				body_json(r).await
			}
		};

		let v = page(None, None, "john").await;
		let rows = v["rows"].as_array().unwrap();
		assert_eq!(rows.len(), 2, "john's two, never bob's: {v:#}");
		assert_eq!(v["more"], json!(false));

		let drop = &rows[0];
		assert_eq!(drop["id"], json!(MediaId::from(1u64).to_quint()));
		assert_eq!(drop["name"], "photo.jpg");
		assert_eq!(drop["kind"], "image", "the server's own eight-word call");
		assert_eq!(drop["counted"], json!(true));
		assert_eq!(drop["arrival"]["how"], "drop");
		assert_eq!(drop["arrival"]["batch"], "b1");
		assert_eq!(drop["size"], json!(1));
		assert!(drop["created"].as_u64().unwrap() > 0);
		assert_eq!(drop["b3"].as_str().unwrap().len(), 64, "lowercase hex");
		assert!(drop.get("taken").is_none(), "undated is absent, not null");
		assert!(drop.get("w").is_none(), "no probe, no dimensions");

		let stowed = &rows[1];
		assert_eq!(stowed["kind"], "text");
		assert_eq!(
			stowed["counted"],
			json!(false),
			"the raw fact, not the counter"
		);
		assert_eq!(stowed["arrival"]["how"], "ingest");

		// The cursor: one row a page, strictly past `after`.
		let first = page(None, Some(1), "john").await;
		assert_eq!(first["rows"].as_array().unwrap().len(), 1);
		assert_eq!(first["more"], json!(true), "a full page was cut");
		let rest = page(Some(1), Some(1), "john").await;
		assert_eq!(
			rest["rows"][0]["id"],
			json!(MediaId::from(2u64).to_quint()),
			"excludes the cursor itself"
		);
		assert_eq!(rest["more"], json!(false));

		// bob sees his own row and none of john's.
		let bobs = page(None, None, "bob").await;
		let rows = bobs["rows"].as_array().unwrap();
		assert_eq!(rows.len(), 1);
		assert_eq!(rows[0]["id"], json!(MediaId::from(3u64).to_quint()));

		// …and the logged-out see nothing at all.
		let err = facts_mine(
			Query(FactsMineQuery::default()),
			State(db),
			Extension(user("public")),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap_err();
		assert_eq!(err.status(), StatusCode::UNAUTHORIZED);
	}

	/// A run's bytes cross first and its paths last, so mid-ingest a record
	/// has neither place nor name. Those sit out of the snapshot and are
	/// counted instead — a real home ingest is tens of thousands of them at
	/// once, and the room can say nothing about a single one. The moment a
	/// tree leg names it, it joins.
	#[tokio::test]
	async fn a_record_still_crossing_sits_out_and_is_counted() {
		let db = snapshot_db();
		{
			let mut w = db.wlock();
			for id in [4u64, 5u64] {
				w.add(
					crate::db::Media {
						id: id.into(),
						meta: crate::db::meta::FileMeta::from(&vec![id as u8]),
						counted: false,
						arrival: Some(Box::new(crate::db::Arrival::ingested("r2"))),
						..Default::default()
					},
					"john".into(),
				);
			}
		}
		let ask = |after: Option<u64>, limit: Option<usize>| {
			let db = db.clone();
			async move {
				let r = facts_mine(
					Query(FactsMineQuery {
						after: after.map(MediaId::from),
						limit,
					}),
					State(db),
					Extension(user("john")),
				)
				.await
				.map(IntoResponse::into_response)
				.unwrap();
				body_json(r).await
			}
		};

		let v = ask(None, None).await;
		assert_eq!(
			v["rows"].as_array().unwrap().len(),
			2,
			"the two that are placed, never the two still crossing: {v:#}"
		);
		assert_eq!(v["arriving"], json!(2), "…and they're said, not dropped");

		// Counted on the first page and nowhere else: the count is a pass
		// over everything the person owns, and re-stating it on all
		// fifty-three pages of a big box is exactly the cost this door was
		// hanging over. A later page doesn't say it at all — the client
		// keeps what page one said (`snapshot.js`, `fold_arriving`).
		let first = ask(None, Some(1)).await;
		assert_eq!(first["arriving"], json!(2));
		assert_eq!(first["more"], json!(true));
		let rest = ask(Some(1), Some(1)).await;
		assert!(
			rest.get("arriving").is_none(),
			"the count rides page one only: {rest:#}"
		);

		// The tree leg lands and names one: it joins on the next ask, and
		// the count comes down with it.
		db.wlock()
			.patch_with(
				4u64.into(),
				Some("landed.txt".into()),
				None,
				None,
				false,
				"john",
			)
			.unwrap();
		let v = ask(None, None).await;
		let named: Vec<&str> = v["rows"]
			.as_array()
			.unwrap()
			.iter()
			.map(|r| r["name"].as_str().unwrap_or_default())
			.collect();
		assert!(named.contains(&"landed.txt"), "{named:?}");
		assert_eq!(v["arriving"], json!(1), "one still on its way");
	}

	/// A record from before the arrival stamp is not "still crossing" — it
	/// has no name and never will have an ingest to wait for, and hiding it
	/// would be losing it.
	#[tokio::test]
	async fn a_nameless_record_with_no_arrival_still_shows() {
		let db = snapshot_db();
		let r = facts_mine(
			Query(FactsMineQuery::default()),
			State(db),
			Extension(user("bob")),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let v = body_json(r).await;
		assert_eq!(v["rows"].as_array().unwrap().len(), 1, "{v:#}");
		assert_eq!(v["arriving"], json!(0));
	}

	/// `GET /facts/places`: only records the tree names, their paths and
	/// the mtime clock in seconds — the same reading the `mtime` filter
	/// answers by.
	#[tokio::test]
	async fn facts_places_answers_paths_and_the_mtime_clock_in_seconds() {
		let db = snapshot_db();
		let r = facts_places(
			Query(FactsMineQuery::default()),
			State(db.clone()),
			Extension(user("john")),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let v = body_json(r).await;
		let rows = v["rows"].as_array().unwrap();
		assert_eq!(rows.len(), 1, "the loose drop has no row: {v:#}");
		assert_eq!(rows[0]["id"], json!(MediaId::from(2u64).to_quint()));
		assert_eq!(rows[0]["paths"], json!(["hosts/laptop/notes/notes.txt"]));
		assert_eq!(rows[0]["mtime"], json!(7), "seconds on the wire, ns inside");
		assert_eq!(v["more"], json!(false));

		// A cursor past the one row: an empty page, honestly finished.
		let r = facts_places(
			Query(FactsMineQuery {
				after: Some(2u64.into()),
				limit: None,
			}),
			State(db.clone()),
			Extension(user("john")),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let v = body_json(r).await;
		assert!(v["rows"].as_array().unwrap().is_empty());
		assert_eq!(v["more"], json!(false));

		// bob's tree is his own: john's entry never names his row.
		let r = facts_places(
			Query(FactsMineQuery::default()),
			State(db),
			Extension(user("bob")),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let v = body_json(r).await;
		assert!(v["rows"].as_array().unwrap().is_empty(), "{v:#}");
	}
}
