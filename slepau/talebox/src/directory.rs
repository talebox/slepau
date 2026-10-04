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
//! GET /f/           the listing index: the families whose record says
//!                   `listing = true`, sorted by key, one page at a time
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
//! silently evicting a listed family. Every route sits behind the per-IP
//! governor the other doors wear: **one cell every 2 s, a burst of 5**
//! (`common::utils::rate_limit`, keyed by `common::client_ip::ClientIpKey`).
//! That is chunk's and auth's strict tier, chosen because it is the shape of
//! this traffic — a phone touches the record, the cards and one page on first
//! contact, a publisher PUTs once an epoch, and nothing a stranger does here
//! is supposed to be scripted — while the cap, the 4 KiB body ceiling and
//! TLS-in-front stay the disk-fill bounds.
//!
//! ## Listing is opt-in, and the record goes out on its own
//!
//! `GET /f/` answers `{families, next}`: one entry per **listed** family the
//! store holds — `{key, name, epoch, updated}`, where the name is
//! [`client::record::family_name`] and nothing here re-derives it — sorted by
//! key with `?after=` as the cursor. An unlisted family is simply not
//! indexed; the key remains the capability, and `GET /f/<key>` answers it as
//! it always did. The index is the store's own shelf: a record this box
//! answers only because it is *in force* here (the own-root fallback above)
//! has not been accepted by a directory, so it is not listed.
//!
//! **The page is a map, not a walk.** One compact entry per record on the
//! shelf lives in memory ([`Shelf`], 56 bytes a family — under a megabyte at
//! [`MAX_FAMILIES`]), seeded once from the folder (by [`Directory::open`] at
//! boot, by [`Directory::at`]'s first use in a test) and kept current by
//! every accepted PUT, which is the only write here. A page is a `BTreeMap`
//! range from `?after=`, so the work is the page and never the corpus, and
//! the same map is what the family cap counts (`docs/ram.md`;
//! `docs/best_practices.md` §6). The directory is the folder's one writer: a
//! record copied in behind its back is seen at the next seed, not by a
//! running box.
//!
//! `TALEBOX_DIRECTORY_PUBLISH` (comma-separated base URLs; unset = no
//! publishing) starts [`spawn_publisher`]: a task that PUTs the record in
//! force at every configured directory after every accepted epoch and once
//! at boot. It polls rather than watches — `Fed` has no epoch channel and
//! `Node::doc_applied` is the wire's, `pub(super)` to `crate::fed` — so it
//! looks at `fed/doc.json` on [`PUBLISH_EVERY`] and coalesces: a round reads
//! the record once and sends what is in force *now*, so an epoch that lands
//! during a retry does not queue behind it. Failures back off the way a dial
//! does. A `409` is not a failure: the body is the held record, and
//! `Fed::accept` adopts it, so a behind publisher takes home what it missed.
//! `talebox doc publish` is the same call by hand.
//!
//! The same switch starts a second task, [`publish_cards_loop`]: this box's
//! own reach card (`Node::reach_card`) PUT at every configured directory's
//! `/f/<root>/at`, so a peer whose beacons were never heard can dial it. It
//! is its own loop and not a second PUT in the record round — the record
//! publisher is driven by an *epoch*, the card by the box *moving*, and a
//! card PUT beside the record's would make "once per epoch" false for the
//! same configured directory. It holds the last card it built (a signed card
//! carries `now`, so every build is new bytes) and republishes only when the
//! box's own `at`/relay word changes; a `409` is *not* adopted here, unlike a
//! record's — see [`CardPublished`].
//!
//! ## How the tests drive it
//!
//! [`routes`] is a plain [`Router`], so a unit test asks it with
//! `tower::ServiceExt::oneshot` — no listener, no nginx, no box. The
//! federation half is a real [`Fed`] over a scratch folder, so
//! "answers its own record" is proved against the same object the wire
//! reads, not a stand-in. The publisher is the one thing `oneshot` cannot
//! stand in for — it is HTTP — so those tests put the same routes behind a
//! real `127.0.0.1` listener and run the real task against it.

use std::{
	collections::{BTreeMap, BTreeSet},
	fmt, fs, io,
	ops::Bound,
	path::{Path, PathBuf},
	sync::{Arc, Mutex},
	time::Duration,
};

use axum::{
	Router,
	body::Bytes,
	extract::{DefaultBodyLimit, Path as UrlPath, Query},
	http::{StatusCode, header},
	response::{IntoResponse, Response},
	routing::get,
};
use client::record::family_name;
use common::{
	error::Error,
	federation::{Fed, SignedDoc, Succession},
	reach::SignedReach,
	utils::{MutexRecover, governor},
	wire::{Backoff, WIRE_MAX_BYTES},
};
use log::{info, warn};
use pool::{PoolResult, store::part_of};
use serde::{Deserialize, Serialize};
use tokio::{sync::watch, task::JoinHandle, time};
use tower_governor::GovernorLayer;

use crate::fed::Node;

/// The default cap on families held, unless `TALEBOX_DIRECTORY_MAX` says
/// otherwise. ~64 MiB of worst-case records, and a number a deployment can
/// raise without a rebuild.
pub const MAX_FAMILIES: usize = 10_000;

/// How many families one `GET /f/` answers. Fixed rather than a query
/// parameter: paging exists so a directory with ten thousand families does
/// not hand a phone one enormous body, and a caller that wanted a different
/// page size would only be asking to be rate-shaped differently.
pub const INDEX_PAGE: usize = 100;

/// One family in the listing index — what a directory is willing to say
/// about a family that opted in. No addresses, no box keys, no policies: the
/// record is one `GET /f/<hex>` away for anyone holding the key.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct FamilyEntry {
	/// The full root public key, 64 lowercase hex — the lookup key, and the
	/// only thing here that can verify the record it names.
	pub key: String,
	/// The spoken name, display-only: [`client::record::family_name`]'s bytes,
	/// never re-derived here.
	pub name: String,
	/// The fence: the newest epoch the directory holds for this family.
	pub epoch: u64,
	/// When the directory last accepted a record, unix seconds.
	pub updated: u64,
}

/// A page of `GET /f/`, on the wire as `{families, next}`. `next` is the
/// `?after=` value that continues the walk, present exactly when a full page
/// was answered and more may follow.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Listing {
	pub families: Vec<FamilyEntry>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub next: Option<String>,
}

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

/// The store: one folder of public records, one fence, one cap, and the
/// compact index a listing page is cut from.
pub struct Directory {
	/// Where `<hex>.json` and its `.part` twin rest.
	folder: PathBuf,
	/// `TALEBOX_DIRECTORY_MAX` families, always at least one.
	max: usize,
	/// The fence's critical section. A PUT is read-held → decide → write,
	/// and two publications at one epoch racing across that seam would let
	/// the tiebreak's loser land last; [`Fed::accept`] takes a lock for the
	/// same reason. The shelf lock is only ever taken under this one, never
	/// the other way around.
	write: Mutex<()>,
	/// The listing index — see [`Shelf`]. Its own lock, because a page reads
	/// it without the fence's critical section.
	shelf: Mutex<Shelf>,
}

