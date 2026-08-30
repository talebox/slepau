//! **M3's acceptance item 2, against the real binary.**
//!
//! > *"pointing `stable` at a new build updates the node with one client
//! > blip; a crash-looping build rolls itself back and the vreji record
//! > says so"* — `docs/talebox_family.md`
//!
//! `pool` already pins the mechanism (`tests_release.rs`, with stand-in
//! executables). What is only provable from here is the **wiring**: that
//! the `talebox` process marks its boots, polls its channel, promotes,
//! shuts down *properly*, re-execs what it promoted, and rolls itself
//! back when it can't come up. So every test in this file publishes to a
//! throwaway pool with a throwaway root key and drives the real bin.
//!
//! The stand-in "new build" is a tiny shell script rather than another
//! copy of `talebox`: `exec` runs it, it says so on disk, and the test
//! ends. Two real talebox binaries taking turns would update each other
//! in a loop, which is the correct behavior and a useless test.
//!
//! `<dir>/talebox` is a **symlink** to the binary under test, so a
//! promote/rollback rename moves a symlink instead of copying a
//! quarter-gigabyte debug build. `rename` and `is_file()` behave
//! identically either way, which is all the supervisor touches.

use std::{
	fs,
	io::{Read, Write},
	net::{Shutdown, TcpListener, TcpStream},
	os::unix::fs::symlink,
	path::Path,
	process::{Child, Command, Output, Stdio},
	time::{Duration, Instant},
};

use pasetors::{
	keys::{AsymmetricKeyPair, Generate},
	version4::V4,
};
use pool::release::{
	Boots, Channel, Kind, NewArtifact, PublishOptions, RootKey, STABLE, host_target,
	version_number,
};

use crate::tmp::TmpDir;

/// What this build says it is — the same string the binary stamps into
/// `--version` and into every boot mark.
const VERSION: &str = env!("CARGO_PKG_VERSION");

// ── scaffolding ────────────────────────────────────────────────────────

/// A directory of our own: removed by every test that passes, left where
/// it is by one that doesn't, which is when you want it.
fn tmp(name: &str) -> TmpDir { TmpDir::new("release", name) }

fn free_port() -> u16 {
	TcpListener::bind("127.0.0.1:0")
		.unwrap()
		.local_addr()
		.unwrap()
		.port()
}

struct Ports {
	auth: u16,
	chunk: u16,
	media: u16,
	tavla: u16,
	vreji: u16,
	web: u16,
}

impl Ports {
	fn pick() -> Self {
		Self {
			auth: free_port(),
			chunk: free_port(),
			media: free_port(),
			tavla: free_port(),
			vreji: free_port(),
			web: free_port(),
		}
	}
}

/// Everything the node needs on disk before it can boot: the folders, the
/// PASETO pair, a pool with its keyring already minted (so the test and
/// the node open the *same* pool), and `<dir>/talebox` pointing at the
/// binary under test.
fn scaffold(dir: &Path) {
	for sub in ["vreji_db", "media", "media_cache", "dist"] {
		fs::create_dir_all(dir.join(sub)).unwrap();
	}
	// sonnerie wants an (empty) main db file to exist before anything can
	// write to it; `common::sonnerie::init` makes one at vreji's boot. A
	// node old enough to have promoted a build has therefore always had
	// one, which is what lets the crash-loop path write its record before
	// any service has started.
	fs::write(dir.join("vreji_db/main"), "").unwrap();
	let kp = AsymmetricKeyPair::<V4>::generate().unwrap();
	fs::write(dir.join("public.k"), kp.public.as_bytes()).unwrap();
	fs::write(dir.join("secret.k"), kp.secret.as_bytes()).unwrap();
	symlink(env!("CARGO_BIN_EXE_talebox"), dir.join("talebox")).unwrap();
	drop(open_pool(dir));
}

fn open_pool(dir: &Path) -> pool::Pool {
	pool::Pool::open_at(dir.join("pool"), &dir.join("family.k"), &dir.join("node.k"))
		.unwrap()
}

