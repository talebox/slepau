//! The first-boot gate: turn "here is a binary" into "here is a working
//! box," with a human in the loop only where a human must be.
//!
//! The contract, from the launch UX discussion: if everything is already
//! in place, boot continues with no ceremony. If anything is missing, it
//! is generated or explained, and the human is asked only when a step
//! genuinely needs them — which is exactly once, for the recovery
//! passphrase.
//!
//! | step | missing? | what happens |
//! |---|---|---|
//! | config (ports, paths) | env unset | defaulted in-process, printed |
//! | PASETO keys | files absent | minted by `auth::keys::generate` |
//! | pool keys | files absent | minted by `Pool::open_at` (auto) |
//! | family root key | file absent | minted by `RootKey::load_or_mint` |
//! | the placement doc | absent from the pool | epoch 1, this node, root tier — signed and printed |
//! | the front door | — | nothing to install: the binary routes itself (`crate::web`); the URL is printed |
//! | escrow (object #0) | absent from the pool | the ceremony: passphrase generated, printed once, human confirms |
//!
//! Federation's *join* ceremony runs inline: a box joining an existing
//! household mints its node key, pins the root fingerprint from the invite,
//! POSTs to the root box's `/fed/join`, and polls `GET /fed/doc` until the
//! admin's click signs epoch+1 — all inside [`run`], no second command. The
//! doc arrives over HTTP rather than the wire because the wire's handshake
//! requires a doc on both sides, and the joiner has none until that click
//! lands. Recovery-kit restore (a lost household) is the third path, and it
//! *does* use the exit hatch — see [`run`].

use std::{
	io::{self, BufRead, Write},
	path::{Path, PathBuf},
	time::Duration,
};

use common::{
	federation::{Fed, SignedDoc},
	utils::{K_PRIVATE, K_PUBLIC, K_SECRET},
};
use log::debug;
use pool::{
	escrow::{escrow_seal_with, Kdf, Secrets, DICEWARE_WORDS},
	seal::write_key32,
	Pool, PoolError, PoolResult, K_FAMILY, K_NODE, K_RELEASE, K_RELEASE_PUB, K_ROOT,
	K_ROOT_PUB, POOL_HOUSEHOLD,
};
use serde::{Deserialize, Serialize};

use crate::{blob::Http, doc::Bootstrapped};

/// The ports and paths a fresh box uses when nothing is configured. These
/// are the same ones `config/talebox/*.toml` ships; first-boot sets them
/// in-process so a binary with no env file still comes up distinct.
const DEFAULT_PORTS: &[(&str, &str)] = &[
	("AUTH_SOCKET", "127.0.0.1:4001"),
	("CHUNK_SOCKET", "127.0.0.1:4002"),
	("MEDIA_SOCKET", "127.0.0.1:4003"),
	("VREJI_SOCKET", "127.0.0.1:4004"),
	// The front door: the one socket a browser talks to, so the one that
	// listens beyond loopback. The services stay behind it.
	("TALEBOX_WEB_SOCKET", "0.0.0.0:4000"),
];

