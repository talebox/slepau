//! A `talebox` process, booted for real, shared by the suites that need more
//! than one of them.
//!
//! `one_binary.rs` grew the first copy of this and keeps it — it boots exactly
//! one node with a fixed env and asserts on shutdown, and rewriting it to go
//! through a builder would make the M3 config test depend on this file's
//! defaults. What the ceremony, recovery and revocation suites need instead is
//! *several* nodes, with different env per node, a live stdin (the join
//! ceremony reads an invite off it), and the first-boot gate switched on.
//!
//! **stdin has to be a terminal, not a pipe.** `first_boot::is_tty` is a
//! deliberate gate: a box that can't ask a human whether they wrote the
//! recovery passphrase down refuses to boot, and a box that can't ask "new
//! household or join?" assumes new household. A piped stdin therefore doesn't
//! drive a slower version of the ceremony — it drives a *different* one, and
//! the join path becomes unreachable. So [`Spawn::interactive`] allocates a
//! pty, which is what a human over SSH has and what the gate is written for.
//!
//! A binary that uses this must also declare `mod tmp;`.
//!
//! The vocabulary the suites actually assert in — `super_admin`, `login`,
//! `new_member`, `write_note`, `safety` — is [`api`], re-exported here so a
//! suite still writes `node::login(…)`. This file is the process: the pty,
//! the ports, the boot, and one HTTP request with no client library.

#![allow(dead_code)]

use std::{
	collections::BTreeMap,
	ffi::CStr,
	fs::File,
	io::{Read, Write},
	net::{Shutdown, TcpStream},
	os::fd::{AsRawFd, FromRawFd, OwnedFd},
	path::Path,
	process::{Child, Command, Output, Stdio},
	sync::{Arc, Mutex},
	thread::JoinHandle,
	time::{Duration, Instant},
};

use common::{
	federation::{Doc, Fed},
	utils::MutexRecover,
};
use pasetors::{
	keys::{AsymmetricKeyPair, Generate},
	version4::V4,
};
use pool::{head::NodeKey, release::RootKey};

use crate::tmp::TmpDir;

// One function per thing a human does through a screen. Glob-re-exported so
// `node::` stays the one name a suite has to know.
mod api;
pub use api::*;

/// How long a leg of a ceremony may take before a suite calls it broken.
///
/// Thirty seconds, because [`Spawn::start`] takes both taxes off: the joiner
/// polls five times a second instead of once every five (`TALEBOX_JOIN_POLL_MS`)
/// and argon2 runs at test cost (`ARGON2_LIGHT`). It was 120 s while a single
/// "not yet" cost five, and at that size a genuinely hung ceremony held a
/// thread for two minutes before it read red. A deadline nobody waits out is
/// worth having; one that turns a bug into a coffee break is not.
pub const CEREMONY: Duration = Duration::from_secs(30);

/// The box's first admin: the pair [`founded`] types at the terminal and
/// [`super_cookie`]/[`login_super`] sign in with. One source
/// (docs/dedup_2026-08-30.md 2.21) — the pair used to be hardcoded ~28×
/// across 15 files, and every copy only worked while it agreed with the
/// ceremony's typing below.
pub const SUPER: (&str, &str) = ("john12", "john12");

/// The suites' stock plain member: no caps, nothing of her own — the account
/// a revocation, a TTL or a scoped export is measured against
/// (docs/dedup_2026-08-30.md 2.21).
pub const GRANDMA: (&str, &str) = ("grandma", "grandma's pass");

/// A port nothing is listening on **and no other test process holds**.
///
/// [`common::test_env::free_port`] — one lease implementation for every
/// test binary in the workspace, so two `cargo test` runs on one machine
/// (two agents, one box) cannot be handed the same numbers. The history of
/// why the obvious bind-`:0` version is not enough is on that function.
pub use common::test_env::free_port;

/// Founds a gate-off box the way first boot would have: a root key, the
/// epoch-1 record it signs, and the node key that record names.
///
/// Sessions are box-signed and the record is the CA (`auth::session`), so a
/// box with no doc in force mints nothing — `auth::ends::mint` refuses by
/// name after the cutover. Every suite but the ceremony's boots past the
/// gate (`TALEBOX_FIRST_BOOT=0`), and this is the record the gate would have
/// signed for it.
///
/// Written only when there isn't one: a suite that tears a doc, or signs its
/// own over one, has to see *its* bytes on the next boot.
fn found_a_gate_off_box(dir: &Path, ports: &Ports) {
	if dir.join("pool/fed/doc.json").exists() {
		return;
	}
	let root = RootKey::load_or_mint(&dir.join("root.k"), &dir.join("root.pub"))
		.expect("a family root");
	let node = NodeKey::load_or_mint(&dir.join("node.k")).expect("a node key");
	let name = Doc::node_name(&node.public());
	// One road: this box's own door, so the record passes its own `check`
	// ("a record needs one box anyone can dial").
	let at = vec![format!("http://127.0.0.1:{}", ports.web)];
	Fed::open(&dir.join("pool"), root.public())
		.expect("a federation beside the pool")
		.sign(&root, &Doc::bootstrap_at(&name, node.public(), &name, at))
		.expect("the founding record to sign");
}

pub struct Ports {
	pub auth: u16,
	pub chunk: u16,
	pub kurji: u16,
	pub tavla: u16,
	pub vreji: u16,
	pub lanli: u16,
	pub progra: u16,
	pub web: u16,
}

impl Ports {
	pub fn ephemeral() -> Self {
		Self {
			auth: free_port(),
			chunk: free_port(),
			kurji: free_port(),
			tavla: free_port(),
			vreji: free_port(),
			lanli: free_port(),
			progra: free_port(),
			web: free_port(),
		}
	}
}

