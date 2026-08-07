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
//!
//! **This file is the terminal and nothing else**: the menu, the prompts,
//! the passphrase gate, and the printing. The joiner's actual conversation
//! — the invite, the three doors, the poll loop and its decline rule — is
//! [`crate::fed::join`], beside the transport it hands over to. A ceremony
//! that owns its own HTTP client is a ceremony only a pty can test.

use std::{
	io::{self, BufRead, Write},
	path::{Path, PathBuf},
};

use common::utils::{K_PRIVATE, K_PUBLIC, K_SECRET};
use pool::{
	escrow::{escrow_seal_with, Kdf, Secrets, DICEWARE_WORDS},
	Pool, PoolError, PoolResult, K_FAMILY, K_NODE, K_RELEASE, K_RELEASE_PUB, K_ROOT,
	K_ROOT_PUB, POOL_HOUSEHOLD,
};

use crate::{
	doc::Bootstrapped,
	fed::join::{self, Invite, Pending, Waited},
};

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
	if join::pending_file(&data_dir).is_file() {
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
		// Unreachable: it returned early above. The arm exists so the match is
		// exhaustive by cases rather than by a catch-all that would swallow a
		// path somebody adds later.
		BootPath::RestoreFromKit => unreachable!(),
	}
}

/// The three first-boot paths, plus the one a re-run of a set-up box lands
/// on.
///
/// A join already in progress is not one of them: it is detected at the very
/// top of [`run`] from `join.pending` and resumed before this question is
/// ever asked.
enum BootPath {
	NewHousehold,
	JoinExisting,
	RestoreFromKit,
	AlreadySetup,
}

/// **The join ceremony, inline.** The terminal half: ask for the invite,
/// pin the root it names, post the join, and stand at the door printing
/// what [`crate::fed::join`] learns until it learns something final.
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
		Some(Ok(s)) => s,
		_ => {
			return Err(PoolError::Refused(
				"No invite pasted — re-run and paste the link from the root box.".into(),
			))
		},
	};
	let invite = Invite::parse(&text)?;

	let root = join::decode_root(&invite.root)?;
	join::pin_root(&root)?;
	println!(
		"│ Root key: pinned ({})",
		&invite.root.get(..8).unwrap_or(&invite.root)
	);

	// Save the join state before posting, so a reboot or a timeout doesn't
	// lose the address to poll.
	Pending {
		addr: invite.addr.clone(),
		root: invite.root.clone(),
		id: invite.id.clone(),
	}
	.write(data_dir)?;

	println!("│ Posting join to {} …", invite.addr);
	join::post_join(&invite, pool)?;
	println!("│ Booked. An admin on the root box needs to approve this node.");
	println!("│   (the approval screen is under Federation in auth's admin)");

	// The admin's click signs epoch+1; the doc appears on GET /fed/doc the
	// moment after.
	wait_at_the_door(&invite.addr, &root, &invite.id, pool, data_dir)
}

/// Resume a join started on a previous run: read the pending state and poll.
fn resume_join(data_dir: &Path, pool: &Pool) -> PoolResult<()> {
	let pending = Pending::read(data_dir)?;
	let root = join::decode_root(&pending.root)?;
	println!("│ Polling {} for the placement doc …", pending.addr);
	wait_at_the_door(&pending.addr, &root, &pending.id, pool, data_dir)
}

/// [`join::wait_for_doc`], with a human watching.
///
/// All three of its outcomes are printed here rather than raised as an
/// error message alone, because the difference between them is exactly what
/// the family needs on the screen in front of them: a doc that landed says
/// which box this now is, a decline says to ask for a fresh link, and a
/// timeout says nothing is lost and to re-run.
fn wait_at_the_door(
	addr: &str,
	root: &[u8; 32],
	join_id: &str,
	pool: &Pool,
	data_dir: &Path,
) -> PoolResult<()> {
	let mut dot = || {
		print!(".");
		io::stdout().flush().ok();
	};
	match join::wait_for_doc(addr, root, join_id, pool, data_dir, &mut dot)? {
		Waited::Enrolled(v) => {
			println!("│");
			println!("│ Placement doc: received (epoch {}).", v.epoch);
			println!(
				"│   This box is '{}', tier {}, household '{}'.",
				v.name, v.tier, v.household
			);
			println!("│   The family's root key is pinned; the doc is verified.");
			Ok(())
		},
		Waited::Declined => {
			println!("│");
			println!("│ The admin on the root box declined this join.");
			println!("│   The booking is no longer waiting, and no placement doc");
			println!("│   enrols this box. Nothing to wait for.");
			println!("│ Ask them for a fresh invite link and re-run.");
			Err(PoolError::Refused(format!(
				"Join {join_id} was declined — ask for a fresh invite link."
			)))
		},
		Waited::TimedOut(waited) => {
			println!("│");
			println!(
				"│ The admin hasn't approved this node yet (waited {}s).",
				waited.as_secs()
			);
			println!("│ Re-run talebox once they have — this box will resume polling.");
			println!("│ (join.pending is on disk; nothing is lost.)");
			Err(PoolError::Refused(
				"Join approval not received — re-run after the admin approves.".into(),
			))
		},
	}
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
pub(crate) fn env_or(name: &str, default: &str) -> String {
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