/// Run the gate. Returns `Ok(())` when the box is ready to boot — keys
/// present, pool open, the front door announced, and either a placement doc
/// in force or a recovery kit sealed.
///
/// Returns `Err` only for a failure that means boot is impossible (a key
/// mint failed, the pool won't open, the human declined the ceremony). A
/// declined ceremony is a hard stop: a box with no recovery path is a
/// footgun, and pretending otherwise is the wrong default.
pub fn run() -> PoolResult<()> {
	// A box that's already been set up (or a test that sets up its own
	// keys/pool) sets TALEBOX_FIRST_BOOT=0 to skip this gate entirely.
	if matches!(
		std::env::var("TALEBOX_FIRST_BOOT").as_deref(),
		Ok("0" | "off" | "skip" | "false" | "no")
	) {
		return Ok(());
	}

	let data_dir = data_dir();
	std::fs::create_dir_all(&data_dir).ok();

	println!();
	println!("┌─ Talebox first boot ──────────────────────────────────────");
	println!("│ Data dir: {}", data_dir.display());

	// A box that started a join on a previous run but hasn't received the doc
	// yet (the admin hadn't approved, or the box rebooted before the doc
	// landed). Resume polling rather than re-asking the question.
	if join_pending_file(&data_dir).is_file() {
		default_config(&data_dir);
		ensure_paseto_keys()?;
		let pool = ensure_pool()?;
		println!("│ Resuming a join started on a previous run.");
		resume_join(&data_dir, &pool)?;
		announce_front_door();
		println!("└─────────────────────────────────────────────────────────");
		println!();
		return Ok(());
	}

	// A fresh box is one of three things: a new household (mint keys, seal a
	// recovery kit), a new node joining an existing household (paste an
	// invite, poll for the doc), or a household restored from a recovery kit
	// (the household was lost — the exit hatch handles that one, not here).
	let path = if is_fresh_box(&data_dir) && !is_tty() {
		// Non-interactive: can't ask, so assume new household (the path
		// that needs no input beyond the ceremony).
		BootPath::NewHousehold
	} else if is_fresh_box(&data_dir) {
		println!("│");
		println!("│ Is this a new household, or are you joining an existing one?");
		println!("│   1) New household (mint fresh keys + a recovery kit)");
		println!("│   2) Join an existing household (you have an invite link)");
		println!("│   3) Restore from a recovery kit (the household was lost)");
		print!("│ Type 1, 2, or 3: ");
		io::stdout().flush().ok();
		let line = io::stdin().lock().lines().next();
		match line {
			Some(Ok(s)) if s.trim() == "2" => BootPath::JoinExisting,
			Some(Ok(s)) if s.trim() == "3" => BootPath::RestoreFromKit,
			_ => {
				println!("│ New household it is.");
				BootPath::NewHousehold
			},
		}
	} else {
		BootPath::AlreadySetup
	};

	if matches!(path, BootPath::RestoreFromKit) {
		println!("│");
		println!("│ Restore an existing household with the exit hatch:");
		println!(
			"│   1. talebox escrow open --kit <family.tale> --out {}",
			data_dir.display()
		);
		println!("│      (opens the kit's keyring with the recovery passphrase)");
		println!("│   2. talebox import --kit <family.tale>");
		println!("│      (restores the pool's heads onto this box)");
		println!("│   3. Re-run talebox to boot.");
		println!("│ See docs/talebox_recovery.md for the full ceremony.");
		println!("└────────────────────────────────────────────────────");
		return Err(PoolError::Refused(
			"Restore ceremony — open the kit, then re-run.".into(),
		));
	}

	default_config(&data_dir);
	ensure_paseto_keys()?;
	let pool = ensure_pool()?;

	match path {
		BootPath::JoinExisting => {
			join_ceremony(&data_dir, &pool)?;
			announce_front_door();
			println!("└─────────────────────────────────────────────────────");
			println!();
			Ok(())
		},
		BootPath::NewHousehold | BootPath::AlreadySetup => {
			ensure_doc(&pool)?;
			announce_front_door();
			ensure_escrow(&pool)?;
			println!("└─────────────────────────────────────────────────────");
			println!();
			Ok(())
		},
		// Unreachable: RestoreFromKit returns early above, and PendingJoin
		// is handled before the fresh-box question.
		BootPath::RestoreFromKit | BootPath::PendingJoin => unreachable!(),
	}
}

/// The three first-boot paths plus the two a re-run can land on.
///
/// `PendingJoin` is never chosen here — it's detected at the top of [`run`]
/// and resumes inline — but it's part of the enum so the match is exhaustive
/// and the unreachable arm says *why* it's unreachable rather than silently
/// omitting a case.
enum BootPath {
	NewHousehold,
	JoinExisting,
	RestoreFromKit,
	PendingJoin,
	AlreadySetup,
}

/// The pasteable invite: what `NodeInviteLink.svelte` puts in the QR code and
/// the copy button. Four fields — where to call, who to trust, the secret,
/// and the tier being offered. Everything the joining box needs to verify the
/// first document it ever sees, and nothing it could learn later.
#[derive(Deserialize)]
struct Invite {
	/// `http(s)://host:port` — the root box's front door.
	addr: String,
	/// The root public key, hex. The joining box pins this and refuses every
	/// doc that isn't signed by it.
	root: String,
	/// The invite id (a proquint) and its one-time secret.
	id: String,
	secret: String,
	#[serde(default)]
	tier: String,
}

/// What `join.pending` holds between runs: the root box's address, the root
/// fingerprint to verify the doc against, and the id of the booking we are
/// waiting on. Written when the join is posted, deleted when the doc lands.
#[derive(Serialize, Deserialize)]
struct JoinPending {
	addr: String,
	root: String,
	/// The invite id, which *is* the join id — [`JOIN_STATUS_PATH`] is how a
	/// resumed poll tells a decline from an admin who hasn't clicked yet.
	///
	/// `default` because a `join.pending` written by an older binary has no
	/// id, and losing the resume would be a worse regression than losing the
	/// decline signal on one upgrade.
	#[serde(default)]
	id: String,
}

