//! Signing in, signing out, and the doors every verb opens first.
//!
//! `main.rs` is the clap surface and nothing else — [`lib.rs`](crate)
//! has claimed that all along, and this module is what makes it true. What
//! lives here is the answer to the four questions each of the sixteen
//! verbs asks before it does anything: *where does dacru keep its things,
//! am I signed in, which box, and what runtime do I block on.* Each of
//! those had grown between four and ten copies (D10).
//!
//! **Key first.** `dacru login --family <hex key|invite>` boots a family
//! through `client::family` — the record is stored and becomes the active
//! one — and every later `config(data, None)` dials its plan instead of a
//! saved URL. The session moves under the family with it
//! (`families/<hex root>/token`); an install that never chose a family
//! keeps the legacy road — no `--family`, the saved `node` file, and
//! `<data>/token` (`docs/family_client.md`, retire rows 8 and 14).

use std::{
	io::{self, BufRead, Write},
	path::{Path, PathBuf},
	sync::Arc,
};

use client::{
	conn::{self, Config, TlsFetch},
	family::{
		Boot, BootOrigin, FamilyCell,
		source::{AtBase, Directory, File, RecordSource, bases_from},
		store::Store,
	},
	secret::{DeviceKey, FileToken, TokenStore},
};

use crate::{DEV_DOOR, atomic, door_url, fmt, paths};

/// Where dacru keeps its things: `--data`, then `$DACRU_DATA`, then
/// `$XDG_DATA_HOME/dacru`, then `~/.local/share/dacru`. A home nobody can
/// find degrades to the working directory rather than refusing to run.
pub fn data_dir(flag: Option<PathBuf>) -> PathBuf {
	flag
		.or_else(|| std::env::var_os("DACRU_DATA").map(PathBuf::from))
		.unwrap_or_else(|| {
			std::env::var_os("XDG_DATA_HOME")
				.map(PathBuf::from)
				.or_else(|| {
					std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))
				})
				.unwrap_or_else(|| PathBuf::from("."))
				.join("dacru")
		})
}

/// The token store, when there is a token in it. `Err` is the one line to
/// print — [`fmt::sign_in_line`] — so the eight call sites that used to
/// spell it eight ways all say the same thing.
///
/// The store, not the string: a caller that only wants the token calls
/// `TokenStore::get()` on it, which is guaranteed `Some` here. The ones
/// that renew a session (the mount, watch) need the store itself.
pub fn require_token(data: &Path) -> Result<FileToken, String> {
	let store = token_store(data);
	match store.get() {
		Some(_) => Ok(store),
		None => Err(fmt::sign_in_line().to_owned()),
	}
}

/// The active family's root, with the store it lives in — `None` when no
/// family has been booted, which is the legacy install road.
///
/// A data dir that isn't there yet is `None` without opening the store:
/// [`Store::open`] creates the directory, and a read-only verb (a
/// rehearsal) must not write one into being just to ask where a token
/// would live.
fn active(data: &Path) -> Option<(Store, [u8; 32])> {
	if !data.is_dir() {
		return None;
	}
	let store = Store::open(data).ok()?;
	let entry = store.active()?;
	Some((store, entry.root))
}

/// Where this install's session lives: under the active family when one is
/// booted, at `<data>/token` otherwise. One function, so the mount, a CLI
/// verb and `logout` never disagree about which session is in force.
pub fn token_path(data: &Path) -> PathBuf {
	match active(data) {
		Some((store, root)) => store.token_path(&root),
		None => paths::token(data),
	}
}

/// [`token_path`], opened — owner-only, the same writer on both roads.
pub fn token_store(data: &Path) -> FileToken { FileToken::new(token_path(data)) }

/// [`require_token`] and the token itself, together.
///
/// Every verb that refuses without a token wants the string; `FileToken`
/// isn't `Debug` and its `get()` is `Option`, so asking for the store and
/// then the token again is `unwrap_or_default()` at eight call sites. The
/// pair is what the sweep uses instead — the store for the ones that renew
/// (the mount, watch), the string for the ones that just send.
pub fn signed_in(data: &Path) -> Result<(FileToken, String), String> {
	let store = require_token(data)?;
	let token = store.get().ok_or_else(|| fmt::sign_in_line().to_owned())?;
	Ok((store, token))
}

