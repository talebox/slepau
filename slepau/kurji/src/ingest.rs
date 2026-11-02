//! The ingest doors (docs/anchor.md, "The ingest" — M1's media half):
//!
//! - `POST /ingest/have` — the have-protocol: a batch of hashes in, the
//!   missing subset out. On the second machine this is the whole trick.
//!   Had means *you* have it: a record you own, not merely a blob this box
//!   holds — a hash is an address, never a key to somebody else's content
//!   (`docs/kurji.md`, "The household stance").
//! - `POST /ingest/blobs` — batched blob landing: multipart, each part
//!   named by the blake3 of its bytes, hashed as it streams and verified
//!   before it's named, idempotent by content address. Every landed blob
//!   gets a `kept` record — the attic: never ticked, invisible to the
//!   gallery and the quota.
//! - `POST /ingest/blob/{hash}` — one blob in slices (`?size=…&offset=…`,
//!   raw bytes ≤ one batch's worth): the resumable lane for content too
//!   big to ride a batch. The in-flight part keeps a stable, hash-derived
//!   name, so a kill is answered by sending again — a slice at the wrong
//!   offset is told where to pick up (409). Same land, same records,
//!   same idempotence.
//! - `POST /ingest/tree` — the journal: entries under a machine root,
//!   provenance not a referential-integrity gate, upserted in place. The
//!   `.receipts` leg is also where a run's receipt lands, and with it the
//!   run's rich end ([`DB::note_run_receipt`]).
//! - `GET /machines` and `POST /machines/rename` ([`machines`],
//!   [`machine_rename`]) — the asker's own machines (id, nice name, last
//!   seen: `dacru machines`) and the relabel that moves nothing.
//! - `POST /ingest/end` — the run's end, said in one empty request
//!   ([`end`]): a lease's cheap accelerator, never its truth.
//!
//! All of them are logged-in-user doors — dacru speaks them with its
//! owner's token, like any client.
//!
//! **The machine is a key, not a hostname** (`docs/anchor.md`, "The
//! spine"; `docs/kurji.md`, "The mount contract"). dacru mints one device
//! key per install and presents it on every keyed ingest: the machine id
//! is a proquint of the public half ([`client::secret::device_id`]), the
//! tree slot is that id (`hosts/<device id>`), and the hostname rides as
//! the **label** on the machine root entry — display metadata, never a
//! path, so a hostname change relabels and never mints a second tree.
//!
//! The wire is frozen: the `POST /ingest/tree` body gains optional
//! `adopt`, `device`, `key` and `proof`. The last three are all-or-nothing
//! (`device_id(key) == device` and a signature over
//! `machine_proof_body(device, run)`, where `run` is the call's `X-Batch`
//! — the one spelling both ends sign and check); a call that presents none
//! of them is the pre-keying road below. `adopt` is the owner's explicit
//! yes, and nothing on the wire spells `--as`: that flag just presents a
//! different `host`.
//!
//! The account that first ingested a tree owns it
//! ([`crate::db::tree::Entry`]'s `provenance`), and only it may extend or
//! adopt it — `hosts/` lists *your* machines.
//! A second key meeting a taken label is refused with both roads:
//! `dacru ingest --adopt <name>` (the owner's yes: it moves the key to this
//! install, the old install's next ingest is refused by the journaled
//! [`Adoption`], which records `{at, by, from_id, from_key}` on the entry
//! and makes a mistaken adopt visible and re-adoptable) or `--as <new
//! name>` (a new tree; nothing auto-suffixes). A pre-keying tree
//! (`hosts/<hostname>`, no key) is claimed by its owner's first keyed
//! ingest — the slot moves to the id, the claim journaled — and refused to
//! everyone else.
//!
//! **Still owed, named:** an ingest never removes rows, so tombstones are
//! not built — a machine tree and its entries only ever move or update;
//! rewind (prior pointers per entry) is slice 2 (`docs/dacru.md`).

use auth::UserClaims;
use axum::{
	Extension, Json,
	body::Body,
	extract::{Multipart, Path, Query, State},
};
use client::{
	batch::machine_proof_body,
	secret::{device_id, verify},
};
use common::{
	client_ip::ClientIp,
	socket::ResourceSender,
	utils::{LockRecover, LockedAtomic, MutexRecover, get_secs},
	vreji::{log_actor_id, log_actor_id_bytes, log_actor_subject},
};
use hyper::StatusCode;
use kurji::media_folder;
use pool::{Pool, seal::Address};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};

use crate::{
	db::{
		DB, Media, MediaId, blobs as store,
		meta::{BlobHash, FileMeta},
		tree::{Adoption, EntryId, EntryKind, MachineSpec, Stat, Tree},
	},
	ends::{logged_in, sanitize_filename},
};

/// One call is one bite: hashes for `have`, entries for `tree`, multipart
/// parts for `blobs`.
const MAX_BATCH: usize = 10_000;

#[derive(Deserialize)]
pub struct HaveIn {
	hashes: Vec<String>,
}
#[derive(Serialize)]
pub struct HaveOut {
	missing: Vec<String>,
}

/// **Every call of a run**: the box heard from it, so its lease resets
/// ([`DB::note_run_call`]), and the plan its caller announced —
/// `X-Batch-Files`/`X-Batch-Bytes` beside `X-Batch`, from the caller's own
/// count of what it set out to send — is kept **once per run**
/// ([`DB::note_run_call`]'s first-sight rule).
///
/// The four ingest doors call it, and so does the drop door
/// (`crate::ends::media_post`): a browser's own drop announces the same
/// two numbers on every file of its batch
/// (`web/common/stores/media.ts`), and one helper keeps both lanes'
/// plans and clocks the same way. The end door ([`end`]) is the one door
/// that does not: it says the run is over ([`DB::note_run_end`]).
///
/// A caller that cannot say omits the plan headers (a mount's
/// write-through, a `watch` cycle's per-folder send, an older client, a
/// single-file `post` that carries no `X-Batch` at all) and an empty run
/// id is not a run: both leave the map alone — the run row omits its plan
/// fields and counts "so far", never a zero denominator. Garbage reads as
/// absence too ([`crate::db::plans::plan_of`]).
pub(crate) fn note_run(
	db: &LockedAtomic<DB>,
	headers: &axum::http::HeaderMap,
	owner: &str,
) {
	let run = crate::db::Arrival::batch_of(headers);
	if run.is_empty() {
		return;
	}
	let (files, bytes) = crate::db::plans::plan_of(headers);
	db.wlock().note_run_call(owner, &run, files, bytes);
}

/// The have-protocol: which of these hashes aren't anchored here yet?
///
/// Anchored means *on record, for you*: the index (`by_hash`, one lookup
/// a hash) is the truth, not a stat on the fanout — and the record has to
/// be one the asker owns. Bytes a housemate uploaded are missing as far
/// as this door is concerned, and the client sends them; that is the
/// honest cost of joining content somebody else brought here, because a
/// hash is not a key to it (`record_landed`, the hardening plan's D1).
/// The second-machine trick is untouched: same person, new box, same
/// owner — the answer is "had", and nothing crosses the wire.
///
/// A blob the store holds with no record — a land whose add never came —
/// is an orphan the boot sweep collects past its grace
/// ([`crate::db::def::orphan_sweep`]); asking for it again is what gets it
/// its record back on the very next run.
pub async fn have(
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	headers: axum::http::HeaderMap,
	Json(body): Json<HaveIn>,
) -> Result<Json<HaveOut>, (StatusCode, String)> {
	logged_in(&user_claims, "ingest")?;
	note_run(&db, &headers, &user_claims.user);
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
		let db = db.rlock();
		hashes
			.into_iter()
			.filter(|b3| !owns_bytes(&db, b3, &user_claims.user))
			.map(|b3| b3.hex())
			.collect()
	};
	Ok(Json(HaveOut { missing }))
}

#[derive(Serialize)]
pub struct EndOut {
	/// The run the box marked as ended.
	run: String,
	/// The **server** clock it was marked with, unix seconds.
	ended: u64,
}

/// The run's end (`docs/ingest_status.md` §5): one authenticated request
/// with the run's `X-Batch` and an empty body, and the box stamps the run
/// as done at its own clock. The cheapest door here — no body, no bytes,
/// no tree.
///
/// **It is the lease's accelerator, not its truth.** A caller that can say
/// it should (dacru's verbs, the browser's own drop), and a lost one costs
/// time, never truth: the run's lease ages past
/// [`crate::db::plans::quiet_secs`] and the box calls it `stopped` on its
/// own. Duplicates are harmless (a duplicate end is a no-op), and the last
/// word wins: any later call of the same run — a receipt's tree leg, a
/// resumed send — re-opens it, and a run that speaks again is live again.
///
/// A missing run id is not a run: there is nothing to end, and guessing
/// one would stamp somebody else's.
pub async fn end(
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	headers: axum::http::HeaderMap,
) -> Result<Json<EndOut>, (StatusCode, String)> {
	logged_in(&user_claims, "ingest")?;
	let run = crate::db::Arrival::batch_of(&headers);
	if run.is_empty() {
		return Err((
			StatusCode::BAD_REQUEST,
			"Tell me which run ends — its X-Batch, please.".into(),
		));
	}
	let ended = db.wlock().note_run_end(&user_claims.user, &run);
	Ok(Json(EndOut { run, ended }))
}

#[derive(Serialize)]
pub struct ShownOut {
	/// The run whose card was shown.
	run: String,
	/// The **server** clock of the first time it was, unix seconds — the same
	/// number a duplicate call answers with.
	shown: u64,
}

/// The run's card was shown (`docs/ingest_status.md` §4): one authenticated
/// request with the run's `X-Batch` and an empty body, and the box keeps the
/// member's own word about it — **once**, for that member and that run,
/// whichever of their devices says it first.
///
/// This is what makes an announcement an announcement: the island's memory
/// dies with the mount, and one person reads the same library from a phone
/// and a laptop, so "I have seen this" cannot live in the page that saw it.
/// It is **not a call of the run** ([`DB::note_run_shown`]): a glance moves no
/// lease, and a run whose end has been shown is news no more. Idempotent and
/// safe to lose — a lost ack costs one more card, never a run.
///
/// A missing run id is not a run: there is nothing to mark, and guessing one
/// would quiet somebody else's card.
pub async fn shown(
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	headers: axum::http::HeaderMap,
) -> Result<Json<ShownOut>, (StatusCode, String)> {
	logged_in(&user_claims, "ingest")?;
	let run = crate::db::Arrival::batch_of(&headers);
	if run.is_empty() {
		return Err((
			StatusCode::BAD_REQUEST,
			"Tell me which run's card — its X-Batch, please.".into(),
		));
	}
	let shown = db.wlock().note_run_shown(&user_claims.user, &run);
	Ok(Json(ShownOut { run, shown }))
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

/// The one answer for bytes that vanished between the land and the record.
const LEFT_MEANWHILE: &str =
	"Those bytes left while you were sending them — send them again.";

/// The one answer for a hash somebody hoped would open by itself.
const SEND_THE_BYTES: &str =
	"Send the file itself — its name alone doesn't open it here.";

/// Is this person already on the record for these bytes?
///
/// The whole of the trust boundary the ingest doors keep (the hardening
/// plan's D1). Owning a record for the content is what makes a hash yours
/// to skip past: an owner re-sending their own file is the second machine
/// and rides by unread, and everybody else sends the bytes and has them
/// measured, whatever the store already holds. Content-address dedup is
/// untouched by that — a verified copy of bytes the store has is never
/// written twice ([`store::land_hashed`] keeps the temp instead).
fn owns_bytes(db: &DB, b3: &BlobHash, user: &str) -> bool {
	db.id_by_hash(b3).is_some_and(|id| db.is_owner(id, user))
}

/// The tail every landing door shares — the batch door per part, the
/// sliced door on its last slice: the bytes are anchored, make sure the
/// caller owns a record for them, under one guard with the store's last
/// word (MEDIA-1b): a record the look-up found can be gone by the join,
/// and bytes the stat saw can be unlinked by their last owner's delete
/// before the add. Index and file are checked together, so a record never
/// points at nothing — and a kept temp steps in where the blob went.
/// Dedup semantics: existing content gains an owner, and `on_the_counter`
/// is never flipped here — a gallery record stays on the counter, fresh
/// content is born off it (no quota, no gallery view, derivables on
/// demand only).
///
/// **Joining somebody else's record takes the bytes** (the hardening
/// plan's D1): `measured` says this door hashed them *this request* and
/// they answered to the name. Without that, a hash mentioned by a
/// stranger is not a claim — it is refused with [`SEND_THE_BYTES`], and
/// the honest send that follows costs one upload and still stores nothing
/// twice. An owner re-sending their own content needs nothing measured:
/// they are already on the record, which is what makes the skip-unread
/// fast paths above safe.
///
/// `landing` is this door's own land when the store didn't hold the bytes
/// yet; `None` reads straight off the store. `size` is the door's own byte
/// count where it streamed the bytes itself, which saves the meta pass a
/// stat; `None` where it didn't and the stat is the only way to know.
/// `pool` is the sealed original's manifest address, when this door sealed
/// one ([`store::seal_spool`]); it rides a *fresh* record's meta and is
/// ignored on a dedup join — the bytes are the existing record's, and its
/// address, if it has one, stays.
/// Answers `None` when the bytes are on record, and the sentence to
/// refuse with otherwise.
// The landing's own facts, one per argument: a struct would hide which
// landing needs what, and every caller has exactly one landing in hand.
#[allow(
	clippy::too_many_arguments,
	reason = "the landing's own facts, one per argument — every caller has one landing in hand"
)]
async fn record_landed(
	db: &LockedAtomic<DB>,
	user: &str,
	arrival: &crate::db::Arrival,
	b3: BlobHash,
	filename: String,
	landing: &Option<store::Landed>,
	size: Option<u64>,
	pool: Option<Address>,
	measured: bool,
) -> Result<Option<&'static str>, (StatusCode, String)> {
	let dest = store::path(&b3);
	let existing = db.rlock().id_by_hash(&b3);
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
					FileMeta::from_path_parts(&own, Some(b3), size)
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
	// A refused id (see `DB::id_for_hash`) is the door's only failure here,
	// and it is carried out of the guarded block rather than returned from
	// inside it.
	let mut refused: Option<String> = None;
	let answer = {
		let mut db = db.wlock();
		// The store's last word, first (MEDIA-1b, and the plan's D4): a kept
		// temp steps into a blob whose last owner unlinked it, and a settle
		// that can't answer for the bytes means the store hasn't got them —
		// nothing gets indexed against a name at nothing.
		let held = match landing {
			Some(l) => match store::settle(l) {
				Ok(_) => true,
				Err(e) => {
					log::error!(
						"Blob {} isn't in the store after landing it ({e}) — refusing the record.",
						b3.hex()
					);
					false
				},
			},
			None => dest.exists(),
		};
		// Somebody else's record opens for the bytes, never for their name
		let mine = db
			.id_by_hash(&b3)
			.is_none_or(|id| measured || db.is_owner(id, user));
		if !mine {
			return Ok(Some(SEND_THE_BYTES));
		}
		// The join and the birth are the batch lane's, but they are not
		// swallowed: a commit that can't land refuses the call, and the
		// door's closing barrier is the other half (R7). A refusal here
		// aborts the whole batch — the caller re-sends, and every part is
		// idempotent by content address.
		let joined = match db.id_by_hash(&b3) {
			Some(id) => {
				if !filename.is_empty() && db.get(id).is_some_and(|m| m.rlock().name.is_empty()) {
					// Through `DB::patch`, so the spine and the journal see it too
					// — and non-durably: this door's promise is thousands of parts
					// and one fsync, which a durable patch per part would break.
					// Authored by the uploader: the name is their word about the
					// bytes, and it has to sort in their own stream.
					db.patch_with(id, Some(filename.clone()), None, None, false, user)
						.ok();
				}
				db.add_owner_with(id, user.to_string(), false)
					.map_err(|_| crate::db::commit_refused())?
					.is_some()
			},
			None => false,
		};
		let recorded = joined
			|| match meta {
				// The store has them — this door's own land, settled, or a
				// blob that was already here: on record from now on
				Some(mut meta) if held => match db.id_for_hash(&b3) {
					Ok(id) => {
						if let Some(address) = pool {
							meta.set_pool(address);
						}
						db.add_with(
							Media {
								id,
								name: filename,
								counted: false,
								meta,
								arrival: Some(Box::new(arrival.clone())),
								..Default::default()
							},
							user.to_string(),
							false,
						)
						.map_err(|_| crate::db::commit_refused())?;
						true
					},
					Err(e) => {
						refused = Some(e);
						false
					},
				},
				_ => false,
			};
		(!recorded).then_some(LEFT_MEANWHILE)
	};
	if let Some(e) = refused {
		return Err((StatusCode::INTERNAL_SERVER_ERROR, e));
	}
	Ok(answer)
}

/// One part of a batch, from the write loop to the record: its bytes are
/// spooled, not yet durable and not yet named.
struct Pending {
	b3: BlobHash,
	filename: String,
	/// This door's spool, when it streamed the bytes — `None` when the
	/// store already held them and the part rode by unread.
	spool: Option<Spool>,
	/// What this door's land made of the spool — `None` while there is
	/// nothing landed to settle ([`record_landed`]).
	landing: Option<store::Landed>,
}

/// A part's `.part` file, waiting on the batch's one round of fsyncs.
struct Spool {
	path: std::path::PathBuf,
	/// Alive for the whole request, now that a temp outlives its turn in
	/// the write loop — see [`TempGuard`].
	guard: TempGuard,
	/// What the write loop hashed the bytes to on their way through; the
	/// store checks it against the name instead of reading the file back.
	actual: BlobHash,
	/// The count the meta pass takes instead of a stat.
	size: u64,
}

