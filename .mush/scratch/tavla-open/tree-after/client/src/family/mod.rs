//! **The family a client holds: a key, a store, and the boot ladder.**
//!
//! A client is given a root public key — typed hex, a QR, an invite, or a
//! per-family build's embedded key — and never an address. [`boot`] walks
//! the ladder (`docs/family_client.md`, "Boot, key first"):
//!
//! 1. ask each [`RecordSource`] in order — a directory's `GET /f/<hex>`, a
//!    file, a box that answered;
//! 2. verify every answer against the asked key
//!    ([`SignedRecord::verify`]): envelope root, signature, body root,
//!    format;
//! 3. fence it against `family.json` ([`fence`]): a lower epoch is refused
//!    as rollback and the source is marked *behind*; one epoch is a fork,
//!    and the **lower digest wins** — the same rule `common`'s
//!    `SignedDoc::succession` spells for boxes;
//! 4. fall back to the cache when nobody answers anything usable;
//! 5. and, with neither, one sentence: [`BootError::Nowhere`] — "I have your
//!    key but nowhere to ask for it yet", never a URL prompt.
//!
//! The live loop consumes this through [`FamilyCell`]: the record in force,
//! the reach-card cache and `last_good` travel together, and `conn`'s dialer
//! asks the cell for the plan ([`FamilyCell::plan`]), tells it what answered
//! and hands it every repaired record. [`adopt`] is the first-contact
//! repair's one call — `conn` fetches `GET /f/<root>` from the box that just
//! answered and offers it here, under the same fence, never fatally to the
//! session — and [`FamilyCell::take_cards`] is the dead-seed repair's other
//! half: when every road has failed, `conn` fetches the family's reach cards
//! from the directory (`GET /f/<root>/at`) and offers each here, under the
//! cache's verify/record/newer-`secs` rules, so a box whose beacon was never
//! heard becomes dialable. [`Target`] is the plan's atom: one parsed address, keyed by the
//! exact spelling `record`'s `at` and the card roads use.
//!
//! Nothing in here is global, sleeps, or dials in a test: boot takes its
//! sources as arguments and returns a typed outcome.

pub mod reach;
pub mod source;
pub mod store;

#[cfg(test)]
mod tests;

use std::{
	cmp::Ordering,
	sync::{Arc, Mutex},
};

use log::debug;

use self::{
	reach::{CardError, ReachCache},
	source::{Directory, RecordSource},
	store::{Cached, Store, StoreError},
};
use crate::{
	MutexRecover,
	reach::SignedReach,
	record::{Record, RecordError, SignedRecord},
};

/// Where the record a boot returned came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BootOrigin {
	/// The bytes in `family.json`: no source answered anything usable.
	Cache,
	/// A source that answered, by its [`RecordSource::label`].
	Source(String),
}

/// A booted family: the record in force, the bytes it came from, where it
/// was found, and the sources that answered *behind* us this time — a stale
/// source is refused and reported so the caller asks elsewhere first.
#[derive(Clone, Debug)]
pub struct Boot {
	pub signed: SignedRecord,
	pub record: Record,
	pub origin: BootOrigin,
	pub behind: Vec<String>,
}

/// What the rollback rule says about a verified candidate beside the cache.
/// The client's spelling of `common::federation::Succession`, with the
/// client's words: only [`Fence::Adopt`] ever writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fence {
	/// Nothing held, a higher epoch, or the winning half of a fork: write it.
	Adopt,
	/// Identical to what we hold: a redelivery, nothing to write.
	Same,
	/// Behind the cache: refused, keep what we hold.
	Behind,
	/// One epoch, higher digest: the held record already wins the tiebreak.
	Loses,
}

/// A candidate that verified, and what the fence decided about it.
#[derive(Clone, Debug)]
pub struct Fenced {
	/// The candidate's projection — verified, never a decision about bytes
	/// that weren't.
	pub record: Record,
	pub verdict: Fence,
}