/// The chunk door — the one connection the journal belongs to, and the
/// only one that speaks brotli-binary replies.
///
/// With no explicit address and an active family, this is a **family
/// connection**: the record's plan, its cards and `last_good` travel in the
/// config, and the box that answered is the next dial's first hop. Without
/// one, the compatibility road (an address → one target, no plan) still
/// answers: the caller's own address when it named one, [`door_url`]'s
/// family-first ladder otherwise.
pub fn config(data: &Path, node: Option<String>) -> Config {
	if node.is_none()
		&& let Some(cfg) = family_config(data, "/chunk/stream", true, true)
	{
		return cfg;
	}
	door(
		node.unwrap_or_else(|| door_url(data)),
		"/chunk/stream",
		true,
		true,
	)
}

/// A connection over the active family's cached record. `None` when no
/// family is active or none has been booted yet — the caller falls back to
/// the address road.
fn family_config(
	data: &Path,
	stream: &str,
	brotli: bool,
	primary: bool,
) -> Option<Config> {
	let store = Store::open(data).ok()?;
	let entry = store.active()?;
	let cached = store.cached(&entry.root)?;
	let family = FamilyCell::from_boot(store, Boot {
		signed: cached.signed,
		record: cached.record,
		origin: BootOrigin::Cache,
		behind: Vec::new(),
	});
	Config::over(family, stream, brotli, primary).ok()
}

/// The kurji door, for the hosts room and `pin`: same box, plain reads.
pub fn media_config(node: String) -> Config { door(node, "/kurji/stream", false, false) }

/// The lanli door, for the facet rooms: same box, its own stream. lanli
/// is optional — a door that never answers just means no facet rooms.
pub fn lanli_config(node: String) -> Config {
	door(node, client::facets::STREAM, false, false)
}

/// The progra door, for the repo shelf: same box, plain POSTs. progra is
/// optional too — a box that isn't taking repos just means the ingest
/// ladder's older rungs answer instead.
pub fn progra_config(node: String) -> Config {
	door(node, "/progra/stream", false, false)
}

/// One target, no family — the compatibility construction. A saved
/// address that doesn't parse falls back to the dev door with one line,
/// which is what [`door_url`] already promised its callers.
fn door(node: String, stream: &str, brotli: bool, primary: bool) -> Config {
	match Config::at(node, stream, brotli, primary) {
		Ok(cfg) => cfg,
		Err(err) => {
			eprintln!("{err} Using {DEV_DOOR} instead.");
			Config::at(DEV_DOOR, stream, brotli, primary).expect("the dev door is a target")
		},
	}
}

/// Runs one future to completion on a runtime of its own.
///
/// Ten verbs each built a `Runtime::new().expect("a tokio runtime")` of
/// their own (D10). A runtime that won't start is a machine out of file
/// descriptors or threads, which is worth a sentence rather than a
/// backtrace — but it is still the end of the verb, so this exits rather
/// than making every caller carry a `Result` for something none of them
/// can do anything about.
pub fn block_on<T>(f: impl std::future::Future<Output = T>) -> T { runtime().block_on(f) }

/// The runtime itself, for the verbs that **hold** one.
///
/// [`block_on`] covers the common shape — a verb that goes to the node
/// once — but four don't fit it: `send` and `pin` await twice around
/// bookkeeping in between, `watch` keeps one across passes that are
/// minutes apart, and `RepoShelf` hands one to a callback the walk calls
/// per repo. A runtime per await there would be a runtime per repo, which
/// is the wrong trade. Same failure, same sentence, one place — that is
/// what D10 was about, not the shape of the call.
///
/// (One `Runtime::new` still stands outside this: `mount`'s wire thread,
/// which spawns tasks *before* it blocks and reports a failed start back
/// through its own channel rather than exiting — R21's, in `main.rs`.)
pub fn runtime() -> tokio::runtime::Runtime {
	match tokio::runtime::Runtime::new() {
		Ok(rt) => rt,
		Err(err) => {
			eprintln!("Couldn't get going ({err}) — this machine is out of room.");
			std::process::exit(1);
		},
	}
}

