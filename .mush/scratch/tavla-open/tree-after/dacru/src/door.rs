//! A scripted loopback door for the in-crate tests: answers what it's
//! told, in order, one connection per ask — the way the rooms' wire dials
//! (`connection: close`) — and remembers what was asked. Past the script
//! the listener is gone and a dial fails, which the wire reads as "nobody
//! answered". Shared by the rooms' and the courier's tests.
//!
//! It is also where the **request framer** lives (D15). Three hand-rolled
//! fakes had grown their own copy of "read the head to the blank line,
//! then exactly the body its `content-length` announces" — this door,
//! `send.rs`'s busy door and `takeout.rs`'s stateful node — with the same
//! off-by-one traps in each. [`Asked`] is the one copy; a fake that needs
//! to *decide* what to answer (rather than read a script) uses
//! [`read_request`] and [`answer`] and keeps only its own decision.
//! raw guards: the takes below `#[cfg(test)]` are deliberate. Every
//! production lock in this crate goes through `lock_ok` (`src/lock.rs`),
//! which also clears the poison and names the caller once; in a test a
//! poisoned lock is a finding and it should be loud.

use std::{
	io::{self, Read, Write},
	net::{TcpListener, TcpStream},
	sync::{
		Arc, Mutex,
		atomic::{AtomicU64, Ordering},
	},
};

use client::conn::Config;

/// One request, off the socket: the method and path asked for, the head as
/// it arrived, and exactly the body it announced.
pub(crate) struct Asked {
	pub method: String,
	pub path: String,
	pub head: String,
	pub body: Vec<u8>,
}

impl Asked {
	/// One header, if it's there — case-insensitively, the way HTTP means
	/// it.
	pub fn header(&self, name: &str) -> Option<&str> {
		self.head.lines().find_map(|line| {
			line
				.split_once(':')
				.filter(|(key, _)| key.eq_ignore_ascii_case(name))
				.map(|(_, value)| value.trim())
		})
	}
}

/// Reads one request whole: the head up to the blank line, then exactly
/// the announced body — so the client's write never sees a reset before
/// its own read.
pub(crate) fn read_request(stream: &mut TcpStream) -> io::Result<Asked> {
	let mut raw = Vec::new();
	let mut chunk = [0u8; 4096];
	loop {
		let read = stream.read(&mut chunk)?;
		if read == 0 {
			return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
		}
		raw.extend_from_slice(&chunk[..read]);
		let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
			continue;
		};
		let head = String::from_utf8_lossy(&raw[..end]).into_owned();
		let mut start = head.split_whitespace();
		let method = start.next().unwrap_or("?").to_string();
		let path = start.next().unwrap_or("?").to_string();
		let announced: usize = head
			.lines()
			.find_map(|line| {
				line
					.split_once(':')
					.filter(|(key, _)| key.eq_ignore_ascii_case("content-length"))
			})
			.and_then(|(_, value)| value.trim().parse().ok())
			.unwrap_or(0);
		let mut body = raw[end + 4..].to_vec();
		if body.len() < announced {
			let mut rest = vec![0u8; announced - body.len()];
			stream.read_exact(&mut rest)?;
			body.extend_from_slice(&rest);
		}
		body.truncate(announced);
		return Ok(Asked {
			method,
			path,
			head,
			body,
		});
	}
}

/// Answers one request and closes — the shape `client::conn` dials.
pub(crate) fn answer(stream: &mut TcpStream, status: u16, body: &[u8]) -> io::Result<()> {
	let head = format!(
		"HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
		body.len()
	);
	stream.write_all(head.as_bytes())?;
	stream.write_all(body)?;
	stream.flush()
}

pub(crate) struct Door {
	pub port: u16,
	asked: Arc<Mutex<Vec<String>>>,
	/// Connections an `Answer::Stall` has accepted. The signal a test waits
	/// on to know a request is *on the wire* rather than merely queued —
	/// the wire's own "asked", for a door that never gets to read one.
	stalls: Arc<AtomicU64>,
	// Bodies a stall kept, in arrival order — the field holds the shape.
	#[allow(
		clippy::type_complexity,
		reason = "the stalled bodies the door records, spelled on the field that holds them"
	)]
	bodies: Arc<Mutex<Vec<(String, Vec<u8>)>>>,
}

