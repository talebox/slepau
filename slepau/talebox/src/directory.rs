//! **The directory** — `/f/<key>`, a phone book for the family record.
//!
//! `docs/family.md` ("Finding a family") is the design of record and
//! `docs/family_directory.md` W1 is the build order. Two routes, one store,
//! and one rule borrowed from [`common::federation`]:
//!
//! ```text
//! GET /f/{key}   the newest SignedDoc this box holds for the 64-hex root
//! PUT /f/{key}   a record, accepted only if it verifies under {key} and
//!                succeeds what is held
//! ```
//!
//! ## Public because the record is public and self-verifying
//!
//! The caller already has the root key or it would not know the path, and
//! the record carries the very key that signed it — whatever served it is a
//! phone book, not an authority ([`SignedDoc::verify`]). The directory holds
//! no signing key, so its worst lie is an old record or none, and
//! first contact with any real box repairs both.
//!
//! `{key}` is the full root public key, 64 lowercase hex — the spelling the
//! invite and the client's `Directory` source use. The spoken name
//! (`losab_badub`) is display-only and never a lookup key: two quints
//! cannot verify a signature, so a directory keyed by one could lie
//! (`docs/family_directory.md`, "Contradictions found").
//!
//! ## The fence is [`Succession`], the same one the wire speaks
//!
//! A PUT verifies the body against the key in the path, never against
//! anything the sender says, then decides with [`SignedDoc::succession`] —
//! the very rule [`Fed::accept_held`] enforces for the wire and the CLI: a
//! strictly higher epoch replaces, byte-identical is a free `200`, the
//! lower digest wins a same-epoch fork, and anything else is `409` whose
//! body is the held record, so a stale publisher takes home what it missed
//! (the one place a refusal is bytes and not a sentence, said out loud in
//! the plan). `Fed::accept_held` and this file are two shapes over one
//! answer.
//!
//! ## Every box answers for its own root
//!
//! When the asked key is the root of the record in force on this box,
//! [`Fed::signed`] answers even if the store has never seen it. That is the
//! answer the client's first-contact repair needs: a box that never
//! published anywhere can still hand a phone its own record, and the
//! record in force is also what a stale PUT is fenced against — a box can
//! never be rolled back through its own directory.
//!
//! ## The store, and its switches
//!
//! `<data_dir>/directory/<hex>.json`, `.part`-then-rename so a torn file is
//! never a record. `TALEBOX_DIRECTORY_FOLDER` moves the folder,
//! `TALEBOX_DIRECTORY=0` turns the routes off (`TALEBOX_WEB=0`'s
//! convention), and `TALEBOX_DIRECTORY_MAX` caps the families held
//! (default [`MAX_FAMILIES`]) — a public write endpoint is a disk-fill
//! surface, and the cap answers `507` rather than silently evicting a
//! listed family.
//!
//! ## What W1 leaves
//!
//! Listing (`GET /f/`, the `listing` field and the publisher task), the
//! reach-card siblings (`/f/{key}/at`), and the per-IP governor the plan
//! asks for: the last one needs `tower-governor` in this crate's
//! dependencies, which W1's write set does not touch and this module
//! deliberately does not hand-roll a second limiter to fake. W2 and W4 own
//! the first two, on this file.
//!
//! ## How the tests drive it
//!
//! [`routes`] is a plain [`Router`], so a unit test asks it with
//! `tower::ServiceExt::oneshot` — no listener, no nginx, no box. The
//! federation half is a real [`Fed`] over a scratch folder, so
//! "answers its own record" is proved against the same object the wire
//! reads, not a stand-in.

use std::{
	fs, io,
	path::PathBuf,
	sync::{Arc, Mutex},
};

use axum::{
	Router,
	body::Bytes,
	extract::{DefaultBodyLimit, Path as UrlPath},
	http::{StatusCode, header},
	response::{IntoResponse, Response},
	routing::get,
};
use common::{
	error::Error,
	federation::{Fed, SignedDoc, Succession},
	utils::MutexRecover,
	wire::WIRE_MAX_BYTES,
};
use log::{info, warn};
use pool::store::part_of;