/// This machine's name — the `hosts/<host>/…` key an ingest files under,
/// and the folder `adopt` points its window at. It lived in `send.rs`,
/// which made `adopt` reach through the sender for it; it is a fact about
/// the session, not about sending.
pub fn hostname() -> String {
	let mut buf = [0u8; 256];
	// SAFETY: libc writes at most `len` bytes into a buffer we own
	let ok = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } == 0;
	let end = buf.iter().position(|&b| b == 0).unwrap_or(0);
	if ok && end > 0 {
		String::from_utf8_lossy(&buf[..end]).into_owned()
	} else {
		"unknown".into()
	}
}

/// Ask, and read one line with the terminal told not to echo it.
///
/// `None` is "no answer" — end of input, or a terminal that went away.
///
/// A copy of `pool::prompt::hidden`, which is the original and carries the
/// reasoning. dacru depends on neither the pool nor anything the pool
/// depends on, and linking a content-addressed store for one prompt is a
/// worse trade than these twenty lines. Fix both if you fix either.
pub fn hidden(prompt: &str) -> Option<String> {
	print!("{prompt}");
	io::stdout().flush().ok();

	let fd = std::os::unix::io::AsRawFd::as_raw_fd(&io::stdin());
	let mut was: libc::termios = unsafe { std::mem::zeroed() };
	let masked = unsafe { libc::tcgetattr(fd, &mut was) } == 0;
	if masked {
		let mut quiet = was;
		quiet.c_lflag &= !libc::ECHO;
		unsafe { libc::tcsetattr(fd, libc::TCSAFLUSH, &quiet) };
	}

	let line = io::stdin().lock().lines().next();

	if masked {
		// Put the flag back however the read went — a shell left with no
		// echo is a broken terminal.
		unsafe { libc::tcsetattr(fd, libc::TCSANOW, &was) };
		// The Return the terminal was told not to echo.
		println!();
	}

	match line {
		Some(Ok(text)) => Some(text),
		_ => None,
	}
}

// ── login ──────────────────────────────────────────────────────────────

/// The exit code for "you are signed in, but this device didn't get named"
/// — the session will need a password again when the token runs out. A
/// code of its own so a script can tell it from a login that failed.
pub const ENROLL_INCOMPLETE: i32 = 2;

pub fn login(data: &Path, user: &str, family: Option<String>) -> i32 {
	match family {
		Some(spec) => login_family(data, user, &spec),
		None => login_door(data, user),
	}
}

/// The legacy road: an install that never chose a family — the saved node
/// (or the dev door), one target, and the session at `<data>/token`.
fn login_door(data: &Path, user: &str) -> i32 {
	let node = door_url(data);
	let Some(pass) = hidden("Password: ") else {
		eprintln!("No password — run `dacru login` again when you're ready.");
		return 1;
	};
	let cfg = config(data, Some(node.clone()));
	// One runtime, one pass: sign in, write it down, then — while we
	// certainly hold a good token — say what device this is, which is what
	// lets the session renew itself from here on, password or no password.
	let named = block_on(async {
		let token = conn::login(&cfg, user, pass.trim()).await?;
		save(data, &node, &token)
			.map_err(|err| format!("Signed in, but couldn't save it ({err})."))?;
		Ok::<_, String>(enroll(data, &cfg, &token).await)
	});
	signed_in_verdict(user, named)
}

