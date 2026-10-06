use std::{borrow::Cow, collections::HashSet};

use auth::UserClaims;
use axum::{
	Json,
	extract::{Extension, Path, State},
	http::header::CONTENT_SECURITY_POLICY,
	response::IntoResponse,
};
use axum_extra::TypedHeader;
use common::{
	client_ip::ClientIp,
	conf::Conf,
	socket::{ResourceMessage, ResourceSender},
	utils::{DbError, LockedAtomic},
	vreji::{log_actor, log_actor_id},
};
use headers::ContentType;
use hyper::StatusCode;
use log::warn;
use serde::{Deserialize, Serialize};

use crate::{
	db::{
		self, DB,
		chunk::ChunkId,
		dbchunk::{self, DBChunk},
		view::{CONFLICT_OF, ChunkExport, ChunkView, ViewType},
	},
	format::value_to_html,
	serve::SERVICE,
	socket::{Chunk, authored},
};

pub async fn chunks_get_id(
	Path(id): Path<ChunkId>,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<impl IntoResponse, DbError> {
	match db::read(&db).get_chunk(id, &user_claims.user) {
		Some(chunk) => {
			log_actor_id("chunk_get_id", ip.0, &user_claims.user, id.inner().into());
			Ok(Json(chunk.chunk().clone()))
		},
		_ => Err(DbError::NotFound),
	}
}
/// The page template, `web/dist/chunk/page.html`: baked in at build time
/// by `build.rs`, so a release carries the one its own door serves. With
/// no bundle on disk the build takes the checked-in placeholder and says
/// so — a type-check must not need Parcel to have run.
///
/// `PAGE_TEMPLATE` points a running chunk at another copy. The dev lane
/// needs it: nginx there serves `web/dist_watch` (scripts/nginx.nu), and
/// Parcel's watch build hashes its assets differently from the prod build,
/// so the baked template names stylesheets that door doesn't have. Read
/// on every render so a `yarn watch` rebuild lands without a restart; a
/// copy that isn't there yet falls back to the baked one.
fn page_template() -> Cow<'static, str> {
	if let Some(path) = Conf::var(SERVICE, "PAGE_TEMPLATE") {
		match std::fs::read_to_string(&path) {
			Ok(page) => return Cow::Owned(page),
			Err(err) => {
				static ONCE: std::sync::Once = std::sync::Once::new();
				ONCE.call_once(|| {
					warn!("PAGE_TEMPLATE '{path}' can't be read ({err}); using the baked-in page")
				});
			},
		}
	}
	Cow::Borrowed(include_str!(concat!(env!("OUT_DIR"), "/page.html")))
}
/// Fills the template's slots: `PAGE_TITLE`, `PAGE_BODY`, and the edit
/// button's `PAGE_EDIT_CLASS` / `PAGE_EDIT_HREF`. Slots are bare tokens, not
/// markup, because the prod build's minifier rewrites markup (`class="x"`
/// comes out `class=x`) and a replace keyed on it misses without a sound.
fn fill_page(template: &str, title: &str, body: &str, edit: Option<&str>) -> String {
	// The member UI is a shell island, so the edit link is its route in the
	// shell (`/app/chunk/edit/<id>`): right from the front door, where this
	// page is served, and on chunk's own door nginx bounces `/app…` there.
	let (class, href) = match edit {
		Some(id) => ("visible", format!("/app/{SERVICE}/edit/{id}")),
		None => ("", String::new()),
	};
	// The body last: it is the one slot whose content someone else wrote.
	template
		.replace("PAGE_EDIT_CLASS", class)
		.replace("PAGE_EDIT_HREF", &href)
		.replace("PAGE_TITLE", title)
		.replace("PAGE_BODY", body)
}
fn make_page(title: &str, body: &str, edit: Option<&str>) -> String {
	fill_page(&page_template(), title, body, edit)
}
/// What every `/page` answer carries: the page runs in a sandbox, in an
/// opaque origin. Raw HTML passes through markdown on purpose (`format.rs`),
/// and a page renders on the same origin as every app, cookie included —
/// so a `<script>` anyone put in a shared note would run as the reader,
/// with `/chunks` PUT and `/export` in reach. Sandboxed, the HTML still
/// renders and scripts still run, but as nobody: nothing the page loads or
/// calls carries the cookie, `document.cookie` and storage throw, and the
/// apis are cross-origin doors with no CORS to open them. The navigation
/// *to* the page still carries it (a member sees a private page and the
/// edit button), and a link *from* the page navigates in place with it.
///
/// What it costs (the contract is `docs/testing.md`'s public-read row): an
/// embed of *private* media loses its credentials — public media is
/// unaffected; the page's own
/// module script and fonts are cross-origin fetches now, so `/web/` answers
/// `Access-Control-Allow-Origin: *` (scripts/nginx.nu — public, hashed
/// bytes, nothing to protect); links open in place, never a popup. If
/// private embeds ever matter, the upgrade is a cookie-less pages origin of
/// its own in `config/routes.toml` — not `allow-same-origin`, which would
/// undo all of this.
pub const PAGE_CSP: &str = "sandbox allow-scripts";

