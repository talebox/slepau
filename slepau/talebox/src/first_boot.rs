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
//! | nginx | no config beside the data dir | a self-contained block is written, with instructions |
//! | escrow (object #0) | absent from the pool | the ceremony: passphrase generated, printed once, human confirms |
//!
//! Federation's *join* ceremony is a different flow ("I'm a new node in an
//! existing household") and is not built here — this is first boot of a
//! new household, one node. The seam is [`run`] returning before
//! `serve::run`; a future `join` step would slot in beside it.

use std::{
	io::{self, BufRead, Write},
	path::{Path, PathBuf},
};

use common::utils::{K_PRIVATE, K_PUBLIC, K_SECRET};
use pool::{
	escrow::{escrow_seal_with, Kdf, Secrets, DICEWARE_WORDS},
	Pool, PoolError, PoolResult, K_FAMILY, K_NODE, K_RELEASE, K_RELEASE_PUB,
};

/// The ports and paths a fresh box uses when nothing is configured. These
/// are the same ones `config/talebox/*.toml` ships; first-boot sets them
/// in-process so a binary with no env file still comes up distinct.
const DEFAULT_PORTS: &[(&str, &str)] = &[
	("AUTH_SOCKET", "127.0.0.1:4001"),
	("CHUNK_SOCKET", "127.0.0.1:4002"),
	("MEDIA_SOCKET", "127.0.0.1:4003"),
	("VREJI_SOCKET", "127.0.0.1:4004"),
	("TALEBOX_WEB_SOCKET", "127.0.0.1:4000"),
];

/// Run the gate. Returns `Ok(())` when the box is ready to boot — keys
/// present, pool open, escrow sealed, nginx explained.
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
	println!("┌─ Talebox first boot ───────────────────────────────────────");
	println!("│ Data dir: {}", data_dir.display());

	// A fresh box is one of two things: a new household (mint keys, seal a
	// recovery kit) or a new node joining an existing household (restore
	// from a kit). The join ceremony is different — import a kit's heads,
	// open its escrow — and lives in the exit hatch, not here. So: if this
	// is a fresh box and the human has a kit, point them at the hatch.
	if is_fresh_box(&data_dir) && !is_tty() {
		// Non-interactive: can't ask, so assume new household (the path
		// that needs no input beyond the ceremony).
	} else if is_fresh_box(&data_dir) {
		println!("│");
		println!("│ Is this a new household, or are you joining an existing one?");
		println!("│   1) New household (mint fresh keys + a recovery kit)");
		println!("│   2) Join an existing household (restore from a kit)");
		print!("│ Type 1 or 2: ");
		io::stdout().flush().ok();
		let line = io::stdin().lock().lines().next();
		match line {
			Some(Ok(s)) if s.trim() == "2" => {
				println!("│");
				println!("│ Join an existing household with the exit hatch:");
				println!(
					"│   1. talebox escrow open --kit <family.tale> --out {}",
					data_dir.display()
				);
				println!("│      (opens the kit's keyring with the recovery passphrase)");
				println!("│   2. talebox import --kit <family.tale>");
				println!("│      (restores the pool's heads onto this box)");
				println!("│   3. Re-run talebox to boot.");
				println!("│ See docs/talebox_recovery.md for the full ceremony.");
				println!("└────────────────────────────────────────────────────────────");
				return Err(PoolError::Refused(
					"Join ceremony — restore from a kit, then re-run.".into(),
				));
			},
			_ => {
				println!("│ New household it is.");
			},
		}
	}

	default_config(&data_dir);
	ensure_paseto_keys()?;
	let pool = ensure_pool()?;
	ensure_nginx(&data_dir).map_err(|e| PoolError::Io(e))?;
	ensure_escrow(&pool)?;
	println!("└────────────────────────────────────────────────────────────");
	println!();
	Ok(())
}

