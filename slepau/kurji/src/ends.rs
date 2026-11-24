// Every fallible handler in this file answers `Result<_, Response>` — axum's
// own answer type, the shape `IntoResponse` routes are written in. Boxing it
// for a size lint would respell every route's signature for a memory hint.
#![allow(
	clippy::result_large_err,
	reason = "the Err half is axum's Response, the door's answer type — boxing it respells every route"
)]

use std::{
	ops::Bound::{Excluded, Included, Unbounded},
	path::PathBuf,
};

use auth::UserClaims;
use axum::{
	Extension, Json,
	body::Body,
	extract::{FromRef, FromRequestParts, OriginalUri, Path, Query, State},
	http::{HeaderMap, HeaderValue, Uri, header, request::Parts},
	response::{IntoResponse, Response},
};
use axum_extra::{TypedHeader, headers};
use common::{
	client_ip::ClientIp,
	socket::ResourceSender,
	utils::{DbError, LockRecover, LockedAtomic},
	vreji::{log_actor, log_actor_id, log_actor_id_bytes},
};
use futures::future::join_all;
use hyper::StatusCode;
use kurji::{MEDIA_XACCEL, cache_folder, media_folder};
use log::info;
use pool::{Pool, seal::Address};
use serde::{Deserialize, Serialize};
use tokio::{
	io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt},
	sync::mpsc,
};
use tokio_util::io::ReaderStream;

use crate::db::{
	ClaimSource, DB, DBStats, Media, MediaId, TierKind, blobs, extract,
	meta::{BlobHash, Exif, FileMeta},
	probe::{self, Probe, SourceKind},
	taken,
	task::Task,
	version::{ReadResolved, Version, VersionReference, VersionString},
	wait::{self, Unbuilt, Waited},
};

/// The header that hands a resolved file to nginx's `sendfile()`.
const X_ACCEL_REDIRECT: &str = "x-accel-redirect";

/// Rides along on a stand-in (a smaller rung served while the real one
/// builds): seconds until the build should be done, so a viewer can upgrade
/// in place instead of keeping the small rung until the next visit.
const X_UPGRADE_ETA: &str = "x-upgrade-eta";

/// How many pages the record's document has — `pdfinfo`'s count, off the
/// record's own probe.
///
/// It rides every response for a document because a reader that bounds how
/// much it takes has no other honest way to say which pages it left behind:
/// `tavla`'s attachments read the first pages of a pdf and tell the model
/// "pages 1-8 of 40". Absent for anything that isn't a measured document,
/// and for a document no probe could count — a box without `pdfinfo`
/// renders and reads fine, it just can't say how long the thing was.
const X_DOC_PAGES: &str = "x-doc-pages";

/// A record's drawn shape — the display-space width and height off its own
/// probe (`db::probe::Probe::dims`), for every response that serves it.
///
/// A viewer reserving the box a picture is about to fill has no other way to
/// learn it before the bytes: the transcript carries `{id, name, url}` and no
/// dimensions (`slepau/tavla/src/conversation/view.rs::AttachmentView`), and
/// a picture that lands where a 0 px box stood pushes the column under it
/// down. Both ride a resolved record; absent for anything no probe measured
/// (a legacy row the sweep has not reached, a codec nobody opened).
const X_MEDIA_WIDTH: &str = "x-media-width";
const X_MEDIA_HEIGHT: &str = "x-media-height";

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct MediaQuery {
	raw: Option<String>,
	#[serde(flatten)]
	version: Version,
}

/// The record's original, as the bytes half needs it: where it lives here,
/// and the two names that can answer for it elsewhere — the content's b3
/// and the sealed manifest's address.
struct Original {
	path: PathBuf,
	b3: Option<BlobHash>,
	address: Option<Address>,
}

/// One media GET, gathered: the record's id and the request's own bits, plus
/// the two handles the bytes half reaches for. The handler is the planner
/// ladder; this is its plumbing, and folding the pair in keeps the door under
/// the size bar (`docs/best_practices.md` §5) — the same shift as `Original`,
/// one step earlier.
pub struct MediaGet {
	id: MediaId,
	range: Option<TypedHeader<headers::Range>>,
	ip: ClientIp,
	request_headers: HeaderMap,
	query: MediaQuery,
	uri: Uri,
	user_claims: UserClaims,
	db: LockedAtomic<DB>,
	pool: Option<&'static Pool>,
	/// Where this door queues the build a versioned ask is waiting on — the
	/// same lane `attic::thumb` sends through, drained by
	/// [`db::task::conversion_service`].
	task_tx: mpsc::Sender<Task>,
}

impl<S> FromRequestParts<S> for MediaGet
where
	S: Send + Sync,
	LockedAtomic<DB>: FromRef<S>,
	Option<&'static Pool>: FromRef<S>,
	mpsc::Sender<Task>: FromRef<S>,
{
	type Rejection = Response;

	async fn from_request_parts(
		parts: &mut Parts,
		state: &S,
	) -> Result<Self, Self::Rejection> {
		// Each field's own extractor, in the old parameter list's order,
		// each rejection rendered the way that list rendered it.
		async fn part<T, S>(parts: &mut Parts, state: &S) -> Result<T, Response>
		where
			T: FromRequestParts<S>,
		{
			T::from_request_parts(parts, state)
				.await
				.map_err(IntoResponse::into_response)
		}
		let Path(id) = part::<Path<MediaId>, S>(parts, state).await?;
		let range = part::<Option<TypedHeader<headers::Range>>, S>(parts, state).await?;
		let ip = part::<ClientIp, S>(parts, state).await?;
		let request_headers = part::<HeaderMap, S>(parts, state).await?;
		let Query(query) = part::<Query<MediaQuery>, S>(parts, state).await?;
		let OriginalUri(uri) = part::<OriginalUri, S>(parts, state).await?;
		let Extension(user_claims) = part::<Extension<UserClaims>, S>(parts, state).await?;
		// The two handles come straight off the state instead of through
		// `State`'s extractor: asking for a `'static` reference through it
		// from a hand-rolled `FromRequestParts` trips this toolchain's
		// RPITIT capture check (E0478), and `FromRef` is what `State`
		// itself calls — the same value, one layer down.
		let db = LockedAtomic::<DB>::from_ref(state);
		let pool = Option::<&'static Pool>::from_ref(state);
		let task_tx = mpsc::Sender::<Task>::from_ref(state);
		Ok(Self {
			id,
			range,
			ip,
			request_headers,
			query,
			uri,
			user_claims,
			db,
			pool,
			task_tx,
		})
	}
}

pub async fn media_get(get: MediaGet) -> Result<impl IntoResponse, Response> {
	let MediaGet {
		id,
		range,
		ip,
		request_headers,
		query,
		uri,
		user_claims,
		db,
		pool,
		task_tx,
	} = get;
	let path;
	let mut version = query.version;
	let wants_raw = query.raw.as_deref() == Some("true");
	// The public tier: a share link, a public-claim grant, or nothing — the
	// one access rule ([`may_read`]), the same one every derived door beside
	// this one answers by. An id is not a credential, so a logged-out request
	// only reaches media its owner published (`Media::shared`) — or that a
	// publicly shared referrer (a shared note) claims: `DB::public_readable`.
	// 404 and not 403: whether an id exists is itself the owner's business.
	let is_guest = user_claims.user == "public";
	if !may_read(&db.rlock(), id, &user_claims.user) {
		return Err(
			(
				StatusCode::NOT_FOUND,
				"No public share for this file. Ask its owner for a link, or log in.",
			)
				.into_response(),
		);
	}

	// The bytes half's record facts, read once: where the original lives
	// here, and the two names that can answer for it elsewhere — the
	// content's b3 and the sealed manifest's address — plus the document's
	// own page count, the record's own drawn shape, and its own name (what
	// a save lands as, and what a view calls it).
	let (original, pages, dims, name) = {
		let db = db.rlock();
		match db.get(id) {
			Some(media) => {
				let media = media.rlock();
				(
					Some(Original {
						path: media.original_path(),
						b3: media.meta.b3(),
						address: media.meta.pool(),
					}),
					media.meta.probe.as_ref().and_then(|p| p.pages),
					media.meta.probe.as_ref().and_then(|p| p.dims()),
					media.name.clone(),
				)
			},
			None => (None, None, None, String::new()),
		}
	};
	// The record in force and the peers the wire last saw quiet — the same
	// three the front door's placement reads, off the same process plane.
	let plane = common::node::Plane::current();
	let doc = plane.and_then(|p| p.doc());
	let me = plane.and_then(|p| p.fed()).and_then(|fed| fed.me());
	let down = plane.and_then(|p| p.live_peers());
	let ask = original.as_ref().map(|original| blobs::Ask {
		local: &original.path,
		b3: original.b3.as_ref(),
		address: original.address,
		pool,
		doc: doc.as_deref(),
		me: me.as_deref(),
		down: down.as_deref(),
		id,
		query: uri.query(),
	});

	// **The bytes half, before the ladder.** If this box's store hasn't got
	// the original and the pool can produce it, bring it home first — so
	// the planner below reads a real source rather than queueing a build
	// that must fail for want of one.
	restore_from_pool(ask.as_ref(), pool).await;

	// `type=auto`: the format is the client's to choose, from what we can
	// actually encode. Resolved *here*, before anything is keyed on it, so the
	// planner and the cache only ever see a real mime type.
	let negotiated = version._type.as_deref() == Some(extract::TYPE_AUTO);
	if negotiated {
		let accept = request_headers
			.get(header::ACCEPT)
			.and_then(|v| v.to_str().ok())
			.unwrap_or_default();
		version._type = Some(extract::negotiate_raster(accept).to_string());
	}

	let version_empty = version.is_empty();
	// Is what we're about to serve the final answer for this URL, or a
	// stand-in while a conversion runs? Decides the cache headers.
	let mut is_final = true;
	// Set when the stand-in came off the ladder with a build queued behind
	// it — becomes the `x-upgrade-eta` header.
	let mut upgrade_eta: Option<f32> = None;
	// What the row says this file is. Better than a sniff of its first 64
	// bytes and free — the resolve just read the row — and it is what lets
	// the X-Accel offload below answer without opening anything (P15).
	// `None` for a path no row answered for: a `raw` original, or an
	// artifact off the ladder standing in for another key.
	let mut row_meta: Option<FileMeta> = None;

	if wants_raw {
		// Return original path
		path = db.rlock().original_path(id);
	} else if is_guest {
		// Originals + already built artifacts, and no planner work — the
		// whole rule, and the reason it's one call: see
		// `DB::public_version_path`. Deliberately reached before the
		// transform gate below, which only ever mattered because the public
		// path used to be able to queue at all.
		let resolved = db.rlock().public_version_path(id, &(&version).into());
		let resolved = match resolved {
			Ok(resolved) => resolved,
			// **A definite key that isn't built is refused, not stood in
			// for.** The tier never builds, so the honest answer is a `404`
			// that says so — never the original's bytes under a URL that named
			// a version, which is the body (and `Content-Length`) changing
			// under one URL, a media element's `NET_PARTIAL_TRANSFER`. The
			// bare URL keeps the stand-in (`public_version_path`'s own half):
			// its one stable body is what a share link's audio relies on. A
			// `202` is deliberately *not* reached for — it is a dead end for a
			// media element, and this tier cannot queue the build it would be
			// promising.
			Err(DbError::NotFound) if !version_empty => {
				return Err(
					(StatusCode::NOT_FOUND, "That version hasn't been built yet.").into_response(),
				);
			},
			Err(e) => return Err(version_error(e)),
		};
		path = resolved.0;
		is_final = resolved.1;
		// The share-link tier is exactly the traffic the X-Accel offload
		// exists for, so it gets the row's own type too — no open, no
		// fstat, no 64-byte sniff (the plan's P15)
		row_meta = resolved.2;
	} else if version_empty {
		// The bare URL is the stage's default and the busiest thing kurji
		// serves: resolved under the *read* guard — planner, stat and the
		// row's own count bump included. The write guard is taken only when
		// nobody has built this yet, and only to queue it (the hardening
		// plan's P3). Note: bound first, so no guard is held across the
		// escalation.
		let resolved = db.rlock().resolve_default_read(id);
		match resolved {
			ReadResolved::Serve(_path, meta) => {
				path = _path;
				row_meta = Some(meta);
			},
			// The ladder's promise holds for the default too: for a source
			// whose original no element can render (an svg or a camera raw —
			// the kinds whose default *is* a render), an already-built rung is
			// an answer and the original is not. Serve it, and put the real
			// build behind it — a stand-in is often a finished version of the
			// same family (the 1000 rung standing in for the 2000), so a door
			// that queued nothing here would serve the small one for ever.
			// `queue_build` merges by reference: asking twice costs nothing.
			// Priority `0`, the background lane this URL has always used:
			// nobody is held on this connection — it answers now, with the
			// stand-in, and the real rung lands for the next look.
			ReadResolved::StandIn(_path, eta, _ref) => {
				db.wlock().queue_build(0, _ref);
				path = _path;
				is_final = false;
				upgrade_eta = Some(eta as f32);
			},
			// Genuinely cold: queue the build and fall back to the original
			// meanwhile — this URL never holds the connection open, and a
			// fallback must not be cached for a year.
			ReadResolved::NeedsBuild(_ref) => {
				db.wlock().queue_build(0, _ref);
				path = db.rlock().original_path(id);
				is_final = false;
			},
			// Media we don't have — the open below is the 404 it always was —
			// or a default whose plan is broken, which the next boot retries;
			// either way the original standing in for it isn't the last word.
			// The bare display URL doesn't refuse: it shows what it has.
			ReadResolved::Failed(_) => {
				path = db.rlock().original_path(id);
				is_final = false;
			},
		}
	} else {
		// Wait for task, someone wants something specific
		let _ref: VersionReference = (id, (&version).into()).into();
		// Note: bound first so the read guard drops before any await
		let resolved = db.rlock().resolve_version_read(&_ref);
		// Quality constraints are quantized, so the reachable artifact space
		// per media is finite and the public may trigger those builds.
		// Transforms can't be quantized (`crop=…+10+20` and `+11+20` are
		// legitimately different content), so *creating* one needs an account.
		// Serving an already-built one stays public — share links keep working,
		// because the owner built the artifact by previewing it. Versions our
		// own policy pre-warms (the `ss=1` poster) are exempt: that's our
		// request, not the caller's.
		if matches!(
			resolved,
			ReadResolved::StandIn(..) | ReadResolved::NeedsBuild(..)
		) {
			let ours = db.rlock().wants(id, &_ref.version);
			if user_claims.user == "public" && version.has_transform() && !ours {
				return Err(
					(
						StatusCode::FORBIDDEN,
						"Building a cropped/trimmed version requires an account.",
					)
						.into_response(),
				);
			}
		}
		match resolved {
			ReadResolved::Serve(_path, meta) => {
				path = _path;
				row_meta = Some(meta);
			},
			// The why *is* the answer here: "No converter for
			// 'application/pdf' on this server." and "page 9 of a 1-page
			// document" are deterministic 400s about the URL, and a bare 404
			// would lose the only half a person can act on. The read-only
			// resolve carries the sentence out, so nothing re-resolves for it.
			ReadResolved::Failed(e) => return Err(version_error(e)),
			// **A definite key is only ever its own artifact.** Nothing stands
			// in for one — the planner's read produces no `StandIn` here
			// ([`DB::resolve_version_read`]), because a `<source>`/`<img>` on a
			// spelled-out URL has no `x-upgrade-eta` latch and a body that
			// changed under it is a media element's `NET_PARTIAL_TRANSFER`. The
			// pattern keeps the shape honest: a stand-in that ever did arrive
			// would hold, not be served.
			ReadResolved::NeedsBuild(_ref) | ReadResolved::StandIn(_, _, _ref) => {
				// The one wait, shared with the thumb door ([`wait`]), and the
				// *ask's* own (the thumb door's rule, applied here): a grid rung
				// — the gallery's `500_2` and below, what every poster and tile
				// ask names — is one of hundreds on the same six connections
				// and queues with an honest "come back"; the stage's own look
				// (the bare default, a video stage's `1000_2`, an image's
				// `2000_2`) is one picture a person opened and holds for its
				// build, as it always did. A build the planner predicts in
				// minutes queues either way.
				let wait = wait::media_wait(&version);
				match wait::build_or_come_back(&db, &task_tx, _ref.clone(), wait).await {
					Ok(Waited::ComeBack(eta)) => return Err(building_response(eta)),
					Ok(Waited::Built) => {},
					Err(Unbuilt::NoService) => {
						return Err(
							(
								StatusCode::SERVICE_UNAVAILABLE,
								"The conversion went away before it answered — try again.",
							)
								.into_response(),
						);
					},
					Err(Unbuilt::Deleted) => {
						return Err(
							(
								StatusCode::GONE,
								"That file was deleted while I was converting it.",
							)
								.into_response(),
						);
					},
					Err(Unbuilt::Failed(e)) => return Err(e.into_response()),
				}
				let built = db.rlock().resolve_version_read(&_ref);
				match built {
					ReadResolved::Serve(_path, meta) => {
						path = _path;
						row_meta = Some(meta);
					},
					_ => {
						return Err(
							(StatusCode::NOT_FOUND, "Version missing after conversion").into_response(),
						);
					},
				}
			},
		}
	}

	let log_get = |bytes: u64| {
		log_actor_id_bytes("media_get", ip.0, &user_claims.user, id.inner(), bytes)
	};

	let mut headers = HeaderMap::new();
	// The document's own length, on every response for one: a reader bounding
	// how much it takes says which pages it read from this, and no page of a
	// pdf can say it (a page-3 image belongs to the same 40-page document).
	if let Some(pages) = pages {
		headers.insert(X_DOC_PAGES, HeaderValue::from(pages));
	}
	// The record's own shape, on every response that serves it: a viewer
	// reserves the box before the bytes with it (tavla's chat asks once per
	// id and caches the answer).
	if let Some((width, height)) = dims {
		headers.insert(X_MEDIA_WIDTH, HeaderValue::from(width));
		headers.insert(X_MEDIA_HEIGHT, HeaderValue::from(height));
	}
	// **A save goes out under the record's own name.** Without this the
	// browser names a saved record after the URL's path — its id, a spelling
	// nobody keeps — because the bytes arrive from `/kurji/kurji/{id}` and
	// carry nothing else. The derived doors already name a download this way
	// ([`artifact_name`]); an original is the record itself, so its own name
	// (or the id when it has none) is the whole answer.
	let named = if name.is_empty() {
		id.to_string()
	} else {
		name
	};
	headers.insert(
		header::CONTENT_DISPOSITION,
		crate::attic::content_disposition(&named),
	);
	// Version URLs are content-hashed, so a resolved artifact can be pinned
	// forever (`immutable` also skips revalidation on back/forward). A
	// fallback-while-building must not be cached at all — `no-store`,
	// since these bytes never mean this URL for long. Note the browser
	// *still* reuses a same-document image by URL regardless of any
	// cache header; the viewer works around that pin with its own
	// upgrade list (Media.svelte).
	headers.insert(
		header::CACHE_CONTROL,
		HeaderValue::from_static(if is_final {
			"public, max-age=31536000, immutable"
		} else {
			"no-store"
		}),
	);
	// A stand-in says when to look again, so a viewer can upgrade in place
	// instead of keeping the small rung until the next visit
	if let Some(eta) = upgrade_eta {
		let secs = (eta.ceil().max(1.) as u64).min(300);
		headers.insert(X_UPGRADE_ETA, HeaderValue::from(secs));
	}
	// `type=auto` is the one query whose *answer* depends on a request header,
	// so it's the one URL that isn't content-addressed by itself. Without this,
	// a shared cache would hand a webp to a client that can't read one.
	if negotiated {
		headers.insert(header::VARY, HeaderValue::from_static("accept"));
	}

	// Hand the bytes to nginx when it's configured to take them: native
	// `sendfile()` + range handling, and no Rust task babysitting a slow
	// download.
	//
	// Not for a negotiated response: nginx keeps `Content-Type` and
	// `Cache-Control` across an internal redirect but *drops* `Vary` (verified
	// against nginx 1.30), and a `Vary`-less negotiated response is a cache
	// poisoning waiting to happen. `auto` is thumbnails; sendfile buys nothing
	// there anyway. Nor for a ladder stand-in: the redirect would drop
	// `x-upgrade-eta` too, and a stand-in is transient by definition.
	let accel = accel_uri(&path)
		.filter(|_| !negotiated && upgrade_eta.is_none())
		// A URI we can't put in a header means we stream it, not that we fail
		.and_then(|uri| HeaderValue::from_str(&uri).ok());

	// **The bytes half's last fork.** The file the ladder resolved isn't
	// here, and it is the original the record names — the one missing path
	// another box can answer for. A missing *artifact* keeps today's 404:
	// a 307 names a record, and a cache file is not one.
	if let Some(ask) = ask.as_ref()
		&& let Some(redirect) = holder_redirect(ask, &path)
	{
		return Ok(redirect);
	}

	// An offload the row can type needs nothing from the file at all — not
	// the open, not the fstat, not the 64 bytes this used to read back just
	// to sniff (the plan's P15). Cache filenames are bare hashes, so nginx
	// can't type them itself and the header has to be ours; the row already
	// knows, because the encoder that wrote the artifact said so. Rows from
	// before types were kept fall through to the sniff below.
	if let Some(uri) = accel.as_ref()
		&& let Some(meta) = row_meta.as_ref().filter(|m| !m._type.is_empty())
	{
		headers.insert(
			header::CONTENT_TYPE,
			HeaderValue::from_str(&meta._type)
				.unwrap_or_else(|_| HeaderValue::from_static("text/plain")),
		);
		headers.insert(X_ACCEL_REDIRECT, uri.clone());
		// The whole file, as far as this process can know — the row's own
		// count, since nobody here opened it. nginx takes the range from
		// here, and a byte count nobody can see is worse than the
		// artifact's own size.
		log_get(meta.size);
		// Accept-Ranges/Content-Range are nginx's to set now; ours would
		// describe a body we aren't sending
		return Ok((StatusCode::OK, headers, Body::empty()).into_response());
	}

	let mut file = match tokio::fs::File::open(&path).await {
		Ok(file) => file,
		Err(err) => {
			return Err(
				(StatusCode::NOT_FOUND, format!("File not found: {}", err)).into_response(),
			);
		},
	};

	// **The original, held to its name on the way out.** When the bytes this
	// response will stream are the record's own original — a `raw` fetch, or
	// the fallback/stand-in while a build runs — the stream can be hashed
	// for free: [`blobs::Checking`] rides the bytes already moving to the
	// client (zero extra bytes read per request), and a copy that doesn't
	// answer to the record's blake3 is [`blobs::rot`]'s — logged, counted,
	// removed, and re-materialized from the pool by the next read. An
	// artifact is not checked (its name hashes the request, not its
	// content), and neither is a range: a slice's hash says nothing about
	// the file. With `MEDIA_XACCEL` set the bytes never pass through this
	// process at all — nginx takes them instead, and nothing here can look.
	let checked = ask
		.as_ref()
		.filter(|ask| ask.local == path.as_path())
		.and_then(|ask| ask.b3.copied())
		.map(|b3| (b3, path.clone()));

	// The size, hoisted: it is the header seeking depends on (below), and it
	// is also what the record says this read *moved* — which is the whole
	// point of the bytes column, and the reason the write waits for a
	// resolved artifact instead of happening at the top of the handler. A
	// request that never served a byte is not a download.
	let file_size = match file.metadata().await {
		Ok(m) => m.len(),
		Err(err) => {
			return Err(
				(
					StatusCode::INTERNAL_SERVER_ERROR,
					format!("Stat error: {err}"),
				)
					.into_response(),
			);
		},
	};

	let mut buf = [0u8; 64];
	if let Ok(_buf_size) = file.read(&mut buf).await {
		// Back to the start for the body. A seek that fails is an answer,
		// not a panic that takes the connection's task with it
		if let Err(err) = file.rewind().await {
			return Err(
				(
					StatusCode::INTERNAL_SERVER_ERROR,
					format!("Read error: {err}"),
				)
					.into_response(),
			);
		}
		// The row's word first, the sniff behind it: 64 bytes of guessing
		// can only lose to what the encoder (or the upload's probe) already
		// wrote down, and the two lanes of this door must not disagree
		// about what a file is depending on whether nginx serves it.
		let sniffed = infer::get(&buf).map(|_type| _type.mime_type());
		let _type = row_meta
			.as_ref()
			.map(|meta| meta._type.as_ref())
			.filter(|_type| !_type.is_empty())
			.or(sniffed)
			.unwrap_or("text/plain");
		headers.insert(
			header::CONTENT_TYPE,
			HeaderValue::from_str(_type)
				.unwrap_or_else(|_| HeaderValue::from_static("text/plain")),
		);

		if let Some(uri) = accel {
			headers.insert(X_ACCEL_REDIRECT, uri);
			// The whole file, as far as this process can know: nginx takes the
			// range from here, and a byte count nobody can see is worse than
			// the artifact's own size.
			log_get(file_size);
			// Accept-Ranges/Content-Range are nginx's to set now; ours would
			// describe a body we aren't sending
			return Ok((StatusCode::OK, headers, Body::empty()).into_response());
		}

		headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));

		// The size is also the header seeking depends on: a chunked answer with
		// no Content-Length leaves the player guessing where the file ends — and
		// after a fallback→artifact switch under this URL, Firefox guesses the
		// *old* size and asks for bytes the new file doesn't have.
		headers.insert(header::CONTENT_LENGTH, HeaderValue::from(file_size));

		// 64 KiB reads instead of the 8 KiB default: video range requests are
		// the hot path here, and syscall churn is the whole cost
		const BUF: usize = 64 * 1024;

		let full_response = |file, headers: &HeaderMap| {
			log_get(file_size);
			// // convert the `AsyncRead` into a `Stream`, and the `Stream`
			// // into an `axum::body::HttpBody` — the checked reader when
			// // this is the record's original, the plain file otherwise
			let body = match checked.as_ref() {
				Some((b3, blob)) => Body::from_stream(ReaderStream::with_capacity(
					blobs::Checking::new(file, *b3, blob.clone()),
					BUF,
				)),
				None => Body::from_stream(ReaderStream::with_capacity(file, BUF)),
			};

			Ok((StatusCode::OK, headers.clone(), body).into_response())
		};

		if let Some(TypedHeader(range)) = range {
			let last_byte = file_size.saturating_sub(1);
			let byte_bounds = range
				.satisfiable_ranges(file_size)
				.map(|(a, b)| {
					(
						match a {
							Unbounded => 0,
							Included(v) => v,
							Excluded(v) => v.saturating_add(1),
						},
						// A last-byte-pos past the end means "through the end" (RFC 7233)
						match b {
							Unbounded => last_byte,
							Included(v) => v.min(last_byte),
							Excluded(v) => v.saturating_sub(1).min(last_byte),
						},
					)
				})
				.collect::<Vec<_>>();
			// If bounds are empty or span the whole file, return whole file
			if byte_bounds.is_empty()
				|| (byte_bounds[0].0 == 0 && byte_bounds[0].1 == last_byte)
			{
				return full_response(file, &headers);
			}

			// Only single ranges are served; multi-range would require a multipart/byteranges body
			if byte_bounds.len() > 1 {
				return Err(
					(StatusCode::RANGE_NOT_SATISFIABLE, [(
						header::CONTENT_RANGE,
						format!("bytes */{file_size}"),
					)])
						.into_response(),
				);
			}

			let (start, end) = byte_bounds[0];
			// `satisfiable_ranges` (headers 0.4) only vets *suffix* ranges
			// (`bytes=-N`); a start past the file sails through. And that request
			// really arrives: this URL serves the original as a stand-in while the
			// default version builds, so a player that buffered against the big
			// original keeps asking the smaller finished artifact for offsets it
			// doesn't have. The RFC's answer is a 416 the player can recover from;
			// the underflow's answer was a panic — a dead connection, nginx's 502.
			if start > end {
				return Err(
					(StatusCode::RANGE_NOT_SATISFIABLE, [(
						header::CONTENT_RANGE,
						format!("bytes */{file_size}"),
					)])
						.into_response(),
				);
			}

			// Seek to the range and stream only those bytes, no full-file buffering
			let len = end - start + 1;
			if let Err(err) = file.seek(std::io::SeekFrom::Start(start)).await {
				return Err(
					(
						StatusCode::INTERNAL_SERVER_ERROR,
						format!("Seek error: {err}"),
					)
						.into_response(),
				);
			}
			let body = Body::from_stream(ReaderStream::with_capacity(file.take(len), BUF));
			headers.insert(
				header::CONTENT_RANGE,
				HeaderValue::from_str(&format!("bytes {start}-{end}/{file_size}"))
					.expect("Range header is always valid ASCII"),
			);
			// A 206's length is the slice's, not the file's
			headers.insert(header::CONTENT_LENGTH, HeaderValue::from(len));

			// A range moved the slice, not the file: a video scrubbed through in
			// twenty seeks moved twenty slices, and the sum of them is the truth.
			log_get(len);
			Ok((StatusCode::PARTIAL_CONTENT, headers, body).into_response())
		} else {
			full_response(file, &headers)
		}
	} else {
		Err((StatusCode::NO_CONTENT, "Error reading file?".to_string()).into_response())
	}
}

