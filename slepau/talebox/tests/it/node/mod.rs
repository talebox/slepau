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

#![allow(dead_code)]

use std::{
	collections::BTreeMap,
	ffi::CStr,
	fs::File,
	io::{Read, Write},
	net::{Shutdown, TcpListener, TcpStream},
	os::fd::{AsRawFd, FromRawFd, OwnedFd},
	path::Path,
	process::{Child, Command, Stdio},
	sync::{
		atomic::{AtomicU16, Ordering},
		Arc, Mutex,
	},
	thread::JoinHandle,
	time::{Duration, Instant},
};

use pasetors::{
	keys::{AsymmetricKeyPair, Generate},
	version4::V4,
};
use serde_json::json as j;

use crate::tmp::TmpDir;

/// How long a leg of a ceremony may take before a suite calls it broken.
///
/// Thirty seconds, because [`Spawn::start`] takes both taxes off: the joiner
/// polls five times a second instead of once every five (`TALEBOX_JOIN_POLL_MS`)
/// and argon2 runs at test cost (`ARGON2_LIGHT`). It was 120 s while a single
/// "not yet" cost five, and at that size a genuinely hung ceremony held a
/// thread for two minutes before it read red. A deadline nobody waits out is
/// worth having; one that turns a bug into a coffee break is not.
pub const CEREMONY: Duration = Duration::from_secs(30);

/// The port block these tests own, below Linux's ephemeral range
/// (32768–60999) so nothing the kernel hands out lands in it, and clear of
/// the dev lanes (4000–4007, 8000, 8123, 8140, 8160).
const PORT_BASE: u16 = 21000;
const PORT_SPAN: u16 = 2000;

/// A port nothing is listening on **and nothing else in this process has
/// been given**.
///
/// The obvious version — bind `:0`, read the port, drop the listener — was
/// fine while each suite was its own process and four ran at a time. In one
/// binary twenty tests boot boxes at once, five ports each, and that version
/// can hand the same number to two of them: the kernel is free to re-offer a
/// port the moment it is released, and a box takes hundreds of milliseconds
/// to get from here to `bind`. The loser's service dies and the test reads
/// "connection refused" from somewhere unrelated.
///
/// So: a counter, handed out once each, with a bind to prove the number is
/// actually free right now. Still not airtight against another *process* —
/// nothing is — but the collision this shape introduced is gone.
pub fn free_port() -> u16 {
	static NEXT: AtomicU16 = AtomicU16::new(PORT_BASE);
	loop {
		let port = NEXT.fetch_add(1, Ordering::Relaxed);
		assert!(
			port < PORT_BASE + PORT_SPAN,
			"ran out of test ports at {port}; {PORT_SPAN} were not enough, or \
			 something is leaking boxes"
		);
		if TcpListener::bind(("127.0.0.1", port)).is_ok() {
			return port;
		}
	}
}

pub struct Ports {
	pub auth: u16,
	pub chunk: u16,
	pub media: u16,
	pub vreji: u16,
	pub web: u16,
}

impl Ports {
	fn ephemeral() -> Self {
		Self {
			auth: free_port(),
			chunk: free_port(),
			media: free_port(),
			vreji: free_port(),
			web: free_port(),
		}
	}
}