/// **One compact entry per record on the shelf** — what a listing page and
/// the family cap read, so neither walks the folder any more (`docs/ram.md`:
/// the truth on disk, a compact index in RAM). Seeded once by [`Directory::seed`]
/// and kept current by [`Directory::remember`] on every accepted PUT.
struct Shelf {
	/// Every family the store holds, listed or not: the cap counts them all,
	/// and [`Directory::index`] filters on `listing`.
	families: BTreeMap<[u8; 32], Family>,
	/// Whether the folder has been read into the map yet. One walk per
	/// process, and a failed walk stays unseeded so the next reader retries.
	seeded: bool,
}

/// What one family's newest held record said: the fence, when this directory
/// took it, and whether it asked to be listed. The name is not stored —
/// `family_name` derives it from the key at the page edge, one page at a
/// time.
struct Family {
	listing: bool,
	epoch: u64,
	updated: u64,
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
		let dir = Self::at(folder, max);
		// Seed once, here, so the first page a stranger asks for is a page
		// and not a walk of the shelf. A failure is a warning and a retry:
		// `index` seeds again and answers the error where a caller can hear
		// it.
		if let Err(err) = dir.ensure_seeded() {
			warn!("[directory] The shelf didn't seed: {err}");
		}
		Some(dir)
	}

	/// The store, given rather than read from the environment — what the
	/// tests build, and what [`Directory::open`] delegates to. Seeded lazily:
	/// the first reader (or writer) walks the folder once.
	pub fn at(folder: impl Into<PathBuf>, max: usize) -> Arc<Self> {
		Arc::new(Self {
			folder: folder.into(),
			max,
			write: Mutex::new(()),
			shelf: Mutex::new(Shelf {
				families: BTreeMap::new(),
				seeded: false,
			}),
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
				// …and the index follows the store, so the next page answers
				// this epoch without touching the folder.
				self.remember(key, signed);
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

	/// **The listing index**, one page of it: every record on the shelf whose
	/// family set `listing = true`, sorted by root key, continuing after
	/// `after` when a previous page asked for one.
	///
	/// The store is the authority, not the record in force: an entry's
	/// `updated` is when *this directory* last accepted a record, and a box
	/// answering only for its own root has accepted nothing. The map is the
	/// authority for the page — [`Shelf`] was seeded from the folder once and
	/// every accepted PUT since has kept it current — so this costs the page
	/// and not the corpus (`docs/ram.md`).
	pub fn index(&self, after: Option<&[u8; 32]>) -> Result<Listing, Error> {
		let mut shelf = self.shelf.mlock();
		self.seed(&mut shelf)?;
		let start = match after {
			Some(key) => Bound::Excluded(*key),
			None => Bound::Unbounded,
		};
		let mut families: Vec<FamilyEntry> = shelf
			.families
			.range((start, Bound::Unbounded))
			.filter(|(_, family)| family.listing)
			// One past the page: a cursor is only honest when there is more.
			.take(INDEX_PAGE + 1)
			.map(|(key, family)| FamilyEntry {
				key: hex_of(key),
				name: family_name(key),
				epoch: family.epoch,
				updated: family.updated,
			})
			.collect();
		let more = families.len() > INDEX_PAGE;
		families.truncate(INDEX_PAGE);
		Ok(Listing {
			next: more
				.then(|| families.last().map(|family| family.key.clone()))
				.flatten(),
			families,
		})
	}

	/// **One walk, once.** Reads the folder into the shelf: every record this
	/// box holds, listed or not, as the compact entry the page and the cap
	/// read. Idempotent, and a folder that isn't there is an empty shelf — the
	/// same absent-store answer a listing gave before it was an index.
	fn seed(&self, shelf: &mut Shelf) -> Result<(), Error> {
		if shelf.seeded {
			return Ok(());
		}
		let entries = match fs::read_dir(&self.folder) {
			Ok(entries) => entries,
			Err(err) if err.kind() == io::ErrorKind::NotFound => {
				shelf.seeded = true;
				return Ok(());
			},
			Err(err) => {
				return Err(Error::internal(format!("{:?}: {err}", self.folder)));
			},
		};
		for entry in entries.flatten() {
			let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
				continue;
			};
			if !is_hex_json(&name) {
				continue;
			}
			let mut key = [0u8; 32];
			if hex::decode_to_slice(&name[..64], &mut key).is_err() {
				continue;
			}
			let updated = updated_secs(&entry.path());
			let signed = self.stored(&key)?;
			if signed.as_ref().is_some_and(|signed| signed.root != key) {
				// Not a family this store can answer for — but it is still a
				// name on the shelf, so the cap counts it and the page does
				// not list it, exactly as the walk this replaced decided.
				warn!(
					"[directory] {} is filed under a key its envelope doesn't name; \
					 not listing it",
					self.path_of(&key).display()
				);
				shelf.families.entry(key).or_insert(Family {
					listing: false,
					epoch: 0,
					updated,
				});
				continue;
			}
			let family = match signed {
				Some(signed) => match signed.parse() {
					Ok(doc) => Family {
						listing: doc.listing,
						epoch: doc.epoch,
						updated,
					},
					Err(err) => {
						warn!(
							"[directory] {} didn't parse: {err}; not listing it",
							self.path_of(&key).display()
						);
						Family {
							listing: false,
							epoch: signed.epoch().unwrap_or(0),
							updated,
						}
					},
				},
				// `stored` already warned about the unreadable file it read as
				// absent; it is a name on the shelf all the same.
				None => Family {
					listing: false,
					epoch: 0,
					updated,
				},
			};
			// `or_insert`: a PUT that landed while this walk ran already has
			// the newer answer in the map, and the walk must not undo it.
			shelf.families.entry(key).or_insert(family);
		}
		shelf.seeded = true;
		Ok(())
	}

	/// Seeds under the shelf's own lock — what [`Directory::open`] calls at
	/// boot and what a page retries after a failed seed.
	fn ensure_seeded(&self) -> Result<(), Error> {
		let mut shelf = self.shelf.mlock();
		self.seed(&mut shelf)
	}

	/// The index follows the store: an accepted record is remembered here, so
	/// the next page answers the new epoch without touching the folder.
	fn remember(&self, key: &[u8; 32], signed: &SignedDoc) {
		let updated = pool::now_secs();
		let family = match signed.parse() {
			Ok(doc) => Family {
				listing: doc.listing,
				epoch: doc.epoch,
				updated,
			},
			// A body that verified but won't parse is not listable; it keeps
			// its name on the shelf for the cap.
			Err(_) => Family {
				listing: false,
				epoch: signed.epoch().unwrap_or(0),
				updated,
			},
		};
		self.shelf.mlock().families.insert(*key, family);
	}

	/// May a new family be taken? The box's own root is never a stranger,
	/// however full the shelf is; a family already in the store is a
	/// rewrite, not a new name. The count is the shelf's own, so this is a
	/// map length and not a walk.
	fn admit(&self, key: &[u8; 32], fed: Option<&Fed>) -> Result<(), Denied> {
		if self.path_of(key).is_file() || fed.is_some_and(|fed| fed.root() == key) {
			return Ok(());
		}
		let mut shelf = self.shelf.mlock();
		self.seed(&mut shelf).map_err(Denied::Bad)?;
		if shelf.families.len() >= self.max {
			return Err(Denied::Full { max: self.max });
		}
		Ok(())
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

/// When the directory last accepted a record for a family: the shelf file's
/// own mtime. `now` if the filesystem won't say, so a listing never reports
/// an epoch as older than the epoch of time.
fn updated_secs(path: &Path) -> u64 {
	fs::metadata(path)
		.and_then(|meta| meta.modified())
		.ok()
		.and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
		.map(|since| since.as_secs())
		.unwrap_or_else(pool::now_secs)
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
		// The record's own sentence about what a key is — one owner
		// (`common::federation::KEY_SENTENCE`), shared with the pair page.
		return Err(Error::invalid(common::federation::KEY_SENTENCE));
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
	// The tier every door in the tree answers a stranger with: one cell
	// every 2 s, a burst of 5. `RATE_LIMIT_FACTOR` lifts it for the lanes
	// (`common::utils::rate_limit`).
	let governor_conf = governor(2, 5);
	let put_dir = dir.clone();
	let put_fed = fed.clone();
	let at_dir = dir.clone();
	let at_fed = fed.clone();
	let at_put_dir = dir.clone();
	let at_put_fed = fed.clone();
	let index_dir = dir.clone();
	// All under the one `/f/` prefix the routing table already fronts: the
	// index is the prefix itself, and a card's path is a child of its
	// family's, so nginx needs no new row.
	Router::new()
		.route(
			crate::web::routing::DIRECTORY,
			get(move |Query(page): Query<Page>| {
				let dir = index_dir.clone();
				async move { index_endpoint(&dir, page.after.as_deref()).await }
			}),
		)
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
		// **The reach-card door** (`docs/family_directory.md`, "Reach cards"): a
		// box's signed card, filed here for a peer whose beacons were never heard
		// — the road back for a phone that never beacons; the module doc sketched
		// the design above. Both ends are wired: [`publish_cards_loop`] PUTs
		// this box's own card (from `Node::reach_card`) at every configured
		// directory, and the client's dialer GETs it on the failure path and
		// hands it to its `ReachCache` — the NAT/dead-seed repair's other half.
		// Cards still travel by wire beacon for a peer that hears them
		// (`Node::beacon`/`Node::heard`); these routes are the road for one that
		// does not.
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
		// …and one client address gets one cell every two seconds here. The
		// governor is outermost, so a flood is a map lookup and never a body;
		// `common::client_ip` resolves who is asking, not the caller's own
		// `X-Forwarded-For`.
		.layer(GovernorLayer::new(governor_conf))
}

/// `GET /f/?after=<hex>` — the cursor is the previous page's `next`, and a
/// cursor that isn't a root key is a `400` saying so, the same refusal a
/// lookup key gets.
#[derive(Deserialize)]
struct Page {
	after: Option<String>,
}

/// `GET /f/` — the listing index, listed-only and paged.
async fn index_endpoint(dir: &Directory, after: Option<&str>) -> Response {
	let after = match after {
		Some(text) => match path_key(text) {
			Ok(key) => Some(key),
			Err(err) => return err.into_response(),
		},
		None => None,
	};
	match dir.index(after.as_ref()) {
		Ok(listing) => json(StatusCode::OK, &listing, "the index"),
		Err(err) => {
			warn!("[directory] GET /f/: {err}");
			err.into_response()
		},
	}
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

// ── the publisher ──────────────────────────────────────────────────────

/// How often [`publish_loop`] looks at the record in force. One second,
/// because the look is a small file read and "the record went out" should
/// follow an epoch the way a click follows a button; the PUT itself is only
/// sent when the bytes are new to a directory.
const PUBLISH_EVERY: Duration = Duration::from_secs(1);

/// What one PUT at one directory did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Published {
	/// Stored — or byte-identical to what was already there, which is the same
	/// answer.
	Accepted,
	/// The directory held a newer record. This box took it (the `409` body is
	/// the record), and the next round publishes it.
	Adopted(u64),
	/// The directory said no: its status, and its sentence. Status `0` is a
	/// body this box couldn't even write, which is our fault and not its.
	Refused(u16, String),
	/// Never arrived: no connection, no TLS, or no answer in time.
	Unreachable(String),
}

impl fmt::Display for Published {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		match self {
			Self::Accepted => write!(f, "accepted"),
			Self::Adopted(epoch) => write!(
				f,
				"held a newer record (epoch {epoch}); this box took it and will \
				 republish"
			),
			Self::Refused(status, why) => write!(f, "refused (HTTP {status}): {why}"),
			Self::Unreachable(err) => write!(f, "unreachable: {err}"),
		}
	}
}

/// The directory base URLs `TALEBOX_DIRECTORY_PUBLISH` names, in order.
/// Blanks and trailing slashes are dropped; empty means no publishing.
///
/// The client's `TALEBOX_DIRECTORY` is a different spelling for the other
/// half of the same idea — where *the client* looks, not where *this box*
/// publishes (`docs/family_directory.md`, "The interface") — and the two are
/// deliberately never shared code.
pub fn publish_bases() -> Vec<String> {
	std::env::var("TALEBOX_DIRECTORY_PUBLISH")
		.unwrap_or_default()
		.split(',')
		.map(|base| base.trim().trim_end_matches('/').to_owned())
		.filter(|base| !base.is_empty())
		.collect()
}

/// **One PUT**: the record in force at one directory's `/f/<hex root>`.
///
/// The directory's own fence does the deciding — the same [`Succession`] the
/// wire speaks — and its `409` answer is the held record as bytes, so a
/// behind publisher leaves with what it missed and `Fed::accept` takes it
/// home.
pub async fn publish_one(fed: &Fed, base: &str, signed: &SignedDoc) -> Published {
	let path = format!("{}{}", crate::web::routing::DIRECTORY, hex_of(&signed.root));
	let body = match serde_json::to_vec(signed) {
		Ok(body) => body,
		Err(err) => {
			return Published::Refused(0, format!("the record didn't serialize: {err}"));
		},
	};
	match crate::blob::Http::fetch(base, "PUT", &path, None, body).await {
		Err(err) => Published::Unreachable(err),
		Ok((status, bytes)) => match status.as_u16() {
			200 => Published::Accepted,
			409 => match serde_json::from_slice::<SignedDoc>(&bytes) {
				Ok(held) => match fed.accept(&held) {
					Ok(doc) => Published::Adopted(doc.epoch),
					Err(err) => {
						Published::Refused(409, format!("didn't take the held record: {err}"))
					},
				},
				Err(err) => {
					Published::Refused(409, format!("the held record didn't parse: {err}"))
				},
			},
			code => Published::Refused(code, sentence(&bytes)),
		},
	}
}

/// **The errand, synchronously** — what `talebox doc publish` prints, and the
/// same [`publish_one`] the task calls. [`crate::blob::Http::block_on`] is
/// the bridge, the one every other synchronous caller of an HTTP door uses.
pub fn publish_now(
	fed: &Fed,
	signed: &SignedDoc,
	bases: &[String],
) -> PoolResult<String> {
	let said = crate::blob::Http::block_on(async {
		let mut said = Vec::with_capacity(bases.len());
		for base in bases {
			said.push((base.clone(), publish_one(fed, base, signed).await));
		}
		said
	})?;
	let mut report = String::new();
	for (base, what) in said {
		report.push_str(&format!("  {base} \u{2014} {what}\n"));
	}
	Ok(report)
}

/// **The publisher task.** Every [`PUBLISH_EVERY`] it reads the record in
/// force and PUTs it at every configured directory that hasn't accepted
/// those bytes yet. Coalesced by construction: a round sends what is in force
/// *now*, so an epoch that lands while a retry is backing off does not queue
/// behind the retry. Failures back off the way a dial does; the first tick is
/// immediate, which is the once-at-boot round, and nothing here is on the
/// boot path — [`spawn_publisher`] spawns, `serve.rs` walks on.
///
/// There is no epoch channel to listen on: `Fed` has none, and
/// `Node::doc_applied` is `pub(super)` to `crate::fed`. So this watches by
/// looking — one small file read a second — and acks per directory by digest,
/// which is what makes "once per epoch" true without a wakeup to miss.
pub async fn publish_loop(
	fed: Arc<Fed>,
	bases: Vec<String>,
	every: Duration,
	mut shutdown: watch::Receiver<()>,
) {
	let mut backoff = Backoff::default();
	let mut acked: BTreeMap<String, [u8; 32]> = BTreeMap::new();
	let mut tick = time::interval(every);
	tick.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
	loop {
		tokio::select! {
			_ = shutdown.changed() => return,
			_ = tick.tick() => {},
		}
		let signed = match fed.signed() {
			Ok(Some(signed)) => signed,
			// No record in force yet: a federation of zero has nothing to
			// publish, and an unreadable one is the boot's loud problem.
			Ok(None) => continue,
			Err(err) => {
				warn!("[directory] Can't read the record in force: {err}");
				continue;
			},
		};
		let digest = signed.digest();
		let mut behind = false;
		for base in &bases {
			if acked.get(base) == Some(&digest) {
				continue;
			}
			match publish_one(&fed, base, &signed).await {
				Published::Accepted => {
					acked.insert(base.clone(), digest);
				},
				Published::Adopted(epoch) => {
					// The record moved under us; the next look publishes it.
					info!(
						"[directory] {base} held a newer record (epoch {epoch}); this box \
						 took it"
					);
					break;
				},
				other => {
					warn!("[directory] {base}: {other}");
					behind = true;
				},
			}
		}
		if behind {
			time::sleep(backoff.next_wait()).await;
		} else {
			backoff.reset();
		}
	}
}

/// Starts the publisher when there is a record to publish and somewhere to
/// publish it. Empty is the off switch in all three of its shapes: no
/// federation, no `TALEBOX_DIRECTORY_PUBLISH`, or a list that says nothing.
/// The caller puts the handles on its shutdown list; neither task is ever
/// awaited on the boot path.
///
/// Two tasks come back when there is somewhere to publish: the record's
/// ([`publish_loop`]) and this box's card's ([`publish_cards_loop`]). They
/// are separate because their triggers are: an epoch moves rarely and must
/// be acknowledged once, while the box's own `at` changes when a network
/// does, and a card PUT folded into the record round would both miss the
/// move and make "one PUT per epoch" untrue.
pub fn spawn_publisher(
	node: Option<Arc<Node>>,
	shutdown: watch::Receiver<()>,
) -> Vec<JoinHandle<()>> {
	let Some(node) = node else {
		return Vec::new();
	};
	let bases = publish_bases();
	if bases.is_empty() {
		return Vec::new();
	}
	info!(
		"[directory] The record in force will be published to: {}",
		bases.join(", ")
	);
	let mut running = vec![tokio::spawn(publish_loop(
		node.fed.clone(),
		bases.clone(),
		PUBLISH_EVERY,
		shutdown.clone(),
	))];
	// The card rides the same switch, on its own cadence. `None` from the
	// supplier (no record in force yet, or a card that can't sign) is a
	// quiet round, never a beacon that can't be sent.
	let root = *node.fed.root();
	let cards = node.clone();
	info!(
		"[directory] This box's reach card will be published to: {}",
		bases.join(", ")
	);
	running.push(tokio::spawn(publish_cards_loop(
		root,
		move || {
			// A card says where a box is, and only a record says it is in
			// the family; with no record there is nothing to file it
			// against and the directory would refuse it anyway.
			cards.fed.doc()?;
			cards.reach_card()
		},
		bases,
		PUBLISH_EVERY,
		shutdown,
	)));
	running
}

/// What one card PUT at one directory did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardPublished {
	/// Stored — or byte-identical to what was already there, which is the
	/// same answer.
	Accepted,
	/// The directory held a card at least as new for this box, and here is
	/// its `secs`. **This box does not adopt it.** A record's `409` is
	/// adopted because the held record is the family's newer word; a card's
	/// is not, because the held card is this box's own word from a *past*
	/// run, and this box's card now — signed from `my_addrs()`, whatever the
	/// clock — is the truth about where it is. Taking the directory's copy
	/// would re-point peers at a stale address behind a higher timestamp.
	/// The loop logs it and retries its own card on the backoff.
	Held(u64),
	/// The directory said no: its status, and its sentence. Status `0` is a
	/// body this box couldn't even write, which is our fault and not its.
	Refused(u16, String),
	/// Never arrived: no connection, no TLS, or no answer in time.
	Unreachable(String),
}

impl fmt::Display for CardPublished {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		match self {
			Self::Accepted => write!(f, "accepted"),
			Self::Held(secs) => write!(
				f,
				"the directory holds a newer card (secs {secs}); keeping this box's own"
			),
			Self::Refused(status, why) => write!(f, "refused (HTTP {status}): {why}"),
			Self::Unreachable(err) => write!(f, "unreachable: {err}"),
		}
	}
}