/// The whole rollback rule, pure: verify `candidate` under the asked key,
/// then compare it with the cache.
///
/// A lower epoch is [`Fence::Behind`] — rollback, refused, stated. At one
/// epoch the **lower digest wins**, on clients as on boxes; equal digests
/// are the same record. A record that doesn't verify isn't this family and
/// is refused by name, before any comparison.
pub fn fence(
	root: &[u8; 32],
	candidate: &SignedRecord,
	cached: Option<&Cached>,
) -> Result<Fenced, RecordError> {
	let record = candidate.verify(root)?;
	let verdict = match cached {
		None => Fence::Adopt,
		Some(held) => match record.epoch.cmp(&held.record.epoch) {
			Ordering::Greater => Fence::Adopt,
			Ordering::Less => Fence::Behind,
			Ordering::Equal if candidate.digest() == held.signed.digest() => Fence::Same,
			Ordering::Equal if candidate.digest() < held.signed.digest() => Fence::Adopt,
			Ordering::Equal => Fence::Loses,
		},
	};
	Ok(Fenced { record, verdict })
}

/// Verify a candidate, fence it beside the cache, and write it down if it
/// takes. The first-contact repair's one call: a box answered
/// `GET /f/<root>`, and this decides whether the answer moves the family.
/// Returns the record **in force after the attempt** and the verdict, so a
/// caller that keeps holding a stale candidate still sees what the family
/// now says.
pub fn adopt(
	root: &[u8; 32],
	store: &Store,
	candidate: &SignedRecord,
) -> Result<(Record, Fence), BootError> {
	let cached = store.cached(root);
	let fenced = fence(root, candidate, cached.as_ref()).map_err(BootError::Refused)?;
	let in_force = match fenced.verdict {
		Fence::Adopt => {
			store
				.save_record(root, candidate, &fenced.record)
				.map_err(BootError::Store)?;
			fenced.record
		},
		_ => cached.map(|held| held.record).unwrap_or(fenced.record),
	};
	Ok((in_force, fenced.verdict))
}

/// Walk the ladder: ask each source in order, verify and fence every answer
/// against the cache, and fall back to the cache when nobody answers
/// anything usable. `Err(BootError::Nowhere)` is the key with no road — the
/// sentence the app shows instead of a URL prompt.
pub fn boot(
	root: &[u8; 32],
	store: &Store,
	sources: &[Box<dyn RecordSource>],
) -> Result<Boot, BootError> {
	let cached = store.cached(root);
	let mut behind = Vec::new();
	for source in sources {
		let candidate = match source.record(root) {
			Ok(candidate) => candidate,
			Err(err) => {
				debug!(
					"{} didn't answer for {}: {err}",
					source.label(),
					hex::encode(root)
				);
				continue;
			},
		};
		match fence(root, &candidate, cached.as_ref()) {
			Err(err) => {
				debug!("{} answered a non-record: {err}", source.label());
			},
			Ok(fenced) => match fenced.verdict {
				Fence::Adopt => {
					store
						.save_record(root, &candidate, &fenced.record)
						.map_err(BootError::Store)?;
					return Ok(Boot {
						signed: candidate,
						record: fenced.record,
						origin: BootOrigin::Source(source.label()),
						behind,
					});
				},
				Fence::Same => {
					return Ok(Boot {
						signed: candidate,
						record: fenced.record,
						origin: BootOrigin::Source(source.label()),
						behind,
					});
				},
				Fence::Behind => {
					debug!(
						"{} is behind the cache ({}) — asking elsewhere first.",
						source.label(),
						hex::encode(root)
					);
					behind.push(source.label());
				},
				Fence::Loses => {
					debug!(
						"{} holds the losing half of a fork at one epoch — keeping \
						 the cache.",
						source.label()
					);
				},
			},
		}
	}
	match cached {
		Some(held) => Ok(Boot {
			signed: held.signed,
			record: held.record,
			origin: BootOrigin::Cache,
			behind,
		}),
		None => Err(BootError::Nowhere { behind }),
	}
}

// ── the plan's atom ─────────────────────────────────────────────────────

/// One place to dial. The record's `at` entries and a reach card's roads are
/// only strings; this is what the dialer and the HTTP helpers need — and
/// [`Target::base`] is the same string, kept verbatim, because that is the
/// key [`reach::roads`]' `failed` list and [`FamilyCell`]'s failure memory
/// speak in. `target` is a *resolved* thing: parsed before anything dials,
/// so a malformed `at` is skipped by the plan builder and never reaches a
/// socket.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Target {
	pub tls: bool,
	pub host: String,
	pub port: u16,
	/// The address as it was written — `http://host[:port][/path]`.
	pub base: String,
}

