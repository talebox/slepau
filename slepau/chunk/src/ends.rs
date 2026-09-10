use std::{borrow::Cow, collections::HashSet};

use auth::UserClaims;
use axum::{
	Json,
	extract::{Extension, Path},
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
		dbchunk::DBChunk,
		view::{CONFLICT_OF, ChunkExport, ChunkView, ViewType},
	},
	format::value_to_html,
	serve::SERVICE,
};

// pub async fn chunks_get(
// 	Extension(db): Extension<LockedAtomic<DB>>,
// 	Extension(user_claims): Extension<UserClaims>,
// ) -> Result<impl IntoResponse, DbError> {
// 	info!("User is {}.", &user_claims.user);

// 	let mut chunks: Vec<Chunk> = db
// 		.write()
// 		.unwrap()
// 		.get_chunks(&user_claims.user)
// 		.into_iter()
// 		.map(|v| v.read().unwrap().chunk().clone())
// 		.collect();
// 	chunks.sort_by_key(|v| -(v.modified as i64));

// 	trace!("GET /chunks len {}", chunks.len());

// 	Ok(Json(chunks))
// }
pub async fn chunks_get_id(
	Path(id): Path<ChunkId>,
	Extension(db): Extension<LockedAtomic<DB>>,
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
/// What it costs (docs/talebox_family.md §F): an embed of *private* media
/// loses its credentials — public media is unaffected; the page's own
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
	Extension(db): Extension<LockedAtomic<DB>>,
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
	let db = db::read(&db).snapshot();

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
				let contains = if let Ok(regex) = regex.as_ref() {
					regex.is_match(&chunk.chunk().value)
				} else {
					chunk.chunk().value.contains(&term)
				};
				if contains {
					Some(ChunkView::from((
						&*db,
						&chunk,
						user_claims.user.as_str(),
						ViewType::Well,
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
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Path(term): Path<String>,
) -> Result<impl IntoResponse, DbError> {
	search_(db, user_claims, term).await
}

pub async fn search_post(
	Extension(db): Extension<LockedAtomic<DB>>,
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
	Extension(db): Extension<LockedAtomic<DB>>,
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
	Extension(db): Extension<LockedAtomic<DB>>,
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
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_r): Extension<ResourceSender>,
	ip: ClientIp,
	Json(body): Json<ChunkIn>,
) -> Result<impl IntoResponse, DbError> {
	let db_chunk = DBChunk::from((body.id, body.value.as_str(), user_claims.user.as_str()));
	let users = db_chunk.access_users();
	let id = db_chunk.chunk().id;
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
		.send(ResourceMessage::from(("chunks", users_to_notify)))
		.ok();
	log_actor_id("chunk_put", ip.0, &user_claims.user, id.inner().into());
	// Notifies users which already have access, of the note's new content
	//
	// Only do so if modifying a chunk, because a new one won't have an id.
	// Because the user that created it will ask for them anyway almost immediately
	// since we will have told them that they have to update their view up there ^
	if let Some(id) = body.id {
		let snap = db::read(&db).snapshot();
		let chunk = ChunkView::from((
			&*snap,
			&snap.get_chunk(id, &user_claims.user).unwrap(),
			user_claims.user.as_str(),
		));

		tx_r
			.send(ResourceMessage::from((
				format!("chunks/{}", id).as_str(),
				users,
				&chunk,
			)))
			.ok();
	}

	Ok(())
}

pub async fn chunks_del(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_r): Extension<ResourceSender>,
	ip: ClientIp,
	Json(input): Json<HashSet<ChunkId>>,
) -> Result<impl IntoResponse, DbError> {
	let users_to_notify = db::write(&db).del_chunk(input.to_owned(), &user_claims.user)?;
	crate::serve::conf().notify_saved();

	input.into_iter().for_each(|id| {
		log_actor_id("chunk_del", ip.0, &user_claims.user, id.inner().into());
	});

	tx_r
		.send(ResourceMessage::from(("chunks", users_to_notify)))
		.ok();

	Ok(())
}

/// The steps back on one note, newest first — `GET /history/{id}`. The
/// same rows the socket's `chunks/<id>/history` answers; see `db::history`.
pub async fn history_get(
	Path(id): Path<ChunkId>,
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	Ok(Json(db::read(&db).history_views(id, &user_claims.user)?))
}

/// One step's value, as it was — `GET /history/{id}/{n}`.
pub async fn history_step_get(
	Path((id, n)): Path<(ChunkId, usize)>,
	Extension(db): Extension<LockedAtomic<DB>>,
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
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_r): Extension<ResourceSender>,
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
		.send(ResourceMessage::from((
			format!("chunks/{id}").as_str(),
			users,
			&view,
		)))
		.ok();
	tx_r
		.send(ResourceMessage::from(("chunks", landed.users_to_notify)))
		.ok();
	Ok(())
}

/// What the caller deleted lately and can still bring back — `GET /trash`.
pub async fn trash_get(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	Ok(Json(db::read(&db).trash(&user_claims.user)))
}

#[cfg(test)]
mod tests {
	use std::{
		net::{IpAddr, Ipv4Addr},
		sync::{Arc, RwLock},
	};

	use axum::response::IntoResponse;

	use super::*;
	use crate::db::dbchunk::DBChunk;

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
		crate::test_env::log_db();

		let shared: DBChunk = "# Public\nHello world\nshare: public r".into();
		let id_shared = shared.chunk().id;
		let private: DBChunk = "# Private\nnot for you".into();
		let id_private = private.chunk().id;

		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		{
			let mut db = db.write().unwrap();
			db.set_chunk(shared, "john").unwrap();
			db.set_chunk(private, "john").unwrap();
		}
		(db, id_shared, id_private)
	}

	/// Acceptance: "a public page reads logged-out while `get_chunks("public")`
	/// stays empty" — the HTTP half.
	#[tokio::test]
	async fn a_public_page_reads_logged_out() {
		let (db, id_shared, id_private) = test_setup();

		let r = page_get_id(
			Path(id_shared),
			Extension(db.clone()),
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
			Extension(db.clone()),
			Extension(user("public")),
			test_ip(),
		)
		.await
		.unwrap()
		.into_response();
		assert_eq!(r.status(), StatusCode::NOT_FOUND);

		// The listing stays empty either way
		assert_eq!(db.read().unwrap().get_chunks("public").len(), 0);
	}

	/// Every page is a sandbox with an opaque origin (CHUNK-5, D3): the raw
	/// HTML a note carries still renders — `<script>` and all — but as
	/// nobody, with no cookie and no same-origin door. Exactly the ratified
	/// header: `allow-same-origin` would hand the origin back. Every answer
	/// carries it, the not-found page too — a page is a page.
	#[tokio::test]
	async fn every_page_is_a_sandbox_and_the_html_still_renders() {
		let (db, id_shared, id_private) = test_setup();
		let raw: DBChunk = "# Raw\n<script>alert(1)</script>\nshare: public r".into();
		let id_raw = raw.chunk().id;
		db.write().unwrap().set_chunk(raw, "john").unwrap();

		for (id, who, status) in [
			(id_shared, "public", StatusCode::OK),
			(id_private, "john", StatusCode::OK),
			(id_raw, "public", StatusCode::OK),
			(id_private, "public", StatusCode::NOT_FOUND),
		] {
			let r = page_get_id(
				Path(id),
				Extension(db.clone()),
				Extension(user(who)),
				test_ip(),
			)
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
				Extension(db.clone()),
				Extension(user("public")),
				test_ip(),
			)
			.await
			.is_ok()
		);

		assert!(
			chunks_get_id(
				Path(id_private),
				Extension(db.clone()),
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

		let r = search_post(
			Extension(db.clone()),
			Extension(user("public")),
			"Hello".into(),
		)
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
		let r = search_post(Extension(db), Extension(user("john")), "Hello".into())
			.await
			.unwrap()
			.into_response();
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		assert_ne!(String::from_utf8(body.to_vec()).unwrap(), "[]");
	}

	async fn exported(db: &LockedAtomic<DB>, who: &str) -> String {
		let r = export(Extension(db.clone()), Extension(user(who)), test_ip())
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
				export(Extension(db), Extension(user("public")), test_ip()).await,
				Err(DbError::AuthError)
			),
			"a logged-out reader gets a link's worth of the house, never an export"
		);
	}

	async fn conflicts_of(db: &LockedAtomic<DB>, who: &str) -> serde_json::Value {
		let r = conflicts_get(Extension(db.clone()), Extension(user(who)))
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
		crate::test_env::log_db();

		let original: DBChunk = "# Notes\nthe words".into();
		let original_id = original.chunk().id;
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		db.write().unwrap().set_chunk(original, "john").unwrap();

		// No copies — the strip renders nothing
		assert_eq!(conflicts_of(&db, "john").await["copies"], 0);

		// A stale write forked a copy: the marker prop, and the share line the
		// copy carries verbatim from the writer's text
		let value = format!(
			"# Notes (conflict)\nconflict_of: {original_id}\nshare: nina r\ntheir words"
		);
		let copy: DBChunk = value.as_str().into();
		let copy_id = copy.chunk().id;
		db.write().unwrap().set_chunk(copy, "john").unwrap();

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
		db.write()
			.unwrap()
			.del_chunk(HashSet::from([copy_id]), "john")
			.unwrap();
		assert_eq!(
			conflicts_of(&db, "john").await["copies"],
			0,
			"a resolved conflict stops counting — the number vreji's log could never answer"
		);
	}
}