/// The one-binary env, as `config/talebox/dev.toml` writes it: one pool,
/// one log, and every per-service name carrying its prefix.
///
/// `TALEBOX_BINARY` points the supervisor at this folder's `talebox`, so
/// `.next`, `.prev` and `.boots.json` land here instead of beside the
/// shared `target/debug/talebox`.
fn node_command(dir: &Path, ports: &Ports) -> Command {
	let mut cmd = node_command_at(Path::new(env!("CARGO_BIN_EXE_talebox")), dir, ports);
	cmd.env("TALEBOX_BINARY", dir.join("talebox"));
	cmd
}

/// [`node_command`] with the program spelled out and **no**
/// `TALEBOX_BINARY` — the node finds itself by `current_exe()`, the way a
/// real box under a plain systemd unit does.
fn node_command_at(program: &Path, dir: &Path, ports: &Ports) -> Command {
	let p = |name: &str| dir.join(name).to_string_lossy().into_owned();
	let mut cmd = Command::new(program);
	cmd
		.env("LOG_LEVEL", "info")
		.env("K_PUBLIC", p("public.k"))
		.env("K_SECRET", p("secret.k"))
		.env("K_FAMILY", p("family.k"))
		.env("K_NODE", p("node.k"))
		.env("K_RELEASE_PUB", p("release.pub"))
		.env("REVOKED_PATH", p("revoked.json"))
		.env("DEVICES_PATH", p("devices.json"))
		.env("DB_PATH_LOG", p("vreji_db"))
		.env("POOL_FOLDER", p("pool"))
		.env("TALEBOX_FIRST_BOOT", "0")
		.env("AUTH_SOCKET", format!("127.0.0.1:{}", ports.auth))
		.env("AUTH_DB_PATH", p("auth.db.json"))
		.env("AUTH_CACHE_PATH", p("auth.cache.json"))
		.env("AUTH_DB_BACKUP_FOLDER", p("auth_back"))
		.env("CHUNK_SOCKET", format!("127.0.0.1:{}", ports.chunk))
		.env("CHUNK_DB_PATH", p("chunk.db.json"))
		.env("CHUNK_CACHE_PATH", p("chunk.cache.json"))
		.env("CHUNK_DB_BACKUP_FOLDER", p("chunk_back"))
		.env("MEDIA_SOCKET", format!("127.0.0.1:{}", ports.media))
		.env("MEDIA_DB_PATH", p("media.db.json"))
		.env("MEDIA_CACHE_PATH", p("media.cache.json"))
		.env("MEDIA_DB_BACKUP_FOLDER", p("media_back"))
		.env("MEDIA_MEDIA_FOLDER", p("media"))
		.env("MEDIA_CACHE_FOLDER", p("media_cache"))
		.env("TAVLA_SOCKET", format!("127.0.0.1:{}", ports.tavla))
		.env("TAVLA_DATA_FOLDER", p("tavla"))
		.env("VREJI_SOCKET", format!("127.0.0.1:{}", ports.vreji))
		.env("TALEBOX_WEB_SOCKET", format!("127.0.0.1:{}", ports.web))
		.env("TALEBOX_WEB_DIST", p("dist"))
		.env("RATE_LIMIT_FACTOR", "1000");
	cmd
}

struct Node {
	child: Child,
	web: u16,
}

impl Drop for Node {
	fn drop(&mut self) {
		self.child.kill().ok();
		self.child.wait().ok();
	}
}

impl Node {
	/// Boots and waits until the web listener answers, so every assertion
	/// below is about behavior rather than about startup order.
	fn up(mut cmd: Command, web: u16) -> Self {
		let node = Node {
			child: cmd.spawn().expect("talebox to start"),
			web,
		};
		let deadline = Instant::now() + Duration::from_secs(60);
		while Instant::now() < deadline {
			if let Some(res) = try_request(web, "GET", "/version") {
				if res.status == 200 {
					return node;
				}
			}
			std::thread::sleep(Duration::from_millis(100));
		}
		panic!("talebox never came up on {web}");
	}