/// The file that marks a join in progress. Its presence at the top of [`run`]
/// means "don't ask the question again — resume polling."
fn join_pending_file(data_dir: &Path) -> PathBuf { data_dir.join("join.pending") }

/// The two doors this ceremony knocks on, at the address the invite carried.
///
/// Prefixed, because that address is a front door and a front door reaches a
/// slepau only under its own name — nginx writes `location /auth/` and the
/// binary's own table strips `/auth` before proxying. Named constants so the
/// registry in `tests/dialed.toml` has something to check against a literal
/// somebody could otherwise quietly shorten.
const JOIN_PATH: &str = "/auth/fed/join";
const DOC_PATH: &str = "/auth/fed/doc";
/// `GET /auth/fed/joins/{id}` — *"is my booking still on the screen?"*. The
/// third door, and the only one that makes a decline audible: see
/// [`poll_for_doc`].
const JOIN_STATUS_PATH: &str = "/auth/fed/joins/";

/// How long [`poll_for_doc`] waits between knocks. Five seconds for a human:
/// an approval is a click somebody makes when they get to it, and a box that
/// hammered the root box for hours would be rude for no gain.
///
/// `TALEBOX_JOIN_POLL_MS` moves it, and only the test harness does — at the
/// shipped cadence a joiner suite spends its whole runtime asleep between
/// knocks, and a genuinely hung ceremony takes minutes to read red instead of
/// seconds. The knob is the interval, not a mode: the loop it drives is the
/// one that ships.
fn join_poll_interval() -> Duration {
	Duration::from_millis(
		std::env::var("TALEBOX_JOIN_POLL_MS")
			.ok()
			.and_then(|v| v.parse().ok())
			.filter(|ms| *ms > 0)
			.unwrap_or(5000),
	)
}

/// **The join ceremony, inline.** Mints nothing the pool hasn't already
/// minted; writes `root.pub` from the invite; POSTs `/fed/join`; polls
/// `GET /fed/doc` until the admin's click signs epoch+1 and the doc enrolls
/// this box; accepts it. No second command, no exit hatch.
///
/// Skips [`ensure_doc`] (which would bootstrap a federation-of-one — wrong
/// for a joiner) and [`ensure_escrow`] (a joining box isn't the root; the
/// family's escrow object #0 replicates via the pool once enrolled).
fn join_ceremony(data_dir: &Path, pool: &Pool) -> PoolResult<()> {
	println!("│");
	println!("│ ── Join ceremony ─────────────────────────────────────");
	println!("│ Paste the invite link from the root box's admin screen.");
	println!("│   (the JSON blob: {{\"addr\":\"http://...\",\"root\":\"...\",");
	println!("│    \"id\":\"...\",\"secret\":\"...\",\"tier\":\"...\"}})");
	print!("│ Invite: ");
	io::stdout().flush().ok();

	let line = io::stdin().lock().lines().next();
	let text = match line {
		Some(Ok(s)) => s.trim().to_string(),
		_ => {
			return Err(PoolError::Refused(
				"No invite pasted — re-run and paste the link from the root box.".into(),
			))
		},
	};
	let invite: Invite = serde_json::from_str(&text).map_err(|e| {
		PoolError::Refused(format!(
			"That isn't a valid invite: {e}.\n\
			 The invite is the JSON blob from the root box's admin screen — \
			 the one the QR encodes and the Copy button writes."
		))
	})?;

	// Pin the root: write root.pub so the fed layer can verify the doc when
	// it arrives. The joining box does NOT mint root.k — only the root-tier
	// box holds the pen.
	let root_bytes = decode_root(&invite.root)?;
	let root_pub_path = PathBuf::from(env_or("K_ROOT_PUB", K_ROOT_PUB.as_str()));
	write_key32(&root_pub_path, &root_bytes)?;
	println!(
		"│ Root key: pinned ({})",
		&invite.root.get(..8).unwrap_or(&invite.root)
	);

	// Save the join state so a reboot or a timeout doesn't lose the
	// address to poll.
	let pending = JoinPending {
		addr: invite.addr.clone(),
		root: invite.root.clone(),
		id: invite.id.clone(),
	};
	std::fs::write(
		join_pending_file(data_dir),
		serde_json::to_vec(&pending).map_err(|e| PoolError::Io(e.to_string()))?,
	)
	.map_err(|e| PoolError::Io(e.to_string()))?;

	// POST /fed/join: present the secret and this box's node key. The secret
	// burns here; the node key is public and never travels again.
	let node_pk = hex::encode(pool.node_public());
	println!("│ Posting join to {} …", invite.addr);
	let join_body = serde_json::json!({
		"id": invite.id,
		"secret": invite.secret,
		"node_pk": node_pk,
		"addrs": [],
	});
	// `/auth/fed/join`, not `/fed/join`. The invite's address is a *front door*,
	// and every front door — nginx's and the binary's own — exposes auth only
	// under its own prefix. The bare form is a filesystem lookup under the dist:
	// a 404 that this ceremony's poll loop reads as "not approved yet".
	// `tests/dialed.toml` is the registry that keeps the two ends agreeing.
	let (status, body) = http_request(
		&invite.addr,
		"POST",
		JOIN_PATH,
		Some(join_body.to_string().into_bytes()),
	)
	.map_err(|e| PoolError::Refused(format!("{} — is the root box running?", e)))?;
	if status != 200 {
		let why = String::from_utf8_lossy(&body);
		return Err(PoolError::Refused(format!(
			"The root box refused the join (HTTP {status}): {why}\n\
			 Check that the invite is fresh and the address is right."
		)));
	}
	println!("│ Booked. An admin on the root box needs to approve this node.");
	println!("│   (the approval screen is under Federation in auth's admin)");

	// Poll for the doc. The admin's click signs epoch+1; the doc appears on
	// GET /fed/doc the moment after.
	poll_for_doc(&invite.addr, &root_bytes, &invite.id, pool, data_dir)?;
	Ok(())
}