impl Target {
	/// Parses one road. `http://` and `https://` only, exactly as the old
	/// `Config::address` did: a scheme-less address is ambiguous about TLS,
	/// and guessing is either a failed dial or a plaintext one.
	pub fn parse(base: &str) -> Result<Self, TargetError> {
		let base = base.trim().trim_end_matches('/');
		let (tls, rest) = match base.split_once("://") {
			Some(("https", rest)) => (true, rest),
			Some(("http", rest)) => (false, rest),
			Some((scheme, _)) => {
				return Err(TargetError::Scheme {
					scheme: scheme.to_string(),
					base: base.to_string(),
				});
			},
			None => return Err(TargetError::NoScheme(base.to_string())),
		};
		// The authority ends at the first path, query or fragment; a road
		// with a path is still dialed at its host, and `base` keeps the path
		// for the record fetches that use the address whole.
		let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
		let (host, port) = split_authority(authority, tls, base)?;
		if host.is_empty() {
			return Err(TargetError::NoHost(base.to_string()));
		}
		Ok(Self {
			tls,
			host,
			port,
			base: base.to_string(),
		})
	}

	/// `http`|`https`
	pub fn scheme(&self) -> &'static str { if self.tls { "https" } else { "http" } }

	/// `host:port` — what the `Host` header and the log lines carry. An
	/// IPv6 host keeps its brackets, which is how a URL and a `Host` header
	/// spell it.
	pub fn authority(&self) -> String {
		if self.host.contains(':') {
			format!("[{}]:{}", self.host, self.port)
		} else {
			format!("{}:{}", self.host, self.port)
		}
	}

	/// The path this target's `base` names, `/` when it names none. The
	/// record fetches ask `<base>/f/<root>`, so a base with a path is normal;
	/// a dial ignores it and uses the authority alone.
	pub fn path(&self) -> String {
		let after_scheme = self.base.split_once("://").map(|(_, r)| r).unwrap_or("");
		let authority = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
		match after_scheme.strip_prefix(authority) {
			Some("") | None => "/".to_string(),
			Some(path) if path.starts_with('?') || path.starts_with('#') => {
				format!("/{path}")
			},
			Some(path) => path.to_string(),
		}
	}
}

/// **One person's spelling of a road, as the record's `at` keeps them.**
///
/// A typed answer is not a URL yet: `192.168.1.5:4000` is how a person names a
/// door, and the scheme goes on because a dialer handed the bare authority
/// would read it as a path. A comma or a space separates a few, exactly as
/// first boot's address question takes them.
///
/// Anything that still isn't a [`Target`] is refused **by name**: the sentence
/// carries the address the person typed, so a card can say which one was wrong
/// instead of dropping it into a record nobody can dial. This is the one rule
/// the box's `first_boot` and the admin's address card both read — a second
/// spelling here is a second answer to "where is this box".
pub fn parse_at(said: &str) -> Result<Vec<String>, String> {
	let mut addrs = Vec::new();
	for raw in said.split(|c: char| c == ',' || c.is_whitespace()) {
		let raw = raw.trim();
		if raw.is_empty() {
			continue;
		}
		let addr = scheme_on(raw);
		Target::parse(&addr)
			.map_err(|err| format!("'{raw}' isn't an address I can dial \u{2014} {err}"))?;
		addrs.push(addr);
	}
	Ok(addrs)
}

/// A scheme on an address that lacks one. `http://` by choice: a box's own
/// front door is served in the clear (a subscriber fronts the TLS itself), and
/// guessing `https` would be a failed dial rather than a plaintext one.
pub fn scheme_on(addr: &str) -> String {
	if addr.contains("://") {
		addr.to_owned()
	} else {
		format!("http://{addr}")
	}
}

/// `host` or `[v6]`, with an optional `:port`. Brackets come off the host:
/// the dialer and `rustls` both want the address, not the URL spelling.
fn split_authority(
	authority: &str,
	tls: bool,
	base: &str,
) -> Result<(String, u16), TargetError> {
	let default_port = if tls { 443 } else { 80 };
	if let Some(rest) = authority.strip_prefix('[') {
		let (host, tail) = rest.split_once(']').ok_or_else(|| TargetError::Transport {
			base: base.to_string(),
			detail: "an unclosed [ in the host".to_string(),
		})?;
		return match tail {
			"" => Ok((host.to_string(), default_port)),
			_ => match tail.strip_prefix(':').and_then(|p| p.parse().ok()) {
				Some(port) => Ok((host.to_string(), port)),
				None => Err(TargetError::Port {
					base: base.to_string(),
					port: tail.to_string(),
				}),
			},
		};
	}
	match authority.rsplit_once(':') {
		Some((host, port)) if !host.is_empty() => match port.parse() {
			Ok(port) => Ok((host.to_string(), port)),
			Err(_) => Err(TargetError::Port {
				base: base.to_string(),
				port: port.to_string(),
			}),
		},
		_ => Ok((authority.to_string(), default_port)),
	}
}