/// An html page, in its sandbox
fn page_response(status: StatusCode, page: String) -> impl IntoResponse {
	(
		status,
		TypedHeader(ContentType::html()),
		[(CONTENT_SECURITY_POLICY, PAGE_CSP)],
		page,
	)
}
/// Returns an html page.
///
/// Every caller goes through `get_chunk(id, &user)` — a super included.
/// Reach inside a person's chunks is explicit and logged when it lands
/// (docs/auth_super.md, Decisions 4 and 7), never a cookie that quietly
/// reads: a shell on the machine is a ceremony, a cookie is not.
pub async fn page_get_id(
	Path(id): Path<ChunkId>,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<impl IntoResponse, DbError> {
	match db::read(&db).get_chunk(id, &user_claims.user) {
		Some(chunk) => {
			let title: String = chunk.get_prop("title").unwrap_or_else(|| "Page".into());
			let html = value_to_html(&chunk.chunk().value);
			let id_str = id.to_quint();
			let page = make_page(
				&title,
				&html,
				if user_claims.user != "public" {
					Some(&id_str)
				} else {
					None
				},
			);
			log_actor_id("chunk_get_page", ip.0, &user_claims.user, id.inner().into());
			Ok(page_response(StatusCode::OK, page))
		},
		_ => {
			let page = make_page(
				"Not found",
				&format!(
					r#"
			<div style="text-align:center;height:90vh;display:flex;align-content:center;justify-content:center;flex-flow:column;">

			<p><code>{}</code> doesn't have access to <code>{id}</code></p>
			<p>Maybe <a href="/login?path=/page/{id}"><button>Login</button></a>?</p>

			<div>
			"#,
					user_claims.user
				),
				None,
			);
			Ok(page_response(StatusCode::NOT_FOUND, page))
		},
	}
}

async fn search_(
	db: LockedAtomic<DB>,
	user_claims: UserClaims,
	term: String,
) -> Result<impl IntoResponse, DbError> {
	// One snapshot, so the whole search reads one moment and holds no lock
	// — and the caller's own read rows beside it, for each row's `unread`.
	let (db, reads) = {
		let guard = db::read(&db);
		(guard.snapshot(), guard.read_state(&user_claims.user))
	};

	if term.is_empty() {
		return Err(DbError::Custom(
			"Search term has to be at least 1 character.".into(),
		));
	}

	let regex = regex::Regex::new(format!("(?im){}", term).as_str());

	Ok(Json(
		db.get_chunks(&user_claims.user)
			.into_iter()
			.filter_map(|chunk| {
				// The fields a reader can see: the title and the body. The
				// block is metadata — its props (`album: v1`), its claim and
				// its shares are nobody's search hits, and searching the
				// whole value was how a note was found by the name of a
				// prop it merely carried (`docs/notes.md`).
				let haystack = format!(
					"{}\n{}",
					chunk.get_prop::<String>("title").unwrap_or_default(),
					chunk.body()
				);
				let contains = if let Ok(regex) = regex.as_ref() {
					regex.is_match(&haystack)
				} else {
					haystack.contains(&term)
				};
				if contains {
					Some(ChunkView::from((
						&*db,
						&chunk,
						user_claims.user.as_str(),
						ViewType::Well,
						Some(&reads),
					)))
				} else {
					None
				}
			})
			.take(10)
			.collect::<Vec<_>>(),
	))
}
pub async fn search_get(
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Path(term): Path<String>,
) -> Result<impl IntoResponse, DbError> {
	search_(db, user_claims, term).await
}

pub async fn search_post(
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	term: String,
) -> Result<impl IntoResponse, DbError> {
	search_(db, user_claims, term).await
}

/// **"Download my data."** Promise 9's self-service half: the exit hatch is a
/// personal right, not an admin feature.
///
/// The CLI `talebox export` is the whole box, and only somebody holding the
/// machine can run it. This is the same promise at the door a member already
/// has a cookie for — and it is **scoped by construction**, because
/// [`DB::get_chunks`] is the read authority every other read here goes
/// through: it returns the caller's readable set and nothing else, and
/// nothing at all for `public`. An export that handed a member the family's
/// notes would be a data breach with a friendly name, so the scope is not
/// re-derived here.
///
/// Logged, because an exit hatch nobody can audit is its own kind of leak.
pub async fn export(
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
) -> Result<impl IntoResponse, DbError> {
	// The router's `auth_required` says this too; repeated because the promise
	// is about *whose* data, and a door that leaks the anonymous tier's view
	// of the house is the one mistake this endpoint must not make.
	if user_claims.user == "public" {
		return Err(DbError::AuthError);
	}
	let chunks: Vec<ChunkExport> = db::read(&db)
		.get_chunks(&user_claims.user)
		.iter()
		.map(ChunkExport::from)
		.collect();
	log_actor("chunk_export", ip.0, &user_claims.user);
	Ok(Json(chunks))
}

/// The whole of [`conflicts_get`]'s answer: how many copies are waiting on
/// this caller, and when the newest one landed. Shaped like the strip that
/// reads it — a count and a moment, nothing to page through.
#[derive(Serialize, Debug, PartialEq)]
pub struct ConflictsSummary {
	pub copies: usize,
	pub last_at: Option<u64>,
}

/// `GET /conflicts` — the home island's conflicts strip: the **caller's own
/// live count**, from the service that owns the inbox.
///
/// The strip used to read `/vreji/safety`'s `conflicts.copies`, which counts
/// `chunk_conflict` *log records* — wrong three ways at once: all-time (a
/// resolved copy still counted), node-wide (an admin was nagged about copies
/// the inbox wouldn't show them), and gated on `status:read` (the member who
/// could actually resolve theirs never saw a number at all). This is the
/// socket's `views/conflicts` folded to a count: scoped by [`DB::get_chunks`]
/// like every read here, zero again the moment the copies are dealt with.
///
/// Unlogged on purpose, like the socket's views and `/vreji/safety` itself:
/// home polls it on every landing, and it answers "is anything waiting on
/// me", not who read what.
pub async fn conflicts_get(
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	let mut copies = 0;
	let mut last_at: Option<u64> = None;
	// Bound to the `let`: a guard in a `for`'s iterator lives for the loop
	let chunks = db::read(&db).get_chunks(&user_claims.user);
	for chunk in chunks {
		if chunk.get_prop::<String>(CONFLICT_OF).is_some() {
			copies += 1;
			let modified = chunk.chunk().modified;
			last_at = Some(last_at.map_or(modified, |v| v.max(modified)));
		}
	}
	Ok(Json(ConflictsSummary { copies, last_at }))
}

/// What chunk can honestly tell a status reader about itself.
///
/// One row today: the reference registry this box feeds
/// ([`crate::claims`]). auth's `DBAuthStats` is the sibling — same
/// capability, same shape, same reason — and the struct is here rather
/// than inlined so a second row can join it without changing what the
/// first one is called.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct ChunkStatus {
	pub claims: crate::claims::ClaimsStatus,
}

/// `GET /status` — read-only, gated on [`auth::CAP_STATUS_READ`], exactly
/// like auth's own.
///
/// Delete-safety is kurji's promise and chunk's job: kurji refuses to lose
/// a file a note still shows, and it only knows what the notes show
/// because [`crate::claims`] keeps telling it. A box with no kurji turns
/// that off, which is *fine* — but it looked identical to a box someone
/// mis-wired, because the only thing that ever said so was one warn at
/// boot. This is the same fact, standing, so it can be asked instead of
/// caught (the hardening plan's S9).
///
/// Unlogged, like [`conflicts_get`] and `/vreji/safety`: a status row is
/// polled, and a log line per poll is noise, not a record.
pub async fn status_get(
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	if !user_claims.can(auth::CAP_STATUS_READ) {
		return Err(DbError::AuthError);
	}
	Ok(Json(ChunkStatus {
		claims: crate::claims::status(),
	}))
}

