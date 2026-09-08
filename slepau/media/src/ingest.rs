//! The ingest doors (docs/anchor.md, "The ingest" — M1's media half):
//!
//! - `POST /ingest/have` — the have-protocol: a batch of hashes in, the
//!   missing subset out. On the second machine this is the whole trick.
//! - `POST /ingest/blobs` — batched blob landing: multipart, each part
//!   named by the blake3 of its bytes, verified on land, idempotent by
//!   content address. Every landed blob gets a `kept` record — the attic:
//!   never ticked, invisible to the gallery and the quota.
//! - `POST /ingest/tree` — the journal: entries under `hosts/<host>/…`,
//!   provenance not a referential-integrity gate, upserted in place.
//!
//! All three are logged-in-user doors — dacru speaks them with its owner's
//! token, like any client.

use auth::UserClaims;
use axum::{Extension, Json, extract::Multipart};
use common::{
	client_ip::ClientIp,
	socket::ResourceSender,
	utils::LockedAtomic,
	vreji::{log_actor_id, log_actor_id_bytes, log_actor_subject},
};
use hyper::StatusCode;
use media::MEDIA_FOLDER;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;

use crate::{
	db::{
		DB, Media, MediaId, blobs as store,
		meta::{BlobHash, FileMeta},
		tree::{EntryKind, Stat, Tree},
	},
	ends::sanitize_filename,
};

/// One call is one bite: hashes for `have`, entries for `tree`.
const MAX_BATCH: usize = 10_000;

/// The ingest doors are for people, not for the logged-out world.
fn logged_in(user_claims: &UserClaims) -> Result<(), (StatusCode, String)> {
	if user_claims.user == "public" {
		return Err((
			StatusCode::FORBIDDEN,
			"You need to be logged in to ingest.".into(),
		));
	}
	Ok(())
}

#[derive(Deserialize)]
pub struct HaveIn {
	hashes: Vec<String>,
}
#[derive(Serialize)]
pub struct HaveOut {
	missing: Vec<String>,
}

/// The have-protocol: which of these hashes aren't anchored here yet?
///
/// Anchored means *on record*: the index (`by_hash`, one lookup a hash)
/// is the truth, not a stat on the fanout. A blob the store holds with no
/// record — a land whose add never came — is an orphan the boot sweep
/// collects past its grace ([`crate::db::def::orphan_sweep`]); asking for
/// it again is what gets it its record back on the very next run.
pub async fn have(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Json(body): Json<HaveIn>,
) -> Result<Json<HaveOut>, (StatusCode, String)> {
	logged_in(&user_claims)?;
	if body.hashes.len() > MAX_BATCH {
		return Err((
			StatusCode::BAD_REQUEST,
			format!("That's a lot — send up to {MAX_BATCH} hashes per call."),
		));
	}
	let mut hashes = Vec::with_capacity(body.hashes.len());
	for h in &body.hashes {
		hashes.push(h.parse::<BlobHash>().map_err(|_| {
			(
				StatusCode::BAD_REQUEST,
				format!(
					"'{h}' doesn't look like a hash — send each file's blake3 as 64 hex characters."
				),
			)
		})?);
	}
	let missing = {
		let db = db.read().unwrap();
		hashes
			.into_iter()
			.filter(|b3| db.id_by_hash(b3).is_none())
			.map(|b3| b3.hex())
			.collect()
	};
	Ok(Json(HaveOut { missing }))
}

#[derive(Serialize)]
pub struct Refused {
	hash: String,
	why: String,
}
#[derive(Serialize)]
pub struct BlobsOut {
	landed: Vec<String>,
	refused: Vec<Refused>,
}

