//! **The joiner's half of the join ceremony**, as a client.
//!
//! A box joining an existing household is in the one situation nothing else
//! in this module can serve: it has no record, so it cannot dial the wire
//! ([`super::handshake`] wants a record on both sides), and it has no
//! account, so it cannot authenticate to anything. Its whole conversation
//! is three unauthenticated HTTP calls at whatever front door the invite
//! carried:
//!
//! | call | asks |
//! |---|---|
//! | `POST /auth/fed/join` | *redeem this secret and book me* |
//! | `GET /auth/fed/doc` | *is there a record that enrols me yet?* |
//! | `GET /auth/fed/joins/{id}` | *is my booking still on the approver's screen?* |
//!
//! It lives beside the transport rather than beside the terminal ceremony
//! that drives it, because it talks to `auth::ends::fed`'s doors and hands
//! over to [`super::transport`] the moment the doc lands \u2014 the same
//! conversation, one leg earlier. [`crate::first_boot`] keeps the prompts
//! and the printing; everything here is a function of an address and a
//! reply, which is why it is unit-testable with no pty and no box.
//!
//! ## Why the third door exists
//!
//! `/fed/doc` cannot tell **"no"** from **"not yet"**: a declined join and
//! an admin who hasn't clicked are the same 404. So the loop also watches
//! its own booking. Still there \u2192 keep waiting. Gone \u2192 look at the doc one
//! last time (approval signs the doc *before* it deletes the join, so that
//! ordering is what makes this race-free) and, if we are still not in it,
//! that is a decline and the box stops instead of waiting out a timeout on
//! an answer it already has.
//!
//! ## Prefixes are load-bearing
//!
//! The invite's address is a **front door**, and every front door \u2014 nginx's
//! and [`crate::web`]'s alike \u2014 exposes auth only under its own prefix.
//! `/fed/join` is where auth mounts the handler; `/auth/fed/join` is what a
//! joiner types. The ceremony once shipped dialing the second-to-last of
//! those, which is a 404 the poll loop read as "not approved yet" \u2014
//! `tests/dialed.toml` is the registry that keeps the two ends agreeing,
//! and it names this file as the caller.

use std::{
	path::{Path, PathBuf},
	time::{Duration, Instant},
};

use common::federation::{Doc, Fed, SignedDoc};
use log::debug;
use pool::{K_ROOT_PUB, Pool, PoolError, PoolResult, seal::write_key32};
use serde::{Deserialize, Serialize};

use crate::blob::Http;

/// The two doors the ceremony knocks on at the invite's address, and the
/// third that makes a decline audible.
///
/// Named constants so `tests/dialed.toml` has something to check against a
/// literal somebody could otherwise quietly shorten.
const JOIN_PATH: &str = "/auth/fed/join";
const DOC_PATH: &str = "/auth/fed/doc";
/// `GET /auth/fed/joins/{id}` — *"is my booking still on the screen?"*.
const JOIN_STATUS_PATH: &str = "/auth/fed/joins/";

// ── what a human pastes, and what a reboot reads ───────────────────────

/// The pasteable invite. The record's words are `{root, secret, at?}` — the
/// family's root key, a one-time secret, and at most one address to call.
/// The id and the offered tier still ride along when the admin screen writes
/// them: the id is how the root box finds the link to burn, and the tier is
/// what the approval screen promised. Both are optional, because the three
/// the record names are the whole of what a box must be handed.
#[derive(Debug, Deserialize)]
pub struct Invite {
	/// `http(s)://host:port` — the root box's front door, when the invite
	/// offers one. `at` is the record's word for it and `addr` is the
	/// spelling the admin screen writes today; both parse. A blob that names
	/// neither parses too — and is refused where a door is actually needed
	/// ([`post_join`]), never at the paste.
	#[serde(default, alias = "at")]
	pub addr: String,
	/// The root public key, hex. The joining box pins this and refuses every
	/// record that isn't signed by it.
	pub root: String,
	/// The invite id (a proquint), when the blob carries one. It is how the
	/// root box finds the link to burn; a blob without one is redeemed by
	/// its secret alone, and simply has no booking to poll for a decline
	/// ([`Pending::id`] is empty then).
	#[serde(default)]
	pub id: String,
	/// The one-time secret. Burned at redemption, never stored raw.
	pub secret: String,
	/// The tier the invite offers. Informational here: the record's tier
	/// comes from the grant the root box keeps behind the secret.
	#[serde(default)]
	pub tier: String,
}

