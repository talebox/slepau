//! Where tests are allowed to put bytes — this crate's and every slepau's
//! — and which ports they may listen on ([`free_port`]).
//!
//! The per-test scratch folders used to be keyed by pid and only ever
//! removed *before* being created, so every run left its own set behind —
//! and `/tmp` is tmpfs here, i.e. RAM held for the rest of the boot.
//!
//! Public because [`own_home`] has to be *one* thing: there were six copies
//! of it (auth, chunk, kurji, samn, vreji, and this crate), six folders,
//! and six chances to get the path or the ordering wrong. Five of them
//! were also wrong about `../..`, and one wrote outside the repo.
//!
//! Scratch has two sizes here — [`TmpDir`] for one test, [`process_dir`]
//! for one *test process* — because `cargo nextest` runs every test in its
//! own process (docs/testing.md): a folder keyed by binary name alone is
//! then shared by a hundred live processes, each wiping it on the way in.

use std::{
	collections::BTreeMap,
	ffi::OsStr,
	fs,
	net::TcpListener,
	path::{Path, PathBuf},
	sync::{
		Mutex, Once, OnceLock,
		atomic::{AtomicU32, Ordering},
	},
};

use crate::{utils::MutexRecover, vreji::RecordValues};

/// The repo's gitignored scratch root, `<repo>/.tmp/` — [`HOME_BASE`], every
/// [`TmpDir::new_disk`] folder and every [`process_dir`] hang off it.
/// `CARGO_MANIFEST_DIR` is *this* crate's at compile time, so the path is
/// the repo's no matter which crate calls.
const TMP_BASE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../.tmp");

/// Where the workspace's test homes live — **one folder per test binary and
/// process**, under the repo's [`TMP_BASE`]. A test's home is where the box
/// it is driving writes everything: the log ([`crate::home::local`]`("vreji")`),
/// the spines, the pool, the keys.
pub const HOME_BASE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../.tmp/test_log");

/// A test's home: [`HOME_BASE`] plus this binary's own name and this
/// process's token — because [`own_home`] *empties* the folder once per
/// process, and the folder used to be shared by everything wearing the same
/// name.
///
/// chunk, auth, tavla, vreji and common all call [`own_home`]; cargo runs
/// their binaries back to back but a human (or CI, or a parallel agent)
/// runs several at once — and under `cargo nextest` *one binary* is many
/// processes at once. Two processes sharing a home wipe each other's
/// records mid-run. The symptom is whatever the racing test happened to be
/// asserting — ten `vreji::ends` failures from a change that touched two
/// unrelated files, green on a re-run — which is the same shape as kurji's
/// fixture race and just as expensive to chase. [`process_dir`] puts the
/// process in the key and sweeps the folders of the processes that died.
///
/// The exe's file name, not `CARGO_PKG_NAME`: that macro would expand to
/// `common` for every caller, since this code is compiled once, here.
fn home_dir() -> &'static Path {
	static DIR: OnceLock<PathBuf> = OnceLock::new();
	DIR.get_or_init(|| {
		let who = std::env::current_exe()
			.ok()
			.and_then(|exe| exe.file_name().map(|n| n.to_string_lossy().into_owned()))
			.unwrap_or_else(|| "unknown".into());
		process_dir(&format!("test_log/{who}"))
	})
}

static LOG: Once = Once::new();

/// **This process's own home**: points `TALEBOX_DATA` at [`home_dir`],
/// emptied first, and returns it.
///
/// The log DB is just one of the files that land under that home — the
/// `main` sonnerie insists on is created there, and log writes are made to
/// land *before the call that made them returns*.
///
/// **One name, one home.** It used to set `DB_PATH_LOG` alone, in a
/// process that read a dozen per-path names; now it names the home and
/// everything the box writes — the log, the spines, the pool, the keys, the
/// registries — lands under it, which is what a real box does and what a
/// test should be exercising.
///
/// Three properties, each one a bug that happened:
///
/// - **Emptied, once per process.** Every logged event is a new sonnerie
///   transaction file; appending run after run grew the folder without
///   bound, and — worse — let a test pass on a record its own run never
///   wrote.
/// - **`main` exists.** Without it `CreateTx` fails and
///   [`crate::vreji`] drops the record, so a whole test binary's logging
///   went silently nowhere.
/// - **Inline writes.** A running box queues records onto a writer task;
///   a test asserting on one would have to poll for it, and a `#[test]`
///   with no runtime writes inline anyway. [`crate::vreji::log_inline`]
///   makes both cases the same deterministic one.
///
/// Call it from the crate's test bootstrap, *before* anything logs: records
/// written before `own_home` go wherever the dev home points.
pub fn own_home() -> &'static Path {
	LOG.call_once(|| {
		let dir = home_dir();
		fs::remove_dir_all(dir).ok();
		fs::create_dir_all(dir)
			.unwrap_or_else(|err| panic!("can't make {}: {err}", dir.display()));
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("TALEBOX_DATA", dir) };
		crate::sonnerie::init();
		crate::vreji::log_inline();
	});
	home_dir()
}