/// Batched blob landing: each part's name is the blake3 of its bytes,
/// verified on land — a part whose bytes don't match its name is refused by
/// name in the reply, and the rest of the batch still lands. Idempotent: a
/// blob already anchored is `landed` (ownership ensured), never an error.
pub async fn blobs(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	ip: ClientIp,
	headers: axum::http::HeaderMap,
	mut multipart: Multipart,
) -> Result<Json<BlobsOut>, (StatusCode, String)> {
	logged_in(&user_claims)?;
	// An ingest run, wholesale — never a person's drop
	let arrival = crate::db::Arrival::ingested(crate::db::Arrival::batch_of(&headers));

	let folder = std::path::Path::new(MEDIA_FOLDER.as_str());
	if !folder.exists() {
		tokio::fs::create_dir_all(folder).await.map_err(|e| {
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				format!("Couldn't create media folder: {e}"),
			)
		})?;
	}

	let mut landed = Vec::new();
	let mut refused = Vec::new();
	let mut total_bytes = 0u64;

	while let Some(mut field) = multipart.next_field().await.map_err(|e| {
		(
			StatusCode::BAD_REQUEST,
			format!("Couldn't read the upload: {e}"),
		)
	})? {
		let name = field.name().unwrap_or_default().to_string();
		let Ok(b3) = name.parse::<BlobHash>() else {
			refused.push(Refused {
				hash: name,
				why: "Name each part with the blake3 of its bytes — 64 hex characters.".into(),
			});
			continue;
		};
		let filename = field.file_name().map(sanitize_filename).unwrap_or_default();

		let dest = store::path(&b3);
		// This door's land, when the store doesn't hold the bytes yet — and
		// the guard on its temp, alive to the end of this part: a client
		// dying mid-batch (dacru kill -9 — normal operation, not a corner)
		// drops this future at an await point, and only a destructor runs
		// then. After the settle below the temp is gone and the guard
		// removes nothing.
		let mut landing: Option<store::Landed> = None;
		let mut _temp: Option<TempGuard> = None;
		if !dest.exists() {
			// Stream to a `.part` first (a crash never leaves a file that
			// looks complete), then land verified — write-once, off the
			// runtime because landing rehashes.
			let temp = folder.join(format!("ingest_{}_{}.part", b3.hex(), MediaId::default()));
			_temp = Some(TempGuard(temp.clone()));
			let write = async {
				let mut file = tokio::fs::File::create(&temp)
					.await
					.map_err(|e| format!("Create error: {e}"))?;
				while let Some(chunk) = field
					.chunk()
					.await
					.map_err(|e| format!("Body error: {e}"))?
				{
					total_bytes += chunk.len() as u64;
					file
						.write_all(&chunk)
						.await
						.map_err(|e| format!("Write error: {e}"))?;
				}
				file
					.sync_all()
					.await
					.map_err(|e| format!("Sync error: {e}"))
			}
			.await;
			if let Err(err) = write {
				// A broken stream breaks the whole multipart body — nothing
				// after this part is readable, so answer for the call (the
				// guard takes the temp with it)
				return Err((StatusCode::BAD_REQUEST, err));
			}
			let land = {
				let temp = temp.clone();
				tokio::task::spawn_blocking(move || store::land(&temp, &b3))
					.await
					.map_err(|e| {
						(
							StatusCode::INTERNAL_SERVER_ERROR,
							format!("Land error: {e}"),
						)
					})?
			};
			match land {
				Ok(l) => landing = Some(l),
				Err(why) => {
					refused.push(Refused {
						hash: b3.hex(),
						why,
					});
					continue;
				},
			}
		}

		// The bytes are anchored — make sure the caller owns a record for
		// them, under one guard with the store's last word (MEDIA-1b): a
		// record the look-up found can be gone by the join, and bytes the
		// stat saw can be unlinked by their last owner's delete before the
		// add. Index and file are checked together, so a record never
		// points at nothing — and a kept temp steps in where the blob
		// went. Dedup semantics: existing content gains an owner, and
		// `on_the_counter` is never flipped here — a gallery record
		// stays on the counter, fresh content is born off it (no quota,
		// no gallery view, derivables on demand only).
		let existing = db.read().unwrap().id_by_hash(&b3);
		// Mime sniff + exif only — no probe, no pre-warm: the attic builds
		// derivables on demand. Only a fresh record needs it, read off the
		// copy nobody can unlink under us where there is one
		let meta = match existing {
			Some(_) => None,
			None => {
				let own = landing
					.as_ref()
					.map(|l| l.own().to_path_buf())
					.unwrap_or_else(|| dest.clone());
				Some(
					tokio::task::spawn_blocking(move || {
						FileMeta::from_path_parts(&own, Some(b3), None)
					})
					.await
					.map_err(|e| {
						(
							StatusCode::INTERNAL_SERVER_ERROR,
							format!("Meta error: {e}"),
						)
					})?,
				)
			},
		};
		let recorded = {
			let mut db = db.write().unwrap();
			let joined = db
				.id_by_hash(&b3)
				.and_then(|id| {
					if !filename.is_empty()
						&& db
							.get(id)
							.is_some_and(|m| m.read().unwrap().name.is_empty())
					{
						// Through `DB::patch`, so the spine and the journal see it too
						db.patch(id, Some(filename.clone()), None, None).ok();
					}
					db.add_owner(id, user_claims.user.clone())
				})
				.is_some();
			let recorded = joined
				|| match meta {
					// Ours (fresh, or a kept temp about to step in), or still
					// in the store: on record from here
					Some(meta) if landing.is_some() || dest.exists() => {
						let id = db.new_id();
						db.add(
							Media {
								id,
								name: filename,
								counted: false,
								meta,
								arrival: Some(arrival.clone()),
								..Default::default()
							},
							user_claims.user.clone(),
						);
						true
					},
					_ => false,
				};
			if let Some(l) = &landing
				&& let Err(e) = store::settle(l)
			{
				log::error!("Couldn't settle the temp for blob {}: {e}", b3.hex());
			}
			recorded
		};
		if !recorded {
			refused.push(Refused {
				hash: b3.hex(),
				why: "Those bytes left while you were sending them — send them again.".into(),
			});
			continue;
		}
		landed.push(b3.hex());
	}

	// The batch lane's promise: thousands of parts, one fsync — durable
	// before the answer says "landed" — and a nudge so the debounced seal
	// follows in seconds
	db.read().unwrap().persist_barrier();
	crate::serve::conf().notify_saved();

	// One row per call — a batch can be thousands of parts; the id column
	// carries how many landed
	log_actor_id_bytes(
		"media_ingest_blobs",
		ip.0,
		&user_claims.user,
		landed.len() as u64,
		total_bytes,
	);

	if !landed.is_empty() {
		// Fresh kept records have no probe yet — wake the probe-only pass
		// (docs/lanli.md, ask #2), and tell the fanout something landed.
		// Unscoped: it carries a fact's *name*, never a fact.
		crate::db::probe::nudge();
		tx_resource.send("ingest/blobs".into()).ok();
	}

	Ok(Json(BlobsOut { landed, refused }))
}