impl Invite {
	/// The door to call, when the blob names one.
	pub fn door(&self) -> Option<&str> {
		let addr = self.addr.trim();
		(!addr.is_empty()).then_some(addr)
	}

	/// Parses what the human pasted, refusing with the *shape* it wanted.
	///
	/// The failure a family actually hits is pasting the fingerprint instead
	/// of the blob, or a copy that lost its tail — so the message names the
	/// thing to copy rather than the serde error alone.
	pub fn parse(text: &str) -> PoolResult<Self> {
		serde_json::from_str(text.trim()).map_err(|e| {
			PoolError::Refused(format!(
				"That isn't a valid invite: {e}.\n\
				 The invite is the JSON blob from the root box's admin screen — \
				 the one the QR encodes and the Copy button writes."
			))
		})
	}
}

/// What `join.pending` holds between runs: the root box's address, the root
/// fingerprint to verify the doc against, and the id of the booking we are
/// waiting on. Written when the join is posted, deleted when the doc lands.
#[derive(Debug, Serialize, Deserialize)]
pub struct Pending {
	pub addr: String,
	pub root: String,
	/// The invite id, which *is* the join id — [`JOIN_STATUS_PATH`] is how a
	/// resumed poll tells a decline from an admin who hasn't clicked yet.
	///
	/// `default` because a `join.pending` written by an older binary has no
	/// id, and losing the resume would be a worse regression than losing the
	/// decline signal on one upgrade.
	#[serde(default)]
	pub id: String,
}

/// The file that marks a join in progress. Its presence at the top of
/// [`crate::first_boot::run`] means "don't ask the question again — resume
/// polling."
pub fn pending_file(data_dir: &Path) -> PathBuf { data_dir.join("join.pending") }

impl Pending {
	pub fn write(&self, data_dir: &Path) -> PoolResult<()> {
		// A pending file with no address can never resume: [`look_for_doc`]
		// would knock on `""` until the timeout. Refused before it is
		// written, so an invite with no door leaves no half-state behind to
		// poll from.
		if self.addr.trim().is_empty() {
			return Err(no_door());
		}
		std::fs::write(
			pending_file(data_dir),
			serde_json::to_vec(self).map_err(|e| PoolError::Io(e.to_string()))?,
		)
		.map_err(|e| PoolError::Io(e.to_string()))
	}

	/// Reads the state a previous run left. The refusal names the file: a box
	/// that dies on this one is already unattended, so an anonymous parse
	/// error is the worst thing it could say.
	pub fn read(data_dir: &Path) -> PoolResult<Self> {
		let raw =
			std::fs::read(pending_file(data_dir)).map_err(|e| PoolError::Io(e.to_string()))?;
		serde_json::from_slice(&raw)
			.map_err(|e| PoolError::Format(format!("join.pending: {e}")))
	}

	pub fn clear(data_dir: &Path) { let _ = std::fs::remove_file(pending_file(data_dir)); }
}

/// Decodes the root fingerprint from the invite — 32 bytes of hex.
pub fn decode_root(hex_str: &str) -> PoolResult<[u8; 32]> {
	let mut out = [0u8; 32];
	hex::decode_to_slice(hex_str.trim(), &mut out).map_err(|_| {
		PoolError::Refused(format!(
			"The invite's 'root' isn't 32 bytes of hex: '{}'.\n\
			 It should be 64 hex characters — the family's root public key fingerprint.",
			hex_str
		))
	})?;
	Ok(out)
}