/// The one-binary env table, in one place (docs/dedup_2026-08-30.md 1.1).
/// [`Spawn::start`], `one_binary::boot` and `release::node_command_at` all
/// consume this and layer their deltas on top, instead of keeping a table
/// each — the copies had already drifted.
///
/// It is `config/talebox/dev.toml`'s shape with every path under `dir`: one
/// pool, one log, one gossip spool, and every per-service name carrying its
/// prefix. `config_audit::the_harness_env_table_tracks_the_shipped_config`
/// pins this key set against the shipped file, so a renamed key or a new
/// slepau fails a test instead of silently pointing a lane at a default
/// path — including the repo's real `keys/`.
///
/// Five keys here are ones the release suite's old copy omitted, now
/// inherited deliberately: `TALEBOX_DATA`, `K_ROOT` and `K_ROOT_PUB` keep
/// every key default inside `dir` (the release tests set the paths they
/// care about explicitly, so these only close escape hatches), and the two
/// test cadences `ARGON2_LIGHT`/`TALEBOX_JOIN_POLL_MS` are knobs on the
/// *shipped* loops, not alternative code paths — harmless to a suite that
/// never joins or seals escrow. The release suite passes unchanged on top
/// of them. `TOKIO_WORKER_THREADS` is not in the shipped config at all: it
/// is the test lane's cap on a runtime that would otherwise size itself to
/// the machine (see the table's comment on it).
///
/// `LANLI_*`/`PROGRA_*` are here for the other lane: a box built with
/// `--features lanli,progra` carries two more services, and without a
/// socket, a DB, a cache and a dataset apiece they would all take `Conf`'s
/// defaults and `check_collisions` would refuse the boot. The bare lane
/// reads none of them.
///
/// `TALEBOX_FIRST_BOOT` defaults to "0" because every consumer skips the
/// gate; [`Spawn::start`] overrides it when a ceremony is the point.
pub fn env_for(dir: &Path, ports: &Ports) -> Vec<(String, String)> {
	let p = |name: &str| dir.join(name).to_string_lossy().into_owned();
	let s = |port: u16| format!("127.0.0.1:{port}");
	[
		("LOG_LEVEL", "info".to_owned()),
		("TALEBOX_DATA", p("")),
		("K_PUBLIC", p("public.k")),
		("K_SECRET", p("secret.k")),
		("K_FAMILY", p("family.k")),
		("K_NODE", p("node.k")),
		("K_ROOT", p("root.k")),
		("K_ROOT_PUB", p("root.pub")),
		("REVOKED_PATH", p("revoked.json")),
		("DEVICES_PATH", p("devices.json")),
		("PUSH_PATH", p("push.json")),
		("DB_PATH_LOG", p("vreji_db")),
		("POOL_FOLDER", p("pool")),
		// Each box gets its own gossip spool; unset, the default is a bare
		// relative `pocket`, and the dev shell's own `.tmp/pocket` would
		// otherwise be inherited by every box at once.
		("POCKET_DIR", p("pocket")),
		// The supervisor's boot mark lands beside the binary; point it at
		// this run's folder so it doesn't accumulate next to the shared
		// `target/debug/talebox` that every test shares.
		("TALEBOX_BINARY", p("talebox")),
		("AUTH_SOCKET", s(ports.auth)),
		// The dataset each service seals under, said outright rather than
		// derived from `DB_PATH`'s filename (D4). The values are what the
		// derivation gave, so nothing a suite already sealed moves.
		("AUTH_POOL_DATASET", "auth".to_owned()),
		("AUTH_DB_PATH", p("auth.db.json")),
		("AUTH_CACHE_PATH", p("auth.cache.json")),
		("CHUNK_SOCKET", s(ports.chunk)),
		("CHUNK_POOL_DATASET", "chunk".to_owned()),
		("CHUNK_DB_PATH", p("chunk.db.json")),
		("CHUNK_CACHE_PATH", p("chunk.cache.json")),
		// kurji's names carry its own prefix, and its values carry the
		// `kurji` spelling the shipped config carries (docs/kurji.md seam 5;
		// the dataset rename of 2026-09-11). The two serving folders keep
		// their `media` names; they are not the dataset.
		("KURJI_SOCKET", s(ports.kurji)),
		("KURJI_POOL_DATASET", "kurji".to_owned()),
		("KURJI_DB_PATH", p("kurji.db.json")),
		("KURJI_CACHE_PATH", p("kurji.cache.json")),
		("KURJI_MEDIA_FOLDER", p("media")),
		("KURJI_CACHE_FOLDER", p("media_cache")),
		("TAVLA_SOCKET", s(ports.tavla)),
		// The dataset, said outright: tavla's spine has no DB_PATH for the
		// derivation to read, and the one binary's collision check holds it
		// to this name.
		("TAVLA_POOL_DATASET", "tavla".to_owned()),
		("TAVLA_DATA_FOLDER", p("tavla")),
		("VREJI_SOCKET", s(ports.vreji)),
		// lanli and progra are carried under `--features lanli,progra`, and
		// without their names a box built with them boots on `Conf`'s
		// defaults — one `db.json`, one `cache.json` and one `:4000` socket
		// for two services — and `check_collisions` refuses it. The bare
		// lane never looks, which is exactly why nobody did.
		("LANLI_SOCKET", s(ports.lanli)),
		("LANLI_POOL_DATASET", "lanli".to_owned()),
		("LANLI_DB_PATH", p("lanli.db.json")),
		("LANLI_CACHE_PATH", p("lanli.cache.json")),
		("PROGRA_SOCKET", s(ports.progra)),
		("PROGRA_POOL_DATASET", "progra".to_owned()),
		("PROGRA_DB_PATH", p("progra.db.json")),
		("PROGRA_CACHE_PATH", p("progra.cache.json")),
		("TALEBOX_WEB_SOCKET", s(ports.web)),
		("TALEBOX_WEB_DIST", p("dist")),
		("TALEBOX_FIRST_BOOT", "0".to_owned()),
		("RATE_LIMIT_FACTOR", "1000".to_owned()),
		// The test cadences. Each is a knob on the *shipped* loop, not an
		// alternative code path — see `pool::escrow::argon2_light`,
		// `first_boot::join_poll_interval` and `fed::transport::beacon_secs`
		// for why each exists. The beacon is the widest: at the shipped 20 s
		// a two-box convergence is tens of seconds of real waiting.
		("ARGON2_LIGHT", "1".to_owned()),
		("TALEBOX_JOIN_POLL_MS", "200".to_owned()),
		("TALEBOX_BEACON_SECS", "2".to_owned()),
		// One box needs four workers to overlap its few real-time waits.
		// Left unset, tokio sizes every runtime to the whole machine, and a
		// test lane starts a hundred boxes: 384 workers each is how a suite
		// spends its wall clock switching between threads. The one binary's
		// `main` builds its runtime without an explicit count, which is what
		// makes this env var the lever (`serve.rs`'s `new_multi_thread`).
		("TOKIO_WORKER_THREADS", "4".to_owned()),
	]
	.into_iter()
	.map(|(key, value)| (key.to_owned(), value))
	.collect()
}