/// The default cap on families held, unless `TALEBOX_DIRECTORY_MAX` says
/// otherwise. ~64 MiB of worst-case records, and a number a deployment can
/// raise without a rebuild.
pub const MAX_FAMILIES: usize = 10_000;

/// A family's root key, as the 64 lowercase hex the store is named by.
fn hex_of(key: &[u8; 32]) -> String { hex::encode(key) }

/// The record a PUT or GET left with — [`Put::Kept`] is the `409` body, and
/// the only refusal here that is bytes rather than a sentence.
pub enum Put {
	/// Stored: newer than what was held, or the lower-digest fork winner.
	Accepted,
	/// Byte-identical to what was held: a redelivery, nothing written.
	Same,
	/// Refused. The box kept the record in here, for the caller to adopt.
	Kept(Box<SignedDoc>),
}

/// Why a PUT did nothing. [`Error`] is the boundary vocabulary and renders
/// by kind; [`Denied::Full`] is the one `507` in the tree — the plan's
/// deliberate answer to a public write endpoint's disk-fill surface.
pub enum Denied {
	Bad(Error),
	Full { max: usize },
}

impl From<Error> for Denied {
	fn from(err: Error) -> Self { Self::Bad(err) }
}

impl IntoResponse for Denied {
	fn into_response(self) -> Response {
		match self {
			Self::Bad(err) => err.into_response(),
			Self::Full { max } => (
				StatusCode::INSUFFICIENT_STORAGE,
				format!(
					"This directory already holds {max} families, its cap — raise \
					 TALEBOX_DIRECTORY_MAX to take more.\n"
				),
			)
				.into_response(),
		}
	}
}

/// The store: one folder of public records, one fence, one cap.
pub struct Directory {
	/// Where `<hex>.json` and its `.part` twin rest.
	folder: PathBuf,
	/// `TALEBOX_DIRECTORY_MAX` families, always at least one.
	max: usize,
	/// The fence's critical section. A PUT is read-held → decide → write,
	/// and two publications at one epoch racing across that seam would let
	/// the tiebreak's loser land last; [`Fed::accept`] takes a lock for the
	/// same reason.
	write: Mutex<()>,
}

impl Directory {
	/// Reads the environment. `None` when `TALEBOX_DIRECTORY` says off — the
	/// routes mount nothing, and the rest of the box is untouched.
	///
	/// Deliberately does no I/O: the folder is created by the first accepted
	/// PUT. A box that only ever answers its own root needs no directory
	/// state at all, which is the plan's own sentence.
	pub fn open() -> Option<Arc<Self>> {
		if matches!(
			std::env::var("TALEBOX_DIRECTORY").as_deref(),
			Ok("0" | "off" | "false" | "no")
		) {
			info!("[directory] TALEBOX_DIRECTORY is off; /f/ answers nothing.");
			return None;
		}
		let folder = std::env::var_os("TALEBOX_DIRECTORY_FOLDER")
			.map(PathBuf::from)
			.unwrap_or_else(|| crate::first_boot::data_dir().join("directory"));
		let max = std::env::var("TALEBOX_DIRECTORY_MAX")
			.ok()
			.and_then(|v| v.parse().ok())
			.filter(|v| *v > 0)
			.unwrap_or(MAX_FAMILIES);
		Some(Self::at(folder, max))
	}

	/// The store, given rather than read from the environment — what the
	/// tests build, and what [`Directory::open`] delegates to.
	pub fn at(folder: impl Into<PathBuf>, max: usize) -> Arc<Self> {
		Arc::new(Self {
			folder: folder.into(),
			max,
			write: Mutex::new(()),
		})
	}