#[derive(Debug, Deserialize, Default)]
pub struct ChunkIn {
	id: Option<ChunkId>,
	value: String,
}

pub async fn chunks_put(
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	State(tx_r): State<ResourceSender>,
	ip: ClientIp,
	Json(body): Json<ChunkIn>,
) -> Result<impl IntoResponse, DbError> {
	let value = body.value;
	// **Every stored note names its own id** (`docs/notes.md`, "Identity").
	// With an id in the request the claim has to *agree* with it; with none,
	// this is a birth and the claim is what the note is born under — the
	// door believes it, exactly as the mount's does (`dacru/src/world.rs`,
	// `try_birth`), which is what makes a copy back in *the same note*.
	// Either way a value that names nobody is refused, in a sentence.
	let id = match (body.id, dbchunk::claim_of(&value)) {
		(Some(id), Some(claim)) if claim == id.to_quint() => id,
		(Some(id), _) => {
			let why = dbchunk::claim_error(&value, id).unwrap_or_else(|| {
				format!("This note doesn't name itself as '{id}'. Nothing was saved.")
			});
			return Err(DbError::Refused(why));
		},
		// The claim is the id — spelled the way ids are spelled, or the note
		// could never name itself again (a decimal id parses to the same
		// number and is not the same bytes).
		(None, Some(claim)) => match claim.parse::<ChunkId>() {
			Ok(id) if id.to_quint() == claim => id,
			_ => {
				return Err(DbError::Refused(format!(
					"'{claim}' isn't a note id, so this note can't be born under it. \
					 Nothing was saved."
				)));
			},
		},
		(None, None) => {
			return Err(DbError::Refused(
				"This note doesn't say which note it is. Every note's block carries \
				 its own id. Nothing was saved."
					.into(),
			));
		},
	};
	let db_chunk = DBChunk::from((Some(id), value.as_str(), user_claims.user.as_str()));
	let users = db_chunk.access_users();
	let users_to_notify = db::write(&db).set_chunk(db_chunk, &user_claims.user)?;
	crate::serve::conf().notify_saved();

	// Notifies users for which access has changed
	// They should request an update of their active view that uses chunks
	// upon this request
	//
	// `.ok()`, not `.unwrap()`: a broadcast send fails for exactly one reason,
	// which is that nobody is subscribed — the ordinary state of a box whose
	// clients are all speaking HTTP. Unwrapping it panicked the handler and
	// dropped the connection with no response at all, so a write that landed
	// looked to the caller like the service had died. Every other call site in
	// the tree (`socket.rs`, `fed.rs`) already ignores it.
	tx_r
		.send(authored(
			ResourceMessage::from(("chunks", users_to_notify)),
			&user_claims.user,
		))
		.ok();
	log_actor_id("chunk_put", ip.0, &user_claims.user, id.inner().into());
	// Notifies users which already have access, of the note's new content
	//
	// Only do so if modifying a chunk, because a new one won't have an id.
	// Because the user that created it will ask for them anyway almost immediately
	// since we will have told them that they have to update their view up there ^
	if body.id.is_some() {
		let snap = db::read(&db).snapshot();
		let chunk = ChunkView::from((
			&*snap,
			&snap.get_chunk(id, &user_claims.user).unwrap(),
			user_claims.user.as_str(),
		));

		tx_r
			.send(authored(
				ResourceMessage::from((format!("chunks/{}", id).as_str(), users, &chunk)),
				&user_claims.user,
			))
			.ok();
	}

	Ok(())
}

pub async fn chunks_del(
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	State(tx_r): State<ResourceSender>,
	ip: ClientIp,
	Json(input): Json<HashSet<ChunkId>>,
) -> Result<impl IntoResponse, DbError> {
	let users_to_notify = db::write(&db).del_chunk(input.to_owned(), &user_claims.user)?;
	crate::serve::conf().notify_saved();

	input.into_iter().for_each(|id| {
		log_actor_id("chunk_del", ip.0, &user_claims.user, id.inner().into());
	});

	tx_r
		.send(authored(
			ResourceMessage::from(("chunks", users_to_notify)),
			&user_claims.user,
		))
		.ok();

	Ok(())
}

/// The steps back on one note, newest first — `GET /history/{id}`. The
/// same rows the socket's `chunks/<id>/history` answers; see `db::history`.
pub async fn history_get(
	Path(id): Path<ChunkId>,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	Ok(Json(db::read(&db).history_views(id, &user_claims.user)?))
}

/// One step's value, as it was — `GET /history/{id}/{n}`.
pub async fn history_step_get(
	Path((id, n)): Path<(ChunkId, usize)>,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	let db = db::read(&db);
	let steps = db.history(id, &user_claims.user)?;
	let step = steps.get(n).ok_or(DbError::NotFound)?;
	Ok(Json(step.was.value.clone()))
}

/// Restore step `n` — `POST /history/{id}/{n}`. A new version through the
/// ordinary edit door (or, for a deleted note, its owner's re-creation
/// under the same id), so the value it replaces is the next step back.
pub async fn history_restore(
	Path((id, n)): Path<(ChunkId, usize)>,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	State(tx_r): State<ResourceSender>,
	ip: ClientIp,
) -> Result<impl IntoResponse, DbError> {
	let landed = db::write(&db).restore_chunk(id, n, &user_claims.user)?;
	crate::serve::conf().notify_saved();
	log_actor_id("chunk_restore", ip.0, &user_claims.user, id.inner().into());

	// Everyone who can see it gets the new value; anyone whose access
	// moved (a note back from the trash is news to all its readers) gets
	// the list ping. The view walks the graph the restore handed back —
	// after the guard, with nothing locked.
	let users = landed.chunk.access_users();
	let view = ChunkView::from((&*landed.graph, &landed.chunk, user_claims.user.as_str()));
	tx_r
		.send(authored(
			ResourceMessage::from((format!("chunks/{id}").as_str(), users, &view)),
			&user_claims.user,
		))
		.ok();
	tx_r
		.send(authored(
			ResourceMessage::from(("chunks", landed.users_to_notify)),
			&user_claims.user,
		))
		.ok();
	Ok(())
}