/// Resume a join started on a previous run: read the pending state and poll.
fn resume_join(data_dir: &Path, pool: &Pool) -> PoolResult<()> {
	let pending: JoinPending = serde_json::from_slice(
		&std::fs::read(join_pending_file(data_dir))
			.map_err(|e| PoolError::Io(e.to_string()))?,
	)
	.map_err(|e| PoolError::Format(format!("join.pending: {e}")))?;
	let root_bytes = decode_root(&pending.root)?;
	println!("│ Polling {} for the placement doc …", pending.addr);
	poll_for_doc(&pending.addr, &root_bytes, &pending.id, pool, data_dir)?;
	Ok(())
}

/// One look at `GET /fed/doc`. `true` once the doc enrolls this box and has
/// been accepted; `false` for every answer that means *"not yet"*.
///
/// Its own function because [`poll_for_doc`] asks twice: once per tick, and
/// once more the moment the booking disappears — approval signs the doc
/// *before* deleting the join (`auth/src/ends/fed.rs`'s `post_join_approve`),
/// so that second look is what makes "gone" mean *declined* and nothing else.
fn accept_doc_if_enrolled(
	addr: &str,
	root: &[u8; 32],
	pool: &Pool,
	data_dir: &Path,
) -> PoolResult<bool> {
	let me = pool.node_public();
	match http_request(addr, "GET", DOC_PATH, None) {
		Ok((200, body)) => {
			let signed: SignedDoc = serde_json::from_slice(&body)
				.map_err(|e| PoolError::Format(format!("the doc from the root box: {e}")))?;
			let doc = signed.verify(root).map_err(|e| {
				PoolError::Refused(format!(
					"The doc from the root box doesn't verify against the pinned \
					 root key: {e}.\n\
					 Either the invite's root fingerprint is wrong, or the root box \
					 is serving a stranger's doc."
				))
			})?;
			let Some((name, entry)) = doc.node_by_key(&me) else {
				// The doc is real but doesn't enroll us yet — the admin hasn't
				// clicked approve.
				return Ok(false);
			};
			// Accept the doc — the one door a doc comes in through, whether from
			// the wire, the CLI, or here.
			let fed = Fed::open(pool.root(), *root)?;
			fed.accept(&signed)?;
			let _ = std::fs::remove_file(join_pending_file(data_dir));
			println!("│");
			println!("│ Placement doc: received (epoch {}).", doc.doc_epoch);
			println!(
				"│   This box is '{}', tier {}, household '{}'.",
				name,
				entry.tier().as_str(),
				entry.household
			);
			println!("│   The family's root key is pinned; the doc is verified.");
			Ok(true)
		},
		// No doc yet, or the box isn't in any doc.
		Ok((404, _)) => Ok(false),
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
			Ok(false)
		},
	}
}