	fn get(&self, path: &str) -> Res { request(self.web, "GET", path) }
	fn head(&self, path: &str) -> Res { request(self.web, "HEAD", path) }
}

// ── the smallest HTTP client that can check a download ─────────────────

struct Res {
	status: u16,
	headers: Vec<(String, String)>,
	body: Vec<u8>,
}

impl Res {
	fn header(&self, name: &str) -> Option<&str> {
		self
			.headers
			.iter()
			.find(|(k, _)| k.eq_ignore_ascii_case(name))
			.map(|(_, v)| v.as_str())
	}
	fn text(&self) -> String { String::from_utf8_lossy(&self.body).into_owned() }
}

fn try_request(port: u16, method: &str, path: &str) -> Option<Res> {
	let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
	stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
	let req = format!(
		"{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
		X-Real-IP: 127.0.0.1\r\n\r\n"
	);
	stream.write_all(req.as_bytes()).ok()?;
	stream.flush().ok()?;
	let mut raw = Vec::new();
	stream.read_to_end(&mut raw).ok()?;
	stream.shutdown(Shutdown::Both).ok();

	// `\r\n\r\n` splits head from body; the body may be an APK, so it stays
	// bytes and only the head is ever treated as text
	let split = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
	let head = String::from_utf8_lossy(&raw[..split]).into_owned();
	let mut lines = head.lines();
	let status = lines.next()?.split_whitespace().nth(1)?.parse().ok()?;
	let headers = lines
		.filter_map(|line| line.split_once(':'))
		.map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
		.collect();
	Some(Res {
		status,
		headers,
		body: raw[split + 4..].to_vec(),
	})
}

fn request(port: u16, method: &str, path: &str) -> Res {
	try_request(port, method, path)
		.unwrap_or_else(|| panic!("{port} {method} {path} answered garbage"))
}

// ── publishing ─────────────────────────────────────────────────────────

/// A stand-in build: an executable that says it ran and stops.
fn fake_build(path: &Path, marker: &Path) {
	// `trap '' HUP` keeps the stand-in faithful to the build it stands in
	// for: the real talebox swallows HUP its whole life, while sh's default
	// disposition is death — and the nudge test's HUP spray once caught the
	// exec'd successor in its startup window and killed it marker-less.
	fs::write(
		path,
		format!(
			"#!/bin/sh\ntrap '' HUP\n\
			echo '[fake] the new build is running' >&2\n\
			printf ran > {:?}\n",
			marker
		),
	)
	.unwrap();
}

/// Seals `artifacts` into `dir`'s pool and root-signs a channel head.
///
/// The root key is minted here and nowhere else, so no test can be
/// satisfied by the repo's real `keys/`.
fn publish(dir: &Path, channel: &str, version: &str, artifacts: Vec<NewArtifact>) {
	let pool = open_pool(dir);
	let root = RootKey::load_or_mint(&dir.join("release.k"), &dir.join("release.pub"))
		.expect("a throwaway root key");
	let channel = Channel::open(&pool, root.public(), channel).unwrap();
	channel
		.publish(&root, &PublishOptions {
			version: version.into(),
			artifacts,
			notes: "published by tests/release.rs".into(),
			..Default::default()
		})
		.expect("publish");
}

fn artifact(kind: Kind, target: &str, path: &Path, name: &str) -> NewArtifact {
	NewArtifact {
		kind,
		target: target.into(),
		path: path.to_owned(),
		name: Some(name.into()),
	}
}

fn boots(dir: &Path) -> Boots {
	serde_json::from_slice(&fs::read(dir.join("talebox.boots.json")).expect("boot state"))
		.expect("boot state parses")
}