/// What the caller deleted lately and can still bring back — `GET /trash`.
pub async fn trash_get(
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	Ok(Json(db::read(&db).trash(&user_claims.user)))
}

/// What moved past this member's mark — `GET /since`, the read half of the
/// member's place (`docs/notes.md`, "What is new for me").
///
/// A filter over the same permission-scoped listing the notes app already
/// holds ([`DB::since`]): the notes this member may read whose `modified`
/// is strictly past their mark, newest first, and the place to mark next.
/// Answers `{place, ids}`; a member who has never marked is told
/// everything. A deletion is not here — no listing exposes one, so a
/// client's own id-diff stays the only delete detector.
pub async fn since_get(
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	Ok(Json(db::read(&db).since(&user_claims.user)))
}

/// The place a `POST /mark` carries.
#[derive(Debug, Deserialize)]
pub struct MarkIn {
	/// The place the member has read up to — a whole `modified` second,
	/// exactly what `GET /since` answered.
	pub place: u64,
}

/// What `POST /mark` answers: the member's place now, and whether this call
/// moved it.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct MarkAck {
	pub place: u64,
	pub moved: bool,
}

/// **Write down how far this member has read** — `POST /mark`, the write
/// half of the member's place (`docs/notes.md`, "What is new for me").
///
/// Monotone and idempotent: a place at or before the one held is a no-op
/// (`moved: false`) that writes no fact, so a device may send the place it
/// rendered as often as it likes. The mark is the member's own — it comes
/// off the caller's own claims — and a rewind never moves it. Answers
/// `{place, moved}`, the place now held.
///
/// **A move pings the member's own devices and nobody else's**, exactly as
/// tavla's `/seen` does (`slepau/tavla/src/ends.rs::post_seen`): a read state
/// is nobody else's business, so [`Chunk::ViewMark`](crate::socket::Chunk::ViewMark)
/// is re-requested on the phone the moment the laptop finishes reading —
/// cross-device clearing out of the box's own derivation, never a local
/// cache. `author` names the member, so the pusher leaves their own endpoint
/// alone (`common::push::news`): a read is not news a device needs woken for.
/// A no-op writes nothing and pings nobody.
pub async fn mark_post(
	State(db): State<LockedAtomic<DB>>,
	State(resource_tx): State<ResourceSender>,
	Extension(user_claims): Extension<UserClaims>,
	Json(body): Json<MarkIn>,
) -> Result<impl IntoResponse, DbError> {
	if user_claims.user == "public" {
		return Err(DbError::AuthError);
	}
	let mut db = db::write(&db);
	let moved = db.mark(&user_claims.user, body.place);
	let place = db.marked(&user_claims.user).unwrap_or(0);
	drop(db);
	if moved {
		let users: HashSet<String> = [user_claims.user.clone()].into_iter().collect();
		resource_tx
			.send(authored(
				ResourceMessage::from(("views/mark", users)),
				&user_claims.user,
			))
			.ok();
	}
	Ok(Json(MarkAck { place, moved }))
}

/// The note a `POST /read` opened, and the `modified` second seen.
#[derive(Debug, Deserialize)]
pub struct ReadIn {
	/// The note that was opened.
	pub chunk: ChunkId,
	/// The `modified` second of it the member saw — what `chunks/{id}`
	/// carried, never a second invented to round past it.
	pub modified: u64,
}

/// What `POST /read` answers: the member's own read for that note now, and
/// whether this call moved it.
#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct ReadAck {
	pub modified: u64,
	pub moved: bool,
}

/// **Write down that this member opened a note** — `POST /chunk/read`,
/// whose client reaches it as `/chunk/read` (`docs/notes.md`, "What is new
/// for me").
///
/// One read per (member, note) ([`DB::read_note`]): the value is the
/// `modified` second the member saw of *that* note, not a whole-island
/// watermark — opening a parent leaves every child it drew untouched, and
/// two notes shared in one second no longer shadow one another. Monotone
/// and idempotent per note: a second at or before the one held is a no-op
/// (`moved: false`) that writes no fact, so a device may re-send what it
/// rendered as often as it likes.
///
/// The read is the member's own — it comes off the caller's claims — and
/// the note must be one they may read: a row for a note they cannot open is
/// never cleared and never counted, and must not sit waiting to clear it
/// the day it is shared (`db/graph.rs::Graph::unread` filters the walk the
/// same way). Answers `{modified, moved}`, the read now held.
///
/// **A move pings the member's own devices and nobody else's** — under
/// [`Chunk::ViewMark`](crate::socket::Chunk::ViewMark), the member's own place
/// and read rows, the one resource the app holds **quiet**
/// (`web/apps/chunk/store.js::quiet_resources`: a read is not a save) and the
/// one ping a read may send:
///
/// - `views/mark` alone, because the client's own rule for this ping is what
///   re-asks **every view it holds** (`store.js::on_message`) — `views/notes`
///   (home's gear and the cards' bolds) and `views/well/<id>` (the well's
///   crumb bolds, rooted or not) — so one quiet ping covers every view that
///   now carries `unread` (`docs/notes.md`, "What is new for me").
///
/// A bare `chunks` ping would reach the same views — that is the client's
/// other whole-view road — but it is *news*, so it rings the gear on the very
/// device whose hand did the reading, and an island that says "something
/// happened elsewhere" about a note you just opened says a lie. A bare
/// `views/notes`/`views/well` ping would miss a rooted `views/well/<id>`.
/// `author` names the member, so `common::push::news` wakes nobody else: a
/// read is not news for anyone. A no-op writes nothing and pings nobody.
pub async fn read_post(
	State(db): State<LockedAtomic<DB>>,
	State(resource_tx): State<ResourceSender>,
	Extension(user_claims): Extension<UserClaims>,
	Json(body): Json<ReadIn>,
) -> Result<impl IntoResponse, DbError> {
	if user_claims.user == "public" {
		return Err(DbError::AuthError);
	}
	let mut db = db::write(&db);
	// A read is of a note that is the member's to open; `get_chunk` is the
	// authority every other read goes through. A row for a note they may
	// not read would clear it the day it was shared, so none is written.
	if db.get_chunk(body.chunk, &user_claims.user).is_none() {
		return Err(DbError::NotFound);
	}
	let moved = db.read_note(&user_claims.user, body.chunk, body.modified);
	let modified = db
		.reads_of(&user_claims.user)
		.and_then(|row| row.get(&body.chunk.to_quint()).copied())
		.unwrap_or(body.modified);
	drop(db);
	if moved {
		let users: HashSet<String> = [user_claims.user.clone()].into_iter().collect();
	for resource in [Chunk::ViewMark.path()] {
		resource_tx
			.send(authored(
				ResourceMessage::from((resource, users.clone())),
				&user_claims.user,
			))
			.ok();
	}
	}
	Ok(Json(ReadAck { modified, moved }))
}