/// **The bytes half, before the ladder.** If this box's store hasn't got
/// the original and the pool can produce it, bring it home first — so the
/// planner below reads a real source rather than queueing a build that must
/// fail for want of one. `fare` stats once; that stat is the price of a
/// read that keeps its promise on a box the bytes were placed on, and it is
/// all a `Here` pays.
///
/// Nothing here answers: bytes the pool can't produce are the ladder's
/// business, and [`holder_redirect`] or the honest 404 says so.
async fn restore_from_pool(ask: Option<&blobs::Ask<'_>>, pool: Option<&'static Pool>) {
	let Some(ask) = ask else { return };
	let blobs::Fare::Restore(_, address) = blobs::fare(ask) else {
		return;
	};
	let (Some(pool), Some(b3)) = (pool, ask.b3.copied()) else {
		return;
	};
	let restored =
		tokio::task::spawn_blocking(move || blobs::materialize(pool, &b3, address)).await;
	match restored {
		Ok(Ok(path)) => log::info!(
			"Materialized {} from the pool into '{}'.",
			b3.hex(),
			path.to_string_lossy()
		),
		Ok(Err(e)) => log::warn!("Couldn't materialize {} from the pool: {e}", b3.hex()),
		Err(e) => log::warn!("Couldn't materialize {} from the pool: {e}", b3.hex()),
	}
}

/// **The bytes half's last fork.** The file the ladder resolved isn't here,
/// and it is the original the record names — the one missing path another
/// box can answer for. A missing *artifact* keeps today's 404: a 307 names a
/// record, and a cache file is not one.
///
/// Answers the redirect when a holder the record names can serve it — the
/// first serving holder, this box's own `/kurji/{id}` path and the request's
/// query intact ([`blobs::holder`]), so the answer at the holder is the
/// answer that was asked for.
fn holder_redirect(ask: &blobs::Ask<'_>, path: &std::path::Path) -> Option<Response> {
	if path != ask.local || path.exists() {
		return None;
	}
	let (node, to) = blobs::holder(ask)?;
	log::debug!(
		"{} isn't on this box; {node} holds it — 307.",
		ask
			.b3
			.map(|b3| b3.hex())
			.unwrap_or_else(|| ask.id.to_quint())
	);
	Some((StatusCode::TEMPORARY_REDIRECT, [(header::LOCATION, to)]).into_response())
}

/// The internal nginx URI for a resolved file, when `MEDIA_XACCEL` says to use
/// one.
///
/// Two roots, because originals and artifacts are two folders — and splitting
/// them across volumes (HDD originals, SSD cache) is the supported storage
/// tiering, so one `alias` could never cover both. Everything that decides *what*
/// to serve — planning, authorization, waiting on a build — still happens here;
/// only the byte-pushing moves.
fn accel_uri(path: &std::path::Path) -> Option<String> {
	accel_uri_with(MEDIA_XACCEL.as_ref()?, path)
}

/// [`accel_uri`] with the prefix passed in, so it's testable without the
/// env-decided static.
///
/// The URI carries the file's whole path *under its root* — originals live
/// in the blob store's fanout (`blobs/ab/cd/<hex>`) now, and nginx's
/// `alias` maps everything after the location prefix, subdirs included.
fn accel_uri_with(prefix: &str, path: &std::path::Path) -> Option<String> {
	let rel = if let Ok(rel) = path.strip_prefix(media_folder()) {
		format!("original/{}", rel.to_str()?)
	} else if let Ok(rel) = path.strip_prefix(cache_folder()) {
		format!("cache/{}", rel.to_str()?)
	} else {
		return None;
	};
	// Proquint ids, blake3 hex and the fanout's hex pairs, `/` only between
	// components — nothing needing percent-encoding. A path that somehow
	// isn't shaped like that falls back to streaming rather than a URI we
	// can't vouch for.
	if rel.split('/').any(|part| {
		part.is_empty()
			|| !part
				.chars()
				.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
	}) {
		return None;
	}
	Some(format!("{prefix}{rel}"))
}

/// The doors are for people, not for the logged-out world; `what` is the
/// door's own verb phrase — "browse your files" on the tree reads,
/// "organize your files" on its writes, "ingest" on the uploads — so the
/// sentence stays each door's, word for word.
pub(crate) fn logged_in(
	user_claims: &UserClaims,
	what: &str,
) -> Result<(), (StatusCode, String)> {
	if user_claims.user == "public" {
		return Err((
			StatusCode::FORBIDDEN,
			format!("You need to be logged in to {what}."),
		));
	}
	Ok(())
}

/// **A record's visibility is the one access rule**, stated here once and
/// used by the record door and every derived door beside it
/// (`media_get`, `peaks`, `transcript`, `serve_version`): a derived artifact
/// follows its source's visibility.
///
/// A guest (`"public"` is the one identity every logged-out visitor shares)
/// may read a record its owner published (`Media::shared`) — or one a publicly
/// shared referrer claims ([`DB::public_readable`]). A logged-in member may
/// read it, full stop: this is **one household**, and the record door has
/// never had a per-record owner check for a person. No record id is a
/// credential, so a guest asking about a private id learns nothing here; the
/// caller answers that as "not there" ([`crate::attic::nothing`]) rather than
/// "not yours", because whether an id exists is the owner's business.
fn may_read(db: &DB, id: MediaId, user: &str) -> bool {
	user != "public" || db.public_readable(id)
}

/// **Cross-origin by construction**, and so the derived doors say so.
///
/// `GET /page/{id}` is served with `Content-Security-Policy: sandbox`
/// (`chunk::ends::PAGE_CSP`), so a `fetch()` from it has an **opaque origin**:
/// the browser treats the ask as cross-origin and refuses the *response*
/// before any gate of ours runs. `*` is safe and is not a weakening — a
/// cross-origin request carries no cookie, so [`may_read`] still answers
/// "not there" for anything private, exactly the bargain the record door
/// already makes when it serves a shared record's bytes to a cookie-less
/// request.
fn cors(mut response: Response) -> Response {
	response.headers_mut().insert(
		header::ACCESS_CONTROL_ALLOW_ORIGIN,
		HeaderValue::from_static("*"),
	);
	response
}

/// [`crate::attic::nothing`] in the shape a sandboxed page can read: the same
/// 404 and the same sentence, plus the CORS header — a client's `fetch` must
/// *resolve* so it can act on a refusal, instead of throwing where the gate
/// cannot even be seen.
fn nothing_cors() -> Response { cors(crate::attic::nothing().into_response()) }

/// [`cors`] on both halves of a derived read: the bytes with the header, or
/// the refusal with it. The status and sentence are the door's own; only the
/// header is added.
fn cors_result(r: Result<Response, (StatusCode, String)>) -> Result<Response, Response> {
	r.map(cors).map_err(|e| cors(e.into_response()))
}

/// A build we predict will take a while: queued, with an honest "come back in N".
///
/// `202` and not `503`: the request is fine, the answer just isn't ready. The
/// body is for humans; `<img>`/`<video>` see an empty-bodied non-200 and fire
/// `error`, which is why the frontend re-probes the URL to find out *why*
/// (`Media.svelte`, and the grid cells' own probe in `attic.js`). Shared by
/// the two waiting doors through [`wait::build_or_come_back`].
pub(crate) fn building_response(eta: f32) -> Response {
	let secs = (eta.ceil().max(1.) as u64).min(300);
	(
		StatusCode::ACCEPTED,
		[
			(header::RETRY_AFTER, secs.to_string()),
			// Never cache a "not yet" — the URL is about to mean something else
			(header::CACHE_CONTROL, "no-store".to_string()),
		],
		format!("Building this version, about {secs}s. Retry then."),
	)
		.into_response()
}

/// An unsatisfiable version is a *request* error, not a server fault.
///
/// "No converter for 'application/pdf' on this server", "page 9 of a 1-page
/// document" and "can't turn a png into a video" are all deterministic answers
/// about the URL that was asked for — answering 500 would tell browsers,
/// proxies and monitoring that we're broken and the request is worth retrying.
fn version_error(e: DbError) -> Response {
	match e {
		DbError::Custom(msg) => (StatusCode::BAD_REQUEST, msg).into_response(),
		other => other.into_response(),
	}
}

/// A delete's answer: what happened — and, when the record survives its
/// owner, who still points at it, so "kept" arrives explained.
#[derive(Serialize)]
pub struct MediaDeleted {
	#[serde(flatten)]
	pub media: Media,
	/// The record is gone: no owner and no referrer remained. Its bytes
	/// went with it, unless a twin record from before dedup still holds
	/// them — then they are that record's now.
	pub removed: bool,
	/// The delete-safety answer: what still points here ("a note and an
	/// album still point here"), rendered by whoever asked.
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub referenced_by: Vec<ClaimSource>,
	/// The names under `tree/` that came off with the bytes
	/// ([`DB::del_named`]) — `tree/videos/2026/06/clip.mp4`, and any folder
	/// that left empty, `tree/videos/2026/06/` — so the asker can say
	/// where it was filed. `hosts/` names stay as provenance.
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub unfiled: Vec<String>,
}

/// Deletes a removed record's bytes: every cache artifact, and the
/// original — unless another record still holds those bytes (a twin from
/// before dedup checked under the lock, a legacy file that hashed to known
/// bytes, a record born since the delete), in which case the blob is
/// theirs now and stays — unless every record holding it can
/// re-materialize it from the pool, and then the fanout copy goes too
/// (S3's eviction, [`DB::evictable`]). Answers whether the original went.
async fn remove_media_files(
	db: &LockedAtomic<DB>,
	media: &Media,
	pool: Option<&'static Pool>,
) -> Result<bool, DbError> {
	let removes = media
		.versions
		.iter()
		.map(|version| {
			// `path_out`, not the conversions' folder by hand: a **derived
			// artifact** (a transcript, an f16 row, a listen excerpt) lives
			// in its own cache, and the delete must take it exactly as it
			// takes a thumbnail (`docs/lanli_plan.md` §3).
			tokio::fs::remove_file(
				VersionReference::from((media.id, version.0.clone())).path_out(),
			)
		})
		.collect::<Vec<_>>();

	// The original: under the guard, so the tenant check and the unlink
	// are one step (MEDIA-1b) — `DB::release_blob`. A record from before
	// the store has a flat file of its own, nobody's to share. A blob a
	// surviving twin still names goes too when the pool can answer for
	// every holder (S3's eviction); it re-materializes on the next read.
	let original = match media.meta.b3() {
		Some(b3) => db.rlock().release_blob(&b3, pool),
		None => std::fs::remove_file(media.original_path())
			.map(|_| true)
			.map_err(|_| DbError::from("File not found")),
	};

	join_all(removes).await;
	original
}

pub async fn media_delete(
	Path(id): Path<MediaId>,
	ip: ClientIp,
	Extension(user_claims): Extension<UserClaims>,
	State(db): State<LockedAtomic<DB>>,
	State(tx_resource): State<ResourceSender>,
	State(pool): State<Option<&'static Pool>>,
) -> Result<impl IntoResponse, DbError> {
	// `del_named`, not `del`: the names under `tree/` come off inside the
	// same guarded mutation now, on the same commit as the record (the
	// plan's D8 — the door used to unfile *after* the durable commit, so a
	// crash in between stranded them). It hands back the ones it took, so
	// the answer can still say where the file was filed.
	let (deleted, unfiled) = db.wlock().del_named(id, &user_claims.user)?;
	// The row is durable already; this wakes the debounced seal
	crate::serve::conf().notify_saved();

	log_actor_id("media_del", ip.0, &user_claims.user, id.inner());

	// Notify, same as an upload would
	tx_resource
		.send(("media", [user_claims.user.to_owned()].into()).into())
		.ok();
	// A name pointing at nothing is the worse answer, so the names went
	// with the bytes — the tree's listeners re-ask
	if !unfiled.is_empty() {
		tx_resource.send("tree".into()).ok();
	}

	match deleted {
		// Others still want this media — owners, or referrers (a note, an
		// album) — so only our ownership was removed and the bytes stay.
		None => {
			let (media, referenced_by) = {
				let db = db.rlock();
				let media = db.get(id).map(Media::from).ok_or(DbError::NotFound)?;
				(media, db.referenced_by(id))
			};
			Ok(Json(MediaDeleted {
				media,
				removed: false,
				referenced_by,
				unfiled: vec![],
			}))
		},
		// No owners left: the files go, and the names came off with the
		// record's own commit above
		Some(media) => {
			let media = Media::from(media);
			// The record is durable already; the unlink is a post-commit
			// step and must not turn a delete that happened into a 500. An
			// already-absent copy is the outcome anyway (S3's eviction —
			// `docs/family_services.md`: "a cache miss, not a loss"), and
			// anything else is the store's to report, in the log.
			if let Err(e) = remove_media_files(&db, &media, pool).await {
				log::error!(
					"Couldn't release the files of deleted record {}: {e}",
					media.id
				);
			}
			Ok(Json(MediaDeleted {
				media,
				removed: true,
				referenced_by: vec![],
				unfiled,
			}))
		},
	}
}

/// The backlinks read: what still points at `id`. Owner-only, like every
/// other question about an unshared record — and a miss and somebody
/// else's id are one answer, so nobody can ask an id's existence
/// (`attic::spots`'s own rule, and `media_get`'s 404).
pub async fn media_refs(
	Path(id): Path<MediaId>,
	Extension(user_claims): Extension<UserClaims>,
	State(db): State<LockedAtomic<DB>>,
) -> Result<impl IntoResponse, DbError> {
	// The logged-out world has no backlinks to ask about; the batched door
	// next door keeps the same gate (`media_refs_batch`).
	if user_claims.user == "public" {
		return Err(DbError::AuthError);
	}
	let db = db.rlock();
	// One refusal for both: whether an id exists at all is its owner's
	// business, so a miss must not be told from a record that isn't yours.
	if !db.is_owner(id, &user_claims.user) {
		return Err(DbError::NotFound);
	}
	Ok(Json(db.referenced_by(id)))
}

/// How many ids one batched refs ask may carry.
const REFS_BATCH_CAP: usize = 512;

/// A batched backlinks ask: which media ids to look up.
#[derive(Deserialize)]
pub struct RefsIn {
	ids: Vec<MediaId>,
}

/// [`media_refs`], batched (`POST /kurji/refs`): answers
/// `{id: [ClaimSource, …]}` for every asked id the caller owns that
/// anything still points at. Ids that aren't theirs — or aren't known —
/// drop silently, and empty answers drop too.
pub async fn media_refs_batch(
	Extension(user_claims): Extension<UserClaims>,
	State(db): State<LockedAtomic<DB>>,
	Json(body): Json<RefsIn>,
) -> Result<impl IntoResponse, Response> {
	if user_claims.user == "public" {
		return Err(DbError::AuthError.into_response());
	}
	if body.ids.len() > REFS_BATCH_CAP {
		return Err(
			(
				StatusCode::BAD_REQUEST,
				format!("At most {REFS_BATCH_CAP} ids per ask."),
			)
				.into_response(),
		);
	}
	let db = db.rlock();
	let mut out = serde_json::Map::new();
	for id in body.ids {
		if !db.is_owner(id, &user_claims.user) {
			continue;
		}
		let refs = db.referenced_by(id);
		if refs.is_empty() {
			continue;
		}
		out.insert(id.to_quint(), serde_json::json!(refs));
	}
	Ok(Json(serde_json::Value::Object(out)))
}