/// What one accepted connection does.
enum Answer {
	/// Reads the request, answers this status and body.
	Reply(u16, &'static str),
	/// Accepts and never answers — the stalled node.
	Stall,
}

impl Door {
	/// Answers `script` in order, then goes away.
	pub fn open(script: Vec<(u16, &'static str)>) -> Self {
		Self::serve(Box::new(
			script.into_iter().map(|(s, b)| Answer::Reply(s, b)),
		))
	}

	/// A door that answers the same thing to every ask, forever — the
	/// hostile pager, the node that never changes its mind.
	pub fn forever(status: u16, body: &'static str) -> Self {
		Self::serve(Box::new(std::iter::repeat_with(move || {
			Answer::Reply(status, body)
		})))
	}

	/// A door that accepts every connection and never answers any of
	/// them — the node that went quiet with the socket open.
	pub fn stalled() -> Self {
		Self::serve(Box::new(std::iter::repeat_with(|| Answer::Stall)))
	}

	fn serve(script: Box<dyn Iterator<Item = Answer> + Send>) -> Self {
		let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
		let port = listener.local_addr().unwrap().port();
		let asked = Arc::new(Mutex::new(Vec::new()));
		let asked_ = asked.clone();
		let stalls = Arc::new(AtomicU64::new(0));
		let stalls_ = stalls.clone();
		let bodies = Arc::new(Mutex::new(Vec::new()));
		let bodies_ = bodies.clone();
		std::thread::spawn(move || {
			// The stalled connections, kept open until the door is dropped
			let mut held = Vec::new();
			for answer in script {
				let Ok((mut stream, _)) = listener.accept() else {
					break;
				};
				let (status, body) = match answer {
					Answer::Reply(s, b) => (s, b),
					Answer::Stall => {
						stalls_.fetch_add(1, Ordering::SeqCst);
						held.push(stream);
						continue;
					},
				};
				if let Ok(request) = read_request(&mut stream) {
					bodies_
						.lock()
						.unwrap()
						.push((request.path.clone(), request.body));
					asked_.lock().unwrap().push(request.path);
				}
				self::answer(&mut stream, status, body.as_bytes()).ok();
			}
		});
		Self {
			port,
			asked,
			stalls,
			bodies,
		}
	}

	/// The paths asked so far, in order.
	pub fn asked(&self) -> Vec<String> { self.asked.lock().unwrap().clone() }

	/// How many connections a stalled door has accepted — a request that is
	/// in flight and unanswered. Zero on a door that answers.
	pub fn stalls(&self) -> u64 { self.stalls.load(Ordering::SeqCst) }

	/// The requests asked so far, path and body — for the seams a body
	/// carries (a tree entry's name), which [`asked`](Self::asked) alone
	/// can't tell apart.
	pub fn asked_bodies(&self) -> Vec<(String, Vec<u8>)> {
		self.bodies.lock().unwrap().clone()
	}

	/// A media-door config pointed at this door.
	pub fn config(&self) -> Config {
		Config::at(
			format!("http://127.0.0.1:{}", self.port),
			"/kurji/stream",
			false,
			false,
		)
		.expect("a loopback address is a target")
	}
}

#[cfg(test)]
mod tests {
	use std::net::TcpStream;

	use super::*;

	/// The framer, against a request written in two pieces with the body
	/// split across them — which is what a real socket does, and what each
	/// hand-rolled copy of this got subtly differently.
	#[test]
	fn the_framer_reads_a_head_and_exactly_its_body() {
		let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
		let port = listener.local_addr().unwrap().port();
		std::thread::spawn(move || {
			let mut client = TcpStream::connect(("127.0.0.1", port)).expect("a dial");
			client
				.write_all(b"POST /kurji/ingest/blobs?x=1 HTTP/1.1\r\ncontent-length: 11\r\nAuthorization: Bearer t\r\n\r\nhel")
				.unwrap();
			client.flush().unwrap();
			// …and the rest a moment later, plus bytes nobody announced
			std::thread::sleep(std::time::Duration::from_millis(20));
			client.write_all(b"lo world!!!").unwrap();
			client.flush().unwrap();
		});
		let (mut stream, _) = listener.accept().expect("a connection");
		let asked = read_request(&mut stream).expect("a whole request");
		assert_eq!(asked.method, "POST");
		assert_eq!(asked.path, "/kurji/ingest/blobs?x=1");
		assert_eq!(asked.body, b"hello world", "exactly what it announced");
		assert_eq!(asked.header("content-length"), Some("11"));
		assert_eq!(asked.header("authorization"), Some("Bearer t"), "any case");
		assert_eq!(asked.header("nope"), None);
	}
}
