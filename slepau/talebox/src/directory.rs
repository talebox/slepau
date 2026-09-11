//! **The directory** — `/f/<key>`, a phone book for the family record.
//!
//! `docs/family.md` ("Finding a family") is the design of record and
//! `docs/family_directory.md` W1/W4 is the build order. Four routes, one
//! store, and one rule borrowed from [`common::federation`]:
//!
//! ```text
//! GET /f/{key}      the newest SignedDoc this box holds for the 64-hex root
//! PUT /f/{key}      a record, accepted only if it verifies under {key} and
//!                   succeeds what is held
//! GET /f/{key}/at   the reach cards held for that family, newest first
//! PUT /f/{key}/at   a box's signed card, taken only for a box the held
//!                   record names
//! ```
//!
//! The record routes are W1's; the `/at` siblings are W4's — the directory
//! half of the reach-card carrier, for a box whose beacons were never heard
//! by the peer that needs its address (`docs/family_directory.md`,
//! "Reach cards"). A card is nothing here: it is stored as bytes the
//! submitter signed, verified against the record the directory holds, and
//! handed back. The directory never dials it and never acts on it.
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
//! never a record, and the reach cards under `<hex>.at/<box>.json`, the same
//! write for the same reason. A card is filed by the box key the record
//! names; accepting a newer record drops the cards of boxes it dropped, so
//! the store tracks membership and nothing else.
//! `TALEBOX_DIRECTORY_FOLDER` moves the folder, `TALEBOX_DIRECTORY=0` turns
//! the routes off (`TALEBOX_WEB=0`'s convention), and `TALEBOX_DIRECTORY_MAX`
//! caps the families held (default [`MAX_FAMILIES`]) — a public write
//! endpoint is a disk-fill surface, and the cap answers `507` rather than
//! silently evicting a listed family.
//!
//! ## What W1 leaves
//!
//! Listing (`GET /f/`, the `listing` field and the publisher task), and the
//! per-IP governor the plan asks for: the last one needs `tower-governor` in
//! this crate's dependencies, which W1's write set does not touch and this
//! module deliberately does not hand-roll a second limiter to fake. W2 owns
//! the listing, on this file.
//!
//! ## How the tests drive it
//!
//! [`routes`] is a plain [`Router`], so a unit test asks it with
//! `tower::ServiceExt::oneshot` — no listener, no nginx, no box. The
//! federation half is a real [`Fed`] over a scratch folder, so
//! "answers its own record" is proved against the same object the wire
//! reads, not a stand-in.