#[cfg(test)]
mod tests {
	use std::{
		net::{IpAddr, Ipv4Addr},
		sync::{Arc, RwLock},
	};

	use axum::response::IntoResponse;

	use super::*;
	use crate::test_env::note;

	fn test_ip() -> ClientIp { ClientIp(IpAddr::V4(Ipv4Addr::LOCALHOST)) }

	fn user(name: &str) -> UserClaims {
		UserClaims {
			user: name.into(),
			..Default::default()
		}
	}

	/// The status row is for the safety screen and the people who hold the
	/// desk, not for everyone with a login — the capability is the gate,
	/// and supers pass it by short-circuit like they do everywhere.
	///
	/// Says nothing about what the row *contains*: `claims::STATUS` is one
	/// global and its own test owns it.
	#[tokio::test]
	async fn the_status_door_answers_only_a_status_reader() {
		for who in ["public", "john"] {
			assert!(
				status_get(Extension(user(who))).await.is_err(),
				"{who} holds no capability, so there is no row for them"
			);
		}

		let reader = UserClaims {
			user: "screen".into(),
			caps: [auth::CAP_STATUS_READ.to_string()].into(),
			..Default::default()
		};
		let r = status_get(Extension(reader)).await.unwrap().into_response();
		assert_eq!(r.status(), StatusCode::OK);
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		let row: serde_json::Value = serde_json::from_slice(&body).unwrap();
		assert!(
			row["claims"]["on"].is_boolean(),
			"the registry answers on/off, always — that is the whole row"
		);
	}

	/// A DB with one chunk shared with `public` and one that isn't.
	fn test_setup() -> (LockedAtomic<DB>, ChunkId, ChunkId) {
		// Keep test vreji logging out of the dev database
		crate::test_env::own_home();

		let shared = note("Public").body("Hello world\n").share("public r");
		let id_shared = shared.id();
		let private = note("Private").body("not for you\n");
		let id_private = private.id();

		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		{
			let mut db = db::write(&db);
			db.set_chunk(shared.chunk("john"), "john").unwrap();
			db.set_chunk(private.chunk("john"), "john").unwrap();
		}
		(db, id_shared, id_private)
	}

	/// **The member's place at the door** — `POST /mark` writes it and
	/// `GET /since` reads the notes that moved past it, scoped to the
	/// caller's own readable set.
	async fn since_of(db: &LockedAtomic<DB>) -> serde_json::Value {
		let r = since_get(State(db.clone()), Extension(user("john")))
			.await
			.unwrap()
			.into_response();
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		serde_json::from_slice(&body).unwrap()
	}

	async fn mark_of(db: &LockedAtomic<DB>, place: u64) -> serde_json::Value {
		let (tx, _rx) = tokio::sync::broadcast::channel(8);
		mark_of_with(db, place, tx).await
	}

	async fn mark_of_with(
		db: &LockedAtomic<DB>,
		place: u64,
		tx: common::socket::ResourceSender,
	) -> serde_json::Value {
		let r = mark_post(
			State(db.clone()),
			State(tx),
			Extension(user("john")),
			Json(MarkIn { place }),
		)
		.await
		.unwrap()
		.into_response();
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		serde_json::from_slice(&body).unwrap()
	}

	/// **A mark that moves pings the member's own devices, and nobody else's**
	/// — the road cross-device clearing takes (`docs/notes.md`, "What is new
	/// for me"): the other device re-asks every view it holds, whose rows now
	/// answer for themselves, and its gear goes quiet. `author` names the
	/// member so the pusher leaves their own endpoint alone; a no-op pings
	/// nobody.
	#[tokio::test]
	async fn a_mark_that_moves_pings_the_members_own_devices() {
		let (db, _shared, _private) = test_setup();
		let (tx, mut rx) = tokio::sync::broadcast::channel(8);

		mark_of_with(&db, 100, tx.clone()).await;
		let ping = rx.try_recv().expect("a move pings");
		assert_eq!(ping.message.resource, "views/mark");
		assert_eq!(
			ping.users,
			Some(["john".to_string()].into_iter().collect()),
			"the member's own devices, never the room"
		);
		assert_eq!(
			ping.author.as_deref(),
			Some("john"),
			"a read is not their wake"
		);

		// The same place again is a no-op: no fact, no ping.
		mark_of_with(&db, 100, tx.clone()).await;
		assert!(rx.try_recv().is_err(), "a no-op pings nobody");
	}

	/// One `POST /read` call, answered as JSON.
	async fn read_of(
		db: &LockedAtomic<DB>,
		chunk: ChunkId,
		modified: u64,
		tx: common::socket::ResourceSender,
		who: &str,
	) -> Result<serde_json::Value, DbError> {
		let r = read_post(
			State(db.clone()),
			State(tx),
			Extension(user(who)),
			Json(ReadIn { chunk, modified }),
		)
		.await?;
		let body = axum::body::to_bytes(r.into_response().into_body(), usize::MAX)
			.await
			.unwrap();
		Ok(serde_json::from_slice(&body).unwrap())
	}

