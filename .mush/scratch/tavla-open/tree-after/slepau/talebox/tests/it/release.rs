//! **M3's acceptance item 2, against the real binary.**
//!
//! > *"pointing `stable` at a new build updates the node with one client
//! > blip; a crash-looping build rolls itself back and the vreji record
//! > says so"* — `docs/talebox_release.md`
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
//! promote/rollback rename moves a symlink instead of copying a ~160 MB
//! debug build. `rename` and `is_file()` behave identically either way,
//! which is all the supervisor touches.

use std::{
	fs,
	io::Read,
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

// `Ports` is the harness's — its `free_port` is the collision-proof counter,
// not a bind-`:0` copy (docs/dedup_2026-08-30.md 1.4) — and so is the HTTP
// client this file used to hand-roll: `node::request_bytes` replaced `Res`/
// `try_request` (docs/dedup_2026-08-30.md 2.14), `node::wait_for_exit` the
// local exit poll (2.15).
use crate::{
	node::{self, Ports, Response, request_bytes, until, wait_for_exit},
	tmp::TmpDir,
};

/// What this build says it is — the same string the binary stamps into
/// `--version` and into every boot mark.
const VERSION: &str = env!("CARGO_PKG_VERSION");

// ── scaffolding ────────────────────────────────────────────────────────

/// A directory of our own: removed by every test that passes, left where
/// it is by one that doesn't, which is when you want it.
fn tmp(name: &str) -> TmpDir { TmpDir::new("release", name) }

/// Everything the node needs on disk before it can boot: the folders, the
/// PASETO pair, a pool with its keyring already minted (so the test and
/// the node open the *same* pool), and `<dir>/talebox` pointing at the
/// binary under test.
fn scaffold(dir: &Path) {
	// The box's own folders, spelled the way `common::home` names them:
	// the log under `vreji/`, kurji's originals under `kurji/` and its
	// derived renders under `cache/kurji/`, and the dist the door answers
	// paths from.
	for sub in ["vreji", "kurji", "cache/kurji", "dist"] {
		fs::create_dir_all(dir.join(sub)).unwrap();
	}
	// sonnerie wants an (empty) main db file to exist before anything can
	// write to it; `common::sonnerie::init` makes one at vreji's boot. A
	// node old enough to have promoted a build has therefore always had
	// one, which is what lets the crash-loop path write its record before
	// any service has started.
	fs::write(dir.join("vreji/main"), "").unwrap();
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

/// The one-binary env, as `config/talebox/dev.toml` writes it: one home
/// (`TALEBOX_DATA`), and every per-service name carrying its prefix.
///
/// `TALEBOX_BINARY` points the supervisor at this folder's `talebox`, so
/// `.next`, `.prev` and `.boots.json` land here instead of beside the
/// shared `target/debug/talebox`.
fn node_command(dir: &Path, ports: &Ports) -> Command {
	let mut cmd = node_command_at(Path::new(env!("CARGO_BIN_EXE_talebox")), dir, ports);
	cmd.env("TALEBOX_BINARY", dir.join("talebox"));
	no_core_dumps(&mut cmd);
	cmd
}

/// Zeroes the child's core limit.
///
/// The promote tests crash the node on purpose (`POOL_FLIP_CRASH_AFTER`)
/// and this box is `ulimit -c unlimited` with systemd-coredump: dumping the
/// debug binary's core took ~25 s when the link was 276 MB (158 MB under
/// the current dev profile), which `wait_for_exit` then spent waiting for a
/// process that had already died. A crash the test asked for is not a crash
/// anyone post-mortems.
fn no_core_dumps(cmd: &mut Command) {
	use std::os::unix::process::CommandExt;
	// SAFETY: pre_exec runs between fork and exec, so only async-signal-safe
	// calls belong here; `setrlimit` is one.
	unsafe {
		cmd.pre_exec(|| {
			let none = libc::rlimit {
				rlim_cur: 0,
				rlim_max: 0,
			};
			libc::setrlimit(libc::RLIMIT_CORE, &none);
			Ok(())
		});
	}
}

/// [`node_command`] with the program spelled out and **no**
/// `TALEBOX_BINARY` — the node finds itself by `current_exe()`, the way a
/// real box under a plain systemd unit does.
fn node_command_at(program: &Path, dir: &Path, ports: &Ports) -> Command {
	let mut cmd = Command::new(program);
	// The shared table (docs/dedup_2026-08-30.md 1.1), plus this suite's one
	// delta: the release verifying key. The old local copy omitted
	// TALEBOX_DATA, K_ROOT, K_ROOT_PUB, ARGON2_LIGHT and TALEBOX_JOIN_POLL_MS;
	// inheriting them is deliberate — see `node::env_for`'s doc comment.
	for (key, value) in node::env_for(dir, ports) {
		cmd.env(key, value);
	}
	cmd.env("K_RELEASE_PUB", dir.join("release.pub"));
	cmd.env_remove("TALEBOX_BINARY");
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
	/// Boots and waits until `/version` answers 200 — this suite's own "up"
	/// (docs/dedup_2026-08-30.md 2.14, kept deliberately beside
	/// `Node::waits_up`'s front-door `GET /`): the release lane rides the web
	/// door's router, and a 200 there proves more than a bound port.
	fn up(mut cmd: Command, web: u16) -> Self {
		let node = Node {
			child: cmd.spawn().expect("talebox to start"),
			web,
		};
		assert!(
			until(Duration::from_secs(60), || {
				node::request(web, "GET", "/version", None, None).0 == 200
			}),
			"talebox never came up on {web}"
		);
		node
	}

	fn get(&self, path: &str) -> Response {
		request_bytes(self.web, "GET", path, None, None)
	}
	fn head(&self, path: &str) -> Response {
		request_bytes(self.web, "HEAD", path, None, None)
	}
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
/// log. `None` when it never wrote one. `pub(crate)` because `durable_ack.rs`
/// asks a box that is still up the same question — its shortfall, its scrub.
pub(crate) fn record(dir: &Path, key: &str) -> Option<[u64; 5]> {
	let db = sonnerie::DatabaseReader::new(&dir.join("vreji")).ok()?;
	let last = db.get(key).into_iter().last()?;
	Some([
		last.get::<u64>(0),
		last.get::<u64>(1),
		last.get::<u64>(2),
		last.get::<u64>(3),
		last.get::<u64>(4),
	])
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

	let ports = Ports::ephemeral();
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
	// …and it points at the page a person can act from, instead of bare prose
	assert!(
		res.text().contains("run.html"),
		"an empty box says where to look: {}",
		res.text()
	);
	let res = node.get("/release/apk");
	assert_eq!(res.status, 404);
	assert!(
		res.text().contains("run.html"),
		"the APK 404 is a pointer too: {}",
		res.text()
	);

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
	// Signatures are the one thing this repo hasn't got, for either file —
	// hence `SigLevel = Never` in the stanza, so pacman never asks
	assert_eq!(node.get("/release/arch/talebox.db.sig").status, 404);
	assert_eq!(
		node.get(&format!("/release/arch/{pkg_name}.sig")).status,
		404
	);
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

	let ports = Ports::ephemeral();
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
	// through, exactly as a SIGTERM would have. Every service's truth is
	// its spine (persistence.md) — write-through, so there is no savefile;
	// the pool heads asserted below are their exit evidence.
	assert!(
		dir.join("auth.spine.redb").is_file(),
		"auth's spine is on disk"
	);
	assert!(
		dir.join("chunk.spine.redb").is_file(),
		"chunk's spine is on disk"
	);
	assert!(
		dir.join("kurji.spine.redb").is_file(),
		"kurji's spine is on disk"
	);
	let pool = open_pool(&dir);
	for dataset in ["auth", "chunk", "kurji"] {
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

	let ports = Ports::ephemeral();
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

	let ports = Ports::ephemeral();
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
/// The broken build is this binary, given an env it refuses: a bare
/// `SOCKET` with no per-service prefix, which would have five carried
/// services bind one port and `check_collisions` refuses to boot on. That
/// is a real boot failure of the real binary, three times inside the grace
/// window — the supervisor's own definition of a crash-loop — and the kept
/// build is a stand-in that says it ran.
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
		let out = supervisor_only_boot(&dir, &[]);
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

/// One start of the real binary that runs the supervisor step and nothing
/// after it. The env is one the node refuses — a bare `SOCKET`, so all five
/// carried services would bind one port and `check_collisions` refuses the
/// boot — so the process marks its boot, finishes any flip the last process
/// left half-done, decides about a rollback, and then dies where the
/// services would have started. The crash-loop test's own ladder, shared
/// with the crash-window ones.
///
/// It is deliberately **not** [`node::env_for`]: the refusal has to be the
/// whole of what this process is told, and a table that gives every service
/// its own port is the opposite of that.
fn supervisor_only_boot(dir: &Path, extra: &[(&str, &str)]) -> Output {
	let mut cmd = Command::new(env!("CARGO_BIN_EXE_talebox"));
	cmd
		// The box's home: one name, and every path comes off it.
		.env("TALEBOX_DATA", dir)
		.env("TALEBOX_BINARY", dir.join("talebox"))
		.env("TALEBOX_FIRST_BOOT", "0")
		// The refusal: one `SOCKET`, five services.
		.env("SOCKET", "127.0.0.1:4000");
	for (key, value) in extra {
		cmd.env(key, value);
	}
	no_core_dumps(&mut cmd);
	cmd.output().expect("talebox to run")
}

/// What a node that has exited wrote to its stderr.
fn drain_stderr(node: &mut Node) -> String {
	node
		.child
		.stderr
		.take()
		.map(|mut e| {
			let mut s = String::new();
			e.read_to_string(&mut s).ok();
			s
		})
		.unwrap_or_default()
}

// ── promise 10, the crash windows: a flip cut short converges at boot ──

/// The node auto-updates and the process dies right after `step` of the
/// promote — `POOL_FLIP_CRASH_AFTER` aborts it there, which is a power
/// loss during an unattended overnight update, the scenario this
/// machinery exists for. Then the next boot: the supervisor step finishes
/// the flip before anything reads the boot state, and the box is on the
/// new build with the old one kept beside it and rollback armed.
///
/// `intent` is the one step this needs: it leaves all of keep, rename and
/// confirm for the supervisor, and the rest of the sweep is pinned in
/// `pool::tests_release` through the same `interrupted_after` seam. What
/// only a real boot can say is that the supervisor is what finishes it.
///
/// The next boot here is always the binary under test standing in for what
/// is in front: a real talebox in front would mark its own boot, while this
/// one heals and hands over. The disk converges the same either way, which
/// is the promise.
fn a_promote_cut_short_after(step: &str) {
	let dir = tmp(&format!("flip_promote_{step}"));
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
	// The node knows what it runs, so the flip has a name for what it keeps
	fs::write(
		dir.join("talebox.boots.json"),
		serde_json::json!({ "version": VERSION }).to_string(),
	)
	.unwrap();

	let ports = Ports::ephemeral();
	let web = ports.web;
	let mut cmd = node_command(&dir, &ports);
	cmd
		.env("TALEBOX_UPDATE", "canary")
		.env("TALEBOX_UPDATE_SECS", "1")
		.env("POOL_FLIP_CRASH_AFTER", step)
		.stderr(Stdio::piped());
	let mut node = Node::up(cmd, web);
	let status = wait_for_exit(&mut node.child, 60);
	let out = drain_stderr(&mut node);
	assert!(
		!status.success() && out.contains("POOL_FLIP_CRASH_AFTER"),
		"the injected crash after `{step}` ended the process:\n{out}"
	);
	assert!(!marker.exists(), "nothing re-exec'd ({step})");
	// What the power cut left: a binary in front, and the note
	assert!(
		dir.join("talebox").is_file(),
		"a binary in front at every instant ({step})"
	);
	assert!(
		dir.join("talebox.flip.json").is_file(),
		"the flip journal ({step})"
	);

	let boot = supervisor_only_boot(&dir, &[]);
	let log = stderr(&boot);
	assert!(
		log.contains("Finishing a flip"),
		"the next boot finished it first ({step}):\n{log}"
	);
	// …wrote the record the promote never got to, and — being the build
	// that lost — re-exec'd what's in front, which ran
	assert!(
		boot.status.success() && marker.is_file(),
		"the next boot handed over to 9.9.9 ({step}):\n{log}"
	);
	let values = record(&dir, "release_update")
		.unwrap_or_else(|| panic!("no release_update record ({step}):\n{log}"));
	assert_eq!(values[0], version_number(VERSION), "version from ({step})");
	assert_eq!(values[1], version_number("9.9.9"), "version to ({step})");
	assert!(values[2] > 0, "when ({step})");
	assert_eq!(
		fs::read(dir.join("talebox")).unwrap(),
		fs::read(&bin).unwrap(),
		"9.9.9 is in front ({step}):\n{log}"
	);
	assert!(
		fs::symlink_metadata(dir.join("talebox.prev"))
			.unwrap()
			.file_type()
			.is_symlink(),
		"the build it replaced is kept beside it ({step})"
	);
	for leftover in ["talebox.next", "talebox.next.json", "talebox.flip.json"] {
		assert!(
			!dir.join(leftover).exists(),
			"{leftover} is left over ({step})"
		);
	}
	let boots = boots(&dir);
	assert_eq!(boots.version, "9.9.9", "({step})");
	assert_eq!(
		boots.previous.as_deref(),
		Some(VERSION),
		"rollback armed ({step})"
	);
	assert!(
		boots.attempts.is_empty(),
		"the lame duck's start is no attempt of 9.9.9 ({step}): {:?}",
		boots.attempts
	);
}

#[test]
fn a_promote_cut_short_after_intent_converges_at_the_next_boot() {
	a_promote_cut_short_after("intent");
}

/// The same for the rollback — the flip that runs with nobody there. Two
/// failed starts are on record; the third is the pattern, the supervisor
/// acts, and the process dies right after `intent`. The next boot finishes
/// it: the kept build in front, the bad one poisoned, the record on disk.
/// This is the window the old comment called self-correcting.
///
/// One step, like the promote above: the other two are swept in
/// `pool::tests_release`, and what only a real boot can say is that the
/// supervisor is what finishes it.
fn a_rollback_cut_short_after(step: &str) {
	let dir = tmp(&format!("flip_rollback_{step}"));
	scaffold(&dir);
	let marker = dir.join("the-kept-build-ran");
	fake_build(&dir.join("talebox.prev"), &marker);
	fs::set_permissions(
		dir.join("talebox.prev"),
		std::os::unix::fs::PermissionsExt::from_mode(0o755),
	)
	.unwrap();
	let kept = fs::read(dir.join("talebox.prev")).unwrap();
	let now = pool::now_secs();
	fs::write(
		dir.join("talebox.boots.json"),
		serde_json::json!({
			"version": VERSION,
			"previous": "0.1.0",
			"attempts": [now - 20, now - 10],
		})
		.to_string(),
	)
	.unwrap();

	let out = supervisor_only_boot(&dir, &[("POOL_FLIP_CRASH_AFTER", step)]);
	let log = stderr(&out);
	assert!(
		!out.status.success()
			&& log.contains("has started 3 time(s)")
			&& log.contains("POOL_FLIP_CRASH_AFTER"),
		"the rollback began and the crash landed after `{step}`:\n{log}"
	);
	assert!(!marker.exists(), "nothing re-exec'd ({step})");
	assert!(
		dir.join("talebox").is_file(),
		"a binary in front at every instant ({step})"
	);
	assert!(dir.join("talebox.flip.json").is_file(), "({step})");

	// The next boot. In life the supervisor execs whatever is in front —
	// itself a talebox that heals on its way up; the binary under test
	// stands in for it here.
	let boot = supervisor_only_boot(&dir, &[]);
	let log = stderr(&boot);
	assert!(
		log.contains("Finishing a flip"),
		"the next boot finished it first ({step}):\n{log}"
	);
	// …wrote the record the rollback never got to — the vreji account
	// promise 10 asks for — and re-exec'd the kept build, which ran
	assert!(
		boot.status.success() && marker.is_file(),
		"the next boot handed over to the kept build ({step}):\n{log}"
	);
	let values = record(&dir, "release_rollback")
		.unwrap_or_else(|| panic!("no release_rollback record ({step}):\n{log}"));
	assert_eq!(values[0], version_number(VERSION), "version from ({step})");
	assert_eq!(values[1], version_number("0.1.0"), "version to ({step})");
	assert_eq!(values[2], 3, "failed starts ({step})");
	assert_eq!(
		values[3],
		pool::release::BOOT_GRACE_SECS,
		"grace window ({step})"
	);
	assert!(values[4] > 0, "when ({step})");
	assert_eq!(
		fs::read(dir.join("talebox")).unwrap(),
		kept,
		"the kept build is in front ({step}):\n{log}"
	);
	assert!(
		!dir.join("talebox.prev").exists(),
		"and no longer kept ({step})"
	);
	assert!(
		!dir.join("talebox.flip.json").exists(),
		"the flip is confirmed ({step})"
	);
	let boots = boots(&dir);
	assert_eq!(boots.version, "0.1.0", "({step})");
	assert_eq!(boots.previous, None, "({step})");
	assert!(
		boots.is_poisoned(VERSION),
		"the build that wouldn't run is poisoned ({step})"
	);
	let rolled = boots.last_rollback.expect("the rollback is on record");
	assert_eq!(
		(rolled.from.as_str(), rolled.to.as_deref(), rolled.attempts),
		(VERSION, Some("0.1.0"), 3),
		"({step})"
	);
}

#[test]
fn a_rollback_cut_short_after_intent_converges_at_the_next_boot() {
	a_rollback_cut_short_after("intent");
}

// ── the seed: a node carries its release ───────────────────────────────

/// The owner's ask, as a cell: a node binary that carries its release serves
/// the apps from the first second — a fresh data dir, no channel, no
/// `release.pub`, no publish and no deploy.
#[test]
fn a_seeded_build_serves_its_apps_with_nothing_published() {
	let dir = tmp("seeded");
	scaffold(&dir);

	// A seed, built the way `release publish` builds one.
	let pool = open_pool(&dir);
	let root =
		RootKey::load_or_mint(&dir.join("release.k"), &dir.join("release.pub")).unwrap();
	let apk = dir.join("talebox.apk");
	fs::write(&apk, b"PK\x03\x04 a seeded apk, byte for byte").unwrap();
	let pkg_name = "talebox-app-9.9.9-1-x86_64.pkg.tar.zst";
	let pkg = dir.join(pkg_name);
	fs::write(&pkg, b"(zst) a seeded desktop package").unwrap();
	let db = dir.join("talebox.db");
	fs::write(&db, b"(tar.gz) a seeded repo-add db").unwrap();
	let seed = pool::release::seed::build(
		&pool,
		&root,
		STABLE,
		VERSION,
		&[
			artifact(Kind::Apk, "android", &apk, "talebox.apk"),
			artifact(Kind::Desktop, &host_target(), &pkg, pkg_name),
			artifact(Kind::Arch, "x86_64", &db, "talebox.db"),
		],
		"the release this build shipped with",
	)
	.unwrap();

	// This box has no `release.pub`: nothing to verify a channel with, which
	// is a freshly founded box's real state.
	fs::remove_file(dir.join("release.pub")).unwrap();

	// The binary under test with the seed on its tail. The routes read
	// `current_exe`, so the copy *is* the box.
	let seeded = dir.join("seeded-talebox");
	fs::copy(env!("CARGO_BIN_EXE_talebox"), &seeded).unwrap();
	pool::release::seed::append_to(&seeded, &seed).unwrap();

	let ports = Ports::ephemeral();
	let web = ports.web;
	let node = Node::up(node_command_at(&seeded, &dir, &ports), web);

	// ── the document: the build's own release, plainly labelled ────────
	let res = node.get("/release/latest");
	assert_eq!(res.status, 200, "{}", res.text());
	let latest: serde_json::Value = serde_json::from_slice(&res.body).unwrap();
	assert_eq!(latest["version"], VERSION);
	assert_eq!(latest["channel"], STABLE);
	assert_eq!(
		latest["provenance"], "seed",
		"a client can tell a seed from a published head: {latest}"
	);
	let kinds: Vec<(String, String)> = latest["artifacts"]
		.as_array()
		.unwrap()
		.iter()
		.map(|a| {
			(
				a["kind"].as_str().unwrap().to_owned(),
				a["target"].as_str().unwrap().to_owned(),
			)
		})
		.collect();
	assert!(
		kinds.contains(&("apk".into(), "android".into())),
		"{latest}"
	);
	assert!(
		kinds.contains(&("desktop".into(), host_target())),
		"{latest}"
	);
	// The one artifact a seed's document must not carry — a binary cannot
	// contain its own final digest. The running build answers instead, at
	// /release/self and at this node route.
	assert!(
		!kinds.iter().any(|(kind, _)| kind == "node"),
		"a seed's document carries no node rows: {latest}"
	);

	// ── the phone's app ────────────────────────────────────────────────
	let want = fs::read(&apk).unwrap();
	let res = node.get("/release/apk");
	assert_eq!(res.status, 200, "{}", res.text());
	assert_eq!(res.body, want, "byte for byte what the build carries");
	assert_eq!(
		res.header("content-disposition"),
		Some(format!("attachment; filename=\"talebox-{VERSION}.apk\"").as_str())
	);

	// ── the computer's app ─────────────────────────────────────────────
	let res = node.get(&format!("/release/artifact/desktop/{}", host_target()));
	assert_eq!(res.status, 200, "{}", res.text());
	assert_eq!(res.body, fs::read(&pkg).unwrap());

	// ── the pacman repo, by the exact names pacman asks for ────────────
	let res = node.get("/release/arch/talebox.db");
	assert_eq!(res.status, 200, "{}", res.text());
	assert_eq!(res.body, fs::read(&db).unwrap());
	assert_eq!(node.get("/release/arch/talebox.db.sig").status, 404);

	// ── and the running build hands itself out, which makes it recursive ─
	let size = fs::metadata(&seeded).unwrap().len();
	for path in [
		"/release/self".to_owned(),
		format!("/release/artifact/node/{}", host_target()),
	] {
		let hd = node.head(&path);
		assert_eq!(hd.status, 200, "{path}: {}", hd.text());
		assert_eq!(
			hd.header("content-length"),
			Some(size.to_string().as_str()),
			"{path} is the running file"
		);
	}

	drop(node);
}

/// A real published head takes over from the seed with no restart: the
/// channel is read per request, and the seed only answers when there is no
/// believable head.
#[test]
fn a_published_head_takes_over_from_the_seed() {
	let dir = tmp("seeded_takeover");
	scaffold(&dir);

	// No channel head, just the root key and the seed.
	let pool = open_pool(&dir);
	let root =
		RootKey::load_or_mint(&dir.join("release.k"), &dir.join("release.pub")).unwrap();
	let apk = dir.join("talebox.apk");
	fs::write(&apk, b"PK\x03\x04 the seeded apk").unwrap();
	let seed = pool::release::seed::build(
		&pool,
		&root,
		STABLE,
		VERSION,
		&[artifact(Kind::Apk, "android", &apk, "talebox.apk")],
		"the release this build shipped with",
	)
	.unwrap();
	let seeded = dir.join("seeded-talebox");
	fs::copy(env!("CARGO_BIN_EXE_talebox"), &seeded).unwrap();
	pool::release::seed::append_to(&seeded, &seed).unwrap();

	let ports = Ports::ephemeral();
	let web = ports.web;
	let node = Node::up(node_command_at(&seeded, &dir, &ports), web);

	let latest: serde_json::Value =
		serde_json::from_slice(&node.get("/release/latest").body).unwrap();
	assert_eq!(latest["provenance"], "seed");
	assert_eq!(latest["version"], VERSION);

	// The publisher lands a real head: it wins, and the seed goes quiet.
	let fresh = dir.join("fresh.apk");
	fs::write(&fresh, b"PK\x03\x04 a real published apk").unwrap();
	publish(&dir, STABLE, "9.9.9", vec![artifact(
		Kind::Apk,
		"android",
		&fresh,
		"talebox.apk",
	)]);

	let latest: serde_json::Value =
		serde_json::from_slice(&node.get("/release/latest").body).unwrap();
	assert_eq!(latest["provenance"], "published", "{latest}");
	assert_eq!(latest["version"], "9.9.9", "{latest}");
	let res = node.get("/release/apk");
	assert_eq!(res.status, 200);
	assert_eq!(res.body, fs::read(&fresh).unwrap());

	drop(node);
}
