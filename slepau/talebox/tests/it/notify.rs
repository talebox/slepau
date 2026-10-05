//! **The ping crosses the edge.** Promise 16, on a real box.
//!
//! `docs/notifications.md` is one sentence long where it matters: a phone
//! in a pocket has no socket to hear a ping on, so the box POSTs an empty
//! body at an address the phone registered and the phone comes and looks.
//! The unit tests own the pieces — the audience resolver, the debounce, the
//! proof that the POST carries no body (`common::push`), and the enrolment
//! door (`auth::ends`). What only a booted box can show is that the pieces
//! are actually wired to each other: that auth's `<home>/push.json` is the
//! file chunk resolves an audience against, and that the two events which
//! must not wait for somebody to refresh a screen really do reach out.
//!
//! Two rows from the plan's table, and they are the two shapes the feature
//! has:
//!
//! - **A join booking wakes `@admins`** — the one wake with no member's
//!   name on it, because the person it concerns is whoever can sign. This
//!   is what "nobody stares at a first-boot spinner" (promise 16, row 3)
//!   costs: before it, the joining box polled a print loop for its whole
//!   timeout while the admin's screen sat closed in another room.
//! - **A share wakes the person it was shared with** — the ordinary shape,
//!   and the one `push::subscribe` buys wholesale: chunk already tells the
//!   people a write concerns, and the pusher only carries that ping one hop
//!   further.
//!
//! The distributor is a socket this file holds ([`Distributor`]) rather
//! than a real ntfy: the wire under test is the box's, and a test that
//! needs the internet to be up is a test that is down.

use std::{
	io::{Read, Write},
	net::{Shutdown, TcpListener},
	sync::{Arc, Mutex},
	thread,
	time::Duration,
};

use common::utils::MutexRecover;
use serde_json::json as j;

use crate::node::{self, Node, founded, json, request, until};

/// How long a wake gets. Generous, and a poll rather than a sleep: the POST
/// leaves on a task, so "it hasn't arrived yet" and "it is never coming"
/// are the same thing until the deadline. It must clear the pusher's trailing
/// quiet ([`common::push::DEBOUNCE_SECS`], 5 s by default): the wake leaves
/// once the burst settles, and the deadline here is the poll's patience, not
/// the pusher's.
const WAKE: Duration = Duration::from_secs(40);

// ── a distributor, as a test can hold one ──────────────────────────────

/// A socket that answers 200 and remembers what arrived.
///
/// This is what UnifiedPush calls a distributor: the thing a phone hands
/// out a URL for and the box POSTs at. Raw sockets, like
/// [`node::request`] — the box under test is the only HTTP client this
/// suite needs, and a server it can't reach is not a finding about push.
struct Distributor {
	port: u16,
	seen: Arc<Mutex<Vec<Poke>>>,
}

/// One arrival: which URL was rung, and how many bytes came with it.
#[derive(Clone, Debug)]
struct Poke {
	path: String,
	body: usize,
}

impl Distributor {
	fn open() -> Self {
		let sock = TcpListener::bind("127.0.0.1:0").expect("a port to listen on");
		let port = sock.local_addr().unwrap().port();
		let seen: Arc<Mutex<Vec<Poke>>> = Default::default();
		let record = seen.clone();
		thread::spawn(move || {
			for stream in sock.incoming() {
				let Ok(mut stream) = stream else { continue };
				let record = record.clone();
				thread::spawn(move || {
					stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
					// Head first, then exactly as much body as it claims — a
					// distributor that read to close would hang on a keep-alive
					// client, which is what `reqwest` is.
					let mut raw = Vec::new();
					let mut byte = [0u8; 1];
					while !raw.ends_with(b"\r\n\r\n") {
						match stream.read(&mut byte) {
							Ok(1) => raw.push(byte[0]),
							_ => return,
						}
					}
					let head = String::from_utf8_lossy(&raw).into_owned();
					let path = head
						.lines()
						.next()
						.and_then(|line| line.split_whitespace().nth(1))
						.unwrap_or_default()
						.to_owned();
					let len: usize = head
						.lines()
						.filter_map(|line| line.split_once(':'))
						.find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
						.and_then(|(_, v)| v.trim().parse().ok())
						.unwrap_or(0);
					let mut body = vec![0u8; len];
					if len > 0 {
						stream.read_exact(&mut body).ok();
					}
					record.mlock().push(Poke {
						path,
						body: body.len(),
					});
					stream
						.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n")
						.ok();
					stream.flush().ok();
					stream.shutdown(Shutdown::Both).ok();
				});
			}
		});
		Self { port, seen }
	}