	/// The newest record this box holds for `key`: the store's, or — when
	/// the key is this box's own root — the record in force.
	///
	/// One read for both callers: a GET hands it back, and a PUT fences
	/// against it ([`Directory::put`]), so what the directory answers and
	/// what it defends are never two values.
	pub fn get(
		&self,
		key: &[u8; 32],
		fed: Option<&Fed>,
	) -> Result<Option<SignedDoc>, Error> {
		if let Some(signed) = self.stored(key)? {
			return Ok(Some(signed));
		}
		// Every box is a directory for its own family. A fenced box
		// (`Fed::closed`) has no root key in force, so this answers nothing
		// there — which is the honest answer, not a stale one.
		let Some(fed) = fed else {
			return Ok(None);
		};
		if fed.root() != key {
			return Ok(None);
		}
		fed.signed().map_err(|err| Error::internal(err.to_string()))
	}

	/// The fence and the write: verify under the path key, decide with
	/// [`Succession`], store the winner. The caller gets the held record
	/// back when it lost, so the door can answer `409` with it.
	pub fn put(
		&self,
		key: &[u8; 32],
		signed: &SignedDoc,
		fed: Option<&Fed>,
	) -> Result<Put, Denied> {
		// First, and outside the lock: a body that doesn't verify is not a
		// record at all, and no store state may depend on it.
		signed
			.verify(key)
			.map_err(|err| Denied::Bad(Error::invalid(err.to_string())))?;
		let _hold = self.write.mlock();
		let held = self.get(key, fed).map_err(Denied::Bad)?;
		let step = signed
			.succession(held.as_ref())
			.map_err(|err| Denied::Bad(Error::invalid(err.to_string())))?;
		match step {
			Succession::Same => Ok(Put::Same),
			Succession::Stale | Succession::Loses => {
				let held = held.ok_or_else(|| {
					Denied::Bad(Error::internal(
						"the directory refused without holding anything",
					))
				})?;
				Ok(Put::Kept(Box::new(held)))
			},
			Succession::Fork | Succession::Newer => {
				self.admit(key, fed)?;
				if step == Succession::Fork {
					warn!(
						"[directory] Two records at one epoch for {} — a fork. \
						 Taking the lower digest.",
						hex_of(key)
					);
				}
				self.write(key, signed).map_err(Denied::Bad)?;
				Ok(Put::Accepted)
			},
		}
	}

	/// May a new family be taken? The box's own root is never a stranger,
	/// however full the shelf is; a family already in the store is a
	/// rewrite, not a new name.
	fn admit(&self, key: &[u8; 32], fed: Option<&Fed>) -> Result<(), Denied> {
		if self.path_of(key).is_file() || fed.is_some_and(|fed| fed.root() == key) {
			return Ok(());
		}
		let held = self.families().map_err(Denied::Bad)?;
		if held >= self.max {
			return Err(Denied::Full { max: self.max });
		}
		Ok(())
	}

	/// The records on the shelf, by name. `.part` files and anything else
	/// this box didn't write are not families.
	fn families(&self) -> Result<usize, Error> {
		let entries = match fs::read_dir(&self.folder) {
			Ok(entries) => entries,
			Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(0),
			Err(err) => {
				return Err(Error::internal(format!("{:?}: {err}", self.folder)));
			},
		};
		Ok(
			entries
				.filter_map(Result::ok)
				.filter(|entry| entry.file_name().to_str().is_some_and(is_record_name))
				.count(),
		)
	}

	/// What the store holds for `key`, parsed so a corrupt file is a loud
	/// warning rather than a body served to a phone. Absent stays absent:
	/// whether a public record exists is not a secret.
	fn stored(&self, key: &[u8; 32]) -> Result<Option<SignedDoc>, Error> {
		let path = self.path_of(key);
		let text = match fs::read_to_string(&path) {
			Ok(text) => text,
			Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
			Err(err) => return Err(Error::internal(format!("{path:?}: {err}"))),
		};
		match serde_json::from_str::<SignedDoc>(&text) {
			Ok(signed) => Ok(Some(signed)),
			Err(err) => {
				warn!(
					"[directory] {} doesn't parse as a record ({err}); \
					 treating it as absent",
					path.display()
				);
				Ok(None)
			},
		}
	}