/// How many of a batch's fsyncs are in the air at once (the plan's P8).
///
/// An fsync is mostly waiting: the thread sits on the disk's answer, and
/// one at a time a thousand small parts cost a thousand of those waits
/// end to end — seconds, on a home ingest of 10k files. A handful in
/// flight lets the device coalesce them and answer in near the time of
/// one. Since the bytes half ([`store::seal_spool`]) each job also carries
/// the pool's own per-chunk and per-manifest fsyncs — roughly four more
/// per small original — so the fan's width is what keeps a few hundred
/// files from turning one request into minutes. Measured on the it-suite's
/// home fixture (302 files, one request): 8 in flight → 55–67 s, 32 → 48 s,
/// 64 → 35.5 s. It stays bounded: this runs on the blocking pool, beside
/// every conversion, and the device is still the queue at 64.
const SYNC_FAN: usize = 64;

/// One temp made durable: reopened here and closed again, so a batch of a
/// thousand parts never holds a thousand descriptors.
///
/// `sync_data` and not `sync_all` — nobody will ever ask a temp for its
/// mtime; what has to be on the disk before a name points at these bytes
/// is the bytes.
fn sync_temp(temp: &std::path::Path) -> Result<(), String> {
	std::fs::File::options()
		.write(true)
		.open(temp)
		.and_then(|file| file.sync_data())
		.map_err(|e| format!("Sync error: {e}"))
}

/// Batched blob landing: each part's name is the blake3 of its bytes,
/// verified as they stream — a part whose bytes don't match its name is
/// refused by name in the reply, and the rest of the batch still lands.
/// Idempotent: a blob already anchored is `landed` (ownership ensured),
/// never an error.
///
/// Three phases, because a thousand parts is one request: drain the
/// multipart to spools, make every spool durable in one blocking hop,
/// then name and record them one by one. What got batched is the waiting
/// — a thousand parts used to mean a thousand fsyncs, each one a round
/// trip to the disk of its own. The two orderings that keep the store
/// honest are untouched: a blob's bytes are on the disk before any name
/// points at them, and a name is handed out next to the record that
/// claims it, so a run that dies mid-batch keeps what it finished.
///
/// **The bytes half.** Each spool is also sealed into the pool before its
/// record is born ([`store::seal_spool`]), and the manifest address rides
/// that record; what this call sealed is claimed before the acks
/// ([`store::claim_sealed`]). A re-delivery seals to the same manifest
/// and writes nothing new.
pub async fn blobs(
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	State(tx_resource): State<ResourceSender>,
	State(pool): State<Option<&'static Pool>>,
	ip: ClientIp,
	headers: axum::http::HeaderMap,
	mut multipart: Multipart,
) -> Result<Json<BlobsOut>, (StatusCode, String)> {
	logged_in(&user_claims, "ingest")?;
	// An ingest run, wholesale — never a person's drop
	let arrival = crate::db::Arrival::ingested(crate::db::Arrival::batch_of(&headers));
	note_run(&db, &headers, &user_claims.user);

	let folder = media_folder();
	if !folder.exists() {
		tokio::fs::create_dir_all(&folder).await.map_err(|e| {
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				format!("Couldn't create media folder: {e}"),
			)
		})?;
	}

	let mut landed = Vec::new();
	let mut refused = Vec::new();
	let mut total_bytes = 0u64;
	// The parts that survive the drain, in the order they arrived. Each
	// one's guard lives here, so a client dying mid-batch (dacru kill -9 —
	// normal operation, not a corner) drops this future at an await point
	// and the destructors take every spool with them.
	let mut pending: Vec<Pending> = Vec::new();
	// Everything the drain read, refusals included: the route's byte limit
	// bounds bytes, not parts, and one call is one bite.
	let mut drained = 0usize;

	// Phase 1 — drain the multipart: every part streamed to its own
	// `.part`, hashed on the way, nothing fsynced and nothing named yet.
	while let Some(mut field) = multipart.next_field().await.map_err(|e| {
		(
			StatusCode::BAD_REQUEST,
			format!("Couldn't read the upload: {e}"),
		)
	})? {
		drained += 1;
		if drained > MAX_BATCH {
			return Err((
				StatusCode::BAD_REQUEST,
				format!("That's a lot — send up to {MAX_BATCH} parts per call."),
			));
		}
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
		// A part whose blob the store already holds rides by unread — no
		// spool, and the record below reads straight off the store. Only
		// for someone already on the record for those bytes, though: the
		// skip is an owner's shortcut past their own content (the second
		// machine), and for anybody else the bytes are the price of
		// joining (the plan's D1). Dedup is not what's being paid — a
		// verified copy of content the store has never lands twice.
		let mut spool = None;
		// Bound here so the read guard is gone before the stream below
		let skip = dest.exists() && owns_bytes(&db.rlock(), &b3, &user_claims.user);
		if !skip {
			// Stream to a `.part` first (a crash never leaves a file that
			// looks complete), hashing the bytes as they pass: the store is
			// handed what it would otherwise read the whole file back to
			// learn ([`store::land_hashed`]).
			let temp = folder.join(format!("ingest_{}_{}.part", b3.hex(), MediaId::default()));
			let mut guard = TempGuard::over(&temp);
			let write = async {
				let mut file = tokio::fs::File::create(&temp)
					.await
					.map_err(|e| format!("Create error: {e}"))?;
				let mut hasher = blake3::Hasher::new();
				let mut size = 0u64;
				while let Some(chunk) = field
					.chunk()
					.await
					.map_err(|e| format!("Body error: {e}"))?
				{
					size += chunk.len() as u64;
					hasher.update(&chunk);
					file
						.write_all(&chunk)
						.await
						.map_err(|e| format!("Write error: {e}"))?;
				}
				// Out of tokio's buffer and into the file, no fsync: the one
				// hop below makes the whole batch durable at once
				file
					.flush()
					.await
					.map_err(|e| format!("Write error: {e}"))?;
				Ok((size, BlobHash::from(hasher.finalize())))
			}
			.await;
			let (size, actual) = match write {
				Ok(v) => v,
				// A broken stream breaks the whole multipart body — nothing
				// after this part is readable, so answer for the call (the
				// guards take every spool with them)
				Err(err) => return Err((StatusCode::BAD_REQUEST, err)),
			};
			total_bytes += size;
			if actual != b3 {
				// Refused here, before the batch is made durable, so a lying
				// part is never fsynced and never handed a name — the store's
				// one refusal takes the temp and says the word
				refused.push(Refused {
					hash: b3.hex(),
					why: store::refuse_mismatch(&temp, &b3, &actual),
				});
				guard.disarm();
				continue;
			}
			spool = Some(Spool {
				path: temp,
				guard,
				actual,
				size,
			});
		}
		pending.push(Pending {
			b3,
			filename,
			spool,
			landing: None,
		});
	}

	// Phase 2 — the whole request's fsyncs, over a small fan of blocking
	// workers. What got batched is the *waiting*: a sync per part meant the
	// next part's bytes couldn't start moving until the disk answered for
	// the last one, so a thousand parts were a thousand round trips taken
	// one at a time. Even batched they were still taken one at a time, and
	// a home ingest is thousands of them (the plan's P8) — so the batch's
	// syncs go out [`SYNC_FAN`] at a time and the disk answers them the way
	// it wants to. All of them before any name is handed out: no name in
	// the store points at a blob whose bytes aren't on the disk.
	//
	// **The seal rides the same fan** (the bytes half). A synced spool is
	// sealed into the pool by the worker that synced it, so the per-chunk
	// and per-manifest fsyncs the pool owes overlap with every other
	// worker's instead of landing serially on the request path — a home
	// ingest of hundreds of files used to spend minutes here, one pool
	// fsync at a time. The address is still ready before phase 3 names
	// anything, which is the order the record depends on; a part whose
	// seal fails is `None` and records without one, exactly as before.
	let mut synced: Vec<Option<String>> = vec![None; pending.len()];
	let mut sealed: Vec<Option<Address>> = vec![None; pending.len()];
	let jobs: Vec<(usize, std::path::PathBuf, String)> = pending
		.iter()
		.enumerate()
		.filter_map(|(i, p)| p.spool.as_ref().map(|s| (i, s.path.clone(), p.b3.hex())))
		.collect();
	if !jobs.is_empty() {
		let per = jobs.len().div_ceil(jobs.len().min(SYNC_FAN));
		let fan: Vec<_> = jobs
			.chunks(per)
			.map(|chunk| {
				let chunk = chunk.to_vec();
				tokio::task::spawn_blocking(move || {
					chunk
						.into_iter()
						.map(|(i, temp, hex)| {
							let failed = sync_temp(&temp).err();
							let address = if failed.is_none() {
								match pool.map(|pool| store::seal_spool(pool, &temp)) {
									Some(Ok((address, _stats))) => Some(address),
									Some(Err(e)) => {
										log::warn!("Couldn't seal {hex} into the pool: {e}");
										None
									},
									None => None,
								}
							} else {
								None
							};
							(i, failed, address)
						})
						.collect::<Vec<_>>()
				})
			})
			.collect();
		for worker in fan {
			let done = worker.await.map_err(|e| {
				(
					StatusCode::INTERNAL_SERVER_ERROR,
					format!("Sync error: {e}"),
				)
			})?;
			for (i, failed, address) in done {
				synced[i] = failed;
				sealed[i] = address;
			}
		}
	}

	// Phase 3 — name them and record them, in the order they arrived. The
	// naming stays next to its record on purpose: a client dying here (the
	// dacru kill -9 again) keeps every part that got both, which is what
	// the next run's have-protocol reads. A rename is cheap — what made
	// this loop wait for the disk was the sync, and that already happened.
	let mut sealed_manifests: Vec<Address> = vec![];
	for ((mut p, failed), address) in pending.into_iter().zip(synced).zip(sealed) {
		if let Some(why) = failed {
			// Never made it to the disk; the guard takes the spool with it
			refused.push(Refused {
				hash: p.b3.hex(),
				why,
			});
			continue;
		}
		// The seal already happened, in the fan above: the address rides a
		// fresh record, and only a part this call records is claimed later.
		let fresh = address.is_some() && db.rlock().id_by_hash(&p.b3).is_none();
		if let Some(s) = &mut p.spool {
			// This door's land: write-once, off the runtime, and handed the
			// hash the write loop measured instead of reading the file back
			let (temp, b3, actual) = (s.path.clone(), p.b3, s.actual);
			let land =
				tokio::task::spawn_blocking(move || store::land_hashed(&temp, &b3, &actual))
					.await
					.map_err(|e| {
						(
							StatusCode::INTERNAL_SERVER_ERROR,
							format!("Land error: {e}"),
						)
					})?;
			match land {
				Ok(l) => {
					// The rename took the temp; a kept one is the store's word
					// to settle under the record ([`store::settle`])
					if l.temp.is_none() {
						s.guard.disarm();
					}
					p.landing = Some(l);
				},
				Err(why) => {
					refused.push(Refused {
						hash: p.b3.hex(),
						why,
					});
					continue;
				},
			}
		}

		// The bytes are anchored — the shared tail ensures the caller owns
		// a record for them and settles the kept temp ([`record_landed`]).
		// A part with a spool was streamed and hashed by the write loop
		// above, and a lying one never got this far: that is the measure
		// the tail asks for before it joins somebody else's record.
		let size = p.spool.as_ref().map(|s| s.size);
		let why = record_landed(
			&db,
			&user_claims.user,
			&arrival,
			p.b3,
			p.filename,
			&p.landing,
			size,
			address,
			p.spool.is_some(),
		)
		.await?;
		// Settled either way — into the store, or away; the guard has
		// nothing left to own
		if let Some(s) = &mut p.spool {
			s.guard.disarm();
		}
		if let Some(why) = why {
			refused.push(Refused {
				hash: p.b3.hex(),
				why: why.into(),
			});
			continue;
		}
		if fresh && let Some(address) = address {
			sealed_manifests.push(address);
		}
		landed.push(p.b3.hex());
	}

	// Claim what this call sealed — one blocking hop before the acks, so a
	// shortfall is amber and never a failed upload ([`store::claim_sealed`]).
	if !sealed_manifests.is_empty()
		&& let Some(pool) = pool
	{
		let manifests = sealed_manifests;
		if let Err(e) = tokio::task::spawn_blocking(move || {
			for manifest in manifests {
				store::claim_sealed(pool, manifest);
			}
		})
		.await
		{
			log::warn!("The claim hop went down: {e}");
		}
	}

	// The batch lane's promise: thousands of parts, one round of fsyncs and
	// one commit — durable before the answer says "landed" — and a nudge so
	// the debounced seal follows in seconds. The barrier is the ack's own
	// half, so its failure refuses the call (R7).
	db.rlock()
		.try_persist_barrier()
		.map_err(|_| crate::db::commit_refused())?;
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
pub struct SliceIn {
	/// The blob's total — every slice says the same one
	size: u64,
	/// Where this slice's bytes go — must be what's acked
	#[serde(default)]
	offset: u64,
}

/// The sliced door's answer: where the node is now, and whether the blob
/// is whole. `refused` is the start-over answer — the finished bytes
/// didn't answer to their name, the slate is wiped.
#[derive(Serialize)]
pub struct BlobOut {
	landed: bool,
	offset: u64,
	#[serde(skip_serializing_if = "Option::is_none")]
	refused: Option<String>,
}

/// The sliced door's in-flight bytes, named by hash alone — the stable
/// resume key. Distinct from the batch door's per-request
/// `ingest_<hash>_<id>.part`, so the two never collide.
fn slice_part(b3: &BlobHash) -> std::path::PathBuf {
	media_folder().join(format!("ingest_{}.part", b3.hex()))
}

/// Beside the part, what's acked: `<offset> <total>`, replaced (by
/// rename, so a concurrent reader never sees half a number) only after
/// the part's bytes are flushed and fsynced. The part may run longer than
/// this says — a torn append from a kill mid-write — and the next opener
/// truncates it back instead of letting it poison the final verify.
fn slice_off(b3: &BlobHash) -> std::path::PathBuf {
	media_folder().join(format!("ingest_{}.off", b3.hex()))
}

/// What the sidecar vouches for: `(acked, total)`. Anything unreadable
/// vouches for nothing — the part starts over, which is always safe.
fn read_acked(b3: &BlobHash) -> Option<(u64, u64)> {
	let text = std::fs::read_to_string(slice_off(b3)).ok()?;
	let (acked, total) = text.trim().split_once(' ')?;
	Some((acked.parse().ok()?, total.parse().ok()?))
}

fn write_acked(b3: &BlobHash, acked: u64, total: u64) -> std::io::Result<()> {
	// `.off.part`: transient, and the boot reaper's suffix if a crash
	// strands it
	let tmp = slice_off(b3).with_extension("off.part");
	std::fs::write(&tmp, format!("{acked} {total}"))?;
	std::fs::rename(&tmp, slice_off(b3))
}

/// One writer per blob: appends must not interleave. The loser of a race
/// answers 409 with what's acked — coherent, and re-asking converges.
fn in_flight() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
	static SET: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
		std::sync::OnceLock::new();
	SET.get_or_init(Default::default)
}

/// The seat at one part file, released on every exit — including the
/// future dropped mid-await when the client dies (the [`TempGuard`] rule:
/// only destructors run then).
struct FlightSeat(String);
impl FlightSeat {
	fn take(hex: &str) -> Option<Self> {
		in_flight()
			.mlock()
			.insert(hex.to_string())
			.then(|| Self(hex.into()))
	}
}
impl Drop for FlightSeat {
	fn drop(&mut self) { in_flight().mlock().remove(&self.0); }
}

/// Reads out a body nobody wants, so an early answer is readable: nginx
/// buffers whole requests, but on a direct door the client may still be
/// writing — answering into a closing connection is a reset where its
/// 409 should be.
async fn drain(body: Body) {
	use futures::StreamExt;
	let mut stream = body.into_data_stream();
	while let Some(Ok(_)) = stream.next().await {}
}