#[derive(Deserialize)]
pub struct TreeEntryIn {
	path: String,
	kind: EntryKind,
	#[serde(default)]
	size: u64,
	/// Nanoseconds since epoch, as the source machine reports it.
	#[serde(default)]
	mtime: u64,
	/// Files only, and optional even there: the tree is provenance — the
	/// blob may land in a later batch, or the file was skipped by rule.
	#[serde(default)]
	blake3: Option<BlobHash>,
}
#[derive(Deserialize)]
pub struct TreeIn {
	host: String,
	root: String,
	entries: Vec<TreeEntryIn>,
}
#[derive(Serialize)]
pub struct TreeOut {
	created: usize,
	updated: usize,
}

/// Takes a spooled `.part` with it on drop — including the drop nobody
/// writes code after: the handler future dying with its client mid-stream.
/// [`store::land`] moves the file, or keeps it for [`store::settle`] to
/// move or remove under the record's guard; after either this is a no-op.
/// Every other exit is a crash this cleans up at once instead of leaving
/// for the next boot's [`crate::db::def::clean_parts`].
struct TempGuard(std::path::PathBuf);
impl Drop for TempGuard {
	fn drop(&mut self) { std::fs::remove_file(&self.0).ok(); }
}

/// Splits a path into tree components, refusing anything that walks.
fn components(path: &str) -> Result<Vec<&str>, (StatusCode, String)> {
	let comps: Vec<&str> = path
		.split('/')
		.filter(|c| !c.is_empty() && *c != ".")
		.collect();
	if comps.iter().any(|c| *c == "..") {
		return Err((
			StatusCode::BAD_REQUEST,
			format!("'{path}' isn't a path I can journal — no '..' in it."),
		));
	}
	Ok(comps)
}