/// The five columns of the newest record under `key`, from the node's own
/// log. `None` when it never wrote one.
fn record(dir: &Path, key: &str) -> Option<[u64; 5]> {
	let db = sonnerie::DatabaseReader::new(&dir.join("vreji_db")).ok()?;
	let last = db.get(key).into_iter().last()?;
	Some([
		last.get::<u64>(0),
		last.get::<u64>(1),
		last.get::<u64>(2),
		last.get::<u64>(3),
		last.get::<u64>(4),
	])
}

fn wait_for_exit(child: &mut Child, secs: u64) -> std::process::ExitStatus {
	let deadline = Instant::now() + Duration::from_secs(secs);
	loop {
		match child.try_wait().unwrap() {
			Some(status) => return status,
			None if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(100)),
			None => panic!("talebox didn't exit in {secs}s"),
		}
	}
}

fn stderr(out: &Output) -> String { String::from_utf8_lossy(&out.stderr).into_owned() }

// ── E point 5: the node serves the family's own APK ────────────────────

/// One boot, the whole release lane: nothing published, then something.
///
/// The channel is read per request, so a head that moves while the node is
/// up is picked up without a restart — which is also how a phone that
/// checks twice sees a new version.
#[test]
fn the_node_serves_the_release_lane_and_says_no_to_what_it_never_built() {
	let dir = tmp("lane");
	scaffold(&dir);
	// A root key with nothing published under it yet: the node needs
	// `release.pub` to exist before it can 404 for the right reason
	RootKey::load_or_mint(&dir.join("release.k"), &dir.join("release.pub")).unwrap();

	let ports = Ports::pick();
	let web = ports.web;
	let node = Node::up(node_command(&dir, &ports), web);

	// ── an unpublished channel has nothing to hand out ─────────────────
	let res = node.get("/release/latest");
	assert_eq!(res.status, 404, "{}", res.text());
	assert!(
		res.text().contains("has never been published to"),
		"and it says why: {}",
		res.text()
	);
	assert_eq!(node.get("/release/apk").status, 404);

	// ── now point the channel at something ─────────────────────────────
	let apk = dir.join("talebox.apk");
	fs::write(&apk, b"PK\x03\x04 not really an apk, but it is these bytes").unwrap();
	let bin = dir.join("built-talebox");
	fake_build(&bin, &dir.join("unused"));
	// The pacman repo: the package rides as the desktop bundle, the
	// repo-add db as `arch` — what `release publish --desktop` seals
	let pkg_name = "talebox-app-9.9.9-1-x86_64.pkg.tar.zst";
	let pkg = dir.join(pkg_name);
	fs::write(&pkg, b"(zst) not really a package, but it is these bytes").unwrap();
	let db = dir.join("talebox.db");
	fs::write(&db, b"(tar.gz) what repo-add wrote").unwrap();
	publish(&dir, STABLE, "9.9.9", vec![
		artifact(Kind::Apk, "android", &apk, "talebox.apk"),
		artifact(Kind::Node, &host_target(), &bin, "talebox"),
		artifact(Kind::Desktop, &host_target(), &pkg, pkg_name),
		artifact(Kind::Arch, "x86_64", &db, "talebox.db"),
	]);

	// The document a phone compares its own versionName against
	let res = node.get("/release/latest");
	assert_eq!(res.status, 200, "{}", res.text());
	let latest: serde_json::Value = serde_json::from_slice(&res.body).expect("json");
	assert_eq!(latest["version"], "9.9.9");
	assert_eq!(latest["channel"], STABLE);
	assert!(
		latest["artifacts"]
			.as_array()
			.unwrap()
			.iter()
			.any(|a| a["kind"] == "apk" && a["target"] == "android" && a["digest"].is_string()),
		"per artifact kind/target/name/bytes/digest: {latest}"
	);

	// ── the APK itself ─────────────────────────────────────────────────
	let want = fs::read(&apk).unwrap();
	let res = node.get("/release/apk");
	assert_eq!(res.status, 200, "{}", res.text());
	assert_eq!(res.body, want, "byte for byte what was published");
	assert_eq!(
		res.header("content-type"),
		Some("application/vnd.android.package-archive"),
		"or Android won't offer to install it"
	);
	assert_eq!(
		res.header("content-length"),
		Some(want.len().to_string().as_str())
	);
	assert_eq!(
		res.header("content-disposition"),
		Some("attachment; filename=\"talebox-9.9.9.apk\"")
	);
	let digest = format!("\"{}\"", hex::encode(blake3_of(&want)));
	assert_eq!(
		res.header("etag"),
		Some(digest.as_str()),
		"the plaintext digest the head carries"
	);

	// HEAD: the same headers, no body — a phone checking before it spends
	// the bytes
	let hd = node.head("/release/apk");
	assert_eq!(hd.status, 200);
	assert!(hd.body.is_empty(), "HEAD carries no body");
	for name in [
		"content-type",
		"content-length",
		"content-disposition",
		"etag",
	] {
		assert_eq!(
			hd.header(name),
			res.header(name),
			"HEAD and GET disagree about {name}"
		);
	}

	// ── the general form, and the two ways it 404s ─────────────────────
	let res = node.get(&format!("/release/artifact/node/{}", host_target()));
	assert_eq!(res.status, 200, "{}", res.text());
	assert_eq!(res.body, fs::read(&bin).unwrap());
	assert_eq!(
		res.header("content-disposition"),
		Some("attachment; filename=\"talebox\""),
		"a node binary keeps the name it was published under"
	);

	let res = node.get("/release/artifact/apk/ios");
	assert_eq!(res.status, 404);
	assert!(
		res.text().contains("carries no apk artifact for ios")
			&& res.text().contains("apk/android"),
		"a 404 says what the release does have: {}",
		res.text()
	);

	let res = node.get("/release/artifact/floppy/android");
	assert_eq!(res.status, 404);
	assert!(
		res.text().contains("not an artifact kind"),
		"and names the kinds there are: {}",
		res.text()
	);

	// ── the pacman repo: `Server = https://<home>/release/arch` ────────
	// pacman fetches the db, then the package by the filename the db names
	let res = node.get("/release/arch/talebox.db");
	assert_eq!(res.status, 200, "{}", res.text());
	assert_eq!(res.body, fs::read(&db).unwrap());
	let res = node.get(&format!("/release/arch/{pkg_name}"));
	assert_eq!(res.status, 200, "{}", res.text());
	assert_eq!(res.body, fs::read(&pkg).unwrap());
	// …and probes for a detached signature, which `SigLevel = Optional`
	// lets it shrug off
	assert_eq!(node.get("/release/arch/talebox.db.sig").status, 404);
	// A node binary is not the repo's to hand out, even by its real name
	assert_eq!(node.get("/release/arch/talebox").status, 404);

	drop(node);
}