/// Why a road could not become a [`Target`]. Kinds, because the plan builder
/// skips one and keeps going while the app may show another; the `Display`
/// is what a person reads.
#[derive(Debug, PartialEq, Eq)]
pub enum TargetError {
	/// No `http://`/`https://` scheme at all.
	NoScheme(String),
	/// A scheme that isn't one of the two dialable ones.
	Scheme { scheme: String, base: String },
	/// The authority was empty.
	NoHost(String),
	/// The port after the colon isn't a port (or the tail after `]` isn't).
	Port { base: String, port: String },
	/// The address couldn't be read as one at all.
	Transport { base: String, detail: String },
	/// No road anywhere: neither the family's record nor the directory's
	/// reach cards left a box to dial.
	NoRoad,
}

impl std::fmt::Display for TargetError {
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		match self {
			Self::NoScheme(base) => {
				write!(f, "'{base}' needs an http:// or https:// scheme.")
			},
			Self::Scheme { scheme, base } => write!(
				f,
				"'{base}' starts with {scheme}://; a box is dialed over http:// or \
				 https://."
			),
			Self::NoHost(base) => write!(f, "'{base}' has no host."),
			Self::Port { base, port } => write!(f, "'{port}' in '{base}' isn't a port."),
			Self::Transport { base, detail } => {
				write!(f, "Couldn't read '{base}' as an address: {detail}.")
			},
			Self::NoRoad => {
				write!(
					f,
					"This family's record names no box to dial, and no directory \
					 offered a reach card for one."
				)
			},
		}
	}
}

// ── the family a connection belongs to ──────────────────────────────────

/// **Everything a connection knows about its family**, in one shared cell:
/// the record in force, the reach-card cache opened beside it, and
/// `last_good` — the target that answered most recently, tried first so the
/// normal case stays one hop (`docs/family_client.md`, "Dialing and
/// failover"). The cell is `Arc`'d into [`crate::conn::Config`], so one
/// family can back several connections (the app's chunk and kurji streams)
/// and a repair mid-session is visible to all of them.
///
/// It is deliberately *not* global: the store and the root are handed in,
/// and nothing here dials.
pub struct FamilyCell {
	store: Store,
	root: [u8; 32],
	inner: Mutex<Inner>,
}

struct Inner {
	signed: SignedRecord,
	record: Record,
	cards: ReachCache,
	last_good: Option<Target>,
}

impl std::fmt::Debug for FamilyCell {
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		// `try_lock`: a reader never blocks (or deadlocks against its own
		// guard) just because something is being formatted. The fields are
		// display-only, so a miss is a blank, not a wait.
		let (epoch, boxes, last_good) = match self.inner.try_lock() {
			Ok(inner) => (
				Some(inner.record.epoch),
				Some(inner.record.boxes.len()),
				inner.last_good.clone(),
			),
			Err(_) => (None, None, None),
		};
		f.debug_struct("FamilyCell")
			.field("root", &hex::encode(self.root))
			.field("epoch", &epoch)
			.field("boxes", &boxes)
			.field("last_good", &last_good)
			.finish()
	}
}

impl FamilyCell {
	/// Walks the boot ladder ([`boot`]) and wraps the outcome as a cell.
	pub fn boot(
		store: Store,
		root: &[u8; 32],
		sources: &[Box<dyn RecordSource>],
	) -> Result<Arc<Self>, BootError> {
		let booted = boot(root, &store, sources)?;
		Ok(Self::from_boot(store, booted))
	}

	/// A cell over an outcome a caller already holds — the cached record a
	/// dacru verb boots with no network, a test's fixture, the app's boot.
	pub fn from_boot(store: Store, booted: Boot) -> Arc<Self> {
		let root = booted.record.root;
		let cards = ReachCache::open(store.reach_path(&root), &booted.record);
		Arc::new(Self {
			store,
			root,
			inner: Mutex::new(Inner {
				signed: booted.signed,
				record: booted.record,
				cards,
				last_good: None,
			}),
		})
	}