/// A dist with just enough in it to answer the paths the door answers.
pub fn fake_dist(root: &Path) {
	for (path, body) in [
		("talebox/home.html", "<h1>front door</h1>"),
		("chunk/home.html", "<h1>chunk home</h1>"),
		("chunk/index.html", "<h1>chunk app</h1>"),
		("auth/home.html", "<h1>auth home</h1>"),
		("auth/index.html", "<h1>auth app</h1>"),
		("login/index.html", "<h1>login</h1>"),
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
				media: node.ports.media,
				vreji: node.ports.vreji,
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

		let p = |name: &str| self.dir.join(name).to_string_lossy().into_owned();
		let mut cmd = Command::new(env!("CARGO_BIN_EXE_talebox"));
		cmd
			.env("LOG_LEVEL", "info")
			.env("TALEBOX_DATA", p(""))
			.env("K_PUBLIC", p("public.k"))
			.env("K_SECRET", p("secret.k"))
			.env("K_FAMILY", p("family.k"))
			.env("K_NODE", p("node.k"))
			.env("K_ROOT", p("root.k"))
			.env("K_ROOT_PUB", p("root.pub"))
			.env("REVOKED_PATH", p("revoked.json"))
			.env("DB_PATH_LOG", p("vreji_db"))
			.env("POOL_FOLDER", p("pool"))
			.env("TALEBOX_BINARY", p("talebox"))
			.env("AUTH_SOCKET", format!("127.0.0.1:{}", self.ports.auth))
			.env("AUTH_DB_PATH", p("auth.db.json"))
			.env("AUTH_CACHE_PATH", p("auth.cache.json"))
			.env("AUTH_DB_BACKUP_FOLDER", p("auth_back"))
			.env("CHUNK_SOCKET", format!("127.0.0.1:{}", self.ports.chunk))
			.env("CHUNK_DB_PATH", p("chunk.db.json"))
			.env("CHUNK_CACHE_PATH", p("chunk.cache.json"))
			.env("CHUNK_DB_BACKUP_FOLDER", p("chunk_back"))
			.env("MEDIA_SOCKET", format!("127.0.0.1:{}", self.ports.media))
			.env("MEDIA_DB_PATH", p("media.db.json"))
			.env("MEDIA_CACHE_PATH", p("media.cache.json"))
			.env("MEDIA_DB_BACKUP_FOLDER", p("media_back"))
			.env("MEDIA_MEDIA_FOLDER", p("media"))
			.env("MEDIA_CACHE_FOLDER", p("media_cache"))
			.env("VREJI_SOCKET", format!("127.0.0.1:{}", self.ports.vreji))
			.env(
				"TALEBOX_WEB_SOCKET",
				format!("127.0.0.1:{}", self.ports.web),
			)
			.env("TALEBOX_WEB_DIST", p("dist"))
			.env(
				"TALEBOX_FIRST_BOOT",
				if self.first_boot { "1" } else { "0" },
			)
			.env("RATE_LIMIT_FACTOR", "1000")
			// The two test cadences. Both are knobs on the *shipped* loop, not
			// alternative code paths — see `pool::escrow::argon2_light` and
			// `talebox::first_boot::join_poll_interval` for why each exists.
			.env("ARGON2_LIGHT", "1")
			.env("TALEBOX_JOIN_POLL_MS", "200")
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

fn drain(
	mut pipe: impl Read + Send + 'static,
	into: Arc<Mutex<String>>,
) -> JoinHandle<()> {
	std::thread::spawn(move || {
		let mut buf = [0u8; 4096];
		while let Ok(read) = pipe.read(&mut buf) {
			if read == 0 {
				return;
			}
			let mut out = into.lock().unwrap();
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
	pub fn output(&self) -> String { self.out.lock().unwrap().clone() }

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
		let deadline = Instant::now() + within;
		loop {
			if self.out.lock().unwrap().contains(needle) {
				return self.output();
			}
			if let Some(child) = self.child.as_mut() {
				if let Ok(Some(status)) = child.try_wait() {
					// Let the drains finish before quoting the output, or the
					// panic message is missing the last thing it printed.
					std::thread::sleep(Duration::from_millis(100));
					if self.out.lock().unwrap().contains(needle) {
						return self.output();
					}
					panic!(
						"the box exited ({status}) before printing {needle:?}:\n{}",
						self.output()
					);
				}
			}
			assert!(
				Instant::now() < deadline,
				"waited {within:?} for {needle:?} and got:\n{}",
				self.output()
			);
			std::thread::sleep(Duration::from_millis(100));
		}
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

	pub fn waits_up(&self) { request(self.ports.web, "GET", "/", None, None); }
}

// ── the founding ceremony ──────────────────────────────────────────────

/// A box past its own first boot, **serving**.
///
/// The founding path is two questions — "new household or join?" and "have you
/// written the passphrase down?" — and it is not optional: the gate refuses to
/// boot a box with no recovery path. So a suite that wants a founded box has
/// to actually perform the ceremony, which is what this does.
pub fn founded(what: &str, test: &str, env: &[(&str, &str)]) -> Node {
	let mut spawn = Spawn::new(what, test).first_boot(true).interactive();
	for (key, value) in env {
		spawn = spawn.env(key, value);
	}
	let mut box_ = spawn.start();
	box_.wait_for_line("Type 1, 2, or 3", CEREMONY);
	box_.say("1");
	// The doc at epoch 1 is what every federation assertion is a diff against.
	box_.wait_for_line("Placement doc: signed, epoch 1", CEREMONY);
	// The one mandatory question. Anything but "yes" stops the boot.
	box_.wait_for_line("Type 'yes' to continue", CEREMONY);
	box_.say("yes");
	box_.wait_for_line("Recovery kit: sealed", CEREMONY);
	box_.waits_up();
	box_
}

// ── the family, as a test needs it ─────────────────────────────────────

/// The first `POST /register` on an empty DB is the bootstrap: it mints the
/// super admin *and* the "Default Site" that answers any host. It hands back a
/// sentence, not a session — the login is separate, and a super logs in with
/// `?admin=true` because a super is not a member of any site.
pub fn super_admin(box_: &Node, user: &str, pass: &str) -> String {
	let body = j!({ "user": user, "pass": pass }).to_string();
	let (status, res) = request(box_.ports.auth, "POST", "/register", Some(&body), None);
	assert_eq!(status, 200, "bootstrapping the super admin:\n{res}");
	login_admin(box_, user, pass)
}

pub fn login_admin(box_: &Node, user: &str, pass: &str) -> String {
	let body = j!({ "user": user, "pass": pass }).to_string();
	let (status, res) = request(
		box_.ports.auth,
		"POST",
		"/login?admin=true",
		Some(&body),
		None,
	);
	assert_eq!(status, 200, "admin login:\n{res}");
	cookie_of(&res)
}

pub fn login(box_: &Node, user: &str, pass: &str) -> String {
	let body = j!({ "user": user, "pass": pass }).to_string();
	let (status, res) = request(box_.ports.auth, "POST", "/login", Some(&body), None);
	assert_eq!(status, 200, "{user} logs in:\n{res}");
	cookie_of(&res)
}

/// The household's one site, as the bootstrap made it. Every user endpoint is
/// under `/sites/{id}/`, so a test that touches a member needs this first.
///
/// The listing is a `DataSlice`, so the sites are under `items` — not the bare
/// array a reader would guess.
pub fn site_id(box_: &Node, admin: &str) -> String {
	let (status, res) = request(box_.ports.auth, "GET", "/sites", None, Some(admin));
	assert_eq!(status, 200, "listing sites:\n{res}");
	json(&res)["items"][0]["id"]
		.as_str()
		.map(str::to_owned)
		.unwrap_or_else(|| panic!("the bootstrap should have left one site:\n{res}"))
}

/// How long a token minted here lives.
///
/// There is no env var for this: `mint` takes the *site's* `max_age`, and the
/// bootstrap hardcodes the Default Site to 24 hours. So a test that wants a
/// TTL it can wait out has to set it the way the admin screen does — a whole
/// `SiteSet`, because the endpoint is a PUT and not a patch.
pub fn set_site_max_age(box_: &Node, admin: &str, site: &str, secs: usize) {
	let (status, res) = request(
		box_.ports.auth,
		"PUT",
		&format!("/sites/{site}"),
		Some(
			&j!({
				"name": "Default Site",
				"hosts": ["any"],
				"max_age": secs,
				"claims": {},
			})
			.to_string(),
		),
		Some(admin),
	);
	assert!(
		status == 200 || status == 204,
		"setting the site's token TTL:\n{res}"
	);
}

/// A member of the household. The body is the `(user, pass)` tuple
/// `post_user` deserializes, which is a JSON array and not an object.
pub fn new_member(box_: &Node, admin: &str, site: &str, user: &str, pass: &str) {
	let (status, res) = request(
		box_.ports.auth,
		"POST",
		&format!("/sites/{site}/users"),
		Some(&j!([user, pass]).to_string()),
		Some(admin),
	);
	assert!(status == 200 || status == 201, "creating {user}:\n{res}");
}

pub fn revoke_member(box_: &Node, admin: &str, site: &str, user: &str) {
	let (status, res) = request(
		box_.ports.auth,
		"POST",
		&format!("/sites/{site}/users/{user}/revoke"),
		None,
		Some(admin),
	);
	assert!(
		status == 200 || status == 204,
		"revoking {user} through the admin door:\n{res}"
	);
}

/// The help desk resetting somebody's password: a `UserSet` patch, which is
/// the surface the admin screen uses.
pub fn set_password(box_: &Node, admin: &str, site: &str, user: &str, pass: &str) {
	let (status, res) = request(
		box_.ports.auth,
		"PATCH",
		&format!("/sites/{site}/users/{user}"),
		Some(&j!({ "pass": pass }).to_string()),
		Some(admin),
	);
	assert!(
		status == 200 || status == 204,
		"resetting {user}'s password:\n{res}"
	);
}

/// An authenticated read on chunk.
///
/// There is no `GET /chunks` — the app reads over `/stream` — so search is the
/// smallest read the HTTP door offers behind `auth_required`. Returned rather
/// than asserted: half the callers want the status code itself.
pub fn chunk_read(box_: &Node, cookie: &str, term: &str) -> (u16, String) {
	request(
		box_.ports.chunk,
		"GET",
		&format!("/search/{}", escaped(term)),
		None,
		Some(cookie),
	)
}

/// Percent-encodes everything a request line can't carry literally. A term
/// with a space in it is a 400 before it ever reaches a handler, which reads
/// as "the search refused me" rather than "the test wrote a bad URL".
fn escaped(term: &str) -> String {
	term
		.bytes()
		.map(|b| match b {
			b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
				(b as char).to_string()
			},
			_ => format!("%{b:02X}"),
		})
		.collect()
}

/// Writes a note.
///
/// The reply is empty on purpose: a create's id reaches the author over
/// `/stream`, not in the response body, so an HTTP-only caller writes blind
/// and looks the note up by its words. [`find_note`] is that lookup.
pub fn write_note(box_: &Node, cookie: &str, value: &str) {
	let (status, res) = request(
		box_.ports.chunk,
		"PUT",
		"/chunks",
		Some(&j!({ "value": value }).to_string()),
		Some(cookie),
	);
	assert_eq!(
		status,
		200,
		"writing a note:\n{res}\n— the box said —\n{}",
		box_.output()
	);
}

/// The id of the one note matching `term`. Search answers a bare array of
/// `ChunkView`, capped at ten.
pub fn find_note(box_: &Node, cookie: &str, term: &str) -> String {
	let (status, res) = chunk_read(box_, cookie, term);
	assert_eq!(status, 200, "searching for {term:?}:\n{res}");
	json(&res)[0]["id"]
		.as_str()
		.unwrap_or_else(|| panic!("no note matching {term:?}:\n{res}"))
		.to_owned()
}

/// The safety screen. Gated on `status:read`, which an admin short-circuits —
/// a plain member cannot see it, and that is the point of the capability.
pub fn safety(box_: &Node, admin: &str) -> serde_json::Value {
	let (status, res) = request(box_.ports.vreji, "GET", "/safety", None, Some(admin));
	assert_eq!(status, 200, "the safety view:\n{res}");
	json(&res)
}

// ── the wire, by hand ──────────────────────────────────────────────────

/// One HTTP/1.1 request, no client library. `cookie` is the whole header
/// value, which is how a browser sends it.
pub fn request(
	port: u16,
	method: &str,
	path: &str,
	body: Option<&str>,
	cookie: Option<&str>,
) -> (u16, String) {
	let deadline = Instant::now() + Duration::from_secs(30);
	let mut stream = loop {
		match TcpStream::connect(("127.0.0.1", port)) {
			Ok(v) => break v,
			Err(err) if Instant::now() < deadline => {
				std::thread::sleep(Duration::from_millis(100));
				let _ = err;
			},
			Err(err) => panic!("nothing answered on {port}: {err}"),
		}
	};
	stream.set_read_timeout(Some(Duration::from_secs(30))).ok();

	let body = body.unwrap_or_default();
	// `X-Real-IP` because the services take their client IP from it and refuse
	// a request without one. nginx sets it; a request straight at a port has
	// always had to say it itself.
	let cookie = cookie
		.map(|v| format!("Cookie: {v}\r\n"))
		.unwrap_or_default();
	let req = format!(
		"{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
		X-Real-IP: 127.0.0.1\r\n{cookie}\
		Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
		body.len()
	);
	stream.write_all(req.as_bytes()).unwrap();
	stream.flush().unwrap();
	let mut out = Vec::new();
	stream.read_to_end(&mut out).ok();
	stream.shutdown(Shutdown::Both).ok();

	let text = String::from_utf8_lossy(&out).into_owned();
	if text.is_empty() {
		// Accepted the connection, then closed it without a status line. Not
		// garbage and not a status — it is what a panicking handler looks like
		// from the outside, so it gets its own code and the caller gets to
		// print the box's own output beside it.
		return (0, text);
	}
	let status = text
		.split_whitespace()
		.nth(1)
		.and_then(|v| v.parse().ok())
		.unwrap_or_else(|| panic!("{port} {path} answered garbage: {text:?}"));
	(status, text)
}

/// The body of an HTTP/1.1 response, parsed.
pub fn json(response: &str) -> serde_json::Value {
	let body = response
		.split_once("\r\n\r\n")
		.map(|(_, b)| b)
		.unwrap_or_default();
	serde_json::from_str(body).unwrap_or(serde_json::Value::Null)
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

/// Polls until `check` holds. The ceremonies are asynchronous by design — a
/// human clicks when a human clicks — so every assertion about one has to be
/// an eventually.
pub fn until(within: Duration, mut check: impl FnMut() -> bool) -> bool {
	let deadline = Instant::now() + within;
	loop {
		if check() {
			return true;
		}
		if Instant::now() >= deadline {
			return false;
		}
		std::thread::sleep(Duration::from_millis(250));
	}
}