fn blake3_of(bytes: &[u8]) -> [u8; 32] {
	// The same number `b3sum` prints, via the address type's own hasher
	*pool::seal::Address::of(bytes).as_bytes()
}

// ── E point 3: the node updates itself ─────────────────────────────────

/// *"Pointing `stable` at a new build updates the node with one client
/// blip."*
///
/// The blip is the point: the node does not exec where it noticed. It
/// asks for the ordinary shutdown, every service drains and seals, the
/// DBs land on disk, and only then is the process replaced — so this test
/// checks the saved DBs and the sealed heads as well as the new binary.
#[test]
fn the_channel_moves_and_the_node_updates_itself() {
	let dir = tmp("update");
	scaffold(&dir);

	let marker = dir.join("the-new-build-ran");
	let bin = dir.join("built-talebox");
	fake_build(&bin, &marker);
	publish(&dir, "canary", "9.9.9", vec![artifact(
		Kind::Node,
		&host_target(),
		&bin,
		"talebox",
	)]);

	let ports = Ports::pick();
	let web = ports.web;
	let mut cmd = node_command(&dir, &ports);
	cmd
		.env("TALEBOX_UPDATE", "canary")
		.env("TALEBOX_UPDATE_SECS", "1")
		.stderr(Stdio::piped());
	let mut node = Node::up(cmd, web);

	// It came up on this build first, and said so
	assert_eq!(boots(&dir).version, VERSION);
	assert_eq!(node.get("/version").status, 200);

	// …and then noticed the channel. One poll a second, so this is a
	// couple of ticks plus a graceful shutdown.
	let status = wait_for_exit(&mut node.child, 60);
	let out = node
		.child
		.stderr
		.take()
		.map(|mut e| {
			let mut s = String::new();
			e.read_to_string(&mut s).ok();
			s
		})
		.unwrap_or_default();
	assert!(status.success(), "the update exits cleanly:\n{out}");

	assert!(
		marker.is_file(),
		"the promoted build is what is running now:\n{out}"
	);
	assert_eq!(
		fs::read(dir.join("talebox")).unwrap(),
		fs::read(&bin).unwrap(),
		"9.9.9 is in place"
	);
	assert!(
		fs::symlink_metadata(dir.join("talebox.prev"))
			.unwrap()
			.file_type()
			.is_symlink(),
		"and the build it replaced is kept beside it"
	);
	assert!(
		!dir.join("talebox.next").exists(),
		"nothing staged is left over"
	);

	let boots = boots(&dir);
	assert_eq!(boots.version, "9.9.9");
	assert_eq!(boots.previous.as_deref(), Some(VERSION));

	// The blip, not the crash: everything was saved and sealed on the way
	// through, exactly as a SIGTERM would have
	for name in ["auth", "chunk", "media"] {
		assert!(
			dir.join(format!("{name}.db.json")).is_file(),
			"{name}'s DB was saved before the exec"
		);
	}
	let pool = open_pool(&dir);
	for dataset in ["auth", "chunk"] {
		assert!(
			pool.latest_head(dataset).unwrap().is_some(),
			"'{dataset}' was sealed before the exec"
		);
	}
	drop(pool);

	// …and the node's own account of why it is running different software.
	// `log_node_now`, because an `exec` doesn't flush the queued writer —
	// with `log_node` this record was lost about half the time.
	let values = record(&dir, "release_update")
		.unwrap_or_else(|| panic!("no release_update record:\n{out}"));
	assert_eq!(values[0], version_number(VERSION), "version from");
	assert_eq!(values[1], version_number("9.9.9"), "version to");
	assert!(values[2] > 0, "when");
}