/// Polls until the doc enrolls this box — or until the admin's *no* arrives.
///
/// The admin's approval is asynchronous: they might click in seconds or in
/// hours, so this waits generously (5 minutes by default) and then tells the
/// human to re-run rather than hanging forever. A re-run picks up where this
/// left off via `join.pending`.
///
/// **"No" and "not yet" are different events.** `/fed/doc` cannot tell them
/// apart — a decline and an unclicked approval are the same 404 — so the loop
/// also watches its own booking at [`JOIN_STATUS_PATH`]. Booked: keep
/// waiting. Gone: look at the doc once more (approval signs before it
/// deletes, so that ordering is what makes this race-free) and, if we are
/// still not in it, say *declined* by name and stop. Otherwise a family that
/// was told no waits out a timeout and then blames their wifi.
fn poll_for_doc(
	addr: &str,
	root: &[u8; 32],
	join_id: &str,
	pool: &Pool,
	data_dir: &Path,
) -> PoolResult<()> {
	let timeout = Duration::from_secs(
		std::env::var("TALEBOX_JOIN_TIMEOUT_SECS")
			.ok()
			.and_then(|v| v.parse().ok())
			.unwrap_or(300),
	);
	let started = std::time::Instant::now();
	let status_path = format!("{JOIN_STATUS_PATH}{join_id}");

	loop {
		if started.elapsed() >= timeout {
			println!("│");
			println!(
				"│ The admin hasn't approved this node yet (waited {}s).",
				timeout.as_secs()
			);
			println!("│ Re-run talebox once they have — this box will resume polling.");
			println!("│ (join.pending is on disk; nothing is lost.)");
			return Err(PoolError::Refused(
				"Join approval not received — re-run after the admin approves.".into(),
			));
		}

		if accept_doc_if_enrolled(addr, root, pool, data_dir)? {
			return Ok(());
		}

		// The doc doesn't enrol us. Is that "not yet", or "no"? Only our own
		// booking knows. An id we never recorded (a `join.pending` from an older
		// binary) skips the question rather than guessing an answer.
		if !join_id.is_empty() {
			match http_request(addr, "GET", &status_path, None) {
				// Still on the approver's screen.
				Ok((200, _)) => {},
				Ok((404, _)) => {
					if accept_doc_if_enrolled(addr, root, pool, data_dir)? {
						return Ok(());
					}
					println!("│");
					println!("│ The admin on the root box declined this join.");
					println!("│   The booking is no longer waiting, and no placement doc");
					println!("│   enrols this box. Nothing to wait for.");
					println!("│ Ask them for a fresh invite link and re-run.");
					let _ = std::fs::remove_file(join_pending_file(data_dir));
					return Err(PoolError::Refused(format!(
						"Join {join_id} was declined — ask for a fresh invite link."
					)));
				},
				// Anything else is the root box being unreachable or unhappy, not
				// a human saying no. Keep polling; the timeout is the backstop.
				Ok((status, _)) => debug!("poll {status_path}: HTTP {status}"),
				Err(e) => debug!("poll {status_path}: {e}"),
			}
		}

		print!(".");
		io::stdout().flush().ok();
		std::thread::sleep(join_poll_interval());
	}
}