/// This process's own home ([`own_home`]), plus the stamp to hand
/// [`logged_since`]: take it *before* the thing under test acts.
pub fn own_home_since() -> u64 {
	own_home();
	crate::utils::get_secs()
}

/// The records logged under `key` since `since` (seconds, from
/// [`own_home_since`]).
///
/// The window is what keeps an assertion honest: the folder is shared by
/// every test in the binary, and if some straggler ever logs before
/// [`own_home`] runs, the reader is looking at the dev database instead —
/// where a record from an earlier run would otherwise answer for this one.
pub fn logged_since(key: &str, since: u64) -> Vec<RecordValues> {
	crate::sonnerie::db()
		.get(key)
		.into_iter()
		.filter_map(|r| RecordValues::parse(&r))
		.filter(|r| r.time >= since)
		.collect()
}

/// [`logged_since`] for the node records ([`crate::vreji::log_node`]):
/// five `u64` columns, no ip and no user.
///
/// Anything else under the same key is somebody else's schema and is
/// skipped rather than read as a number it isn't — the same rule
/// [`RecordValues::parse`] applies from the other side.
pub fn node_logged_since(key: &str, since: u64) -> Vec<[u64; 5]> {
	crate::sonnerie::db()
		.get(key)
		.into_iter()
		.filter(|r| r.format() == "UUUUU")
		.filter(|r| r.timestamp_nanos() / 1_000_000_000 >= since)
		.map(|r| {
			[
				r.get::<u64>(0),
				r.get::<u64>(1),
				r.get::<u64>(2),
				r.get::<u64>(3),
				r.get::<u64>(4),
			]
		})
		.collect()
}

/// [`logged_since`] for the one-string-column records
/// ([`crate::vreji::log_samn`]) — a radio reading's base64 postcard.
pub fn keyed_since(key: &str, since: u64) -> Vec<String> {
	crate::sonnerie::db()
		.get(key)
		.into_iter()
		.filter(|r| r.format() == "s")
		.filter(|r| r.timestamp_nanos() / 1_000_000_000 >= since)
		.map(|r| r.get::<String>(0))
		.collect()
}

/// A scratch folder that takes itself away again — `/tmp` here is tmpfs,
/// so anything left behind is RAM held for the rest of the boot.
///
/// A *failing* test keeps its folder: `Drop` bails out while the thread is
/// panicking, because the files on disk at the moment of the assertion are
/// exactly what a human needs for the post-mortem. That is the whole reason
/// this is a guard and not an `fs::remove_dir_all` at the end of each test.
///
/// The workspace's one guard (docs/dedup_2026-08-30.md 2.16), with the one
/// choice that used to justify a copy made a parameter: [`TmpDir::new`]
/// for tmpfs scratch, [`TmpDir::new_disk`] for the repo's `.tmp/` when the
/// folder holds whole nodes and a leftover should cost disk, not RAM.
pub struct TmpDir(PathBuf);

impl TmpDir {
	/// `<tmpfs>/<prefix>_<pid>_<test>_<n>`, emptied first so a leftover
	/// from a previous *failed* run can't be mistaken for this one's
	/// output. `n` counts up per process, so two guards under one tag — a
	/// test's two boxes, say — never share a folder.
	pub fn new(prefix: &str, test: &str) -> Self {
		Self::at(std::env::temp_dir(), prefix, test)
	}

	/// [`TmpDir::new`], but under the repo's gitignored `.tmp/` rather than
	/// a RAM-backed `/tmp`: for tests whose folders hold whole nodes —
	/// pools, DBs, media folders, a sonnerie log — so one kept behind for a
	/// post-mortem costs disk, not memory. `CARGO_MANIFEST_DIR` is *this*
	/// crate's at compile time, so the path is the repo's `.tmp/` no matter
	/// which crate calls — the same trick [`HOME_BASE`] uses.
	pub fn new_disk(prefix: &str, test: &str) -> Self {
		Self::at(PathBuf::from(TMP_BASE), prefix, test)
	}