/// Writes `root.pub` so the fed layer can verify the record when it arrives.
///
/// The joining box does **not** mint `root.k` — only the root-tier box holds
/// the pen. Pinning the public half is the whole of the trust decision this
/// ceremony makes, and it is made before anything is posted.
pub fn pin_root(root: &[u8; 32]) -> PoolResult<()> {
	let path = PathBuf::from(crate::first_boot::env_or("K_ROOT_PUB", K_ROOT_PUB.as_str()));
	write_key32(&path, root)
}

// ── the three calls ────────────────────────────────────────────────────

/// `POST /auth/fed/join`: present the secret, this box's own key, the word
/// this box lives under, and where to dial it back.
///
/// The secret burns here; the box key is public and never travels again.
/// `addrs` is what this box knows about its own door
/// ([`crate::first_boot::my_addrs`]); it lands in the entry the approval
/// signs, so the root box can dial this one. Empty is legitimate — a
/// phone-shaped box behind NAT — since a box nobody can dial still dials
/// the root, and one address between the two is all a wire needs.
///
/// The household is this box's own word ([`my_household`]): the invite's
/// suggestion is a seed, and the approval signs what the box says.
pub fn post_join(invite: &Invite, pool: &Pool, addrs: &[String]) -> PoolResult<()> {
	let Some(addr) = invite.door() else {
		return Err(no_door());
	};
	let node_pk = pool.node_public();
	let household = my_household(std::env::var("POOL_HOUSEHOLD").ok().as_deref(), &node_pk);
	let body = join_body(invite, &node_pk, addrs, &household);
	let (status, body) =
		request(addr, "POST", JOIN_PATH, Some(body.to_string().into_bytes()))
			.map_err(|e| PoolError::Refused(format!("{e} — is the root box running?")))?;
	if status != 200 {
		let why = String::from_utf8_lossy(&body);
		return Err(PoolError::Refused(format!(
			"The root box refused the join (HTTP {status}): {why}\n\
			 Check that the invite is fresh and the address is right."
		)));
	}
	Ok(())
}

/// The join as posted — what `auth`'s `JoinRequest` reads. Its own function
/// so the shape has a test without a box to post to: this used to send
/// `addrs: []` whatever the box knew, which left the joiner's entry
/// address-less in every record an approval ever signed (FED-11).
///
/// `at` is the record's word, and `addrs` is the same list under the
/// spelling a root box of an older generation reads — carried beside it so
/// a fresh box can still join one whose binary predates the rename. The id
/// is left out when the paste didn't carry one, which is the shape the
/// record's invite names; the root box finds the link by its secret then.
pub fn join_body(
	invite: &Invite,
	node_pk: &[u8; 32],
	addrs: &[String],
	household: &str,
) -> serde_json::Value {
	let mut body = serde_json::json!({
		"secret": invite.secret,
		"node_pk": hex::encode(node_pk),
		"at": addrs,
		"addrs": addrs,
		"household": household,
	});
	if !invite.id.trim().is_empty() {
		body["id"] = serde_json::Value::String(invite.id.trim().to_owned());
	}
	body
}

/// **The word this box says about where it lives.**
///
/// `POOL_HOUSEHOLD` is the box's own configuration and wins when it says
/// anything. A box that says nothing is its own household — the record's
/// rule — so the fallback is the name this box's key derives, never a shared
/// word like `home` that would fuse two strangers into one fire.
///
/// The invite's suggested household is the admin's; this is the box's, and
/// the approval signs this one. A pure function of the configured word and
/// the key, so both halves are a test without an env var.
pub fn my_household(configured: Option<&str>, node_pk: &[u8; 32]) -> String {
	let configured = configured.unwrap_or_default().trim();
	if configured.is_empty() {
		Doc::node_name(node_pk)
	} else {
		configured.to_owned()
	}
}