	/// The capability URL a device would hand over — one per device, so an
	/// assertion can name *which* phone was rung.
	fn url(&self, whose: &str) -> String {
		format!("http://127.0.0.1:{}/{whose}", self.port)
	}

	fn pokes(&self, whose: &str) -> Vec<Poke> {
		let want = format!("/{whose}");
		self
			.seen
			.mlock()
			.iter()
			.filter(|poke| poke.path == want)
			.cloned()
			.collect()
	}
}

// ── the household's side ───────────────────────────────────────────────

/// A login, and the phone that logged in saying where to wake it — which is
/// exactly the pair the app does at every start (`docs/notifications.md`,
/// "Endpoints ride device enrollment").
fn enrol(box_: &Node, cookie: &str, endpoint: &str) {
	let key = client::secret::DeviceKey::mint();
	let (status, res) = request(
		box_.ports.auth,
		"POST",
		"/user/device",
		Some(
			&j!({
				"key": key.public(),
				"push": { "kind": "unifiedpush", "endpoint": endpoint },
			})
			.to_string(),
		),
		Some(cookie),
	);
	assert_eq!(status, 200, "enrolling a device with an endpoint:\n{res}");
}

fn joins(box_: &Node, cookie: &str) -> Vec<serde_json::Value> {
	let (status, res) = request(box_.ports.auth, "GET", "/fed/joins", None, Some(cookie));
	assert_eq!(status, 200, "listing joins:\n{res}");
	json(&res).as_array().cloned().unwrap_or_default()
}

// ── the two rows ───────────────────────────────────────────────────────

/// **A box booked a join, and the admin is told.**
///
/// The shame this closes is written down in `docs/promises.toml`: the join
/// ceremony had nothing to send, so it polled in a print loop for its whole
/// timeout and the assertion could only ever be "the joiner gave up
/// politely". Now the assertion is *the admin was told*.
///
/// And the second half, which is why this row needs no seen-state at all:
/// approving **empties the view**. A join is an answerable row — it exists
/// while it wants an answer and is gone once it has one — so "have I already
/// looked at this?" is a question nobody has to store the answer to.
#[test]
fn a_booking_wakes_the_admins_and_approving_empties_the_view() {
	let up = Distributor::open();
	let north = founded("notify", "booking", &[]);
	let cookie = node::login_super(&north);

	// The admin's phone, holding the admin's token — which is the only way
	// the row's `admin` flag can get set, since auth writes it off the
	// record the token names.
	enrol(&north, &cookie, &up.url("admin"));

	// An invite to redeem. The joining box is a JSON body here rather than a
	// second process: `join_ceremony` owns the ceremony end to end, and what
	// this suite is about is the door's last line.
	let (status, res) = request(
		north.ports.auth,
		"POST",
		"/fed/invites",
		Some(&j!({"grant": {"tier": "member", "household": "south"}}).to_string()),
		Some(&cookie),
	);
	assert_eq!(status, 200, "minting a node invite:\n{res}");
	let mint = json(&res);

	assert!(
		up.pokes("admin").is_empty(),
		"nothing has happened yet, so nobody's phone should have rung"
	);

	let (status, res) = request(
		north.ports.auth,
		"POST",
		"/fed/join",
		Some(
			&j!({
				"id": mint["id"],
				"secret": mint["secret"],
				"node_pk": "11".repeat(32),
				"addrs": [],
			})
			.to_string(),
		),
		None,
	);
	assert_eq!(status, 200, "redeeming the invite:\n{res}");

	assert!(
		until(WAKE, || !up.pokes("admin").is_empty()),
		"a booking nobody is told about is a person watching a spinner in one \
		 room and a screen nobody opened in another:\n{}",
		north.output()
	);
	// The one thing a wake may never do is say what happened — the words
	// live in the views the woken device re-reads, and the carrier is not
	// owed them.
	assert!(
		up.pokes("admin").iter().all(|poke| poke.body == 0),
		"a wake carries nothing: {:?}",
		up.pokes("admin")
	);

	// The row is there to be answered...
	let waiting = joins(&north, &cookie);
	assert_eq!(waiting.len(), 1, "one booking is waiting: {waiting:?}");
	let id = waiting[0]["id"].as_str().expect("a join carries its id");
	let (status, res) = request(
		north.ports.auth,
		"POST",
		&format!("/fed/joins/{id}/approve"),
		None,
		Some(&cookie),
	);
	assert_eq!(status, 200, "approving {id}:\n{res}");

	// ...and answering it is what makes it go away. No seen-state anywhere.
	assert!(
		joins(&north, &cookie).is_empty(),
		"an answered row has to leave the view, or somebody has to remember \
		 which ones they already looked at"
	);
}