	/// The folder, for the call sites that read better named than deref'd.
	pub fn path(&self) -> &Path { &self.0 }

	fn at(base: PathBuf, prefix: &str, test: &str) -> Self {
		static NTH: AtomicU32 = AtomicU32::new(0);
		let dir = base.join(format!(
			"{prefix}_{}_{test}_{}",
			std::process::id(),
			NTH.fetch_add(1, Ordering::Relaxed)
		));
		fs::remove_dir_all(&dir).ok();
		fs::create_dir_all(&dir).unwrap();
		Self(dir)
	}
}

impl std::ops::Deref for TmpDir {
	type Target = Path;
	fn deref(&self) -> &Path { &self.0 }
}

impl AsRef<Path> for TmpDir {
	fn as_ref(&self) -> &Path { &self.0 }
}

impl Drop for TmpDir {
	fn drop(&mut self) {
		if std::thread::panicking() {
			eprintln!(
				"test failed, keeping {} for the post-mortem",
				self.0.display()
			);
			return;
		}
		fs::remove_dir_all(&self.0).ok();
	}
}

/// `.tmp/<tag>/<pid>-<start>/`: a scratch folder that belongs to *this test
/// process alone*.
///
/// [`TmpDir`] splits tests *within* a process; this splits the processes
/// themselves. The difference only shows when one test binary runs as many
/// processes at once — `cargo nextest` does, one test per process, hundreds
/// in flight — and then a folder keyed by the binary's name or a fixed path
/// like `.tmp/test_auth_keys` has every copy wiping every other copy's state
/// mid-test: auth's suite failed nearly in its entirety the first time it
/// ran under nextest, each process's `init` deleting the keys out from under
/// the rest. Under plain `cargo test` there is one process and the folder
/// behaves exactly as before.
///
/// The token is the pid *and* the process's start time, because a pid is
/// reused: the sweep that reclaims the folders of runs that died (or were
/// killed, or timed out) must not take a live process's folder for a dead
/// predecessor wearing the same number. A folder whose pid has no `/proc`
/// entry, or whose start time differs, is dead by definition; on a machine
/// without `/proc` there is no sweep at all — better a leftover folder than
/// a live one deleted.
///
/// The first call for a tag wipes and creates; later calls hand the same
/// path back, so a `Once` around it is optional. Nothing removes the folder
/// on a clean exit either — the lazy statics and the log write to it after
/// the last test returns — and the next run's sweep is what reclaims it.
/// That leaves a failed run's folder on disk until the *next* run of the
/// same tag, which is the post-mortem window the old fixed folder gave too.
pub fn process_dir(tag: &str) -> PathBuf {
	static DIRS: Mutex<BTreeMap<String, PathBuf>> = Mutex::new(BTreeMap::new());
	let mut dirs = DIRS.mlock();
	if let Some(dir) = dirs.get(tag) {
		return dir.clone();
	}
	let base = Path::new(TMP_BASE).join(tag);
	let dir = base.join(process_token());
	sweep(&base, &dir);
	fs::remove_dir_all(&dir).ok();
	fs::create_dir_all(&dir)
		.unwrap_or_else(|err| panic!("can't make {}: {err}", dir.display()));
	dirs.insert(tag.to_owned(), dir.clone());
	dir
}

/// `<pid>-<start>`, this process's identity in a [`process_dir`] name.
fn process_token() -> String {
	let pid = std::process::id();
	format!("{pid}-{}", start_time(pid).unwrap_or(0))
}

/// The process's start time, in clock ticks since boot, from
/// `/proc/<pid>/stat` — the one field that tells two lives of the same pid
/// apart. `None` when there is no such process (or no `/proc`).
fn start_time(pid: u32) -> Option<u64> {
	let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
	// The command name sits in parentheses and may itself hold spaces and
	// parentheses, so the fields start after the *last* `)`; `starttime` is
	// field 22, the 20th of what follows.
	let rest = stat.rsplit_once(')')?.1;
	rest.split_whitespace().nth(19)?.parse().ok()
}