/// **Key first**: `--family` is the root key in hex or the invite blob
/// `{root, secret?, at?}` (`docs/family_directory.md` W5). Boot the record
/// through `client::family` — the invite's `at` is the first road when it
/// carries one, a `TALEBOX_RECORD` file the next (the lanes' spelling,
/// the same one `client_headless` reads), the directory list after both —
/// store the family as the active one, then sign in over its dial plan.
/// The session lands under the family (`families/<hex root>/token`), so
/// two families never read each other's token.
fn login_family(data: &Path, user: &str, spec: &str) -> i32 {
	let (root, at) = match family_spec(spec) {
		Ok(spec) => spec,
		Err(why) => {
			eprintln!("{why}");
			return 1;
		},
	};
	let store = match Store::open(data) {
		Ok(store) => store,
		Err(err) => {
			eprintln!("{err}");
			return 1;
		},
	};
	let mut sources: Vec<Box<dyn RecordSource>> = Vec::new();
	if let Some(at) = at {
		sources.push(Box::new(AtBase::with_fetch(at, Arc::new(TlsFetch))));
	}
	if let Ok(path) = std::env::var("TALEBOX_RECORD")
		&& !path.trim().is_empty()
	{
		sources.push(Box::new(File::new(path)));
	}
	let configured = std::env::var("TALEBOX_DIRECTORY").ok();
	let bases = bases_from(configured.as_deref());
	if !bases.is_empty() {
		sources.push(Box::new(Directory::with_fetch(bases, Arc::new(TlsFetch))));
	}
	let family = match FamilyCell::boot(store, &root, &sources) {
		Ok(family) => family,
		Err(err) => {
			eprintln!("{err}");
			return 1;
		},
	};
	let name = match family.store().switch(&root) {
		Ok(entry) => entry.name,
		Err(err) => {
			eprintln!("{err}");
			return 1;
		},
	};
	// The session's home, captured before the cell moves into the config.
	let session_at = family.store().token(&root);
	let cfg = match Config::over(family, "/chunk/stream", true, true) {
		Ok(cfg) => cfg,
		Err(err) => {
			eprintln!("{err}");
			return 1;
		},
	};
	let Some(pass) = hidden("Password: ") else {
		eprintln!("No password — run `dacru login` again when you're ready.");
		return 1;
	};
	let named = block_on(async {
		let token = conn::login(&cfg, user, pass.trim()).await?;
		// Under the family it was minted for, not a legacy leaf: the rule
		// every later `require_token` resolves by.
		session_at
			.set(&token)
			.map_err(|err| format!("Signed in, but couldn't save it ({err})."))?;
		Ok::<_, String>(enroll(data, &cfg, &token).await)
	});
	println!("Family: {name}.");
	signed_in_verdict(user, named)
}

/// The shared tail of both login roads: say what happened, in the exit
/// codes scripts already know.
fn signed_in_verdict(user: &str, named: Result<Result<(), String>, String>) -> i32 {
	match named {
		Err(reason) => {
			eprintln!("{reason}");
			1
		},
		Ok(named) => {
			println!(
				"Signed in. A mount that's up picks it up by itself; otherwise `dacru mount <dir>`."
			);
			match named {
				Ok(()) => 0,
				Err(why) => {
					// Loud, on stderr, in words — this used to be a `log::warn`
					// nobody sees without RUST_LOG, and an exit 0 that said all
					// was well (R19).
					eprintln!("{why}");
					eprintln!(
						"You're signed in, but this device didn't get named — you'll be asked \
						 for your password again later. `dacru login {user}` retries it."
					);
					ENROLL_INCOMPLETE
				},
			}
		},
	}
}