/// **A share wakes the person it was shared with.**
///
/// Nothing in chunk knows about push: it broadcasts "this concerns nina"
/// the way it always has, and `push::subscribe` carries that one hop
/// further for the devices with no socket open. This is the whole of step
/// 3 — one line in each socketed service — and it is the row that pays for
/// every ordinary day.
#[test]
fn a_share_wakes_the_person_it_names() {
	let up = Distributor::open();
	let north = founded("notify", "share", &[]);
	let cookie = node::login_super(&north);

	node::new_member(&north, &cookie, node::GRANDMA.0, node::GRANDMA.1);
	let grandmas = node::login(&north, node::GRANDMA.0, node::GRANDMA.1);
	enrol(&north, &grandmas, &up.url("grandma"));

	// `share:` is a block line now (`docs/notes.md`, format v2): the block is
	// the tail, and it counts only when a blank line sets it off — so the
	// same line that used to sit under the body is prose today.
	node::write_note(
		&north,
		&cookie,
		&format!("# Packing list\n\ntent\n\nshare: {} r\n", node::GRANDMA.0),
	);

	assert!(
		until(WAKE, || !up.pokes("grandma").is_empty()),
		"a note shared with somebody whose phone is asleep is a note they \
		 find next Tuesday:\n{}",
		north.output()
	);
	assert!(
		up.pokes("grandma").iter().all(|poke| poke.body == 0),
		"a wake carries nothing: {:?}",
		up.pokes("grandma")
	);

	// The debounce is the budget's bottom layer: a burst of writes is one
	// wake, because the push carries nothing and the woken device re-reads
	// *all* its views — a second poke inside the window would tell it
	// precisely what the first one did.
	let before = up.pokes("grandma").len();
	for n in 0..3 {
		node::write_note(
			&north,
			&cookie,
			&format!("# List {n}\n\nstove\n\nshare: {} r\n", node::GRANDMA.0),
		);
	}
	// One wake for the burst, and it leaves once the three writes have
	// stopped (`common/src/push.rs::owed`). So the claim is a count, not a
	// silence: waiting for the burst's wake and then a moment longer is what
	// makes "one" a fact about the burst rather than about the clock — with
	// a quiet this short, waiting a fixed window instead would fail the
	// moment the wake left inside it.
	let again = || up.pokes("grandma").len() > before;
	assert!(
		until(WAKE, again),
		"three writes and not one wake is a burst that was dropped, not \
		 collapsed:\n{}",
		north.output()
	);
	assert!(
		!until(Duration::from_secs(3), || up.pokes("grandma").len()
			> before + 1),
		"three writes in one breath rang the phone once per write: {:?}",
		up.pokes("grandma")
	);
}