/// The refusal an invite without an address earns where a door is needed.
///
/// `at` is optional in the record's words, and a box with nothing to call
/// cannot post a join: nothing is built to find a family by its root key yet
/// (`docs/family.md`'s directory is not built). Said once, here, so the
/// paste-time and post-time refusals stay one sentence.
fn no_door() -> PoolError {
	PoolError::Refused(
		"This invite doesn't say where to call \u{2014} ask the admin to mint one from \
		 the root box's own door."
			.into(),
	)
}

/// What the doc said about us, once it says anything at all.
pub struct Enrolled {
	pub name: String,
	pub tier: String,
	pub household: String,
	pub epoch: u64,
}

/// One look at `GET /fed/doc`. `Some` once the doc enrols this box **and has
/// been accepted**; `None` for every answer that means *"not yet"*.
///
/// Its own function because [`wait_for_doc`] asks twice: once per tick, and
/// once more the moment the booking disappears.
pub fn look_for_doc(
	addr: &str,
	root: &[u8; 32],
	pool: &Pool,
	data_dir: &Path,
) -> PoolResult<Option<Enrolled>> {
	let me = pool.node_public();
	match request(addr, "GET", DOC_PATH, None) {
		Ok((200, body)) => {
			let signed: SignedDoc = serde_json::from_slice(&body)
				.map_err(|e| PoolError::Format(format!("the record from the root box: {e}")))?;
			let doc = signed.verify(root).map_err(|e| {
				PoolError::Refused(format!(
					"The record from the root box doesn't verify against the pinned \
					 root key: {e}.\n\
					 Either the invite's root fingerprint is wrong, or the root box \
					 is serving a stranger's record."
				))
			})?;
			let Some((name, entry)) = doc.node_by_key(&me) else {
				// The doc is real but doesn't enroll us yet — the admin hasn't
				// clicked approve.
				return Ok(None);
			};
			// Accept the doc — the one door a doc comes in through, whether from
			// the wire, the CLI, or here.
			let fed = Fed::open(pool.root(), *root)?;
			fed.accept(&signed)?;
			Pending::clear(data_dir);
			Ok(Some(Enrolled {
				name: name.to_owned(),
				tier: entry.tier().as_str().to_owned(),
				household: entry.household.clone(),
				epoch: doc.epoch,
			}))
		},
		// No doc yet, or the box isn't in any doc.
		Ok((404, _)) => Ok(None),
		Ok((status, body)) => {
			let why = String::from_utf8_lossy(&body);
			Err(PoolError::Refused(format!(
				"The root box answered HTTP {status} for /fed/doc: {why}"
			)))
		},
		Err(e) => {
			// Network errors are transient — the root box might be rebooting.
			// Keep polling rather than aborting on the first failure.
			debug!("poll /fed/doc: {e}");
			Ok(None)
		},
	}
}

/// Whether our own booking is still on the approver's screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Booking {
	/// `200` — booked, nobody has clicked either button.
	Waiting,
	/// `404` — the admin acted. Which way is [`look_for_doc`]'s answer.
	Gone,
	/// Anything else: the root box unreachable or unhappy, which is not a
	/// human saying no. The caller keeps polling; the timeout is the backstop.
	Unclear,
}

/// `GET /auth/fed/joins/{id}`.
pub fn booking(addr: &str, join_id: &str) -> Booking {
	let path = format!("{JOIN_STATUS_PATH}{join_id}");
	match request(addr, "GET", &path, None) {
		Ok((200, _)) => Booking::Waiting,
		Ok((404, _)) => Booking::Gone,
		Ok((status, _)) => {
			debug!("poll {path}: HTTP {status}");
			Booking::Unclear
		},
		Err(e) => {
			debug!("poll {path}: {e}");
			Booking::Unclear
		},
	}
}

// ── the loop ───────────────────────────────────────────────────────────

