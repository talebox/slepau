//! **Who is in this house?** — the app's half of discovery (`docs/vidni.md`
//! §7.9).
//!
//! A fresh install knows no family, and the pairing pose then has nothing to
//! mint a code against: a browser tab gets an address free because the box
//! served it the page, but an app has to ask. So it asks — one UDP datagram
//! to the broadcast address and to loopback, answers collected for
//! [`COLLECT`], and the list it hands the first-run screen is the boxes that
//! answered.
//!
//! **The wire is `client::discover`'s**, shared with the box, so the probe and
//! the reply cannot be spelled two ways. What this file owns is the *list*:
//!
//! - **An answer with no address is dropped.** A box that cannot say where it
//!   is cannot be joined, and a row that dials nowhere is a lie on a
//!   television.
//! - **A box that named no family is called something honest** — *the box at
//!   <host>* — rather than drawn with a blank line. Every box of ours answers
//!   its family's spoken name; this is for the one that does not.
//! - **Two answers are one row.** The same box answers the broadcast probe and
//!   the loopback one, and a duplicate row is a person pressing the same button
//!   twice in a list that looks broken.
//!
//! **Nothing listens forever, and discovery grants nothing.** The socket lives
//! for the length of one `nearby()`; the list is a list, and picking one is
//! the same act as pasting an invite link — `family_set` with
//! `{root, at}`. Admission is still the pairing code and the hand's signature.

use std::{
	net::{Ipv4Addr, SocketAddr, UdpSocket},
	time::{Duration, Instant},
};

use client::discover::{self as wire, Reply};
use serde::Serialize;

/// How long one ask listens. Long enough for a box on a busy wifi to answer a
/// broadcast, short enough that a person waiting at a television sees the
/// answer (or its absence) at once.
pub const COLLECT: Duration = Duration::from_millis(1200);

/// A ceiling on answers: a house has a handful of boxes, and a list longer
/// than this is a network being strange.
const ANSWERS_MAX: usize = 32;

/// One row on the first-run screen: which family, what it is called, where it
/// may be dialled, and the door's port. Already shaped — the page draws it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Nearby {
	/// The family's root public key, 64 hex: what `family_set` takes.
	pub root: String,
	/// The family's spoken name, or an honest sentence about the box.
	pub name: String,
	/// Where it may be dialled, best first.
	pub at: Vec<String>,
	/// The front door's port.
	pub port: u16,
}

/// **The list's own rules**, over answers already parsed — pure, so a cell can
/// hand it a fake house. See the module doc for the three.
pub fn rows(answers: Vec<Reply>) -> Vec<Nearby> {
	let mut out: Vec<Nearby> = Vec::new();
	for answer in answers {
		let Some(first) = answer.at.first().filter(|a| !a.trim().is_empty()) else {
			continue;
		};
		let host = wire::host_of(first).to_owned();
		let name = match answer.name.trim() {
			"" => format!("the box at {host}"),
			named => named.to_owned(),
		};
		if out
			.iter()
			.any(|row| row.root == answer.root && row.at == answer.at)
		{
			continue;
		}
		out.push(Nearby {
			root: answer.root,
			name,
			at: answer.at,
			port: answer.port,
		});
	}
	out
}

/// **One ask**, blocking: send the probe to the house and to this machine, and
/// collect what answers until [`COLLECT`] is up.
///
/// Loopback is asked on purpose. A box and the app on one machine is exactly
/// what a lane is, and a broadcast does not always come back to the sender —
/// so the box that is *here* would otherwise be the one box discovery could
/// not find.
pub fn ask() -> Vec<Reply> {
	let Ok(socket) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) else {
		return Vec::new();
	};
	socket.set_broadcast(true).ok();
	let port = wire::port();
	for target in [
		SocketAddr::from((Ipv4Addr::BROADCAST, port)),
		SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
	] {
		// A machine with no route (a phone on data, a laptop's wifi off)
		// refuses the send; the other target may still answer, and an
		// unanswered question is an empty list, not an error.
		socket.send_to(wire::PROBE, target).ok();
	}

	let deadline = Instant::now() + COLLECT;
	let mut buf = [0u8; 2048];
	let mut out = Vec::new();
	while Instant::now() < deadline && out.len() < ANSWERS_MAX {
		let left = deadline.saturating_duration_since(Instant::now());
		socket
			.set_read_timeout(Some(left.max(Duration::from_millis(1))))
			.ok();
		match socket.recv_from(&mut buf) {
			Ok((len, _)) => {
				if let Some(reply) = Reply::parse(&buf[..len]) {
					out.push(reply);
				}
			},
			// A closed port answers ICMP and Linux hands the error up on the
			// next read; so does a datagram that outruns the buffer. Neither
			// is an answer, and neither ends the ask.
			Err(_) => {
				if Instant::now() >= deadline {
					break;
				}
				std::thread::sleep(Duration::from_millis(5));
			},
		}
	}
	out
}

/// **The boxes in this house**, for the first-run screen. Never rejects: a
/// network that answers nothing is an empty list, and the page says so in a
/// sentence instead of showing a stack trace on a television.
pub async fn nearby() -> Vec<Nearby> {
	// The ask blocks on a socket for a second and a bit: the blocking pool is
	// where `family::boot_off_thread` puts the boot ladder's fetches for the
	// same reason.
	tokio::task::spawn_blocking(|| rows(ask()))
		.await
		.unwrap_or_default()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn answer(root: &str, name: &str, at: &[&str], port: u16) -> Reply {
		Reply::new(
			root.to_owned(),
			name.to_owned(),
			at.iter().map(|a| (*a).to_owned()).collect(),
			port,
		)
	}

	const KEY: &str = "500f30ba1836c298af0dc2924aa5afee32b682160297d43a11f48131b7cdb68f";

	/// **Two answers are one row.** The broadcast probe and the loopback one
	/// reach the same box, and a family drawn twice reads as a broken list.
	#[test]
	fn the_same_box_answering_twice_is_one_row() {
		let twice = vec![
			answer(KEY, "losab_badub", &["http://192.168.1.10:4000"], 4000),
			answer(KEY, "losab_badub", &["http://192.168.1.10:4000"], 4000),
			answer(KEY, "other", &["http://192.168.1.11:4000"], 4000),
		];
		let rows = rows(twice);
		assert_eq!(rows.len(), 2, "{rows:?}");
		assert_eq!(rows[0].at, vec!["http://192.168.1.10:4000".to_owned()]);
	}

	/// **An answer with nowhere to dial is dropped**: a row a person picks and
	/// nothing happens is worse than a shorter list.
	#[test]
	fn an_answer_with_no_address_is_dropped() {
		let rows = rows(vec![
			answer(KEY, "losab_badub", &[], 4000),
			answer(KEY, "losab_badub", &[""], 4000),
			answer(KEY, "losab_badub", &["http://192.168.1.10:4000"], 4000),
		]);
		assert_eq!(rows.len(), 1, "{rows:?}");
	}

	/// **A box that named no family is called something honest** — the address
	/// it answered from, which is the one fact in the row that is certain.
	#[test]
	fn a_box_with_no_name_is_named_by_where_it_is() {
		let rows = rows(vec![answer(KEY, "  ", &["http://192.168.1.10:4000"], 4000)]);
		assert_eq!(rows[0].name, "the box at 192.168.1.10:4000");
	}
}