/// **One card PUT**: this box's signed card at one directory's
/// `/f/<hex root>/at`. The directory verifies it against the record it
/// holds and keeps the newest per box; a `409` body is the card it kept,
/// reported as [`CardPublished::Held`] and never adopted — see that
/// variant.
pub async fn publish_card(
	root: &[u8; 32],
	base: &str,
	card: &SignedReach,
) -> CardPublished {
	let path = format!("{}{}/at", crate::web::routing::DIRECTORY, hex_of(root));
	let body = match serde_json::to_vec(card) {
		Ok(body) => body,
		Err(err) => {
			return CardPublished::Refused(0, format!("the card didn't serialize: {err}"));
		},
	};
	match crate::blob::Http::fetch(base, "PUT", &path, None, body).await {
		Err(err) => CardPublished::Unreachable(err),
		Ok((status, bytes)) => match status.as_u16() {
			200 => CardPublished::Accepted,
			409 => match serde_json::from_slice::<SignedReach>(&bytes) {
				Ok(held) => CardPublished::Held(held.card.secs),
				Err(err) => {
					CardPublished::Refused(409, format!("the held card didn't parse: {err}"))
				},
			},
			code => CardPublished::Refused(code, sentence(&bytes)),
		},
	}
}

/// **The card publisher task.** Every [`PUBLISH_EVERY`] it asks `card` for
/// this box's own card and PUTs it at every configured directory that hasn't
/// accepted those bytes yet — the mirror of [`publish_loop`], for the peer
/// that never heard a beacon.
///
/// A signed card carries `now`, so `card()` returns new bytes every time; the
/// loop holds the last card it built and only takes a fresh one when the
/// box's own `at`/`relay` word changed (its `secs` alone does not count as a
/// move). That is what makes the per-directory byte ack — the same idea
/// [`publish_loop`] keeps with a record digest — mean "the box moved", so
/// identical bytes are not sent twice and a move is news at every directory
/// again at once.
///
/// Failures back off the way a dial does; the first tick is immediate, and
/// nothing here is on the boot path. `None` from `card()` is a quiet round: a
/// box with no record in force has nothing to file a card against.
pub async fn publish_cards_loop(
	root: [u8; 32],
	card: impl Fn() -> Option<SignedReach>,
	bases: Vec<String>,
	every: Duration,
	mut shutdown: watch::Receiver<()>,
) {
	let mut backoff = Backoff::default();
	let mut acked: BTreeMap<String, Vec<u8>> = BTreeMap::new();
	// The last card built: held between rounds so its bytes — and so the
	// bytes an ack is keyed by — stay still until the box moves.
	let mut held: Option<SignedReach> = None;
	let mut tick = time::interval(every);
	tick.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
	loop {
		tokio::select! {
			_ = shutdown.changed() => return,
			_ = tick.tick() => {},
		}
		let Some(fresh) = card() else {
			continue;
		};
		if held.as_ref().is_none_or(|ours| {
			ours.card.at != fresh.card.at || ours.card.relay != fresh.card.relay
		}) {
			// The box moved (or this is its first card): a new signature,
			// and every directory has to hear it again.
			held = Some(fresh);
			acked.clear();
		}
		let card = held.as_ref().expect("just set");
		let body = match serde_json::to_vec(card) {
			Ok(body) => body,
			Err(err) => {
				warn!("[directory] This box's reach card didn't serialize: {err}");
				continue;
			},
		};
		let mut behind = false;
		for base in &bases {
			if acked.get(base) == Some(&body) {
				continue;
			}
			match publish_card(&root, base, card).await {
				CardPublished::Accepted => {
					acked.insert(base.clone(), body.clone());
				},
				other => {
					warn!("[directory] {base} (reach card): {other}");
					behind = true;
				},
			}
		}
		if behind {
			time::sleep(backoff.next_wait()).await;
		} else {
			backoff.reset();
		}
	}
}