use std::{
	collections::BTreeSet,
	fs, io,
	path::{Path, PathBuf},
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
	reach::SignedReach,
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

/// What a card PUT did. The refusals that are *not* [`Error`]s are the one
/// place a losing writer gets bytes back, mirroring [`Put::Kept`]: a card
/// with an older `secs` is answered with the one the directory holds, so a
/// box that moved on a bad clock takes home what it should have sent.
pub enum CardPut {
	/// Stored: strictly newer than what the directory held for that box.
	Accepted,
	/// Byte-identical to what it held: a redelivery, nothing written.
	Same,
	/// Refused, and here is the held card.
	Kept(Box<SignedReach>),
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
				// The new record is the family's membership: cards of boxes it
				// dropped are no longer carried here.
				self.prune_cards(key, signed);
				Ok(Put::Accepted)
			},
		}
	}

	/// **The cards this directory holds for the family, newest first** — or
	/// `None` when it holds no record for that key at all. A family whose
	/// record is held with no cards is an empty list, not a miss: the record
	/// is what makes the family known, and an unknown key is the `404`.
	pub fn cards(
		&self,
		key: &[u8; 32],
		fed: Option<&Fed>,
	) -> Result<Option<Vec<SignedReach>>, Error> {
		if self.get(key, fed)?.is_none() {
			return Ok(None);
		}
		let mut cards = vec![];
		let dir = self.card_dir(key);
		match fs::read_dir(&dir) {
			Ok(entries) => {
				for entry in entries.flatten() {
					let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
						continue;
					};
					if !is_hex_json(&name) {
						continue;
					}
					let path = entry.path();
					match fs::read_to_string(&path)
						.ok()
						.and_then(|text| serde_json::from_str::<SignedReach>(&text).ok())
					{
						Some(card) => cards.push(card),
						None => warn!(
							"[directory] {} isn't a reach card; ignoring it",
							path.display()
						),
					}
				}
			},
			Err(err) if err.kind() == io::ErrorKind::NotFound => {},
			Err(err) => return Err(Error::internal(format!("{dir:?}: {err}"))),
		}
		cards.sort_by_key(|card| std::cmp::Reverse(card.card.secs));
		Ok(Some(cards))
	}

	/// **Takes a box's own card.** The record held for the family is the
	/// whole authority: the card must verify under a key that record names —
	/// nothing the submitter says is consulted, and the path key is the
	/// family the card is filed under. A strictly newer `secs` replaces what
	/// is held for that box; an equal or older one is refused and the held
	/// card comes back for the `409`.
	pub fn put_card(
		&self,
		key: &[u8; 32],
		card: &SignedReach,
		fed: Option<&Fed>,
	) -> Result<CardPut, Error> {
		let _hold = self.write.mlock();
		let record = self.get(key, fed)?.ok_or_else(|| {
			Error::conflict(
				"Publish the record first \u{2014} a card says where a box is, and only \
				 the record says who is in the family.\n",
			)
		})?;
		let doc = record
			.parse()
			.map_err(|err| Error::invalid(format!("The held record didn't parse: {err}")))?;
		if !doc.boxes.values().any(|entry| entry.key == card.card.key) {
			return Err(Error::conflict(
				"That box isn't in the record this directory holds \u{2014} a card says \
				 where a box is; it never adds one to a family.\n",
			));
		}
		// Under its own key, which the record just vouched for: the check is
		// the bounds and the self-signature, exactly what a peer does.
		card
			.verify(&card.card.key)
			.map_err(|err| Error::invalid(err.to_string()))?;
		match self.stored_card(key, &card.card.key)? {
			Some(held) if held == *card => Ok(CardPut::Same),
			Some(held) if held.card.secs >= card.card.secs => Ok(CardPut::Kept(Box::new(held))),
			_ => {
				self.write_card(key, card)?;
				Ok(CardPut::Accepted)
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
				.filter(|entry| entry.file_name().to_str().is_some_and(is_hex_json))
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

	/// The card the store holds for one box, parsed the way [`Directory::stored`]
	/// parses a record.
	fn stored_card(
		&self,
		key: &[u8; 32],
		box_key: &[u8; 32],
	) -> Result<Option<SignedReach>, Error> {
		let path = self.card_path(key, box_key);
		let text = match fs::read_to_string(&path) {
			Ok(text) => text,
			Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
			Err(err) => return Err(Error::internal(format!("{path:?}: {err}"))),
		};
		match serde_json::from_str::<SignedReach>(&text) {
			Ok(card) => Ok(Some(card)),
			Err(err) => {
				warn!(
					"[directory] {} doesn't parse as a card ({err}); treating it \
					 as absent",
					path.display()
				);
				Ok(None)
			},
		}
	}

	/// Accepting a record drops the cards of boxes it dropped. The record is
	/// the membership, and a directory that kept a dead box's card would
	/// hand a client a road into a family that no longer contains it.
	fn prune_cards(&self, key: &[u8; 32], signed: &SignedDoc) {
		let Ok(doc) = signed.parse() else { return };
		let named: BTreeSet<[u8; 32]> = doc.boxes.values().map(|entry| entry.key).collect();
		let dir = self.card_dir(key);
		let Ok(entries) = fs::read_dir(&dir) else {
			return;
		};
		for entry in entries.flatten() {
			let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
				continue;
			};
			if !is_hex_json(&name) {
				continue;
			}
			let mut box_key = [0u8; 32];
			if hex::decode_to_slice(&name[..64], &mut box_key).is_err() {
				continue;
			}
			if !named.contains(&box_key) {
				let path = entry.path();
				if let Err(err) = fs::remove_file(&path) {
					warn!("[directory] Couldn't drop {}: {err}", path.display());
				}
			}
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
		self.write_json(&path, &text)
	}

	/// The same write for a card, under `<hex>.at/<box>.json`.
	fn write_card(&self, key: &[u8; 32], card: &SignedReach) -> Result<(), Error> {
		let path = self.card_path(key, &card.card.key);
		let text = serde_json::to_string_pretty(card)
			.map_err(|err| Error::internal(format!("a reach card didn't serialize: {err}")))?;
		self.write_json(&path, &text)
	}

	/// One spelling for both small files: create the folder, write `.part`,
	/// rename, clean up on any failure.
	fn write_json(&self, path: &Path, text: &str) -> Result<(), Error> {
		let folder = path.parent().unwrap_or(&self.folder);
		fs::create_dir_all(folder)
			.map_err(|err| Error::internal(format!("{folder:?}: {err}")))?;
		let part = part_of(path);
		if let Err(err) = fs::write(&part, text) {
			let _ = fs::remove_file(&part);
			return Err(Error::internal(format!("{part:?}: {err}")));
		}
		fs::rename(&part, path).map_err(|err| {
			let _ = fs::remove_file(&part);
			Error::internal(format!("{path:?}: {err}"))
		})
	}

	fn path_of(&self, key: &[u8; 32]) -> PathBuf {
		self.folder.join(format!("{}.json", hex_of(key)))
	}

	/// The card folder for one family: a sibling of its record, `<hex>.at/`.
	fn card_dir(&self, key: &[u8; 32]) -> PathBuf {
		self.folder.join(format!("{}.at", hex_of(key)))
	}

	fn card_path(&self, key: &[u8; 32], box_key: &[u8; 32]) -> PathBuf {
		self
			.card_dir(key)
			.join(format!("{}.json", hex::encode(box_key)))
	}
}

/// `<hex>.json` and nothing else — what [`Directory::families`] counts and
/// [`Directory::prune_cards`] walks, so neither the cap nor the membership
/// rule can be walked past with junk filenames.
fn is_hex_json(name: &str) -> bool {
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
	let at_dir = dir.clone();
	let at_fed = fed.clone();
	let at_put_dir = dir.clone();
	let at_put_fed = fed.clone();
	// Both under the one `/f/` prefix the routing table already fronts: a
	// card's path is a child of its family's, so nginx needs no new row.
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
		.route(
			&format!("{}{{key}}/at", crate::web::routing::DIRECTORY),
			get(move |UrlPath(key): UrlPath<String>| {
				let dir = at_dir.clone();
				let fed = at_fed.clone();
				async move { get_at_endpoint(&dir, fed.as_deref(), &key).await }
			})
			.put(move |UrlPath(key): UrlPath<String>, body: Bytes| {
				let dir = at_put_dir.clone();
				let fed = at_put_fed.clone();
				async move { put_at_endpoint(&dir, fed.as_deref(), &key, &body).await }
			}),
		)
		// Refused before the handler ever sees a byte: a stranger must not
		// stream, and neither a record nor a card approaches 4 KiB.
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

/// `GET /f/{key}/at` — every card the directory holds for the family,
/// newest first, or a literal `404` for a key it holds no record for. A
/// family known with no cards is an empty list, not a miss.
async fn get_at_endpoint(dir: &Directory, fed: Option<&Fed>, key: &str) -> Response {
	let key = match path_key(key) {
		Ok(key) => key,
		Err(err) => return err.into_response(),
	};
	match dir.cards(&key, fed) {
		Ok(Some(cards)) => json(StatusCode::OK, &cards, "reach cards"),
		Ok(None) => StatusCode::NOT_FOUND.into_response(),
		Err(err) => {
			warn!("[directory] GET /f/{}/at: {err}", hex_of(&key));
			err.into_response()
		},
	}
}

/// `PUT /f/{key}/at` — verify against the record held, keep the newest per
/// box. A loser gets the held card back, exactly as a stale publisher gets
/// the held record.
async fn put_at_endpoint(
	dir: &Directory,
	fed: Option<&Fed>,
	key: &str,
	body: &[u8],
) -> Response {
	let key = match path_key(key) {
		Ok(key) => key,
		Err(err) => return err.into_response(),
	};
	let submitted = match serde_json::from_slice::<SignedReach>(body) {
		Ok(card) => card,
		Err(err) => {
			return Error::invalid(format!("That body isn't a signed reach card: {err}"))
				.into_response();
		},
	};
	match dir.put_card(&key, &submitted, fed) {
		Ok(CardPut::Accepted | CardPut::Same) => StatusCode::OK.into_response(),
		Ok(CardPut::Kept(held)) => card_response(StatusCode::CONFLICT, &held),
		Err(err) => err.into_response(),
	}
}

/// The record as JSON, pretty exactly as `Fed` writes `fed/doc.json` — GET's
/// `200` and a losing PUT's `409` are one spelling, so a publisher can
/// compare what it has with what the directory kept.
fn record(status: StatusCode, signed: &SignedDoc) -> Response {
	json(status, signed, "a record")
}

/// A held card as JSON: the answer a losing card PUT's `409` carries.
fn card_response(status: StatusCode, card: &SignedReach) -> Response {
	json(status, card, "a reach card")
}

/// One JSON body for every answer here that is bytes rather than a
/// sentence — a record, a card, or a list of them.
fn json<T: serde::Serialize>(status: StatusCode, value: &T, what: &str) -> Response {
	match serde_json::to_string_pretty(value) {
		Ok(body) => {
			(status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
		},
		Err(err) => {
			Error::internal(format!("{what} didn't serialize: {err}")).into_response()
		},
	}
}

#[cfg(test)]
mod tests {
	use axum::{
		body::Body,
		http::{Method, Request},
	};
	use common::{
		federation::{BoxEntry, Doc},
		reach::{CardKey, ReachCard},
		test_env::TmpDir,
	};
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

	// ── the reach-card siblings (W4) ───────────────────────────────────

	/// A box's card pen — `K_NODE` in a real box; its public half is what a
	/// record names.
	fn pen(byte: u8) -> CardKey { CardKey::from_bytes([byte; 32]) }

	/// One enrolled box, dialable only when an address is given.
	fn box_entry(key: [u8; 32], at: &[&str], root: bool) -> BoxEntry {
		BoxEntry {
			key,
			household: "north".into(),
			share: 1,
			at: at.iter().map(|a| (*a).to_string()).collect(),
			root,
			blind: false,
			mobile: false,
			pin: vec![],
		}
	}

	/// A record at `epoch` naming the given boxes, signed by the root. The
	/// first box holds the root cap and an address, so the record can always
	/// be signed again and `Doc::check`'s one-dialable-box rule holds.
	fn record_naming(epoch: u64, keys: &[[u8; 32]]) -> SignedDoc {
		let first = keys[0];
		let mut doc = Doc {
			epoch,
			..Doc::bootstrap_at(&Doc::node_name(&first), first, "north", vec![
				"http://north.example:4000".into(),
			])
		};
		for (n, key) in keys.iter().enumerate() {
			let at = if n == 0 {
				vec!["http://north.example:4000"]
			} else {
				vec![]
			};
			doc
				.boxes
				.insert(Doc::node_name(key), box_entry(*key, &at, n == 0));
		}
		SignedDoc::sign(&root(), &doc).unwrap()
	}

	/// A card for `key` — signed, bounded, ready to PUT. The card's own key
	/// is stamped by the pen, exactly as `CardKey::sign` does.
	fn card_of(key: &CardKey, secs: u64, at: &str) -> SignedReach {
		key
			.sign(&ReachCard {
				key: [0u8; 32],
				at: vec![at.to_string()],
				relay: String::new(),
				secs,
			})
			.unwrap()
	}

	fn card_body(card: &SignedReach) -> String { serde_json::to_string(card).unwrap() }

	fn at_path() -> String { format!("{}/at", root_path()) }

	fn at_path_of(key: &[u8; 32]) -> String {
		format!("{}{}/at", crate::web::routing::DIRECTORY, hex_of(key))
	}

	/// **A card is held only for a box the held record names.** No record is
	/// a `409` that says to publish first; a stranger's card is a `409` too;
	/// the named box's own card lands and `GET` hands it back.
	#[tokio::test]
	async fn a_card_is_held_only_for_a_box_the_held_record_names() {
		let (_tmp, dir) = scratch("cards_named");
		let router = routes(Some(dir), None);
		let north = pen(1);
		let stranger = pen(2);

		// No record yet: there is nothing to check the card's box against.
		let (status, body) = put(
			&router,
			&at_path(),
			&card_body(&card_of(&north, 10, "http://n.example")),
		)
		.await;
		assert_eq!(status, StatusCode::CONFLICT);
		assert!(body.contains("Publish the record first"), "{body:?}");

		assert_eq!(
			put(
				&router,
				&root_path(),
				&body_of(&record_naming(1, &[north.public()]))
			)
			.await
			.0,
			StatusCode::OK
		);

		// A record is held, and it doesn't name this box.
		let (status, body) = put(
			&router,
			&at_path(),
			&card_body(&card_of(&stranger, 10, "http://evil.example")),
		)
		.await;
		assert_eq!(status, StatusCode::CONFLICT);
		assert!(body.contains("isn't in the record"), "{body:?}");

		// The named box's own card: taken, and answered.
		let card = card_of(&north, 10, "http://n.example");
		assert_eq!(
			put(&router, &at_path(), &card_body(&card)).await.0,
			StatusCode::OK
		);
		let (status, body) = get(&router, &at_path()).await;
		assert_eq!(status, StatusCode::OK);
		let cards: Vec<SignedReach> = serde_json::from_str(&body).unwrap();
		assert_eq!(cards, vec![card]);
	}

	/// **`/f/{key}/at` answers the stored cards newest first; an unknown key
	/// is a `404` and a known family with no cards is an empty list.**
	#[tokio::test]
	async fn cards_answer_newest_first_and_an_unknown_key_is_a_404() {
		let (_tmp, dir) = scratch("cards_order");
		let router = routes(Some(dir), None);
		let north = pen(1);
		let south = pen(2);
		assert_eq!(
			put(
				&router,
				&root_path(),
				&body_of(&record_naming(1, &[north.public(), south.public()])),
			)
			.await
			.0,
			StatusCode::OK
		);

		// Known, no cards: an empty list, not a miss.
		let (status, body) = get(&router, &at_path()).await;
		assert_eq!(status, StatusCode::OK);
		assert_eq!(body.trim(), "[]");

		assert_eq!(
			put(
				&router,
				&at_path(),
				&card_body(&card_of(&north, 100, "http://n.example"))
			)
			.await
			.0,
			StatusCode::OK
		);
		assert_eq!(
			put(
				&router,
				&at_path(),
				&card_body(&card_of(&south, 200, "http://s.example"))
			)
			.await
			.0,
			StatusCode::OK
		);
		let (_, body) = get(&router, &at_path()).await;
		let cards: Vec<SignedReach> = serde_json::from_str(&body).unwrap();
		assert_eq!(
			cards.iter().map(|c| c.card.secs).collect::<Vec<_>>(),
			vec![200, 100],
			"newest first"
		);
		assert_eq!(cards[0].card.key, south.public());

		// A key this directory has never heard of is a miss.
		assert_eq!(
			get(&router, &at_path_of(&[9u8; 32])).await.0,
			StatusCode::NOT_FOUND
		);
	}

	/// **A newer card replaces an older one, and an older one is refused
	/// with the held card in hand.** An identical redelivery is free; equal
	/// `secs` with different bytes is not newer, so it is refused too —
	/// strictly newer is the whole rule.
	#[tokio::test]
	async fn a_newer_card_replaces_an_older_one_and_an_older_one_is_refused() {
		let (_tmp, dir) = scratch("cards_newest");
		let router = routes(Some(dir), None);
		let north = pen(1);
		assert_eq!(
			put(
				&router,
				&root_path(),
				&body_of(&record_naming(1, &[north.public()]))
			)
			.await
			.0,
			StatusCode::OK
		);

		let older = card_of(&north, 100, "http://n.one.example");
		let newer = card_of(&north, 200, "http://n.two.example");
		assert_eq!(
			put(&router, &at_path(), &card_body(&older)).await.0,
			StatusCode::OK
		);
		assert_eq!(
			put(&router, &at_path(), &card_body(&newer)).await.0,
			StatusCode::OK
		);
		// The very bytes in force again are free.
		assert_eq!(
			put(&router, &at_path(), &card_body(&newer)).await.0,
			StatusCode::OK
		);

		let (status, body) = put(&router, &at_path(), &card_body(&older)).await;
		assert_eq!(status, StatusCode::CONFLICT);
		assert_eq!(
			serde_json::from_str::<SignedReach>(&body).unwrap(),
			newer,
			"the loser gets the held card"
		);

		let (_, body) = get(&router, &at_path()).await;
		let cards: Vec<SignedReach> = serde_json::from_str(&body).unwrap();
		assert_eq!(cards, vec![newer]);
	}

	/// **Accepting a newer record drops the cards of the boxes it dropped.**
	/// The record is the membership; a card for a box it no longer names is
	/// not carried by this directory.
	#[tokio::test]
	async fn a_newer_record_drops_the_cards_of_the_boxes_it_dropped() {
		let (_tmp, dir) = scratch("cards_prune");
		let router = routes(Some(dir.clone()), None);
		let north = pen(1);
		let south = pen(2);
		assert_eq!(
			put(
				&router,
				&root_path(),
				&body_of(&record_naming(1, &[north.public(), south.public()])),
			)
			.await
			.0,
			StatusCode::OK
		);
		for (key, at) in [(&north, "http://n.example"), (&south, "http://s.example")] {
			assert_eq!(
				put(&router, &at_path(), &card_body(&card_of(key, 10, at)))
					.await
					.0,
				StatusCode::OK
			);
		}

		// The next record drops south.
		assert_eq!(
			put(
				&router,
				&root_path(),
				&body_of(&record_naming(2, &[north.public()]))
			)
			.await
			.0,
			StatusCode::OK
		);
		let (_, body) = get(&router, &at_path()).await;
		let cards: Vec<SignedReach> = serde_json::from_str(&body).unwrap();
		assert_eq!(cards.iter().map(|c| c.card.key).collect::<Vec<_>>(), vec![
			north.public()
		]);
		assert!(
			!dir.card_path(&root().public(), &south.public()).exists(),
			"south's card is gone"
		);
	}
}