	pub fn root(&self) -> [u8; 32] { self.root }

	pub fn store(&self) -> &Store { &self.store }

	/// The signed bytes in force, verbatim — what a caller exports or caches.
	pub fn signed(&self) -> SignedRecord { self.mlock().signed.clone() }

	/// The projection in force, a clone: a caller decides against a stable
	/// snapshot, never a record that can move under it mid-decision.
	pub fn record(&self) -> Record { self.mlock().record.clone() }

	pub fn epoch(&self) -> u64 { self.mlock().record.epoch }

	/// The target that answered most recently, if any.
	pub fn last_good(&self) -> Option<Target> { self.mlock().last_good.clone() }

	/// A box answered here (a session opened): remember it, so the next dial
	/// asks it first.
	pub fn answered(&self, target: &Target) {
		self.mlock().last_good = Some(target.clone());
	}

	/// **The dial plan**: `last_good` first, then every box's roads in the
	/// record's own BTreeMap order. Blind and mobile boxes are skipped by
	/// [`reach::roads`]; an address-less box is still offered the roads its
	/// card carries — the relay-only case W7 names — and an `at` that doesn't
	/// parse is skipped, never fatal; a box's cached reach card is offered
	/// only once every one of its seeds is in `failed` — and a seed that
	/// can't be parsed can never be tried, so it counts as spent too — the
	/// seed-then-card rule, applied to targets (`docs/family_client.md`,
	/// "Dialing and failover").
	pub fn plan(&self, failed: &[String]) -> Vec<Target> {
		let inner = self.mlock();
		let mut out = Vec::new();
		if let Some(good) = &inner.last_good {
			push_road(&mut out, failed, &good.base);
		}
		for view in inner.record.boxes.values() {
			for road in reach::roads(&inner.record, &inner.cards, &view.key, failed) {
				push_road(&mut out, failed, &road);
			}
		}
		out
	}

	/// The first road the plan offers, for a caller that needs one target
	/// before anything has answered. `None` when neither the record nor the
	/// cards held name a dialable box — the card door
	/// ([`crate::conn::Config::over`]) asks the directory before that is the
	/// last word, and the app's "nowhere to ask" screen is the sentence that
	/// follows only when the directory has no card either.
	pub fn first_target(&self) -> Option<Target> { self.plan(&[]).into_iter().next() }

	/// **The first-contact repair's one call.** A box answered
	/// `GET /f/<root>`; [`adopt`] verifies it, fences it and writes it down.
	/// On [`Fence::Adopt`] the cell moves with the bytes — the in-memory
	/// record and the card cache, so the next dial uses the new boxes. Every
	/// other verdict leaves the record in force exactly where it was.
	pub fn repair(&self, candidate: &SignedRecord) -> Result<Fence, BootError> {
		let (record, verdict) = adopt(&self.root, &self.store, candidate)?;
		if verdict == Fence::Adopt {
			let mut inner = self.mlock();
			inner.signed = candidate.clone();
			inner.cards = ReachCache::open(self.store.reach_path(&self.root), &record);
			inner.record = record;
		}
		Ok(verdict)
	}

	/// **Ask a directory for the family's reach cards and take what
	/// verifies.** `GET <base>/f/<root>/at`, one card per box, each offered to
	/// the cache under its own rules ([`ReachCache::accept`]): verified and
	/// bounds-checked, refused for a key the record doesn't name, and kept
	/// only when its `secs` is newer than what is held. Returns how many
	/// cards moved the cache.
	///
	/// This is the dead-seed repair's other half — a box whose beacons were
	/// never heard publishes its own card at the directory, and a peer whose
	/// seeds are all spent reads it back here. Nothing here dials: a card
	/// becomes a road only through [`Self::plan`], and [`reach::roads`] still
	/// offers it only once every record seed has failed.
	pub fn take_cards(&self, directory: &Directory) -> usize {
		let mut moved = 0;
		for card in directory.cards(&self.root) {
			match self.accept_card(card) {
				Ok(true) => moved += 1,
				Ok(false) => {},
				Err(err) => debug!("A directory's reach card wasn't taken: {err}"),
			}
		}
		moved
	}