/// The same update with **nobody telling the node where it lives**: no
/// `TALEBOX_BINARY`, the way a plain systemd unit runs it.
///
/// This pins the finish line. A promote renames the running inode to
/// `<binary>.prev`, and `/proc/self/exe` follows the inode — so a re-exec
/// that resolves its own path *after* the promote runs the build it just
/// replaced, under the rollback name. A real box walked itself down a
/// `.prev.prev…` chain this way, one 160 MiB download per poll, while
/// every test in this file was masked by `TALEBOX_BINARY`.
///
/// `<dir>/talebox` is a **hardlink** here, not the scaffold's symlink:
/// `current_exe()` resolves a symlink to its target, and the point is to
/// boot a process whose own name is inside this folder.
#[test]
fn the_node_updates_itself_where_it_stands() {
	let dir = tmp("update_unaided");
	scaffold(&dir);
	fs::remove_file(dir.join("talebox")).unwrap();
	fs::hard_link(env!("CARGO_BIN_EXE_talebox"), dir.join("talebox"))
		.expect("a hardlink (same filesystem as target/)");

	let marker = dir.join("the-new-build-ran");
	let bin = dir.join("built-talebox");
	fake_build(&bin, &marker);
	publish(&dir, "canary", "9.9.9", vec![artifact(
		Kind::Node,
		&host_target(),
		&bin,
		"talebox",
	)]);

	let ports = Ports::pick();
	let web = ports.web;
	let mut cmd = node_command_at(&dir.join("talebox"), &dir, &ports);
	cmd
		.env("TALEBOX_UPDATE", "canary")
		.env("TALEBOX_UPDATE_SECS", "1")
		.stderr(Stdio::piped());
	let mut node = Node::up(cmd, web);

	let status = wait_for_exit(&mut node.child, 60);
	let out = node
		.child
		.stderr
		.take()
		.map(|mut e| {
			let mut s = String::new();
			e.read_to_string(&mut s).ok();
			s
		})
		.unwrap_or_default();
	assert!(status.success(), "the update exits cleanly:\n{out}");
	assert!(
		marker.is_file(),
		"the promoted build is what ran — not the old inode under its \
		 rollback name:\n{out}"
	);
	assert_eq!(
		fs::read(dir.join("talebox")).unwrap(),
		fs::read(&bin).unwrap(),
		"9.9.9 is in place under the node's own name"
	);
	assert_eq!(boots(&dir).version, "9.9.9");
}