/// **The box's Models list**, written where every process beside it reads it.
///
/// `common::knobs` reads a box's settings from its `knobs.json` —
/// `common::knobs::beside_the_pool` is `POOL_FOLDER`'s parent plus that name,
/// and no suite here sets `KNOBS_PATH` — so writing the file into `dir` (the
/// pool's parent: the box's own home) before the child boots is the whole of
/// telling a box which model does what. Nothing reads an env var for this any
/// more (`config/knobs.toml`'s Models group): a name the table doesn't have is
/// not a setting.
///
/// `dial` is one entry per job a suite points at a stub: the binding
/// (`common::models::JUDGE` and its siblings), the name to ask by, and the
/// address that answers. One catalogue row per name — a stub serving judgments
/// and embeddings is one row wearing both caps — and each row's cap is the
/// binding's own `cap` in `config/knobs.toml`, which is exactly what
/// `common::models::ask` holds it to. A job left out is left unbound: it asks
/// the thinking row and finds nobody, which is the honest *no model* a suite
/// that used to leave a `…_URL` unset now says with silence.
pub fn models(dir: &Path, dial: &[(&str, &str, &str)]) {
	let mut rows: BTreeMap<&str, (&str, Vec<&str>)> = BTreeMap::new();
	let mut bindings: BTreeMap<&str, &str> = BTreeMap::new();
	for (binding, name, url) in dial {
		let cap = common::knobs::schema()
			.of(binding)
			.unwrap_or_else(|| panic!("node::models: '{binding}' is not a model binding"))
			.cap
			.as_str();
		let row = rows.entry(name).or_insert((url, Vec::new()));
		if !row.1.contains(&cap) {
			row.1.push(cap);
		}
		bindings.insert(binding, name);
	}
	let mut said = serde_json::Map::new();
	said.insert(
		common::models::CATALOGUE.to_owned(),
		rows
			.into_iter()
			.map(
				|(name, (url, caps))| serde_json::json!({ "name": name, "url": url, "caps": caps }),
			)
			.collect::<Vec<_>>()
			.into(),
	);
	for (binding, name) in bindings {
		said.insert(binding.to_owned(), serde_json::json!(name));
	}
	std::fs::create_dir_all(dir).expect("a folder for the box's Models list");
	std::fs::write(
		dir.join("knobs.json"),
		serde_json::to_vec_pretty(&said).expect("the Models list to serialize"),
	)
	.expect("the box's knobs.json to be writable");
}

/// The CLI runners' env (docs/dedup_2026-08-30.md 1.5), built for
/// `env_clear()`: `PATH` is the one thing carried over, and every key and
/// the pool point inside `dir`. The four runners this replaced each
/// guarded against the dev shell's `keys/` with a different subset of
/// overrides — three of them were one inherited env var away from signing
/// with the developer's real keys.
pub fn cli_env(dir: &Path) -> Vec<(String, String)> {
	let p = |name: &str| dir.join(name).to_string_lossy().into_owned();
	[
		("PATH", std::env::var("PATH").unwrap_or_default()),
		("TALEBOX_DATA", p("")),
		("TALEBOX_FIRST_BOOT", "0".to_owned()),
		("POOL_FOLDER", p("pool")),
		// The road every one-shot CLI box is told it has. A record needs one
		// box anyone can dial (Wave 0's `check`), and this table has no ports
		// to name: these commands never bind the address, `doc init` just
		// records it, and the checkout nudges override it with the real one.
		("TALEBOX_ADDR", "http://127.0.0.1:4000".to_owned()),
		("K_FAMILY", p("family.k")),
		("K_NODE", p("node.k")),
		("K_ROOT", p("root.k")),
		("K_ROOT_PUB", p("root.pub")),
		("K_SECRET", p("secret.k")),
		("K_PUBLIC", p("public.k")),
		("K_RELEASE", p("release.k")),
		("K_RELEASE_PUB", p("release.pub")),
		("K_APK_KEYSTORE", p("apk-release.jks")),
		("K_APK_PASS", p("apk-release.pass")),
		// `escrow seal` at hostile settings is a wall-clock second and 256 MiB
		// per call. `env_clear` means the harness's copy of this doesn't reach
		// here, so it is set again — see `pool::escrow::argon2_light`.
		("ARGON2_LIGHT", "1".to_owned()),
	]
	.into_iter()
	.map(|(key, value)| (key.to_owned(), value))
	.collect()
}

/// One process invocation of the talebox CLI against a scratch `dir`,
/// exactly as a human would type it (docs/dedup_2026-08-30.md 1.5).
/// Suites needing extras build their own `Command` on [`cli_env`].
pub fn cli(dir: &Path, args: &[&str]) -> Output {
	let mut cmd = Command::new(env!("CARGO_BIN_EXE_talebox"));
	cmd.args(args).env_clear();
	for (key, value) in cli_env(dir) {
		cmd.env(key, value);
	}
	cmd.stdin(Stdio::null()).output().expect("talebox to run")
}