	/// Offers one card to the cache — the seam a beacon would feed too —
	/// verifying it against the record in force before it is held.
	pub fn accept_card(&self, card: SignedReach) -> Result<bool, CardError> {
		let mut inner = self.mlock();
		let Inner { cards, record, .. } = &mut *inner;
		cards.accept(card, record)
	}

	fn mlock(&self) -> std::sync::MutexGuard<'_, Inner> { self.inner.mlock() }
}

/// One road into the plan, unless it was already tried or the list already
/// holds it — and only if it reads as a target at all.
fn push_road(out: &mut Vec<Target>, failed: &[String], road: &str) {
	if failed.iter().any(|f| f == road) || out.iter().any(|t| t.base == road) {
		return;
	}
	if let Ok(target) = Target::parse(road) {
		out.push(target);
	}
}

/// Why a family didn't boot. Kinds, because the app draws a different
/// screen for each; the `Display` is what a person reads.
#[derive(Debug)]
pub enum BootError {
	/// The candidate wasn't this family, or wasn't a record at all.
	Refused(RecordError),
	/// The store couldn't be read or written.
	Store(StoreError),
	/// No source answered and no cache held — the key with no road yet.
	Nowhere {
		/// The sources that did answer, behind the cache.
		behind: Vec<String>,
	},
}

impl std::fmt::Display for BootError {
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		match self {
			Self::Refused(err) => write!(f, "{err}"),
			Self::Store(err) => write!(f, "{err}"),
			Self::Nowhere { .. } => {
				write!(
					f,
					"I have your key but nowhere to ask for it yet. Ask your admin for \
					 the invite link, or the box's address."
				)
			},
		}
	}
}

#[cfg(test)]
mod plan_tests {
	//! F3's pure half: the dial plan's order, its skips, the seed-before-
	//! card rule as targets, and the target parser. No wire, no sleeps.

	use ed25519_dalek::{Signer, SigningKey};

	use super::*;
	use crate::{
		reach::{ReachCard, SignedReach},
		test_env::TmpDir,
	};

	fn pen() -> SigningKey { SigningKey::from_bytes(&rand::random()) }

	fn key_of(pen: &SigningKey) -> [u8; 32] { pen.verifying_key().to_bytes() }

	fn sign(text: &str, root: &SigningKey) -> SignedRecord {
		let mut payload = b"talebox-doc-v1".to_vec();
		payload.extend_from_slice(&(text.len() as u32).to_le_bytes());
		payload.extend_from_slice(text.as_bytes());
		SignedRecord {
			doc: text.to_string(),
			root: key_of(root),
			sig: root.sign(&payload).to_bytes(),
		}
	}

	/// A signed one-epoch record with the given boxes, wrapped as a cell.
	/// A card offered in `cards` is written to `reach.json` first, so the
	/// cell opens with it exactly as a booted cell would.
	fn a_cell(
		tmp: &TmpDir,
		boxes: &[(&str, &SigningKey, &[&str])],
		cards: &[(&SigningKey, &[&str])],
	) -> Arc<FamilyCell> {
		let root = pen();
		let mut body = format!(
			"format = 1\nepoch = 1\nroot = \"ed25519:{}\"\n",
			hex::encode(key_of(&root))
		);
		for (name, box_pen, at) in boxes {
			let at = at
				.iter()
				.map(|addr| format!("\"{addr}\""))
				.collect::<Vec<_>>()
				.join(", ");
			body.push_str(&format!(
				"\n[boxes.{name}]\nkey = \"ed25519:{}\"\nat = [{at}]\nroot = false\n\
				 blind = false\nmobile = false\n",
				hex::encode(key_of(box_pen))
			));
		}
		let signed = sign(&body, &root);
		let record = signed.verify(&key_of(&root)).unwrap();
		let store = Store::open(&**tmp).unwrap();
		if !cards.is_empty() {
			let mut cache = ReachCache::open(store.reach_path(&record.root), &record);
			for (box_pen, at) in cards {
				cache
					.accept(a_card(box_pen, at, 9), &record)
					.expect("the record names the card's box");
			}
		}
		FamilyCell::from_boot(store, Boot {
			signed,
			record,
			origin: BootOrigin::Source("test".into()),
			behind: Vec::new(),
		})
	}