/// The journal: entries land under `hosts/<host>/<root>/…`, implicit dirs
/// created on the way, existing entries updated in place (the inode keeps
/// its id; receipts are the history).
pub async fn tree(
	Extension(db): Extension<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	Extension(tx_resource): Extension<ResourceSender>,
	ip: ClientIp,
	Json(body): Json<TreeIn>,
) -> Result<Json<TreeOut>, (StatusCode, String)> {
	logged_in(&user_claims)?;
	if body.entries.len() > MAX_BATCH {
		return Err((
			StatusCode::BAD_REQUEST,
			format!("That's a lot — send up to {MAX_BATCH} entries per call."),
		));
	}
	let host = body.host.trim();
	if host.is_empty() || host.contains('/') {
		return Err((
			StatusCode::BAD_REQUEST,
			"Tell me which machine this is — a hostname, no slashes.".into(),
		));
	}
	let root_comps = components(&body.root)?;
	let is_receipts = root_comps.first() == Some(&".receipts");

	let (mut created, mut updated) = (0, 0);
	let mut refused: Option<(StatusCode, String)> = None;
	{
		let mut db = db.write().unwrap();
		let user = user_claims.user.as_str();
		'journal: {
			let tree = db.tree_mut();
			let base = match tree.ensure_path(
				Tree::root(),
				["hosts", host].into_iter().chain(root_comps),
				user,
			) {
				Ok(v) => v,
				Err(e) => {
					refused = Some((StatusCode::BAD_REQUEST, e));
					break 'journal;
				},
			};
			for entry in &body.entries {
				let comps = match components(&entry.path) {
					Ok(v) => v,
					Err(e) => {
						refused = Some(e);
						break 'journal;
					},
				};
				let Some((name, dirs)) = comps.split_last() else {
					refused = Some((
						StatusCode::BAD_REQUEST,
						format!(
							"'{}' isn't a path I can journal — it names nothing.",
							entry.path
						),
					));
					break 'journal;
				};
				let parent = match tree.ensure_path(base, dirs.iter().copied(), user) {
					Ok(v) => v,
					Err(e) => {
						refused = Some((StatusCode::BAD_REQUEST, e));
						break 'journal;
					},
				};
				match tree.upsert(
					parent,
					name,
					Stat {
						kind: entry.kind,
						blob: entry.blake3,
						size: entry.size,
						mtime: entry.mtime,
					},
					user,
				) {
					Ok((_, true)) => created += 1,
					Ok((_, false)) => updated += 1,
					Err(e) => {
						refused = Some((StatusCode::BAD_REQUEST, e));
						break 'journal;
					},
				}
			}
		}
		// One commit for the whole batch — and on a refusal too: what landed
		// before the bad entry is in memory either way, and the spine must
		// not disagree with it
		db.flush_tree(&user_claims.user);
	}
	// Durable either way; this wakes the debounced seal
	crate::serve::conf().notify_saved();
	if let Some(err) = refused {
		return Err(err);
	}

	// One row per call; the id column carries how many entries it journaled
	log_actor_id(
		"media_ingest_tree",
		ip.0,
		&user_claims.user,
		(created + updated) as u64,
	);
	// Receipts converge with an event pointing at each one (docs/anchor.md
	// §seam census) — the audit trail is content-addressed end to end.
	if is_receipts {
		for entry in &body.entries {
			if let Some(hash) = &entry.blake3 {
				log_actor_subject("media_ingest_receipt", ip.0, &user_claims.user, &hash.hex());
			}
		}
	}

	if created + updated > 0 {
		// The tree moved — the librarian's watcher re-sweeps off this ping.
		// Unscoped: it carries a fact's *name*, never a fact.
		tx_resource.send("ingest/tree".into()).ok();
	}

	Ok(Json(TreeOut { created, updated }))
}

#[cfg(test)]
mod tests {
	use std::{
		fs,
		net::{IpAddr, Ipv4Addr},
		sync::{Arc, RwLock},
	};

	use axum::{body::Body, extract::FromRequest};
	use serde_json::{Value, json};

	use super::*;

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

	fn hex_of(data: &[u8]) -> String { blake3::hash(data).to_hex().to_string() }

	/// Lands `data` in the store directly, like a finished upload did — and
	/// no record: what a crash between a land and its add leaves.
	fn land(data: &[u8]) -> BlobHash {
		let b3 = BlobHash::from(blake3::hash(data));
		let temp =
			std::path::Path::new(MEDIA_FOLDER.as_str()).join(format!("{}.part", b3.hex()));
		fs::create_dir_all(temp.parent().unwrap()).unwrap();
		fs::write(&temp, data).unwrap();
		store::settle(&store::land(&temp, &b3).unwrap()).unwrap();
		b3
	}

	/// A multipart body: each part `(name, filename, bytes)`.
	async fn multipart_of(parts: &[(&str, Option<&str>, &[u8])]) -> Multipart {
		let boundary = "ingest_test_boundary";
		let mut body = Vec::new();
		for (name, filename, bytes) in parts {
			let filename = filename
				.map(|f| format!("; filename=\"{f}\""))
				.unwrap_or_default();
			body.extend_from_slice(
				format!(
					"--{boundary}\r\nContent-Disposition: form-data; \
					 name=\"{name}\"{filename}\r\nContent-Type: \
					 application/octet-stream\r\n\r\n"
				)
				.as_bytes(),
			);
			body.extend_from_slice(bytes);
			body.extend_from_slice(b"\r\n");
		}
		body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
		let req = axum::http::Request::builder()
			.header(
				"content-type",
				format!("multipart/form-data; boundary={boundary}"),
			)
			.body(Body::from(body))
			.unwrap();
		Multipart::from_request(req, &()).await.unwrap()
	}

	fn resource_tx() -> ResourceSender { tokio::sync::broadcast::channel(8).0 }

	async fn post_blobs(
		db: &LockedAtomic<DB>,
		as_user: &str,
		parts: &[(&str, Option<&str>, &[u8])],
	) -> BlobsOut {
		blobs(
			Extension(db.clone()),
			Extension(user(as_user)),
			Extension(resource_tx()),
			test_ip(),
			axum::http::HeaderMap::new(),
			multipart_of(parts).await,
		)
		.await
		.map(|Json(v)| v)
		.expect("the batch should be answered, refusals ride the reply")
	}