/// Where the box lives. `TALEBOX_DATA` wins; otherwise `node/` beside the
/// binary — the same name `config/talebox/prod.toml` uses, so a box
/// booting under either comes to the same place.
fn data_dir() -> PathBuf {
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
	let root = std::env::var("POOL_FOLDER").unwrap_or_else(|_| "node/pool".into());
	let family = std::env::var("K_FAMILY").unwrap_or_else(|_| K_FAMILY.as_str().into());
	let node = std::env::var("K_NODE").unwrap_or_else(|_| K_NODE.as_str().into());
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

/// Writes a self-contained nginx server block beside the data dir and
/// tells the human where to install it. nginx is the one external
/// dependency the binary cannot bundle; this is explanation, not a
/// question — the box boots either way, but it's unreachable from a
/// browser without it.
fn ensure_nginx(data: &Path) -> Result<(), String> {
	let conf = data.join("talebox.nginx.conf");
	let body = nginx_config();
	std::fs::write(&conf, body).map_err(|e| format!("write {conf:?}: {e}"))?;
	println!("│ nginx config: {}", conf.display());
	println!(
		"│   install it: sudo cp {conf_path} /etc/nginx/sites-enabled/talebox.conf",
		conf_path = conf.display()
	);
	println!("│   then:       sudo nginx -s reload");
	println!("│ (nginx is required for the browser to reach the box)");
	Ok(())
}

/// A self-contained nginx server block — no `include sites/…`, because a
/// fresh box doesn't have them. Static files proxy to the web listener
/// (:4000, which serves the embedded dist); API and stream go to their
/// service ports.
fn nginx_config() -> String {
	r#"# Talebox — generated by first boot. Drop into /etc/nginx/sites-enabled/
# and `nginx -s reload`. One server block, no includes: the binary serves
# the web dist itself on :4000, so nginx only routes.
server {
	listen 80 default_server;
	server_name _;
	client_max_body_size 200M;

	# Static pages + /version + /release — the binary's web listener
	location / {
		proxy_pass http://127.0.0.1:4000;
		proxy_set_header Host $host;
		proxy_set_header X-Real-IP $remote_addr;
		proxy_set_header X-Forwarded-Proto $scheme;
		proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
		proxy_pass_header Set-Cookie;
		proxy_pass_header Cookie;
	}

	# The shared web bundle (/web/…)
	location /web/ {
		proxy_pass http://127.0.0.1:4000;
		proxy_set_header Host $host;
	}

	# auth API
	location /auth/ {
		proxy_pass http://127.0.0.1:4001/;
		proxy_set_header Host $host;
		proxy_set_header X-Real-IP $remote_addr;
		proxy_set_header X-Forwarded-Proto $scheme;
		proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
		proxy_pass_header Set-Cookie;
		proxy_pass_header Cookie;
	}

	# login: POST → auth, GET → the web listener's login page
	location /login {
		proxy_pass http://127.0.0.1:4000;
		proxy_set_header Host $host;
		if ($request_method = POST) {
			proxy_pass http://127.0.0.1:4001;
		}
	}

	# chunk API + websocket
	location /chunk/ {
		proxy_pass http://127.0.0.1:4002/;
		proxy_set_header Host $host;
		proxy_set_header X-Real-IP $remote_addr;
		proxy_set_header X-Forwarded-Proto $scheme;
		proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
		proxy_pass_header Set-Cookie;
		proxy_pass_header Cookie;
	}
	location /chunk/stream {
		rewrite ^ /stream break;
		proxy_pass http://127.0.0.1:4002;
		proxy_http_version 1.1;
		proxy_set_header Upgrade $http_upgrade;
		proxy_set_header Connection "upgrade";
	}

	# media API + websocket
	location /media/ {
		proxy_pass http://127.0.0.1:4003/;
		proxy_set_header Host $host;
		proxy_set_header X-Real-IP $remote_addr;
		proxy_set_header X-Forwarded-Proto $scheme;
		proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
		proxy_pass_header Set-Cookie;
		proxy_pass_header Cookie;
	}
	location /media/stream {
		rewrite ^ /stream break;
		proxy_pass http://127.0.0.1:4003;
		proxy_http_version 1.1;
		proxy_set_header Upgrade $http_upgrade;
		proxy_set_header Connection "upgrade";
	}

	# vreji — the safety screen's data (capability-gated)
	location /vreji/ {
		proxy_pass http://127.0.0.1:4004/;
		proxy_set_header Host $host;
	}

	# The guest face: a chunk shared with `public` renders logged-out
	location /page/ {
		proxy_pass http://127.0.0.1:4002;
		proxy_set_header Host $host;
	}
}
"#
	.to_string()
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
	let (escrow, passphrase) = escrow_seal_with(&secrets, &Kdf::hostile(), DICEWARE_WORDS)?;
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
/// whether to offer the join path (restore from a kit) alongside the new
/// household path (mint everything).
fn is_fresh_box(data: &Path) -> bool {
	let has_keys = data.join("secret.k").is_file() || data.join("pool").is_dir();
	!has_keys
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
	let path = |env: &str, default: &str| {
		PathBuf::from(std::env::var(env).unwrap_or_else(|_| default.into()))
	};
	vec![
		("secret.k", path("K_SECRET", K_SECRET.as_str())),
		("public.k", path("K_PUBLIC", K_PUBLIC.as_str())),
		("private.k", path("K_PRIVATE", K_PRIVATE.as_str())),
		("family.k", path("K_FAMILY", K_FAMILY.as_str())),
		("node.k", path("K_NODE", K_NODE.as_str())),
		("release.k", path("K_RELEASE", K_RELEASE.as_str())),
		("release.pub", path("K_RELEASE_PUB", K_RELEASE_PUB.as_str())),
	]
}