/// A refusal body as one line: a human reads it in a log, and a status code
/// plus several paragraphs of HTML is not a sentence.
fn sentence(bytes: &[u8]) -> String {
	String::from_utf8_lossy(bytes)
		.split_whitespace()
		.collect::<Vec<_>>()
		.join(" ")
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

	/// A client address no other question in this suite shares. The governor
	/// is real here — [`routes`] mounts the shipped layer — and a suite that
	/// asked two hundred questions from one address would spend its assertions
	/// on `429`s. The governor's own test holds an address still on purpose.
	fn fresh_ip() -> String {
		use std::sync::atomic::{AtomicU32, Ordering};
		static NEXT: AtomicU32 = AtomicU32::new(0x0a00_0000);
		let n = NEXT.fetch_add(1, Ordering::Relaxed);
		format!("10.{}.{}.{}", (n >> 16) & 0xff, (n >> 8) & 0xff, n & 0xff)
	}

	async fn answer(res: Response) -> (StatusCode, String) {
		let status = res.status();
		let bytes = axum::body::to_bytes(res.into_body(), 1 << 20)
			.await
			.unwrap();
		(status, String::from_utf8_lossy(&bytes).into_owned())
	}

	async fn get(router: &Router, path: &str) -> (StatusCode, String) {
		get_as(router, path, &fresh_ip()).await
	}

	/// [`get`] from a named address: the governor keys on it, so the one test
	/// that means to fill a bucket holds it still.
	async fn get_as(router: &Router, path: &str, ip: &str) -> (StatusCode, String) {
		let res = router
			.clone()
			.oneshot(
				Request::builder()
					.uri(path)
					.header("x-real-ip", ip)
					.body(Body::empty())
					.unwrap(),
			)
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
					.header("x-real-ip", fresh_ip())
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

	// ── the listing index and the publisher (W2) ─────────────────────────

	/// A record that asked to be listed: `bootstrap`'s family, one signed
	/// `listing = true` line.
	fn listed(epoch: u64) -> SignedDoc {
		let mut doc = bootstrap("north");
		doc.epoch = epoch;
		doc.listing = true;
		SignedDoc::sign(&root(), &doc).unwrap()
	}

	/// One directory over a real socket, for the publisher to PUT at. The
	/// unit tests above drive the router with `oneshot`; the publisher is
	/// HTTP, so the same routes go behind a real listener.
	async fn served(dir: Arc<Directory>) -> (String, tokio::task::JoinHandle<()>) {
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let addr = listener.local_addr().unwrap();
		let door = routes(Some(dir), None);
		let task = tokio::spawn(async move {
			axum::serve(
				listener,
				// Connect info, because the governor is real here too and a
				// publisher's request carries no `X-Real-IP` of its own.
				door.into_make_service_with_connect_info::<std::net::SocketAddr>(),
			)
			.await
			.unwrap();
		});
		(format!("http://{addr}"), task)
	}

	/// [`served`] with a counter in front, so a test can ask how many PUTs a
	/// publisher actually made.
	async fn counted(
		dir: Arc<Directory>,
	) -> (
		String,
		Arc<std::sync::atomic::AtomicUsize>,
		tokio::task::JoinHandle<()>,
	) {
		use std::sync::atomic::{AtomicUsize, Ordering};

		use axum::{
			extract::Request,
			middleware::{self, Next},
		};
		let count = Arc::new(AtomicUsize::new(0));
		let seen = count.clone();
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let addr = listener.local_addr().unwrap();
		let door = routes(Some(dir), None).layer(middleware::from_fn(
			move |request: Request, next: Next| {
				let seen = seen.clone();
				async move {
					seen.fetch_add(1, Ordering::SeqCst);
					next.run(request).await
				}
			},
		));
		let task = tokio::spawn(async move {
			axum::serve(
				listener,
				door.into_make_service_with_connect_info::<std::net::SocketAddr>(),
			)
			.await
			.unwrap();
		});
		(format!("http://{addr}"), count, task)
	}

	/// Waits (up to ~5 real seconds) for the store to hold `epoch`, and hands
	/// back the record it holds — the publisher runs in real time here, so a
	/// poll is the honest reader.
	async fn wait_for_epoch(dir: &Directory, epoch: u64) -> SignedDoc {
		for _ in 0..250 {
			if let Ok(Some(signed)) = dir.get(&root().public(), None)
				&& signed.epoch().unwrap_or(0) >= epoch
			{
				return signed;
			}
			tokio::time::sleep(Duration::from_millis(20)).await;
		}
		panic!("the directory never reached epoch {epoch}");
	}

	/// **An unlisted family is indexed by nobody.** The index answers the
	/// listed family's key, spoken name, epoch and when the store took it —
	/// and says nothing about the family that never opted in, though its
	/// record is held and answered all the same.
	#[tokio::test]
	async fn only_a_listed_family_reaches_the_index() {
		let (_tmp, dir) = scratch("index_listed");
		let router = routes(Some(dir), None);

		// Two families: one asked, one said nothing.
		let quiet = RootKey::from_bytes([9u8; 32]);
		let mut doc = bootstrap("south");
		doc.epoch = 1;
		let unlisted = SignedDoc::sign(&quiet, &doc).unwrap();
		let shown = listed(1);
		assert_eq!(
			put(&router, &root_path(), &body_of(&shown)).await.0,
			StatusCode::OK
		);
		assert_eq!(
			put(
				&router,
				&at_key(&hex::encode(quiet.public())),
				&body_of(&unlisted)
			)
			.await
			.0,
			StatusCode::OK
		);

		let (status, body) = get(&router, &at_key("")).await;
		assert_eq!(status, StatusCode::OK);
		let page: Listing = serde_json::from_str(&body).unwrap();
		assert_eq!(page.next, None);
		assert_eq!(page.families.len(), 1, "listed-only: {body}");
		let entry = &page.families[0];
		assert_eq!(entry.key, hex_of(&root().public()));
		assert_eq!(
			entry.name,
			client::record::family_name(&root().public()),
			"the spoken name comes from the client's one producer"
		);
		assert_eq!(entry.epoch, 1);
		assert!(entry.updated > 0, "the store says when it took the record");
		assert!(
			!body.contains(&hex::encode(quiet.public())),
			"the unlisted family is not even named: {body}"
		);

		// Unlisted is not unpublished: the record is still one GET away.
		let (status, _) = get(&router, &at_key(&hex::encode(quiet.public()))).await;
		assert_eq!(status, StatusCode::OK);
	}

	/// **Unlisting is the next record, and the key still works.** A family
	/// that turned the opt-in off leaves the index; its current record is
	/// still answered byte for byte.
	#[tokio::test]
	async fn unlisting_is_the_next_record_and_the_key_still_works() {
		let (_tmp, dir) = scratch("index_unlisted");
		let router = routes(Some(dir), None);
		assert_eq!(
			put(&router, &root_path(), &body_of(&listed(1))).await.0,
			StatusCode::OK
		);
		let (_, body) = get(&router, &at_key("")).await;
		let page: Listing = serde_json::from_str(&body).unwrap();
		assert_eq!(page.families.len(), 1, "listed at epoch 1: {body}");

		// Epoch 2 says nothing: the same family, no opt-in.
		assert_eq!(
			put(&router, &root_path(), &body_of(&record(2, "north")))
				.await
				.0,
			StatusCode::OK
		);
		let (_, body) = get(&router, &at_key("")).await;
		let page: Listing = serde_json::from_str(&body).unwrap();
		assert!(
			page.families.is_empty(),
			"the index follows the record in force: {body}"
		);

		let (status, body) = get(&router, &root_path()).await;
		assert_eq!(status, StatusCode::OK);
		let held: SignedDoc = serde_json::from_str(&body).unwrap();
		assert_eq!(held, record(2, "north"), "the key still answers epoch 2");
	}

	/// **A listed entry carries no address, and the record is one GET away.**
	/// The index says a family exists and how current the phone book is — no
	/// roads, no box keys, no policies; the keyholder gets all of that from
	/// the record itself.
	#[tokio::test]
	async fn a_listed_entry_carries_no_address_and_the_record_is_one_get_away() {
		let (_tmp, dir) = scratch("index_fields");
		let router = routes(Some(dir), None);
		assert_eq!(
			put(&router, &root_path(), &body_of(&listed(1))).await.0,
			StatusCode::OK
		);

		let (status, body) = get(&router, &at_key("")).await;
		assert_eq!(status, StatusCode::OK);
		let page: serde_json::Value = serde_json::from_str(&body).unwrap();
		let entry = &page["families"][0];
		let fields: BTreeSet<&str> = entry
			.as_object()
			.expect("an index entry is an object")
			.keys()
			.map(String::as_str)
			.collect();
		assert_eq!(
			fields,
			BTreeSet::from(["key", "name", "epoch", "updated"]),
			"exactly the four promised fields: {body}"
		);
		assert!(
			!body.contains("north.example"),
			"no address rides the index: {body}"
		);
		assert!(
			!body.contains(&hex::encode([1u8; 32])),
			"no box key rides the index: {body}"
		);

		let (status, body) = get(&router, &root_path()).await;
		assert_eq!(status, StatusCode::OK);
		assert!(
			body.contains("north.example"),
			"the full record — roads and all — is the keyholder's GET: {body}"
		);
	}

	/// **A new epoch reaches every configured directory on its own.** A real
	/// `Fed`, a real HTTP door per directory, the real publisher task: after
	/// the record is signed, both stores hold it without a command; one more
	/// signature and both hold that too.
	#[tokio::test]
	async fn a_new_epoch_reaches_every_configured_directory_on_its_own() {
		let (_tmp_a, dir_a) = scratch("publish_a");
		let (_tmp_b, dir_b) = scratch("publish_b");
		let (base_a, door_a) = served(dir_a.clone()).await;
		let (base_b, door_b) = served(dir_b.clone()).await;

		let fed_dir = TmpDir::new("test_talebox_directory", "publish_fed");
		let fed = Arc::new(Fed::open(fed_dir.path(), root().public()).unwrap());
		let first = fed.sign(&root(), &bootstrap("north")).unwrap();

		let (stop, rx) = watch::channel(());
		let publisher = tokio::spawn(publish_loop(
			fed.clone(),
			vec![base_a, base_b],
			Duration::from_millis(20),
			rx,
		));
		for dir in [&dir_a, &dir_b] {
			assert_eq!(
				wait_for_epoch(dir, 1).await,
				first,
				"epoch 1, byte for byte"
			);
		}

		// The next record, signed here: neither directory was told anything.
		let mut next = bootstrap("north");
		next.epoch = 1;
		let second = fed.sign(&root(), &next).unwrap();
		for dir in [&dir_a, &dir_b] {
			assert_eq!(
				wait_for_epoch(dir, 2).await,
				second,
				"the new epoch, on its own"
			);
		}

		stop.send(()).unwrap();
		tokio::time::timeout(Duration::from_secs(5), publisher)
			.await
			.expect("the publisher stops on the shutdown watch")
			.unwrap();
		door_a.abort();
		door_b.abort();
	}

	/// **Once per epoch.** The publisher PUTs when the bytes are new to a
	/// directory and stays quiet otherwise: several intervals at one epoch
	/// are one PUT, and the next signature is one more — not a stream.
	#[tokio::test]
	async fn a_publisher_publishes_once_per_epoch() {
		use std::sync::atomic::Ordering;

		let (_tmp, dir) = scratch("publish_once");
		let (base, puts, door) = counted(dir.clone()).await;
		let fed_dir = TmpDir::new("test_talebox_directory", "publish_once_fed");
		let fed = Arc::new(Fed::open(fed_dir.path(), root().public()).unwrap());
		fed.sign(&root(), &bootstrap("north")).unwrap();

		let (stop, rx) = watch::channel(());
		let publisher = tokio::spawn(publish_loop(
			fed.clone(),
			vec![base],
			Duration::from_millis(20),
			rx,
		));
		wait_for_epoch(&dir, 1).await;
		tokio::time::sleep(Duration::from_millis(200)).await;
		assert_eq!(
			puts.load(Ordering::SeqCst),
			1,
			"one PUT for the first epoch, however many looks it took"
		);

		let mut next = bootstrap("north");
		next.epoch = 1;
		fed.sign(&root(), &next).unwrap();
		wait_for_epoch(&dir, 2).await;
		tokio::time::sleep(Duration::from_millis(100)).await;
		assert_eq!(
			puts.load(Ordering::SeqCst),
			2,
			"one more PUT for the second epoch, and no redelivery"
		);

		stop.send(()).unwrap();
		tokio::time::timeout(Duration::from_secs(5), publisher)
			.await
			.expect("the publisher stops")
			.unwrap();
		door.abort();
	}

	/// **A behind publisher takes the newer record home.** The directory's
	/// `409` is the record it kept; the publisher adopts it through
	/// `Fed::accept` — the one door a record comes in through — and says so.
	#[tokio::test]
	async fn a_behind_publisher_takes_the_record_the_directory_kept() {
		let (_tmp, dir) = scratch("publish_behind");
		// The directory already holds epoch 2; this box only has epoch 1.
		let ahead = record(2, "north");
		assert!(
			matches!(dir.put(&root().public(), &ahead, None), Ok(Put::Accepted)),
			"the store takes the newer record"
		);
		let (base, door) = served(dir.clone()).await;

		let fed_dir = TmpDir::new("test_talebox_directory", "publish_behind_fed");
		let fed = Fed::open(fed_dir.path(), root().public()).unwrap();
		fed.sign(&root(), &bootstrap("north")).unwrap();
		let mine = fed.signed().unwrap().unwrap();
		assert_eq!(mine.epoch().unwrap(), 1);

		assert_eq!(
			publish_one(&fed, &base, &mine).await,
			Published::Adopted(2),
			"the 409 body is the record it missed"
		);
		assert_eq!(
			fed.doc().unwrap().epoch,
			2,
			"and it is in force here now, exactly as a peer's delivery would be"
		);
		door.abort();
	}

	/// Waits (up to ~5 real seconds) for the store to hold `key`'s card at
	/// `at` — the card publisher runs in real time here, so a poll is the
	/// honest reader, exactly as [`wait_for_epoch`] is for a record.
	async fn wait_for_card(dir: &Directory, key: &CardKey, at: &str) {
		for _ in 0..250 {
			if let Ok(Some(cards)) = dir.cards(&root().public(), None)
				&& cards
					.iter()
					.any(|c| c.card.key == key.public() && c.card.at == vec![at.to_string()])
			{
				return;
			}
			tokio::time::sleep(Duration::from_millis(20)).await;
		}
		panic!("the directory never held this box's card at {at}");
	}

	/// **This box's own reach card reaches every configured directory on its
	/// own.** A real HTTP door per directory and the real card publisher: the
	/// card `Node::reach_card` would sign — same shape, the test's pen — lands
	/// at both stores without a command.
	#[tokio::test]
	async fn a_box_publishes_its_card_to_every_configured_directory() {
		let (_tmp_a, dir_a) = scratch("card_publish_a");
		let (_tmp_b, dir_b) = scratch("card_publish_b");
		let (base_a, door_a) = served(dir_a.clone()).await;
		let (base_b, door_b) = served(dir_b.clone()).await;
		let north = pen(1);
		// The record is the membership, so both directories must hold it
		// before a card may be filed — exactly a box's own boot order.
		for dir in [&dir_a, &dir_b] {
			assert!(
				matches!(
					dir.put(&root().public(), &record_naming(1, &[north.public()]), None),
					Ok(Put::Accepted)
				),
				"the record goes in first"
			);
		}
		let card = card_of(&north, 100, "http://n.one.example");

		let (stop, rx) = watch::channel(());
		let publisher = tokio::spawn(publish_cards_loop(
			root().public(),
			{
				let card = card.clone();
				move || Some(card.clone())
			},
			vec![base_a, base_b],
			Duration::from_millis(20),
			rx,
		));
		for dir in [&dir_a, &dir_b] {
			wait_for_card(dir, &north, "http://n.one.example").await;
		}

		stop.send(()).unwrap();
		tokio::time::timeout(Duration::from_secs(5), publisher)
			.await
			.expect("the card publisher stops on the shutdown watch")
			.unwrap();
		door_a.abort();
		door_b.abort();
	}

	/// **Once, until the box moves.** A signed card carries `now`, so every
	/// build is new bytes; the publisher holds the last card it built and its
	/// per-directory byte ack means "the box moved". Several intervals at one
	/// address — re-signed each time — are one PUT; a move is exactly one
	/// more.
	#[tokio::test]
	async fn a_card_is_published_once_until_the_box_moves() {
		use std::sync::atomic::{AtomicU64, Ordering};

		let (_tmp, dir) = scratch("card_publish_once");
		let (base, puts, door) = counted(dir.clone()).await;
		let north = pen(1);
		assert!(matches!(
			dir.put(&root().public(), &record_naming(1, &[north.public()]), None),
			Ok(Put::Accepted)
		));

		// The supplier signs afresh every call, as `reach_card` does; only
		// the address moves, and that is the test's own decision.
		let at = Arc::new(Mutex::new("http://n.one.example".to_string()));
		let seen = Arc::new(AtomicU64::new(0));
		let supplier = {
			let (at, seen, key) = (at.clone(), seen.clone(), pen(1));
			move || {
				let secs = 100 + seen.fetch_add(1, Ordering::SeqCst);
				let at = at.mlock().clone();
				Some(card_of(&key, secs, &at))
			}
		};
		let (stop, rx) = watch::channel(());
		let publisher = tokio::spawn(publish_cards_loop(
			root().public(),
			supplier,
			vec![base],
			Duration::from_millis(20),
			rx,
		));
		wait_for_card(&dir, &north, "http://n.one.example").await;
		tokio::time::sleep(Duration::from_millis(200)).await;
		assert_eq!(
			puts.load(Ordering::SeqCst),
			1,
			"one PUT for the first card, however many looks it took"
		);

		*at.mlock() = "http://n.two.example".to_string();
		wait_for_card(&dir, &north, "http://n.two.example").await;
		tokio::time::sleep(Duration::from_millis(100)).await;
		assert_eq!(
			puts.load(Ordering::SeqCst),
			2,
			"one more PUT for the move, and no redelivery"
		);

		stop.send(()).unwrap();
		tokio::time::timeout(Duration::from_secs(5), publisher)
			.await
			.expect("the card publisher stops")
			.unwrap();
		door.abort();
	}

	/// **A newer card the directory holds is not adopted.** A record's `409`
	/// is the family's newer word and the publisher takes it home; a card's is
	/// this box's own *past* word, so the publisher reports it and leaves the
	/// directory's copy alone rather than re-pointing peers at an old address
	/// behind a higher timestamp.
	#[tokio::test]
	async fn a_publisher_never_takes_a_newer_card_the_directory_kept() {
		let (_tmp, dir) = scratch("card_publish_held");
		let north = pen(1);
		assert!(matches!(
			dir.put(&root().public(), &record_naming(1, &[north.public()]), None),
			Ok(Put::Accepted)
		));
		let newer = card_of(&north, 200, "http://n.new.example");
		assert!(matches!(
			dir.put_card(&root().public(), &newer, None),
			Ok(CardPut::Accepted)
		));
		let (base, door) = served(dir.clone()).await;

		let older = card_of(&north, 100, "http://n.old.example");
		assert_eq!(
			publish_card(&root().public(), &base, &older).await,
			CardPublished::Held(200),
			"the directory's newer card comes back, unadopted"
		);
		let held = dir.cards(&root().public(), None).unwrap().unwrap();
		assert_eq!(held, vec![newer], "the directory's copy is untouched");
		door.abort();
	}

	/// **Page bounds are honoured.** A full page answers [`INDEX_PAGE`]
	/// families and carries a cursor; the next page carries the rest and
	/// closes the walk. The cursor is a root key like every other key.
	#[tokio::test]
	async fn page_bounds_are_honoured() {
		let (_tmp, dir) = scratch("index_pages");
		let router = routes(Some(dir), None);

		// `INDEX_PAGE + 2` families: the first page is full and carries a
		// cursor, the second is short and closes the walk.
		let mut all = vec![];
		for seed in 1..=(INDEX_PAGE + 2) as u8 {
			let owner = RootKey::from_bytes([seed; 32]);
			let mut doc = bootstrap("north");
			doc.listing = true;
			let signed = SignedDoc::sign(&owner, &doc).unwrap();
			let path = at_key(&hex::encode(owner.public()));
			assert_eq!(
				put(&router, &path, &body_of(&signed)).await.0,
				StatusCode::OK
			);
			all.push(hex::encode(owner.public()));
		}
		all.sort();

		let (status, body) = get(&router, &at_key("")).await;
		assert_eq!(status, StatusCode::OK);
		let first: Listing = serde_json::from_str(&body).unwrap();
		assert_eq!(first.families.len(), INDEX_PAGE, "a full page");
		let cursor = first.next.expect("a full page carries a cursor");
		assert_eq!(cursor, first.families.last().unwrap().key);

		let (status, body) = get(&router, &at_key(&format!("?after={cursor}"))).await;
		assert_eq!(status, StatusCode::OK);
		let second: Listing = serde_json::from_str(&body).unwrap();
		assert_eq!(second.families.len(), 2, "the rest");
		assert_eq!(second.next, None, "and the walk closes");

		let walked: Vec<String> = first
			.families
			.iter()
			.chain(second.families.iter())
			.map(|family| family.key.clone())
			.collect();
		assert_eq!(walked, all, "two pages, every listed family, sorted by key");

		// A cursor that isn't a root key is the same refusal a lookup gets.
		let (status, body) = get(&router, &at_key("?after=losab_badub")).await;
		assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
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

	/// **The index is kept, not walked.** A page answers the map: an accepted
	/// epoch shows up without the folder being read again, and a store reopened
	/// over the same folder seeds once and knows what is on the shelf.
	#[tokio::test]
	async fn the_index_is_a_map_and_survives_a_reopen() {
		let (tmp, dir) = scratch("index_kept");
		let router = routes(Some(dir), None);
		assert_eq!(
			put(&router, &root_path(), &body_of(&listed(1))).await.0,
			StatusCode::OK
		);
		let (_, body) = get(&router, &at_key("")).await;
		let page: Listing = serde_json::from_str(&body).unwrap();
		assert_eq!(page.families.len(), 1);
		assert_eq!(page.families[0].epoch, 1);

		// The next epoch is listed without a walk: the map followed the PUT.
		assert_eq!(
			put(&router, &root_path(), &body_of(&listed(2))).await.0,
			StatusCode::OK
		);
		let (_, body) = get(&router, &at_key("")).await;
		let page: Listing = serde_json::from_str(&body).unwrap();
		assert_eq!(page.families.len(), 1);
		assert_eq!(page.families[0].epoch, 2, "the index follows the store");

		// A fresh store over the same folder — the boot seed — answers the
		// same page with nothing put through it.
		let reopened = Directory::at(tmp.join("directory"), MAX_FAMILIES);
		let page = reopened.index(None).unwrap();
		assert_eq!(page.families.len(), 1);
		assert_eq!(page.families[0].epoch, 2);
		assert_eq!(page.families[0].key, hex_of(&root().public()));
		assert_eq!(
			page.families[0].name,
			client::record::family_name(&root().public())
		);
	}

	/// **One address, one bucket.** The door carries the shipped tier: a burst
	/// gets through and the next call from the same address is a `429`, while
	/// another address starts fresh.
	#[tokio::test]
	async fn one_address_cannot_flood_the_directory() {
		let (_tmp, dir) = scratch("governor");
		let router = routes(Some(dir), None);
		let (_, burst) = common::utils::rate_limit(2, 5);
		for i in 0..burst {
			let (status, body) = get_as(&router, &at_key(""), "10.9.9.9").await;
			assert_ne!(status, StatusCode::TOO_MANY_REQUESTS, "call {i}: {body}");
		}
		let (status, _) = get_as(&router, &at_key(""), "10.9.9.9").await;
		assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
		// Another address is another bucket.
		let (status, _) = get_as(&router, &at_key(""), "10.9.9.10").await;
		assert_ne!(status, StatusCode::TOO_MANY_REQUESTS);
	}
}