	async fn post_tree(db: &LockedAtomic<DB>, as_user: &str, body: Value) -> TreeOut {
		tree(
			Extension(db.clone()),
			Extension(user(as_user)),
			Extension(resource_tx()),
			test_ip(),
			Json(serde_json::from_value(body).unwrap()),
		)
		.await
		.map(|Json(v)| v)
		.expect("the journal should be accepted")
	}

	/// Anchored means on record. Bytes in the store with no record — a land
	/// whose add never came — are asked for again, and the re-send is what
	/// gets them their record back (MEDIA-4's other half: an orphan heals
	/// on the next run instead of waiting for the sweep).
	#[tokio::test]
	async fn have_answers_the_missing_subset() {
		let db = new_db();
		let data = b"have: already anchored";
		let known = hex_of(data);
		post_blobs(&db, "ingester", &[(&known, None, data)]).await;
		let unknown = hex_of(b"have: never sent");
		let orphan_data = b"have: landed, never recorded";
		let orphan = land(orphan_data).hex();

		let ask = |hashes: Vec<String>| {
			have(
				Extension(db.clone()),
				Extension(user("ingester")),
				Json(HaveIn { hashes }),
			)
		};
		let Json(out) = ask(vec![known, unknown.clone(), orphan.clone()])
			.await
			.unwrap();
		assert_eq!(
			out.missing,
			vec![unknown, orphan.clone()],
			"only the unrecorded half"
		);

		// The re-send births the orphan's record; then it's had
		let out = post_blobs(&db, "ingester", &[(&orphan, None, orphan_data)]).await;
		assert_eq!(out.landed, vec![orphan.clone()]);
		assert!(
			db.read()
				.unwrap()
				.id_by_hash(&orphan.parse().unwrap())
				.is_some(),
			"on record now"
		);
		let Json(out) = ask(vec![orphan]).await.unwrap();
		assert!(out.missing.is_empty());

		// And garbage is named, not guessed at
		let err = ask(vec!["not-a-hash".into()]).await;
		assert_eq!(err.err().map(|(s, _)| s), Some(StatusCode::BAD_REQUEST));
	}

	#[tokio::test]
	async fn the_doors_need_a_login() {
		let db = new_db();
		let err = have(
			Extension(db.clone()),
			Extension(user("public")),
			Json(HaveIn { hashes: vec![] }),
		)
		.await
		.err()
		.map(|(s, _)| s);
		assert_eq!(err, Some(StatusCode::FORBIDDEN));

		let err = blobs(
			Extension(db.clone()),
			Extension(user("public")),
			Extension(resource_tx()),
			test_ip(),
			axum::http::HeaderMap::new(),
			multipart_of(&[]).await,
		)
		.await
		.err()
		.map(|(s, _)| s);
		assert_eq!(err, Some(StatusCode::FORBIDDEN));

		let err = tree(
			Extension(db.clone()),
			Extension(user("public")),
			Extension(resource_tx()),
			test_ip(),
			Json(TreeIn {
				host: "laptop".into(),
				root: "/".into(),
				entries: vec![],
			}),
		)
		.await
		.err()
		.map(|(s, _)| s);
		assert_eq!(err, Some(StatusCode::FORBIDDEN));
	}

	/// A landed batch births `kept` records: owned by the caller, bytes in
	/// the fanout — and invisible: no gallery, no quota, no planner tick.
	#[tokio::test]
	async fn blobs_birth_kept_records_invisible_everywhere() {
		let db = new_db();
		let (a, b) = (b"blobs: first file".as_slice(), b"blobs: second".as_slice());
		let out = post_blobs(&db, "keeper", &[
			(&hex_of(a), Some("first.txt"), a),
			(&hex_of(b), None, b),
		])
		.await;
		assert_eq!(out.landed, vec![hex_of(a), hex_of(b)]);
		assert!(out.refused.is_empty());

		let db = db.read().unwrap();
		for data in [a, b] {
			let b3 = BlobHash::from(blake3::hash(data));
			assert_eq!(fs::read(store::path(&b3)).unwrap(), data, "bytes anchored");
			let media = db.get_by_hash(&b3).expect("a record was born");
			let media = media.read().unwrap();
			assert!(!DB::on_the_counter(&media), "born off the counter");
			assert!(db.is_owner(media.id, "keeper"));
		}
		assert_eq!(
			db.get(
				db.get_by_hash(&BlobHash::from(blake3::hash(a)))
					.unwrap()
					.read()
					.unwrap()
					.id
			)
			.unwrap()
			.read()
			.unwrap()
			.name,
			"first.txt"
		);
		assert!(db.get_all("keeper").is_empty(), "no gallery view");
		assert_eq!(db.user_stats("keeper").size, 0, "no quota");
		assert_eq!(db.tasks_len(), 0, "never ticked");
	}