/// Hands a sidecar process the record in force, so a box-signed cookie
/// verifies there — `auth::session` reads `<pool>/fed/doc.json` behind
/// `K_ROOT_PUB`, and a sidecar that can't read the box's record refuses
/// every session the box mints as `403`.
///
/// The sidecar keeps its own pool (that separation is deliberate): the box's
/// `fed` is symlinked into it, so an epoch signed later is read live rather
/// than copied stale, and `K_ROOT_PUB` names the key the record verifies
/// against.
pub fn share_record_with(cmd: &mut Command, box_: &Node, pool_dir: &Path) {
	let fed = pool_dir.join("fed");
	std::fs::create_dir_all(pool_dir).unwrap();
	std::fs::remove_dir_all(&fed).ok();
	std::os::unix::fs::symlink(box_.file("pool/fed"), &fed).expect("the box's fed to link");
	cmd.env("K_ROOT_PUB", box_.file("root.pub"));
}

/// The re-exec trick, in one place (docs/dedup_2026-08-30.md 2.19): this
/// test binary run again, filtered down to exactly `test_fn` — a `#[test]`
/// that only acts when its guard env is set, so an ordinary suite run passes
/// it doing nothing. `--exact` is load-bearing and easy to forget: without
/// it a name that prefixes another runs both. The guard env rides in `envs`,
/// per suite; stdio and the kill-on-drop guard stay with the caller, which
/// is where the four consumers genuinely differ.
pub fn sidecar(test_fn: &str, envs: &[(&str, String)]) -> Command {
	let exe = std::env::current_exe().expect("this test binary knows itself");
	let mut cmd = Command::new(exe);
	cmd.args([test_fn, "--exact", "--nocapture"]);
	for (key, value) in envs {
		cmd.env(key, value);
	}
	cmd
}

/// A fresh boot, no TTY (docs/dedup_2026-08-30.md 2.22): `env_clear` so
/// the gate sees a genuinely fresh box — the dev shell exports `K_FAMILY`
/// and friends at the repo's own `keys/`, and first-boot must default them
/// into the data dir instead. The binary mints keys, opens the pool, then
/// refuses at the ceremony for want of a terminal.
pub fn fresh_boot(dir: &Path) -> Output {
	Command::new(env!("CARGO_BIN_EXE_talebox"))
		.env_clear()
		.env("PATH", std::env::var("PATH").unwrap_or_default())
		.env("TALEBOX_DATA", dir)
		.env("TALEBOX_WEB_SOCKET", format!("127.0.0.1:{}", free_port()))
		.stdin(Stdio::null())
		.output()
		.expect("talebox to run")
}

/// A dist with just enough in it to answer the paths the door answers.
/// The one copy (docs/dedup_2026-08-30.md 2.14): `one_binary`'s retired
/// duplicate also carried a module script, merged in — a superset costs the
/// other suites nothing.
pub fn fake_dist(root: &Path) {
	for (path, body) in [
		("talebox/home.html", "<h1>front door</h1>"),
		("chunk/home.html", "<h1>chunk home</h1>"),
		("chunk/index.abc.js", "export const a = 1;"),
		("auth/home.html", "<h1>auth home</h1>"),
		("login/index.html", "<h1>login</h1>"),
		("shell/shell.html", "<h1>shell</h1>"),
	] {
		let file = root.join(path);
		std::fs::create_dir_all(file.parent().unwrap()).unwrap();
		std::fs::write(file, body).unwrap();
	}
}

// ── a terminal ─────────────────────────────────────────────────────────

/// The write end of a pty, and the fd the child gets as stdin.
///
/// `ptsname_r` rather than `ptsname`: the latter returns a static buffer, and
/// cargo runs these tests on threads of one process.
struct Pty {
	master: File,
	slave: OwnedFd,
}

impl Pty {
	fn open() -> Self {
		unsafe {
			let master = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY);
			assert!(
				master >= 0,
				"posix_openpt: {}",
				std::io::Error::last_os_error()
			);
			let master = File::from_raw_fd(master);
			let fd = master.as_raw_fd();
			assert!(
				libc::grantpt(fd) == 0,
				"grantpt: {}",
				std::io::Error::last_os_error()
			);
			assert!(
				libc::unlockpt(fd) == 0,
				"unlockpt: {}",
				std::io::Error::last_os_error()
			);

			let mut name = [0i8; 128];
			assert!(
				libc::ptsname_r(fd, name.as_mut_ptr(), name.len()) == 0,
				"ptsname_r: {}",
				std::io::Error::last_os_error()
			);
			let slave = libc::open(
				CStr::from_ptr(name.as_ptr()).as_ptr(),
				libc::O_RDWR | libc::O_NOCTTY,
			);
			assert!(
				slave >= 0,
				"opening the pty slave: {}",
				std::io::Error::last_os_error()
			);

			// Echo off. Nothing reads the master, so echoed input would sit in
			// its buffer until a `say` blocked on a full pipe. Canonical mode
			// stays on — the gate reads whole lines.
			let mut term: libc::termios = std::mem::zeroed();
			if libc::tcgetattr(slave, &mut term) == 0 {
				term.c_lflag &= !libc::ECHO;
				libc::tcsetattr(slave, libc::TCSANOW, &term);
			}

			Self {
				master,
				slave: OwnedFd::from_raw_fd(slave),
			}
		}
	}
}

// ── a box ──────────────────────────────────────────────────────────────

/// A box to be. `env` overrides win, so a suite can point a joiner at a
/// different data dir or shorten a timeout without this file knowing why.
pub struct Spawn {
	dir: Arc<TmpDir>,
	ports: Ports,
	env: BTreeMap<String, String>,
	first_boot: bool,
	stdin: bool,
	/// Set when a household's PASETO keypair has to be shared with another
	/// box (promise 8: a session minted at one node verifies at another).
	public_key: Option<Vec<u8>>,
	secret_key: Option<Vec<u8>>,
}

impl Spawn {
	pub fn new(what: &str, test: &str) -> Self {
		let dir = TmpDir::new(what, test);
		for sub in ["", "vreji_db", "media", "media_cache", "dist"] {
			std::fs::create_dir_all(dir.join(sub)).unwrap();
		}
		fake_dist(&dir.join("dist"));
		Self {
			dir: Arc::new(dir),
			ports: Ports::ephemeral(),
			env: BTreeMap::new(),
			first_boot: false,
			stdin: false,
			public_key: None,
			secret_key: None,
		}
	}