/// `--family`: the root key in hex, the invite JSON, **or the box's pair
/// link** — the spelling an admin actually hands out, and the one the app's
/// first-run field already takes (`https://<box>/pair?r=<64 hex>&a=<address>`,
/// `a` repeatable; `talebox://pair?…` when it arrived as a code). Returns the
/// key and the first road the link names. Written by hand because dacru,
/// unlike every service, carries no `hex` dependency — and a wrong byte here
/// is a wrong family, so the length is checked first.
fn family_spec(spec: &str) -> Result<([u8; 32], Option<String>), String> {
	let text = spec.trim();
	if text.is_empty() {
		return Err(
			"`--family` needs a root key, an invite, or the box's pair link.".to_string()
		);
	}
	if let Some((root, at)) = pair_link(text)? {
		return Ok((root, at));
	}
	if text.starts_with('{') {
		let invite: serde_json::Value = serde_json::from_str(text)
			.map_err(|err| format!("That invite didn't read: {err}."))?;
		let root = invite
			.get("root")
			.and_then(|v| v.as_str())
			.ok_or_else(|| "That invite carries no root key.".to_string())?;
		let root = parse_family_key(root)
			.ok_or_else(|| "That invite's root isn't 64 hex digits.".to_string())?;
		// `at` is a string in the record's own shape and a list when it comes
		// from a link that carried several (`docs/family_directory.md`); one
		// road is all this needs, and the first is the one the app dials first.
		let at = match invite.get("at") {
			Some(serde_json::Value::String(s)) => Some(s.clone()),
			Some(serde_json::Value::Array(items)) => {
				items.iter().find_map(|v| v.as_str()).map(str::to_owned)
			},
			_ => None,
		};
		return Ok((root, at));
	}
	let root = parse_family_key(text)
		.ok_or_else(|| format!("'{text}' isn't a 64-hex-digit family key, an invite, or a pair link."))?;
	Ok((root, None))
}

/// The box's pair link, read for the two halves this verb needs: `r` is the
/// family's root key, and the **first** `a` is a road to the box.
///
/// `Some` only for a link-shaped string (`…?r=…`), so a typed key or an invite
/// never lands here; `None` when it is not one at all. An `r` that isn't 64 hex
/// digits is refused here rather than half-way through a login.
fn pair_link(text: &str) -> Result<Option<([u8; 32], Option<String>)>, String> {
	let Some((head, query)) = text.split_once('?') else {
		return Ok(None);
	};
	// A link names its door; a key never has a question mark in it, and this
	// is what keeps a pasted URL that is *not* a pair link out of the parser.
	if !head.trim_end_matches('/').ends_with("pair") {
		return Ok(None);
	}
	let mut root = None;
	let mut at = None;
	for field in query.split('&') {
		let Some((name, value)) = field.split_once('=') else {
			continue;
		};
		match name {
			"r" if root.is_none() => root = Some(percent_decode(value)),
			"a" if at.is_none() => at = Some(percent_decode(value)),
			_ => {},
		}
	}
	let Some(root) = root else {
		return Err("That pair link carries no root key (`r=`).".to_string());
	};
	let root = parse_family_key(&root)
		.ok_or_else(|| "That pair link's root isn't 64 hex digits.".to_string())?;
	Ok(Some((root, at)))
}

/// `a=http%3A%2F%2F192.168.1.5%3A4000` — a link's addresses arrive
/// percent-encoded, and no crate in this one decodes one, so this is the ten
/// lines it takes. A `%` that isn't two hex digits stays as it came.
fn percent_decode(text: &str) -> String {
	let bytes = text.as_bytes();
	let mut out = Vec::with_capacity(bytes.len());
	let mut i = 0;
	while i < bytes.len() {
		if bytes[i] == b'%' && i + 2 < bytes.len() {
			let (high, low) = (bytes[i + 1] as char, bytes[i + 2] as char);
			if let (Some(high), Some(low)) = (high.to_digit(16), low.to_digit(16)) {
				out.push((high * 16 + low) as u8);
				i += 3;
				continue;
			}
		}
		out.push(bytes[i]);
		i += 1;
	}
	String::from_utf8_lossy(&out).into_owned()
}

/// 64 hex digits → 32 bytes. The invite parser and the typed key share it,
/// so a malformed key is refused once, by name.
fn parse_family_key(text: &str) -> Option<[u8; 32]> {
	let text = text.trim();
	if text.len() != 64 {
		return None;
	}
	let mut out = [0u8; 32];
	for (i, byte) in out.iter_mut().enumerate() {
		*byte = u8::from_str_radix(text.get(i * 2..i * 2 + 2)?, 16).ok()?;
	}
	Some(out)
}

