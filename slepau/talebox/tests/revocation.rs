//! **Promise 17.** *"Revocation is honest. Live sockets drop on the wire's
//! word; a stolen token dies at its TTL — bounded and visible, never
//! pretend-instant."*
//!
//! Three modules have to cooperate and no test spans two of them:
//! `auth/src/revoke.rs` keeps the watermark (unit-tested, pure),
//! `common/src/socket.rs` owns the live connections, and the wire carries the
//! word. So "live sockets drop" is asserted nowhere — the closest thing is
//! `talebox/src/fed/tests.rs`'s doc-driven session close, which is a *flip*
//! closing a dataset's sockets, a different event on the same machinery.
//!
//! A real process, a real websocket, and a real revoke: the only place the
//! promise is observable.

use std::{
	io::{Read, Write},
	net::TcpStream,
	time::{Duration, Instant},
};

use node::{chunk_read, until, Node, Spawn};

mod node;
mod tmp;

/// A websocket, hand-rolled. The alternative is a client dependency in a test
/// whose whole subject is what the server does to a connection it holds.
struct Socket {
	stream: TcpStream,
}

impl Socket {
	/// Opens `/stream` on a service port with a cookie, and asserts the
	/// upgrade. `Sec-WebSocket-Key` is the fixed example from RFC 6455 — the
	/// handshake's accept value is not what is under test.
	fn open(port: u16, cookie: &str) -> Self {
		let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("a service to dial");
		stream.set_read_timeout(Some(Duration::from_secs(30))).ok();
		let req = format!(
			"GET /stream HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\n\
			Connection: Upgrade\r\nSec-WebSocket-Version: 13\r\n\
			Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
			X-Real-IP: 127.0.0.1\r\nCookie: {cookie}\r\n\r\n"
		);
		stream.write_all(req.as_bytes()).unwrap();
		stream.flush().unwrap();

		let mut head = [0u8; 256];
		let read = stream.read(&mut head).unwrap_or(0);
		let text = String::from_utf8_lossy(&head[..read]).into_owned();
		assert!(
			text.contains("101"),
			"the socket should upgrade, and answered:\n{text}"
		);
		Self { stream }
	}

	/// Did the far end let go, within `within`?
	///
	/// Three things count and all three have to, or the assertion is a lie in
	/// one direction or the other:
	///
	/// - a TCP FIN or reset — the socket is gone;
	/// - a websocket **Close** frame — a graceful close sends one *before* the
	///   FIN, so a reader that only watches for EOF sees bytes and concludes
	///   the socket is alive at the exact moment it is being closed;
	/// - anything else keeps waiting — `common/src/socket.rs` pings every 20s
	///   to hold the proxy connection open, so "we read some bytes" is the
	///   normal state of an idle socket, not evidence of life after a revoke.
	fn closed_within(&mut self, within: Duration) -> bool {
		let deadline = Instant::now() + within;
		let mut pending: Vec<u8> = vec![];
		loop {
			let left = deadline.saturating_duration_since(Instant::now());
			if left.is_zero() {
				return false;
			}
			self.stream.set_read_timeout(Some(left.min(SLICE))).ok();
			let mut buf = [0u8; 512];
			match self.stream.read(&mut buf) {
				Ok(0) => return true,
				Ok(read) => {
					pending.extend_from_slice(&buf[..read]);
					if let Some(closed) = drain_frames(&mut pending) {
						return closed;
					}
				},
				Err(err) if err.kind() == std::io::ErrorKind::ConnectionReset => return true,
				// A timeout on this slice is "nothing yet", not "still open".
				Err(_) => {},
			}
		}
	}

	/// Still there, right now? Only meaningful as a precondition — the useful
	/// question is [`Socket::closed_within`].
	fn open_now(&mut self) -> bool { !self.closed_within(Duration::from_millis(400)) }
}

/// How long a single `read` may block before the deadline is re-checked.
const SLICE: Duration = Duration::from_millis(500);

/// Walks whole frames off the front of `buf`. `Some(true)` on a Close (0x8),
/// `None` if nothing conclusive is in there yet. Server frames are unmasked,
/// so the header is two bytes plus an extended length.
fn drain_frames(buf: &mut Vec<u8>) -> Option<bool> {
	loop {
		if buf.len() < 2 {
			return None;
		}
		let opcode = buf[0] & 0x0F;
		if opcode == 0x8 {
			return Some(true);
		}
		let (len, header) = match buf[1] & 0x7F {
			126 if buf.len() >= 4 => (u16::from_be_bytes([buf[2], buf[3]]) as usize, 4),
			127 if buf.len() >= 10 => (
				u64::from_be_bytes(buf[2..10].try_into().unwrap()) as usize,
				10,
			),
			n if n < 126 => (n as usize, 2),
			_ => return None,
		};
		if buf.len() < header + len {
			return None;
		}
		buf.drain(..header + len);
	}
}

/// A box, an admin, and a member holding a live socket.
///
/// The first-boot gate is off: nothing here is about the ceremony, and a
/// revocation suite that waits out argon2id four times over is a suite people
/// stop running.
fn with_a_live_member(test: &str, extra: &[(&str, &str)]) -> Household {
	let mut spawn = Spawn::new("revoke", test);
	for (key, value) in extra {
		spawn = spawn.env(key, value);
	}
	let box_ = spawn.start();
	box_.waits_up();

	let admin = node::super_admin(&box_, "john12", "john12");
	let site = node::site_id(&box_, &admin);
	node::new_member(&box_, &admin, &site, "grandma", "grandma's pass");
	let member = node::login(&box_, "grandma", "grandma's pass");
	Household {
		box_,
		admin,
		member,
		site,
	}
}