/// Decodes the root fingerprint from the invite — 32 bytes of hex.
fn decode_root(hex_str: &str) -> PoolResult<[u8; 32]> {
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

#[cfg(test)]
mod tests;

/// Where the box lives. `TALEBOX_DATA` wins; otherwise `node/` beside the
/// binary — the same name `config/talebox/prod.toml` uses, so a box
/// booting under either comes to the same place.
///
/// `crate::doc` resolves against this too: the keys first boot writes here
/// are the ones `talebox doc …` has to find in a later, plainer shell.
pub fn data_dir() -> PathBuf {
	std::env::var("TALEBOX_DATA")
		.map(PathBuf::from)
		.unwrap_or_else(|_| PathBuf::from("node"))
}

/// Sets the per-service env defaults a fresh box needs, if they aren't
/// already set by a config file. Prints what it chose.
///
/// Everything that differs per service carries the service prefix
/// (`common::conf` resolves `{SERVICE}_{NAME}` first). The pool is one
/// folder for the box; the datasets inside it are named after each
/// service's `DB_PATH`, so they don't collide.
fn default_config(data: &Path) {
	let set = |name: &str, val: String| {
		if std::env::var_os(name).is_none() {
			std::env::set_var(name, &val);
		}
	};
	let p = |svc: &str, name: &str, val: &str| {
		set(&format!("{}_{name}", svc.to_uppercase()), val.into());
	};

	for &(name, val) in DEFAULT_PORTS {
		set(name, val.into());
	}
	// Per-service DB/cache/backup paths, under the data dir
	for svc in ["auth", "chunk", "media"] {
		p(
			svc,
			"DB_PATH",
			&data.join(format!("{svc}.db.json")).display().to_string(),
		);
		p(
			svc,
			"CACHE_PATH",
			&data.join(format!("{svc}.cache.json")).display().to_string(),
		);
		p(
			svc,
			"DB_BACKUP_FOLDER",
			&data.join(format!("{svc}_back")).display().to_string(),
		);
	}
	// media's two folders
	p(
		"media",
		"MEDIA_FOLDER",
		&data.join("media").display().to_string(),
	);
	p(
		"media",
		"CACHE_FOLDER",
		&data.join("media_cache").display().to_string(),
	);
	// The shared things
	set("POOL_FOLDER", data.join("pool").display().to_string());
	set("DB_PATH_LOG", data.join("vreji_db").display().to_string());
	// sonnerie assumes DB_PATH_LOG's directory already exists (it creates
	// `main` inside it, not the folder itself) — so does media's folder.
	// Create them now, before any service tries to open them.
	for sub in ["vreji_db", "media", "media_cache"] {
		std::fs::create_dir_all(data.join(sub)).ok();
	}
	// The pool keys default to keys/ — point them at the data dir so a box
	// with no keys/ folder still finds them
	if std::env::var_os("K_FAMILY").is_none() {
		std::env::set_var("K_FAMILY", data.join("family.k").display().to_string());
	}
	if std::env::var_os("K_NODE").is_none() {
		std::env::set_var("K_NODE", data.join("node.k").display().to_string());
	}
	// The family root, which signs the placement doc. Same treatment, same
	// folder: it is a secret of this box like any other, and the recovery
	// ceremony below can only escrow what it can find.
	if std::env::var_os("K_ROOT").is_none() {
		std::env::set_var("K_ROOT", data.join("root.k").display().to_string());
	}
	if std::env::var_os("K_ROOT_PUB").is_none() {
		std::env::set_var("K_ROOT_PUB", data.join("root.pub").display().to_string());
	}
	// The PASETO keys default to keys/ too — same fix, so a fresh box keeps
	// every secret in one place: the data dir.
	if std::env::var_os("K_SECRET").is_none() {
		std::env::set_var("K_SECRET", data.join("secret.k").display().to_string());
	}
	if std::env::var_os("K_PUBLIC").is_none() {
		std::env::set_var("K_PUBLIC", data.join("public.k").display().to_string());
	}
	if std::env::var_os("K_PRIVATE").is_none() {
		std::env::set_var("K_PRIVATE", data.join("private.k").display().to_string());
	}

	println!("│ Ports: auth :4001  chunk :4002  media :4003  vreji :4004  web :4000");
}

/// Mints the PASETO signing/verification keys if they're missing. The
/// pool's own keys (`K_FAMILY`/`K_NODE`) are minted by `Pool::open_at`.
fn ensure_paseto_keys() -> PoolResult<()> {
	match auth::keys::generate(false) {
		Ok(auth::keys::GeneratedKeys::AlreadyThere) => {
			println!("│ PASETO keys: found");
			Ok(())
		},
		Ok(auth::keys::GeneratedKeys::Minted {
			secret,
			public,
			private,
		}) => {
			println!("│ PASETO keys: generated");
			println!("│   {secret}");
			println!("│   {public}");
			println!("│   {private}");
			Ok(())
		},
		Err(e) => Err(PoolError::Io(format!("PASETO key generation: {e}"))),
	}
}

/// Opens the pool, which mints `K_FAMILY`/`K_NODE` on first open. Returns
/// the handle so the escrow check can use it.
fn ensure_pool() -> PoolResult<Pool> {
	let root = env_or("POOL_FOLDER", "node/pool");
	let family = env_or("K_FAMILY", K_FAMILY.as_str());
	let node = env_or("K_NODE", K_NODE.as_str());
	let family_path = Path::new(&family);
	let node_path = Path::new(&node);
	// Check before opening: open_at mints them, so after it they always exist
	let fam_existed = family_path.is_file();
	let node_existed = node_path.is_file();
	let pool = Pool::open_at(&root, family_path, node_path)?;
	if fam_existed && node_existed {
		println!("│ Pool keys: found");
	} else {
		println!("│ Pool keys: generated");
		println!("│   {}", family_path.display());
		println!("│   {}", node_path.display());
	}
	println!("│ Pool: {root}");
	Ok(pool)
}

/// The epoch-1 placement doc — "a federation of one", in fact rather than
/// in spirit — and the family root key that signs it.
///
/// No new human question: the root key is minted exactly the way the pool's
/// keys are, because a box that can hold photos and cannot say who is in
/// the family is a half-built box. Writing the doc on day one means every
/// mechanism downstream — routing, placement, fencing — has something to
/// read from the first second, and the second node is a diff rather than a
/// migration.
///
/// The node's name is printed because it is the first quint of every ID
/// this box will ever mint. The human should meet it now, not the first
/// time they see it in a URL.
fn ensure_doc(pool: &Pool) -> PoolResult<()> {
	let secret = PathBuf::from(env_or("K_ROOT", K_ROOT.as_str()));
	let public = PathBuf::from(env_or("K_ROOT_PUB", K_ROOT_PUB.as_str()));
	match crate::doc::bootstrap(pool, &POOL_HOUSEHOLD, &secret, &public)? {
		Bootstrapped::Already { node, epoch } => {
			println!("│ Placement doc: found (epoch {epoch}{})", match node {
				Some(name) => format!(", this box is '{name}'"),
				None => ", this box isn't in it".into(),
			});
		},
		Bootstrapped::Written(doc) => {
			if doc.minted {
				println!("│ Family root key: generated");
				println!("│   {}", doc.root_secret.display());
				println!("│   {}", doc.root_public.display());
			} else {
				println!("│ Family root key: found");
			}
			println!("│ Placement doc: signed, epoch {}", doc.epoch);
			println!(
				"│   This box is '{}', household '{}'.",
				doc.node, doc.household
			);
			println!("│   That name is the first quint of every id it mints.");
			for line in doc.body.lines() {
				println!("│     {line}");
			}
		},
	}
	Ok(())
}

/// Says where the browser reaches the box. Nothing to install and nothing
/// to keep in sync: the binary is its own front door (`crate::web`), routing
/// the same `config/routes.toml` every nginx flavor is rendered from. A
/// deployment that *wants* nginx in front (TLS, a public domain) proxies to
/// this socket and the door behaves the same.
fn announce_front_door() {
	let socket =
		std::env::var("TALEBOX_WEB_SOCKET").unwrap_or_else(|_| "0.0.0.0:4000".into());
	let port = socket.rsplit(':').next().unwrap_or("4000");
	println!("│ Front door: http://<this-box>:{port}  (TALEBOX_WEB_SOCKET={socket})");
	println!("│   the binary routes everything itself — no nginx needed");
}

/// The recovery ceremony, if it hasn't been done yet.
///
/// Object #0 is the family's keyring sealed under a generated passphrase
/// with argon2id at hostile settings. The passphrase is printed once and
/// stored nowhere; the human must confirm they wrote it down before boot
/// continues. This is the one mandatory question — a box with no recovery
/// path is a footgun.
fn ensure_escrow(pool: &Pool) -> PoolResult<()> {
	if pool.escrow_get()?.is_some() {
		println!("│ Recovery kit: found (escrow object #0 present)");
		return Ok(());
	}

	// The ceremony needs a human at a terminal. Under systemd, a test, or
	// any non-interactive context, refuse with instructions rather than
	// sealing a kit whose passphrase nobody saw.
	if !is_tty() {
		return Err(PoolError::Refused(
			"The recovery ceremony hasn't been done yet, and this isn't an \
			 interactive terminal. Run `talebox` once in a terminal (e.g. over \
			 SSH) to complete first boot and generate the recovery passphrase, \
			 or set TALEBOX_FIRST_BOOT=0 if you've set up keys and a pool yourself."
				.into(),
		));
	}

	println!("│");
	println!("│ ── Recovery ceremony ──────────────────────────────────────");
	println!("│ This box's keys are about to be sealed into a recovery kit.");
	println!("│ A passphrase will be generated — not invented by you — and");
	println!("│ printed once. It is the only way to recover this box if the");
	println!("│ hardware is lost. Write it on paper, twice, and keep the");
	println!("│ paper somewhere safe. There is no other copy.");
	println!("│");

	let secrets = collect_secrets()?;
	if secrets.is_empty() {
		return Err(PoolError::NotFound(
			"No key files to escrow — first-boot ran before the keys were written? \
			 This should not happen."
				.into(),
		));
	}
	eprintln!("  Deriving the passphrase key (about a second)…");
	let (escrow, passphrase) = escrow_seal_with(&secrets, &Kdf::sealing(), DICEWARE_WORDS)?;
	let head = pool.escrow_put(&escrow)?;

	println!("│");
	println!("│   Your recovery passphrase (printed once, stored nowhere):");
	println!("│");
	println!("│     {passphrase}");
	println!("│");
	println!(
		"│   {:.0} bits. Write it down. Twice. On paper.",
		passphrase.entropy_bits()
	);
	println!(
		"│   Escrow sealed as {} seq {}.",
		head.head.dataset, head.head.seq
	);
	println!("│");

	// The one mandatory question. A blank line or anything but "yes" stops
	// the boot — the box is not usable without a recovery path the human
	// has acknowledged.
	print!("│ Have you written the passphrase down? Type 'yes' to continue: ");
	io::stdout().flush().ok();
	let line = io::stdin().lock().lines().next();
	let confirmed = matches!(
		line,
		Some(Ok(ref s)) if s.trim().eq_ignore_ascii_case("yes")
	);

	if !confirmed {
		eprintln!("│");
		eprintln!("│ Recovery not confirmed. The escrow object is sealed in the");
		eprintln!("│ pool, but the passphrase above is now gone — re-run with");
		eprintln!("│ `talebox escrow seal --force` to mint a new one, or restore");
		eprintln!("│ from an existing kit with `talebox escrow open`.");
		return Err(PoolError::Refused(
			"Recovery ceremony not confirmed — boot stopped.".into(),
		));
	}
	println!("│ Recovery kit: sealed. Keep the paper safe.");
	Ok(())
}

/// Is this a fresh box — no PASETO keys and no pool yet? Used to decide
/// whether to offer the three first-boot paths (new household / join /
/// restore from kit) alongside the already-setup path (mint everything).
fn is_fresh_box(data: &Path) -> bool {
	let has_keys = data.join("secret.k").is_file() || data.join("pool").is_dir();
	!has_keys
}

/// One environment name, or the compiled-in default behind it.
fn env_or(name: &str, default: &str) -> String {
	std::env::var(name).unwrap_or_else(|_| default.into())
}

/// Is stdin a terminal? The ceremony needs one; under systemd or a test
/// it isn't, and the right answer is to refuse with instructions rather
/// than seal a kit whose passphrase nobody saw.
fn is_tty() -> bool {
	// std::io::IsTerminal is stable since 1.70; use the libc-free check.
	use std::io::IsTerminal;
	std::io::stdin().is_terminal()
}

/// Collects the key files that exist, the same set the `escrow seal`
/// subcommand defaults to. Files that don't exist yet (release keys,
/// APK keys) are skipped with a note — they join the kit on a later
/// `escrow seal --force` once they exist.
fn collect_secrets() -> PoolResult<Secrets> {
	let mut secrets = Secrets::new();
	for (_name, path) in default_secret_paths() {
		if path.is_file() {
			secrets.insert_file(&path)?;
		}
	}
	Ok(secrets)
}

/// The keyring, in the same order `pool::cli::named_secrets` uses, so a
/// first-boot escrow and a manual `escrow seal` hold the same things.
fn default_secret_paths() -> Vec<(&'static str, PathBuf)> {
	let path = |env: &str, default: &str| PathBuf::from(env_or(env, default));
	vec![
		("secret.k", path("K_SECRET", K_SECRET.as_str())),
		("public.k", path("K_PUBLIC", K_PUBLIC.as_str())),
		("private.k", path("K_PRIVATE", K_PRIVATE.as_str())),
		("family.k", path("K_FAMILY", K_FAMILY.as_str())),
		("node.k", path("K_NODE", K_NODE.as_str())),
		// The family root. A kit that restores every photo and not the
		// ability to sign a placement doc is not a kit: the estate comes
		// back and nobody can say who is in the family any more.
		("root.k", path("K_ROOT", K_ROOT.as_str())),
		("root.pub", path("K_ROOT_PUB", K_ROOT_PUB.as_str())),
		("release.k", path("K_RELEASE", K_RELEASE.as_str())),
		("release.pub", path("K_RELEASE_PUB", K_RELEASE_PUB.as_str())),
	]
}

// ── the HTTP client for the join ceremony ───────────────────────────────

/// One HTTP request to the root box: `method {addr}{path}` with an optional
/// JSON body. Returns `(status, body)`. The `addr` carries its own scheme —
/// `http://` or `https://` — so TLS is decided per call, exactly as the wire
/// decides it.
///
/// [`Http`] rather than a client of its own, and it is worth saying why: this
/// was a fourth hand-rolled copy of the same TCP-or-TLS-then-hyper exchange
/// (after `blob.rs`, `fed.rs` and `doc.rs`), and the copy was written against
/// hyper 0.14 while the tree is on 1.x. [`Http::block_on`] also solves a
/// problem a fresh current-thread runtime does not: this runs before tokio
/// exists on a normal boot, but `escrow open`'s and the tests' paths reach it
/// from *inside* a runtime, where building a nested one is a panic. That
/// function already carries the three-way flavour check and the comment
/// explaining it.
fn http_request(
	addr: &str,
	method: &str,
	path: &str,
	body: Option<Vec<u8>>,
) -> Result<(u16, Vec<u8>), String> {
	// No `Authorization`: both doors are public, because the box presenting the
	// secret has no account yet.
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