/// Writes down what a **legacy** login learned: the node first, then the
/// token, each atomically.
///
/// The order is the fix (R19). `node` used to be a plain `fs::write`
/// *before* the token, so a crash mid-write left half a URL that every
/// verb afterwards dialled. Both halves are atomic now, and the order is
/// the one whose in-between state is harmless: a saved node with no token
/// reads as "not signed in", which a second `dacru login` puts right. The
/// other way round leaves a good token pointing nowhere. A family login
/// ([`login_family`]) writes neither — its record is the address and its
/// token lives under the family.
fn save(data: &Path, node: &str, token: &str) -> io::Result<()> {
	std::fs::create_dir_all(data)?;
	atomic::write(&paths::node(data), node.as_bytes())?;
	// The token's own writer: `0600` from the first byte, and already
	// atomic — the one writer that must stay in the client core. Its home
	// is whichever leaf `require_token` will read: the active family's when
	// one is booted (a plain login against a family's box), the legacy one
	// otherwise.
	token_store(data).set(token)
}

/// Tells the node which device this is, so it can renew the session
/// without a password later. `Err` is the line to say out loud: the writes
/// still land either way, they just won't say who made them, and the
/// session will need a password again when this token runs out.
async fn enroll(data: &Path, cfg: &Config, token: &str) -> Result<(), String> {
	let device = DeviceKey::open(paths::device_key(data))
		.map_err(|err| format!("Couldn't open your device key: {err}"))?;
	let body = serde_json::json!({ "key": device.public() }).to_string();
	match conn::post_raw(
		cfg,
		"/auth/user/device",
		Some(token),
		"application/json",
		body.as_bytes(),
	)
	.await
	{
		Ok((status, _)) if (200..300).contains(&status) => Ok(()),
		Ok((status, reason)) => Err(format!(
			"Your node didn't take this device ({status}: {reason})."
		)),
		Err(reason) => Err(format!(
			"Couldn't tell your node about this device: {reason}"
		)),
	}
}

/// Forgets the token without touching the journal — a re-`login` picks up
/// right where you left off, exactly like the app's own logout.
pub fn logout(data: &Path) -> i32 {
	match token_store(data).clear() {
		Ok(()) => {
			println!("Signed out. `dacru login <user>` when you're ready.");
			0
		},
		Err(err) => {
			eprintln!("Couldn't clear the token at {}: {err}", data.display());
			1
		},
	}
}

// ── rm ─────────────────────────────────────────────────────────────────

/// The explicit delete verb. A root-level delete is still the one act
/// that takes a whole note off the tree — so this one asks — but it is no
/// longer the end: the owner keeps it for 30 days (`dacru history`).
///
/// Only notes, and only notes in a mount. This used to `remove_file` **any
/// path at all** after printing that promise, so `dacru rm ~/taxes.pdf`
/// deleted a plain local file for good and told you your node was keeping
/// it (R1). The badge is the whole check.
pub fn rm(path: &Path) -> i32 {
	let note = match note_at(path) {
		Ok(note) => note,
		Err(why) => {
			eprintln!("{why}");
			return 1;
		},
	};
	println!(
		"This deletes the note. Your node keeps it 30 days — `dacru history` finds it."
	);
	print!("Type 'yes' to continue: ");
	io::stdout().flush().ok();
	let answer = io::stdin().lock().lines().next();
	if !matches!(&answer, Some(Ok(v)) if v.trim() == "yes") {
		println!("Left alone.");
		return 0;
	}
	match std::fs::remove_file(&note) {
		Ok(()) => {
			println!("Gone.");
			0
		},
		Err(err) => {
			eprintln!("Couldn't delete {}: {err}", path.display());
			1
		},
	}
}