/// One blob in slices — the resumable lane for content too big to ride a
/// batch (`POST /ingest/blob/{hash}?size=…&offset=…`, raw bytes). The
/// in-flight part lives under a stable, hash-derived name beside an
/// acked-offset sidecar, so resume is just sending again: a slice at the
/// wrong offset is answered 409 with where to pick up — the whole
/// discovery story, no ask endpoint. Verified on land like the batch
/// door, idempotent by content address; a kill anywhere is answered by
/// running again.
// An axum handler takes one extractor per argument: the count is the
// framework's shape, and it is what a route's body reads.
#[allow(
	clippy::too_many_arguments,
	reason = "axum handlers take one extractor per argument — the count is the framework's"
)]
pub async fn blob_slice(
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	State(tx_resource): State<ResourceSender>,
	State(pool): State<Option<&'static Pool>>,
	ip: ClientIp,
	Path(hash): Path<String>,
	Query(slice): Query<SliceIn>,
	headers: axum::http::HeaderMap,
	body: Body,
) -> Result<(StatusCode, Json<BlobOut>), (StatusCode, String)> {
	use futures::StreamExt;

	logged_in(&user_claims, "ingest")?;
	let Ok(b3) = hash.parse::<BlobHash>() else {
		return Err((
			StatusCode::BAD_REQUEST,
			"Name the blob with the blake3 of its bytes — 64 hex characters.".into(),
		));
	};
	// An ingest run, wholesale — never a person's drop
	let arrival = crate::db::Arrival::ingested(crate::db::Arrival::batch_of(&headers));
	note_run(&db, &headers, &user_claims.user);
	let answer = |status, landed, offset, refused| {
		Ok((
			status,
			Json(BlobOut {
				landed,
				offset,
				refused,
			}),
		))
	};

	let folder = media_folder();
	if !folder.exists() {
		tokio::fs::create_dir_all(folder).await.map_err(|e| {
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				format!("Couldn't create media folder: {e}"),
			)
		})?;
	}

	// Already home *and already this person's*: idempotent by content
	// address, whatever the offset or body say — a resume after the last
	// slice landed is this no-op, and so is the second machine's re-send.
	// Content somebody else brought here doesn't skip: it goes down the
	// slicing lane below like anything unheld, and the bytes are what buys
	// the record (the plan's D1). An orphan — bytes with no record at all
	// — is nobody's yet, so it takes the same lane, and the send that
	// crosses it heals it exactly as the batch door does.
	let dest = store::path(&b3);
	if dest.exists() && owns_bytes(&db.rlock(), &b3, &user_claims.user) {
		drain(body).await;
		let why = record_landed(
			&db,
			&user_claims.user,
			&arrival,
			b3,
			String::new(),
			&None,
			None,
			None,
			false,
		)
		.await?;
		if let Some(why) = why {
			return answer(StatusCode::OK, false, 0, Some(why.into()));
		}
		db.rlock()
			.try_persist_barrier()
			.map_err(|_| crate::db::commit_refused())?;
		crate::serve::conf().notify_saved();
		return answer(StatusCode::OK, true, slice.size, None);
	}

	if slice.size == 0 {
		drain(body).await;
		return Err((
			StatusCode::BAD_REQUEST,
			"A blob with no bytes can't cross here — send it in a batch.".into(),
		));
	}

	// One writer: the loser answers with what's acked and never touches
	// the part. The seat is this request's to the end — the guard drops
	// with the future, kill included.
	let Some(_seat) = FlightSeat::take(&b3.hex()) else {
		drain(body).await;
		let acked = read_acked(&b3).map(|(a, _)| a).unwrap_or(0);
		return answer(StatusCode::CONFLICT, false, acked, None);
	};

	// Open for resume: acked is what the sidecar vouches for AND the part
	// can back — a torn append left bytes past the sidecar (cut off), a
	// sidecar past its part vouches for nothing, a sidecar with no part is
	// stale (the boot sweep, or a wiped slate).
	let part = slice_part(&b3);
	let (acked, total) = match std::fs::metadata(&part) {
		Ok(md) => {
			let (acked, total) = read_acked(&b3).unwrap_or((0, slice.size));
			(acked.min(md.len()), total)
		},
		Err(_) => {
			std::fs::remove_file(slice_off(&b3)).ok();
			(0, slice.size)
		},
	};
	if total != slice.size {
		drain(body).await;
		return Err((
			StatusCode::BAD_REQUEST,
			format!(
				"You said {} bytes, but this one started as {total} — it can't be both.",
				slice.size
			),
		));
	}
	if slice.offset != acked {
		drain(body).await;
		return answer(StatusCode::CONFLICT, false, acked, None);
	}

	// The append: stream to the part, never a whole body in memory. The
	// sidecar only advances after the fsync — any failure from here leaves
	// bytes past it, which the next opener cuts back off.
	let mut file = tokio::fs::OpenOptions::new()
		.create(true)
		// No truncate on open: `set_len` below cuts the part back to
		// exactly the sidecar's acked offset.
		.truncate(false)
		.write(true)
		.open(&part)
		.await
		.map_err(|e| {
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				format!("Create error: {e}"),
			)
		})?;
	file.set_len(acked).await.map_err(|e| {
		(
			StatusCode::INTERNAL_SERVER_ERROR,
			format!("Truncate error: {e}"),
		)
	})?;
	file
		.seek(std::io::SeekFrom::Start(acked))
		.await
		.map_err(|e| {
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				format!("Seek error: {e}"),
			)
		})?;
	let mut wrote = 0u64;
	let mut over = false;
	let mut stream = body.into_data_stream();
	while let Some(chunk) = stream.next().await {
		let chunk = chunk.map_err(|e| {
			(
				StatusCode::BAD_REQUEST,
				format!("Couldn't read the upload: {e}"),
			)
		})?;
		if acked + wrote + chunk.len() as u64 > slice.size {
			over = true;
			break;
		}
		wrote += chunk.len() as u64;
		file.write_all(&chunk).await.map_err(|e| {
			(
				StatusCode::INTERNAL_SERVER_ERROR,
				format!("Write error: {e}"),
			)
		})?;
	}
	if over {
		while let Some(Ok(_)) = stream.next().await {}
		return Err((
			StatusCode::BAD_REQUEST,
			"That's more bytes than you said — nothing lands past the size.".into(),
		));
	}
	file.sync_all().await.map_err(|e| {
		(
			StatusCode::INTERNAL_SERVER_ERROR,
			format!("Sync error: {e}"),
		)
	})?;
	let acked = acked + wrote;
	write_acked(&b3, acked, slice.size)
		.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Ack error: {e}")))?;
	if acked < slice.size {
		return answer(StatusCode::OK, false, acked, None);
	}

	// The last slice: the whole part must answer to its name — the same
	// store, the same refusal. This lane rehashes ([`store::land`]) where
	// the batch door hands over what it measured: a blob crosses here in
	// slices, over separate requests, and no hasher survives between them.
	// It is also the rare path — one read per big blob, not per file.
	//
	// Sealed first, for the same reason: the spool is fsynced and whole, and
	// the manifest address must ride the record this request is about to
	// birth. A re-delivery seals to the same manifest and writes nothing
	// new; `store::land` below still owns the rename.
	let fresh = db.rlock().id_by_hash(&b3).is_none();
	let sealed = match pool {
		Some(pool) => {
			let temp = part.clone();
			match tokio::task::spawn_blocking(move || store::seal_spool(pool, &temp)).await {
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
	let landing = {
		let part = part.clone();
		tokio::task::spawn_blocking(move || store::land(&part, &b3))
			.await
			.map_err(|e| {
				(
					StatusCode::INTERNAL_SERVER_ERROR,
					format!("Land error: {e}"),
				)
			})?
	};
	let landing = match landing {
		Ok(l) => Some(l),
		// The land dropped the lying part; the sidecar goes with it — a
		// clean slate, and the caller starts the blob over
		Err(why) => {
			std::fs::remove_file(slice_off(&b3)).ok();
			return answer(StatusCode::OK, false, 0, Some(why));
		},
	};
	// Every byte of this blob crossed this door and answered to its name —
	// the measure the tail asks for before joining somebody else's record
	let why = record_landed(
		&db,
		&user_claims.user,
		&arrival,
		b3,
		String::new(),
		&landing,
		None,
		sealed,
		true,
	)
	.await?;
	std::fs::remove_file(slice_off(&b3)).ok();
	if let Some(why) = why {
		return answer(StatusCode::OK, false, 0, Some(why.into()));
	}

	// The lane's promise, like the batch door's: durable before the answer
	// says "landed" — and the same one-row log and nudge, for one blob. A
	// freshly recorded original is claimed before that answer.
	if fresh
		&& let Some(address) = sealed
		&& let Some(pool) = pool
		&& let Err(e) =
			tokio::task::spawn_blocking(move || store::claim_sealed(pool, address)).await
	{
		log::warn!("The claim hop went down: {e}");
	}
	db.rlock()
		.try_persist_barrier()
		.map_err(|_| crate::db::commit_refused())?;
	crate::serve::conf().notify_saved();
	log_actor_id_bytes("media_ingest_blob", ip.0, &user_claims.user, 1, slice.size);
	crate::db::probe::nudge();
	tx_resource.send("ingest/blobs".into()).ok();
	answer(StatusCode::OK, true, slice.size, None)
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
	/// The label to adopt — the owner's explicit yes to taking over the
	/// tree filed under that name.
	#[serde(default)]
	adopt: Option<String>,
	/// The device identity, all three or none: the machine id (the proquint
	/// of the public half), the public key hex, and a signature over
	/// `dacru-machine-v1\n{device}\n{run}` — `run` being the call's
	/// `X-Batch`.
	#[serde(default)]
	device: Option<String>,
	#[serde(default)]
	key: Option<String>,
	#[serde(default)]
	proof: Option<String>,
}
#[derive(Serialize, Debug)]
pub struct TreeOut {
	created: usize,
	updated: usize,
}

/// Takes a spooled `.part` with it on drop — including the drop nobody
/// writes code after: the handler future dying with its client mid-stream.
/// Every exit that isn't the happy one is a crash this cleans up at once
/// instead of leaving for the next boot's [`crate::db::def::clean_parts`].
///
/// A batch door's temp outlives the loop turn that wrote it (its request
/// syncs and lands every spool together), so each one is guarded for the
/// whole request and [`disarm`](Self::disarm)ed the moment it stops being
/// the door's: [`store::land_hashed`] moves the file, or keeps it for
/// [`store::settle`] to move or remove under the record's guard.
struct TempGuard(Option<std::path::PathBuf>);
impl TempGuard {
	fn over(temp: &std::path::Path) -> Self { Self(Some(temp.to_path_buf())) }
	/// The temp is renamed, settled or refused away — stop owning it.
	fn disarm(&mut self) { self.0 = None; }
}
impl Drop for TempGuard {
	fn drop(&mut self) {
		if let Some(temp) = &self.0 {
			std::fs::remove_file(temp).ok();
		}
	}
}

/// Splits a path into tree components, refusing anything that walks.
fn components(path: &str) -> Result<Vec<&str>, (StatusCode, String)> {
	let comps: Vec<&str> = path
		.split('/')
		.filter(|c| !c.is_empty() && *c != ".")
		.collect();
	if comps.contains(&"..") {
		return Err((
			StatusCode::BAD_REQUEST,
			format!("'{path}' isn't a path I can journal — no '..' in it."),
		));
	}
	Ok(comps)
}

/// The label check — `host` on the ingest door, `to` on the rename door: a
/// machine's nice name is display metadata, never a path. Trimmed,
/// non-empty, no separator, no `.`/`..`, no NUL — the same rule the tree's
/// own names obey, said here so the refusal is a sentence at the door.
fn machine_name(raw: &str) -> Result<&str, (StatusCode, String)> {
	let name = raw.trim();
	if name.is_empty()
		|| name.contains('/')
		|| name == "."
		|| name == ".."
		|| name.contains('\0')
	{
		return Err((
			StatusCode::BAD_REQUEST,
			"Tell me which machine this is — a hostname, no slashes.".into(),
		));
	}
	Ok(name)
}

/// The device identity a keyed ingest presents: `(device, key)`, or `None`
/// on the pre-keying road (no identity fields at all). The proof is checked
/// here and never rides on: `device_id(key) == device` and a signature over
/// [`machine_proof_body`], the one spelling both ends sign and check.
fn resolve_identity(
	body: &TreeIn,
	run: &str,
) -> Result<Option<(String, String)>, (StatusCode, String)> {
	let (device, key, proof) = match (
		body.device.as_deref(),
		body.key.as_deref(),
		body.proof.as_deref(),
	) {
		(None, None, None) => return Ok(None),
		(Some(device), Some(key), Some(proof)) => (device.trim(), key.trim(), proof.trim()),
		_ => {
			return Err((
				StatusCode::BAD_REQUEST,
				"A device key rides whole — send `device`, `key` and `proof` together, or none \
				 of them."
					.into(),
			));
		},
	};
	if run.is_empty() {
		return Err((
			StatusCode::BAD_REQUEST,
			"A keyed call names the run its proof is over — send the `X-Batch` it signs."
				.into(),
		));
	}
	if device_id(key).as_deref() != Some(device)
		|| !verify(key, machine_proof_body(device, run).as_bytes(), proof)
	{
		return Err((
			StatusCode::UNAUTHORIZED,
			"That device key doesn't prove this call — send it again.".into(),
		));
	}
	Ok(Some((device.to_string(), key.to_string())))
}

/// **Which machine root this call journals under** — the door's decision
/// table (`docs/kurji.md`, "The ingest door is where a machine becomes a
/// tree"), frozen. `Ok(Some(id))` is a keyed call's machine root,
/// `Ok(None)` is the pre-keying road (the label's own `hosts/<host>`, the
/// migration lane old installs keep), and `Err` is the refusal — status
/// and sentence — answered after the flush like any other.
fn machine_root(
	tree: &mut Tree,
	identity: Option<(&str, &str)>,
	adopt: Option<&str>,
	label: &str,
	user: &str,
	now: u64,
) -> Result<Option<EntryId>, (StatusCode, String)> {
	let Some((device, key)) = identity else {
		// The pre-keying road: an old install keeps filing its own legacy
		// tree, and nothing keyed may be walked into by name.
		let existing = tree
			.machine_by_label(label)
			.or_else(|| tree.machine_of(label));
		if let Some(id) = existing {
			let keyed = tree.stat(id).is_some_and(|e| !e.machine.is_empty());
			if keyed {
				return Err((
					StatusCode::CONFLICT,
					format!(
						"`{label}` is keyed now. Update dacru on this machine and it'll present \
						 its key."
					),
				));
			}
			if tree.stat(id).is_some_and(|e| e.provenance != user) {
				return Err((
					StatusCode::FORBIDDEN,
					format!(
						"`{label}` is another account's machine here — only its owner can file \
						 into it."
					),
				));
			}
		}
		return Ok(None);
	};
	if let Some(id) = tree
		.machine_of(device)
		.filter(|id| tree.stat(*id).is_some_and(|e| e.machine == key))
	{
		// Rule 4: the same key updates in place — label, and seen below.
		if tree.stat(id).is_some_and(|e| e.provenance != user) {
			return Err((
				StatusCode::FORBIDDEN,
				"That machine belongs to another account here.".into(),
			));
		}
		if adopt.is_some_and(|name| tree.machine_label(id).as_deref() != Some(name)) {
			return Err((
				StatusCode::CONFLICT,
				"That machine is already yours — `--adopt` is for taking one over.".into(),
			));
		}
		tree.touch_machine(id, label, now);
		return Ok(Some(id));
	}
	// An unknown key: adopt, collide, claim a legacy tree, or be born.
	match adopt {
		Some(name) => {
			let Some(existing) = tree.machine_by_label(name) else {
				return Err((
					StatusCode::NOT_FOUND,
					format!("No machine called `{name}` here — nothing to adopt."),
				));
			};
			if tree.stat(existing).is_some_and(|e| e.provenance != user) {
				return Err((
					StatusCode::FORBIDDEN,
					format!("`{name}` is another account's machine — only its owner can adopt it."),
				));
			}
			if let Some(own) = tree.machine_of(device).filter(|own| *own != existing) {
				let own_label = tree.machine_label(own).unwrap_or_default();
				return Err((
					StatusCode::CONFLICT,
					format!(
						"This install already owns `{own_label}` — one key, one tree. `--as \
						 {label}` files a second one."
					),
				));
			}
			// The owner's yes: one O(1) move, the claim journaled on the
			// entry. A legacy tree is a claim (`from_key` empty); anything
			// else is the rule-6 adoption that revokes the old key.
			let from_id = tree
				.slot_of(existing)
				.map(|(_, name)| name.to_string())
				.unwrap_or_default();
			let from_key = tree
				.stat(existing)
				.map(|e| e.machine.clone())
				.unwrap_or_default();
			let adoption = Adoption {
				at: now,
				by: user.into(),
				from_id,
				from_key,
			};
			tree
				.note_machine(
					Some(existing),
					MachineSpec::new(device, key, label, user, now),
					Some(adoption),
				)
				.map(Some)
				.map_err(|e| (StatusCode::CONFLICT, e))
		},
		None => {
			if let Some(existing) = tree.machine_by_label(label) {
				if tree.stat(existing).is_some_and(|e| e.provenance != user) {
					return Err((
						StatusCode::FORBIDDEN,
						format!(
							"`{label}` is another machine's name here. File yours as a new one: \
							 `dacru ingest --as {label}-2`."
						),
					));
				}
				if tree.stat(existing).is_some_and(|e| {
					e.adoptions
						.iter()
						.any(|a| a.from_key == key || a.from_id == device)
				}) {
					return Err((
						StatusCode::CONFLICT,
						format!(
							"`{label}` was adopted by another install — this tree was adopted away from \
							 this key. If this is that machine, run `dacru ingest --adopt {label}` here; \
							 otherwise file it as a new machine: `--as {label}-2`."
						),
					));
				}
				if tree.stat(existing).is_some_and(|e| e.machine.is_empty()) {
					// Rule 8: the owner's first keyed ingest claims the legacy
					// tree — the same move, `from_key` empty.
					let from_id = tree
						.slot_of(existing)
						.map(|(_, name)| name.to_string())
						.unwrap_or_default();
					let adoption = Adoption {
						at: now,
						by: user.into(),
						from_id,
						from_key: String::new(),
					};
					return tree
						.note_machine(
							Some(existing),
							MachineSpec::new(device, key, label, user, now),
							Some(adoption),
						)
						.map(Some)
						.map_err(|e| (StatusCode::CONFLICT, e));
				}
				return Err((
					StatusCode::CONFLICT,
					format!(
						"`{label}` belongs to another install. Is this that machine, reinstalled? \
						 `dacru ingest --adopt {label}`. Otherwise file it as a new machine: \
						 `--as {label}-2`."
					),
				));
			}
			tree
				.note_machine(None, MachineSpec::new(device, key, label, user, now), None)
				.map(Some)
				.map_err(|e| (StatusCode::CONFLICT, e))
		},
	}
}

/// The journal: entries land under a machine root — `hosts/<device id>`
/// for a keyed ingest, `hosts/<host>` on the pre-keying road — implicit
/// dirs created on the way, existing entries updated in place (the inode
/// keeps its id; receipts are the history). Which root that is, and whether
/// this call may write there at all, is [`machine_root`]'s decision table.
pub async fn tree(
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	State(tx_resource): State<ResourceSender>,
	ip: ClientIp,
	headers: axum::http::HeaderMap,
	Json(body): Json<TreeIn>,
) -> Result<Json<TreeOut>, (StatusCode, String)> {
	logged_in(&user_claims, "ingest")?;
	if body.entries.len() > MAX_BATCH {
		return Err((
			StatusCode::BAD_REQUEST,
			format!("That's a lot — send up to {MAX_BATCH} entries per call."),
		));
	}
	note_run(&db, &headers, &user_claims.user);
	let host = machine_name(&body.host)?;
	let adopt = match body.adopt.as_deref().map(str::trim) {
		Some(name) if !name.is_empty() => Some(machine_name(name)?),
		_ => None,
	};
	if adopt.is_some() && body.device.is_none() {
		return Err((
			StatusCode::BAD_REQUEST,
			"`--adopt` is the owner's yes to a keyed ingest — send the device key with it."
				.into(),
		));
	}
	// Identity first, before anything is written: a 400/401 here leaves the
	// tree exactly as it was.
	let identity = resolve_identity(&body, &crate::db::Arrival::batch_of(&headers))?;
	let root_comps = components(&body.root)?;
	let is_receipts = root_comps.first() == Some(&".receipts");
	let now = get_secs();

	let (mut created, mut updated) = (0, 0);
	let mut refused: Option<(StatusCode, String)> = None;
	// A blob's leaf name, harvested as the tree files it — see the naming
	// pass below.
	let mut naming: Vec<(BlobHash, String)> = Vec::new();
	// The receipt entries this call filed, with the ids `Tree::path_of`
	// needs — a run's rich end, when the call carried a run id.
	let mut receipts: Vec<(EntryId, BlobHash, u64)> = Vec::new();
	{
		let mut db = db.wlock();
		let user = user_claims.user.as_str();
		// The sealed manifests behind this batch's bytes — learned while the
		// read side of the lock is still ours, so each entry can carry one
		// into the version a later overwrite displaces (docs/anchor.md,
		// "Rewind is prior pointers").
		let seals: std::collections::HashMap<_, _> = body
			.entries
			.iter()
			.filter_map(|entry| entry.blake3)
			.filter_map(|b3| {
				let address = db
					.id_by_hash(&b3)
					.and_then(|id| db.get(id))
					.and_then(|m| m.rlock().meta.pool())?;
				Some((b3, address))
			})
			.collect();
		'journal: {
			let tree = db.tree_mut();
			// The machine root this call journals under — fresh, updated,
			// claimed or adopted, or the label's own legacy slot on the
			// pre-keying road. A refusal is the decision table's answer,
			// flushed below like any other.
			let machine = match machine_root(
				tree,
				identity
					.as_ref()
					.map(|(device, key)| (device.as_str(), key.as_str())),
				adopt,
				host,
				user,
				now,
			) {
				Ok(machine) => machine,
				Err(e) => {
					refused = Some(e);
					break 'journal;
				},
			};
			let from = match machine {
				Some(id) => id,
				None => match tree.ensure_path(Tree::root(), ["hosts", host], user) {
					Ok(v) => v,
					Err(e) => {
						refused = Some((StatusCode::BAD_REQUEST, e));
						break 'journal;
					},
				},
			};
			let base = match tree.ensure_path(from, root_comps.iter().copied(), user) {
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
						pool: entry.blake3.and_then(|b3| seals.get(&b3).copied()),
					},
					user,
				) {
					Ok((id, filed)) => {
						if filed {
							created += 1
						} else {
							updated += 1
						}
						if let Some(b3) = entry.blake3 {
							naming.push((b3, sanitize_filename(name)));
							if is_receipts {
								receipts.push((id, b3, entry.size));
							}
						}
					},
					Err(e) => {
						refused = Some((StatusCode::BAD_REQUEST, e));
						break 'journal;
					},
				}
			}
		}
		// A record learns its name here, from the tree leg that just named
		// its bytes. The blob doors can't do it alone: a batch part is named
		// for its hash, and a client with nothing to say about filenames (or
		// a blob that deduped against one already on the box) would leave the
		// record blank forever — a nameless row in every list the room draws.
		// Only an *empty* name fills, only for what the caller owns, and only
		// the first leg wins: a person's rename outranks any later path, and
		// one blob under twenty paths is still named once.
		//
		// Non-durable, and before the flush: ten thousand entries can arrive
		// in one call, and `flush_tree` below is this door's one barrier.
		for (b3, leaf) in naming {
			if leaf.is_empty() {
				continue;
			}
			let Some(id) = db.id_by_hash(&b3) else {
				continue;
			};
			if !db.is_owner(id, &user_claims.user) {
				continue;
			}
			if db.get(id).is_some_and(|m| m.rlock().name.is_empty()) {
				// Through `DB::patch`, so the spine, the journal and the date
				// ladder's name rung all see it — same lane as the blob doors'
				// — and authored by the person whose tree leg named the bytes,
				// so the name sorts in the record's own stream.
				db.patch_with(id, Some(leaf), None, None, false, &user_claims.user)
					.ok();
			}
		}
		// One commit for the whole batch — and on a refusal too: what landed
		// before the bad entry is in memory either way, and the spine must
		// not disagree with it. It is also the barrier the naming pass above
		// leans on.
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
	let mut receipt_lost: Option<String> = None;
	if is_receipts {
		for entry in &body.entries {
			if let Some(hash) = &entry.blake3 {
				log_actor_subject("media_ingest_receipt", ip.0, &user_claims.user, &hash.hex());
			}
		}
		// …and a receipt's landing is the run's rich end
		// (`docs/ingest_status.md` §5, phase 3): the only artefact that
		// carries what the run skipped and why, filed under the run's own
		// `X-Batch`. Keep it with the run so the card can say `done` and
		// point a person at it. The call's **first** entry with a hash
		// wins — one run converges one receipt (dacru's
		// `converge_receipt`), and a call that carried several still
		// leaves one name for the card.
		let run = crate::db::Arrival::batch_of(&headers);
		if !run.is_empty() && !receipts.is_empty() {
			let receipt = {
				let db = db.rlock();
				receipts.iter().find_map(|(id, hash, size)| {
					Some(crate::db::plans::Receipt {
						host: host.to_string(),
						path: db.tree().path_of(*id)?,
						hash: hash.hex(),
						size: *size,
						at: get_secs(),
					})
				})
			};
			if let Some(receipt) = receipt
				&& let Err(e) = db
					.wlock()
					.note_run_receipt(&user_claims.user, &run, receipt)
			{
				receipt_lost = Some(e);
			}
		}
	}

	if created + updated > 0 {
		// The tree moved — the librarian's watcher re-sweeps off this ping.
		// Unscoped: it carries a fact's *name*, never a fact.
		tx_resource.send("ingest/tree".into()).ok();
	}
	if let Some(e) = receipt_lost {
		// The tree leg landed and is durable; what couldn't be kept is the
		// run's own pointer to the receipt. A 200 here would be the lie the
		// audit's finding 13 names — say so and let the caller send the leg
		// again.
		return Err((
			StatusCode::INTERNAL_SERVER_ERROR,
			format!(
				"The receipt landed, but the box couldn't keep it with the run: {e} — \
				 send the leg again."
			),
		));
	}

	Ok(Json(TreeOut { created, updated }))
}