/// *"A deploy shouldn't wait for the timer."* The poll loop sleeps
/// `TALEBOX_UPDATE_SECS` between looks — an hour by default — and
/// `release deploy` ends with a SIGHUP so the box it just fed takes the
/// release now. With the interval set to an hour, only the nudge can
/// explain an update inside the minute.
#[test]
fn a_nudge_ends_the_wait_for_the_next_tick() {
	let dir = tmp("nudge");
	scaffold(&dir);

	let marker = dir.join("the-new-build-ran");
	let bin = dir.join("built-talebox");
	fake_build(&bin, &marker);
	publish(&dir, "canary", "9.9.9", vec![artifact(
		Kind::Node,
		&host_target(),
		&bin,
		"talebox",
	)]);

	let ports = Ports::pick();
	let web = ports.web;
	let mut cmd = node_command(&dir, &ports);
	cmd
		.env("TALEBOX_UPDATE", "canary")
		.env("TALEBOX_UPDATE_SECS", "3600")
		.stderr(Stdio::piped());
	let mut node = Node::up(cmd, web);
	let pid = node.child.id().to_string();

	// Sent until one lands past the loop's registration; each is either the
	// nudge or swallowed by the node's always-on HUP listener, never fatal
	// — *while the node is the one running*. The spray stops at the install
	// record (written before the re-exec): past that point a HUP could land
	// on the successor's startup window, where exec has reset dispositions
	// and even the real build is briefly bare. Under a loaded machine that
	// window stretched to whole ticks, and the spray was killing the fake
	// build before it wrote its marker — only ever under the full suite.
	let deadline = Instant::now() + Duration::from_secs(60);
	loop {
		let installed = fs::read(dir.join("talebox.boots.json"))
			.ok()
			.and_then(|b| serde_json::from_slice::<Boots>(&b).ok())
			.is_some_and(|b| b.version == "9.9.9");
		if installed || node.child.try_wait().unwrap().is_some() {
			break;
		}
		assert!(
			Instant::now() < deadline,
			"an hour-long interval was never cut short"
		);
		Command::new("kill")
			.args(["-HUP", &pid])
			.status()
			.expect("kill to run");
		std::thread::sleep(Duration::from_millis(500));
	}
	let status = wait_for_exit(&mut node.child, 60);
	let out = node
		.child
		.stderr
		.take()
		.map(|mut e| {
			let mut s = String::new();
			e.read_to_string(&mut s).ok();
			s
		})
		.unwrap_or_default();
	assert!(status.success(), "the nudged update exits cleanly:\n{out}");
	assert!(marker.is_file(), "the promoted build ran:\n{out}");
	assert!(
		out.contains("Nudged"),
		"it was the nudge, not the timer:\n{out}"
	);
	assert_eq!(boots(&dir).version, "9.9.9");
}

// ── E point 3, the other half: it rolls itself back ────────────────────