	/// A part whose bytes don't hash to its name is refused, by name, and
	/// the honest part in the same batch still lands.
	#[tokio::test]
	async fn a_lying_part_is_refused_the_rest_still_lands() {
		let db = new_db();
		let honest = b"refusal: the honest bytes".as_slice();
		let claimed = hex_of(b"refusal: what the liar promised");
		let out = post_blobs(&db, "keeper", &[
			(&claimed, None, b"refusal: not those bytes"),
			(&hex_of(honest), None, honest),
		])
		.await;

		assert_eq!(out.landed, vec![hex_of(honest)]);
		assert_eq!(out.refused.len(), 1);
		assert_eq!(out.refused[0].hash, claimed);
		assert!(
			!store::path(&claimed.parse().unwrap()).exists(),
			"nothing lands under a lying name"
		);
		// A part that isn't named by a hash at all is refused too
		let out = post_blobs(&db, "keeper", &[("file", None, b"unnamed")]).await;
		assert!(out.landed.is_empty());
		assert_eq!(out.refused[0].hash, "file");
	}

	/// Re-posting is `landed` again (never an error), dedup adds owners,
	/// and an already-curated record is never flipped back to the attic.
	#[tokio::test]
	async fn reposting_is_idempotent_and_dedup_adds_owners() {
		let db = new_db();
		let data = b"idempotent: same bytes twice".as_slice();
		let hex = hex_of(data);

		let out = post_blobs(&db, "first", &[(&hex, None, data)]).await;
		assert_eq!(out.landed, vec![hex.clone()]);
		let id = {
			let db = db.read().unwrap();
			let media = db.get_by_hash(&BlobHash::from(blake3::hash(data))).unwrap();
			let id = media.read().unwrap().id;
			assert!(!DB::on_the_counter(&media.read().unwrap()));
			id
		};

		// Again, as somebody else: landed, same record, one more owner
		let out = post_blobs(&db, "second", &[(&hex, None, data)]).await;
		assert_eq!(out.landed, vec![hex.clone()]);
		assert!(out.refused.is_empty(), "a re-post is not an error");
		{
			let db = db.read().unwrap();
			assert!(db.is_owner(id, "first"));
			assert!(db.is_owner(id, "second"));
		}

		// Promote it, ingest the same bytes again — the gallery keeps it
		db.write().unwrap().put_on_the_counter(id, true).unwrap();
		let curated_data = data;
		post_blobs(&db, "third", &[(&hex, None, curated_data)]).await;
		let db = db.read().unwrap();
		assert!(
			DB::on_the_counter(&db.get(id).unwrap().read().unwrap()),
			"ingest never takes a record off the counter"
		);
		assert!(db.is_owner(id, "third"));
	}

	/// The journal: `hosts/<host>/<root>/…`, implicit dirs on the way, the
	/// blob hash recorded whether or not the store holds it.
	#[tokio::test]
	async fn tree_journals_under_hosts_with_implicit_dirs() {
		let db = new_db();
		let unheld = hex_of(b"tree: bytes that never landed");
		let out = post_tree(
			&db,
			"alice",
			json!({
				"host": "laptop",
				"root": "/home/alice",
				"entries": [
					{"path": "docs/notes/todo.md", "kind": "file", "size": 12, "mtime": 5_000_000_000u64, "blake3": unheld},
					{"path": "pics", "kind": "dir"},
					{"path": "link", "kind": "symlink", "size": 0, "mtime": 1},
				]
			}),
		)
		.await;
		assert_eq!((out.created, out.updated), (3, 0));

		let db = db.read().unwrap();
		let tree = db.tree();
		let home =
			["hosts", "laptop", "home", "alice"]
				.iter()
				.fold(Tree::root(), |cur, name| {
					let id = tree.lookup(cur, name).expect("the spine of the path");
					assert_eq!(tree.stat(id).unwrap().kind, EntryKind::Dir);
					id
				});
		assert_eq!(tree.readdir(home).count(), 3, "docs, link, pics");

		let docs = tree.lookup(home, "docs").unwrap();
		let notes = tree.lookup(docs, "notes").unwrap();
		assert_eq!(
			tree.stat(notes).unwrap().kind,
			EntryKind::Dir,
			"implicit dirs are dirs"
		);
		let todo = tree.stat(tree.lookup(notes, "todo.md").unwrap()).unwrap();
		assert_eq!(todo.kind, EntryKind::File);
		assert_eq!(todo.size, 12);
		assert_eq!(todo.mtime, 5_000_000_000);
		assert_eq!(
			todo.blob,
			Some(unheld.parse().unwrap()),
			"provenance, not a referential-integrity gate"
		);
		assert_eq!(todo.provenance, "alice");
		assert_eq!(
			tree.stat(tree.lookup(home, "link").unwrap()).unwrap().kind,
			EntryKind::Symlink
		);
	}