	/// The *same box*, rebooted: same data dir, same ports, same env.
	///
	/// Not a new `Spawn` pointed at an old `TALEBOX_DATA` — that only moves one
	/// of the twenty paths and leaves the pool, the keys and the DBs in a fresh
	/// folder, which is a different box wearing the old one's name. The scratch
	/// dir is shared rather than copied, so it is removed once, by whichever
	/// `Node` outlives the other.
	pub fn again(node: &Node) -> Self {
		Self {
			dir: node.dir.clone(),
			ports: Ports {
				auth: node.ports.auth,
				chunk: node.ports.chunk,
				kurji: node.ports.kurji,
				tavla: node.ports.tavla,
				vreji: node.ports.vreji,
				lanli: node.ports.lanli,
				progra: node.ports.progra,
				web: node.ports.web,
			},
			env: node.env.clone(),
			first_boot: false,
			stdin: false,
			public_key: None,
			secret_key: None,
		}
	}

	pub fn env(mut self, key: &str, value: impl AsRef<str>) -> Self {
		self.env.insert(key.into(), value.as_ref().into());
		self
	}

	/// Runs the first-boot gate instead of skipping it. Off by default,
	/// matching every other integration suite: the gate mints and asks, and
	/// most tests want a box that is already past it.
	pub fn first_boot(mut self, on: bool) -> Self {
		self.first_boot = on;
		self
	}

	/// Gives the box a terminal, so a ceremony can be answered. Without this
	/// the gate takes the non-interactive branch — see the module docs.
	pub fn interactive(mut self) -> Self {
		self.stdin = true;
		self
	}

	/// The identity plane, shared. Two boxes with one PASETO keypair are two
	/// boxes in one family, which is what makes a session portable.
	pub fn keys_of(mut self, other: &Node) -> Self {
		self.public_key = Some(std::fs::read(other.dir.join("public.k")).unwrap());
		self.secret_key = Some(std::fs::read(other.dir.join("secret.k")).unwrap());
		self
	}

	pub fn path(&self, name: &str) -> String {
		self.dir.join(name).to_string_lossy().into_owned()
	}

	/// The box's own folder — what a helper writing a file the box reads at
	/// boot ([`models`]) needs, since `Spawn::start` consumes the builder.
	pub fn dir(&self) -> &Path { &self.dir }

	pub fn start(self) -> Node {
		// A box on the first-boot path has to look *fresh* to the gate, and
		// `is_fresh_box` reads `secret.k`. Pre-minting the PASETO pair here
		// would silently route every ceremony down `AlreadySetup` — no menu,
		// no join. So the gate mints its own unless a suite explicitly shares
		// a household's keys, which is a different claim and says so.
		match (&self.public_key, &self.secret_key) {
			(Some(pk), Some(sk)) => {
				std::fs::write(self.dir.join("public.k"), pk).unwrap();
				std::fs::write(self.dir.join("secret.k"), sk).unwrap();
			},
			_ if !self.first_boot => {
				let kp = AsymmetricKeyPair::<V4>::generate().unwrap();
				std::fs::write(self.dir.join("public.k"), kp.public.as_bytes()).unwrap();
				std::fs::write(self.dir.join("secret.k"), kp.secret.as_bytes()).unwrap();
			},
			_ => {},
		}

		if !self.first_boot {
			found_a_gate_off_box(&self.dir, &self.ports);
		}

		let mut cmd = Command::new(env!("CARGO_BIN_EXE_talebox"));
		// The shared table (docs/dedup_2026-08-30.md 1.1); the gate switch and
		// the suite's own overrides layer on top.
		for (key, value) in env_for(&self.dir, &self.ports) {
			cmd.env(key, value);
		}
		cmd
			.env(
				"TALEBOX_FIRST_BOOT",
				if self.first_boot { "1" } else { "0" },
			)
			.stdout(Stdio::piped())
			.stderr(Stdio::piped());
		for (key, value) in &self.env {
			cmd.env(key, value);
		}

		let pty = self.stdin.then(Pty::open);
		match &pty {
			Some(pty) => {
				let slave = pty.slave.try_clone().expect("dup the pty slave");
				cmd.stdin(Stdio::from(slave));
			},
			None => {
				cmd.stdin(Stdio::null());
			},
		}

		let mut child = cmd.spawn().expect("talebox to start");

		// Both pipes are drained continuously into one buffer. A server that
		// keeps printing would otherwise fill a 64K pipe and block forever,
		// and `wait_for_line` has to be callable more than once.
		let out = Arc::new(Mutex::new(String::new()));
		let drains = [
			child.stdout.take().map(|p| drain(p, out.clone())),
			child.stderr.take().map(|p| drain(p, out.clone())),
		];

		Node {
			child: Some(child),
			// The parent's own copy of the slave goes away here; the child
			// holds its dup. Dropping the master is then a real hangup.
			tty: pty.map(|p| p.master),
			out,
			drains,
			env: self.env,
			dir: self.dir,
			ports: self.ports,
		}
	}
}

/// How much of a box's output is kept. A node under test logs at `info` for
/// minutes at a time, and an unbounded buffer here is a leak with a slow fuse:
/// the ceremony suites hold several boxes at once for the length of a
/// walkthrough. The oldest bytes go first — every needle a test waits on is
/// recent by construction, and a panic wants the tail anyway.
const KEEP: usize = 1 << 20;

pub fn drain(
	mut pipe: impl Read + Send + 'static,
	into: Arc<Mutex<String>>,
) -> JoinHandle<()> {
	std::thread::spawn(move || {
		let mut buf = [0u8; 4096];
		while let Ok(read) = pipe.read(&mut buf) {
			if read == 0 {
				return;
			}
			let mut out = into.mlock();
			out.push_str(&String::from_utf8_lossy(&buf[..read]));
			if out.len() > KEEP * 2 {
				// On a char boundary, or `String::drain` panics on a multi-byte
				// log line.
				let mut cut = out.len() - KEEP;
				while cut < out.len() && !out.is_char_boundary(cut) {
					cut += 1;
				}
				out.drain(..cut);
			}
		}
	})
}