/// Removes the folders under `base` whose process is gone — keeping ours and
/// every live one.
fn sweep(base: &Path, ours: &Path) {
	if !Path::new("/proc").is_dir() {
		return;
	}
	let Ok(entries) = fs::read_dir(base) else {
		return;
	};
	for entry in entries.flatten() {
		let path = entry.path();
		if path == ours {
			continue;
		}
		let Some((pid, start)) = name_token(&entry.file_name()) else {
			continue;
		};
		if start_time(pid).is_none_or(|now| now != start) {
			fs::remove_dir_all(&path)
				.or_else(|_| fs::remove_file(&path))
				.ok();
		}
	}
}

/// `"<pid>-<start>"` back out of a folder name, or `None` for anything else
/// that found its way into the base.
fn name_token(name: &OsStr) -> Option<(u32, u64)> {
	let (pid, start) = name.to_str()?.split_once('-')?;
	Some((pid.parse().ok()?, start.parse().ok()?))
}

/// A port nothing is listening on **and that no other test process holds**.
///
/// The obvious version — bind `:0`, read the number, drop the listener — is
/// not enough once tests parallelize. Two threads in one process race
/// between the release and the box that finally binds the port hundreds of
/// milliseconds later, and two `cargo test` runs on one machine start from
/// the same place and cannot see each other at all. The loser's service
/// panics on `bind`, and the test reads "connection refused" from somewhere
/// unrelated — the worst kind of red.
///
/// So the range is cut into blocks, a process leases a block with an
/// exclusive `flock`, holds the lock file for its life, and hands the ports
/// inside out once each. Two processes cannot hold one block — the kernel
/// guarantees that, not a convention — and the lock dies with the process,
/// so a `kill -9` needs no cleanup and leaves nothing but an empty file.
/// When a block fills, the process takes another, so [`PORT_BLOCK`] is a
/// batch size, not a ceiling. The starting block is spread by pid so
/// parallel runs don't queue on block zero; `TALEBOX_TEST_PORT_BLOCK=<n>`
/// pins it when a ticket has to be replayed.
///
/// A bind probe still skips a port some *other* program holds (a lane left
/// running, a squatter). That probe is a courtesy; the lease is the rule.
pub fn free_port() -> u16 {
	static LEASE: OnceLock<Mutex<PortLease>> = OnceLock::new();
	let mut lease = LEASE.get_or_init(|| Mutex::new(PortLease::open())).mlock();
	loop {
		if lease.next == PORT_BLOCK {
			lease.grow();
		}
		let port = lease.base + lease.next;
		lease.next += 1;
		if TcpListener::bind(("127.0.0.1", port)).is_ok() {
			return port;
		}
	}
}

/// The range the tests lease from: below Linux's ephemeral range
/// (32768–60999), so nothing the kernel hands out lands in it, and above
/// every lane in `config/routes.toml` — the dev box's 8000s and a leased
/// lane's shift, which stays under 13000.
const PORT_BASE: u16 = 15000;
/// One past the last port that can be leased.
const PORT_END: u16 = 32768;
/// How many ports one lease holds at a time — a batch size, not a ceiling.
///
/// Small enough that a runner which gives every *test* a process (nextest)
/// can't run out: a process uses a handful of ports (a box and its sidecars),
/// and a 512-port block left only 34 blocks for the ~384 tests a 384-core box
/// can have in flight at once. A process that needs more grows; one that
/// needs one wastes 31 numbers, which the range has to spare.
const PORT_BLOCK: u16 = 32;

/// The blocks one test process holds, and where the cursor is.
struct PortLease {
	/// One lock file per block. Held — never closed — for the life of the
	/// process, which is what makes the lease self-cleaning: the kernel drops
	/// the `flock` when the process does, however it dies.
	held: Vec<fs::File>,
	/// The block the cursor walks.
	base: u16,
	/// How many ports of `base` were already handed out. A port is never
	/// handed out twice in one process, so a second box cannot be given the
	/// first one's number while it is still coming up.
	next: u16,
}

impl PortLease {
	fn open() -> Self {
		let mut lease = Self {
			held: Vec::new(),
			base: 0,
			// One past the end, so the first [`free_port`] takes a block.
			next: PORT_BLOCK,
		};
		lease.grow();
		lease
	}