	/// Re-ingesting the same paths updates in place: same inodes, fresh
	/// facts, no duplicate slots.
	#[tokio::test]
	async fn reingesting_a_tree_updates_in_place() {
		let db = new_db();
		let body = |size: u64| {
			json!({
				"host": "pc",
				"root": "/data",
				"entries": [
					{"path": "a/file.bin", "kind": "file", "size": size, "mtime": size},
					{"path": "b", "kind": "dir"},
				]
			})
		};
		let out = post_tree(&db, "bob", body(1)).await;
		assert_eq!((out.created, out.updated), (2, 0));
		let id = {
			let db = db.read().unwrap();
			let tree = db.tree();
			let data = tree.lookup(Tree::root(), "hosts").unwrap();
			let data = tree.lookup(data, "pc").unwrap();
			let data = tree.lookup(data, "data").unwrap();
			let a = tree.lookup(data, "a").unwrap();
			tree.lookup(a, "file.bin").unwrap()
		};

		let out = post_tree(&db, "bob", body(2)).await;
		assert_eq!((out.created, out.updated), (0, 2), "an upsert, not a copy");

		let db = db.read().unwrap();
		let tree = db.tree();
		let entry = tree.stat(id).expect("the inode survived the re-ingest");
		assert_eq!((entry.size, entry.mtime), (2, 2), "updated in place");
		let data = tree.lookup(Tree::root(), "hosts").unwrap();
		let data = tree.lookup(data, "pc").unwrap();
		let data = tree.lookup(data, "data").unwrap();
		assert_eq!(tree.readdir(data).count(), 2, "no duplicate slots");
	}

	/// MEDIA-1's shape end to end: two machines ingesting one photo at
	/// once. Both can miss the dedup check (a read guard, then landing
	/// and sniffing across awaits) and both reach the add — one record
	/// must come out of it, with both as owners, never two for one blob.
	#[tokio::test]
	async fn two_ingests_of_one_photo_make_one_record() {
		let db = new_db();
		let data = vec![0x51u8; 1 << 16];
		let hex = hex_of(&data);
		let part = [(hex.as_str(), Some("sunset.jpg"), data.as_slice())];
		let (laptop, phone) = tokio::join!(
			post_blobs(&db, "laptop", &part),
			post_blobs(&db, "phone", &part),
		);
		assert_eq!(laptop.landed, vec![hex.clone()]);
		assert_eq!(phone.landed, vec![hex.clone()]);

		let db = db.read().unwrap();
		let b3: BlobHash = hex.parse().unwrap();
		let record = db
			.get_by_hash(&b3)
			.expect("a record was born")
			.read()
			.unwrap()
			.id;
		let ids = |owner: &str| {
			db.owned(owner)
				.iter()
				.map(|m| m.read().unwrap().id)
				.collect::<Vec<_>>()
		};
		assert_eq!(ids("laptop"), vec![record], "one record for the laptop");
		assert_eq!(
			ids("phone"),
			vec![record],
			"…and the same one for the phone"
		);
	}

	/// `docs/kurji.md`'s seam 1, item 1: "kurji keeps records for
	/// everything the pool holds, not just gallery kinds" — already true,
	/// pinned rather than built. Neither door has ever gated by kind: a
	/// `.rs`, a `.pdf` and a `.zip`, through the ingest door and the
	/// upload door alike, each become a record with its facts.
	#[tokio::test]
	async fn every_kind_lands_through_both_doors_no_kind_gate() {
		let db = new_db();
		let files: [(&str, &[u8]); 3] = [
			("main.rs", b"fn main() { println!(\"a source file\"); }"),
			("doc.pdf", b"%PDF-1.4\nnot a real pdf, just bytes"),
			("archive.zip", b"PK\x03\x04not a real zip, just bytes"),
		];

		// The ingest door: one batch, one part per kind
		let hexes: Vec<String> = files.iter().map(|(_, data)| hex_of(data)).collect();
		let parts: Vec<(&str, Option<&str>, &[u8])> = hexes
			.iter()
			.zip(&files)
			.map(|(hex, (name, data))| (hex.as_str(), Some(*name), *data))
			.collect();
		let out = post_blobs(&db, "keeper", &parts).await;
		assert_eq!(out.landed.len(), 3, "no kind was refused");
		assert!(out.refused.is_empty());
		for (_, data) in &files {
			let b3 = BlobHash::from(blake3::hash(data));
			let media = db
				.read()
				.unwrap()
				.get_by_hash(&b3)
				.expect("a record was born, whatever the kind");
			assert!(
				media.read().unwrap().arrival.is_some(),
				"the provenance fact landed too"
			);
		}

		// The upload door: the same three kinds, one at a time — distinct
		// bytes from the ingest door's, so dedup doesn't fold this into
		// the off-the-counter records just born above
		let uploads: [(&str, &[u8]); 3] = [
			(
				"main.rs",
				b"fn main() { println!(\"a different source file\"); }",
			),
			("doc.pdf", b"%PDF-1.4\na different not-really-a-pdf"),
			("archive.zip", b"PK\x03\x04a different not-really-a-zip"),
		];
		let tx = resource_tx();
		for (name, data) in &uploads {
			let mut headers = axum::http::HeaderMap::new();
			headers.insert(
				axum::http::header::CONTENT_DISPOSITION,
				format!("attachment; filename=\"{name}\"").parse().unwrap(),
			);
			let posted = crate::ends::media_post(
				Extension(db.clone()),
				Extension(tx.clone()),
				Extension(user("uploader")),
				test_ip(),
				headers,
				Body::from(data.to_vec()),
			)
			.await;
			assert!(posted.is_ok(), "{name} was refused for its kind");
		}
		assert_eq!(
			db.read().unwrap().get_all("uploader").len(),
			3,
			"all three landed as gallery records"
		);
	}