#[derive(Serialize, Debug)]
pub struct MachineOut {
	id: String,
	name: String,
	seen: u64,
}
#[derive(Serialize, Debug)]
pub struct MachinesOut {
	machines: Vec<MachineOut>,
}

/// `GET /machines` — the asker's own machines: the slot (a device id, or a
/// legacy tree's hostname), the nice name and when this box last heard from
/// it. Another account's machines are not here at all — `hosts/` lists
/// *your* machines (`docs/kurji.md`; a super's box-wide view is named, not
/// built). Ordered by name then id, the shape `dacru machines` renders;
/// `name` falls back to the slot when a tree has no label (legacy).
#[allow(
	clippy::unused_async,
	reason = "every door here is an axum handler, async by the framework's shape"
)]
pub async fn machines(
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<MachinesOut>, (StatusCode, String)> {
	logged_in(&user_claims, "list your machines")?;
	let mut machines = Vec::new();
	{
		let db = db.rlock();
		let tree = db.tree();
		if let Some(hosts) = tree.hosts() {
			for (slot, entry) in tree.readdir(hosts) {
				if entry.provenance == user_claims.user && entry.kind == EntryKind::Dir {
					machines.push(MachineOut {
						id: slot.to_string(),
						name: tree
							.machine_label(entry.id)
							.unwrap_or_else(|| slot.to_string()),
						seen: entry.seen,
					});
				}
			}
		}
	}
	machines.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
	Ok(Json(MachinesOut { machines }))
}

#[derive(Deserialize)]
pub struct RenameIn {
	name: String,
	to: String,
}
#[derive(Serialize, Debug)]
pub struct RenameOut {
	id: String,
	name: String,
}

/// `POST /machines/rename` — relabel a machine root, and nothing else: the
/// entry stays keyed by its id, the slot and every entry below it stay put
/// (a label is display metadata, never a path). The asker's own machine
/// only — another account's machine is invisible here, so a name that isn't
/// yours answers 404, never 403. A `to` any machine already wears is 409.
pub async fn machine_rename(
	State(db): State<LockedAtomic<DB>>,
	Extension(user_claims): Extension<UserClaims>,
	ip: ClientIp,
	Json(body): Json<RenameIn>,
) -> Result<Json<RenameOut>, (StatusCode, String)> {
	logged_in(&user_claims, "name your machines")?;
	let from = machine_name(&body.name)?;
	let to = machine_name(&body.to)?;
	let user = user_claims.user.as_str();
	let (slot, name) = {
		let mut db = db.wlock();
		let tree = db.tree_mut();
		let missing = || {
			(
				StatusCode::NOT_FOUND,
				format!("No machine called `{from}` here — nothing to rename."),
			)
		};
		let Some(hosts) = tree.hosts() else {
			return Err(missing());
		};
		// The asker's own machine only: an invisible one is a 404, never the
		// 403 that would admit it exists. Labels match, and a legacy tree
		// answers to its slot too.
		let found = tree.readdir(hosts).find_map(|(slot, entry)| {
			(entry.provenance == user
				&& (entry.label == from || (entry.machine.is_empty() && slot == from)))
				.then_some((entry.id, slot.to_string()))
		});
		let Some((id, slot)) = found else {
			return Err(missing());
		};
		if to != from && tree.machine_by_label(to).is_some() {
			return Err((
				StatusCode::CONFLICT,
				format!("`{to}` is already a machine here — pick another name."),
			));
		}
		// A relabel, not a journal: `seen` stays where it was.
		let seen = tree.stat(id).map(|e| e.seen).unwrap_or_default();
		tree.touch_machine(id, to, seen);
		db.flush_tree(user);
		(slot, to.to_string())
	};
	crate::serve::conf().notify_saved();
	log_actor_id("media_machine_rename", ip.0, user, 1);
	Ok(Json(RenameOut { id: slot, name }))
}

#[cfg(test)]
mod tests {
	use std::{
		fs,
		io::Read,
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
		crate::test_env::own_home();
		Arc::new(RwLock::new(DB::default()))
	}

	fn hex_of(data: &[u8]) -> String { blake3::hash(data).to_hex().to_string() }

	/// Lands `data` in the store directly, like a finished upload did — and
	/// no record: what a crash between a land and its add leaves.
	fn land(data: &[u8]) -> BlobHash {
		let b3 = BlobHash::from(blake3::hash(data));
		let temp = media_folder().join(format!("{}.part", b3.hex()));
		fs::create_dir_all(temp.parent().unwrap()).unwrap();
		fs::write(&temp, data).unwrap();
		store::settle(&store::land(&temp, &b3).unwrap()).unwrap();
		b3
	}

	/// Any `.part` the batch door spooled for `hex` — the name carries the
	/// hash, a random id keeps two requests apart.
	fn temps_of(hex: &str) -> Vec<std::path::PathBuf> {
		let prefix = format!("ingest_{hex}_");
		fs::read_dir(media_folder())
			.expect("the media folder")
			.flatten()
			.map(|e| e.path())
			.filter(|p| {
				p.file_name()
					.and_then(|n| n.to_str())
					.is_some_and(|n| n.starts_with(&prefix) && n.ends_with(".part"))
			})
			.collect()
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

	/// A real pool in a scratch folder, leaked to the `'static` handle the
	/// router state carries — the same shape production hands a door. The
	/// guard is leaked too: it removes the folder on drop, and the pool has
	/// to outlive this test's own awaits.
	fn pool_for(state: &str) -> &'static Pool {
		let dir = Box::leak(Box::new(crate::test_env::TmpDir::new("kurji_pool", state)));
		Box::leak(Box::new(
			Pool::open_at(
				dir.join("pool"),
				&dir.join("keys/family.k"),
				&dir.join("keys/node.k"),
			)
			.unwrap(),
		))
	}

	async fn post_blobs(
		db: &LockedAtomic<DB>,
		as_user: &str,
		parts: &[(&str, Option<&str>, &[u8])],
	) -> BlobsOut {
		post_blobs_with(db, as_user, axum::http::HeaderMap::new(), parts).await
	}

	/// [`post_blobs`] with the request's own headers — where a run's id and
	/// its plan's two numbers ride.
	async fn post_blobs_with(
		db: &LockedAtomic<DB>,
		as_user: &str,
		headers: axum::http::HeaderMap,
		parts: &[(&str, Option<&str>, &[u8])],
	) -> BlobsOut {
		blobs(
			State(db.clone()),
			Extension(user(as_user)),
			State(resource_tx()),
			State(None),
			test_ip(),
			headers,
			multipart_of(parts).await,
		)
		.await
		.map(|Json(v)| v)
		.expect("the batch should be answered, refusals ride the reply")
	}

	async fn post_tree(db: &LockedAtomic<DB>, as_user: &str, body: Value) -> TreeOut {
		post_tree_with(db, as_user, axum::http::HeaderMap::new(), body).await
	}

	/// [`post_tree`] with the request's own headers — where a run's id rides,
	/// and the `.receipts` leg a run's end is filed under.
	async fn post_tree_with(
		db: &LockedAtomic<DB>,
		as_user: &str,
		headers: axum::http::HeaderMap,
		body: Value,
	) -> TreeOut {
		tree(
			State(db.clone()),
			Extension(user(as_user)),
			State(resource_tx()),
			test_ip(),
			headers,
			Json(serde_json::from_value(body).unwrap()),
		)
		.await
		.map(|Json(v)| v)
		.expect("the journal should be accepted")
	}

	/// A minted device key — the machine tests' identity.
	fn device_key() -> client::secret::DeviceKey { client::secret::DeviceKey::mint() }

	/// One `tree` call with whatever run and body a test hands it — the
	/// refusal cells' shape, where a refusal is the answer.
	async fn post_tree_run(
		db: &LockedAtomic<DB>,
		as_user: &str,
		run: &str,
		body: Value,
	) -> Result<TreeOut, (StatusCode, String)> {
		let mut headers = axum::http::HeaderMap::new();
		if !run.is_empty() {
			headers.insert("x-batch", run.parse().unwrap());
		}
		tree(
			State(db.clone()),
			Extension(user(as_user)),
			State(resource_tx()),
			test_ip(),
			headers,
			Json(serde_json::from_value(body).unwrap()),
		)
		.await
		.map(|Json(v)| v)
	}

	/// A keyed `tree` call, the client's shape: the device id, the public
	/// key and a proof over `dacru-machine-v1\n{device}\n{run}`, the run
	/// riding the `X-Batch` header the proof signs.
	async fn post_machine(
		db: &LockedAtomic<DB>,
		as_user: &str,
		key: &client::secret::DeviceKey,
		host: &str,
		adopt: Option<&str>,
		entries: Value,
	) -> Result<TreeOut, (StatusCode, String)> {
		let run = "machine-run-1";
		let device = key.id();
		let mut body = json!({
			"host": host,
			"root": "/home/ann",
			"entries": entries,
			"device": device,
			"key": key.public(),
			"proof": key.sign(client::batch::machine_proof_body(&device, run).as_bytes()),
		});
		if let Some(adopt) = adopt {
			body["adopt"] = json!(adopt);
		}
		post_tree_run(db, as_user, run, body).await
	}

	/// The machine root a device id slots into, through the same db handle
	/// the door wrote.
	fn machine_root(db: &LockedAtomic<DB>, id: &str) -> Option<EntryId> {
		db.rlock().tree().machine_of(id)
	}

	/// Where `post_machine`'s entries land: the machine root plus the
	/// request's own `root` (`/home/ann`).
	fn machine_home(tree: &Tree, root: EntryId) -> EntryId {
		let home = tree.lookup(root, "home").expect("home/");
		tree.lookup(home, "ann").expect("home/ann")
	}

	/// One ask at the sliced door, the client's shape: raw bytes at an
	/// offset, the total in the query, the run on the header.
	async fn post_slice(
		db: &LockedAtomic<DB>,
		as_user: &str,
		hash: &str,
		size: u64,
		offset: u64,
		bytes: &[u8],
		run: Option<&str>,
	) -> Result<(StatusCode, BlobOut), (StatusCode, String)> {
		let mut headers = axum::http::HeaderMap::new();
		if let Some(run) = run {
			headers.insert("x-batch", run.parse().unwrap());
		}
		blob_slice(
			State(db.clone()),
			Extension(user(as_user)),
			State(resource_tx()),
			State(None),
			test_ip(),
			Path(hash.to_string()),
			Query(SliceIn { size, offset }),
			headers,
			Body::from(bytes.to_vec()),
		)
		.await
		.map(|(status, Json(v))| (status, v))
	}

	/// Anchored means on record, *for the asker*. Bytes in the store with
	/// no record — a land whose add never came — are asked for again, and
	/// the re-send is what gets them their record back (MEDIA-4's other
	/// half: an orphan heals on the next run instead of waiting for the
	/// sweep). So are bytes only a housemate has a record for: this door
	/// answers what *you* have, never what the box has, because a hash
	/// alone doesn't join you to somebody else's content (D1).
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
				State(db.clone()),
				Extension(user("ingester")),
				axum::http::HeaderMap::new(),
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
			db.rlock().id_by_hash(&orphan.parse().unwrap()).is_some(),
			"on record now"
		);
		let Json(out) = ask(vec![orphan]).await.unwrap();
		assert!(out.missing.is_empty());

		// A housemate's content is missing as far as this asker goes — the
		// bytes are the price of joining it, and the client sends them
		let hers = hex_of(data);
		let Json(out) = have(
			State(db.clone()),
			Extension(user("housemate")),
			axum::http::HeaderMap::new(),
			Json(HaveIn {
				hashes: vec![hers.clone()],
			}),
		)
		.await
		.unwrap();
		assert_eq!(out.missing, vec![hers.clone()], "not yours, not had");
		// …and once they've sent them, it's theirs too
		post_blobs(&db, "housemate", &[(&hers, None, data)]).await;
		let Json(out) = have(
			State(db.clone()),
			Extension(user("housemate")),
			axum::http::HeaderMap::new(),
			Json(HaveIn { hashes: vec![hers] }),
		)
		.await
		.unwrap();
		assert!(out.missing.is_empty(), "on their record now");

		// And garbage is named, not guessed at
		let err = ask(vec!["not-a-hash".into()]).await;
		assert_eq!(err.err().map(|(s, _)| s), Some(StatusCode::BAD_REQUEST));
	}

	/// A run's calls are heard from, and its plan is kept **once**: the
	/// door reads `X-Batch-Files`/`X-Batch-Bytes` beside `X-Batch`, and the
	/// run view later finds them beside counts derived from its records. An
	/// absent plan — an old client, a caller that could not say — writes no
	/// denominator (the call is still on the run's clock), and a later call
	/// of the same run never moves what the first one said
	/// (`docs/ingest_status.md` §5).
	#[tokio::test]
	async fn a_runs_plan_is_kept_with_the_run_and_written_once() {
		let db = new_db();
		let data = b"plan: one part";
		let hex = hex_of(data);
		let run = "ingest_t1h69s_plan01";
		let headers = |files: &str, bytes: &str| {
			let mut h = axum::http::HeaderMap::new();
			h.insert("x-batch", run.parse().unwrap());
			h.insert("x-batch-files", files.parse().unwrap());
			h.insert("x-batch-bytes", bytes.parse().unwrap());
			h
		};

		post_blobs_with(&db, "keeper", headers("2", "8"), &[(&hex, None, data)]).await;
		let state = db
			.rlock()
			.run_state("keeper", run)
			.cloned()
			.expect("the run's state");
		assert_eq!((state.files, state.bytes), (Some(2), Some(8)));
		assert!(state.seen > 0, "the call is on the box's own clock");
		assert_eq!(state.ended, None);

		// A later call of the same run — a second batch, the tree leg —
		// finds the entry and never rewrites it
		let more = b"plan: one more";
		let more_hex = hex_of(more);
		post_blobs_with(&db, "keeper", headers("3", "13"), &[(
			&more_hex, None, more,
		)])
		.await;
		let state = db.rlock().run_state("keeper", run).cloned().unwrap();
		assert_eq!(
			(state.files, state.bytes),
			(Some(2), Some(8)),
			"written once"
		);

		// An old client's call: the run id alone, no plan headers anywhere —
		// still a call, so the run is heard from, but no denominator is
		// invented for it
		let mut bare = axum::http::HeaderMap::new();
		bare.insert("x-batch", "ingest_old_client".parse().unwrap());
		post_blobs_with(&db, "keeper", bare, &[(&hex, None, data)]).await;
		let state = db
			.rlock()
			.run_state("keeper", "ingest_old_client")
			.cloned()
			.expect("a heard-from run");
		assert_eq!(
			(state.files, state.bytes),
			(None, None),
			"no usable number, no entry"
		);
		assert!(state.seen > 0);

		// The mount's write-through has no run id at all — plan headers
		// without one are not a run either
		let mut stray = axum::http::HeaderMap::new();
		stray.insert("x-batch-files", "5".parse().unwrap());
		stray.insert("x-batch-bytes", "50".parse().unwrap());
		post_blobs_with(&db, "keeper", stray, &[(&hex, None, data)]).await;
		assert!(db.rlock().run_state("keeper", "").is_none());

		// Garbage is absence, not a denominator
		let mut junk = axum::http::HeaderMap::new();
		junk.insert("x-batch", "ingest_t1_junk".parse().unwrap());
		junk.insert("x-batch-files", "not a number".parse().unwrap());
		junk.insert("x-batch-bytes", "99999999999999999999999".parse().unwrap());
		post_blobs_with(&db, "keeper", junk, &[(&hex, None, data)]).await;
		let state = db
			.rlock()
			.run_state("keeper", "ingest_t1_junk")
			.cloned()
			.unwrap();
		assert_eq!((state.files, state.bytes), (None, None));
	}

	/// The end door (`docs/ingest_status.md` §5): an `X-Batch` and nothing
	/// else, and the run is marked done on the **box's** clock. Idempotent —
	/// a duplicate is a no-op on the state — and the last word wins: the next
	/// call of the run re-opens it. A missing run id is a 400, never a guess.
	#[tokio::test]
	async fn the_end_door_stamps_the_run_and_a_later_call_reopens_it() {
		let db = new_db();
		let run = "ingest_t1h69s_ends01";
		let call = |run: &str| {
			let mut h = axum::http::HeaderMap::new();
			h.insert("x-batch", run.parse().unwrap());
			h
		};
		// A call first, like any run: the box has heard from it
		let data = b"end: one part";
		post_blobs_with(&db, "keeper", call(run), &[(&hex_of(data), None, data)]).await;
		let heard = db.rlock().run_state("keeper", run).cloned().unwrap().seen;

		let Json(out) = end(State(db.clone()), Extension(user("keeper")), call(run))
			.await
			.unwrap();
		assert_eq!(out.run, run);
		assert!(out.ended >= heard, "the end is stamped at the box's clock");
		let state = db.rlock().run_state("keeper", run).cloned().unwrap();
		assert_eq!(state.ended, Some(out.ended));

		// A duplicate is a no-op on the state (the call still moves the
		// clock — it is a call)
		let Json(again) = end(State(db.clone()), Extension(user("keeper")), call(run))
			.await
			.unwrap();
		assert!(again.ended >= out.ended);
		assert_eq!(
			db.rlock().run_state("keeper", run).cloned().unwrap().ended,
			Some(out.ended),
			"a duplicate end changes nothing"
		);

		// …and a run that speaks again is live again
		post_tree_with(
			&db,
			"keeper",
			call(run),
			serde_json::json!({
				"host": "laptop",
				"root": "/x",
				"entries": [{"path": "a.bin", "kind": "file", "size": 1, "mtime": 0}],
			}),
		)
		.await;
		assert_eq!(
			db.rlock().run_state("keeper", run).cloned().unwrap().ended,
			None,
			"the later call re-opened the run"
		);

		// No run id, nothing to end — and never a guess at somebody's run
		let err = end(
			State(db.clone()),
			Extension(user("keeper")),
			axum::http::HeaderMap::new(),
		)
		.await
		.err()
		.map(|(s, _)| s);
		assert_eq!(err, Some(StatusCode::BAD_REQUEST));
	}

	/// The shown door (`docs/ingest_status.md` §4): the member says their
	/// screen showed this run's card, and the box keeps it — once, with the
	/// first stamp, and without hearing from the run (a glance moves no lease).
	/// A missing run id is a 400, never a guess at somebody else's card.
	#[tokio::test]
	async fn the_shown_door_keeps_the_members_word_once() {
		let db = new_db();
		let run = "ingest_t1h69s_shown1";
		let call = |run: &str| {
			let mut h = axum::http::HeaderMap::new();
			h.insert("x-batch", run.parse().unwrap());
			h
		};
		let data = b"shown: one part";
		post_blobs_with(&db, "keeper", call(run), &[(&hex_of(data), None, data)]).await;
		let heard = db.rlock().run_state("keeper", run).cloned().unwrap().seen;

		let Json(out) = shown(State(db.clone()), Extension(user("keeper")), call(run))
			.await
			.unwrap();
		assert_eq!(out.run, run);
		assert!(out.shown >= heard, "stamped at the box's clock");
		let state = db.rlock().run_state("keeper", run).cloned().unwrap();
		assert_eq!(state.shown, Some(out.shown));
		assert_eq!(state.seen, heard, "a glance is not a call of the run");

		// A duplicate — the same member's other device — answers the first
		// stamp and moves nothing
		let Json(again) = shown(State(db.clone()), Extension(user("keeper")), call(run))
			.await
			.unwrap();
		assert!(again.shown >= out.shown);
		assert_eq!(
			db.rlock().run_state("keeper", run).cloned().unwrap().shown,
			Some(out.shown),
			"shown once, never again"
		);

		// …and another member walking the same id has shown nothing
		let theirs = db.rlock().run_state("other", run).cloned();
		assert!(theirs.is_none(), "the word is per member, per run");

		// No run id, nothing to mark — and never a guess
		let err = shown(
			State(db.clone()),
			Extension(user("keeper")),
			axum::http::HeaderMap::new(),
		)
		.await
		.err()
		.map(|(s, _)| s);
		assert_eq!(err, Some(StatusCode::BAD_REQUEST));
	}

	/// A receipt's landing is the run's **rich** end: the `.receipts` tree
	/// leg files it with the run (host, path, hash, size), and the run's own
	/// row reads `done` with the receipt beside it — so the card can point a
	/// person at the audit trail.
	#[tokio::test]
	async fn a_receipt_landing_is_the_runs_rich_end() {
		let db = new_db();
		let run = "ingest_t1h69s_recpt1";
		let bytes = b"dacru receipt\n";
		let receipt_hex = hex_of(bytes);
		let mut headers = axum::http::HeaderMap::new();
		headers.insert("x-batch", run.parse().unwrap());

		// A record for the run, so its row exists at all
		let data = b"receipt: one part";
		post_blobs_with(&db, "keeper", headers.clone(), &[(
			&hex_of(data),
			None,
			data,
		)])
		.await;

		let out = post_tree_with(
			&db,
			"keeper",
			headers,
			serde_json::json!({
				"host": "laptop",
				"root": "/.receipts",
				"entries": [{
					"path": "run_a.txt",
					"kind": "file",
					"size": bytes.len(),
					"mtime": 0,
					"blake3": receipt_hex,
				}],
			}),
		)
		.await;
		assert_eq!(out.created, 1);

		let state = db.rlock().run_state("keeper", run).cloned().unwrap();
		let receipt = state.receipt.expect("the receipt rides the run");
		assert_eq!(receipt.host, "laptop");
		assert_eq!(receipt.path, "hosts/laptop/.receipts/run_a.txt");
		assert_eq!(receipt.hash, receipt_hex);
		assert_eq!(receipt.size, bytes.len() as u64);

		// …and the row says done, with the receipt on it
		let row = db
			.rlock()
			.runs_page("keeper")
			.runs
			.into_iter()
			.find(|r| r.run == run)
			.expect("the run's own row");
		assert_eq!(row.verdict, crate::db::plans::Verdict::Done);
		assert_eq!(
			row.receipt.expect("the row carries it").path,
			"hosts/laptop/.receipts/run_a.txt"
		);
	}

	/// The owner's rule, pinned: **the end state works for both drag and
	/// drops and ingestions.** A drop's run and an ingest's run are the same
	/// row — the same keys, the same verdict, the same clocks, both plans
	/// attached — whichever door carried the bytes.
	#[tokio::test]
	async fn a_drop_and_an_ingest_produce_the_same_run_shape() {
		let db = new_db();
		let (drop_run, ingest_run) = ("drop_t1_same01", "ingest_t1h69s_same01");
		let plan = |run: &str| {
			let mut h = axum::http::HeaderMap::new();
			h.insert("x-batch", run.parse().unwrap());
			h.insert("x-batch-files", "3".parse().unwrap());
			h.insert("x-batch-bytes", "30".parse().unwrap());
			h
		};

		// The drop door, exactly as the browser rings it: one file, its
		// batch's plan on the call
		let posted = crate::ends::media_post(
			State(db.clone()),
			State(resource_tx()),
			State(None),
			Extension(user("same_shape")),
			test_ip(),
			plan(drop_run),
			Body::from(b"drop: one file".to_vec()),
		)
		.await;
		assert!(posted.is_ok(), "the drop lands");

		// The ingest door: one blob and the tree leg that names it, the same
		// plan on both calls
		let data = b"ingest: one part";
		let hex = hex_of(data);
		post_blobs_with(&db, "same_shape", plan(ingest_run), &[(&hex, None, data)]).await;
		post_tree_with(&db, "same_shape", plan(ingest_run), serde_json::json!({
			"host": "laptop",
			"root": "/x",
			"entries": [{"path": "part.bin", "kind": "file", "size": data.len(), "mtime": 0, "blake3": hex}],
		}))
		.await;

		let runs = db.rlock().runs_page("same_shape").runs;
		let drop = runs
			.iter()
			.find(|r| r.run == drop_run)
			.expect("the drop's run");
		let ingest = runs
			.iter()
			.find(|r| r.run == ingest_run)
			.expect("the ingest's run");

		let keys = |row: &crate::db::facts_mine::RunRow| {
			let v = serde_json::to_value(row).unwrap();
			let mut ks: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
			ks.sort();
			ks
		};
		assert_eq!(keys(drop), keys(ingest), "one row shape, either door");
		assert_eq!(drop.verdict, ingest.verdict);
		assert_eq!(drop.verdict, crate::db::plans::Verdict::Live);
		assert_eq!((drop.plan_files, drop.plan_bytes), (Some(3), Some(30)));
		assert_eq!(ingest.plan_files, drop.plan_files);
		assert_eq!(ingest.plan_bytes, drop.plan_bytes);
		assert_eq!((drop.files, drop.crossing), (1, 0), "the drop lands named");
		assert_eq!(
			(ingest.files, ingest.crossing),
			(1, 0),
			"the tree leg named the ingest's record"
		);
		assert!(
			drop.seen.is_some() && ingest.seen.is_some(),
			"both are heard from"
		);
		assert_eq!(drop.seen.is_some(), ingest.seen.is_some());
		assert_eq!(drop.receipt.is_none(), ingest.receipt.is_none());
	}

	#[tokio::test]
	async fn the_doors_need_a_login() {
		let db = new_db();
		let err = have(
			State(db.clone()),
			Extension(user("public")),
			axum::http::HeaderMap::new(),
			Json(HaveIn { hashes: vec![] }),
		)
		.await
		.err()
		.map(|(s, _)| s);
		assert_eq!(err, Some(StatusCode::FORBIDDEN));

		let err = blobs(
			State(db.clone()),
			Extension(user("public")),
			State(resource_tx()),
			State(None),
			test_ip(),
			axum::http::HeaderMap::new(),
			multipart_of(&[]).await,
		)
		.await
		.err()
		.map(|(s, _)| s);
		assert_eq!(err, Some(StatusCode::FORBIDDEN));

		let err = tree(
			State(db.clone()),
			Extension(user("public")),
			State(resource_tx()),
			test_ip(),
			axum::http::HeaderMap::new(),
			Json(TreeIn {
				host: "laptop".into(),
				root: "/".into(),
				entries: vec![],
				adopt: None,
				device: None,
				key: None,
				proof: None,
			}),
		)
		.await
		.err()
		.map(|(s, _)| s);
		assert_eq!(err, Some(StatusCode::FORBIDDEN));

		let err = post_slice(&db, "public", &hex_of(b"x"), 1, 0, b"x", None)
			.await
			.err()
			.map(|(s, _)| s);
		assert_eq!(err, Some(StatusCode::FORBIDDEN));

		let mut headers = axum::http::HeaderMap::new();
		headers.insert("x-batch", "ingest_t1_login".parse().unwrap());
		let err = end(State(db.clone()), Extension(user("public")), headers)
			.await
			.err()
			.map(|(s, _)| s);
		assert_eq!(err, Some(StatusCode::FORBIDDEN));
	}

	/// The sliced lane whole: slices in order, the resume key on disk
	/// between them, and the last slice landing the verified blob — a
	/// `kept` record with its run kept as `arrival.batch`, the part and
	/// sidecar gone.
	#[tokio::test]
	async fn slices_land_in_order_and_the_resume_key_cleans_up() {
		let db = new_db();
		let data = b"sliced: one blob, three slices".to_vec();
		let size = data.len() as u64;
		let hex = hex_of(&data);
		let b3: BlobHash = hex.parse().unwrap();
		let run = "ingest_t1h69s_slice0";

		let (status, out) = post_slice(&db, "keeper", &hex, size, 0, &data[..10], Some(run))
			.await
			.unwrap();
		assert_eq!(
			(status, out.landed, out.offset),
			(StatusCode::OK, false, 10)
		);
		assert!(
			slice_part(&b3).exists() && slice_off(&b3).exists(),
			"the resume key lives between slices"
		);
		assert_eq!(read_acked(&b3), Some((10, size)));

		let (_, out) = post_slice(&db, "keeper", &hex, size, 10, &data[10..20], Some(run))
			.await
			.unwrap();
		assert_eq!((out.landed, out.offset), (false, 20));
		let (_, out) = post_slice(&db, "keeper", &hex, size, 20, &data[20..], Some(run))
			.await
			.unwrap();
		assert_eq!((out.landed, out.offset), (true, size));

		assert_eq!(fs::read(store::path(&b3)).unwrap(), data, "whole, verified");
		assert!(
			!slice_part(&b3).exists() && !slice_off(&b3).exists(),
			"nothing half-anything left behind"
		);
		let db = db.rlock();
		let media = db.get_by_hash(&b3).expect("a record was born");
		let media = media.rlock();
		assert!(!DB::on_the_counter(&media), "kept: born off the counter");
		assert!(db.is_owner(media.id, "keeper"));
		let arrival = media.arrival.as_ref().expect("the provenance fact");
		assert_eq!(arrival.batch, run, "the run rode X-Batch and was kept");
	}

	/// The whole resume story is one answer: a slice at the wrong offset is
	/// told where to pick up (409 + acked), and sending from there lands.
	#[tokio::test]
	async fn a_wrong_offset_answers_where_to_pick_up() {
		let db = new_db();
		let data = b"sliced: resync me".to_vec();
		let size = data.len() as u64;
		let hex = hex_of(&data);
		let b3: BlobHash = hex.parse().unwrap();

		post_slice(&db, "keeper", &hex, size, 0, &data[..5], None)
			.await
			.unwrap();
		// A fresh run starts at 0, like the client does after a kill
		let (status, out) = post_slice(&db, "keeper", &hex, size, 0, &data[..5], None)
			.await
			.unwrap();
		assert_eq!(
			(status, out.landed, out.offset),
			(StatusCode::CONFLICT, false, 5),
			"the 409 carries the acked offset"
		);
		// The client-shaped resync: seek there, send the rest
		let (status, out) = post_slice(&db, "keeper", &hex, size, 5, &data[5..], None)
			.await
			.unwrap();
		assert_eq!((status, out.landed), (StatusCode::OK, true));
		assert_eq!(fs::read(store::path(&b3)).unwrap(), data);
	}

	/// Idempotent by content address, **for the person on the record**:
	/// after their blob landed, any re-POST of it — whatever its offset or
	/// body — answers landed and moves nothing. That is the second
	/// machine's shortcut, and it is an owner's shortcut past their own
	/// content: this door used to take it for anyone who said the hash,
	/// which was the whole of D1's claim-by-hash chain, and it is now
	/// scoped to owners (a housemate's ask is
	/// `a_hash_alone_is_not_a_key_to_someone_elses_bytes`).
	///
	/// Bytes in the store with no record (an orphan) belong to nobody yet,
	/// so they take the ordinary lane — and the send that crosses it gets
	/// them their record, exactly like the batch door.
	#[tokio::test]
	async fn reposting_after_landed_is_a_noop_and_heals_orphans() {
		let db = new_db();
		let data = b"sliced: send twice".to_vec();
		let size = data.len() as u64;
		let hex = hex_of(&data);
		let b3: BlobHash = hex.parse().unwrap();
		post_slice(&db, "keeper", &hex, size, 0, &data, None)
			.await
			.unwrap();
		let id = db.rlock().get_by_hash(&b3).unwrap().rlock().id;

		// Nonsense offset and size, garbage body: still just "landed"
		let (status, out) = post_slice(&db, "keeper", &hex, 999, 424242, b"whatever", None)
			.await
			.unwrap();
		assert_eq!((status, out.landed), (StatusCode::OK, true));
		assert_eq!(fs::read(store::path(&b3)).unwrap(), data, "nothing moved");
		assert_eq!(
			db.rlock().get_by_hash(&b3).unwrap().rlock().id,
			id,
			"the same record answers"
		);
		assert!(
			!slice_part(&b3).exists(),
			"an owner's re-post never opens a part"
		);

		// An orphan — bytes anchored, no record — heals on a re-send here.
		// Nobody owns them, so the send is a real one: the bytes cross.
		let orphan_data = b"sliced: landed, never recorded";
		let orphan = land(orphan_data);
		let (status, out) = post_slice(
			&db,
			"keeper",
			&orphan.hex(),
			orphan_data.len() as u64,
			0,
			orphan_data,
			None,
		)
		.await
		.unwrap();
		assert_eq!((status, out.landed), (StatusCode::OK, true));
		assert!(db.rlock().get_by_hash(&orphan).is_some(), "on record now");
		assert_eq!(
			fs::read(store::path(&orphan)).unwrap(),
			orphan_data,
			"the bytes that were already there stayed"
		);
		assert!(!slice_part(&orphan).exists(), "and no part is left behind");
	}

	/// A finished part that doesn't answer to its name is refused with a
	/// wiped slate: part and sidecar gone, the store untouched, no record —
	/// and the next attempt starts clean at 0.
	#[tokio::test]
	async fn a_lying_final_slice_is_refused_and_the_slate_wiped() {
		let db = new_db();
		let data = b"sliced: what the wire carried".to_vec();
		let size = data.len() as u64;
		let lying = hex_of(b"sliced: what the caller promised");
		let b3: BlobHash = lying.parse().unwrap();

		post_slice(&db, "keeper", &lying, size, 0, &data[..9], None)
			.await
			.unwrap();
		let (status, out) = post_slice(&db, "keeper", &lying, size, 9, &data[9..], None)
			.await
			.unwrap();
		assert_eq!(status, StatusCode::OK);
		assert!(!out.landed);
		assert!(
			out
				.refused
				.as_deref()
				.is_some_and(|w| w.contains("refusing")),
			"the start-over answer names itself: {:?}",
			out.refused
		);
		assert!(
			!slice_part(&b3).exists() && !slice_off(&b3).exists(),
			"the slate is wiped"
		);
		assert!(
			!store::path(&b3).exists(),
			"nothing lands under a lying name"
		);
		assert!(db.rlock().get_by_hash(&b3).is_none(), "no record");

		// Starting over is clean: the next first slice appends at 0
		let (status, out) = post_slice(&db, "keeper", &lying, size, 0, &data[..4], None)
			.await
			.unwrap();
		assert_eq!((status, out.landed, out.offset), (StatusCode::OK, false, 4));
	}

	/// A kill mid-write leaves bytes past the sidecar — a torn append. The
	/// next opener cuts the part back to what was acked, so the resend of
	/// that slice lands whole instead of poisoning the final verify.
	#[tokio::test]
	async fn a_torn_append_is_cut_back_to_what_was_acked() {
		let db = new_db();
		let data = b"sliced: torn tail, honest end".to_vec();
		let size = data.len() as u64;
		let hex = hex_of(&data);
		let b3: BlobHash = hex.parse().unwrap();

		post_slice(&db, "keeper", &hex, size, 0, &data[..12], None)
			.await
			.unwrap();
		// The kill: bytes hit the part after the last fsynced ack
		let mut torn = fs::read(slice_part(&b3)).unwrap();
		torn.extend_from_slice(b"GARBAGE");
		fs::write(slice_part(&b3), &torn).unwrap();

		// The resend of the same slice from the acked offset lands whole
		let (_, out) = post_slice(&db, "keeper", &hex, size, 12, &data[12..], None)
			.await
			.unwrap();
		assert!(out.landed, "the torn tail was cut, not verified");
		assert_eq!(fs::read(store::path(&b3)).unwrap(), data);
	}

	/// Two writers, one part: the loser is answered coherently — 409 and
	/// the acked offset — and never interleaves a byte.
	#[tokio::test]
	async fn a_second_writer_is_answered_not_interleaved() {
		let db = new_db();
		let data = b"sliced: one hand only".to_vec();
		let size = data.len() as u64;
		let hex = hex_of(&data);
		let b3: BlobHash = hex.parse().unwrap();

		post_slice(&db, "keeper", &hex, size, 0, &data[..7], None)
			.await
			.unwrap();
		// The first writer holds the seat across its await points
		let seat = FlightSeat::take(&hex).expect("the seat is free");
		let (status, out) = post_slice(&db, "keeper", &hex, size, 7, &data[7..], None)
			.await
			.unwrap();
		assert_eq!(
			(status, out.landed, out.offset),
			(StatusCode::CONFLICT, false, 7),
			"the loser hears where things stand, nothing more"
		);
		assert_eq!(
			fs::read(slice_part(&b3)).unwrap(),
			data[..7],
			"not a byte interleaved"
		);
		drop(seat);
		let (_, out) = post_slice(&db, "keeper", &hex, size, 7, &data[7..], None)
			.await
			.unwrap();
		assert!(out.landed, "the seat freed, the send finishes");
		assert_eq!(fs::read(store::path(&b3)).unwrap(), data);
	}

	/// Nonsense is refused flat: a zero size, more bytes than the size has
	/// room for, a size that disagrees with the one the part started with.
	#[tokio::test]
	async fn nonsense_sizes_are_refused_flat() {
		let db = new_db();
		let data = b"sliced: nonsense".to_vec();
		let hex = hex_of(&data);
		let b3: BlobHash = hex.parse().unwrap();

		let err = post_slice(&db, "keeper", &hex, 0, 0, &data, None).await;
		assert_eq!(
			err.err().map(|(s, _)| s),
			Some(StatusCode::BAD_REQUEST),
			"a zero size"
		);

		let err = post_slice(&db, "keeper", &hex, 4, 0, &data, None).await;
		assert_eq!(
			err.err().map(|(s, _)| s),
			Some(StatusCode::BAD_REQUEST),
			"an overshoot"
		);
		assert_eq!(
			read_acked(&b3),
			None,
			"nothing acked for bytes that never should have landed"
		);

		let size = data.len() as u64;
		post_slice(&db, "keeper", &hex, size, 0, &data[..4], None)
			.await
			.unwrap();
		let err = post_slice(&db, "keeper", &hex, size + 5, 4, &data[4..], None).await;
		assert_eq!(
			err.err().map(|(s, _)| s),
			Some(StatusCode::BAD_REQUEST),
			"a size that disagrees with the part's recorded total"
		);

		// And a bad name, for completeness: not hex, no door
		let err = post_slice(&db, "keeper", "not-a-hash", 4, 0, b"aaaa", None).await;
		assert_eq!(err.err().map(|(s, _)| s), Some(StatusCode::BAD_REQUEST));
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

		let db = db.rlock();
		for data in [a, b] {
			let b3 = BlobHash::from(blake3::hash(data));
			assert_eq!(fs::read(store::path(&b3)).unwrap(), data, "bytes anchored");
			let media = db.get_by_hash(&b3).expect("a record was born");
			let media = media.rlock();
			assert!(!DB::on_the_counter(&media), "born off the counter");
			assert!(db.is_owner(media.id, "keeper"));
		}
		assert_eq!(
			db.get(
				db.get_by_hash(&BlobHash::from(blake3::hash(a)))
					.unwrap()
					.rlock()
					.id
			)
			.unwrap()
			.rlock()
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

	/// The route's 200 MB body limit bounds bytes, not parts: with no cap
	/// here one request of ~1.7 M minimal parts is that many spools, seals
	/// and records. The cap counts everything the drain read — a part
	/// refused as a bad name is work the caller still asked for — and it
	/// refuses before that part gets a spool; what the earlier parts already
	/// spooled goes with the call.
	#[tokio::test]
	async fn a_blob_batch_is_refused_past_max_batch_parts() {
		let db = new_db();
		let body = b"cap: the one spool the refusal takes with it".as_slice();
		let landing = hex_of(body);
		let mut parts: Vec<(&str, Option<&str>, &[u8])> = vec![(&landing, None, body)];
		let names: Vec<String> = (0..MAX_BATCH).map(|i| format!("part_{i}")).collect();
		parts.extend(names.iter().map(|n| (n.as_str(), None, b"".as_slice())));

		let answer = blobs(
			State(db.clone()),
			Extension(user("keeper")),
			State(resource_tx()),
			State(None),
			test_ip(),
			axum::http::HeaderMap::new(),
			multipart_of(&parts).await,
		)
		.await;

		match answer {
			Ok(Json(out)) => panic!(
				"a batch past the cap must be refused; the door drained it and \
				 answered {} landed / {} refused",
				out.landed.len(),
				out.refused.len()
			),
			Err((status, why)) => {
				assert_eq!(status, StatusCode::BAD_REQUEST);
				assert_eq!(
					why,
					format!("That's a lot — send up to {MAX_BATCH} parts per call.")
				);
				assert!(temps_of(&landing).is_empty(), "the waiting spool is gone");
				assert!(
					!store::path(&landing.parse().unwrap()).exists(),
					"nothing landed: the batch never reached its hop"
				);
			},
		}
	}

	/// A batch is one hop, not a thousand: every part lands, in the order it
	/// arrived, each with its record, its owner, its name and its size — and
	/// no spool left behind. A temp now outlives the loop turn that wrote
	/// it, so this is what says the guards still close.
	#[tokio::test]
	async fn a_batch_lands_every_part_and_keeps_no_spool() {
		let db = new_db();
		let bodies: Vec<Vec<u8>> = (0..5)
			.map(|i| {
				format!("batch: part {i} of five\n")
					.repeat(i + 1)
					.into_bytes()
			})
			.collect();
		let hexes: Vec<String> = bodies.iter().map(|b| hex_of(b)).collect();
		let names: Vec<String> = (0..5).map(|i| format!("part_{i}.txt")).collect();
		let parts: Vec<(&str, Option<&str>, &[u8])> = (0..5)
			.map(|i| {
				(
					hexes[i].as_str(),
					Some(names[i].as_str()),
					bodies[i].as_slice(),
				)
			})
			.collect();

		let out = post_blobs(&db, "keeper", &parts).await;
		assert_eq!(out.landed, hexes, "every part, in the order it arrived");
		assert!(out.refused.is_empty());

		let db = db.rlock();
		for (i, body) in bodies.iter().enumerate() {
			let b3 = BlobHash::from(blake3::hash(body));
			assert_eq!(fs::read(store::path(&b3)).unwrap(), *body, "bytes anchored");
			let media = db.get_by_hash(&b3).expect("a record was born");
			let media = media.rlock();
			assert!(db.is_owner(media.id, "keeper"));
			assert_eq!(media.name, names[i]);
			// The door counted these bytes on their way through; the meta
			// pass took its word instead of statting
			assert_eq!(media.meta.size, body.len() as u64);
			assert!(temps_of(&hexes[i]).is_empty(), "no spool left behind");
		}
	}

	/// One batch, three kinds of part: bytes the store already holds, bytes
	/// nobody has yet, and a liar. The liar is refused where it stands — its
	/// spool gone, nothing under its name — and both honest parts still
	/// land, records and all. This is the one that says the batched land
	/// kept the loop's promise.
	#[tokio::test]
	async fn a_mixed_batch_lands_the_honest_and_drops_the_liar() {
		let db = new_db();
		// In the store with no record: what a crash between a land and its
		// add leaves. Nobody owns those bytes, so this part crosses like
		// any other and its send is what gets them their record (D1)
		let held = b"mixed: bytes the store already holds".as_slice();
		let held_hex = land(held).hex();
		let fresh = b"mixed: bytes nobody has yet".as_slice();
		let fresh_hex = hex_of(fresh);
		let lie = b"mixed: not those bytes".as_slice();
		let claimed = hex_of(b"mixed: what the liar promised");

		let out = post_blobs(&db, "keeper", &[
			(&held_hex, None, held),
			(&claimed, None, lie),
			(&fresh_hex, Some("fresh.txt"), fresh),
		])
		.await;

		assert_eq!(out.landed, vec![held_hex.clone(), fresh_hex.clone()]);
		assert_eq!(out.refused.len(), 1);
		assert_eq!(out.refused[0].hash, claimed);
		assert!(
			out.refused[0].why.contains(&hex_of(lie)),
			"the refusal says what the bytes hash to"
		);
		assert!(
			!store::path(&claimed.parse().unwrap()).exists(),
			"nothing lands under a lying name"
		);
		assert!(temps_of(&claimed).is_empty(), "the liar's spool is gone");
		assert!(temps_of(&fresh_hex).is_empty());

		let db = db.rlock();
		for data in [held, fresh] {
			let b3 = BlobHash::from(blake3::hash(data));
			assert_eq!(fs::read(store::path(&b3)).unwrap(), data, "bytes anchored");
			let media = db.get_by_hash(&b3).expect("on record");
			let media = media.rlock();
			assert!(db.is_owner(media.id, "keeper"));
			assert_eq!(media.meta.size, data.len() as u64);
		}
	}

	/// A torn body is answered for the whole call — nothing after the tear
	/// is readable — and the guards take every spool with them, including
	/// the ones already written and waiting on the batch's hop.
	#[tokio::test]
	async fn a_torn_body_is_answered_for_the_call_and_leaves_no_spools() {
		let db = new_db();
		let whole = b"torn: the part that made it through".as_slice();
		let whole_hex = hex_of(whole);
		let cut = b"torn: the part that got cut off".as_slice();
		let cut_hex = hex_of(cut);

		let boundary = "ingest_test_boundary";
		let mut body = Vec::new();
		let mut part = |name: &str, bytes: &[u8]| {
			body.extend_from_slice(
				format!(
					"--{boundary}\r\nContent-Disposition: form-data; \
					 name=\"{name}\"\r\n\r\n"
				)
				.as_bytes(),
			);
			body.extend_from_slice(bytes);
			body.extend_from_slice(b"\r\n");
		};
		part(&whole_hex, whole);
		part(&cut_hex, cut);
		// …and the body just stops: no closing boundary, so the last part is
		// unreadable and everything past it is gone with it
		let req = axum::http::Request::builder()
			.header(
				"content-type",
				format!("multipart/form-data; boundary={boundary}"),
			)
			.body(Body::from(body))
			.unwrap();
		let answer = blobs(
			State(db.clone()),
			Extension(user("keeper")),
			State(resource_tx()),
			State(None),
			test_ip(),
			axum::http::HeaderMap::new(),
			Multipart::from_request(req, &()).await.unwrap(),
		)
		.await;
		let Err((status, why)) = answer else {
			panic!("a torn body is answered for the whole call");
		};
		assert_eq!(status, StatusCode::BAD_REQUEST);
		// Torn mid-part, so the tear is the write loop's to find — which is
		// what puts the whole part before it in the batch's pending pile
		assert!(why.starts_with("Body error:"), "{why}");

		assert!(
			temps_of(&whole_hex).is_empty(),
			"the spool that was waiting on the hop is gone"
		);
		assert!(temps_of(&cut_hex).is_empty(), "and so is the torn one");
		assert!(
			!store::path(&whole_hex.parse().unwrap()).exists(),
			"nothing landed: the batch never reached its hop"
		);
		assert!(
			db.rlock()
				.get_by_hash(&BlobHash::from(blake3::hash(whole)))
				.is_none(),
			"and nothing was recorded"
		);
	}

	/// Re-posting is `landed` again (never an error), dedup adds owners,
	/// and an already-curated record is never flipped back to the attic.
	///
	/// What changed with D1 is the *price* of that second owner: joining a
	/// record somebody else made takes the bytes, streamed and hashed by
	/// this door on this request. The stranger's part no longer rides by
	/// unread — it is the honest upload above, and it costs one upload,
	/// never a second copy in the store: dedup is content-addressed and
	/// [`store::land_hashed`] keeps the temp rather than overwriting a
	/// blob that's already there.
	#[tokio::test]
	async fn reposting_is_idempotent_and_dedup_adds_owners() {
		let db = new_db();
		let data = b"idempotent: same bytes twice".as_slice();
		let hex = hex_of(data);

		let out = post_blobs(&db, "first", &[(&hex, None, data)]).await;
		assert_eq!(out.landed, vec![hex.clone()]);
		let id = {
			let db = db.rlock();
			let media = db.get_by_hash(&BlobHash::from(blake3::hash(data))).unwrap();
			let id = media.rlock().id;
			assert!(!DB::on_the_counter(&media.rlock()));
			id
		};

		// Again, as somebody else, with the bytes: landed, same record, one
		// more owner — and the store still holds exactly one copy of them
		let out = post_blobs(&db, "second", &[(&hex, None, data)]).await;
		assert_eq!(out.landed, vec![hex.clone()]);
		assert!(out.refused.is_empty(), "a re-post is not an error");
		{
			let db = db.rlock();
			assert!(db.is_owner(id, "first"));
			assert!(db.is_owner(id, "second"));
			assert_eq!(
				db.get_by_hash(&BlobHash::from(blake3::hash(data)))
					.unwrap()
					.rlock()
					.id,
				id,
				"one record for the bytes, not one each"
			);
		}
		assert_eq!(fs::read(store::path(&hex.parse().unwrap())).unwrap(), data);
		assert!(
			temps_of(&hex).is_empty(),
			"the joiner's copy was let go, not landed twice"
		);

		// Promote it, ingest the same bytes again — the gallery keeps it
		db.wlock().put_on_the_counter(id, true, "first").unwrap();
		let curated_data = data;
		post_blobs(&db, "third", &[(&hex, None, curated_data)]).await;
		let db = db.rlock();
		assert!(
			DB::on_the_counter(&db.get(id).unwrap().rlock()),
			"ingest never takes a record off the counter"
		);
		assert!(db.is_owner(id, "third"));
	}

	/// D1, the whole chain, closed: an address is not a credential.
	///
	/// A hash is easy to come by — a listing row, a journal entry, a
	/// housemate's screen — and it used to be enough: name it at either
	/// landing door with nothing behind it and the box wrote you onto the
	/// record, which is what the blob door reads ownership from. So the
	/// skip-past-the-bytes shortcut is an *owner's*, and everyone else
	/// sends the file. Sending it is all it takes — this is a household,
	/// not a vault — but sending it is not nothing, and it is exactly what
	/// nobody who only harvested the name can do.
	#[tokio::test]
	async fn a_hash_alone_is_not_a_key_to_someone_elses_bytes() {
		let db = new_db();
		let data = b"anna's photo, nobody else's yet".as_slice();
		let hex = hex_of(data);
		let b3: BlobHash = hex.parse().unwrap();
		post_blobs(&db, "anna", &[(&hex, Some("photo.jpg"), data)]).await;
		let id = db.rlock().get_by_hash(&b3).unwrap().rlock().id;

		// Bob, the batch door, the name and an empty body
		let out = post_blobs(&db, "bob", &[(&hex, None, b"")]).await;
		assert!(out.landed.is_empty(), "nothing landed for the asking");
		assert_eq!(out.refused.len(), 1);
		assert_eq!(out.refused[0].hash, hex);
		assert!(!db.rlock().is_owner(id, "bob"), "and no ownership either");

		// Bob, the sliced door, the plan's own attack: `?size=1`, no body
		let (status, out) = post_slice(&db, "bob", &hex, 1, 0, b"", None).await.unwrap();
		assert_eq!((status, out.landed), (StatusCode::OK, false));
		assert!(!db.rlock().is_owner(id, "bob"));
		// …and with a body that isn't the file, the store's own refusal
		let (_, out) = post_slice(&db, "bob", &hex, 1, 0, b"x", None)
			.await
			.unwrap();
		assert!(!out.landed);
		assert!(out.refused.is_some(), "bytes that lie are said so");
		assert!(!db.rlock().is_owner(id, "bob"));

		// The shared tail says it in one sentence, whichever door asks
		let why = record_landed(
			&db,
			"bob",
			&crate::db::Arrival::ingested(""),
			b3,
			String::new(),
			&None,
			None,
			None,
			false,
		)
		.await
		.unwrap();
		assert_eq!(why, Some(SEND_THE_BYTES));

		// Anna's bytes never moved, and her record is still hers alone
		assert_eq!(fs::read(store::path(&b3)).unwrap(), data);
		assert!(temps_of(&hex).is_empty());
		{
			let db = db.rlock();
			assert!(db.is_owner(id, "anna"));
			assert_eq!(db.owned("bob").len(), 0);
		}

		// Now Bob sends the file itself: one owner more, one record still
		let out = post_blobs(&db, "bob", &[(&hex, None, data)]).await;
		assert_eq!(out.landed, vec![hex.clone()]);
		let db = db.rlock();
		assert!(db.is_owner(id, "bob"), "the bytes bought the record");
		assert_eq!(
			db.get_by_hash(&b3).unwrap().rlock().id,
			id,
			"the same record — dedup never made a second"
		);
		assert_eq!(fs::read(store::path(&b3)).unwrap(), data);
	}

	/// The have-protocol's whole trick, and D1 doesn't touch it: the same
	/// person on a second machine is already on the record, so her parts
	/// ride by unread — no spool, no re-read of a 4 GB video, nothing on
	/// the wire but the names.
	#[tokio::test]
	async fn the_second_machine_still_rides_by_unread() {
		let db = new_db();
		let data = b"the same photo, on the laptop and on the phone".as_slice();
		let hex = hex_of(data);
		let b3: BlobHash = hex.parse().unwrap();
		post_blobs(&db, "anna", &[(&hex, Some("photo.jpg"), data)]).await;
		let id = db.rlock().get_by_hash(&b3).unwrap().rlock().id;

		// `have` tells her machine not to bother…
		let Json(out) = have(
			State(db.clone()),
			Extension(user("anna")),
			axum::http::HeaderMap::new(),
			Json(HaveIn {
				hashes: vec![hex.clone()],
			}),
		)
		.await
		.unwrap();
		assert!(out.missing.is_empty(), "she already has it here");

		// …and a part that comes anyway is never read: the body could be
		// anything, because the record it names is already hers
		let out = post_blobs(&db, "anna", &[(&hex, None, b"not the bytes at all")]).await;
		assert_eq!(out.landed, vec![hex.clone()]);
		assert!(out.refused.is_empty());
		assert!(temps_of(&hex).is_empty(), "nothing was spooled");
		let db = db.rlock();
		assert_eq!(
			fs::read(store::path(&b3)).unwrap(),
			data,
			"her bytes, untouched"
		);
		assert_eq!(db.get_by_hash(&b3).unwrap().rlock().id, id);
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

		let db = db.rlock();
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

	/// A blob sent with nothing to say about its filename — dacru's whole
	/// lane — gets its name from the tree leg that files it. Without this a
	/// record stays blank forever: the blob never crosses twice, so no
	/// later upload can name it.
	#[tokio::test]
	async fn the_tree_leg_names_a_nameless_record() {
		let db = new_db();
		let bytes = b"a lake, at dusk";
		let hash = hex_of(bytes);
		// The batch door's own shape: the part is named for the hash, and
		// carries no filename at all
		post_blobs(&db, "bob", &[(hash.as_str(), None, bytes)]).await;
		let id = db.rlock().id_by_hash(&hash.parse().unwrap()).unwrap();
		assert_eq!(
			db.rlock().get(id).unwrap().rlock().name,
			"",
			"nothing named it yet"
		);

		post_tree(
			&db,
			"bob",
			json!({
				"host": "laptop",
				"root": "/home/bob",
				"entries": [
					{"path": "pics/lake.jpg", "kind": "file", "size": 15,
					 "mtime": 1, "blake3": hash},
				]
			}),
		)
		.await;
		assert_eq!(
			db.rlock().get(id).unwrap().rlock().name,
			"lake.jpg",
			"the leaf, not the path"
		);

		// A second leg for the same bytes doesn't rename it, and neither
		// does a later filing over a name a person chose
		db.wlock()
			.patch(id, Some("dusk.jpg".into()), None, None, "bob")
			.unwrap();
		post_tree(
			&db,
			"bob",
			json!({
				"host": "laptop",
				"root": "/home/bob",
				"entries": [
					{"path": "backup/copy.jpg", "kind": "file", "size": 15,
					 "mtime": 2, "blake3": hash},
				]
			}),
		)
		.await;
		assert_eq!(
			db.rlock().get(id).unwrap().rlock().name,
			"dusk.jpg",
			"only an empty name fills — a rename outranks any later leg"
		);
	}

	/// The naming pass is the owner's own: filing a path for someone
	/// else's bytes says nothing about their record.
	#[tokio::test]
	async fn a_tree_leg_never_names_someone_elses_record() {
		let db = new_db();
		let bytes = b"bob's own";
		let hash = hex_of(bytes);
		post_blobs(&db, "bob", &[(hash.as_str(), None, bytes)]).await;
		let id = db.rlock().id_by_hash(&hash.parse().unwrap()).unwrap();

		post_tree(
			&db,
			"eve",
			json!({
				"host": "eve-pc",
				"root": "/home/eve",
				"entries": [
					{"path": "guess.jpg", "kind": "file", "size": 9,
					 "mtime": 1, "blake3": hash},
				]
			}),
		)
		.await;
		assert_eq!(
			db.rlock().get(id).unwrap().rlock().name,
			"",
			"eve's path names eve's records, nobody else's"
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
			let db = db.rlock();
			let tree = db.tree();
			let data = tree.lookup(Tree::root(), "hosts").unwrap();
			let data = tree.lookup(data, "pc").unwrap();
			let data = tree.lookup(data, "data").unwrap();
			let a = tree.lookup(data, "a").unwrap();
			tree.lookup(a, "file.bin").unwrap()
		};

		let out = post_tree(&db, "bob", body(2)).await;
		assert_eq!((out.created, out.updated), (0, 2), "an upsert, not a copy");

		let db = db.rlock();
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

		let db = db.rlock();
		let b3: BlobHash = hex.parse().unwrap();
		let record = db.get_by_hash(&b3).expect("a record was born").rlock().id;
		let ids = |owner: &str| {
			db.owned(owner)
				.iter()
				.map(|m| m.rlock().id)
				.collect::<Vec<_>>()
		};
		assert_eq!(ids("laptop"), vec![record], "one record for the laptop");
		assert_eq!(
			ids("phone"),
			vec![record],
			"…and the same one for the phone"
		);
	}

	/// **The address rides the record** (docs/family_services.md, "The bytes
	/// half"): with a real pool behind the door, an ingest seals the original
	/// and the record carries the sealed manifest's address — the handle GC's
	/// marks and a later restore both need. The b3 stays the identity; this is
	/// only where the bytes are.
	#[tokio::test]
	async fn an_ingested_record_carries_its_pools_address() {
		let db = new_db();
		let pool = pool_for("carries_address");
		let data = b"pool: the original, sealed".as_slice();
		let hash = hex_of(data);
		let out = blobs(
			State(db.clone()),
			Extension(user("ingester")),
			State(resource_tx()),
			State(Some(pool)),
			test_ip(),
			axum::http::HeaderMap::new(),
			multipart_of(&[(&hash, Some("original.bin"), data)]).await,
		)
		.await
		.map(|Json(v)| v)
		.expect("the batch should be answered");
		assert_eq!(out.landed, vec![hash.clone()]);

		let b3: BlobHash = hash.parse().unwrap();
		let media = db.rlock().get_by_hash(&b3).expect("on record");
		let address = media
			.rlock()
			.meta
			.pool()
			.expect("the record carries the manifest's address");
		assert!(
			pool.store().has(&address),
			"the sealed manifest is in the pool"
		);
		// …and the address reads back to the exact bytes that landed.
		let mut reader = pool
			.restore_file_reader(store::POOL_DATASET, &address)
			.unwrap();
		let mut back = Vec::new();
		reader.read_to_end(&mut back).unwrap();
		assert_eq!(back, data);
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
				.rlock()
				.get_by_hash(&b3)
				.expect("a record was born, whatever the kind");
			assert!(
				media.rlock().arrival.is_some(),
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
				State(db.clone()),
				State(tx.clone()),
				State(None),
				Extension(user("uploader")),
				test_ip(),
				headers,
				Body::from(data.to_vec()),
			)
			.await;
			assert!(posted.is_ok(), "{name} was refused for its kind");
		}
		assert_eq!(
			db.rlock().get_all("uploader").len(),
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
				State(db.clone()),
				State(tx.clone()),
				State(None),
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
			.rlock()
			.get_all("keeper")
			.iter()
			.map(|m| m.rlock().id)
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
			.rlock()
			.get_all("keeper")
			.iter()
			.map(|m| m.rlock().id)
			.collect();
		assert_eq!(
			gallery_after, gallery_before,
			"the gallery view is byte-identical after the ingest"
		);
		assert_eq!(
			db.rlock().tasks_len(),
			0,
			"zero conversions minted by the ingest"
		);

		// One ask — a view rendering a page, or a mount faulting in — mints
		// exactly what was asked for: the picture's own three policy
		// versions ([`INITIAL_VERSIONS`]'s "image" entry, the thumb door's
		// own small rung among them), nothing about
		// the other nineteen home files or the gallery photo
		let (asked_hex, _) = home.last().unwrap();
		let asked_id = db
			.rlock()
			.get_by_hash(&asked_hex.parse().unwrap())
			.unwrap()
			.rlock()
			.id;
		// The demand signal itself, through the door the socket's own
		// pages send it from ([`crate::socket::prewarm_page`]) — never a
		// second spelling of the same ask.
		crate::socket::prewarm_page(&db, &[asked_id]);
		assert_eq!(
			db.rlock().tasks_len(),
			4,
			"exactly this record's own policy versions, nothing else"
		);
	}

	// ── the machine identity: `hosts/` keyed by device id ─────────────────

	/// The device key rides whole and proves the run it signs: a bad proof,
	/// a proof over another run, or a device that isn't the key's id is a
	/// 401, and any one identity field alone is a 400. Nothing is minted.
	#[tokio::test]
	async fn a_keyed_call_rides_whole_and_proves_its_run() {
		let db = new_db();
		let key = device_key();
		let run = "machine-run-1";
		let device = key.id();
		let entries = json!([{"path": "a.txt", "kind": "file", "size": 1, "mtime": 1}]);
		let body = |proof: String, device: String| {
			json!({
				"host": "laptop",
				"root": "/home/ann",
				"entries": entries,
				"device": device,
				"key": key.public(),
				"proof": proof,
			})
		};

		let junk = body("00".repeat(64), device.clone());
		let (status, _) = post_tree_run(&db, "alice", run, junk).await.unwrap_err();
		assert_eq!(status, StatusCode::UNAUTHORIZED, "a proof that isn't one");

		// A proof over another run never replays onto this one's journal
		let elsewhere =
			key.sign(client::batch::machine_proof_body(&device, "another-run").as_bytes());
		let (status, _) = post_tree_run(&db, "alice", run, body(elsewhere, device.clone()))
			.await
			.unwrap_err();
		assert_eq!(status, StatusCode::UNAUTHORIZED, "another run's proof");

		// The id and the key disagree: no proof can paper over that
		let proof = key.sign(client::batch::machine_proof_body(&device, run).as_bytes());
		let (status, _) =
			post_tree_run(&db, "alice", run, body(proof.clone(), "zuzuz_zuzuz".into()))
				.await
				.unwrap_err();
		assert_eq!(
			status,
			StatusCode::UNAUTHORIZED,
			"device is not the key's id"
		);

		// Any one of the three alone is a call that doesn't ride whole
		let (status, _) = post_tree_run(
			&db,
			"alice",
			run,
			json!({
				"host": "laptop",
				"root": "/home/ann",
				"entries": [],
				"key": key.public(),
			}),
		)
		.await
		.unwrap_err();
		assert_eq!(status, StatusCode::BAD_REQUEST, "only the key");

		// A keyed call names the run its proof is over
		let (status, _) = post_tree_run(&db, "alice", "", body(proof, device))
			.await
			.unwrap_err();
		assert_eq!(status, StatusCode::BAD_REQUEST, "a keyed call with no run");

		assert!(
			db.rlock().tree().hosts().is_none(),
			"nothing was minted by any refusal"
		);
	}

	/// Rule 4/5, from the other side: a second key meeting an owned tree is
	/// refused with both roads, and the tree it met doesn't move a hair.
	#[tokio::test]
	async fn a_second_key_cannot_write_an_owned_tree() {
		let db = new_db();
		let alice = device_key();
		let entries = json!([{"path": "a.txt", "kind": "file", "size": 1, "mtime": 1}]);
		post_machine(&db, "alice", &alice, "laptop", None, entries.clone())
			.await
			.expect("alice's first ingest");
		let root = machine_root(&db, &alice.id()).expect("the machine root");
		let child = {
			let db = db.rlock();
			let tree = db.tree();
			tree.lookup(machine_home(tree, root), "a.txt").unwrap()
		};

		let stranger = device_key();
		let (status, sentence) =
			post_machine(&db, "alice", &stranger, "laptop", None, entries)
				.await
				.expect_err("a second key into an owned tree is refused");
		assert_eq!(status, StatusCode::CONFLICT);
		assert_eq!(
			sentence,
			"`laptop` belongs to another install. Is this that machine, reinstalled? \
			 `dacru ingest --adopt laptop`. Otherwise file it as a new machine: `--as laptop-2`."
		);

		// Nothing moved: no slot for the stranger, the tree where it was,
		// every child in place.
		let db = db.rlock();
		let tree = db.tree();
		assert!(tree.machine_of(&stranger.id()).is_none());
		assert_eq!(tree.machine_of(&alice.id()), Some(root));
		assert_eq!(tree.lookup(machine_home(tree, root), "a.txt"), Some(child));
		assert_eq!(
			tree.slot_of(root),
			Some((tree.hosts().unwrap(), alice.id().as_str()))
		);
		assert_eq!(tree.readdir(tree.hosts().unwrap()).count(), 1);
	}

	/// Rule 4: the same key updates in place — same inode, fresh facts —
	/// and a new hostname from the same key only relabels: the slot and
	/// every entry under it stay exactly where they are.
	#[tokio::test]
	async fn the_same_key_updates_in_place_and_a_hostname_change_only_relabels() {
		let db = new_db();
		let key = device_key();
		let body = |size: u64| json!([{"path": "a/file.bin", "kind": "file", "size": size, "mtime": size}]);
		let out = post_machine(&db, "bob", &key, "pc", None, body(1))
			.await
			.unwrap();
		assert_eq!((out.created, out.updated), (1, 0));
		let root = machine_root(&db, &key.id()).expect("the machine root");
		let file = {
			let db = db.rlock();
			let tree = db.tree();
			let a = tree.lookup(machine_home(tree, root), "a").unwrap();
			tree.lookup(a, "file.bin").unwrap()
		};

		let out = post_machine(&db, "bob", &key, "pc", None, body(2))
			.await
			.unwrap();
		assert_eq!((out.created, out.updated), (0, 1), "an upsert, not a copy");
		{
			let db = db.rlock();
			let tree = db.tree();
			let entry = tree.stat(file).expect("the inode survived the re-ingest");
			assert_eq!((entry.size, entry.mtime), (2, 2), "updated in place");
			assert_eq!(tree.machine_label(root).as_deref(), Some("pc"));
		}

		// A hostname change: relabel, never a second tree.
		let out = post_machine(&db, "bob", &key, "pc-2", None, body(2))
			.await
			.unwrap();
		assert_eq!((out.created, out.updated), (0, 1));
		let db = db.rlock();
		let tree = db.tree();
		assert_eq!(tree.machine_of(&key.id()), Some(root), "one tree, one key");
		assert_eq!(
			tree.slot_of(root).map(|(_, name)| name),
			Some(key.id().as_str()),
			"the slot never moved"
		);
		assert_eq!(tree.stat(root).unwrap().label, "pc-2", "the label did");
		assert_eq!(
			tree.lookup(
				tree.lookup(machine_home(tree, root), "a").unwrap(),
				"file.bin"
			),
			Some(file),
			"and every child kept its id"
		);
		assert!(
			tree.machine_of("pc").is_none() && tree.machine_of("pc-2").is_none(),
			"a label is never a slot"
		);
	}

	/// Rule 6: `--adopt` is the owner's yes — the key moves to this install,
	/// the claim is journaled on the entry `{at, by, from_id, from_key}`,
	/// and the old install's next ingest is refused by it.
	#[tokio::test]
	async fn adopting_moves_the_key_and_revokes_the_old_one() {
		let db = new_db();
		let old = device_key();
		let entries = json!([{"path": "photo.jpg", "kind": "file", "size": 9, "mtime": 1}]);
		post_machine(&db, "alice", &old, "laptop", None, entries.clone())
			.await
			.unwrap();
		let root = machine_root(&db, &old.id()).expect("alice's machine");
		let photo = {
			let db = db.rlock();
			let tree = db.tree();
			tree.lookup(machine_home(tree, root), "photo.jpg").unwrap()
		};

		// The reinstall: a fresh key, the same label, `--adopt`.
		let new = device_key();
		let out = post_machine(&db, "alice", &new, "laptop", Some("laptop"), entries)
			.await
			.expect("the owner's yes");
		assert_eq!((out.created, out.updated), (0, 1), "a claim, never a copy");
		{
			let db = db.rlock();
			let tree = db.tree();
			assert!(tree.machine_of(&old.id()).is_none(), "the old slot is gone");
			assert_eq!(
				tree.machine_of(&new.id()),
				Some(root),
				"the same entry, re-keyed"
			);
			assert_eq!(
				tree.slot_of(root).map(|(_, name)| name),
				Some(new.id().as_str())
			);
			assert_eq!(
				tree.lookup(machine_home(tree, root), "photo.jpg"),
				Some(photo),
				"every child keeps its id"
			);
			let entry = tree.stat(root).unwrap();
			assert_eq!(entry.machine, new.public());
			assert_eq!(entry.label, "laptop");
			assert_eq!(entry.adoptions.len(), 1, "the claim is the record");
			let adoption = &entry.adoptions[0];
			assert_eq!(adoption.by, "alice");
			assert_eq!(adoption.from_id, old.id());
			assert_eq!(adoption.from_key, old.public());
			assert!(adoption.at > 0, "when, too");
		}

		// The old install's next ingest meets the adoption record.
		let (status, sentence) = post_machine(&db, "alice", &old, "laptop", None, json!([]))
			.await
			.expect_err("the old key is revoked");
		assert_eq!(status, StatusCode::CONFLICT);
		assert!(sentence.contains("this tree was adopted"), "{sentence}");
	}

	/// Rule 3, both verbs: another account can neither write into the
	/// owner's machine nor adopt it — 403, and nothing minted.
	#[tokio::test]
	async fn another_account_cannot_write_or_adopt_a_machine() {
		let db = new_db();
		let alice = device_key();
		let entries = json!([{"path": "a.txt", "kind": "file", "size": 1, "mtime": 1}]);
		post_machine(&db, "alice", &alice, "laptop", None, entries)
			.await
			.unwrap();
		let root = machine_root(&db, &alice.id()).unwrap();

		let eve = device_key();
		let (status, sentence) = post_machine(
			&db,
			"eve",
			&eve,
			"laptop",
			None,
			json!([{"path": "steal.txt", "kind": "file", "size": 1, "mtime": 1}]),
		)
		.await
		.expect_err("eve cannot write alice's tree");
		assert_eq!(status, StatusCode::FORBIDDEN);
		assert_eq!(
			sentence,
			"`laptop` is another machine's name here. File yours as a new one: \
			 `dacru ingest --as laptop-2`."
		);

		let (status, sentence) =
			post_machine(&db, "eve", &eve, "eve-pc", Some("laptop"), json!([]))
				.await
				.expect_err("eve cannot adopt alice's tree");
		assert_eq!(status, StatusCode::FORBIDDEN);
		assert_eq!(
			sentence,
			"`laptop` is another account's machine — only its owner can adopt it."
		);

		let db = db.rlock();
		let tree = db.tree();
		assert!(tree.machine_of(&eve.id()).is_none(), "no tree was minted");
		assert!(tree.lookup(root, "steal.txt").is_none());
		assert!(tree.stat(root).unwrap().adoptions.is_empty());
		assert_eq!(tree.stat(root).unwrap().provenance, "alice");
	}

	/// Rule 7: a collision is refused with both roads, and `--as <new name>`
	/// (the label the client presents) files a second, living tree. Nothing
	/// auto-suffixes.
	#[tokio::test]
	async fn a_name_collision_refuses_and_as_files_a_second_tree() {
		let db = new_db();
		let first = device_key();
		let second = device_key();
		post_machine(
			&db,
			"alice",
			&first,
			"laptop",
			None,
			json!([{"path": "one.txt", "kind": "file", "size": 1, "mtime": 1}]),
		)
		.await
		.unwrap();

		let (status, sentence) = post_machine(
			&db,
			"alice",
			&second,
			"laptop",
			None,
			json!([{"path": "two.txt", "kind": "file", "size": 2, "mtime": 2}]),
		)
		.await
		.expect_err("the taken label refuses");
		assert_eq!(status, StatusCode::CONFLICT);
		assert_eq!(
			sentence,
			"`laptop` belongs to another install. Is this that machine, reinstalled? \
			 `dacru ingest --adopt laptop`. Otherwise file it as a new machine: `--as laptop-2`."
		);

		let out = post_machine(
			&db,
			"alice",
			&second,
			"laptop-2",
			None,
			json!([{"path": "two.txt", "kind": "file", "size": 2, "mtime": 2}]),
		)
		.await
		.expect("`--as` files a new machine");
		assert_eq!(out.created, 1, "a fresh tree, one entry");

		let db = db.rlock();
		let tree = db.tree();
		let one = tree.machine_of(&first.id()).unwrap();
		let two = tree.machine_of(&second.id()).unwrap();
		assert_ne!(one, two);
		assert_eq!(tree.machine_label(one).as_deref(), Some("laptop"));
		assert_eq!(tree.machine_label(two).as_deref(), Some("laptop-2"));
		assert!(
			tree.lookup(machine_home(tree, one), "one.txt").is_some()
				&& tree.lookup(machine_home(tree, one), "two.txt").is_none(),
			"the collision wrote nothing"
		);
		assert!(
			tree.lookup(machine_home(tree, two), "two.txt").is_some()
				&& tree.lookup(machine_home(tree, two), "one.txt").is_none(),
			"`--as` files its own"
		);
	}

	/// Rule 8: a pre-keying tree (`hosts/<hostname>`, no key) is claimed by
	/// its owner's first keyed ingest — same entry, slot moved to the id,
	/// label set, the claim journaled `from_key: ""` — and refused to
	/// everyone else, on either road.
	#[tokio::test]
	async fn a_legacy_tree_is_claimed_by_its_owners_first_keyed_ingest() {
		let db = new_db();
		post_tree(
			&db,
			"alice",
			json!({
				"host": "laptop",
				"root": "/home/ann",
				"entries": [{"path": "a.txt", "kind": "file", "size": 1, "mtime": 1}],
			}),
		)
		.await;
		let legacy = machine_root(&db, "laptop").expect("the legacy tree");
		let child = {
			let db = db.rlock();
			let tree = db.tree();
			tree.lookup(machine_home(tree, legacy), "a.txt").unwrap()
		};
		{
			let db = db.rlock();
			let tree = db.tree();
			assert!(tree.stat(legacy).unwrap().machine.is_empty(), "unkeyed");
			assert!(tree.stat(legacy).unwrap().label.is_empty(), "unlabelled");
		}

		// A different account, on the same pre-keying road: 403.
		let (status, _) = post_tree_run(
			&db,
			"eve",
			"",
			json!({
				"host": "laptop",
				"root": "/home/eve",
				"entries": [{"path": "steal.txt", "kind": "file", "size": 1, "mtime": 1}],
			}),
		)
		.await
		.expect_err("not eve's tree to file into");
		assert_eq!(status, StatusCode::FORBIDDEN);

		// The owner's first keyed ingest claims it.
		let key = device_key();
		let out = post_machine(
			&db,
			"alice",
			&key,
			"laptop",
			None,
			json!([{"path": "b.txt", "kind": "file", "size": 2, "mtime": 2}]),
		)
		.await
		.expect("the owner's first keyed ingest");
		assert_eq!(out.created, 1, "one fresh entry, no fresh tree");
		{
			let db = db.rlock();
			let tree = db.tree();
			assert!(
				tree.machine_of("laptop").is_none(),
				"the slot moved to the id"
			);
			assert_eq!(tree.machine_of(&key.id()), Some(legacy), "the same entry");
			assert_eq!(
				tree.lookup(machine_home(tree, legacy), "a.txt"),
				Some(child),
				"children never move"
			);
			let entry = tree.stat(legacy).unwrap();
			assert_eq!(entry.machine, key.public());
			assert_eq!(entry.label, "laptop");
			assert_eq!(entry.adoptions.len(), 1);
			assert_eq!(entry.adoptions[0].by, "alice");
			assert_eq!(entry.adoptions[0].from_id, "laptop");
			assert_eq!(entry.adoptions[0].from_key, "", "nobody's key was revoked");
		}

		// A keyed stranger meets the now-keyed tree: 403.
		let eve = device_key();
		let (status, _) = post_machine(&db, "eve", &eve, "laptop", None, json!([]))
			.await
			.expect_err("alice's tree is alice's");
		assert_eq!(status, StatusCode::FORBIDDEN);
	}

	/// Rule 9: `dacru machines` lists the asker's own machines — keyed and
	/// legacy alike, by name then id, `name` falling back to the slot — and
	/// another account's list is its own, never a neighbour's row.
	#[tokio::test]
	async fn the_machines_door_lists_the_askers_own() {
		let db = new_db();
		let alice = device_key();
		post_machine(&db, "alice", &alice, "laptop", None, json!([]))
			.await
			.unwrap();
		// A legacy tree: its slot is its name, and it has no `seen` yet.
		post_tree(
			&db,
			"alice",
			json!({"host": "old-pc", "root": "/home/alice", "entries": []}),
		)
		.await;
		let eve = device_key();
		post_machine(&db, "eve", &eve, "eve-pc", None, json!([]))
			.await
			.unwrap();

		let Json(out) = machines(State(db.clone()), Extension(user("alice")))
			.await
			.expect("logged in");
		let listed: Vec<(String, String)> = out
			.machines
			.iter()
			.map(|m| (m.id.clone(), m.name.clone()))
			.collect();
		assert_eq!(
			listed,
			vec![
				(alice.id(), "laptop".to_string()),
				("old-pc".to_string(), "old-pc".to_string()),
			],
			"the asker's own, by name then id"
		);
		assert!(out.machines[0].seen > 0, "the keyed machine was heard from");
		assert!(
			out.machines.iter().all(|m| m.id != eve.id()),
			"eve's machine is not alice's business"
		);

		let Json(eve_out) = machines(State(db.clone()), Extension(user("eve")))
			.await
			.unwrap();
		assert_eq!(eve_out.machines.len(), 1, "eve's list is hers alone");
		assert_eq!(eve_out.machines[0].id, eve.id());
		assert_eq!(eve_out.machines[0].name, "eve-pc");
	}

	/// Rule 2/9: a rename is a relabel — the machine's id, its slot and
	/// every entry below keep their ids, and the old label is never a slot.
	#[tokio::test]
	async fn renaming_relabels_without_moving_anything() {
		let db = new_db();
		let key = device_key();
		post_machine(
			&db,
			"alice",
			&key,
			"laptop",
			None,
			json!([
				{"path": "docs/todo.md", "kind": "file", "size": 4, "mtime": 4},
				{"path": "pics", "kind": "dir"},
			]),
		)
		.await
		.unwrap();
		let root = machine_root(&db, &key.id()).expect("the machine root");
		let (docs, todo, slots) = {
			let db = db.rlock();
			let tree = db.tree();
			let hosts = tree.hosts().unwrap();
			let docs = tree.lookup(machine_home(tree, root), "docs").unwrap();
			let slots: Vec<(String, EntryId)> = tree
				.readdir(hosts)
				.map(|(slot, entry)| (slot.to_string(), entry.id))
				.collect();
			(docs, tree.lookup(docs, "todo.md").unwrap(), slots)
		};

		let Json(out) = machine_rename(
			State(db.clone()),
			Extension(user("alice")),
			test_ip(),
			Json(RenameIn {
				name: "laptop".into(),
				to: "laptop-2".into(),
			}),
		)
		.await
		.expect("the relabel");
		assert_eq!(
			(out.id.as_str(), out.name.as_str()),
			(key.id().as_str(), "laptop-2")
		);

		{
			let db = db.rlock();
			let tree = db.tree();
			assert_eq!(
				tree.machine_of(&key.id()),
				Some(root),
				"the slot didn't move"
			);
			assert_eq!(tree.machine_label(root).as_deref(), Some("laptop-2"));
			assert_eq!(
				tree.lookup(machine_home(tree, root), "docs"),
				Some(docs),
				"no entry was rewritten"
			);
			assert_eq!(tree.lookup(docs, "todo.md"), Some(todo));
			assert!(
				tree.machine_of("laptop").is_none(),
				"a label is never a slot"
			);
			assert!(tree.machine_of("laptop-2").is_none());
			let after: Vec<(String, EntryId)> = tree
				.readdir(tree.hosts().unwrap())
				.map(|(slot, entry)| (slot.to_string(), entry.id))
				.collect();
			assert_eq!(after, slots, "hosts/ didn't grow or move");
		}

		// Another account's machine is invisible: 404, never a 403.
		let err = machine_rename(
			State(db.clone()),
			Extension(user("bob")),
			test_ip(),
			Json(RenameIn {
				name: "laptop-2".into(),
				to: "mine".into(),
			}),
		)
		.await
		.unwrap_err();
		assert_eq!(err.0, StatusCode::NOT_FOUND);

		// A name another machine wears: 409, nothing moves.
		let second = device_key();
		post_machine(&db, "alice", &second, "desk", None, json!([]))
			.await
			.unwrap();
		let err = machine_rename(
			State(db.clone()),
			Extension(user("alice")),
			test_ip(),
			Json(RenameIn {
				name: "laptop-2".into(),
				to: "desk".into(),
			}),
		)
		.await
		.unwrap_err();
		assert_eq!(err.0, StatusCode::CONFLICT);
		assert_eq!(
			machine_root(&db, &key.id()).map(|id| db.rlock().tree().machine_label(id)),
			Some(Some("laptop-2".into())),
			"the refused rename changed nothing"
		);
	}
}