	/// Leases the next block nobody else holds, from
	/// `TALEBOX_TEST_PORT_BLOCK` or a pid-derived spread; panics, naming the
	/// range, when the machine really is running more test processes than
	/// the range can fit.
	fn grow(&mut self) {
		let dir = lease_dir();
		fs::create_dir_all(&dir)
			.unwrap_or_else(|err| panic!("can't make {}: {err}", dir.display()));
		let blocks = (PORT_END - PORT_BASE) / PORT_BLOCK;
		let start = match std::env::var("TALEBOX_TEST_PORT_BLOCK") {
			Ok(raw) => {
				let n: u16 = raw.parse().unwrap_or_else(|_| {
					panic!("TALEBOX_TEST_PORT_BLOCK must be a number, got {raw:?}")
				});
				assert!(
					n < blocks,
					"TALEBOX_TEST_PORT_BLOCK={n} is past the last block ({})",
					blocks - 1
				);
				n
			},
			Err(_) => (std::process::id() % u32::from(blocks)) as u16,
		};
		for step in 0..blocks {
			let idx = (start + step) % blocks;
			let path = dir.join(format!("block-{idx}.lock"));
			let file = fs::OpenOptions::new()
				.create(true)
				// A lock file's bytes are never read or written; opening it
				// must not truncate another lease out from under its holder.
				.truncate(false)
				.read(true)
				.write(true)
				.open(&path)
				.unwrap_or_else(|err| panic!("can't open {}: {err}", path.display()));
			match file.try_lock() {
				Ok(()) => {
					self.held.push(file);
					self.base = PORT_BASE + idx * PORT_BLOCK;
					self.next = 0;
					return;
				},
				Err(fs::TryLockError::WouldBlock) => continue,
				Err(fs::TryLockError::Error(err)) => {
					panic!("can't lease {}: {err}", path.display())
				},
			}
		}
		panic!(
			"all {blocks} test-port blocks are leased while this process holds {}: the \
			 machine is running more test processes than the range fits. Wait for one \
			 to finish, or point TALEBOX_TEST_PORT_BLOCK at a block you know is free.",
			self.held.len()
		);
	}
}

/// `/tmp/talebox-test-ports-<user>` — `/tmp` directly, not
/// `std::env::temp_dir()`, because a per-shell `TMPDIR` would give two test
/// processes different lock folders and quietly bring the collision back.
///
/// One folder per user: the lock files belong to their creator, and two
/// accounts must not be able to lock each other out. The pid-derived start
/// plus the bind probe keep two accounts' processes apart in practice;
/// what the folder guarantees is that neither takes the other's *block*
/// by file ownership.
fn lease_dir() -> PathBuf {
	let tmp = Path::new("/tmp");
	let base = if tmp.is_dir() {
		tmp.to_path_buf()
	} else {
		std::env::temp_dir()
	};
	let user = std::env::var("USER").unwrap_or_else(|_| "shared".to_owned());
	base.join(format!("talebox-test-ports-{user}"))
}

#[cfg(test)]
mod tests {
	use std::{
		io::{BufRead, BufReader, Read, Write},
		process::{Child, Command, Stdio},
	};

	/// The child half of [`two_live_processes_lease_different_blocks`]: hands
	/// out one port, prints it, and then *keeps its lease* until the parent
	/// closes its stdin. When this runs as part of the ordinary suite (no
	/// marker in the environment) it does nothing at all.
	#[test]
	fn a_child_leases_a_block() {
		if std::env::var("TALEBOX_PORT_CHILD").is_err() {
			return;
		}
		println!("PORT={}", super::free_port());
		std::io::stdout().flush().unwrap();
		let mut byte = [0u8; 1];
		let _ = std::io::stdin().read(&mut byte);
	}

	/// **The promise the parallel tests rest on**: two live processes on one
	/// machine never lease the same block, whatever `:0` would have said.
	///
	/// The old bind-and-release shape fails this by construction — both
	/// children would read `:0`'s first answer and let it go — so the assert
	/// is on the *block*, not just the port: disjoint blocks are what make
	/// the ranges, not the moment, the thing that is owned.
	#[test]
	fn two_live_processes_lease_different_blocks() {
		let (mut a, mut b) = (child(), child());
		let (pa, pb) = (port_of(&mut a), port_of(&mut b));
		assert_ne!(
			pa / super::PORT_BLOCK,
			pb / super::PORT_BLOCK,
			"two live processes were leased the same block ({pa} and {pb})"
		);
		for child in [&mut a, &mut b] {
			// Closing stdin is the child's signal to let its lease go.
			drop(child.stdin.take());
			child.wait().ok();
		}
	}