/// The note at `path`, or the line saying why there isn't one.
///
/// The mount writes `user.talebox.id` on every note it serves and nothing
/// else on this machine writes it, so the badge is what makes a path a
/// note. `history::id_of` also answers for an id typed as-is — that is the
/// only handle a *deleted* note has left — and canonicalizing first takes
/// that door away: an absolute path can never read as a bare id, so what
/// comes back here is the badge or nothing.
///
/// Returns the canonical path, because that is the one we checked.
fn note_at(path: &Path) -> Result<PathBuf, String> {
	let here = path
		.canonicalize()
		.map_err(|err| format!("Can't find {} ({err}).", path.display()))?;
	match crate::history::id_of(&here) {
		Ok(_) => Ok(here),
		Err(_) => Err(format!(
			"{} isn't a note in your mount.\ndacru only deletes notes it put there \
			 — your own files stay yours.",
			path.display()
		)),
	}
}

/// The saved session and the door it belongs to, renewed when it's due —
/// or the exit code after the one line that says why there isn't one.
/// What every one-shot verb that talks HTTP wants first (`history`,
/// `machines`).
///
/// The token's home is the active family's leaf when one is booted, the
/// legacy leaf otherwise, and the renewal writes back to the same place
/// (`client::conn::keep_fresh_at`; the mount has its own long-running
/// renewal, this is the one-shot verbs').
pub(crate) async fn renewed(data: &Path) -> Result<(Config, String), i32> {
	if let Err(line) = require_token(data) {
		eprintln!("{line}");
		return Err(1);
	}
	let cfg = config(data, None);
	match client::conn::keep_fresh_at(
		&cfg,
		&token_path(data),
		&paths::device_key(data),
		|user, why| log::warn!("Couldn't renew {user}'s session: {why}"),
	)
	.await
	{
		Some(token) => Ok((cfg, token)),
		None => {
			eprintln!("{}", fmt::sign_in_line());
			Err(1)
		},
	}
}

#[cfg(test)]
mod tests {
	use std::{ffi::CString, os::unix::ffi::OsStrExt};

	use common::test_env::TmpDir;

	use super::*;

	/// The badge, on a real file. `.tmp/` rather than tmpfs on purpose:
	/// user xattrs are a filesystem feature, and the repo's disk has them
	/// where `/tmp` may not.
	fn badge(path: &Path, id: &str) -> bool {
		let at = CString::new(path.as_os_str().as_bytes()).unwrap();
		let name = CString::new("user.talebox.id").unwrap();
		// SAFETY: both strings are NUL-terminated and outlive the call, and
		// the value's length is what we hand over.
		let n = unsafe {
			libc::setxattr(at.as_ptr(), name.as_ptr(), id.as_ptr().cast(), id.len(), 0)
		};
		n == 0
	}

	/// R1: the verb that promised your node was keeping it deleted anything
	/// you named. A plain file wears no badge, so it is not ours to touch.
	#[test]
	fn rm_refuses_a_file_that_is_not_a_note() {
		let t = TmpDir::new("dacru_session", "rm_offmount");
		let mine = t.path().join("taxes.pdf");
		std::fs::write(&mine, b"a year of my life").unwrap();

		let why = note_at(&mine).expect_err("a plain file is not a note");
		assert!(
			why.contains("isn't a note in your mount"),
			"honest about what it is: {why}"
		);
		assert!(
			why.contains("your own files stay yours"),
			"and about what dacru won't do: {why}"
		);
		assert!(mine.exists(), "and it is still there");
	}

	/// The other half: a badged file *is* a note, and `rm` gets as far as
	/// asking. (The confirmation prompt itself reads stdin, which a test
	/// has none of — so this pins the check, which is the part R1 was
	/// missing.)
	#[test]
	fn rm_takes_a_badged_note() {
		let t = TmpDir::new_disk("dacru_session", "rm_badged");
		let note = t.path().join("trip.md");
		std::fs::write(&note, b"# Trip\n").unwrap();
		if !badge(&note, "konud_gabov") {
			eprintln!(
				"skipping: {} won't hold a user xattr on this filesystem",
				note.display()
			);
			return;
		}
		let found = note_at(&note).expect("a badged file is a note");
		assert_eq!(found, note.canonicalize().unwrap());
	}