	/// **A read that moves writes the member's own row and pings their own
	/// devices** — `views/mark`, once — and nobody else's. One ping reaches
	/// every view: the client's own rule for it re-asks **every** view it holds
	/// (`web/apps/chunk/store.js::on_message`), which is what refreshes
	/// `views/notes` (home's gear and the cards) and `views/well/<id>` (the
	/// well's crumb bolds, rooted or not). A bare `chunks` ping would reach the
	/// same views and *tick the gear* on the device that did the reading, which
	/// is why a read sends only the quiet one. `author` names the member, so
	/// `common::push::news` wakes nobody else, and a no-op writes nothing and
	/// pings nobody.
	#[tokio::test]
	async fn a_read_that_moves_pings_the_members_own_devices() {
		let (db, id_shared, _private) = test_setup();
		let (tx, mut rx) = tokio::sync::broadcast::channel(8);

		let ack = read_of(&db, id_shared, 100, tx.clone(), "john")
			.await
			.expect("a read of one's own note lands");
		assert_eq!(ack["moved"], true);
		assert_eq!(ack["modified"], 100, "the second the member saw");

		let mut pings = Vec::new();
		while let Ok(m) = rx.try_recv() {
			pings.push(m);
		}
		let resources: HashSet<String> =
			pings.iter().map(|p| p.message.resource.clone()).collect();
		assert_eq!(
			resources,
			HashSet::from(["views/mark".to_string()]),
			"one quiet ping: the client re-asks every held view for it \
			 (notes, well, graph, the open note), where a `chunks` ping would \
			 ring the gear on the device that read"
		);
		for p in &pings {
			assert_eq!(
				p.users,
				Some(["john".to_string()].into_iter().collect()),
				"the member's own devices, never the room"
			);
			assert_eq!(
				p.author.as_deref(),
				Some("john"),
				"a read is not their wake"
			);
		}

		// The same second again is a no-op: no fact, no ping.
		let again = read_of(&db, id_shared, 100, tx.clone(), "john")
			.await
			.unwrap();
		assert_eq!(again["moved"], false);
		assert_eq!(again["modified"], 100, "the member's own read stands");
		assert!(rx.try_recv().is_err(), "a no-op pings nobody");
	}

	/// **A read is the member's own, of a note that is theirs to open.**
	/// `public` is refused as [`mark_post`] does, and a note the member may
	/// not read is refused too — no row is written for a note they cannot
	/// open, so none can clear it the day it is shared.
	#[tokio::test]
	async fn a_read_refuses_public_and_a_note_the_member_may_not_read() {
		let (db, id_shared, _private) = test_setup();
		// Anna's note, shared with nobody: john may not read it.
		let anna = note("Anna's").body("hers\n");
		let id_anna = anna.id();
		db::write(&db)
			.set_chunk(anna.chunk("anna"), "anna")
			.unwrap();

		let (tx, _rx) = tokio::sync::broadcast::channel(8);
		for who in ["public", "john"] {
			let chunk = if who == "public" { id_shared } else { id_anna };
			let r = read_post(
				State(db.clone()),
				State(tx.clone()),
				Extension(user(who)),
				Json(ReadIn {
					chunk,
					modified: 100,
				}),
			)
			.await;
			assert!(r.is_err(), "{who} holds no read of that note");
		}
		assert_eq!(
			db::read(&db).reads_of("john"),
			None,
			"and no row sits waiting to clear anna's note the day it is shared"
		);
	}

	fn ids_of(seen: &serde_json::Value) -> Vec<String> {
		seen["ids"]
			.as_array()
			.unwrap()
			.iter()
			.map(|id| id.as_str().unwrap().to_string())
			.collect()
	}

	#[tokio::test]
	async fn the_mark_door_writes_a_place_and_since_reads_past_it() {
		let (db, id_shared, id_private) = test_setup();

		// Nothing marked: john is told everything he can read.
		let first = since_of(&db).await;
		let ids = ids_of(&first);
		assert!(ids.contains(&id_shared.to_quint()), "{ids:?}");
		assert!(ids.contains(&id_private.to_quint()), "{ids:?}");
		let place = first["place"].as_u64().unwrap();

		// Mark past everything, and the next read has nothing new.
		let ack = mark_of(&db, place + 1000).await;
		assert_eq!(ack["moved"], true);
		assert_eq!(ack["place"], place + 1000);
		let second = since_of(&db).await;
		assert!(ids_of(&second).is_empty(), "nothing moved past the mark");
		assert_eq!(second["place"], place + 1000);

		// A rewind is a no-op that does not move the place.
		let ack = mark_of(&db, 1).await;
		assert_eq!(ack["moved"], false);
		assert_eq!(ack["place"], place + 1000);
	}

	/// Acceptance: "a public page reads logged-out while `get_chunks("public")`
	/// stays empty" — the HTTP half.
	#[tokio::test]
	async fn a_public_page_reads_logged_out() {
		let (db, id_shared, id_private) = test_setup();

		let r = page_get_id(
			Path(id_shared),
			State(db.clone()),
			Extension(user("public")),
			test_ip(),
		)
		.await
		.unwrap()
		.into_response();
		assert_eq!(r.status(), StatusCode::OK);

		// ...and the private one is a not-found page, offering a login
		let r = page_get_id(
			Path(id_private),
			State(db.clone()),
			Extension(user("public")),
			test_ip(),
		)
		.await
		.unwrap()
		.into_response();
		assert_eq!(r.status(), StatusCode::NOT_FOUND);

		// The listing stays empty either way
		assert_eq!(db::read(&db).get_chunks("public").len(), 0);
	}

	/// Every page is a sandbox with an opaque origin (CHUNK-5, D3): the raw
	/// HTML a note carries still renders — `<script>` and all — but as
	/// nobody, with no cookie and no same-origin door. Exactly the ratified
	/// header: `allow-same-origin` would hand the origin back. Every answer
	/// carries it, the not-found page too — a page is a page.
	#[tokio::test]
	async fn every_page_is_a_sandbox_and_the_html_still_renders() {
		let (db, id_shared, id_private) = test_setup();
		let raw = note("Raw")
			.body("<script>alert(1)</script>\n")
			.share("public r");
		let id_raw = raw.id();
		db::write(&db).set_chunk(raw.chunk("john"), "john").unwrap();

		for (id, who, status) in [
			(id_shared, "public", StatusCode::OK),
			(id_private, "john", StatusCode::OK),
			(id_raw, "public", StatusCode::OK),
			(id_private, "public", StatusCode::NOT_FOUND),
		] {
			let r = page_get_id(Path(id), State(db.clone()), Extension(user(who)), test_ip())
				.await
				.unwrap()
				.into_response();
			assert_eq!(r.status(), status, "{who} reading {id}");
			assert_eq!(
				r.headers()
					.get(CONTENT_SECURITY_POLICY)
					.and_then(|v| v.to_str().ok()),
				Some("sandbox allow-scripts"),
				"{who} reading {id}"
			);
			if id == id_raw {
				let body = axum::body::to_bytes(r.into_body(), usize::MAX)
					.await
					.unwrap();
				assert!(
					String::from_utf8(body.to_vec())
						.unwrap()
						.contains("<script>alert(1)</script>"),
					"raw html passes through untouched — the header is the whole defense"
				);
			}
		}
	}