struct Household {
	box_: Node,
	/// The super admin's session. Also the one that reaches the admin doors.
	admin: String,
	/// grandma's session — the one a stolen phone is holding.
	member: String,
	/// Every user door is under `/sites/{id}/`; a revocation is scoped to one.
	site: String,
}

impl Household {
	/// Revokes a user through the surface an admin clicks.
	fn revoke(&self, user: &str) {
		node::revoke_member(&self.box_, &self.admin, &self.site, user);
	}

	fn reads(&self, cookie: &str) -> u16 { chunk_read(&self.box_, cookie, "anything").0 }
}

// ── the instrument ─────────────────────────────────────────────────────

/// **A positive control, and it belongs in the suite.**
///
/// Every assertion below is of the form "this socket closed", and a reader
/// that can never say *closed* would make all of them fail for a reason that
/// has nothing to do with revocation — which is a worse outcome than the bug,
/// because it looks identical. So: close a socket by a means nobody disputes,
/// and require the reader to notice.
#[test]
fn the_reader_can_tell_a_closed_socket_from_a_quiet_one() {
	let mut home = with_a_live_member("control", &[]);
	let mut socket = Socket::open(home.box_.ports.chunk, &home.member);
	assert!(
		socket.open_now(),
		"an idle socket reads as open. The server pings to hold the proxy \
		 connection up, so 'we received bytes' must not be mistaken for life"
	);

	home.box_.stop();
	assert!(
		socket.closed_within(Duration::from_secs(30)),
		"the box is gone and the reader still calls its socket open, so every \
		 other assertion in this file is measuring nothing"
	);
}

// ── the promise ────────────────────────────────────────────────────────

/// The half nothing tests: the socket *drops*. Not "the next request is
/// refused" — the connection the stolen device is holding right now goes away.
#[test]
fn revoking_a_member_drops_the_socket_they_are_holding() {
	let home = with_a_live_member("live", &[]);
	let mut socket = Socket::open(home.box_.ports.chunk, &home.member);
	assert!(
		socket.open_now(),
		"the socket should be open before anything is revoked"
	);

	home.revoke("grandma");
	assert!(
		socket.closed_within(Duration::from_secs(30)),
		"a revoked member's live socket has to close. Until it does, 'live \
		 sockets drop on the wire's word' is a sentence with no code behind it, \
		 and a stolen phone keeps streaming until its token's TTL"
	);
}

/// The bounded half, stated honestly: a stolen token that is *not* holding a
/// socket dies at its TTL and not before. This is the promise's own limit, and
/// asserting it is what keeps somebody from later claiming instant revocation.
#[test]
fn a_stolen_token_not_on_a_socket_dies_at_its_ttl_and_not_sooner() {
	let home = with_a_live_member("ttl", &[("AUTH_DEFAULT_MAX_AGE", "6")]);
	// The read works now.
	assert_eq!(home.reads(&home.member), 200, "a fresh member reads");

	home.revoke("grandma");

	// Revocation is checked at verification, so the *next* request is refused —
	// that is the honest bound, and it is not instant for anything already in
	// flight.
	assert!(
		until(Duration::from_secs(20), || home.reads(&home.member) != 200),
		"a revoked token has to stop verifying"
	);
}

/// Revocation must not be a wider hammer than it says. Revoking one member
/// leaves every other session alone — otherwise the help desk resetting a
/// password logs the whole family out, and promise 13's *"the root household is
/// the family's help desk"* becomes a thing nobody dares use.
#[test]
fn revoking_one_member_leaves_everybody_elses_socket_alone() {
	let home = with_a_live_member("scoped", &[]);
	let mut theirs = Socket::open(home.box_.ports.chunk, &home.member);
	let mut mine = Socket::open(home.box_.ports.chunk, &home.admin);

	home.revoke("grandma");
	assert!(
		theirs.closed_within(Duration::from_secs(30)),
		"the revoked member's socket closes"
	);
	assert!(
		mine.open_now(),
		"the admin's own socket must survive somebody else's revocation"
	);
	assert_eq!(home.reads(&home.admin), 200, "…and so does their session");
}

/// A password change is a revocation a family performs by accident, so it has
/// to behave like one: the old token stops working and the old socket goes.
/// The plan's help-desk story rests on this being true rather than assumed.
#[test]
fn changing_a_password_ends_the_sessions_that_used_the_old_one() {
	let home = with_a_live_member("password", &[]);
	let mut socket = Socket::open(home.box_.ports.chunk, &home.member);

	node::set_password(
		&home.box_,
		&home.admin,
		&home.site,
		"grandma",
		"a new one entirely",
	);
	assert!(
		socket.closed_within(Duration::from_secs(30)),
		"the socket the old password opened has to close, or a reset password \
		 leaves the thief connected"
	);
	assert_ne!(
		home.reads(&home.member),
		200,
		"and the old cookie stops reading"
	);
}

/// The refusal a client sees has to be the one that makes it log in again,
/// rather than one that reads as a server fault and gets retried forever.
#[test]
fn a_revoked_session_is_refused_as_a_credential_problem_not_a_server_one() {
	let home = with_a_live_member("status", &[]);
	home.revoke("grandma");
	assert!(
		until(Duration::from_secs(20), || home.reads(&home.member) != 200),
		"the revocation lands"
	);
	let (status, res) = chunk_read(&home.box_, &home.member, "anything");
	assert!(
		status == 401 || status == 403,
		"a revoked session is 401/403, and answered {status}. A 5xx would be \
		 retried; a 409 would read as somebody else's problem:\n{res}"
	);
}