pub struct Node {
	child: Option<Child>,
	tty: Option<File>,
	out: Arc<Mutex<String>>,
	drains: [Option<JoinHandle<()>>; 2],
	env: BTreeMap<String, String>,
	/// Dropped after the child is reaped, so the folder goes away only once
	/// nothing is writing to it.
	pub dir: Arc<TmpDir>,
	pub ports: Ports,
}

impl Drop for Node {
	fn drop(&mut self) {
		if let Some(child) = self.child.as_mut() {
			child.kill().ok();
			child.wait().ok();
		}
	}
}

impl Node {
	/// The front door, as an `addr` an invite would carry.
	pub fn door(&self) -> String { format!("http://127.0.0.1:{}", self.ports.web) }

	/// Answers a ceremony question. One line, flushed — the gate reads with
	/// `lines()`, so a line without a newline hangs it forever.
	pub fn say(&mut self, line: &str) {
		let tty = self
			.tty
			.as_mut()
			.expect("a Node built without `.interactive()` has no terminal");
		writeln!(tty, "{line}").expect("the gate should still be reading");
		tty.flush().ok();
	}

	/// Closes the terminal, which is how a gate that reads one answer per run
	/// is told there are no more.
	pub fn stop_talking(&mut self) { self.tty.take(); }

	/// Everything the box has printed so far.
	pub fn output(&self) -> String { self.out.mlock().clone() }

	/// Blocks until the child exits, and hands back what it printed. The
	/// ceremony suites assert on this: a refusal a family can act on is a
	/// promise (13), so its wording is under test.
	pub fn wait_out(&mut self) -> (bool, String) {
		let mut child = self.child.take().expect("waited on twice");
		let status = child.wait().expect("the child should be reapable");
		for drain in self.drains.iter_mut() {
			if let Some(handle) = drain.take() {
				handle.join().ok();
			}
		}
		(status.success(), self.output())
	}

	/// Waits for `needle` to appear in the box's output, so a test can
	/// synchronize on a ceremony reaching a step instead of sleeping.
	///
	/// Substring, not line: the prompts are `print!` without a newline, which
	/// is exactly the moment a test needs to answer at.
	///
	/// The search happens under the lock. Cloning the buffer per poll is what
	/// a first draft does and it is quadratic in the length of the wait: a
	/// two-minute ceremony polls thousands of times, and copying a growing
	/// multi-megabyte buffer each time churns gigabytes and eventually takes
	/// the machine out.
	pub fn wait_for_line(&mut self, needle: &str, within: Duration) -> String {
		let found = poll(within, Duration::from_millis(100), || {
			if self.out.mlock().contains(needle) {
				return Some(());
			}
			// A box that exited is never going to print it. Read the corpse
			// here rather than waiting out the deadline for a process that is
			// already gone — a suite that takes thirty seconds to report a
			// crash is a suite nobody runs.
			if let Some(child) = self.child.as_mut()
				&& let Ok(Some(status)) = child.try_wait()
			{
				// Let the drains finish before quoting the output, or the
				// panic message is missing the last thing it printed.
				std::thread::sleep(Duration::from_millis(100));
				if self.out.mlock().contains(needle) {
					return Some(());
				}
				panic!(
					"the box exited ({status}) before printing {needle:?}:\n{}",
					self.output()
				);
			}
			None
		});
		assert!(
			found.is_some(),
			"waited {within:?} for {needle:?} and got:\n{}",
			self.output()
		);
		self.output()
	}

	/// Pulls the plug. Used as a positive control: whatever a test is watching
	/// for on a live connection has to happen when the box is simply gone, or
	/// the test is watching nothing.
	pub fn stop(&mut self) {
		if let Some(child) = self.child.as_mut() {
			child.kill().ok();
			child.wait().ok();
		}
	}

	/// **Switches the box off the way a family would**, and waits for it.
	///
	/// One SIGTERM saves every DB *and* seals it into the pool — the contract
	/// `one_binary.rs` pins. Anything that reads the pool from outside the
	/// process (an export, a kit, a drill) has to do this first, or it reads
	/// whatever the last periodic seal happened to catch. Waiting on a blob
	/// count instead does not work: a box seals empty DBs at boot, so there are
	/// blobs before there is any data.
	pub fn shut_down(&mut self) {
		let Some(child) = self.child.as_mut() else {
			return;
		};
		unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
		let status = child.wait().expect("the box should be reapable");
		for drain in self.drains.iter_mut() {
			if let Some(handle) = drain.take() {
				handle.join().ok();
			}
		}
		self.child = None;
		assert!(
			status.success(),
			"a graceful shutdown exits cleanly, and this one didn't — so nothing \
			 below can assume the DBs were saved or sealed:\n{}",
			self.output()
		);
	}

	/// A file inside the box's data dir.
	pub fn file(&self, rest: &str) -> std::path::PathBuf { self.dir.join(rest) }

	/// Is this box federated, and at what epoch? Read off disk rather than
	/// through the CLI, so a test can ask before the box is listening.
	pub fn epoch(&self) -> Option<u64> {
		let text = std::fs::read_to_string(self.dir.join("pool/fed/epoch.json")).ok()?;
		serde_json::from_str::<serde_json::Value>(&text)
			.ok()?
			.get("epoch")?
			.as_u64()
	}

	pub fn signed_doc(&self) -> Option<serde_json::Value> {
		let text = std::fs::read_to_string(self.dir.join("pool/fed/doc.json")).ok()?;
		serde_json::from_str(&text).ok()
	}