	/// The seam's own gate, verbatim from `docs/kurji.md`: "a whole-home
	/// ingest leaves the gallery view identical and mints zero thumbs
	/// until a view or mount asks." A whole-home-shaped ingest (mixed
	/// kinds, several files) changes nothing about what the uploader's
	/// gallery already showed and mints nothing; one prewarm ask — the
	/// demand signal a rendered page or a mount's fault-in sends — mints
	/// exactly what was asked for, and nothing else.
	#[tokio::test]
	async fn a_whole_home_ingest_mints_nothing_until_asked() {
		let db = new_db();

		// The gallery already has one upload of its own
		let tx = resource_tx();
		let gallery_photo = b"the uploader's own photo".to_vec();
		assert!(
			crate::ends::media_post(
				Extension(db.clone()),
				Extension(tx.clone()),
				Extension(user("keeper")),
				test_ip(),
				axum::http::HeaderMap::new(),
				Body::from(gallery_photo),
			)
			.await
			.is_ok(),
			"the upload lands"
		);
		let gallery_before: Vec<MediaId> = db
			.read()
			.unwrap()
			.get_all("keeper")
			.iter()
			.map(|m| m.read().unwrap().id)
			.collect();
		assert_eq!(gallery_before.len(), 1, "one gallery record to start");

		// A whole-home-shaped ingest: many files, mixed kinds, all at once —
		// nineteen plain files that sniff to no known kind, and one real
		// picture, so the "one ask mints exactly what was asked for" half
		// has something to mint
		let mut png_bytes = std::io::Cursor::new(Vec::new());
		image::ImageBuffer::from_pixel(8, 8, image::Rgb([200u8, 40, 10]))
			.write_to(&mut png_bytes, image::ImageFormat::Png)
			.unwrap();
		let mut home: Vec<(String, Vec<u8>)> = (0..19)
			.map(|i| {
				let data = format!("home file #{i}, {}", "x".repeat(i)).into_bytes();
				(hex_of(&data), data)
			})
			.collect();
		let picture = png_bytes.into_inner();
		home.push((hex_of(&picture), picture));
		let parts: Vec<(&str, Option<&str>, &[u8])> = home
			.iter()
			.enumerate()
			.map(|(i, (hex, data))| {
				let name = if i == home.len() - 1 {
					"photo.png"
				} else {
					"note.txt"
				};
				(hex.as_str(), Some(name), data.as_slice())
			})
			.collect();
		let out = post_blobs(&db, "keeper", &parts).await;
		assert_eq!(out.landed.len(), 20, "the whole home landed");

		// The gate: the gallery view is identical, and nothing was minted
		let gallery_after: Vec<MediaId> = db
			.read()
			.unwrap()
			.get_all("keeper")
			.iter()
			.map(|m| m.read().unwrap().id)
			.collect();
		assert_eq!(
			gallery_after, gallery_before,
			"the gallery view is byte-identical after the ingest"
		);
		assert_eq!(
			db.read().unwrap().tasks_len(),
			0,
			"zero conversions minted by the ingest"
		);

		// One ask — a view rendering a page, or a mount faulting in — mints
		// exactly what was asked for: the picture's own two policy
		// versions ([`INITIAL_VERSIONS`]'s "image" entry), nothing about
		// the other nineteen home files or the gallery photo
		let (asked_hex, _) = home.last().unwrap();
		let asked_id = db
			.read()
			.unwrap()
			.get_by_hash(&asked_hex.parse().unwrap())
			.unwrap()
			.read()
			.unwrap()
			.id;
		db.write().unwrap().prewarm(&[asked_id]);
		assert_eq!(
			db.read().unwrap().tasks_len(),
			2,
			"exactly this record's own policy versions, nothing else"
		);
	}
}