/// *"A deliberately broken build rolls back without a human, and the
/// vreji record says so."*
///
/// The broken build is this binary, given an env it refuses: one
/// unprefixed `DB_PATH` for five services, which `check_collisions`
/// panics on. That is a real boot failure of the real binary, three times
/// inside the grace window — the supervisor's own definition of a
/// crash-loop — and the kept build is a stand-in that says it ran.
///
/// Seeded: `<dir>/talebox.prev` and the `previous` field, which is what a
/// promote leaves behind. The crash-loop itself is not seeded.
#[test]
fn a_crash_looping_build_rolls_itself_back_and_the_record_says_so() {
	let dir = tmp("rollback");
	scaffold(&dir);

	let marker = dir.join("the-kept-build-ran");
	fake_build(&dir.join("talebox.prev"), &marker);
	fs::set_permissions(
		dir.join("talebox.prev"),
		std::os::unix::fs::PermissionsExt::from_mode(0o755),
	)
	.unwrap();
	fs::write(
		dir.join("talebox.boots.json"),
		serde_json::json!({ "version": VERSION, "previous": "0.1.0" }).to_string(),
	)
	.unwrap();

	// Three starts of a build that cannot come up. `BOOT_TRIES` is 3, so
	// the first two are a bad day and the third is a pattern.
	let mut outs = vec![];
	for attempt in 1..=3 {
		let mut cmd = Command::new(env!("CARGO_BIN_EXE_talebox"));
		let p = |name: &str| dir.join(name).to_string_lossy().into_owned();
		let out = cmd
			.env("TALEBOX_BINARY", p("talebox"))
			.env("TALEBOX_FIRST_BOOT", "0")
			.env("DB_PATH_LOG", p("vreji_db"))
			.env("POOL_FOLDER", p("pool"))
			.env("K_FAMILY", p("family.k"))
			.env("K_NODE", p("node.k"))
			.env("K_PUBLIC", p("public.k"))
			.env("K_SECRET", p("secret.k"))
			// The refusal: one DB_PATH, five services
			.env("DB_PATH", p("everyones.db.json"))
			.env("CACHE_PATH", p("everyones.cache.json"))
			.output()
			.expect("talebox to run");
		if attempt < 3 {
			assert!(
				!out.status.success(),
				"start {attempt} was supposed to fail: {}",
				stderr(&out)
			);
			assert!(
				!marker.exists(),
				"start {attempt} rolled back early; {} is not yet a loop",
				attempt
			);
		}
		outs.push(out);
	}

	// The third start is where the supervisor acts, before it opens a
	// single file of its own
	let last = stderr(outs.last().unwrap());
	assert!(
		last.contains("has started 3 time(s)") && last.contains("rolling back to 0.1.0"),
		"it says what it saw:\n{last}"
	);
	assert!(
		last.contains("rolled back from") && last.contains("to 0.1.0"),
		"and what it did:\n{last}"
	);
	assert!(
		marker.is_file(),
		"the kept build is what is running now:\n{last}"
	);
	assert!(
		!dir.join("talebox.prev").exists(),
		"and it is no longer the kept build"
	);
	assert!(
		outs.last().unwrap().status.success(),
		"a rollback exits through the kept build, not through a failure"
	);

	let boots = boots(&dir);
	assert_eq!(boots.version, "0.1.0");
	assert_eq!(boots.previous, None);
	assert!(
		boots.is_poisoned(VERSION),
		"and the build that wouldn't run is not staged again"
	);
	let rolled = boots.last_rollback.expect("the rollback is on record");
	assert_eq!(rolled.from, VERSION);
	assert_eq!(rolled.attempts, 3);

	// "…and the vreji record says so." Written before the runtime exists,
	// so this one is a blocking write and cannot be lost to the exec.
	let values = record(&dir, "release_rollback")
		.unwrap_or_else(|| panic!("no release_rollback record:\n{last}"));
	assert_eq!(values[0], version_number(VERSION), "version from");
	assert_eq!(values[1], version_number("0.1.0"), "version to");
	assert_eq!(values[2], 3, "failed starts");
	assert_eq!(values[3], pool::release::BOOT_GRACE_SECS, "grace window");
	assert!(values[4] > 0, "when");
}