/// The caretaker's numbers (`GET /kurji/breakdown`): household bytes by
/// place, person and machine. Admins only — this door sees every user.
pub async fn breakdown(
	ip: ClientIp,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<impl IntoResponse, DbError> {
	if !user_claims.is_admin() {
		return Err(DbError::AuthError);
	}
	log_actor("media_breakdown", ip.0, &user_claims.user);
	Ok(Json(db.rlock().breakdown()))
}

/// One referrer's statement, from [`crate::db::DB::reconcile_claims`]'s
/// point of view: which media each of the caller's records references.
#[derive(Deserialize)]
pub struct ClaimsIn {
	/// This is everything I reference — drop what I no longer say.
	#[serde(default)]
	full: bool,
	refs: std::collections::HashMap<String, std::collections::BTreeSet<MediaId>>,
	/// The subset of my source ids whose records are publicly readable —
	/// the share closure's media half (`DB::reconcile_public`). Same
	/// semantics as `refs` + `full`: with `full: true` the set is
	/// authoritative, and absent means none are.
	#[serde(default)]
	public: Option<std::collections::BTreeSet<String>>,
}

/// The reference registry's write door: `service` states its referrers.
///
/// Proof is a service token ([`auth::service`]) — minted with the box's
/// own key, so only something on this box can speak here. A login token
/// carries the wrong audience and is refused, whoever holds it.
pub async fn claims_post(
	Path(service): Path<String>,
	ip: ClientIp,
	headers: HeaderMap,
	State(db): State<LockedAtomic<DB>>,
	State(pool): State<Option<&'static Pool>>,
	Json(body): Json<ClaimsIn>,
) -> Result<impl IntoResponse, DbError> {
	if auth::service::from_headers(&headers).as_deref() != Some(service.as_str()) {
		return Err(DbError::AuthError);
	}

	let named: std::collections::BTreeSet<String> = body.refs.keys().cloned().collect();
	let removed = db.wlock().reconcile_claims(&service, body.refs, body.full);
	// The grants ride the same statement: authoritative under `full`
	// (absent = none are public), incremental otherwise — and an
	// incremental call that says nothing about `public` changes nothing.
	if body.full || body.public.is_some() {
		db.wlock().reconcile_public(
			&service,
			&named,
			body.public.unwrap_or_default(),
			body.full,
		);
		log_actor("media_public_set", ip.0, &service);
	}
	// A reconcile is many statements on the batch lane — one fsync here,
	// and a nudge so the debounced seal follows in seconds. The claims are
	// the door's whole answer, so a barrier that can't land is answered,
	// not swallowed (R7).
	db.rlock().try_persist_barrier()?;
	crate::serve::conf().notify_saved();

	// Records whose last reason to exist was a claim that just went: the
	// registry is a GC root, and this is the sweep.
	for media in &removed {
		let media = Media::from(media.clone());
		log_actor_id("media_claim_gc", ip.0, &service, media.id.inner());
		remove_media_files(&db, &media, pool).await.ok();
	}

	Ok(Json(serde_json::json!({ "removed": removed.len() })))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct MediaPatch {
	name: Option<String>,
	/// Publish/unpublish as a share link ([`Media::shared`]) — a custody
	/// fact of its own now, settable on any record.
	///
	/// Owner-only, like every other patch here: publishing somebody
	/// else's file is not a thing.
	shared: Option<bool>,
	/// The retired wire word (`docs/kurji.md`: "curated now means: in
	/// somebody's view"): `curated` puts it on the counter, `kept` takes
	/// it back off. Kept working for an app already out there — send
	/// [`Self::counted`] instead; when a body carries both, `counted`
	/// wins and this is ignored.
	tier: Option<TierKind>,
	/// The hand's verb, its honest word: on the counter
	/// ([`DB::put_on_the_counter`], `docs/kurji.md`) — gallery-visible,
	/// quota'd, zero bytes move, warmth follows demand — or off it.
	/// `shared` no longer moves with this; it's a fact of its own. The
	/// word to send; `tier` is the compat spelling it superseded.
	counted: Option<bool>,
	/// The date ladder's hand-set rung (`crate::db::taken`): `{"ts": …}`
	/// sets when this was taken, on your word; `null` clears it and puts
	/// the record back on the ladder (capture metadata, the name, else
	/// undated). Left out, the date is untouched.
	#[serde(deserialize_with = "de_taken_set")]
	taken: Option<Option<TakenSet>>,
}

/// A told date, as the patch spells it.
#[derive(Deserialize)]
pub struct TakenSet {
	/// Seconds since epoch.
	ts: i64,
}

/// Keeps "left out" apart from `null`: serde folds a present `null` into
/// an absent `Option`, and here they mean different things.
fn de_taken_set<'de, D: serde::Deserializer<'de>>(
	d: D,
) -> Result<Option<Option<TakenSet>>, D::Error> {
	Option::<TakenSet>::deserialize(d).map(Some)
}

pub async fn media_patch(
	Path(id): Path<MediaId>,
	State(db): State<LockedAtomic<DB>>,
	State(tx_resource): State<ResourceSender>,
	Extension(user_claims): Extension<UserClaims>,
	Json(media_patch): Json<MediaPatch>,
) -> Result<impl IntoResponse, Response> {
	{
		let db = db.rlock();
		db.get(id).ok_or(DbError::NotFound.into_response())?;
		if !db.is_owner(id, &user_claims.user) {
			return Err(DbError::AuthError.into_response());
		}
	}
	// A date is believed within the ladder's bounds, like every rung —
	// refused before anything else lands, so a bad date changes nothing
	let taken = match media_patch.taken {
		None => None,
		Some(None) => Some(None),
		Some(Some(TakenSet { ts })) => Some(Some(taken::told(ts).ok_or_else(|| {
			(
				StatusCode::BAD_REQUEST,
				"That date's outside what I'll believe.",
			)
				.into_response()
		})?)),
	};
	// The flip first, so `{"counted": true, "shared": true}` promotes and
	// publishes in one statement. `counted` is the honest word; `tier` is
	// the compat spelling an app already out there still sends — a body
	// carrying both trusts `counted` and ignores `tier`.
	let counted = media_patch
		.counted
		.or(media_patch.tier.map(|kind| kind == TierKind::Curated));
	if let Some(counted) = counted {
		db.wlock()
			.put_on_the_counter(id, counted, &user_claims.user)
			.map_err(IntoResponse::into_response)?;
	}

	// The fields themselves live in `DB::patch` (M0b), so the change, its
	// row and its journal entry are one motion — the wall included
	let media = db
		.wlock()
		.patch(
			id,
			media_patch.name.map(|v| sanitize_filename(&v)),
			media_patch.shared,
			taken,
			&user_claims.user,
		)
		.map_err(IntoResponse::into_response)?;
	// The rows are durable already; this wakes the debounced seal
	crate::serve::conf().notify_saved();

	// Notify the item and the views (name is searchable, the timeline
	// pages on the date)
	let users = [user_claims.user.to_owned()].into();
	tx_resource
		.send((format!("media/{id}").as_str(), users).into())
		.ok();
	tx_resource
		.send(("media", [user_claims.user.to_owned()].into()).into())
		.ok();

	Ok(Json(media))
}

use futures::StreamExt;

/// Pull a filename out of a `Content-Disposition` header. Handles the RFC 5987
/// extended form (`filename*=UTF-8''<pct-encoded>`) and the legacy ASCII
/// `filename="..."`; the extended form wins when both are present.
fn filename_from_disposition(value: &str) -> Option<String> {
	let value = value.trim();
	if let Some(rest) = value
		.find("filename*=")
		.map(|i| &value[i + "filename*=".len()..])
	{
		// `filename*=charset'lang'value` — the value is after the second `'`
		let rest = rest.split(';').next()?.trim();
		let encoded = rest.splitn(3, '\'').nth(2)?;
		return Some(percent_decode_utf8(encoded));
	}
	if let Some(rest) = value
		.find("filename=")
		.map(|i| &value[i + "filename=".len()..])
	{
		let rest = rest.split(';').next()?.trim();
		let name = rest
			.strip_prefix('"')
			.and_then(|r| r.strip_suffix('"'))
			.unwrap_or(rest);
		return Some(name.to_string());
	}
	None
}

/// Percent-decodes UTF-8 (`%xx` → bytes, then lossy). No crate, no allocation
/// beyond the one `String`.
pub(crate) fn percent_decode_utf8(s: &str) -> String {
	fn hex(b: u8) -> Option<u8> {
		match b {
			b'0'..=b'9' => Some(b - b'0'),
			b'a'..=b'f' => Some(b - b'a' + 10),
			b'A'..=b'F' => Some(b - b'A' + 10),
			_ => None,
		}
	}
	let bytes = s.as_bytes();
	let mut out = Vec::with_capacity(bytes.len());
	let mut i = 0;
	while i < bytes.len() {
		if bytes[i] == b'%'
			&& i + 2 < bytes.len()
			&& let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
		{
			out.push((h << 4) | l);
			i += 3;
			continue;
		}
		out.push(bytes[i]);
		i += 1;
	}
	String::from_utf8_lossy(&out).into_owned()
}

/// Light cleanup for a stored filename: take the leaf (strip any path), drop
/// control chars, cap length. Keeps case, unicode and the extension — this is
/// a display label, not an identifier, so it stays legible.
pub(crate) fn sanitize_filename(name: &str) -> String {
	let leaf = name.rsplit(['/', '\\']).next().unwrap_or("");
	let cleaned: String = leaf
		.trim()
		.chars()
		.filter(|c| !c.is_control())
		.take(200)
		.collect();
	cleaned.trim().to_string()
}

/// Takes a spooled `.part` with it on drop — including the drop nobody
/// writes code after: this handler's future dying with its client
/// mid-stream. Every exit that isn't the happy one is a crash this cleans
/// up at once instead of leaving up to a whole body in [`crate::media_folder`]
/// until the next boot's [`crate::db::def::clean_parts`] (the hardening
/// plan's R3).
///
/// A mirror of the batch doors' guard (`crate::ingest`'s `TempGuard`),
/// which is private to that module and holds its spools exactly this way.
/// Keep the two in step.
struct TempGuard(Option<std::path::PathBuf>);
impl TempGuard {
	fn over(temp: &std::path::Path) -> Self { Self(Some(temp.to_path_buf())) }
	/// The temp is landed, settled or refused away — stop owning it.
	fn disarm(&mut self) { self.0 = None; }
}
impl Drop for TempGuard {
	fn drop(&mut self) {
		if let Some(temp) = &self.0 {
			std::fs::remove_file(temp).ok();
		}
	}
}

/// **The upload door's own ceiling** — one number with the plane's: must match
/// `config/routes.toml`'s `max_body = "200M"` (nginx's M is MiB). On a
/// no-nginx door (the app `--bundled`, a family box) this mid-stream check is
/// the only ceiling — the raw `Body` extractor bypasses axum's
/// `DefaultBodyLimit` — and progra's bundle echo rides this door too, so
/// bundles up to the plane's cap land natively.
///
/// **Exactly the cap is admitted**: nginx's `max_body` admits a body of this
/// size, and a check of `>=` here made the raw door stricter than the proxy —
/// a 200 MB body answered `413 Body > 200 MB` for a body that was not over it.
pub(crate) const MAX_ALLOWED_MEDIA_SIZE: u64 = 200 * 1024 * 1024;

/// Body arrives, we write to disk and return id
///
/// A browser's own drop announces its batch's plan on every file it sends
/// (`X-Batch-Files`/`X-Batch-Bytes` beside `X-Batch`,
/// `web/common/stores/media.ts`), and this door keeps it with the run
/// exactly the way the four ingest doors do
/// ([`crate::ingest::note_run`]): first sight wins, absence stays
/// absence — and the call itself is the run being heard from (`seen`),
/// so a drop's lease holds while it is still crossing. A single-file
/// `post` carries no `X-Batch`, so it is not a run and has no plan.
///
/// Conversion happens after.
pub async fn media_post(
	State(db): State<LockedAtomic<DB>>,
	State(tx_resource): State<ResourceSender>,
	State(pool): State<Option<&'static Pool>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	headers: HeaderMap,
	body: Body,
) -> Result<impl IntoResponse, impl IntoResponse> {
	let name = headers
		.get(header::CONTENT_DISPOSITION)
		.and_then(|v| v.to_str().ok())
		.and_then(filename_from_disposition)
		.map(|n| sanitize_filename(&n))
		.unwrap_or_default();
	let legacy_row = db.rlock().allow_public_post;
	if user_claims.user == "public" && !kurji::guest_posts(legacy_row) {
		// body.count().await;
		return Err((
			StatusCode::FORBIDDEN,
			"Public isn't allowed to upload.".to_string(),
		));
	}

	// The drop's own plan and clock, when its headers carried a run id —
	// after the auth check, like every ingest door's
	// (`crate::ingest::note_run`), and before any record exists, so a batch
	// with nothing to land still leaves only an entry the prune forgets.
	crate::ingest::note_run(&db, &headers, &user_claims.user);

	let path = media_folder();
	if !path.exists() {
		tokio::fs::create_dir(&path).await.map_err(|e| {
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				format!("Couldn't create media folder: {e}"),
			)
		})?;
		info!("Created media folder at '{}'.", path.to_string_lossy());
	}

	const MB: u64 = 1024 * 1024;

	let stats = db.rlock().user_stats(&user_claims.user);
	// info!(
	// 	"Stats for {} are {}",
	// 	&user_claims.user,
	// 	serde_json::to_string(&stats).unwrap()
	// );

	if user_claims.media_limit > 0 && stats.size >= user_claims.media_limit {
		// body.count().await;
		log_actor("media_post_limit_error", ip.0, &user_claims.user);
		log::error!(
			"{} reached his limit of {} MB",
			user_claims.user,
			user_claims.media_limit / MB
		);
		return Err((
			StatusCode::FORBIDDEN,
			format!(
				"You've reached your limit of {} MB.
				\nContact your admin for a limit upgrade or optimize some of your media.",
				user_claims.media_limit / MB
			),
		));
	}

	// The spool's own name — random is fine, it is nobody's id; the
	// *record's* id is derived from the bytes after the hash, below
	// ([`DB::id_for_hash`]), so two boxes uploading the same content mint
	// one record (`docs/family_services.md`, kurji).
	let spool = db
		.rlock()
		.new_id()
		.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
	// Written with a `.part` suffix first so a crash never leaves a file that looks complete,
	// and so the final rename is atomic
	let temp_path = path.join(format!("{}.part", spool.to_quint()));
	// …and owned from here on, so no exit can leave it behind — least of
	// all the exit nobody writes code after: a client that hangs up
	// mid-body drops this future where it stands.
	let mut temp_guard = TempGuard::over(&temp_path);

	// Streams the body to disk while hashing it; the guard takes the spool on any failure
	let write_result = async {
		let mut file = tokio::fs::File::create(&temp_path).await.map_err(|e| {
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				format!("Create error: {e}"),
			)
		})?;

		let mut hasher = blake3::Hasher::new();
		let mut size: u64 = 0;
		let mut body = body.into_data_stream();
		while let Some(chunk) = body.next().await {
			let mut chunk =
				chunk.map_err(|e| (StatusCode::BAD_REQUEST, format!("Body error: {e}")))?;
			// info!("write chunk {}", chunk.len());
			size += chunk.len() as u64;
			// Exactly the cap is admitted: nginx's `max_body = "200M"`
			// admits it too, and refusing it here made the raw door stricter
			// than the proxy and answered a body that is not over the limit.
			if size > MAX_ALLOWED_MEDIA_SIZE {
				return Err((
					StatusCode::PAYLOAD_TOO_LARGE,
					format!("Body > {} MB", MAX_ALLOWED_MEDIA_SIZE / MB),
				));
			}
			hasher.update(&chunk);
			file.write_buf(&mut chunk).await.map_err(|e| {
				(
					StatusCode::INTERNAL_SERVER_ERROR,
					format!("Write error: {e}"),
				)
			})?;
		}
		// info!("write total {}", size);
		file.sync_all().await.map_err(|e| {
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				format!("Sync error: {e}"),
			)
		})?;
		Ok::<_, (StatusCode, String)>((size, hasher.finalize()))
	}
	.await;

	let (size, hash) = match write_result {
		Ok(v) => v,
		Err(err) => {
			// The spool goes with the guard, on this return like on any other
			log_actor("media_post_error", ip.0, &user_claims.user);
			return Err(err);
		},
	};
	let b3 = BlobHash::from(hash);

	// The bytes half, on the drop path too: the spool is fsynced and whole,
	// so it seals into the pool before the record decides what it is. A
	// re-delivery seals to the same manifest address and writes no new
	// chunks; a join below keeps the existing record's address. The seal
	// only reads — `blobs::land` still owns the rename.
	let sealed = match pool {
		Some(pool) => {
			let temp = temp_path.clone();
			match tokio::task::spawn_blocking(move || blobs::seal_spool(pool, &temp)).await {
				Ok(Ok((address, _stats))) => Some(address),
				Ok(Err(e)) => {
					log::warn!("Couldn't seal {} into the pool: {e}", b3.hex());
					None
				},
				Err(e) => {
					log::warn!("Couldn't seal {} into the pool: {e}", b3.hex());
					None
				},
			}
		},
		None => None,
	};

	// Dedup: identical content already stored? Reuse it, adding this user
	// as an owner. The look-up and the join are two guards apart, and the
	// record can leave in between — its last owner deleting it (MEDIA-1b):
	// then this upload *is* the bytes' record, and goes on below with the
	// temp it still has. Note: bound first so the read guard drops before
	// any await
	let existing = db.rlock().get_by_hash(&b3);
	// `"public"` is one identity every logged-out visitor shares, and
	// [`DB::is_owner`] is the only gate on PATCH and DELETE — so the dedup
	// *join* must never mint it onto a record a member holds: possession
	// of bytes is not a title to somebody else's record
	// (`docs/kurji.md`, "The household stance"). A guest that already
	// owns the record — its own earlier upload — joins as before, and a
	// guest bringing new bytes still births its own record below with
	// `"public"` as its owner.
	let join_is_a_stranger = existing.as_ref().is_some_and(|existing| {
		user_claims.user == "public" && !db.rlock().is_owner(existing.rlock().id, "public")
	});
	let joined = if let Some(existing) = existing {
		let existing_id = existing.rlock().id;
		// Fill an empty name from this upload's filename — don't overwrite a
		// name an owner already set. Through `DB::patch`, so the spine and
		// the journal see it too. A stranger writes nothing: a rename is
		// the same escalation the join would be.
		let filled_name =
			if !join_is_a_stranger && !name.is_empty() && existing.rlock().name.is_empty() {
				db.wlock()
					.patch(
						existing_id,
						Some(name.clone()),
						None,
						None,
						&user_claims.user,
					)
					.is_ok()
			} else {
				false
			};
		if join_is_a_stranger {
			// The bytes already belong to that record; hand it back
			// without joining it.
			Some((existing_id, existing, false))
		} else {
			// The join is durable and its refusal is the person's: they
			// are this record's owner before the door says the upload is
			// done, and if disk says no they are told so (R7).
			db.wlock()
				.add_owner_with(existing_id, user_claims.user.clone(), true)
				.map_err(|_| crate::db::commit_refused())?
				.map(|media| (existing_id, media, filled_name))
		}
	} else {
		None
	};
	if let Some((existing_id, media, filled_name)) = joined {
		// The blob is that record's, and a joining upload co-owns it now:
		// no last-owner delete can reach it, and the temp has nothing to
		// add — the guard takes it on the way out. A stranger joins
		// nothing (above); the bytes are already held either way.
		//
		// Unless the store hasn't got the bytes. A record whose blob went
		// missing (a wiped folder, a half-run restore) is exactly what
		// these bytes heal, and dropping the temp here destroyed the only
		// copy in the building (the plan's D2). We hashed every byte on
		// the way in, so `land_hashed` is the honest door: it re-checks
		// under itself and keeps the temp if the blob turned up meanwhile.
		if !blobs::path(&b3).exists() {
			let temp = temp_path.clone();
			let landed =
				tokio::task::spawn_blocking(move || blobs::land_hashed(&temp, &b3, &b3)).await;
			match landed {
				Ok(Ok(landed)) if landed.temp.is_none() => {
					temp_guard.disarm();
					log::warn!(
						"Blob {} was missing under record {existing_id}; this upload put it back.",
						b3.hex()
					);
				},
				// The blob turned up between the stat and the land: nothing to heal
				Ok(Ok(_)) => {},
				Ok(Err(e)) => log::error!("Couldn't heal blob {}: {e}", b3.hex()),
				Err(e) => log::error!("Couldn't heal blob {}: {e}", b3.hex()),
			}
		}
		let media = media.rlock().clone();
		db.rlock()
			.try_persist_barrier()
			.map_err(|_| crate::db::commit_refused())?;
		crate::serve::conf().notify_saved();

		// The drop's own demand signal (`docs/kurji.md`, seam 1): a file a
		// hand dropped is a person's act, and the tile it becomes asks this
		// record's own policy rungs — so queue them now, at background
		// priority, instead of making the fresh tile wait out a cold derive.
		// Re-delivered bytes are still a hand's act: the rungs are queued
		// only where they are genuinely missing (`prewarm_page`'s own read
		// pass). Bulk ingest still mints nothing — that door is the tree's
		// (`ingest::blobs`), this one is the hand's.
		crate::socket::prewarm_page(&db, &[existing_id]);

		// Notify
		tx_resource
			.send(("media", [user_claims.user.to_owned()].into()).into())
			.ok();
		if filled_name {
			tx_resource
				.send(
					(
						format!("media/{existing_id}").as_str(),
						[user_claims.user.to_owned()].into(),
					)
						.into(),
				)
				.ok();
		}

		log_actor_id_bytes(
			"media_post",
			ip.0,
			&user_claims.user,
			existing_id.inner(),
			size,
		);

		return Ok(Json(media));
	}

	// Land in the content-addressed store: fanout dirs, write-once,
	// verified — see `db::blobs`. Blocking fs work (a rehash), so off the
	// runtime. The temp stays when the store already had the bytes; it is
	// settled under the add's guard below.
	let landed = {
		let temp_path = temp_path.clone();
		tokio::task::spawn_blocking(move || blobs::land(&temp_path, &b3))
			.await
			.map_err(|e| {
				(
					StatusCode::INTERNAL_SERVER_ERROR,
					format!("Land error: {e}"),
				)
			})?
			.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?
	};

	// Probe once, here, so every later request can be planned without IO
	// — off the copy that is this door's own, which nobody can unlink
	// under it. ffprobe blocks, keep it off the runtime.
	let own = landed.own().to_path_buf();
	let mut meta = FileMeta::from_path_parts(&own, Some(b3), Some(size));
	// The address the record will carry; the join branch above returned
	// before this point, so this record is fresh and the address is its own.
	if let Some(address) = sealed {
		meta.set_pool(address);
	}
	{
		let mime = meta._type.clone();
		let exif = meta.exif.clone();
		meta.probe = tokio::task::spawn_blocking(move || {
			// A whole-file container's EXIF isn't retained
			// (`meta::EXIF_RETAIN_MAX`) — take the transient look for this
			// one probe, dropped with it
			let exif = exif.or_else(|| Exif::transient_from_path(&own).map(Box::new));
			probe::probe_path(&own, &mime, exif.as_deref())
		})
		.await
		.ok()
		.flatten()
		.map(Box::new);
	}

	// **The date ladder, at the door** — and its first rung is the uploader's own
	// word (`X-Taken`, `db::taken::from_headers`): a caller that *made* the file
	// knows the moment, where a probe can find nothing and a name says nothing
	// (a generated picture — the owner's report, 2026-10-04: *i opened it in the
	// viewer but it says that no date was set*). Below it the fresh probe's
	// capture date, then a name pattern — never mtime (`crate::db::taken`).
	let taken = crate::db::taken::from_headers(&headers)
		.or_else(|| crate::db::taken::derive(&meta, &name));
	let media = {
		let mut db = db.wlock();
		// The guest lane's refusal again, under the guard `DB::add`'s own
		// dedup re-check runs in: somebody else's record for these bytes
		// can have appeared between the door's look-up and here, and the
		// re-check would otherwise join the shared `"public"` identity to
		// it. Answer that record; join nothing.
		let stranger = if user_claims.user == "public" {
			db.get_by_hash(&b3)
				.filter(|held| !db.is_owner(held.rlock().id, "public"))
		} else {
			None
		};
		let media = match stranger {
			Some(held) => held,
			None => {
				let id = db
					.id_for_hash(&b3)
					.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
				// Durable and fallible: this record is what the 200 is
				// about, so it is on disk before the answer or the person
				// reads why not (R7).
				db.add_with(
					Media {
						id,
						name,
						meta,
						taken,
						// What it came in with: one drag-and-drop is one batch — what
						// "came in together" means to the librarian — and, for a dropped
						// folder, where in it this file sat
						arrival: Some(Box::new(
							crate::db::Arrival::dropped(crate::db::Arrival::batch_of(&headers))
								.along(crate::db::Arrival::path_of(&headers)),
						)),
						..Default::default()
					},
					user_claims.user.clone(),
					true,
				)
				.map_err(|_| crate::db::commit_refused())?
			},
		};
		// The store's last word, under the same guard as the record
		// (MEDIA-1b): the kept temp steps in where the blob went, or goes
		if let Err(e) = blobs::settle(&landed) {
			log::error!("Couldn't settle the upload's temp for {}: {e}", b3.hex());
		}
		media
	};
	// Landed and settled: the spool is the store's business now, not ours.
	// A settle that failed leaves it where it is — the record claims those
	// bytes, and the next boot's sweep is a better judge than this handler.
	temp_guard.disarm();
	let media = media.rlock().clone();
	// The add is durable itself (R7); this barrier is the lane's tail —
	// nothing else this request wrote rides on, and a refusal here still
	// means the answer can't promise the batch lane's write stuck.
	db.rlock()
		.try_persist_barrier()
		.map_err(|_| crate::db::commit_refused())?;
	crate::serve::conf().notify_saved();

	// A freshly recorded original is claimed before the ack: one blocking
	// hop, amber on a shortfall, never a failed upload
	// ([`blobs::claim_sealed`]).
	if let (Some(address), Some(pool)) = (sealed, pool)
		&& let Err(e) =
			tokio::task::spawn_blocking(move || blobs::claim_sealed(pool, address)).await
	{
		log::warn!("The claim hop went down: {e}");
	}

	// The drop's own demand signal — see the join branch above: the record
	// is on the counter the moment this answers, and the tile the person is
	// about to look at asks these very rungs (`INITIAL_VERSIONS`), so they
	// are queued here rather than after a cold wait.
	crate::socket::prewarm_page(&db, &[media.id]);

	// Notify
	tx_resource
		.send(("media", [user_claims.user.to_owned()].into()).into())
		.ok();

	// The record's id, not the one minted above: an add that found its
	// bytes already on record answers with that record
	log_actor_id_bytes(
		"media_post",
		ip.0,
		&user_claims.user,
		media.id.inner(),
		size,
	);

	Ok(Json(media))
}

/// `GET /{id}/artifact?key=` — **a derived artifact's own immutable URL**.
///
/// A derivation lands versions beside the record ([`crate::derive::pass`]):
/// the canonical transcript's WebVTT, its plain-text projection, the
/// embedder's row. This door serves any of them under the record's own id
/// and the version key, with the **row's own content type** and a filename
/// carrying the right extension — so a client downloads the `.vtt` or the
/// `.txt`, and a projection is served by the same rule as any version.
///
/// The bytes never change under a key (the contract is in the key), so the
/// answer is immutable. Readable by whoever may read the record
/// ([`may_read`]) — which, since this door still asks for a login
/// ([`logged_in`]), is every member; the two human names below are the
/// roads a guest has to a record that was published.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ArtifactQuery {
	/// The version key, e.g. `@hear:lanli-hear-v3` or
	/// `@hear-text:lanli-hear-v3:full`.
	key: String,
}