	fn a_card(box_pen: &SigningKey, at: &[&str], secs: u64) -> SignedReach {
		let card = ReachCard {
			key: key_of(box_pen),
			at: at.iter().map(|addr| addr.to_string()).collect(),
			relay: String::new(),
			secs,
		};
		let json = card.to_json().unwrap();
		SignedReach {
			card,
			sig: box_pen
				.sign(&SignedReach::signing_payload(&json))
				.to_bytes(),
		}
	}

	fn roads_of(cell: &FamilyCell, failed: &[String]) -> Vec<String> {
		cell.plan(failed).into_iter().map(|t| t.base).collect()
	}

	#[test]
	fn the_plan_is_record_order_and_last_good_goes_first() {
		let tmp = TmpDir::new("client_family_plan", "order");
		let (anna, bob) = (pen(), pen());
		let cell = a_cell(
			&tmp,
			&[
				("anna", &anna, &["http://anna.example:4000"]),
				("bob", &bob, &["http://bob.example:4000"]),
			],
			&[],
		);
		assert_eq!(roads_of(&cell, &[]), vec![
			"http://anna.example:4000",
			"http://bob.example:4000",
		]);

		// The box that answered is the next dial's first hop.
		cell.answered(&cell.plan(&[])[1]);
		assert_eq!(roads_of(&cell, &[]), vec![
			"http://bob.example:4000",
			"http://anna.example:4000",
		]);

		// A road already tried this cycle is not offered again, last_good or
		// not; when every road is in `failed`, the plan is empty — the
		// caller's all-dead backoff, not a hot loop.
		let tried = vec![
			"http://bob.example:4000".to_string(),
			"http://anna.example:4000".to_string(),
		];
		assert!(cell.plan(&tried).is_empty());
	}

	#[test]
	fn an_unparseable_at_is_skipped_never_fatal() {
		let tmp = TmpDir::new("client_family_plan", "skip");
		let anna = pen();
		let cell = a_cell(
			&tmp,
			&[("anna", &anna, &[
				"north.example:4000",
				"http://good.example:4000",
				"ftp://x",
			])],
			&[],
		);
		let plan = cell.plan(&[]);
		assert_eq!(
			plan.len(),
			1,
			"the scheme-less and the ftp road are skipped"
		);
		assert_eq!(plan[0].host, "good.example");
		assert_eq!(plan[0].port, 4000);
		assert!(!plan[0].tls);
	}

	#[test]
	fn a_card_is_offered_only_after_every_seed_failed() {
		let tmp = TmpDir::new("client_family_plan", "card");
		let anna = pen();
		let cell = a_cell(&tmp, &[("anna", &anna, &["http://seed.example:4000"])], &[
			(&anna, &["http://card.example:5000"]),
		]);
		assert_eq!(roads_of(&cell, &[]), vec!["http://seed.example:4000"]);
		let spent = vec!["http://seed.example:4000".to_string()];
		assert_eq!(roads_of(&cell, &spent), vec!["http://card.example:5000"]);
	}

	#[test]
	fn a_target_parses_the_authority_and_keeps_the_base_verbatim() {
		let t = Target::parse("https://chunk.talebox.dev").unwrap();
		assert_eq!(
			(t.tls, t.host.as_str(), t.port),
			(true, "chunk.talebox.dev", 443)
		);
		assert_eq!(t.path(), "/");

		// A WireGuard address, typed once on first run — and a base with a
		// path, which the dial ignores and the record fetch keeps.
		let t = Target::parse("http://10.0.0.2:8080/").unwrap();
		assert_eq!((t.tls, t.host.as_str(), t.port), (false, "10.0.0.2", 8080));
		let t = Target::parse("https://host.example:8443/behind/a/path").unwrap();
		assert_eq!((t.host.as_str(), t.port), ("host.example", 8443));
		assert_eq!(t.path(), "/behind/a/path");
		assert_eq!(t.base, "https://host.example:8443/behind/a/path");

		let t = Target::parse("https://[::1]").unwrap();
		assert_eq!((t.tls, t.host.as_str(), t.port), (true, "::1", 443));
		assert!(Target::parse("chunk.talebox.dev").is_err(), "no scheme");
		assert!(Target::parse("https://host:nope").is_err(), "bad port");
		assert!(Target::parse("https://").is_err(), "no host");
		assert!(
			Target::parse("ftp://host").is_err(),
			"not a dialable scheme"
		);
	}
}