	/// One live child holding a lease.
	fn child() -> Child {
		Command::new(std::env::current_exe().unwrap())
			.args([
				"--exact",
				"test_env::tests::a_child_leases_a_block",
				"--nocapture",
			])
			.env("TALEBOX_PORT_CHILD", "1")
			.stdin(Stdio::piped())
			.stdout(Stdio::piped())
			.stderr(Stdio::null())
			.spawn()
			.expect("a child test process")
	}

	/// The port the child announced, once it has announced it.
	fn port_of(child: &mut Child) -> u16 {
		let out = child.stdout.take().expect("the child's stdout");
		for line in BufReader::new(out).lines() {
			let line = line.expect("a line from the child");
			if let Some(raw) = line.strip_prefix("PORT=") {
				return raw.parse().expect("the child's port");
			}
		}
		panic!("the child exited without naming a port")
	}

	/// The child half of [`a_live_processs_dir_survives_the_sweep`]: makes its
	/// own [`super::process_dir`] under the shared tag, prints it, and holds it
	/// until the parent closes stdin. Inert in an ordinary run.
	#[test]
	fn a_child_keeps_its_process_dir() {
		if std::env::var("TALEBOX_DIR_CHILD").is_err() {
			return;
		}
		println!("DIR={}", super::process_dir("process_dir_probe").display());
		std::io::stdout().flush().unwrap();
		let mut byte = [0u8; 1];
		let _ = std::io::stdin().read(&mut byte);
	}

	/// **Two processes, one tag**: the live one's folder survives the other's
	/// sweep, and a dead pid's folder does not.
	///
	/// The stale folder is named for a real, just-exited process with a start
	/// time that was never its own — exactly what a reused pid looks like — so
	/// the sweep has to consult `/proc` rather than trust the number.
	#[test]
	fn a_live_processs_dir_survives_the_sweep() {
		if std::env::var("TALEBOX_DIR_CHILD").is_ok() {
			// The child under a runner that runs every test in its own
			// process must not spawn itself.
			return;
		}
		let mut child = Command::new(std::env::current_exe().unwrap())
			.args([
				"--exact",
				"test_env::tests::a_child_keeps_its_process_dir",
				"--nocapture",
			])
			.env("TALEBOX_DIR_CHILD", "1")
			.stdin(Stdio::piped())
			.stdout(Stdio::piped())
			.stderr(Stdio::null())
			.spawn()
			.expect("a child test process");
		let theirs = dir_of(&mut child);
		let base = theirs.parent().expect("a base under .tmp").to_path_buf();

		let mut dead = Command::new(std::env::current_exe().unwrap())
			.args(["--list", "--exact", "no::such::test"])
			.stdout(Stdio::null())
			.stderr(Stdio::null())
			.spawn()
			.expect("a short-lived child");
		let dead_pid = dead.id();
		dead.wait().expect("the short-lived child");
		let stale = base.join(format!("{dead_pid}-0"));
		std::fs::create_dir_all(&stale).unwrap();

		// Our own first call is what sweeps the base.
		let ours = super::process_dir("process_dir_probe");
		assert_ne!(ours, theirs, "one tag, one folder per process");
		assert!(ours.is_dir());
		assert!(theirs.is_dir(), "the live child's folder was swept");
		assert!(!stale.exists(), "the dead pid's folder was kept");

		drop(child.stdin.take());
		child.wait().ok();
	}

	/// A tag is one folder for the whole process: a second call hands the same
	/// path back instead of wiping what the first call's caller put there.
	#[test]
	fn a_process_dir_is_stable_within_a_process() {
		let first = super::process_dir("process_dir_stable");
		std::fs::write(first.join("kept"), "x").unwrap();
		let second = super::process_dir("process_dir_stable");
		assert_eq!(first, second);
		assert!(
			second.join("kept").is_file(),
			"the second call wiped the folder"
		);
	}

	/// The folder the child announced, once it has announced it.
	fn dir_of(child: &mut Child) -> std::path::PathBuf {
		let out = child.stdout.take().expect("the child's stdout");
		for line in BufReader::new(out).lines() {
			let line = line.expect("a line from the child");
			if let Some(raw) = line.strip_prefix("DIR=") {
				return std::path::PathBuf::from(raw);
			}
		}
		panic!("the child exited without naming its folder")
	}
}