pub async fn artifact(
	Path(id): Path<MediaId>,
	Query(query): Query<ArtifactQuery>,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Response, (StatusCode, String)> {
	logged_in(&user_claims, "read this file")?;
	// The key's own grammar: a derived version's key is meant to be
	// unparseable as a media version (`@<kind>:<of>`), so it is taken
	// verbatim — and only one that *is* derived resolves here, because a
	// conversion is the planner's business, not this door's. The path is a
	// hash of the key ([`VersionReference::filename_out`]), so a key can
	// never name a file outside the cache.
	if !query.key.starts_with('@') {
		return Err((
			StatusCode::BAD_REQUEST,
			"that isn't a derived artifact's key.".to_string(),
		));
	}
	serve_version(&db, id, &user_claims.user, VersionString(query.key.clone())).await
}

/// `GET /{id}/transcript.vtt` — **the words, at a name a person can
/// spell**.
///
/// The artifact door above is the generic road (any derived version, by its
/// own key); this one answers the question a reader actually has: *this
/// recording's transcript*. Which listen that is, is the box's answer and
/// not a query param's — a whole full listen is a **superset of the
/// excerpt** (same recording, more of it), so there is no reader who wants
/// the short one when both stand, and asking for more than the box has
/// heard is `POST /kurji/derive`'s job, not a flag's. A record nobody heard
/// is [`crate::attic::nothing`]: never a made-up empty transcript.
pub async fn transcript_vtt(
	Path(id): Path<MediaId>,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Response, Response> {
	cors_result(
		transcript(&db, id, &user_claims, crate::derive::pass::transcript_key).await,
	)
}

/// `GET /{id}/transcript.txt` — the same words as their plain-text
/// projection, off the very same canonical (`docs/transcription.md`: a
/// projection is never a second model call).
pub async fn transcript_txt(
	Path(id): Path<MediaId>,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Response, Response> {
	cors_result(transcript(&db, id, &user_claims, crate::derive::pass::text_key).await)
}

/// The work behind the two transcript doors: the record's own visibility, the
/// best listen this box holds, then the very bytes a derived version is always
/// served with. The two doors differ in one thing — the key grammar they ask
/// for — so neither copies the other's plumbing.
async fn transcript(
	db: &LockedAtomic<DB>,
	id: MediaId,
	user_claims: &UserClaims,
	key: fn(bool) -> VersionString,
) -> Result<Response, (StatusCode, String)> {
	// The gate before the selection, on purpose: a stranger learns nothing
	// about whether words exist — the same "not there" as an id nobody holds.
	// It is the record's own rule ([`may_read`]), so whoever may read the
	// recording may read what was heard in it, guest or member.
	let key = {
		let db = db.rlock();
		if !may_read(&db, id, &user_claims.user) {
			return Err(crate::attic::nothing());
		}
		best_transcript(&db, id, key)
	};
	let Some(key) = key else {
		return Err(crate::attic::nothing());
	};
	serve_version(db, id, &user_claims.user, key).await
}

/// The **best** transcript on record: the whole recording's once that listen
/// has landed **whole**, the automatic ten-minute excerpt otherwise. Decided
/// by the version's own rows, never by a file's presence — a row is what
/// every reader trusts.
///
/// Whole, not merely on record, for the full listen: its row stands from the
/// moment a person asks (`DB::request_full_listen`) and grows a span at a
/// time, so a row alone can be a queued ask with no words yet or two minutes
/// of them — either of which is *less* than the excerpt the box already
/// heard. The canonical's `complete` is the fact that the full is the
/// superset the excerpt yields to; the projection pair is decided by the same
/// fact, because they land together (`pass::land_listen`).
fn best_transcript(
	db: &DB,
	id: MediaId,
	key: fn(bool) -> VersionString,
) -> Option<VersionString> {
	let full = key(true);
	let whole =
		db.version_complete(id, &crate::derive::pass::transcript_key(true)) == Some(true);
	if whole && db.version_meta(id, &full).is_some() {
		return Some(full);
	}
	let excerpt = key(false);
	db.version_meta(id, &excerpt).is_some().then_some(excerpt)
}

/// One derived version's bytes under the record's own id: the row's own
/// content type, a filename carrying the right extension, and the cache
/// path a key hashes to (`VersionReference::path_out`) so no key can name a
/// file outside the cache. Readable by whoever may read the record
/// ([`may_read`]); a key with no row is nothing.
async fn serve_version(
	db: &LockedAtomic<DB>,
	id: MediaId,
	user: &str,
	key: VersionString,
) -> Result<Response, (StatusCode, String)> {
	let (meta, name) = {
		let db = db.rlock();
		if !may_read(&db, id, user) {
			return Err(crate::attic::nothing());
		}
		let name = db.get(id).map(|media| media.rlock().name.clone());
		(db.version_meta(id, &key), name)
	};
	let Some(meta) = meta else {
		return Err(crate::attic::nothing());
	};
	let path = VersionReference::from((id, key)).path_out();
	let (file, size) = crate::attic::open_sized(&path, crate::attic::nothing).await?;
	let mime = if meta._type.is_empty() {
		"application/octet-stream".to_string()
	} else {
		meta._type.to_string()
	};
	let name = artifact_name(name.as_deref(), id, &mime);
	let mut headers = HeaderMap::new();
	headers.insert(
		header::CONTENT_TYPE,
		HeaderValue::from_str(&mime)
			.unwrap_or_else(|_| HeaderValue::from_static("application/octet-stream")),
	);
	headers.insert(
		header::CONTENT_DISPOSITION,
		crate::attic::content_disposition(&name),
	);
	crate::attic::stream_blob(file, size, None, headers, None, |_| {}).await
}

/// The name a downloaded artifact wears: the record's own stem where it has
/// one, with the extension the mime asks for — `.vtt` for a transcript,
/// `.txt` for the projection.
fn artifact_name(record: Option<&str>, id: MediaId, mime: &str) -> String {
	let ext = match mime {
		"text/vtt" => "vtt",
		"text/plain" | "text/plain; charset=utf-8" => "txt",
		_ => "bin",
	};
	let stem = record
		.filter(|n| !n.is_empty())
		.map(|n| n.rsplit_once('.').map_or(n, |(stem, _)| stem))
		.map(str::to_string)
		.unwrap_or_else(|| id.to_string());
	format!("{stem}.{ext}")
}

/// How long a client is asked to wait for a waveform's build. One decode of
/// the recording at 8 kHz mono is seconds for anything a household holds —
/// short enough that the client's own `building` road re-asks and finds the
/// artifact rather than a queue, long enough not to hammer a box that is
/// already busy decoding.
const PEAKS_RETRY_SECS: f32 = 3.0;

/// `GET /{id}/peaks` — **a recording's waveform, as numbers**
/// (`derive::peaks`): one byte per bucket, for the UI to draw with whatever
/// colour and geometry it likes. How many buckets is the recording's own
/// length's answer (`peaks::buckets`), not a constant.
///
/// The answer is the artifact's own contract (`{v, buckets, secs, scale,
/// peaks}`), immutable under its key, so a client may keep it.
///
/// **The record's own visibility** ([`may_read`]), because a derived artifact
/// follows its source's: a guest reads the face of anything the owner
/// published, a member reads any record's. The `404` is the one answer a
/// refusal gets — no such record, a record that is not a recording (a
/// picture's face is itself), and one nobody may read — so an id is never a
/// credential.
///
/// **Only the owner buys a build.** The record door's own bargain
/// ([`DB::public_version_path`]): a read that is not the owner's is originals
/// and *already-built* artifacts, never new work. So the owner's cold ask
/// queues and answers **`202` + `Retry-After`** (the version row *is* the
/// queue, [`DB::request_peaks`]), while an asker who may read but does not own
/// the record gets the artifact when it is drawn and the honest `404` when it
/// is not — never a queue request in somebody else's name.
///
/// Every shape carries `Access-Control-Allow-Origin: *` ([`cors`]): the page
/// that asks is sandboxed (`chunk::ends::PAGE_CSP`), so its fetch is
/// cross-origin and the browser would otherwise refuse the answer unseen.
pub async fn peaks(
	Path(id): Path<MediaId>,
	State(state): State<crate::serve::AppState>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Response, Response> {
	let key = crate::derive::pass::peaks_key();
	// The record's facts and the asker's standing, read once under one lock
	let (secs, mine) = {
		let db = state.db.rlock();
		if !may_read(&db, id, &user_claims.user) {
			return Err(nothing_cors());
		}
		let Some(media) = db.get(id) else {
			return Err(nothing_cors());
		};
		let mine = db.is_owner(id, &user_claims.user);
		let media = media.rlock();
		if !media.is_audio() {
			return Err(nothing_cors());
		}
		(
			media.meta.probe.as_ref().and_then(|probe| probe.duration),
			mine,
		)
	};
	// A row under the key says a build was asked for; only the artifact's own
	// bytes are the answer. A row whose file went missing is not one — the
	// pass folds it anew ([`DB::peaks_owed`]).
	//
	// **And neither is a file whose length is not this recording's own.** The
	// bucket count is not carried in the bytes; it is recomputed from the same
	// probed duration the fold cut its edges from (`peaks::sized_for`), so a
	// length that disagrees is an artifact drawn by an older rule, or for a
	// recording whose length has since changed — stale, and owed. It is never
	// served as if it were the contract: the owner's road below re-queues the
	// row (the pass overwrites the file in place), everybody else gets "nothing
	// there", exactly as for a face that was never drawn.
	if state.db.rlock().version_meta(id, &key).is_some() {
		let path = VersionReference::from((id, key.clone())).path_out();
		if let Some(secs) = secs
			&& let Ok(bytes) = tokio::fs::read(&path).await
			&& crate::derive::peaks::sized_for(bytes.len(), secs)
		{
			// `secs` is the same probed duration the fold cut its bucket edges
			// from, so the client's playhead and the envelope measure one
			// recording
			return Ok(cors(
				Json(crate::derive::peaks::body(&bytes, secs)).into_response(),
			));
		}
	}
	// Not drawn yet, and not the owner's to ask for: "nothing there" — a
	// shared read never queues work
	if !mine {
		return Err(nothing_cors());
	}
	// The owner's road: queue it, and nudge the loop only for the ask that
	// made the row — a client polling every few seconds must not buy a
	// derivation round a second.
	if state.db.wlock().request_peaks(id, &key) {
		state.derive.ask().await;
	}
	Ok(cors(building_response(PEAKS_RETRY_SECS)))
}

/// The poster rung the client asks a record for — the **one** rule, spelled
/// twice: `web/common/utils/media.js::POSTER_Q`. Nothing builds it here; this
/// door only names the key a gallery tile would ask at.
const POSTER_Q: &str = "type=image/webp&max=500_2";

/// …and the video's rung, one millisecond in (`media.js::VIDEO_POSTER_Q`):
/// frame 0 of real footage is routinely black, and the record's own policy
/// pre-warms `ss=1` instead (`db::INITIAL_VERSIONS`).
const VIDEO_POSTER_Q: &str = "type=image/webp&max=500_2&ss=1";

/// One derived artifact's standing: **is there anything to ask for at all**.
///
/// A row, never a build: this door is a *fact* door, so it answers whether a
/// client's ask would find something instead of queueing the work that would
/// make it true (`DB::request_peaks` is nobody's business here).
#[derive(Serialize)]
pub struct Built {
	pub built: bool,
}

/// **One record's facts, for a player** — `GET /{id}/facts`.
///
/// The owner's ask: *"there should be a door that answers the basic
/// necessities of every media to be properly shown in any kind of player"*.
/// Those necessities were scattered across a `HEAD` for its shape (tavla caches
/// `X-MEDIA-WIDTH`/`-HEIGHT`/`X-DOC-PAGES` per id), the media element's own
/// metadata load for its length (`@stores/sound`'s `measure`), a second door
/// for its waveform, a client-composed poster key — and **the name from
/// nowhere at all**, which is why a note's embedded sound and a served
/// `/page/{id}` said `ganud_navuv_nohok_fosug` where a person reads
/// `morning_song.wav`.
///
/// Only what the box already knows: a field the record has no fact for is
/// `null` (never a guess, never a sniff, never a decode), and `peaks`/
/// `transcript` say whether a derived artifact is on record so a client knows
/// whether asking is worth a round trip.
#[derive(Serialize)]
pub struct Facts {
	pub id: MediaId,
	/// The record's stored filename — **the string a player shows and a save
	/// lands as**. `""` when the record has none; never its id, which is not a
	/// name a person gave anything.
	pub name: String,
	/// The family, in the client's own spelling (`media.js::kind_of`: the
	/// probe's word, the mime's when the probe has none) — `"audio"`,
	/// `"video"`, `"raster"`, `"raw"`, `"vector"`, `"document"` or
	/// `"unknown"`.
	pub kind: SourceKind,
	pub mime: String,
	pub bytes: u64,
	/// Seconds, off `meta.probe.duration` — `null` for anything no probe
	/// measured.
	pub duration: Option<f32>,
	/// Display-space dimensions (EXIF already applied), `null` for a document
	/// (a page has no intrinsic pixel size) and for anything unmeasured.
	pub width: Option<u32>,
	pub height: Option<u32>,
	/// A document's page count — the very fact `X-DOC-PAGES` rides a document's
	/// responses with (`meta.probe.pages`) — `null` otherwise.
	pub pages: Option<u32>,
	/// The key a gallery tile would ask for this record's picture at
	/// ([`poster_q`]).
	pub poster: &'static str,
	pub peaks: Built,
	pub transcript: Built,
	/// Does a logged-out reader reach this record ([`DB::public_readable`])?
	pub public: bool,
}

/// Which family a record is, by the client's own rule (`media.js::kind_of`):
/// **the probe's word when it has one, the mime's when it does not**.
///
/// The two lists are one list already — `SourceKind` serializes lowercase
/// (`raster`, `raw`, `vector`, `video`, `audio`, `document`, `unknown`), which
/// is exactly what the client's `kind_of` answers off a record's
/// `meta.probe.kind`. The one place they are finer here is a heif/camera raw:
/// `SourceKind::from_mime` says `raw` where the client's mime leg says
/// `raster` — and a `raw` *is* the truer word, the probe's own.
fn kind_of(probe: Option<&Probe>, mime: &str) -> SourceKind {
	match probe.map(|p| p.kind) {
		Some(kind) if kind != SourceKind::Unknown => kind,
		_ => SourceKind::from_mime(mime),
	}
}

/// The poster key a record of this kind lives at — the client's `poster_q`,
/// mirrored ([`POSTER_Q`] / [`VIDEO_POSTER_Q`]).
///
/// **Mirrored, not recomputed from two facts**, because it is one line and the
/// alternative is a second spelling of the rule on the client; the constants are
/// pinned on both sides (`ends.rs`'s own cells assert the plain rung, and the
/// it-suite's facts cell asserts the video's for a record the client calls
/// `unknown`). Note the client's rule has **no null branch** — a record it
/// cannot inspect still gets the video's key (`ss` is stripped by the planner
/// for every other source kind, so the ask lands on the plain pre-warmed rung) —
/// so this door has none either: a null here would be a third state no gallery
/// knows how to read.
fn poster_q(kind: SourceKind) -> &'static str {
	match kind {
		SourceKind::Video | SourceKind::Unknown => VIDEO_POSTER_Q,
		_ => POSTER_Q,
	}
}

/// `GET /{id}/facts` — **the record's necessities, in one answer**: its name,
/// its family, its bytes, how long it is, how big it is, how many pages it has,
/// where its poster lives, whether its waveform and its words are on record,
/// and whether a logged-out reader may have it.
///
/// **The record's own visibility** ([`may_read`]), the same rule the record
/// door and every derived door beside it answers by: a guest reads what was
/// published, a member reads any record in this one household, and a refusal is
/// [`crate::attic::nothing`] — "not there" and "not yours" are one answer, so
/// an id is never a credential.
///
/// **Nothing here builds anything.** No version is requested, no file is
/// sniffed, no queue row is written: `peaks`/`transcript` are read off the rows
/// that already stand (`DB::version_meta`), so a page may ask this door on
/// mount without buying a decode.
///
/// Every shape carries `Access-Control-Allow-Origin: *` ([`cors`]): a served
/// `/page/{id}` is sandboxed (`chunk::ends::PAGE_CSP`), so its fetch is
/// cross-origin and the browser would otherwise refuse the answer unseen — the
/// same bargain `peaks` makes.
pub async fn facts(
	Path(id): Path<MediaId>,
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Response, Response> {
	let db = db.rlock();
	if !may_read(&db, id, &user_claims.user) {
		return Err(nothing_cors());
	}
	// The three map reads first, off what already stands, so no record guard is
	// held while the same map is looked in again for the versions
	let peaks = db
		.version_meta(id, &crate::derive::pass::peaks_key())
		.is_some();
	let transcript = [
		crate::derive::pass::transcript_key(false),
		crate::derive::pass::transcript_key(true),
	]
	.iter()
	.any(|key| db.version_meta(id, key).is_some());
	let public = db.public_readable(id);
	let Some(media) = db.get(id) else {
		return Err(nothing_cors());
	};
	let media = media.rlock();
	let probe = media.meta.probe.as_deref();
	let kind = kind_of(probe, &media.meta._type);
	Ok(cors(
		Json(Facts {
			id,
			name: media.name.clone(),
			kind,
			mime: media.meta._type.to_string(),
			bytes: media.meta.size,
			duration: probe.and_then(|p| p.duration),
			width: probe.and_then(|p| p.width),
			height: probe.and_then(|p| p.height),
			pages: probe.and_then(|p| p.pages),
			poster: poster_q(kind),
			peaks: Built { built: peaks },
			transcript: Built { built: transcript },
			public,
		})
		.into_response(),
	))
}

pub async fn stats(
	State(db): State<LockedAtomic<DB>>,
	// Extension(user_claims): Extension<UserClaims>,
) -> impl IntoResponse {
	Json(DBStats::from(&*db.rlock()))
}

#[cfg(test)]
mod tests {
	use std::{
		fs,
		net::{IpAddr, Ipv4Addr},
		sync::{Arc, RwLock},
	};

	use common::utils::MutexRecover;

	use super::*;
	use crate::db::{Arrived, VersionInfo, meta::FileMeta, version::VersionString};

	fn test_ip() -> ClientIp { ClientIp(IpAddr::V4(Ipv4Addr::LOCALHOST)) }

	fn user(name: &str) -> UserClaims {
		UserClaims {
			user: name.into(),
			..Default::default()
		}
	}

	/// A png owned by `alice`, with its original written under
	/// [`crate::media_folder`] — this process's own, once `init` below has
	/// taken the home.
	fn seed(db: &LockedAtomic<DB>, id: u64, shared: bool) -> MediaId {
		// The home first: a read before `init` would land in the dev box's
		// home instead of this process's.
		crate::test_env::init();
		// Keep test vreji logging out of the dev database
		crate::test_env::own_home();

		let data = vec![id as u8, 1, 2, 3];
		let mut meta = FileMeta::from(&data);
		meta._type = "image/png".into();
		let media = db.wlock().add(
			Media {
				id: id.into(),
				shared,
				meta,
				..Default::default()
			},
			"alice".into(),
		);
		let id = media.rlock().id;
		let path = db.rlock().original_path(id);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(&path, &data).unwrap();
		id
	}

	async fn get_with(
		db: &LockedAtomic<DB>,
		pool: Option<&'static Pool>,
		id: MediaId,
		as_user: &str,
		query: MediaQuery,
		uri: &str,
	) -> Response {
		// A live lane, so a door that reaches for the conversion service gets
		// an answer ("nothing is running") rather than a send into a void
		let (task_tx, _task_rx) = tokio::sync::mpsc::channel(1);
		media_get(MediaGet {
			id,
			range: None,
			ip: test_ip(),
			request_headers: HeaderMap::new(),
			query,
			uri: uri.parse().expect("a request uri"),
			user_claims: user(as_user),
			db: db.clone(),
			pool,
			task_tx,
		})
		.await
		.map(IntoResponse::into_response)
		.unwrap_or_else(|e| e)
	}

	async fn get(
		db: &LockedAtomic<DB>,
		id: MediaId,
		as_user: &str,
		query: MediaQuery,
	) -> Response {
		get_with(db, None, id, as_user, query, "/kurji/1").await
	}

	fn version(v: &str) -> MediaQuery {
		MediaQuery {
			raw: None,
			version: VersionString::from(v).to_version().unwrap(),
		}
	}

	/// A real (tiny) png, so a versioned ask has something to build from.
	fn tiny_png() -> Vec<u8> {
		let mut bytes = std::io::Cursor::new(Vec::new());
		image::ImageBuffer::from_pixel(96, 64, image::Rgb([12u8, 180, 90]))
			.write_to(&mut bytes, image::ImageFormat::Png)
			.unwrap();
		bytes.into_inner()
	}

	/// A record owned by `alice` with real bytes on disk, so a versioned ask
	/// can really be built for it.
	fn seeded_png(db: &LockedAtomic<DB>, id: u64) -> MediaId {
		crate::test_env::init();
		crate::test_env::own_home();
		let data = tiny_png();
		let media = db.wlock().add(
			Media {
				id: id.into(),
				meta: FileMeta::from(&data),
				..Default::default()
			},
			"alice".into(),
		);
		let id = media.rlock().id;
		let path = db.rlock().original_path(id);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(&path, &data).unwrap();
		id
	}

	/// One versioned ask at the real door, with a live conversion service
	/// behind it.
	async fn ask(
		db: &LockedAtomic<DB>,
		task_tx: &mpsc::Sender<Task>,
		id: MediaId,
		q: &str,
	) -> Response {
		let uri = format!("/kurji/kurji/{id}?{q}").parse().unwrap();
		media_get(MediaGet {
			id,
			range: None,
			ip: test_ip(),
			request_headers: HeaderMap::new(),
			query: version(q),
			uri,
			user_claims: user("alice"),
			db: db.clone(),
			pool: None,
			task_tx: task_tx.clone(),
		})
		.await
		.map(IntoResponse::into_response)
		.unwrap_or_else(|e| e)
	}

	/// The wait is the ask's own business at this door too (`docs/room.md`
	/// §6, the thumb door's own rule): a *grid rung* — the gallery's 500 and
	/// below, what every poster and tile ask names — is one of hundreds on the
	/// same six connections and queues (`202 + Retry-After`); a stage's own
	/// look (the bare default, a 1000/2000 rung) is one picture a person
	/// opened, and holds for its build as it always did.
	#[tokio::test]
	async fn a_grid_rung_ask_queues_where_a_stage_look_holds() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seeded_png(&db, 77);
		let (task_tx, task_rx) = mpsc::channel(64);
		let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(());
		let (resource_tx, _) = tokio::sync::broadcast::channel(16);
		tokio::spawn(crate::db::task::conversion_service(
			db.clone(),
			shutdown_rx,
			resource_tx,
			task_rx,
			crate::db::task::swept(),
		));

		// The gallery's own rung — the key every tile's poster ask names.
		let res = ask(&db, &task_tx, id, "type=image/webp&max=500_2").await;
		assert_eq!(
			res.status(),
			StatusCode::ACCEPTED,
			"a tile's look is queued, never held"
		);
		assert!(
			res.headers().contains_key(header::RETRY_AFTER),
			"and says when to come back"
		);
		assert_eq!(
			res.headers().get(header::CACHE_CONTROL).unwrap(),
			"no-store",
			"a not-yet must never be cached"
		);

		// The stage's own look — the rung the bare default resolves to: one
		// picture a person opened, so it waits for its build.
		let res = ask(&db, &task_tx, id, "type=image/webp&max=2000_2").await;
		assert_eq!(
			res.status(),
			StatusCode::OK,
			"a viewer's own look waits for its build, as it always did"
		);
		let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
			.await
			.unwrap()
			.len();
		assert!(bytes > 0, "and the wait ends in the picture");
		shutdown_tx.send(()).ok();
	}

	/// A document's own length rides every response for it.
	///
	/// A reader that bounds how much it takes has no other honest way to say
	/// which pages it left behind — `tavla`'s attachments read the first pages
	/// of a pdf and tell the model "pages 1-8 of 40" — and no single page of
	/// a pdf can answer it. A record nothing counted says nothing.
	#[tokio::test]
	async fn a_documents_length_rides_its_responses() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 3, false);
		{
			let media = db.rlock().get(id).unwrap();
			let mut media = media.wlock();
			media.meta._type = "application/pdf".into();
			media.meta.probe = Some(Box::new(probe::Probe {
				kind: probe::SourceKind::Document,
				pages: Some(40),
				..Default::default()
			}));
		}
		let res = get(&db, id, "alice", version("")).await;
		assert_eq!(res.status(), StatusCode::OK);
		assert_eq!(res.headers()[X_DOC_PAGES], "40");

		let plain = seed(&db, 4, false);
		let res = get(&db, plain, "alice", version("")).await;
		assert_eq!(res.status(), StatusCode::OK);
		assert!(
			!res.headers().contains_key(X_DOC_PAGES),
			"nothing counted it"
		);
	}

	/// A record's own drawn shape rides every response for it.
	///
	/// The chat reserves the box a picture is about to fill from this — one
	/// `HEAD` per id, cached (`web/apps/tavla/lib/kinds.js`) — because the
	/// transcript carries no dimensions
	/// (`slepau/tavla/src/conversation/view.rs::AttachmentView`) and a picture
	/// that lands where a 0 px box stood drags the column under it down. A
	/// record nothing measured says nothing.
	#[tokio::test]
	async fn a_records_shape_rides_its_responses() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 3, false);
		{
			let media = db.rlock().get(id).unwrap();
			let mut media = media.wlock();
			media.meta.probe = Some(Box::new(probe::Probe {
				width: Some(800),
				height: Some(480),
				..Default::default()
			}));
		}
		let res = get(&db, id, "alice", version("")).await;
		assert_eq!(res.status(), StatusCode::OK);
		assert_eq!(res.headers()[X_MEDIA_WIDTH], "800");
		assert_eq!(res.headers()[X_MEDIA_HEIGHT], "480");

		let plain = seed(&db, 4, false);
		let res = get(&db, plain, "alice", version("")).await;
		assert_eq!(res.status(), StatusCode::OK);
		assert!(
			!res.headers().contains_key(X_MEDIA_WIDTH),
			"nothing measured it"
		);
	}

	/// MEDIA-1 at the door: two records hold one blob (a journal from
	/// before the add checked under the lock replays them that way).
	/// Deleting either leaves the other's bytes readable; only the last
	/// tenant takes the file with it.
	#[tokio::test]
	async fn deleting_one_tenant_of_a_blob_keeps_the_bytes_for_the_other() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let a = seed(&db, 1, false); // alice's, bytes on disk
		let data = vec![1u8, 1, 2, 3]; // what `seed` wrote
		let mut meta = FileMeta::from(&data);
		meta._type = "image/png".into();
		let b = MediaId::from(2u64);
		db.wlock().apply(&crate::db::oplog::Op::MediaAdd {
			media: Box::new(Media {
				id: b,
				meta,
				..Default::default()
			}),
			owner: "bob".into(),
		});
		let blob = db.rlock().original_path(a);
		assert_eq!(blob, db.rlock().original_path(b), "one blob, two records");
		assert!(blob.exists());
		let (tx, _rx) = tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(4);

		let deleted = media_delete(
			Path(a),
			test_ip(),
			Extension(user("alice")),
			State(db.clone()),
			State(tx.clone()),
			State(None),
		)
		.await;
		assert!(deleted.is_ok(), "alice's delete is answered");
		assert!(db.rlock().get(a).is_none(), "her record went");
		assert!(blob.exists(), "bob's record still holds these bytes");
		let r = get(&db, b, "bob", MediaQuery {
			raw: Some("true".into()),
			..Default::default()
		})
		.await;
		assert_eq!(r.status(), StatusCode::OK);
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		assert_eq!(&body[..], &data[..], "readable, byte for byte");

		// The last tenant takes the bytes with it
		let deleted = media_delete(
			Path(b),
			test_ip(),
			Extension(user("bob")),
			State(db.clone()),
			State(tx),
			State(None),
		)
		.await;
		assert!(deleted.is_ok(), "bob's delete is answered");
		assert!(!blob.exists(), "nobody holds them now");
	}

	/// A delete whose bytes the store has already lost answers its delete:
	/// the record's commit is durable before the unlink runs, so a
	/// post-commit step must never turn it into a 500. S3's eviction is the
	/// designed way the store loses a copy a live record names —
	/// `docs/family_services.md` calls the state "a cache miss, not a
	/// loss" — and `release_blob`'s unlink then finds nothing.
	#[tokio::test]
	async fn a_delete_of_an_already_evicted_blob_is_still_a_delete() {
		crate::test_env::init();
		crate::test_env::own_home();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 53, false);
		let b3 = db.rlock().get(id).unwrap().rlock().meta.b3().unwrap();
		assert!(blobs::path(&b3).exists(), "the bytes start out here");
		// The designed absence: the store's copy went while the record stayed
		fs::remove_file(blobs::path(&b3)).unwrap();
		assert!(!blobs::path(&b3).exists());

		let (tx, _rx) = tokio::sync::broadcast::channel(4);
		let deleted = media_delete(
			Path(id),
			test_ip(),
			Extension(user("alice")),
			State(db.clone()),
			State(tx),
			State(None),
		)
		.await;
		assert!(
			deleted.is_ok(),
			"the delete happened; it must not answer a server fault"
		);
		assert!(db.rlock().get(id).is_none(), "and the record is gone");
	}

	/// **S2's materialize arm, at the door.** The record names a sealed
	/// original and this box's store hasn't got it — a wiped folder, a
	/// restore half-run — but the pool still holds the manifest: the read
	/// reassembles it through the pool's own restore path and serves it,
	/// byte for byte.
	#[tokio::test]
	async fn an_original_the_store_lost_materializes_from_the_pool() {
		crate::test_env::init();
		crate::test_env::own_home();
		let dir = crate::test_env::TmpDir::new("kurji", "materialize_read");
		let pool: &'static Pool = Box::leak(Box::new(
			Pool::open_at(
				dir.join("pool"),
				&dir.join("keys/family.k"),
				&dir.join("keys/node.k"),
			)
			.unwrap(),
		));
		let data: Vec<u8> = vec![9, 8, 7, 6, 5, 4];
		let b3 = FileMeta::from(&data).b3().unwrap();
		// Sealed first, so the manifest is the record's by the time it exists
		let spool = media_folder().join("pool_spool.part");
		fs::write(&spool, &data).unwrap();
		let (address, _) = blobs::seal_spool(pool, &spool).unwrap();
		fs::remove_file(&spool).unwrap();

		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let mut meta = FileMeta::from(&data);
		meta._type = "image/png".into();
		meta.set_pool(address);
		let media = db.wlock().add(
			Media {
				id: 81u64.into(),
				meta,
				..Default::default()
			},
			"alice".into(),
		);
		let id = media.rlock().id;
		// The store's copy never landed, or a wipe took it: the door has the
		// pool, and only the pool.
		assert!(!blobs::path(&b3).exists());

		let r = get_with(
			&db,
			Some(pool),
			id,
			"alice",
			MediaQuery {
				raw: Some("true".into()),
				..Default::default()
			},
			&format!("/kurji/{id}?raw=true"),
		)
		.await;
		assert_eq!(r.status(), StatusCode::OK);
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		assert_eq!(&body[..], &data[..], "the pool's bytes, byte for byte");
		assert!(
			blobs::path(&b3).exists(),
			"and the store holds them now — the next read is today's path"
		);
		let leaf = blobs::path(&b3);
		assert!(
			!std::fs::read_dir(leaf.parent().unwrap())
				.unwrap()
				.any(|e| { e.unwrap().file_name().to_string_lossy().ends_with(".part") }),
			"the restore's temp was renamed, not left beside the blob"
		);
	}

	/// **D2's other direction, at the door.** The store's copy is *there*
	/// and wrong — bit-rot under a content-addressed name — and nobody ever
	/// compared, so it passed: a read served bytes that don't answer to the
	/// record's blake3 and the record never learned.
	///
	/// The read that moves those bytes is held to their name for free
	/// ([`blobs::Checking`]: the hash rides bytes already on their way out,
	/// no second pass over the file), and a mismatch is answered exactly as
	/// a *missing* blob is: named and counted (`media_missing`), the rotted
	/// file removed — which is what lets the repair run at all, since
	/// [`blobs::materialize`] returns early on a path that exists — and the
	/// record's next read re-materializes the sealed manifest, byte for
	/// byte.
	#[tokio::test]
	async fn a_rotted_original_is_caught_by_the_read_that_moves_it() {
		crate::test_env::init();
		crate::test_env::own_home();
		let since = common::test_env::own_home_since();
		let dir = crate::test_env::TmpDir::new("kurji", "rot_read");
		let pool: &'static Pool = Box::leak(Box::new(
			Pool::open_at(
				dir.join("pool"),
				&dir.join("keys/family.k"),
				&dir.join("keys/node.k"),
			)
			.unwrap(),
		));
		let data: Vec<u8> = vec![3, 1, 4, 1, 5, 9, 2, 6];
		let b3 = FileMeta::from(&data).b3().unwrap();
		let spool = media_folder().join("rot_spool.part");
		fs::write(&spool, &data).unwrap();
		let (address, _) = blobs::seal_spool(pool, &spool).unwrap();
		fs::remove_file(&spool).unwrap();

		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let mut meta = FileMeta::from(&data);
		meta._type = "application/octet-stream".into();
		meta.set_pool(address);
		let id = db
			.wlock()
			.add(
				Media {
					id: 91u64.into(),
					meta,
					..Default::default()
				},
				"alice".into(),
			)
			.rlock()
			.id;
		let blob = blobs::path(&b3);
		fs::create_dir_all(blob.parent().unwrap()).unwrap();
		fs::write(&blob, &data).unwrap();

		async fn read(
			db: &LockedAtomic<DB>,
			pool: Option<&'static Pool>,
			id: MediaId,
		) -> Response {
			get_with(
				db,
				pool,
				id,
				"alice",
				MediaQuery {
					raw: Some("true".into()),
					..Default::default()
				},
				&format!("/kurji/{id}?raw=true"),
			)
			.await
		}
		async fn body_of(r: Response) -> Vec<u8> {
			axum::body::to_bytes(r.into_body(), usize::MAX)
				.await
				.unwrap()
				.to_vec()
		}

		// A good copy passes: served whole, left alone, counted as nothing
		let r = read(&db, Some(pool), id).await;
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(body_of(r).await, data, "the bytes the record names");
		assert!(blob.exists(), "a good blob passes untouched");
		assert!(
			common::test_env::node_logged_since("media_missing", since).is_empty(),
			"and is not counted as missing"
		);

		// Bit-rot: the same length, one byte different — no stat can see it
		let mut rotted = data.clone();
		rotted[2] ^= 0x80;
		fs::write(&blob, &rotted).unwrap();

		// The read that moves the bytes is the one that catches it. The
		// answer already on the wire can't be recalled; the store's copy is
		// condemned by the time the body ends
		let r = read(&db, Some(pool), id).await;
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(body_of(r).await, rotted, "what was there went out");
		assert!(!blob.exists(), "…and the copy that lied is gone");
		let rows = common::test_env::node_logged_since("media_missing", since);
		assert!(
			rows.iter().any(|r| r[0] == 1 && r[1] == 1),
			"one blob looked at, one that wasn't there: {rows:?}"
		);

		// Answered as missing, and recoverable: no store copy, so the pool
		// re-materializes the record's sealed manifest — the real bytes
		let r = read(&db, Some(pool), id).await;
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(body_of(r).await, data, "the pool's bytes, byte for byte");
		assert_eq!(fs::read(&blob).unwrap(), data, "the store holds them again");
	}

	/// The absent case stays what it always was: no local bytes, no pool
	/// manifest, no record that can serve — a 404 with the open's own
	/// sentence, and no `Location`.
	#[tokio::test]
	async fn an_original_nobody_can_serve_is_still_the_honest_404() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 82, false);
		let path = db.rlock().original_path(id);
		fs::remove_file(&path).unwrap();

		let r = get(&db, id, "alice", MediaQuery {
			raw: Some("true".into()),
			..Default::default()
		})
		.await;
		assert_eq!(r.status(), StatusCode::NOT_FOUND);
		assert!(
			r.headers().get(header::LOCATION).is_none(),
			"no 307 to nobody"
		);
	}

	/// MEDIA-1b: bytes land while the store already holds them (another
	/// record's), their last tenant deletes them before the newcomer's
	/// record exists, and the newcomer's add finds no row and births a
	/// fresh record. Its bytes must still be there to serve: the door
	/// settles its kept temp under the index lock, which puts it back in
	/// the store when the blob went meanwhile.
	#[tokio::test]
	async fn a_record_born_after_its_bytes_last_tenant_left_still_serves_them() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let a = seed(&db, 71, false);
		let data = vec![71u8, 1, 2, 3]; // what `seed` wrote
		let b3 = FileMeta::from(&data).b3().unwrap();

		// B's door lands the same bytes: the store has them (A's), the temp stays
		let temp = media_folder().join("b_door.part");
		fs::write(&temp, &data).unwrap();
		let landing = blobs::land(&temp, &b3).unwrap();

		// A's last owner deletes, through the door: record and bytes go
		let (tx, _rx) = tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(4);
		let deleted = media_delete(
			Path(a),
			test_ip(),
			Extension(user("alice")),
			State(db.clone()),
			State(tx),
			State(None),
		)
		.await;
		assert!(deleted.is_ok());
		assert!(!blobs::path(&b3).exists(), "the last tenant took the file");

		// B's door, under one guard: the record, then the store's last word
		let b = {
			let mut db = db.wlock();
			let mut meta = FileMeta::from(&data);
			meta._type = "image/png".into();
			let b = db
				.add(
					Media {
						id: 72u64.into(),
						meta,
						..Default::default()
					},
					"bob".into(),
				)
				.rlock()
				.id;
			assert!(blobs::settle(&landing).unwrap(), "the temp stepped in");
			b
		};
		let r = get(&db, b, "bob", MediaQuery {
			raw: Some("true".into()),
			..Default::default()
		})
		.await;
		assert_eq!(r.status(), StatusCode::OK);
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		assert_eq!(&body[..], &data[..], "readable, byte for byte");
		assert!(!temp.exists());
	}

	/// MEDIA-6's other half: a seek that fails on the serve path is an
	/// answer, not a panic that kills the connection's task. A named pipe
	/// is the one file a rewind can't do.
	#[tokio::test]
	async fn a_rewind_that_fails_is_an_answer_not_a_dead_task() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 61, false);
		let path = db.rlock().original_path(id);
		crate::test_env::mkfifo(&path);
		// Both ends at once never block (Linux); a writer present lets the
		// handler's own open through, and the bytes give its sniff a read
		let mut keeper = fs::OpenOptions::new()
			.read(true)
			.write(true)
			.open(&path)
			.unwrap();
		std::io::Write::write_all(&mut keeper, b"not a seekable thing").unwrap();

		let r = get(&db, id, "alice", MediaQuery {
			raw: Some("true".into()),
			..Default::default()
		})
		.await;
		assert_eq!(r.status(), StatusCode::INTERNAL_SERVER_ERROR);
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		assert!(
			String::from_utf8_lossy(&body).contains("Read error"),
			"{body:?}"
		);
		drop(keeper);
		fs::remove_file(&path).ok();
	}

	/// An upload records the bytes it moved — the fact that un-deads the
	/// bytes column. Drives the real handler, then reads the record back.
	#[tokio::test]
	async fn upload_logs_id_and_bytes() {
		crate::test_env::init();
		let since = common::test_env::own_home_since();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let (tx_resource, _rx) =
			tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(4);
		let data = b"not a real png, but it has a size".to_vec();

		let posted = media_post(
			State(db.clone()),
			State(tx_resource),
			State(None),
			Extension(user("alice")),
			test_ip(),
			HeaderMap::new(),
			Body::from(data.clone()),
		)
		.await;
		assert!(posted.is_ok(), "the upload should be accepted");

		let records = common::test_env::logged_since("media_post", since);
		let v = records
			.iter()
			.find(|r| r.user.as_deref() == Some("alice"))
			.expect("the upload should have logged a media_post record");
		assert_eq!(v.bytes, Some(data.len() as u64), "bytes moved");
		assert!(v.id.is_some(), "the id it was stored under");
	}

	/// **An uploader may date its own file** (the owner's report, 2026-10-04:
	/// *i opened it in the viewer but it says that no date was set*). A picture
	/// tavla generated has no EXIF and a name no pattern can read, so the maker
	/// says when it made it — `X-Taken`, at the person's own rung — and a value
	/// nobody could believe falls back to the ladder instead of failing.
	#[tokio::test]
	async fn upload_takes_the_uploaders_word_for_the_date() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let (tx_resource, _rx) =
			tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(4);

		// What the door answered: the record as its uploader sees it.
		let post = |headers: HeaderMap, bytes: &'static [u8]| {
			let db = db.clone();
			let tx = tx_resource.clone();
			async move {
				let response = media_post(
					State(db),
					State(tx),
					State(None),
					Extension(user("image_maker")),
					test_ip(),
					headers,
					Body::from(bytes),
				)
				.await
				// The error half is an `impl IntoResponse` with no `Debug`, so
				// `expect` cannot be asked of it
				.unwrap_or_else(|_| panic!("the upload should be accepted"));
				let body = axum::body::to_bytes(response.into_response().into_body(), usize::MAX)
					.await
					.unwrap();
				serde_json::from_slice::<serde_json::Value>(&body).expect("the record")
			}
		};

		// The maker's word, in seconds since epoch: rung 0, the person's own.
		let mut headers = HeaderMap::new();
		headers.insert("x-taken", "1791072016".parse().unwrap());
		let media = post(headers, b"tavla_abcd_1.png").await;
		assert_eq!(media["taken"]["ts"], 1_791_072_016_i64);
		assert_eq!(media["taken"]["confidence"], "told");

		// A date nobody could believe is no date at all — and no refusal either:
		// the ladder runs as it did before there was a header.
		let mut headers = HeaderMap::new();
		headers.insert("x-taken", "86400".parse().unwrap());
		let media = post(headers, b"tavla_abcd_2.png").await;
		assert!(
			media.get("taken").is_none(),
			"1970 is not a capture date: {media}"
		);
	}

	/// **A picture the box files on a member's behalf is on that member's
	/// wall** — the invariant the owner's eleven were reported missing by
	/// (`docs/tavla.md`, the generated picture).
	///
	/// The call is `slepau/tavla/src/tools/kurji.rs::keep`'s own: the asker's
	/// `auth` cookie, a `Content-Disposition` naming `tavla_<promptid>_<n>.png`,
	/// `X-Taken` carrying the maker's moment, and `x-real-ip: 127.0.0.1`
	/// because the chain is local and tavla speaks for itself. Nothing here
	/// is a browser's: the POST is the box's, which is exactly why the door's
	/// own test has to make it.
	///
	/// **Three facts are what a wall reads, and this asserts all three.**
	/// The record is `owner`'s (`is_owner` — the facts pages are owner-scoped,
	/// so somebody else's record is not on their wall however fresh the read);
	/// it is not still crossing (`Media::still_arriving` — a nameless ingest
	/// is counted and in no view, invisible **even after a reload**); and the
	/// row that `GET /facts/mine` hands the room carries the name, the kind,
	/// the counter and the told date the grid draws. A picture that fails any
	/// of them is a picture in the chat and nothing on the wall.
	#[tokio::test]
	async fn a_picture_filed_for_a_member_is_on_that_members_wall() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let (tx_resource, _rx) =
			tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(4);

		// Exactly what `keep` sends (`tools/kurji.rs`), header for header.
		let mut headers = HeaderMap::new();
		headers.insert(
			header::CONTENT_DISPOSITION,
			"attachment; filename=\"tavla_3dc2595f-05c9-456d-b3a9-3f282f8d68df_1.png\""
				.parse()
				.unwrap(),
		);
		headers.insert("x-taken", "1791072016".parse().unwrap());
		headers.insert("x-real-ip", "127.0.0.1".parse().unwrap());
		let posted = media_post(
			State(db.clone()),
			State(tx_resource),
			State(None),
			Extension(user("rubend")),
			test_ip(),
			headers,
			Body::from(vec![9u8, 8, 7, 6, 5]),
		)
		.await
		.unwrap_or_else(|_| panic!("the tool's own call is accepted"));
		let body = axum::body::to_bytes(posted.into_response().into_body(), usize::MAX)
			.await
			.unwrap();
		let record: serde_json::Value = serde_json::from_slice(&body).expect("the record");
		let id: MediaId = record["id"].as_str().unwrap().parse().unwrap();

		// (1) theirs: the facts door answers about one owner's records only.
		let db = db.rlock();
		assert!(
			db.is_owner(id, "rubend"),
			"a picture the box made for a member is that member's record"
		);
		// (2) not crossing: a made picture carries its name at the door, so it
		// is a member of every view from the second it lands.
		assert!(
			!db.get(id).unwrap().rlock().still_arriving(),
			"a made picture is never a nameless ingest"
		);
		// (3) on the page the room draws from, with the facts the grid reads.
		let page = db.facts_mine_page("rubend", None, 10_000);
		let row = page
			.rows
			.iter()
			.find(|row| row.id == id)
			.unwrap_or_else(|| panic!("the wall's own page holds it: {:?}", page.rows));
		assert_eq!(row.name, "tavla_3dc2595f-05c9-456d-b3a9-3f282f8d68df_1.png");
		assert_eq!(row.kind, "image", "a picture, in the room's own word");
		assert_eq!(row.arrival.as_ref().map(|a| a.how), Some(Arrived::Drop));
		assert!(
			row.counted,
			"on the counter, which is the gallery's own fact"
		);
		assert_eq!(
			row.taken.as_ref().map(|t| (t.ts, t.confidence)),
			Some((1_791_072_016, taken::Confidence::Told)),
			"the maker's moment, at the person's own rung"
		);
		assert_eq!(
			page.arriving,
			Some(0),
			"and nothing about it is still crossing"
		);
		// …and it is on *that* member's wall, not the household's: another
		// member's page is not a view of these records.
		assert!(
			db.facts_mine_page("someone_else", None, 10_000)
				.rows
				.iter()
				.all(|row| row.id != id),
			"one member's wall never lists another's made pictures"
		);
	}

	/// The other half of the bytes column: a download records what it
	/// actually handed over. Its own reader, because the test log is one
	/// folder for the whole binary and "who read it" is what tells this
	/// test's records from another's.
	#[tokio::test]
	async fn download_logs_the_bytes_it_moved() {
		crate::test_env::init();
		let since = common::test_env::own_home_since();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 45, false); // 4 bytes on disk

		let r = get(&db, id, "bytes_reader", MediaQuery {
			raw: Some("true".into()),
			..Default::default()
		})
		.await;
		assert_eq!(r.status(), StatusCode::OK);

		// …and a range moved its slice, not the file.
		let (task_tx, _task_rx) = tokio::sync::mpsc::channel(1);
		let r = media_get(MediaGet {
			id,
			range: Some(TypedHeader(headers::Range::bytes(1..3).unwrap())),
			ip: test_ip(),
			request_headers: HeaderMap::new(),
			query: MediaQuery::default(),
			uri: "/kurji/1".parse().unwrap(),
			user_claims: user("bytes_reader"),
			db: db.clone(),
			pool: None,
			task_tx,
		})
		.await
		.map(IntoResponse::into_response)
		.unwrap_or_else(|e| e);
		assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);

		let bytes: Vec<_> = common::test_env::logged_since("media_get", since)
			.into_iter()
			.filter(|r| r.user.as_deref() == Some("bytes_reader"))
			.map(|r| r.bytes)
			.collect();
		assert_eq!(bytes, vec![Some(4), Some(2)], "bytes moved, in order");
	}

	/// An upload lands in the content-addressed store: fanout path, the
	/// full hash on the record, nothing flat in [`crate::media_folder`].
	#[tokio::test]
	async fn upload_lands_in_the_blob_store() {
		crate::test_env::init();
		crate::test_env::own_home();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let (tx_resource, _rx) =
			tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(4);
		let data = b"blob store landing".to_vec();

		// A folder drop stamps the drop and the folder the file sat in
		let mut headers = HeaderMap::new();
		headers.insert("x-batch", "drop_1".parse().unwrap());
		headers.insert("x-path", "Photos%202019/june".parse().unwrap());
		let posted = media_post(
			State(db.clone()),
			State(tx_resource),
			State(None),
			// Not "alice": the test log is one folder for the whole binary,
			// and her upload tests count bytes by user
			Extension(user("blob_lander")),
			test_ip(),
			headers,
			Body::from(data.clone()),
		)
		.await;
		assert!(posted.is_ok(), "the upload should be accepted");
		let media = db.rlock().get_all("blob_lander").pop().map(Media::from);
		let media = media.expect("the upload made alice a record");
		let arrival = media.arrival.as_ref().expect("a drop is stamped");
		assert_eq!(arrival.how, crate::db::Arrived::Drop);
		assert_eq!(arrival.batch, "drop_1");
		assert_eq!(arrival.path, "Photos 2019/june");

		let b3 = media.meta.b3().expect("records carry the full hash now");
		assert_eq!(b3, BlobHash::from(blake3::hash(&data)));
		let blob = blobs::path(&b3);
		assert_eq!(
			fs::read(&blob).unwrap(),
			data,
			"the bytes landed in the fanout"
		);
		assert_eq!(media.original_path(), blob);
		assert!(
			!media_folder().join(media.id.to_quint()).exists(),
			"nothing lands flat anymore"
		);
	}

	/// The drop's own plan: the browser announces its batch's whole on every
	/// file it sends (`X-Batch-Files`/`X-Batch-Bytes` beside `X-Batch`,
	/// `web/common/stores/media.ts`), and the drop door keeps it with the run
	/// exactly the way the four ingest doors do ([`crate::ingest::note_run`])
	/// — first sight wins, absence stays absence. A drop's run row then draws
	/// `files / plan_files` like a daemon run's; a drop that cannot say keeps
	/// no denominator, never a zero (owner's report, 2026-09-23: the card
	/// read `0 / 2` for three files).
	#[tokio::test]
	async fn a_drop_keeps_the_plan_its_headers_announced() {
		crate::test_env::init();
		crate::test_env::own_home();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let (tx_resource, _rx) =
			tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(4);

		// The drop's whole rides every one of its files; one of them lands here
		let mut headers = HeaderMap::new();
		headers.insert("x-batch", "drop_t7_plan01".parse().unwrap());
		headers.insert("x-batch-files", "3".parse().unwrap());
		headers.insert("x-batch-bytes", "30".parse().unwrap());
		let posted = media_post(
			State(db.clone()),
			State(tx_resource.clone()),
			State(None),
			Extension(user("drop_planner")),
			test_ip(),
			headers,
			Body::from(b"planned bytes".to_vec()),
		)
		.await;
		assert!(posted.is_ok(), "the upload should be accepted");

		// A second drop whose caller could not say: a run, with no numbers
		let mut headers = HeaderMap::new();
		headers.insert("x-batch", "drop_t7_plan02".parse().unwrap());
		let posted = media_post(
			State(db.clone()),
			State(tx_resource.clone()),
			State(None),
			Extension(user("drop_planner")),
			test_ip(),
			headers,
			Body::from(b"unannounced bytes".to_vec()),
		)
		.await;
		assert!(posted.is_ok(), "the upload should be accepted");

		// …and a third whose numbers were zero: not a plan either
		let mut headers = HeaderMap::new();
		headers.insert("x-batch", "drop_t7_plan03".parse().unwrap());
		headers.insert("x-batch-files", "0".parse().unwrap());
		headers.insert("x-batch-bytes", "0".parse().unwrap());
		let posted = media_post(
			State(db.clone()),
			State(tx_resource),
			State(None),
			Extension(user("drop_planner")),
			test_ip(),
			headers,
			Body::from(b"zero bytes".to_vec()),
		)
		.await;
		assert!(posted.is_ok(), "the upload should be accepted");

		let runs = db.rlock().runs_page("drop_planner").runs;
		let planned = runs
			.iter()
			.find(|r| r.run == "drop_t7_plan01")
			.expect("the announced drop is a run");
		assert_eq!(
			(planned.plan_files, planned.plan_bytes),
			(Some(3), Some(30)),
			"the drop's plan rides the run row"
		);
		let mute = runs
			.iter()
			.find(|r| r.run == "drop_t7_plan02")
			.expect("a batch with no numbers is still a run");
		assert!(
			mute.plan_files.is_none() && mute.plan_bytes.is_none(),
			"a caller that could not say keeps no denominator"
		);
		let zero = runs
			.iter()
			.find(|r| r.run == "drop_t7_plan03")
			.expect("a zero-headed batch is still a run");
		assert!(
			zero.plan_files.is_none() && zero.plan_bytes.is_none(),
			"a zero plan is not a plan — never a made-up denominator"
		);
	}

	/// A drop is a person's act, and the tile it becomes asks this record's own
	/// policy rungs (`INITIAL_VERSIONS`: for an image, the thumb door's own
	/// `type=image/webp&max=125_2` — what an attic cell asks — beside the tile's
	/// `…&max=500_2`, the retina srcset's `…&max=1000_2` and the stage's
	/// `type=image/webp&max=2000_2`) — so the drop door queues exactly those, at
	/// background priority, instead of making the fresh tile wait out a cold
	/// derive. Bulk ingest still mints nothing on its own (`docs/kurji.md`,
	/// seam 1): that is the tree's door (`ingest::blobs`), not the hand's.
	#[tokio::test]
	async fn an_upload_queues_its_own_policy_rungs() {
		crate::test_env::init();
		crate::test_env::own_home();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let (tx_resource, _rx) =
			tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(4);
		// A real png, bigger than every policy rung (`max=2000_2` is 2000²
		// *pixels*, so 2600×2000 asks for all three builds to be genuinely
		// missing — a 1×1 collapses to the original and queues one). Flat on
		// purpose: it compresses to a few KB and the policy reads dimensions
		// only.
		let img = image::DynamicImage::ImageRgb8(image::RgbImage::new(2600, 2000));
		let mut png: Vec<u8> = Vec::new();
		img
			.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
			.expect("the png encodes");
		let posted = media_post(
			State(db.clone()),
			State(tx_resource),
			State(None),
			// Not "alice": the test log is one folder for the whole binary
			Extension(user("rung_warmer")),
			test_ip(),
			HeaderMap::new(),
			Body::from(png),
		)
		.await;
		assert!(posted.is_ok(), "the upload should be accepted");
		assert_eq!(
			db.rlock().tasks_len(),
			4,
			"the image policy's own four rungs, queued at the door — nothing else"
		);
	}

	/// Every `.part` in [`crate::media_folder`] whose bytes start with `mark` —
	/// the only way to tell this test's spool from a parallel test's, since
	/// the folder is one for the whole binary and the name is a minted id.
	fn spools_of(mark: &[u8]) -> Vec<std::path::PathBuf> {
		fs::read_dir(media_folder())
			.expect("the media folder is there")
			.filter_map(|e| e.ok())
			.map(|e| e.path())
			.filter(|p| p.extension().and_then(|x| x.to_str()) == Some("part"))
			.filter(|p| fs::read(p).is_ok_and(|b| b.starts_with(mark)))
			.collect()
	}

	/// R3: a client that goes away mid-upload leaves nothing behind. Its
	/// future is dropped where it stands — no error path runs, no line
	/// after the `await` executes — so only a drop-guard can take the
	/// spool with it. Up to a whole 200 MB body used to sit in
	/// [`crate::media_folder`] until the next boot's `clean_parts`.
	#[tokio::test]
	async fn an_aborted_upload_leaves_no_part_behind() {
		crate::test_env::init();
		crate::test_env::own_home();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let (tx_resource, _rx) =
			tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(4);
		// One chunk, then a body that never says another word: a connection
		// nobody is on the other end of anymore
		const MARK: &[u8] = b"half an upload, then silence";
		let body = Body::from_stream(
			futures::stream::once(async { Ok::<_, std::io::Error>(MARK.to_vec()) })
				.chain(futures::stream::pending::<Result<Vec<u8>, std::io::Error>>()),
		);
		let uploading = tokio::spawn(media_post(
			State(db.clone()),
			State(tx_resource),
			State(None),
			Extension(user("aborter")),
			test_ip(),
			HeaderMap::new(),
			body,
		));

		// The spool is really on disk first — otherwise this would pass on a
		// handler that never wrote a byte
		let mut spooled = spools_of(MARK);
		for _ in 0..200 {
			if !spooled.is_empty() {
				break;
			}
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
			spooled = spools_of(MARK);
		}
		assert_eq!(spooled.len(), 1, "the body's first chunk is spooled");
		assert!(
			!uploading.is_finished(),
			"…and the upload is still waiting on the rest of it"
		);

		// The client hangs up
		uploading.abort();
		assert!(uploading.await.is_err(), "the handler was dropped mid-body");

		assert!(
			spools_of(MARK).is_empty(),
			"a dropped upload leaves no spool behind: {spooled:?}"
		);
		assert!(
			db.rlock().get_all("aborter").is_empty(),
			"and no record either"
		);
	}

	/// **A body exactly at the cap is admitted** — the door's mid-stream check is
	/// the same number nginx's `max_body = "200M"` admits. It used to refuse a
	/// body exactly at it with `413 Body > 200 MB` for a body that was *not* over
	/// the limit; `>` is the fix, and this upload is the cell.
	#[tokio::test]
	async fn an_upload_at_exactly_the_cap_is_admitted() {
		crate::test_env::init();
		crate::test_env::own_home();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let (tx_resource, _rx) =
			tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(4);

		// A stream, not one 200 MiB Vec: the door reads it the way nginx would.
		const MB: usize = 1024 * 1024;
		let chunks = MAX_ALLOWED_MEDIA_SIZE as usize / MB;
		let body = Body::from_stream(futures::stream::iter(
			(0..chunks).map(|_| Ok::<_, std::io::Error>(vec![0u8; MB])),
		));
		let posted = media_post(
			State(db.clone()),
			State(tx_resource),
			State(None),
			Extension(user("capped")),
			test_ip(),
			HeaderMap::new(),
			body,
		)
		.await;
		assert!(posted.is_ok(), "a body exactly at the cap is not over it");
		let response = posted.ok().unwrap().into_response();
		let body = axum::body::to_bytes(response.into_body(), usize::MAX)
			.await
			.unwrap();
		let media: serde_json::Value = serde_json::from_slice(&body).unwrap();

		// The 200 MiB original is this test's, not the suite's to keep.
		let b3: BlobHash = media["meta"]["b3"]
			.as_str()
			.expect("the record names its bytes")
			.parse()
			.expect("a blake3 hex");
		fs::remove_file(blobs::path(&b3)).ok();
	}

	/// D2: the bytes a dedup join is holding are the ones that heal a
	/// record whose blob went missing. Throwing them away was destroying
	/// the only copy in the building — and nothing else ever re-sends
	/// them, because `have` answers from the index.
	#[tokio::test]
	async fn a_reupload_heals_a_record_whose_blob_went_missing() {
		crate::test_env::init();
		crate::test_env::own_home();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let (tx_resource, _rx) =
			tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(4);
		let data = b"bytes a record still claims".to_vec();
		let post = |body: Vec<u8>| {
			media_post(
				State(db.clone()),
				State(tx_resource.clone()),
				State(None),
				Extension(user("healer")),
				test_ip(),
				HeaderMap::new(),
				Body::from(body),
			)
		};

		assert!(post(data.clone()).await.is_ok(), "the first upload lands");
		let b3 = BlobHash::from(blake3::hash(&data));
		let blob = blobs::path(&b3);
		assert!(blob.exists(), "…in the store");

		// The store loses them: a wiped folder, a half-run restore. The
		// record still says they're held.
		fs::remove_file(&blob).unwrap();

		assert!(
			post(data.clone()).await.is_ok(),
			"the same bytes arrive again"
		);
		assert_eq!(
			fs::read(&blob).ok(),
			Some(data.clone()),
			"the re-upload put the bytes back where the record says they are"
		);
		assert!(spools_of(&data).is_empty(), "and left no spool behind");
		assert_eq!(
			db.rlock().get_all("healer").len(),
			1,
			"the join is still a join — one record, not two"
		);
	}

	/// P15: the row already knows what the file is — the encoder that
	/// wrote the artifact said so, and the upload's probe said so for an
	/// original — so the door answers with that and not with a guess at
	/// the first 64 bytes. The X-Accel half of the same fix skips the open
	/// entirely; this is the half that shows without nginx.
	#[tokio::test]
	async fn the_rows_own_type_beats_a_sniff_of_the_first_bytes() {
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		// Four bytes `infer` can make nothing of, on a record that says png
		let id = seed(&db, 62, false);

		// A request the original already satisfies: served as-is, off the row
		let r = get(&db, id, "alice", version("type=image/png")).await;
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(
			r.headers().get(header::CONTENT_TYPE).unwrap(),
			"image/png",
			"the row's word, not the sniff's `text/plain`"
		);
	}

	/// A version that can never exist is a *request* error, and the sentence
	/// is the whole answer — "Can't turn 'image/png' into 'video/mp4'." tells
	/// a person what to ask for instead; a bare 404 tells them nothing.
	///
	/// The read-only resolve is what the door asks now
	/// (`DB::resolve_version_read`), so the refusal has to survive that
	/// shape — it used to be flattened into "not found" and re-resolved on
	/// the error path to get the words back, with nothing pinning either.
	#[tokio::test]
	async fn a_refusal_keeps_its_sentence_through_the_read_only_door() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 63, false);
		let queued = db.rlock().tasks_len();

		let r = get(&db, id, "alice", version("type=video/mp4")).await;
		assert_eq!(
			r.status(),
			StatusCode::BAD_REQUEST,
			"an impossible version is the URL's fault, not the server's"
		);
		let why = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		assert_eq!(
			String::from_utf8_lossy(&why),
			"Can't turn 'image/png' into 'video/mp4'."
		);
		assert_eq!(
			db.rlock().tasks_len(),
			queued,
			"nothing to build, so nothing queued"
		);
	}

	/// X-Accel URIs carry the file's path under its root — the fanout's
	/// subdirs included — and refuse anything not shaped like our names.
	#[test]
	fn accel_uris_carry_the_fanout_subpath() {
		crate::test_env::init();
		let b3 = BlobHash::from(blake3::hash(b"accel"));
		let hex = b3.hex();
		assert_eq!(
			accel_uri_with("/_media/", &blobs::path(&b3)),
			Some(format!(
				"/_media/original/blobs/{}/{}/{hex}",
				&hex[0..2],
				&hex[2..4]
			))
		);
		// Cache artifacts stay flat under their own root
		let artifact = cache_folder().join("movog_dadab");
		assert_eq!(
			accel_uri_with("/_media/", &artifact),
			Some("/_media/cache/movog_dadab".into())
		);
		// A name we can't vouch for streams instead
		let part = media_folder().join("babab_dabab.part");
		assert_eq!(accel_uri_with("/_media/", &part), None);
		// Outside both roots: never
		assert_eq!(
			accel_uri_with("/_media/", std::path::Path::new("/etc/passwd")),
			None
		);
	}

	#[test]
	fn filename_from_disposition_reads_both_forms() {
		// RFC 5987 extended form: unicode + space
		let cd = "attachment; filename*=UTF-8''Caf%C3%A9%20Photo.jpg";
		assert_eq!(filename_from_disposition(cd), Some("Café Photo.jpg".into()));
		// Legacy ASCII form
		assert_eq!(
			filename_from_disposition("attachment; filename=\"notes.txt\""),
			Some("notes.txt".into()),
		);
		// Extended wins over legacy
		assert_eq!(
			filename_from_disposition("attachment; filename=\"x\"; filename*=UTF-8''y.txt"),
			Some("y.txt".into()),
		);
		// Nothing useful
		assert_eq!(filename_from_disposition("attachment"), None);
	}

	#[test]
	fn sanitize_strips_paths_and_controls_keeps_unicode() {
		assert_eq!(sanitize_filename("../etc/passwd"), "passwd");
		assert_eq!(sanitize_filename("a\\b\\c.txt"), "c.txt");
		// control chars dropped, unicode + extension kept
		assert_eq!(sanitize_filename("Café\tPhoto.jpg"), "CaféPhoto.jpg");
		// capped length
		let long = "a".repeat(300);
		assert_eq!(sanitize_filename(&long).len(), 200);
		// whitespace-only stays empty
		assert_eq!(sanitize_filename("   "), "");
	}

	#[tokio::test]
	async fn unshared_media_refuses_a_logged_out_request() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 40, false);

		assert_eq!(
			get(&db, id, "public", Default::default()).await.status(),
			StatusCode::NOT_FOUND,
			"an id is not a credential"
		);
		// `raw` isn't a way around it either
		assert_eq!(
			get(&db, id, "public", MediaQuery {
				raw: Some("true".into()),
				..Default::default()
			})
			.await
			.status(),
			StatusCode::NOT_FOUND
		);
		// The owner reads it exactly as before
		assert_eq!(
			get(&db, id, "alice", Default::default()).await.status(),
			StatusCode::OK
		);
	}

	#[tokio::test]
	async fn shared_media_serves_bytes_without_scheduling_work() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 41, true);
		let key = VersionString::from("type=image/webp");

		// Nothing pre-warms at upload anymore; a public read must not add
		// work either — the baseline is zero either way
		let queued = db.rlock().tasks_len();

		// The **bare** URL — "this record, at its default" — is a stand-in:
		// 200, provisional, and one body (the original) for as long as the
		// share lives, which is what a link's viewer holds
		let r = get(&db, id, "public", MediaQuery::default()).await;
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(
			r.headers().get(header::CACHE_CONTROL).unwrap(),
			"no-store",
			"a stand-in must never be reusable — not even by the in-document memory cache"
		);
		assert_eq!(
			db.rlock().tasks_len(),
			queued,
			"public traffic never schedules planner work"
		);

		// A **definite** key that isn't built is refused, not stood in for:
		// the tier cannot build it, and the original under a version URL is
		// the body that changes as builds land
		let r = get(&db, id, "public", version("type=image/webp")).await;
		assert_eq!(r.status(), StatusCode::NOT_FOUND);
		assert_eq!(db.rlock().tasks_len(), queued);

		// Now the artifact exists: the public gets the real thing, immutably
		let _ref = VersionReference::from((id, key.clone()));
		let path = _ref.path_out();
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(&path, b"RIFF____WEBPVP8 ").unwrap();
		db.rlock()
			.get(id)
			.unwrap()
			.wlock()
			.versions
			.insert(key, <_>::default());

		let r = get(&db, id, "public", version("type=image/webp")).await;
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(
			r.headers().get(header::CACHE_CONTROL).unwrap(),
			"public, max-age=31536000, immutable"
		);
		assert_eq!(db.rlock().tasks_len(), queued);

		fs::remove_file(&path).ok();
	}

	/// **A guest's definite key is its own artifact or a refusal.** The tier
	/// keeps its contract — *originals and already built artifacts, never a
	/// conversion* — so the bare URL may still stand a rung (or the original)
	/// in: one body, which is what a share link's audio relies on. But a URL
	/// that *named* a version must not answer with the original's bytes — that
	/// body (and its `Content-Length`) changes under the URL as builds land,
	/// the media element's `NET_PARTIAL_TRANSFER`. The honest answer is a
	/// `404` that says the version isn't there yet.
	#[tokio::test]
	async fn a_guests_definite_key_is_refused_not_stood_in_for() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 43, true);

		let denied = get(&db, id, "public", version("type=image/webp")).await;
		assert_eq!(denied.status(), StatusCode::NOT_FOUND);
		let body = axum::body::to_bytes(denied.into_body(), usize::MAX)
			.await
			.unwrap();
		assert_eq!(
			String::from_utf8_lossy(&body),
			"That version hasn't been built yet.",
			"the refusal says which, not a bare NotFound"
		);

		// The bare URL answers the same record without a build, with the
		// original's own type and one body
		let bare = get(&db, id, "public", MediaQuery::default()).await;
		assert_eq!(bare.status(), StatusCode::OK);
		assert_eq!(
			bare.headers().get(header::CONTENT_TYPE).unwrap(),
			"image/png"
		);
	}

	/// A transform is the request the public could never make the planner
	/// build — and now it can't make it build *anything*, so a definite key
	/// that isn't built is the same honest `404` as any other (never the
	/// original under the transform's URL, and never a queued job).
	#[tokio::test]
	async fn a_public_transform_request_builds_nothing() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 42, true);
		let queued = db.rlock().tasks_len();

		let r = get(&db, id, "public", version("type=image/webp&crop=10x10+1+2")).await;
		assert_eq!(r.status(), StatusCode::NOT_FOUND);
		assert_eq!(db.rlock().tasks_len(), queued);
	}

	/// A recording owned by `alice`, its original on disk, and a probed
	/// length — a record a waveform door can answer about.
	fn seeded_sound(db: &LockedAtomic<DB>, id: u64, shared: bool) -> MediaId {
		crate::test_env::init();
		crate::test_env::own_home();
		let data = vec![id as u8, 9, 9, 9];
		let mut meta = FileMeta::from(&data);
		meta._type = "audio/wav".into();
		meta.probe = Some(Box::new(crate::db::probe::Probe {
			duration: Some(12.5),
			kind: crate::db::probe::SourceKind::Audio,
			..Default::default()
		}));
		let media = db.wlock().add(
			Media {
				id: id.into(),
				shared,
				name: format!("song_{id}.wav"),
				meta,
				..Default::default()
			},
			"alice".into(),
		);
		let id = media.rlock().id;
		let path = db.rlock().original_path(id);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(&path, &data).unwrap();
		id
	}

	/// Land a drawn face the way the pass does — the bytes, then the row.
	fn land_face(db: &LockedAtomic<DB>, id: MediaId) {
		let key = crate::derive::pass::peaks_key();
		let path = VersionReference::from((id, key.clone())).path_out();
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		// The seeded record's own probed length, and nothing else, decides the
		// artifact's size
		let n = crate::derive::peaks::buckets(12.5);
		fs::write(&path, vec![7u8; n]).unwrap();
		db.rlock()
			.record_derived(id, key, n as u64, "application/json");
	}

	/// One ask at the real waveform door, as `as_user`.
	async fn ask_face(db: &LockedAtomic<DB>, id: MediaId, as_user: &str) -> Response {
		let (tx, _rx) = tokio::sync::broadcast::channel(4);
		peaks(
			Path(id),
			State(crate::serve::AppState::for_test(db.clone(), tx)),
			Extension(user(as_user)),
		)
		.await
		.unwrap_or_else(|e| e)
	}

	/// The waveform door every derived door now follows:
	/// **a derived artifact follows its source's visibility** ([`may_read`]).
	///
	/// A guest reads a published record's face and nothing else — the same
	/// `404` for a private id as for one nobody holds, so an id is not a
	/// credential; a member reads any record's; and **only the owner buys a
	/// build**, so a published-but-undrawn face is "nothing there" to everybody
	/// else with no row queued (`DB::request_peaks` never called), where the
	/// owner's ask is the `202` it always was. Every shape carries the CORS
	/// header the sandboxed page needs.
	#[tokio::test]
	async fn a_face_follows_its_records_visibility_and_only_the_owner_buys_a_build() {
		crate::test_env::init();
		crate::test_env::own_home();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let shared = seeded_sound(&db, 70, true);
		let private = seeded_sound(&db, 71, false);
		let key = crate::derive::pass::peaks_key();
		let cors = |r: &Response| {
			r.headers()
				.get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
				.map(|v| v.to_str().unwrap().to_owned())
		};

		// The rule itself, stated once: a guest only what was published, a
		// member anything (this is one household)
		{
			let db = db.rlock();
			assert!(
				!may_read(&db, private, "public"),
				"an id is not a credential"
			);
			assert!(may_read(&db, shared, "public"), "published is readable");
			assert!(
				may_read(&db, private, "nadia"),
				"a member reads any record's"
			);
		}

		// A guest, private: not there, and it says so in the shape a sandboxed
		// page can read
		let r = ask_face(&db, private, "public").await;
		assert_eq!(r.status(), StatusCode::NOT_FOUND);
		assert_eq!(cors(&r).as_deref(), Some("*"), "the 404 carries CORS too");
		assert_eq!(
			String::from_utf8_lossy(
				&axum::body::to_bytes(r.into_body(), usize::MAX)
					.await
					.unwrap()
			),
			"Nothing there.",
			"not yours is not there"
		);

		// A guest, published but **not drawn**: nothing there — and no row was
		// written, so the queue is the owner's alone
		let r = ask_face(&db, shared, "public").await;
		assert_eq!(r.status(), StatusCode::NOT_FOUND);
		assert_eq!(cors(&r).as_deref(), Some("*"));
		assert!(
			!db.rlock().version_meta(shared, &key).is_some(),
			"a guest's ask queued a build: `request_peaks` was called"
		);

		// A member who is not the owner: may read, may not buy a build
		let r = ask_face(&db, shared, "nadia").await;
		assert_eq!(r.status(), StatusCode::NOT_FOUND);
		assert!(!db.rlock().version_meta(shared, &key).is_some());

		// The owner's cold ask is the queue it always was
		let r = ask_face(&db, shared, "alice").await;
		assert_eq!(r.status(), StatusCode::ACCEPTED);
		assert_eq!(cors(&r).as_deref(), Some("*"), "a `202` is readable too");
		assert!(r.headers().contains_key(header::RETRY_AFTER));
		assert!(db.rlock().version_meta(shared, &key).is_some());

		// The face lands: everybody who may read the record may read it
		land_face(&db, shared);
		for who in ["public", "nadia", "alice"] {
			let r = ask_face(&db, shared, who).await;
			assert_eq!(r.status(), StatusCode::OK, "{who} may read the drawing");
			assert_eq!(
				cors(&r).as_deref(),
				Some("*"),
				"{who} may read it cross-origin"
			);
			assert_eq!(
				r.headers().get(header::CONTENT_TYPE).unwrap(),
				"application/json"
			);
			let body: serde_json::Value = serde_json::from_slice(
				&axum::body::to_bytes(r.into_body(), usize::MAX)
					.await
					.unwrap(),
			)
			.unwrap();
			assert_eq!(body["buckets"], serde_json::json!(200), "the contract");
			assert_eq!(body["secs"], serde_json::json!(12.5), "the probed length");
			assert!(
				body.get("name").is_none(),
				"the face is the artifact's: a record's name is its facts door's"
			);
		}

		// A picture's face is itself: no waveform is owed, for anybody
		let picture = seed(&db, 72, true);
		for who in ["public", "alice"] {
			assert_eq!(
				ask_face(&db, picture, who).await.status(),
				StatusCode::NOT_FOUND,
				"an image has no waveform"
			);
		}
		assert!(!db.rlock().version_meta(picture, &key).is_some());
	}

	/// **A face of the wrong length is owed, never served.** The bucket count is
	/// not carried in the artifact's bytes — it is recomputed from the record's
	/// own probed duration ([`crate::derive::peaks::sized_for`]) — so an
	/// artifact drawn by an older rule (2000 bytes for a twelve-and-a-half
	/// second clip, whose own count is the 200 floor) is **stale**: the owner's
	/// ask re-queues it (`202`, and the row goes back to owed) and everybody
	/// else gets the same "nothing there" as a face that was never drawn. Once
	/// the pass lands the right length, all three read it again.
	#[tokio::test]
	async fn a_face_of_another_length_is_owed_never_served() {
		crate::test_env::init();
		crate::test_env::own_home();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let shared = seeded_sound(&db, 73, true);
		let key = crate::derive::pass::peaks_key();
		let want = crate::derive::peaks::buckets(12.5);
		assert_eq!(want, crate::derive::peaks::MIN_BUCKETS, "a short clip");

		// An older formula's artifact: the bytes and a row claiming them
		let path = VersionReference::from((shared, key.clone())).path_out();
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(&path, vec![7u8; 2000]).unwrap();
		db.rlock()
			.record_derived(shared, key.clone(), 2000, "application/json");

		// A member who may read the record may not read a lie about it
		let r = ask_face(&db, shared, "nadia").await;
		assert_eq!(r.status(), StatusCode::NOT_FOUND, "stale is not an answer");
		assert_eq!(cors_of(&r).as_deref(), Some("*"), "…said cross-origin");
		assert!(
			db.rlock().version_meta(shared, &key).is_some(),
			"a read never deletes the artifact: the pass owns the bytes"
		);

		// The owner's ask is the queue it always was — the row goes back to
		// owed (no bytes), so `DB::peaks_owed` hands it to the pass
		let r = ask_face(&db, shared, "alice").await;
		assert_eq!(r.status(), StatusCode::ACCEPTED, "the owner re-queues it");
		assert!(r.headers().contains_key(header::RETRY_AFTER));
		assert_eq!(
			db.rlock().version_meta(shared, &key).map(|m| m.size),
			Some(0),
			"the row *is* the queue, and a stale face is not a drawn one"
		);

		// …and the pass's own drawing is the answer everybody reads
		land_face(&db, shared);
		for who in ["public", "nadia", "alice"] {
			let r = ask_face(&db, shared, who).await;
			assert_eq!(r.status(), StatusCode::OK, "{who} reads the redrawn face");
			let body = json_of(r).await;
			assert_eq!(body["buckets"], serde_json::json!(want), "{who}: {body}");
			assert_eq!(body["secs"], serde_json::json!(12.5), "{who}: {body}");
		}
		assert_eq!(
			fs::metadata(&path).unwrap().len(),
			want as u64,
			"the file is the length its record asks for"
		);
	}

	/// One ask at the real facts door, as `as_user`.
	async fn ask_facts(db: &LockedAtomic<DB>, id: MediaId, as_user: &str) -> Response {
		facts(Path(id), State(db.clone()), Extension(user(as_user)))
			.await
			.unwrap_or_else(|e| e)
	}

	/// A response's JSON body.
	async fn json_of(r: Response) -> serde_json::Value {
		serde_json::from_slice(
			&axum::body::to_bytes(r.into_body(), usize::MAX)
				.await
				.unwrap(),
		)
		.unwrap()
	}

	/// The CORS header a sandboxed page's fetch needs, whatever the answer.
	fn cors_of(r: &Response) -> Option<String> {
		r.headers()
			.get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
			.map(|v| v.to_str().unwrap().to_owned())
	}

	/// **The facts door answers a player's necessities in one ask** — the
	/// owner's *"a door that answers the basic necessities of every media to be
	/// properly shown in any kind of player"*.
	///
	/// Pinned here: the JSON's shape and each fact for a recording with a probe,
	/// and the facts that **do not apply** (a duration for a picture, a width for
	/// a document, pages for a recording) answered `null` rather than guessed.
	#[tokio::test]
	async fn a_records_facts_are_one_answer_with_the_shape_a_player_reads() {
		crate::test_env::init();
		crate::test_env::own_home();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let sound = seeded_sound(&db, 80, false);

		let r = ask_facts(&db, sound, "alice").await;
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(
			cors_of(&r).as_deref(),
			Some("*"),
			"a sandboxed page reads it"
		);
		assert_eq!(
			r.headers().get(header::CONTENT_TYPE).unwrap(),
			"application/json"
		);
		let body = json_of(r).await;
		assert_eq!(body["id"], serde_json::json!(sound.to_string()));
		assert_eq!(
			body["name"],
			serde_json::json!("song_80.wav"),
			"the record's own filename — the string a player shows"
		);
		assert_eq!(body["kind"], serde_json::json!("audio"));
		assert_eq!(body["mime"], serde_json::json!("audio/wav"));
		assert_eq!(body["bytes"], serde_json::json!(4), "the bytes on record");
		assert_eq!(
			body["duration"],
			serde_json::json!(12.5),
			"the probe's length, seconds"
		);
		for absent in ["width", "height", "pages"] {
			assert_eq!(
				body[absent],
				serde_json::Value::Null,
				"a recording has no {absent}"
			);
		}
		assert_eq!(
			body["poster"],
			serde_json::json!(POSTER_Q),
			"the gallery's own rung, mirrored from `poster_q`"
		);
		assert_eq!(body["peaks"]["built"], serde_json::json!(false));
		assert_eq!(body["transcript"]["built"], serde_json::json!(false));
		assert_eq!(body["public"], serde_json::json!(false));
		// …and the shape is the whole of it — a field nobody reads is one the
		// client has to learn to ignore
		let mut keys: Vec<&str> = body
			.as_object()
			.unwrap()
			.keys()
			.map(String::as_str)
			.collect();
		keys.sort_unstable();
		assert_eq!(keys, [
			"bytes",
			"duration",
			"height",
			"id",
			"kind",
			"mime",
			"name",
			"pages",
			"peaks",
			"poster",
			"public",
			"transcript",
			"width",
		]);
	}

	/// Each family answers its own half: a document its pages, a picture its
	/// drawn shape, and neither borrows the other's fact.
	#[tokio::test]
	async fn a_documents_pages_and_a_pictures_shape_are_each_its_own() {
		crate::test_env::init();
		crate::test_env::own_home();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));

		// A pdf, counted by `pdfinfo` at probe time — the very fact `X-DOC-PAGES`
		// rides a document's responses with
		let doc = {
			let mut meta = FileMeta::from(&vec![1u8, 2, 3]);
			meta._type = "application/pdf".into();
			meta.probe = Some(Box::new(crate::db::probe::Probe {
				pages: Some(12),
				kind: crate::db::probe::SourceKind::Document,
				..Default::default()
			}));
			db.wlock()
				.add(
					Media {
						id: 81u64.into(),
						name: "lease.pdf".into(),
						meta,
						..Default::default()
					},
					"alice".into(),
				)
				.rlock()
				.id
		};
		let body = json_of(ask_facts(&db, doc, "alice").await).await;
		assert_eq!(body["kind"], serde_json::json!("document"));
		assert_eq!(body["pages"], serde_json::json!(12));
		for absent in ["width", "height", "duration"] {
			assert_eq!(
				body[absent],
				serde_json::Value::Null,
				"a page has no intrinsic {absent}"
			);
		}

		// A picture: the display-space shape, no length, no pages
		let picture = {
			let mut meta = FileMeta::from(&vec![4u8, 5, 6]);
			meta._type = "image/jpeg".into();
			meta.probe = Some(Box::new(crate::db::probe::Probe {
				width: Some(96),
				height: Some(64),
				kind: crate::db::probe::SourceKind::Raster,
				..Default::default()
			}));
			db.wlock()
				.add(
					Media {
						id: 82u64.into(),
						meta,
						..Default::default()
					},
					"alice".into(),
				)
				.rlock()
				.id
		};
		let body = json_of(ask_facts(&db, picture, "alice").await).await;
		assert_eq!(body["kind"], serde_json::json!("raster"));
		assert_eq!(body["width"], serde_json::json!(96));
		assert_eq!(body["height"], serde_json::json!(64));
		for absent in ["duration", "pages"] {
			assert_eq!(
				body[absent],
				serde_json::Value::Null,
				"a picture has no {absent}"
			);
		}
		assert_eq!(
			body["name"],
			serde_json::json!(""),
			"a record with no name answers nothing — never its id"
		);
	}

	/// **The facts door is a read, not a queue**: it answers from the rows that
	/// stand, so asking it never builds a waveform, never prices a decode and
	/// never writes a version row (`DB::request_peaks` is the *peaks* door's
	/// bargain, and a page asking for a name must not buy one).
	#[tokio::test]
	async fn a_facts_ask_never_queues_a_build() {
		crate::test_env::init();
		crate::test_env::own_home();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let sound = seeded_sound(&db, 83, true);
		let peaks = crate::derive::pass::peaks_key();
		let heard = crate::derive::pass::transcript_key(false);

		// Asked by the owner (the only ask that may purchase a build), cold
		let body = json_of(ask_facts(&db, sound, "alice").await).await;
		assert_eq!(body["peaks"]["built"], serde_json::json!(false));
		assert_eq!(body["transcript"]["built"], serde_json::json!(false));
		assert!(
			db.rlock().version_meta(sound, &peaks).is_none(),
			"a facts ask wrote a waveform row"
		);
		assert!(
			db.rlock().version_meta(sound, &heard).is_none(),
			"a facts ask asked for a listen"
		);
		assert_eq!(db.rlock().tasks_len(), 0, "nothing was handed to a worker");

		// …and once the pass has landed its rows, the same door says so, still
		// without touching anything
		land_face(&db, sound);
		let body = json_of(ask_facts(&db, sound, "alice").await).await;
		assert_eq!(body["peaks"]["built"], serde_json::json!(true));
		assert_eq!(db.rlock().tasks_len(), 0, "still nobody's queue");
	}

	/// **The record door's own rule** ([`may_read`]), and CORS on every shape of
	/// the answer: a guest reads what was published, a member reads any record
	/// in this one household, and a refusal is the same "nothing there" as an id
	/// nobody holds — readable cross-origin, so a sandboxed page's `fetch`
	/// resolves instead of throwing.
	#[tokio::test]
	async fn a_records_facts_follow_its_visibility() {
		crate::test_env::init();
		crate::test_env::own_home();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let private = seeded_sound(&db, 84, false);
		let shared = seeded_sound(&db, 85, true);

		let refused = ask_facts(&db, private, "public").await;
		assert_eq!(refused.status(), StatusCode::NOT_FOUND);
		assert_eq!(cors_of(&refused).as_deref(), Some("*"), "the 404 too");
		assert_eq!(
			String::from_utf8_lossy(
				&axum::body::to_bytes(refused.into_body(), usize::MAX)
					.await
					.unwrap()
			),
			"Nothing there.",
			"not there and not yours are one answer"
		);

		let allowed = ask_facts(&db, shared, "public").await;
		assert_eq!(allowed.status(), StatusCode::OK);
		assert_eq!(cors_of(&allowed).as_deref(), Some("*"));
		let body = json_of(allowed).await;
		assert_eq!(
			body["public"],
			serde_json::json!(true),
			"a published record"
		);
		assert_eq!(body["name"], serde_json::json!("song_85.wav"));

		// A member reads any record's — one household, no per-record owner check
		for who in ["nadia", "alice"] {
			let r = ask_facts(&db, private, who).await;
			assert_eq!(r.status(), StatusCode::OK, "{who} may read it");
			assert_eq!(cors_of(&r).as_deref(), Some("*"));
			let body = json_of(r).await;
			assert_eq!(
				body["public"],
				serde_json::json!(false),
				"readable by a member is not the same fact as published"
			);
		}

		// An id nobody holds is the same 404, never a hint that it once existed
		let missing = MediaId::from(9999u64);
		let absent = ask_facts(&db, missing, "alice").await;
		assert_eq!(absent.status(), StatusCode::NOT_FOUND);
		assert_eq!(cors_of(&absent).as_deref(), Some("*"));
	}

	/// **A record that is not there answers `404`; only a path that is not a
	/// record id at all answers `400`.** The owner's devtools (2026-11-22) saw
	/// both classes at `/{id}/peaks` and `/{id}/facts`, and they were read as a
	/// door contradicting itself: a chunk note's id — `tadok_lifap`, two chunk
	/// proquint words — is not a [`MediaId`] (a `u64` is four words), so the
	/// path extractor refuses it as malformed, while a four-word id nobody holds
	/// gets the doors' own `404`. Both doors already say "gone" for a record
	/// that is gone; this cell pins the split beside the cells above so a later
	/// edit cannot blur them into one answer — and pins that a chunk note's id
	/// is *malformed* here, never "gone": the mistake was the ask, not the
	/// answer.
	#[tokio::test]
	async fn a_record_that_is_not_there_is_a_404_and_a_path_that_is_not_a_record_id_is_a_400() {
		crate::test_env::init();
		crate::test_env::own_home();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let (tx, _rx) = tokio::sync::broadcast::channel(4);
		let app = || {
			crate::serve::router(
				crate::serve::AppState::for_test(db.clone(), tx.clone()),
				common::fenced::Fence::solo("north", "north/media"),
			)
		};
		let ask = |uri: String| {
			let app = app();
			async move {
				use tower::ServiceExt;
				let req = hyper::Request::builder()
					.method("GET")
					.uri(uri)
					.header("x-real-ip", "127.0.0.1")
					.body(axum::body::Body::empty())
					.unwrap();
				app.oneshot(req).await.unwrap().status()
			}
		};

		// **A record this box does not hold**: a well-formed id, and the door's
		// own "not there" — never a hint that it once existed.
		let absent = MediaId::from(9999u64).to_string();
		for door in ["facts", "peaks"] {
			assert_eq!(
				ask(format!("/kurji/{absent}/{door}")).await,
				StatusCode::NOT_FOUND,
				"a record that is not there is a 404 ({door})"
			);
		}

		// …and **a chunk note's id is not a record id at all**: the door says so
		// in the one word a malformed path gets, which is a different answer from
		// "gone" — the whole reason a page must send kurji's ids to kurji.
		for door in ["facts", "peaks"] {
			assert_eq!(
				ask(format!("/kurji/tadok_lifap/{door}")).await,
				StatusCode::BAD_REQUEST,
				"an id this door cannot parse is the 400 ({door})"
			);
		}
	}

	/// **A save lands under the record's own name**, not the URL's path: the
	/// bytes of an original arrive from `/kurji/kurji/{id}`, so without a
	/// disposition a browser names a saved record after its id — a spelling
	/// nobody keeps. The derived doors already name a download
	/// ([`artifact_name`]); this is the original's own.
	#[tokio::test]
	async fn an_original_names_itself_on_the_way_out() {
		crate::test_env::init();
		crate::test_env::own_home();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 73, false);

		// A record with no name answers its id
		let r = get(&db, id, "alice", Default::default()).await;
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(
			r.headers().get(header::CONTENT_DISPOSITION).unwrap(),
			format!("inline; filename=\"{id}\"").as_str()
		);

		// …and one with a name wears it
		db.wlock()
			.patch(id, Some("morning_song.png".into()), None, None, "alice")
			.unwrap();
		let r = get(&db, id, "alice", Default::default()).await;
		assert_eq!(
			r.headers().get(header::CONTENT_DISPOSITION).unwrap(),
			"inline; filename=\"morning_song.png\"",
			"the record's own name, not the URL's path"
		);
	}

	/// The player's resume-after-the-switch request: this URL served the big
	/// original while the default version built, then the same URL became the
	/// smaller finished artifact — so offsets past its end really arrive.
	/// `satisfiable_ranges` (headers 0.4) only vets suffix ranges, and the old	/// mapping underflowed: a panic, a dead connection, nginx's 502.
	#[tokio::test]
	async fn a_range_past_the_end_answers_416_not_a_dead_connection() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 44, false); // 4 bytes on disk

		let get_range = |range: headers::Range| {
			let db = db.clone();
			async move {
				let (task_tx, _task_rx) = tokio::sync::mpsc::channel(1);
				media_get(MediaGet {
					id,
					range: Some(TypedHeader(range)),
					ip: test_ip(),
					request_headers: HeaderMap::new(),
					query: MediaQuery::default(),
					uri: "/kurji/1".parse().unwrap(),
					user_claims: user("alice"),
					db,
					pool: None,
					task_tx,
				})
				.await
				.map(IntoResponse::into_response)
				.unwrap_or_else(|e| e)
			}
		};

		// Start past the end: 416, telling the client the size to re-ask about
		let r = get_range(headers::Range::bytes(4096..).unwrap()).await;
		assert_eq!(r.status(), StatusCode::RANGE_NOT_SATISFIABLE);
		assert_eq!(r.headers().get(header::CONTENT_RANGE).unwrap(), "bytes */4");

		// An in-range request still gets its slice, sized as the slice
		let r = get_range(headers::Range::bytes(1..3).unwrap()).await;
		assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
		assert_eq!(
			r.headers().get(header::CONTENT_RANGE).unwrap(),
			"bytes 1-2/4"
		);
		assert_eq!(r.headers().get(header::CONTENT_LENGTH).unwrap(), "2");

		// A last-byte-pos past the end means "through the end", not an overflow
		let r = get_range(headers::Range::bytes(2..=100).unwrap()).await;
		assert_eq!(r.status(), StatusCode::PARTIAL_CONTENT);
		assert_eq!(
			r.headers().get(header::CONTENT_RANGE).unwrap(),
			"bytes 2-3/4"
		);

		// A whole-file answer declares its size — the header seeking hangs off.
		// Without it the response goes out chunked and the player can only
		// guess where the file ends (the guess that found the panic above).
		let r = get_range(headers::Range::bytes(0..).unwrap()).await;
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(r.headers().get(header::CONTENT_LENGTH).unwrap(), "4");
	}

	/// The tier retired; the wall it drew did not. `docs/anchor.md` calls
	/// the attic "invisible, unpublishable" for a reason that outlives the
	/// caste — a machine crawl lands a whole home directory, and nothing a
	/// crawler swept in should be one PATCH away from a logged-out read.
	/// So publishing follows the hand: put it on the counter, then share
	/// it. The refusal says exactly that.
	#[tokio::test]
	async fn the_attic_is_unpublishable_until_a_hand_puts_it_out() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 46, false);
		db.rlock().get(id).unwrap().wlock().counted = false;
		let (tx, _rx) = tokio::sync::broadcast::channel(4);

		let patch = |p: MediaPatch| {
			media_patch(
				Path(id),
				State(db.clone()),
				State(tx.clone()),
				Extension(user("alice")),
				Json(p),
			)
		};

		let refused = patch(MediaPatch {
			shared: Some(true),
			..Default::default()
		})
		.await;
		let refused = match refused {
			Ok(_) => panic!("THE WALL IS CLIMBABLE: an attic record took the share bit"),
			Err(response) => response,
		};
		// …and it refuses like a refusal, not like a crash: the person is
		// owed the sentence that names the door that works, at a status
		// that says "no", not "we broke" (the blind hunt's third red —
		// this used to be `DbError::Custom`, the one variant that answers
		// 500 with the sentence hidden behind an empty body).
		assert_eq!(refused.status(), StatusCode::FORBIDDEN);
		let why = axum::body::to_bytes(refused.into_body(), usize::MAX)
			.await
			.unwrap();
		assert_eq!(
			String::from_utf8_lossy(&why),
			"That one's in the attic — nobody put it out. Add it to a view first, then \
			 you can share it."
		);
		assert!(
			!db.rlock().is_shared(id),
			"a refused share must not have landed anyway"
		);
		assert_eq!(
			get(&db, id, "public", Default::default()).await.status(),
			StatusCode::NOT_FOUND,
			"the attic stays invisible to a logged-out read"
		);

		// The road the refusal names: a hand puts it on the counter, and
		// then sharing is an ordinary thing to do.
		assert!(
			patch(MediaPatch {
				tier: Some(TierKind::Curated),
				..Default::default()
			})
			.await
			.is_ok()
		);
		assert!(
			patch(MediaPatch {
				shared: Some(true),
				..Default::default()
			})
			.await
			.is_ok(),
			"what a hand put out can be shared"
		);
		assert!(db.rlock().is_shared(id));
		assert_eq!(
			get(&db, id, "public", Default::default()).await.status(),
			StatusCode::OK
		);
	}

	/// The honest word (`docs/kurji.md`: "curated now means: in somebody's
	/// view"): `counted` puts a record on the counter and takes it back
	/// off exactly like the retired `tier` spelling did — and when a body
	/// sends both, `counted` is the one that's trusted.
	#[tokio::test]
	async fn counted_is_the_honest_word_tier_still_works() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 48, false);
		db.rlock().get(id).unwrap().wlock().counted = false;
		let (tx, _rx) = tokio::sync::broadcast::channel(4);
		let patch = |p: MediaPatch| {
			media_patch(
				Path(id),
				State(db.clone()),
				State(tx.clone()),
				Extension(user("alice")),
				Json(p),
			)
		};
		let on_counter = || DB::on_the_counter(&db.rlock().get(id).unwrap().rlock());

		assert!(!on_counter(), "seeded off the counter");
		assert!(
			patch(MediaPatch {
				counted: Some(true),
				..Default::default()
			})
			.await
			.is_ok()
		);
		assert!(on_counter(), "the honest word puts it on the counter");

		assert!(
			patch(MediaPatch {
				counted: Some(false),
				..Default::default()
			})
			.await
			.is_ok()
		);
		assert!(!on_counter(), "and takes it back off");

		// Both spellings in one body: `counted` wins, `tier` is ignored
		assert!(
			patch(MediaPatch {
				counted: Some(true),
				tier: Some(TierKind::Kept),
				..Default::default()
			})
			.await
			.is_ok()
		);
		assert!(on_counter(), "counted overrules the compat spelling");
	}

	/// `allow_public_post` can only ever birth curated records: there is
	/// no input through which an upload could ask for the attic.
	#[tokio::test]
	async fn public_posts_birth_curated_records() {
		crate::test_env::init();
		crate::test_env::own_home();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		db.wlock().allow_public_post = true;
		let (tx, _rx) = tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(4);

		let posted = media_post(
			State(db.clone()),
			State(tx),
			State(None),
			Extension(user("public")),
			test_ip(),
			HeaderMap::new(),
			Body::from(b"public bytes".to_vec()),
		)
		.await;
		assert!(posted.is_ok(), "the box said the public may post");
		let media = db.rlock().get_all("public").pop().map(Media::from);
		let media = media.expect("the upload made a record");
		assert!(DB::on_the_counter(&media), "an upload always stamps Drop");
		assert!(!media.shared);
	}

	/// A guest's upload that dedups to bytes a member already holds joins
	/// nothing: `"public"` is one identity every logged-out visitor shares,
	/// and ownership is the only gate on PATCH — so the join would hand
	/// publish (`shared`), hide (`counted`) and rename over that record to
	/// the whole unauthenticated world (`docs/kurji.md`, "The household
	/// stance"). The bytes are answered; no owner, and no name, is written.
	#[tokio::test]
	async fn a_guest_upload_does_not_join_somebody_elses_record() {
		crate::test_env::init();
		crate::test_env::own_home();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		db.wlock().allow_public_post = true;
		let (tx, _rx) = tokio::sync::broadcast::channel(4);
		// alice's record, its bytes already in the store
		let id = seed(&db, 51, false);
		let mut headers = HeaderMap::new();
		headers.insert(
			header::CONTENT_DISPOSITION,
			"attachment; filename=\"guest.jpg\"".parse().unwrap(),
		);

		let posted = media_post(
			State(db.clone()),
			State(tx.clone()),
			State(None),
			Extension(user("public")),
			test_ip(),
			headers,
			Body::from(vec![51u8, 1, 2, 3]),
		)
		.await;
		assert!(posted.is_ok(), "the box said the public may post");
		assert!(
			!db.rlock().is_owner(id, "public"),
			"possession of the bytes conferred no ownership"
		);
		assert!(
			db.rlock().get_all("public").is_empty(),
			"and no second record was minted for one blob"
		);
		assert!(
			db.rlock().get(id).unwrap().rlock().name.is_empty(),
			"a stranger's filename must not rename the record either"
		);

		// What ownership was the gate for: the patch the join would have
		// opened
		let patch = media_patch(
			Path(id),
			State(db.clone()),
			State(tx),
			Extension(user("public")),
			Json(MediaPatch {
				shared: Some(true),
				..Default::default()
			}),
		)
		.await;
		assert!(patch.is_err(), "the logged-out world cannot publish it");
		assert!(!db.rlock().is_shared(id));
	}

	#[tokio::test]
	async fn sharing_is_an_owner_only_patch() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 43, false);
		let (tx, _rx) = tokio::sync::broadcast::channel(4);

		let patch = |user: &str, shared: bool| {
			media_patch(
				Path(id),
				State(db.clone()),
				State(tx.clone()),
				Extension(super::UserClaims {
					user: user.into(),
					..Default::default()
				}),
				Json(MediaPatch {
					shared: Some(shared),
					..Default::default()
				}),
			)
		};

		assert!(patch("mallory", true).await.is_err());
		assert!(patch("public", true).await.is_err());
		assert!(!db.rlock().is_shared(id));

		assert!(patch("alice", true).await.is_ok());
		assert!(db.rlock().is_shared(id));
		assert!(patch("alice", false).await.is_ok());
		assert!(!db.rlock().is_shared(id));
	}

	/// The hand-set rung at the door: a rename dates an undated record off
	/// its name, a told date outranks that and survives a rename, a date
	/// outside the bounds is refused before anything lands, and clearing
	/// puts the record back on the ladder — the timeline index following
	/// every step.
	#[tokio::test]
	async fn a_told_date_is_yours_to_set_and_clear() {
		use crate::db::taken::{Confidence, Taken};
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 47, false);
		let (tx, _rx) = tokio::sync::broadcast::channel(4);
		let patch = |p: MediaPatch| {
			media_patch(
				Path(id),
				State(db.clone()),
				State(tx.clone()),
				Extension(user("alice")),
				Json(p),
			)
		};
		let taken = || db.rlock().get(id).unwrap().rlock().taken;
		let dated = || -> Vec<i64> {
			db.rlock()
				.dated_desc("alice", None)
				.map(|m| m.rlock().taken.unwrap().ts)
				.collect()
		};
		let named = |name: &str| MediaPatch {
			name: Some(name.into()),
			..Default::default()
		};
		let told = |ts: i64| MediaPatch {
			taken: Some(Some(TakenSet { ts })),
			..Default::default()
		};

		// Undated, then renamed onto a dated name: the name rung answers
		assert_eq!(taken(), None);
		assert!(patch(named("IMG-20190712-WA0001.jpg")).await.is_ok());
		assert_eq!(
			taken().map(|t| (t.ts, t.confidence)),
			Some((1_562_889_600, Confidence::Name))
		);
		assert_eq!(dated(), vec![1_562_889_600]);

		// A person's word outranks the name…
		assert!(patch(told(1_700_000_000)).await.is_ok());
		let by_hand = Taken {
			ts: 1_700_000_000,
			confidence: Confidence::Told,
		};
		assert_eq!(taken(), Some(by_hand));
		assert_eq!(dated(), vec![1_700_000_000]);
		// …and a rename, dated name or not, leaves it alone
		assert!(patch(named("20010101_000000.jpg")).await.is_ok());
		assert_eq!(taken(), Some(by_hand));

		// A 1970 clock is refused, with nothing moved
		let refused = patch(told(100)).await.err().map(|r| r.status());
		assert_eq!(refused, Some(StatusCode::BAD_REQUEST));
		assert_eq!(taken(), Some(by_hand));

		// Cleared: back on the ladder, which now reads the new name
		assert!(
			patch(MediaPatch {
				taken: Some(None),
				..Default::default()
			})
			.await
			.is_ok()
		);
		assert_eq!(
			taken().map(|t| (t.ts, t.confidence)),
			Some((978_307_200, Confidence::Name))
		);
		assert_eq!(dated(), vec![978_307_200]);

		// A name-dated record renamed to a plain name is undated again —
		// the evidence left with the name
		assert!(patch(named("holiday.jpg")).await.is_ok());
		assert_eq!(taken(), None);
		assert!(dated().is_empty());
	}

	/// The share closure's media half, at the door: a kept record claimed
	/// by a public source is anonymously readable — exactly the shared
	/// read, no new work — and the grant closing (either half) closes it.
	#[tokio::test]
	async fn a_public_claim_opens_a_kept_record_to_the_logged_out() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 46, false);
		db.rlock().get(id).unwrap().wlock().counted = false;

		// Unclaimed, off the counter: dark, raw included
		assert_eq!(
			get(&db, id, "public", Default::default()).await.status(),
			StatusCode::NOT_FOUND
		);

		// A shared note claims it: the service states the claim and the
		// public subset in one statement (`/claims/chunk` semantics)
		db.wlock().reconcile_claims(
			"chunk",
			[("note1".to_string(), [id].into())].into(),
			false,
		);
		assert_eq!(
			get(&db, id, "public", Default::default()).await.status(),
			StatusCode::NOT_FOUND,
			"a claim alone is not a grant"
		);
		db.wlock().reconcile_public(
			"chunk",
			&["note1".into()].into(),
			["note1".into()].into(),
			false,
		);
		let queued = db.rlock().tasks_len();
		let r = get(&db, id, "public", Default::default()).await;
		assert_eq!(r.status(), StatusCode::OK);
		assert_eq!(
			db.rlock().tasks_len(),
			queued,
			"a grant-read never schedules planner work"
		);
		assert!(
			!db.rlock().is_shared(id),
			"a grant opens the read; it never flips the owner's own share bit"
		);

		// Public flips off: closed
		db.wlock().reconcile_public(
			"chunk",
			&["note1".into()].into(),
			Default::default(),
			false,
		);
		assert_eq!(
			get(&db, id, "public", Default::default()).await.status(),
			StatusCode::NOT_FOUND
		);

		// Granted again, then the claim itself goes: closed again
		db.wlock().reconcile_public(
			"chunk",
			&["note1".into()].into(),
			["note1".into()].into(),
			false,
		);
		assert_eq!(
			get(&db, id, "public", Default::default()).await.status(),
			StatusCode::OK
		);
		db.wlock().reconcile_claims(
			"chunk",
			[("note1".to_string(), [].into())].into(),
			false,
		);
		assert_eq!(
			get(&db, id, "public", Default::default()).await.status(),
			StatusCode::NOT_FOUND,
			"the claim going away closes the read"
		);
	}

	/// The wire shape: `public` is additive and optional on `ClaimsIn`.
	#[test]
	fn claims_in_reads_the_public_field() {
		let c: ClaimsIn =
			serde_json::from_str(r#"{"refs":{"note1":[]},"public":["note1"],"full":true}"#)
				.unwrap();
		assert!(c.full);
		assert!(c.public.unwrap().contains("note1"));
		// A statement from before the field existed parses unchanged
		let c: ClaimsIn = serde_json::from_str(r#"{"refs":{}}"#).unwrap();
		assert!(c.public.is_none());
	}

	/// The batched backlinks door: owned ids with claims answer, the rest
	/// drop silently, and the cap refuses politely.
	#[tokio::test]
	async fn batched_refs_answer_the_owners_claimed_ids_only() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let claimed = seed(&db, 47, false);
		let quiet = seed(&db, 48, false); // owned, but nothing points at it
		let hers = db
			.wlock()
			.add(
				Media {
					id: 49u64.into(),
					..Default::default()
				},
				"nina".into(),
			)
			.rlock()
			.id;
		db.wlock().reconcile_claims(
			"chunk",
			[("note1".to_string(), [claimed, hers].into())].into(),
			false,
		);

		let ask = |ids: Vec<MediaId>, as_user: &str| {
			let db = db.clone();
			let user = user(as_user);
			async move { media_refs_batch(Extension(user), State(db), Json(RefsIn { ids })).await }
		};

		let r = ask(vec![claimed, quiet, hers, 999u64.into()], "alice")
			.await
			.unwrap()
			.into_response();
		assert_eq!(r.status(), StatusCode::OK);
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
		let map = v.as_object().unwrap();
		assert_eq!(map.len(), 1, "only the owned, claimed id answers");
		assert_eq!(
			map[&claimed.to_quint()],
			serde_json::json!([{"service": "chunk", "id": "note1"}])
		);

		// The logged-out have no backlinks to ask about
		assert!(ask(vec![claimed], "public").await.is_err());

		// The cap refuses, politely
		let too_many: Vec<MediaId> = (0..600u64).map(Into::into).collect();
		let r = ask(too_many, "alice").await.map(|_| ()).unwrap_err();
		assert_eq!(r.status(), StatusCode::BAD_REQUEST);
	}

	/// The single backlinks read is the owner's alone, and a miss and
	/// somebody else's record are *one* answer: whether an id exists is its
	/// owner's business, so a logged-in caller must not be able to ask the
	/// two apart (`media_get`'s own 404 doctrine). The logged-out have no
	/// backlinks to ask about at all, and the gate answers before any id is
	/// looked at.
	#[tokio::test]
	async fn refs_are_the_owners_alone_and_a_miss_is_one_answer() {
		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 52, false);
		let ask = |as_user: &str, id: MediaId| {
			let db = db.clone();
			let user = user(as_user);
			async move {
				media_refs(Path(id), Extension(user), State(db))
					.await
					.map(|_| ())
			}
		};

		// Logged out: the gate, whatever id the ask names
		let anonymous = ask("public", 404u64.into()).await.unwrap_err();
		assert_eq!(anonymous.clone().body(), r#""AuthError""#);
		assert_eq!(anonymous.into_response().status(), StatusCode::FORBIDDEN);

		// A member asking about a miss and about a stranger's record gets
		// one and the same answer
		let theirs = ask("mallory", id).await.unwrap_err();
		let missing = ask("mallory", 999u64.into()).await.unwrap_err();
		assert_eq!(
			theirs.clone().body(),
			missing.body(),
			"a miss is not told apart"
		);
		assert_eq!(theirs.into_response().status(), StatusCode::FORBIDDEN);

		let owner = ask("alice", id).await;
		assert!(owner.is_ok(), "the owner reads their own backlinks");
	}

	/// The breakdown door is the caretaker's alone.
	#[tokio::test]
	async fn the_breakdown_is_for_admins_only() {
		crate::test_env::init();
		crate::test_env::own_home();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		seed(&db, 50, false);

		let ask = |claims: UserClaims| {
			let db = db.clone();
			async move { breakdown(test_ip(), State(db), Extension(claims)).await }
		};
		assert!(ask(user("alice")).await.is_err(), "a member is refused");
		assert!(ask(user("public")).await.is_err());

		let mut admin = user("boss");
		admin.role = auth::user::Role::Admin;
		let r = ask(admin).await.unwrap().into_response();
		assert_eq!(r.status(), StatusCode::OK);
		let body = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
		assert_eq!(v["places"]["gallery"]["count"], serde_json::json!(1));
		assert!(v["people"].as_array().is_some());
		assert!(v["machines"].as_array().is_some());
	}

	// ————— the cold-derive profile —————

	/// **A fresh drop's first picture, measured** — the instrument behind
	/// `docs/kurji_planner.md`, "A cold derive's four seconds". Not a gate:
	/// the seconds are this box's, and the split is the section's whole
	/// argument.
	///
	/// ```text
	/// PROFILE_PHOTO=/some/photo.jpg \
	///   cargo test -p kurji --lib profile_a_fresh_drop -- --ignored --nocapture
	/// ```
	///
	/// Without `PROFILE_PHOTO` it draws one (`test_env::profile_photo`), so
	/// the shape reproduces anywhere; the doc names the corpus its own
	/// numbers came from. The photo lands the way `media_post` lands one
	/// (blob → hash+meta → probe → record), the drop queues its own policy
	/// rungs (`socket::prewarm_page`), and the poster key a tile asks is then
	/// asked at the *real* door — this module's `media_get` — against a live
	/// conversion service. The timeline rides a local logger: the service's
	/// own `Scheduled`/`Spawned`/success lines and the build's own
	/// `debug!` phases, stamped as they are written.
	#[ignore = "a measurement, not a gate — `--ignored --nocapture` runs it"]
	#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
	async fn profile_a_fresh_drop() {
		use std::time::Instant;

		use crate::db::Arrival;

		crate::test_env::init();
		crate::test_env::own_home();
		install_profile_log();
		let dir = crate::test_env::TmpDir::new_disk("derive_profile", "drop");
		let photo = crate::test_env::profile_photo(dir.path());
		let data = fs::read(&photo).unwrap();

		// What `media_post` does, in order: the blob store, then the hash and
		// the probe the record is planned from, then the add.
		let at = Instant::now();
		let b3 = BlobHash::from(blake3::hash(&data));
		let temp = media_folder().join(format!("{}.part", b3.hex()));
		fs::create_dir_all(temp.parent().unwrap()).unwrap();
		fs::write(&temp, &data).unwrap();
		blobs::settle(&blobs::land(&temp, &b3).unwrap()).unwrap();
		let landed = at.elapsed();
		let at = Instant::now();
		let mut meta = FileMeta::from_path_parts(&photo, Some(b3), Some(data.len() as u64));
		let hashed = at.elapsed();
		let at = Instant::now();
		meta.probe = probe::probe_path(&photo, &meta._type, None).map(Box::new);
		let probed = at.elapsed();
		let dims = meta.probe.as_ref().and_then(|p| p.dims());
		println!(
			"\n== a fresh drop's first picture: {} — {}, {:.1} MB, {:?} =\n   the drop door: land {landed:?}, hash+meta {hashed:?}, probe {probed:?}",
			photo.display(),
			meta._type,
			meta.size as f64 / 1e6,
			dims,
		);

		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = db.rlock().new_id().unwrap();
		db.wlock().add(
			Media {
				id,
				meta,
				arrival: Some(Box::new(Arrival::dropped("profile"))),
				..Default::default()
			},
			"alice".into(),
		);
		let (task_tx, task_rx) = mpsc::channel(64);
		let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(());
		let (resource_tx, _) = tokio::sync::broadcast::channel(16);
		tokio::spawn(crate::db::task::conversion_service(
			db.clone(),
			shutdown_rx,
			resource_tx,
			task_rx,
			crate::db::task::swept(),
		));
		// The drop's own demand signal — `media_post`'s last act.
		crate::socket::prewarm_page(&db, &[id]);

		let ask = |q: &str| {
			let (db, task_tx) = (db.clone(), task_tx.clone());
			let uri = format!("/kurji/kurji/{id}?{q}").parse().unwrap();
			let query = version(q);
			async move {
				let at = Instant::now();
				let res = media_get(MediaGet {
					id,
					range: None,
					ip: test_ip(),
					request_headers: HeaderMap::new(),
					query,
					uri,
					user_claims: user("alice"),
					db,
					pool: None,
					task_tx,
				})
				.await
				.map(IntoResponse::into_response)
				.unwrap_or_else(|e| e);
				(res, at.elapsed(), at)
			}
		};

		// The key the gallery's tile asks (`media.js`'s `poster_q`) — cold.
		let (res, door, t_ask) = ask("type=image/webp&max=500_2").await;
		let status = res.status();
		let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
			.await
			.unwrap()
			.len();
		println!(
			"   the tile's ask ?type=image/webp&max=500_2: {} in {door:?}, {bytes} B",
			status.as_u16()
		);
		print_log(t_ask);

		// …and the rungs the pre-warm queued, then a warm re-ask: the fan-out's
		// own cost and the door's warm floor.
		for q in [
			"type=image/webp&max=1000_2",
			"type=image/webp&max=2000_2",
			"type=image/webp&max=500_2",
		] {
			let (res, door, t_ask) = ask(q).await;
			let status = res.status().as_u16();
			let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
				.await
				.unwrap()
				.len();
			println!("   {q}: {status} in {door:?}, {bytes} B");
			print_log(t_ask);
		}
		shutdown_tx.send(()).ok();
	}

	/// The service's own lines, caught with a local logger: a test binary
	/// installs none, so `info!`/`debug!` go nowhere — and the clock is half
	/// the measurement (`attic.rs`'s burst harness does the same).
	static PROFILE_LOG: std::sync::Mutex<Vec<(std::time::Instant, String)>> =
		std::sync::Mutex::new(Vec::new());

	struct ProfileLog;
	impl log::Log for ProfileLog {
		fn enabled(&self, m: &log::Metadata) -> bool { m.level() <= log::Level::Debug }
		fn log(&self, r: &log::Record) {
			let line = r.args().to_string();
			// The service's own beats and the build's own phases; a dependency's
			// debug chatter is not this harness's ground
			if line.starts_with("Scheduled task")
				|| line.starts_with("Spawned task")
				|| line.starts_with("Task ")
				|| line.starts_with("derive ")
			{
				PROFILE_LOG.mlock().push((std::time::Instant::now(), line));
			}
		}
		fn flush(&self) {}
	}

	fn install_profile_log() {
		log::set_boxed_logger(Box::new(ProfileLog)).ok();
		log::set_max_level(log::LevelFilter::Debug);
	}

	fn print_log(since: std::time::Instant) {
		for (at, line) in PROFILE_LOG.mlock().drain(..) {
			if at < since {
				continue;
			}
			println!(
				"     +{:>8.1} ms  {line}",
				(at - since).as_secs_f64() * 1000.
			);
		}
	}

	/// **An upload a door acknowledges is durable or the door refuses**
	/// (the hardening plan's R7): a spine whose commit won't land answers
	/// the upload with the house's own sentence and a 500 — never a 200
	/// over a record that only ever lived in RAM.
	#[tokio::test]
	async fn an_upload_whose_commit_is_refused_answers_500() {
		crate::test_env::init();
		let dir = crate::db::fixture::tmp("ends", "refused_upload");
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(crate::db::fixture::adopted(&dir)));
		let (tx_resource, _rx) =
			tokio::sync::broadcast::channel::<common::socket::ResourceMessage>(4);

		// The disk says no on the add's own commit (see
		// `db::def::test_counters`), one shot
		crate::db::def::test_counters::refuse_rows();
		let posted = media_post(
			State(db.clone()),
			State(tx_resource),
			State(None),
			// Not "alice": the test log is one folder for the whole binary
			Extension(user("refused_uploader")),
			test_ip(),
			HeaderMap::new(),
			Body::from(b"a refused upload".to_vec()),
		)
		.await;
		let e = match posted {
			Ok(_) => panic!("a refused commit must not be an ack"),
			Err(e) => e.into_response(),
		};
		assert_eq!(e.status(), StatusCode::INTERNAL_SERVER_ERROR);
		let body = axum::body::to_bytes(e.into_body(), usize::MAX)
			.await
			.unwrap();
		assert_eq!(
			String::from_utf8_lossy(&body),
			crate::db::def::COMMIT_REFUSED,
			"the person reads the house's own sentence"
		);
		assert_eq!(
			db.rlock().spine().unwrap().commit_failures(),
			1,
			"the spine counted the refusal"
		);
		assert!(
			db.rlock().get_all("refused_uploader").is_empty(),
			"memory went back: no record"
		);
	}

	/// The commit-failure count is readable where a caretaker looks: the
	/// crate's existing status door (`/stats`, [`DBStats`]) carries it —
	/// zero on a healthy box, one more after a commit the spine couldn't
	/// land (the hardening plan's R7).
	#[tokio::test]
	async fn stats_report_the_spines_commit_failures() {
		crate::test_env::init();
		let dir = crate::db::fixture::tmp("ends", "stats_failures");
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(crate::db::fixture::adopted(&dir)));

		// Healthy: the line is there and reads zero
		let r = stats(State(db.clone())).await.into_response();
		let bytes = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
		assert_eq!(v["commit_failures"], 0, "a healthy box has none");

		// One refused commit later, the door says one
		crate::db::def::test_counters::refuse_rows();
		let refused = match db.wlock().add_with(
			Media {
				id: 51u64.into(),
				meta: FileMeta::from(&vec![1u8, 2, 3]),
				..Default::default()
			},
			"anna".into(),
			true,
		) {
			Ok(_) => panic!("a refused commit must not be an ack"),
			Err(e) => e,
		};
		assert_eq!(refused.to_string(), crate::db::def::COMMIT_REFUSED);
		let r = stats(State(db.clone())).await.into_response();
		let bytes = axum::body::to_bytes(r.into_body(), usize::MAX)
			.await
			.unwrap();
		let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
		assert_eq!(v["commit_failures"], 1, "the refusal is on the door");
	}

	/// **The transcript doors hand over the fullest listen the box holds, and
	/// nothing at all for a record nobody heard.** The choice is the box's
	/// answer, not a query param's: a **whole** full listen is the same
	/// recording heard further, so with it on record there is no reader who
	/// wants the excerpt. A full listen's row is *not* that fact — it stands
	/// from the ask (`DB::request_full_listen`) — so the cell walks the three
	/// states: an ask queued and no span landed, the excerpt alone, then the
	/// recording heard whole.
	#[test]
	fn the_best_transcript_is_the_fullest_one_on_record() {
		use crate::derive::pass::{text_key, transcript_key};

		crate::test_env::init();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = seed(&db, 5, false);
		let land = |key: VersionString, row: VersionInfo| {
			let media = db.rlock().get(id).unwrap();
			let mut media = media.wlock();
			media.versions.insert(key, row);
		};
		let plain = |_type: &str| VersionInfo::derived(1, _type);

		assert_eq!(best_transcript(&db.rlock(), id, transcript_key), None);
		assert_eq!(best_transcript(&db.rlock(), id, text_key), None);

		// A person asked, no span has landed: a row and no words — and the
		// excerpt, if there is one, is still the answer.
		land(
			transcript_key(true),
			VersionInfo::hear_spans(0, "text/vtt", 0, false),
		);
		assert_eq!(
			best_transcript(&db.rlock(), id, transcript_key),
			None,
			"a queued ask with no words is not a transcript"
		);

		land(transcript_key(false), plain("text/vtt"));
		land(text_key(false), plain("text/plain"));
		assert_eq!(
			best_transcript(&db.rlock(), id, transcript_key),
			Some(transcript_key(false)),
			"a queued ask does not outrank the excerpt the box heard"
		);
		assert_eq!(
			best_transcript(&db.rlock(), id, text_key),
			Some(text_key(false))
		);

		// Two spans of sixty landed: more words, still not the recording.
		land(
			transcript_key(true),
			VersionInfo::hear_spans(2, "text/vtt", 2, false),
		);
		assert_eq!(
			best_transcript(&db.rlock(), id, transcript_key),
			Some(transcript_key(false)),
			"a half-heard full listen is not the whole recording"
		);

		// Whole at last: the longest thing the box holds, on both doors.
		land(
			transcript_key(true),
			VersionInfo::hear_spans(6, "text/vtt", 6, true),
		);
		land(text_key(true), plain("text/plain"));
		assert_eq!(
			best_transcript(&db.rlock(), id, transcript_key),
			Some(transcript_key(true)),
			"once the whole recording is heard, that is what a reader gets"
		);
		assert_eq!(
			best_transcript(&db.rlock(), id, text_key),
			Some(text_key(true))
		);
	}
}