	/// `.part`-then-rename, [`common::federation`]'s and the pool's pattern:
	/// a torn record is the difference between a phone book and a confused
	/// one, and this write is one small file.
	fn write(&self, key: &[u8; 32], signed: &SignedDoc) -> Result<(), Error> {
		let path = self.path_of(key);
		// Pretty, exactly as `Fed` writes `fed/doc.json`: the bytes a caller
		// caches and compares have one spelling per envelope.
		let text = serde_json::to_string_pretty(signed)
			.map_err(|err| Error::internal(format!("a record didn't serialize: {err}")))?;
		fs::create_dir_all(&self.folder)
			.map_err(|err| Error::internal(format!("{:?}: {err}", self.folder)))?;
		let part = part_of(&path);
		if let Err(err) = fs::write(&part, text) {
			let _ = fs::remove_file(&part);
			return Err(Error::internal(format!("{part:?}: {err}")));
		}
		fs::rename(&part, &path).map_err(|err| {
			let _ = fs::remove_file(&part);
			Error::internal(format!("{path:?}: {err}"))
		})
	}

	fn path_of(&self, key: &[u8; 32]) -> PathBuf {
		self.folder.join(format!("{}.json", hex_of(key)))
	}
}

/// `<hex>.json` and nothing else — what [`Directory::families`] counts so
/// the cap can't be walked past with junk filenames.
fn is_record_name(name: &str) -> bool {
	name.len() == 64 + 5
		&& name.ends_with(".json")
		&& name[..64]
			.bytes()
			.all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The path key, or the sentence saying why a spoken name is not one.
///
/// 64 lowercase hex and nothing else, because that is the spelling
/// [`SignedDoc::verify`] verifies under and the client's `Directory` source
/// sends. Case is not folded: the store is named by the path's own bytes,
/// and two spellings of one family would be two files.
fn path_key(text: &str) -> Result<[u8; 32], Error> {
	let hex_ok = text.len() == 64
		&& text
			.bytes()
			.all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
	if !hex_ok {
		return Err(Error::invalid(
			"A family is looked up by its full root public key — 64 lowercase \
			 hex digits. The spoken name is display-only: two quints cannot \
			 verify a signature, so a directory keyed by one could lie.",
		));
	}
	let mut key = [0u8; 32];
	hex::decode_to_slice(text, &mut key)
		.map_err(|_| Error::invalid("That root key isn't hex"))?;
	Ok(key)
}

/// The directory's routes, or nothing at all when it is switched off.
///
/// `fed` is the record in force, for the own-root answer — an `Option`
/// because a box can have a directory with no federation (a
/// directory-only deployment is `TALEBOX_FIRST_BOOT=0` plus a folder).
/// Mounted by [`crate::web::routes`] above the dist fallback.
pub fn routes(dir: Option<Arc<Directory>>, fed: Option<Arc<Fed>>) -> Router {
	let Some(dir) = dir else {
		return Router::new();
	};
	let put_dir = dir.clone();
	let put_fed = fed.clone();
	Router::new()
		.route(
			&format!("{}{{key}}", crate::web::routing::DIRECTORY),
			get(move |UrlPath(key): UrlPath<String>| {
				let dir = dir.clone();
				let fed = fed.clone();
				async move { get_endpoint(&dir, fed.as_deref(), &key).await }
			})
			.put(move |UrlPath(key): UrlPath<String>, body: Bytes| {
				let dir = put_dir.clone();
				let fed = put_fed.clone();
				async move { put_endpoint(&dir, fed.as_deref(), &key, &body).await }
			}),
		)
		// Refused before the handler ever sees a byte: a stranger must not
		// stream, and a record never approaches 4 KiB.
		.layer(DefaultBodyLimit::max(WIRE_MAX_BYTES))
}

/// `GET /f/{key}` — the newest record, or a literal `404` (whether a public
/// record exists is not a secret, so a miss is not an [`Error`]).
async fn get_endpoint(dir: &Directory, fed: Option<&Fed>, key: &str) -> Response {
	let key = match path_key(key) {
		Ok(key) => key,
		Err(err) => return err.into_response(),
	};
	match dir.get(&key, fed) {
		Ok(Some(signed)) => record(StatusCode::OK, &signed),
		Ok(None) => StatusCode::NOT_FOUND.into_response(),
		Err(err) => {
			warn!("[directory] GET /f/{}: {err}", hex_of(&key));
			err.into_response()
		},
	}
}

/// `PUT /f/{key}` — verify under the path key, fence with [`Succession`],
/// store. A losing publisher gets the held record as the `409` body.
async fn put_endpoint(
	dir: &Directory,
	fed: Option<&Fed>,
	key: &str,
	body: &[u8],
) -> Response {
	let key = match path_key(key) {
		Ok(key) => key,
		Err(err) => return err.into_response(),
	};
	let signed = match serde_json::from_slice::<SignedDoc>(body) {
		Ok(signed) => signed,
		Err(err) => {
			return Error::invalid(format!("That body isn't a signed record: {err}"))
				.into_response();
		},
	};
	match dir.put(&key, &signed, fed) {
		Ok(Put::Accepted | Put::Same) => StatusCode::OK.into_response(),
		Ok(Put::Kept(held)) => record(StatusCode::CONFLICT, &held),
		Err(denied) => denied.into_response(),
	}
}

/// The record as JSON, pretty exactly as `Fed` writes `fed/doc.json` — GET's
/// `200` and a losing PUT's `409` are one spelling, so a publisher can
/// compare what it has with what the directory kept.
fn record(status: StatusCode, signed: &SignedDoc) -> Response {
	match serde_json::to_string_pretty(signed) {
		Ok(body) => {
			(status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
		},
		Err(err) => {
			Error::internal(format!("a record didn't serialize: {err}")).into_response()
		},
	}
}

#[cfg(test)]
mod tests {
	use axum::{
		body::Body,
		http::{Method, Request},
	};
	use common::{federation::Doc, test_env::TmpDir};
	use pool::release::RootKey;
	use tower::ServiceExt;

	use super::*;

	fn root() -> RootKey { RootKey::from_bytes([7u8; 32]) }

	/// A box's own record, before it is signed — what `Fed::sign` stamps
	/// and bumps.
	fn bootstrap(household: &str) -> Doc {
		Doc::bootstrap_at(&Doc::node_name(&[1u8; 32]), [1u8; 32], household, vec![
			"http://north.example:4000".into(),
		])
	}

	/// A record at `epoch`, signed by the root. `household` varies the body
	/// so two records at one epoch are a fork; the address keeps
	/// `Doc::check`'s "someone must be dialable" satisfied.
	fn record(epoch: u64, household: &str) -> SignedDoc {
		let mut doc = bootstrap(household);
		doc.epoch = epoch;
		SignedDoc::sign(&root(), &doc).unwrap()
	}

	fn scratch(what: &str) -> (TmpDir, Arc<Directory>) {
		let tmp = TmpDir::new("test_talebox_directory", what);
		let dir = Directory::at(tmp.join("directory"), MAX_FAMILIES);
		(tmp, dir)
	}

	/// The path a caller uses: the route prefix from the generated table
	/// plus the root key, so the test and the router never spell it twice.
	fn at_key(path: &str) -> String { format!("{}{path}", crate::web::routing::DIRECTORY) }

	fn root_path() -> String { at_key(&hex_of(&root().public())) }

	async fn answer(res: Response) -> (StatusCode, String) {
		let status = res.status();
		let bytes = axum::body::to_bytes(res.into_body(), 1 << 20)
			.await
			.unwrap();
		(status, String::from_utf8_lossy(&bytes).into_owned())
	}

	async fn get(router: &Router, path: &str) -> (StatusCode, String) {
		let res = router
			.clone()
			.oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
			.await
			.unwrap();
		answer(res).await
	}

	async fn put(router: &Router, path: &str, body: &str) -> (StatusCode, String) {
		let res = router
			.clone()
			.oneshot(
				Request::builder()
					.method(Method::PUT)
					.uri(path)
					.header(header::CONTENT_TYPE, "application/json")
					.body(Body::from(body.to_owned()))
					.unwrap(),
			)
			.await
			.unwrap();
		answer(res).await
	}

	fn body_of(signed: &SignedDoc) -> String { serde_json::to_string(signed).unwrap() }

	/// **Every box answers its own root, with no directory state at all.**
	/// The record in force is handed back byte-for-byte, no cookie and no
	/// store file behind it — the client plan's first-contact repair answer,
	/// and what makes `TALEBOX_FIRST_BOOT=0` plus a folder a directory.
	#[tokio::test]
	async fn a_box_answers_its_own_record_with_no_directory_state() {
		let (_tmp, dir) = scratch("own");
		let fed_dir = TmpDir::new("test_talebox_directory", "own_fed");
		let fed = Arc::new(Fed::open(fed_dir.path(), root().public()).unwrap());
		fed.sign(&root(), &bootstrap("north")).unwrap();
		let signed = fed.signed().unwrap().unwrap();
		let router = routes(Some(dir.clone()), Some(fed));

		let (status, body) = get(&router, &root_path()).await;
		assert_eq!(status, StatusCode::OK);
		let answered: SignedDoc =
			serde_json::from_str(&body).expect("the answer is a record");
		assert_eq!(answered, signed, "the record in force, byte for byte");
		assert_eq!(answered.verify(&root().public()).unwrap().epoch, 1);
		assert!(
			!dir.folder.exists(),
			"the answer must come from the record in force, not from a store"
		);
	}

	/// **A higher epoch replaces; a lower one is stale.** The fence
	/// `docs/family.md` promises: the directory never serves yesterday's
	/// record over today's.
	#[tokio::test]
	async fn a_record_one_epoch_ahead_succeeds_and_one_behind_is_stale() {
		let (_tmp, dir) = scratch("epochs");
		let router = routes(Some(dir), None);
		let one = record(1, "north");
		let two = record(2, "north");

		assert_eq!(
			put(&router, &root_path(), &body_of(&one)).await.0,
			StatusCode::OK
		);
		assert_eq!(
			put(&router, &root_path(), &body_of(&two)).await.0,
			StatusCode::OK
		);

		let (status, body) = put(&router, &root_path(), &body_of(&one)).await;
		assert_eq!(status, StatusCode::CONFLICT);
		let held: SignedDoc = serde_json::from_str(&body).expect("409 carries the record");
		assert_eq!(
			held, two,
			"the refusal hands back what the publisher missed"
		);
		let (status, got) = get(&router, &root_path()).await;
		assert_eq!(status, StatusCode::OK);
		assert_eq!(serde_json::from_str::<SignedDoc>(&got).unwrap(), two);
	}

	/// **At one epoch the lower digest wins, and an identical body is
	/// free** — the tiebreak every box picks, spoken by the directory.
	#[tokio::test]
	async fn at_one_epoch_the_lower_digest_wins_and_an_identical_body_is_free() {
		let (_tmp, dir) = scratch("fork");
		let router = routes(Some(dir), None);
		let a = record(1, "north");
		let b = record(1, "elsewhere");
		let (winner, loser) = if a.digest() < b.digest() {
			(a, b)
		} else {
			(b, a)
		};

		assert_eq!(
			put(&router, &root_path(), &body_of(&winner)).await.0,
			StatusCode::OK
		);
		// Redelivery of the very bytes in force is free.
		assert_eq!(
			put(&router, &root_path(), &body_of(&winner)).await.0,
			StatusCode::OK
		);
		// The loser changes nothing, and gets the winner back.
		let (status, body) = put(&router, &root_path(), &body_of(&loser)).await;
		assert_eq!(status, StatusCode::CONFLICT);
		assert_eq!(serde_json::from_str::<SignedDoc>(&body).unwrap(), winner);
		let (status, got) = get(&router, &root_path()).await;
		assert_eq!(status, StatusCode::OK);
		assert_eq!(serde_json::from_str::<SignedDoc>(&got).unwrap(), winner);
	}

	/// **A record is accepted only under the key in the path.** The same
	/// bytes that verify under a stranger's root are a `400` here, and a
	/// forged body that names another root is too.
	#[tokio::test]
	async fn a_record_is_accepted_only_under_the_key_in_the_path() {
		let (_tmp, dir) = scratch("wrong_key");
		let router = routes(Some(dir), None);

		// Signed by a different root entirely: verifies somewhere, not here.
		let stranger = RootKey::from_bytes([9u8; 32]);
		let mut doc = bootstrap("north");
		doc.epoch = 1;
		let foreign = SignedDoc::sign(&stranger, &doc).unwrap();
		let (status, _) = put(&router, &root_path(), &body_of(&foreign)).await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
		assert_eq!(get(&router, &root_path()).await.0, StatusCode::NOT_FOUND);

		// A tampered body: the bytes moved, the signature did not.
		let mut tampered = record(1, "north");
		tampered.doc = tampered.doc.replace("north.example", "evil.example");
		let (status, _) = put(&router, &root_path(), &body_of(&tampered)).await;
		assert_eq!(status, StatusCode::BAD_REQUEST);

		// Signed by the right root, but the body names another one.
		let mut forged = record(1, "north");
		forged.doc = forged.doc.replace(
			&format!("ed25519:{}", hex::encode(root().public())),
			&format!("ed25519:{}", hex::encode(stranger.public())),
		);
		forged.sig = root().sign_bytes(&SignedDoc::signing_payload(&forged.doc));
		let (status, _) = put(&router, &root_path(), &body_of(&forged)).await;
		assert_eq!(status, StatusCode::BAD_REQUEST);
	}

	/// **A refusal hands the stale publisher the record it missed.** The
	/// `409` body is not a sentence; it is the held record, JSON, exactly as
	/// a `GET` would answer it.
	#[tokio::test]
	async fn a_refusal_hands_the_stale_publisher_the_record_it_missed() {
		let (_tmp, dir) = scratch("missed");
		let router = routes(Some(dir), None);
		let two = record(2, "north");
		assert_eq!(
			put(&router, &root_path(), &body_of(&two)).await.0,
			StatusCode::OK
		);

		// A fresh signature at epoch 1 — a week-old record, not a replay.
		let (status, body) = put(&router, &root_path(), &body_of(&record(1, "south"))).await;
		assert_eq!(status, StatusCode::CONFLICT);
		assert_eq!(body, get(&router, &root_path()).await.1);
		let missed: SignedDoc = serde_json::from_str(&body).unwrap();
		assert_eq!(missed, two);
	}

	/// **A body over the wire ceiling is refused before it is read.** The
	/// body below is not even JSON; if the handler had read it the answer
	/// would be `400`, so the `413` is the cap firing first.
	#[tokio::test]
	async fn a_body_over_the_wire_ceiling_is_refused_before_it_is_read() {
		let (_tmp, dir) = scratch("oversize");
		let router = routes(Some(dir), None);
		let (status, _) = put(&router, &root_path(), &"x".repeat(WIRE_MAX_BYTES * 2)).await;
		assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
	}

	/// **A short spoken name is not a lookup key.** Two quints cannot verify
	/// a signature, so a directory keyed by one could lie; the refusal says
	/// which spelling does work.
	#[tokio::test]
	async fn a_short_spoken_name_is_not_a_lookup_key() {
		let (_tmp, dir) = scratch("spoken");
		let router = routes(Some(dir), None);
		for path in [at_key("losab_badub"), at_key("9f2c")] {
			let (status, body) = get(&router, &path).await;
			assert_eq!(status, StatusCode::BAD_REQUEST, "{path}");
			assert!(
				body.contains("64 lowercase hex"),
				"the refusal must say the spelling that works: {body:?}"
			);
		}
	}
}