/// How long [`wait_for_doc`] waits between knocks. Five seconds for a human:
/// an approval is a click somebody makes when they get to it, and a box that
/// hammered the root box for hours would be rude for no gain.
///
/// `TALEBOX_JOIN_POLL_MS` moves it, and only the test harness does — at the
/// shipped cadence a joiner suite spends its whole runtime asleep between
/// knocks, and a genuinely hung ceremony takes minutes to read red instead of
/// seconds. The knob is the interval, not a mode: the loop it drives is the
/// one that ships.
pub fn poll_interval() -> Duration {
	Duration::from_millis(
		std::env::var("TALEBOX_JOIN_POLL_MS")
			.ok()
			.and_then(|v| v.parse().ok())
			.filter(|ms| *ms > 0)
			.unwrap_or(5000),
	)
}

/// How long an unattended box waits for a human before telling them to
/// re-run. `TALEBOX_JOIN_TIMEOUT_SECS`, documented in
/// `docs/talebox_recovery.md` because an env var only a test knows about is
/// an env var that gets renamed.
pub fn poll_timeout() -> Duration {
	Duration::from_secs(
		std::env::var("TALEBOX_JOIN_TIMEOUT_SECS")
			.ok()
			.and_then(|v| v.parse().ok())
			.unwrap_or(300),
	)
}

/// How the wait ended. Three outcomes, and the caller prints all three —
/// which is the point of returning them instead of printing here.
pub enum Waited {
	/// The admin approved, the doc verified, and it is now in force.
	Enrolled(Enrolled),
	/// The admin said no. Bounded, named, and not something to wait through.
	Declined,
	/// Nobody clicked. `join.pending` is still on disk, so a re-run resumes.
	TimedOut(Duration),
}

/// Polls until the doc enrols this box — or until the admin's *no* arrives.
///
/// `tick` is called once per knock, so the caller can show a human that
/// something is still happening without this function owning a terminal.
pub fn wait_for_doc(
	addr: &str,
	root: &[u8; 32],
	join_id: &str,
	pool: &Pool,
	data_dir: &Path,
	tick: &mut dyn FnMut(),
) -> PoolResult<Waited> {
	let timeout = poll_timeout();
	let started = Instant::now();

	loop {
		if started.elapsed() >= timeout {
			return Ok(Waited::TimedOut(timeout));
		}

		if let Some(enrolled) = look_for_doc(addr, root, pool, data_dir)? {
			return Ok(Waited::Enrolled(enrolled));
		}

		// The doc doesn't enrol us. Is that "not yet", or "no"? Only our own
		// booking knows. An id we never recorded (a `join.pending` from an older
		// binary) skips the question rather than guessing an answer.
		if !join_id.is_empty() && booking(addr, join_id) == Booking::Gone {
			// Approval signs the doc *before* deleting the join, so one more look
			// is what makes "gone" mean *declined* and nothing else.
			if let Some(enrolled) = look_for_doc(addr, root, pool, data_dir)? {
				return Ok(Waited::Enrolled(enrolled));
			}
			Pending::clear(data_dir);
			return Ok(Waited::Declined);
		}

		tick();
		std::thread::sleep(poll_interval());
	}
}

/// One unauthenticated request at a front door.
///
/// [`Http`] rather than a fourth hand-rolled TCP-or-TLS-then-hyper exchange
/// (after `blob.rs`, `fed/transport.rs` and `doc.rs`). [`Http::block_on`]
/// also solves a problem a fresh current-thread runtime does not: this runs
/// before tokio exists on a normal boot, but `escrow open`'s and the tests'
/// paths reach it from *inside* a runtime, where building a nested one is a
/// panic.
fn request(
	addr: &str,
	method: &str,
	path: &str,
	body: Option<Vec<u8>>,
) -> Result<(u16, Vec<u8>), String> {
	// No `Authorization`: every door here is public, because the box
	// presenting the secret has no account yet.
	Http::block_on(Http::fetch(
		addr,
		method,
		path,
		None,
		body.unwrap_or_default(),
	))
	.map_err(|err| err.to_string())?
	.map(|(status, bytes)| (status.as_u16(), bytes))
}

#[cfg(test)]
mod tests;