	/// The page is served from the front door, where `/app/…` is the shell:
	/// its edit link has to name chunk's island, or it lands on the home one.
	/// And it has to land however the build quoted the template — the prod
	/// minifier drops the quotes the source has.
	#[test]
	fn the_edit_button_is_the_islands_route_however_the_build_quoted_it() {
		for template in [
			r#"<a class="edit-button PAGE_EDIT_CLASS" href="PAGE_EDIT_HREF">"#,
			r#"<a class="edit-button PAGE_EDIT_CLASS" href=PAGE_EDIT_HREF>"#,
		] {
			let page = fill_page(template, "t", "", Some("babab_babab"));
			assert!(page.contains("/app/chunk/edit/babab_babab"), "{page}");
			assert!(page.contains("edit-button visible"), "{page}");

			let page = fill_page(template, "t", "", None);
			assert!(!page.contains("/app/"), "a guest gets no edit link: {page}");
			assert!(!page.contains("visible"), "{page}");
		}
	}

	#[tokio::test]
	async fn public_gets_a_shared_chunk_by_id_only() {
		let (db, id_shared, id_private) = test_setup();

		assert!(
			chunks_get_id(
				Path(id_shared),
				State(db.clone()),
				Extension(user("public")),
				test_ip(),
			)
			.await
			.is_ok()
		);

		assert!(
			chunks_get_id(
				Path(id_private),
				State(db.clone()),
				Extension(user("public")),
				test_ip(),
			)
			.await
			.is_err(),
			"a chunk nobody shared is not found for a logged-out reader"
		);
	}

	/// Search walks `get_chunks`, which is empty for `public` — so a shared
	/// chunk is reachable by link and undiscoverable by term.
	#[tokio::test]
	async fn search_finds_nothing_for_public() {
		let (db, _shared, _private) = test_setup();

		let r = search_post(State(db.clone()), Extension(user("public")), "Hello".into())
			.await
			.unwrap()
			.into_response();
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		assert_eq!(
			String::from_utf8(body.to_vec()).unwrap(),
			"[]",
			"public search returns nothing, shared or not"
		);

		// The same term does find it for someone who can see it
		let r = search_post(State(db), Extension(user("john")), "Hello".into())
			.await
			.unwrap()
			.into_response();
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		assert_ne!(String::from_utf8(body.to_vec()).unwrap(), "[]");
	}

	async fn exported(db: &LockedAtomic<DB>, who: &str) -> String {
		let r = export(State(db.clone()), Extension(user(who)), test_ip())
			.await
			.expect("'download my data' is a personal right")
			.into_response();
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		String::from_utf8(body.to_vec()).unwrap()
	}

	/// Promise 9's self-service half, at the door: **the whole value, and only
	/// the caller's own.** Both halves matter and the second is the one that
	/// gets forgotten — an export that hands a member the family's notes is a
	/// data breach with a friendly name.
	#[tokio::test]
	async fn an_export_carries_the_words_and_only_the_callers_own() {
		let (db, _shared, _private) = test_setup();

		let mine = exported(&db, "john").await;
		assert!(
			mine.contains("Hello world") && mine.contains("not for you"),
			"the author's export has to carry the words in full — every\
			 app-facing view truncates or omits the value, and an export has\
			 nobody left to ask:\n{mine}"
		);

		let theirs = exported(&db, "nina").await;
		assert_eq!(
			theirs, "[]",
			"a member with nothing of their own exports nothing of anybody\
			 else's"
		);
	}

	/// The anonymous tier has no data to download, and must not learn the
	/// house's shape by asking. `get_chunks` already answers nothing for
	/// `public`; the refusal is stated at the door too, because this is the one
	/// endpoint whose whole subject is handing data out.
	#[tokio::test]
	async fn public_has_nothing_to_download() {
		let (db, _shared, _private) = test_setup();
		assert!(
			matches!(
				export(State(db), Extension(user("public")), test_ip()).await,
				Err(DbError::AuthError)
			),
			"a logged-out reader gets a link's worth of the house, never an export"
		);
	}

	async fn conflicts_of(db: &LockedAtomic<DB>, who: &str) -> serde_json::Value {
		let r = conflicts_get(State(db.clone()), Extension(user(who)))
			.await
			.unwrap()
			.into_response();
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		serde_json::from_slice(&body).unwrap()
	}

	/// The strip's number is **the caller's own, and live** — the two promises
	/// the old vreji-record count broke. A copy counts for everyone who can see
	/// it (they have to help resolve it), for nobody else, and it stops
	/// counting the moment it is resolved.
	#[tokio::test]
	async fn the_conflict_count_is_the_callers_own_and_live() {
		crate::test_env::own_home();

		let original = note("Notes").body("the words\n");
		let original_id = original.id();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		db::write(&db)
			.set_chunk(original.chunk("john"), "john")
			.unwrap();

		// No copies — the strip renders nothing
		assert_eq!(conflicts_of(&db, "john").await["copies"], 0);

		// A stale write forked a copy: the marker prop, and the share line the
		// copy carries verbatim from the writer's text
		let copy = note("Notes (conflict)")
			.body("their words\n")
			.share("nina r")
			.conflict_of(original_id);
		let copy_id = copy.id();
		db::write(&db)
			.set_chunk(copy.chunk("john"), "john")
			.unwrap();

		let mine = conflicts_of(&db, "john").await;
		assert_eq!(mine["copies"], 1);
		assert!(mine["last_at"].is_u64(), "the strip says when: {mine}");
		assert_eq!(
			conflicts_of(&db, "nina").await["copies"],
			1,
			"the collaborator who has to help resolve it sees it too"
		);
		assert_eq!(
			conflicts_of(&db, "poca").await["copies"],
			0,
			"someone with no access to the copy is owed no number about it"
		);
		assert_eq!(
			conflicts_of(&db, "public").await["copies"],
			0,
			"the anonymous tier learns nothing (the router refuses it besides)"
		);

		// Resolving is deleting the copy — the answer is live, not a log
		db::write(&db)
			.del_chunk(HashSet::from([copy_id]), "john")
			.unwrap();
		assert_eq!(
			conflicts_of(&db, "john").await["copies"],
			0,
			"a resolved conflict stops counting — the number vreji's log could never answer"
		);
	}