	/// An id typed as-is is `restore`'s handle, not `rm`'s: `rm` deletes
	/// through the filesystem, so there has to be a file there.
	#[test]
	fn rm_refuses_a_bare_id() {
		let why = note_at(Path::new("konud_gabov")).expect_err("no such file");
		assert!(why.starts_with("Can't find"), "{why}");
	}

	/// R19: a legacy login writes the address before the token, both
	/// atomically, so the only in-between state a crash can leave is "signed
	/// out with a node remembered" — which is harmless, and which a second
	/// login fixes.
	/// **The link an admin actually hands out is a shape `--family` has to
	/// take.** The owner pasted `/pair?r=…&a=…` at it and got "isn't a
	/// 64-hex-digit family key or an invite" — a link that carries both halves,
	/// refused for not being one of the halves.
	#[test]
	fn a_pair_link_is_the_key_and_the_road_at_once() {
		let root = "88ae07bc8ef025d454f198e2941634b0a8e6154abcdf2f61d4db29ed6bce838c";
		let key = parse_family_key(root).expect("a key to compare against");

		// The box's own link, with the address percent-encoded as a browser
		// writes it
		let (got, at) = family_spec(&format!(
			"https://home.talebox.dev/pair?r={root}&a=https%3A%2F%2Fhome.talebox.dev"
		))
		.expect("a pair link reads");
		assert_eq!(got, key);
		assert_eq!(at.as_deref(), Some("https://home.talebox.dev"));

		// A code's spelling, and the first of several roads wins
		let (got, at) = family_spec(&format!(
			"talebox://pair?r={root}&a=http://192.168.1.5:4000&a=https://home.talebox.dev"
		))
		.expect("a scanned link reads");
		assert_eq!(got, key);
		assert_eq!(at.as_deref(), Some("http://192.168.1.5:4000"));

		// The invite's other spelling: `at` as a list
		let (got, at) = family_spec(&format!(
			"{{\"root\":\"{root}\",\"at\":[\"https://home.talebox.dev\"]}}"
		))
		.expect("a list of roads reads");
		assert_eq!(got, key);
		assert_eq!(at.as_deref(), Some("https://home.talebox.dev"));

		// A link whose root is not a key is refused by name, not half-way
			// through a login
		let why = family_spec("https://home.talebox.dev/pair?r=nope").unwrap_err();
		assert!(why.contains("64 hex"), "{why}");
		assert!(family_spec("https://home.talebox.dev/f/abc?r=1").is_err());
	}

	#[test]
	fn a_legacy_login_saves_the_node_before_the_token() {
		let t = TmpDir::new("dacru_session", "save");
		let data = t.path().join("dacru");
		save(&data, "https://tale.example", "a.token.here").unwrap();
		assert_eq!(
			std::fs::read_to_string(paths::node(&data)).unwrap(),
			"https://tale.example"
		);
		assert_eq!(
			FileToken::new(paths::token(&data)).get().as_deref(),
			Some("a.token.here")
		);
		// Neither writer leaves its scratch file behind
		assert!(!data.join("node.tmp").exists());
		assert!(!data.join("token.tmp").exists());
	}

	/// The crash window, spelled out: a node saved with no token is not a
	/// half-signed-in device, it is a signed-out one. With no active family
	/// the token's home is the legacy leaf and the saved address is still
	/// what every verb dials.
	#[test]
	fn a_node_with_no_token_reads_as_signed_out() {
		let t = TmpDir::new("dacru_session", "half");
		let data = t.path().join("dacru");
		std::fs::create_dir_all(&data).unwrap();
		atomic::write(&paths::node(&data), b"https://tale.example").unwrap();
		// `FileToken` is not `Debug`, so no `expect_err` here
		let Err(why) = require_token(&data) else {
			panic!("no token is no session");
		};
		assert_eq!(why, fmt::sign_in_line());
		// …and the node it remembered is still the node it dials
		assert_eq!(door_url(&data), "https://tale.example");
	}

	#[test]
	fn the_data_dir_ladder_prefers_the_flag() {
		let flagged = data_dir(Some(PathBuf::from("/somewhere/else")));
		assert_eq!(flagged, Path::new("/somewhere/else"));
	}
}
