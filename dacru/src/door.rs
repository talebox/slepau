//! A scripted loopback door for the in-crate tests: answers what it's
//! told, in order, one connection per ask — the way the rooms' wire dials
//! (`connection: close`) — and remembers what was asked. Past the script
//! the listener is gone and a dial fails, which the wire reads as "nobody
//! answered". Shared by the rooms' and the courier's tests.

use std::{
	io::{Read, Write},
	net::TcpListener,
	sync::{Arc, Mutex},
};

use client::conn::Config;

pub(crate) struct Door {
	pub port: u16,
	asked: Arc<Mutex<Vec<String>>>,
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
						held.push(stream);
						continue;
					},
				};
				// The head, then exactly the body it announces — so the
				// room's write never sees a reset before its read
				let mut raw = Vec::new();
				let mut chunk = [0u8; 4096];
				let body_len = loop {
					let n = stream.read(&mut chunk).unwrap_or(0);
					if n == 0 {
						break 0;
					}
					raw.extend_from_slice(&chunk[..n]);
					if let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
						let head = String::from_utf8_lossy(&raw[..end]).into_owned();
						let want: usize = head
							.lines()
							.find_map(|l| {
								l.split_once(':')
									.filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
							})
							.and_then(|(_, v)| v.trim().parse().ok())
							.unwrap_or(0);
						let path = head
							.lines()
							.next()
							.and_then(|l| l.split_whitespace().nth(1))
							.unwrap_or("?")
							.to_string();
						asked_.lock().unwrap().push(path);
						let have = raw.len() - end - 4;
						break want.saturating_sub(have);
					}
				};
				let mut rest = vec![0u8; body_len];
				if body_len > 0 {
					stream.read_exact(&mut rest).ok();
				}
				let reply = format!(
					"HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
					body.len()
				);
				stream.write_all(reply.as_bytes()).ok();
				stream.flush().ok();
			}
		});
		Self { port, asked }
	}

	/// The paths asked so far, in order.
	pub fn asked(&self) -> Vec<String> { self.asked.lock().unwrap().clone() }

	/// A media-door config pointed at this door.
	pub fn config(&self) -> Config {
		Config {
			node: format!("http://127.0.0.1:{}", self.port),
			stream: "/kurji/stream".into(),
			brotli: false,
			primary: false,
			pocket: None,
		}
	}
}