	/// A put, the way the door takes one: the JSON body a client sends.
	async fn put(
		db: &LockedAtomic<DB>,
		who: &str,
		body: serde_json::Value,
	) -> Result<(), DbError> {
		let (tx_resource, _rx) = tokio::sync::broadcast::channel::<ResourceMessage>(4);
		chunks_put(
			State(db.clone()),
			Extension(user(who)),
			State(tx_resource),
			test_ip(),
			Json(serde_json::from_value(body).unwrap()),
		)
		.await
		.map(|_| ())
	}

	/// **The HTTP door names the writer too.** A note saved through
	/// `chunks_put` is one person's act, so every ping it pushes carries that
	/// person as `author` ([`crate::socket::authored`]) — the name
	/// `common::push::news` drops before it wakes anybody. Without it the
	/// writer's own phone is armed by their own hand, the bug the socket door
	/// and this one shared.
	#[tokio::test]
	async fn the_http_door_names_the_writer() {
		let (db, id_shared, _private) = test_setup();
		let (tx_resource, mut rx) = tokio::sync::broadcast::channel::<ResourceMessage>(8);
		let value = note("Public")
			.under(id_shared)
			.body("Hello again\n")
			.share("public r");
		chunks_put(
			State(db.clone()),
			Extension(user("john")),
			State(tx_resource),
			test_ip(),
			Json(ChunkIn {
				id: Some(id_shared),
				value: value.value(),
			}),
		)
		.await
		.unwrap();

		let mut view = None;
		while let Ok(ping) = rx.try_recv() {
			assert_eq!(
				ping.author.as_deref(),
				Some("john"),
				"every ping a put pushes names the writer"
			);
			if ping.message.resource == format!("chunks/{id_shared}") {
				view = Some(ping);
			}
		}
		let view = view.expect("an edit pushes the note's new view");
		match common::push::news(&view) {
			Some(common::push::Audience::Users(users)) => {
				assert!(
					!users.contains("john"),
					"the writer's own hand never wakes them"
				);
				assert!(
					users.contains("public"),
					"every other reader still hears it"
				);
			},
			other => panic!("a person's write is news for the rest: {other:?}"),
		}
	}

	/// **The HTTP door is strict too** (`docs/notes.md`, "Identity"). A write
	/// has to name the note it is writing; a claim that disagrees with the id
	/// the request names is refused in a sentence, not stored as an alias.
	#[tokio::test]
	async fn the_upsert_refuses_a_value_that_doesnt_name_its_note() {
		let (db, id_shared, _private) = test_setup();
		let before = db::read(&db)
			.get_chunk_(id_shared)
			.unwrap()
			.chunk()
			.value
			.clone();

		// No claim at all
		let err = put(
			&db,
			"john",
			serde_json::json!({
				"id": id_shared.to_quint(),
				"value": "# Public\nno claim\n",
			}),
		)
		.await
		.unwrap_err();
		let why = err.body();
		assert!(why.contains("doesn't say which note it is"), "{why}");
		assert!(why.contains(&id_shared.to_quint()), "{why}");

		// A claim for another note
		let other = ChunkId::default();
		let err = put(
			&db,
			"john",
			serde_json::json!({
				"id": id_shared.to_quint(),
				"value": note("Public").under(other).body("mine now\n").value(),
			}),
		)
		.await
		.unwrap_err();
		let why = err.body();
		assert!(why.contains(&other.to_quint()), "{why}");

		assert_eq!(
			db::read(&db).get_chunk_(id_shared).unwrap().chunk().value,
			before,
			"neither refusal moved a byte"
		);
	}

	/// **A create is a birth, and the claim is believed there** — the same rule
	/// the mount's door runs (`dacru/src/world.rs::try_birth`): a note arriving
	/// with `id: X` is born as `X`, which is what makes a copy back in *the
	/// same note* and what keeps the browser's create path (no id in the
	/// request) working at all.
	#[tokio::test]
	async fn a_create_is_born_under_the_id_it_claims() {
		let (db, _shared, _private) = test_setup();
		let fixture = note("New Chunk").body("from the browser\n");
		let id = fixture.id();

		put(&db, "john", serde_json::json!({ "value": fixture.value() }))
			.await
			.unwrap();
		assert_eq!(
			db::read(&db).get_chunk(id, "john").unwrap().chunk().value,
			fixture.value()
		);

		// …and the same bytes arriving twice does not make a second note
		put(&db, "john", serde_json::json!({ "value": fixture.value() }))
			.await
			.unwrap();
		assert_eq!(db::read(&db).get_chunks("john").len(), 3);
	}

	/// **Search covers the fields a reader sees** — the title and the body —
	/// and not the block: a note is not found by the name of a prop it merely
	/// carries, and the claim in its own text is nobody's search hit.
	#[tokio::test]
	async fn search_covers_the_title_and_the_body() {
		let (db, _shared, _private) = test_setup();
		let album = note("Trip")
			.body("tent and stove\n")
			.prop("album", "privatedi");
		db::write(&db)
			.set_chunk(album.chunk("john"), "john")
			.unwrap();

		/// The term, searched as `john`
		async fn found(db: &LockedAtomic<DB>, term: &str) -> String {
			let r = search_post(State(db.clone()), Extension(user("john")), term.into())
				.await
				.unwrap()
				.into_response();
			let body = axum::body::to_bytes(r.into_body(), usize::MAX)
				.await
				.unwrap();
			String::from_utf8(body.to_vec()).unwrap()
		}
		assert_ne!(found(&db, "Trip").await, "[]", "the title is a field");
		assert_ne!(found(&db, "stove").await, "[]", "the body is a field");
		assert_eq!(
			found(&db, "privatedi").await,
			"[]",
			"a prop in the block is not something a reader can find a note by"
		);
	}
}