	/// Up = the front door answers `GET /`. The harness's one definition,
	/// picked deliberately (docs/dedup_2026-08-30.md 2.14/2.18): a bare TCP
	/// connect is not it — a box that accepts-then-panics connects fine (the
	/// retired `wait_door`). The two suites whose "up" is a different claim
	/// keep it as their own assertion where it belongs: `one_binary` sweeps
	/// every carried port (startup order is its subject), `release` wants
	/// `/version` == 200 through the router.
	pub fn waits_up(&self) { request(self.ports.web, "GET", "/", None, None); }
}

/// Blocks until `child` exits, `secs` at most (docs/dedup_2026-08-30.md
/// 2.15 — one retired copy hardcoded 30 s, the other took a parameter; the
/// parameter won, on the harness's own [`poll`]).
pub fn wait_for_exit(child: &mut Child, secs: u64) -> std::process::ExitStatus {
	poll(
		Duration::from_secs(secs),
		Duration::from_millis(100),
		|| child.try_wait().unwrap(),
	)
	.unwrap_or_else(|| panic!("talebox didn't exit in {secs}s"))
}

// ── the founding ceremony ──────────────────────────────────────────────

/// The founding path is four questions — "new household or join?", "where
/// does this box live?", "who's the first admin?" and "have you written the
/// passphrase down?" — and it is not optional: the gate refuses to boot a box
/// with no recovery path. So a suite that wants a founded box has to actually
/// perform the ceremony, which is what this does.
/// A box past its own first boot, **serving**, with [`SUPER`] as its super.
pub fn founded(what: &str, test: &str, env: &[(&str, &str)]) -> Node {
	let mut spawn = Spawn::new(what, test).first_boot(true).interactive();
	// The household question is asked only when nothing is configured, and the
	// dev env a test lane loads carries `POOL_HOUSEHOLD=home`; pin it empty
	// (unless a caller overrides it) so the ceremony below is the same four
	// questions whoever launched the suite.
	if !env.iter().any(|(key, _)| *key == "POOL_HOUSEHOLD") {
		spawn = spawn.env("POOL_HOUSEHOLD", "");
	}
	for (key, value) in env {
		spawn = spawn.env(key, value);
	}
	let mut box_ = spawn.start();
	box_.wait_for_line("What do we do?", CEREMONY);
	box_.say("1");
	// Where this box lives. A bare Enter takes the box's own derived name —
	// exactly what a non-interactive founding box records, so the helper's
	// boxes are the same shape either way.
	box_.wait_for_line("Where does this box live?", CEREMONY);
	box_.say("");
	// The doc at epoch 1 is what every federation assertion is a diff against.
	box_.wait_for_line("Record: signed, epoch 1", CEREMONY);
	// The box's first admin — the account every suite signs in with. Minted
	// here, at the terminal, so `/register` never answers on a founded box.
	box_.wait_for_line("User:", CEREMONY);
	box_.say(SUPER.0);
	// Twice: the password is typed blind, so the gate asks for it again.
	box_.wait_for_line("Pass:", CEREMONY);
	box_.say(SUPER.1);
	box_.wait_for_line("Again:", CEREMONY);
	box_.say(SUPER.1);
	// The one mandatory question. Anything but "got it" stops the boot.
	box_.wait_for_line("Type 'got it' to continue", CEREMONY);
	box_.say("got it");
	box_.wait_for_line("Recovery kit SEALED", CEREMONY);
	// The address is handed over *after* the ceremony, last — the order the
	// tale reads in (docs/tales/its_alive.md).
	box_.wait_for_line("Go here:", CEREMONY);
	box_.waits_up();
	box_
}

/// One HTTP/1.1 request, no client library, `(status, raw response text)`.
///
/// Two drift decisions from merging the suites' copies onto this one
/// (docs/dedup_2026-08-30.md 2.14), both deliberate:
/// - **`cookie` is the whole header value** (`auth=<token>`) — what
///   [`cookie_of`] hands back and what a browser resends. The retired
///   `one_binary::request_as` took a bare token and prepended `auth=`
///   itself; the browser shape won.
/// - **An empty reply is `(0, "")`, not a panic.** Accepted the connection,
///   then closed it without a status line: not garbage and not a status —
///   it is what a panicking handler looks like from the outside, so it gets
///   its own code and the caller gets to print the box's output beside it.
///   (The retired copy panicked; an assertion on a real status still fails
///   loudly against 0.)
pub fn request(
	port: u16,
	method: &str,
	path: &str,
	body: Option<&str>,
	cookie: Option<&str>,
) -> (u16, String) {
	let raw = raw_request(
		port,
		method,
		path,
		body.unwrap_or_default().as_bytes(),
		cookie,
	);
	let text = String::from_utf8_lossy(&raw).into_owned();
	if text.is_empty() {
		return (0, text);
	}
	let status = text
		.split_whitespace()
		.nth(1)
		.and_then(|v| v.parse().ok())
		.unwrap_or_else(|| panic!("{port} {path} answered garbage: {text:?}"));
	(status, text)
}

/// The wire once, for [`request`] and [`request_bytes`]: connect (an
/// eventually — a box still binding its listeners is not a box that is
/// down), send, read to close. `X-Real-IP` lives here and nowhere else now
/// (docs/dedup_2026-08-30.md 2.14): the services take their client IP from
/// it and refuse a request without one. nginx sets it; a request straight
/// at a port has always had to say it itself.
fn raw_request(
	port: u16,
	method: &str,
	path: &str,
	body: &[u8],
	cookie: Option<&str>,
) -> Vec<u8> {
	let mut stream = poll(Duration::from_secs(30), Duration::from_millis(100), || {
		TcpStream::connect(("127.0.0.1", port)).ok()
	})
	.unwrap_or_else(|| panic!("nothing answered on {port} within 30s"));
	stream.set_read_timeout(Some(Duration::from_secs(30))).ok();

	let cookie = cookie
		.map(|v| format!("Cookie: {v}\r\n"))
		.unwrap_or_default();
	let head = format!(
		"{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
		X-Real-IP: 127.0.0.1\r\n{cookie}\
		Content-Type: application/json\r\nContent-Length: {}\r\n\r\n",
		body.len()
	);
	stream.write_all(head.as_bytes()).unwrap();
	stream.write_all(body).unwrap();
	stream.flush().unwrap();
	let mut out = Vec::new();
	stream.read_to_end(&mut out).ok();
	stream.shutdown(Shutdown::Both).ok();
	out
}

/// What [`request_bytes`] hands back: the head parsed, the body untouched.
pub struct Response {
	pub status: u16,
	pub headers: Vec<(String, String)>,
	pub body: Vec<u8>,
}

impl Response {
	pub fn header(&self, name: &str) -> Option<&str> {
		self
			.headers
			.iter()
			.find(|(k, _)| k.eq_ignore_ascii_case(name))
			.map(|(_, v)| v.as_str())
	}

	pub fn text(&self) -> String { String::from_utf8_lossy(&self.body).into_owned() }
}

/// [`request`], but the reply stays bytes — a bundle is a packfile, an APK
/// is an APK, and `from_utf8_lossy` would quietly corrupt either. One copy
/// for what `release.rs`'s `Res` client and `progra.rs`'s `request_bytes`
/// each hand-rolled (docs/dedup_2026-08-30.md 2.14). Chunked bodies are
/// unframed: `Connection: close` still answers chunked when the length is a
/// stream's. Unlike [`request`], a reply with no head/body split panics —
/// the callers here are all past boot.
pub fn request_bytes(
	port: u16,
	method: &str,
	path: &str,
	body: Option<&[u8]>,
	cookie: Option<&str>,
) -> Response {
	let raw = raw_request(port, method, path, body.unwrap_or_default(), cookie);
	let split = raw
		.windows(4)
		.position(|w| w == b"\r\n\r\n")
		.unwrap_or_else(|| panic!("{port} {path} answered no whole response"));
	let head = String::from_utf8_lossy(&raw[..split]).into_owned();
	let mut lines = head.lines();
	let status = lines
		.next()
		.and_then(|line| line.split_whitespace().nth(1))
		.and_then(|v| v.parse().ok())
		.unwrap_or_else(|| panic!("{port} {path} answered garbage: {head:?}"));
	let headers: Vec<(String, String)> = lines
		.filter_map(|line| line.split_once(':'))
		.map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
		.collect();
	let mut body = raw[split + 4..].to_vec();
	if headers.iter().any(|(k, v)| {
		k.eq_ignore_ascii_case("transfer-encoding") && v.eq_ignore_ascii_case("chunked")
	}) {
		body = unchunk(&body);
	}
	Response {
		status,
		headers,
		body,
	}
}

fn unchunk(mut rest: &[u8]) -> Vec<u8> {
	let mut plain = Vec::new();
	loop {
		let line_end = rest
			.windows(2)
			.position(|w| w == b"\r\n")
			.expect("a chunk size line");
		let size =
			usize::from_str_radix(String::from_utf8_lossy(&rest[..line_end]).trim(), 16)
				.expect("a hex chunk size");
		rest = &rest[line_end + 2..];
		if size == 0 {
			return plain;
		}
		plain.extend_from_slice(&rest[..size]);
		rest = &rest[size + 2..];
	}
}

/// The body of an HTTP/1.1 response, parsed.
pub fn json(response: &str) -> serde_json::Value {
	let body = response
		.split_once("\r\n\r\n")
		.map(|(_, b)| b)
		.unwrap_or_default();
	serde_json::from_str(body).unwrap_or(serde_json::Value::Null)
}

/// The bare token inside an `auth=` cookie — what a service config or a
/// `dacru login` file wants, where a browser (and [`request`]) wants the
/// whole header value (docs/dedup_2026-08-30.md 2.17; the strip was typed
/// out 8×).
pub fn token_of(cookie: &str) -> &str {
	cookie.strip_prefix("auth=").expect("an auth cookie")
}

/// The `Set-Cookie` a login handed back, trimmed to what a browser resends.
pub fn cookie_of(response: &str) -> String {
	response
		.lines()
		.find(|line| line.to_ascii_lowercase().starts_with("set-cookie:"))
		.and_then(|line| line.split_once(':'))
		.map(|(_, v)| v.trim().split(';').next().unwrap_or("").to_owned())
		.unwrap_or_else(|| panic!("no Set-Cookie in:\n{response}"))
}

/// **The one deadline shape in this harness.** Calls `look` on `cadence`
/// until it answers `Some`, or the deadline passes.
///
/// Written once because the three places that wanted it — waiting for a
/// ceremony line, waiting for a port to answer, waiting for an assertion to
/// come true — each grew their own `Instant::now() + within` loop, and three
/// copies is three chances to write `<=` where `<` was meant. It is also the
/// rule `docs/testing.md` states: **deadlines are polls, not sleeps**, and a
/// named poll is what makes a bare `sleep` in a new test obvious.
pub fn poll<T>(
	within: Duration,
	cadence: Duration,
	mut look: impl FnMut() -> Option<T>,
) -> Option<T> {
	let deadline = Instant::now() + within;
	loop {
		if let Some(v) = look() {
			return Some(v);
		}
		if Instant::now() >= deadline {
			return None;
		}
		std::thread::sleep(cadence);
	}
}

/// Polls until `check` holds. The ceremonies are asynchronous by design — a
/// human clicks when a human clicks — so every assertion about one has to be
/// an eventually.
pub fn until(within: Duration, mut check: impl FnMut() -> bool) -> bool {
	poll(within, Duration::from_millis(250), || check().then_some(())).is_some()
}

/// Depth-first over everything under `root` that is not a directory,
/// handing each path to `f` (docs/dedup_2026-08-30.md 3.1 — the walk five
/// suites each grew by hand). By `file_type()`, so a symlink is handed to
/// `f` rather than followed; a missing `root` is an empty walk, matching
/// the "count what's there" callers.
pub fn visit(root: &Path, f: &mut dyn FnMut(&Path)) {
	let Ok(entries) = std::fs::read_dir(root) else {
		return;
	};
	for entry in entries.flatten() {
		let path = entry.path();
		if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
			visit(&path, f);
		} else {
			f(&path);
		}
	}
}
