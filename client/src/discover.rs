//! **One small datagram, and the box says who it is** — the wire a fresh
//! install asks "is there a box in this house?" with (`docs/vidni.md` §7.9).
//!
//! Pairing by code (slice G, `slepau/auth/src/ends/pair.rs`) removed the
//! *login* step for a device with no keyboard. It did not remove the
//! *address* step: a browser tab on a television was served by the box, so
//! `location.origin` **is** the box — but a fresh app knows no family, has no
//! address, and its pairing pose has nothing to mint against. So the app asks
//! the network, and the box answers.
//!
//! **A broadcast probe, a unicast reply — never multicast.** The obvious
//! answer is mDNS, and it has a trap on the one device this is for: Android
//! drops multicast traffic without a `WifiManager.MulticastLock`, so a Rust
//! mDNS browser receives nothing on a Google TV unless we also add a JNI
//! lock — a dependency, a platform binding and a permission. A **broadcast
//! probe** needs neither: a broadcast send is allowed, and the box answers
//! **unicast straight back to the socket that asked**, so nothing ever has to
//! receive multicast. It is also less code than an mDNS responder + browser.
//!
//! ## The wire, exactly
//!
//! | | |
//! |---|---|
//! | probe | UDP to port [`PORT`] (`TALEBOX_DISCOVER_PORT`), the ASCII bytes [`PROBE`]: `TALEBOX-DISCOVER 1` |
//! | answer | one JSON datagram, [`Reply`], back to the sender's port — silence for anything else |
//! | when | on demand: the app asks; nothing listens forever, nothing dials a stranger |
//!
//! The reply carries nothing secret — the same facts the record hands out
//! (`GET /fed/doc`, the directory `/f/<key>`): the family's root key in hex,
//! its spoken name, the addresses it can be reached at **on this network**,
//! and the port its front door answers on. Discovery grants **nothing**:
//! admission is still the pairing code and the hand's signature beside it.
//!
//! The vocabulary lives here, in the one crate both halves link: the box
//! (`slepau/talebox/src/discover.rs`) answers with [`Reply`], and the app
//! (`app/src-tauri/src/core/discover.rs`) asks with [`PROBE`] and reads the
//! answer back, so the two can never spell the datagram differently.

use serde::{Deserialize, Serialize};

/// The datagram's own version, in the JSON as well as in the probe's last
/// byte. A build that speaks a different one is silence, not a guess.
pub const FORMAT: u32 = 1;

/// The UDP port a box answers on. Fixed on the listener only — the reply goes
/// to the sender's own port, so a client's port is ephemeral and free — and a
/// lane or a second box on one machine moves it with `TALEBOX_DISCOVER_PORT`,
/// which both halves read (this function), so the probe and the answer cannot
/// be pointed at two different ports.
pub const PORT: u16 = 47823;

/// The probe, byte for byte. Versioned in the string so a build that does not
/// know this one cannot answer it by accident.
pub const PROBE: &[u8] = b"TALEBOX-DISCOVER 1";

/// Nothing a person's box may be made to reflect: a reply is a few hundred
/// bytes, and a datagram larger than this is not an answer this build wrote.
pub const DATAGRAM_MAX: usize = 1024;

/// The listener's port — `TALEBOX_DISCOVER_PORT`, or [`PORT`]. A value that
/// isn't a number is the default: a box must not stop answering because an
/// installer typed `47 823`.
pub fn port() -> u16 {
	std::env::var("TALEBOX_DISCOVER_PORT")
		.ok()
		.and_then(|v| v.trim().parse::<u16>().ok())
		.filter(|p| *p != 0)
		.unwrap_or(PORT)
}

/// **The answer.** Public by design — every field is already in the record —
/// and short enough to be one datagram.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
	/// [`FORMAT`], so a reply from the future is refused rather than guessed.
	pub talebox: u32,
	/// The family's root public key, 64 lowercase hex — the same string a
	/// paste carries and a record's envelope names.
	pub root: String,
	/// The family's spoken name (`client::record::family_name`): two quints,
	/// display-only. Empty from a build that wouldn't say, which the asker
	/// names honestly instead of drawing nothing.
	#[serde(default)]
	pub name: String,
	/// Where this box may be dialled **on this network**, first one best.
	/// Empty is an answer that cannot be used, and the asker drops it.
	#[serde(default)]
	pub at: Vec<String>,
	/// The front door's port, so a caller that reached the box on one
	/// address can build another from it.
	#[serde(default)]
	pub port: u16,
}

impl Reply {
	/// The answer for one box, from the facts it already has.
	pub fn new(root: String, name: String, at: Vec<String>, port: u16) -> Self {
		Self {
			talebox: FORMAT,
			root,
			name,
			at,
			port,
		}
	}

	/// The datagram's bytes. A reply that doesn't serialize is not an answer:
	/// the caller says nothing rather than half of something.
	pub fn json(&self) -> Option<String> {
		let text = serde_json::to_string(self).ok()?;
		(text.len() <= DATAGRAM_MAX).then_some(text)
	}

	/// A datagram read back, or `None` — a wrong format, a root that isn't a
	/// key, or more bytes than any box of ours writes. Never a guess and never
	/// a partial parse: a stranger's datagram lands on the floor here.
	pub fn parse(bytes: &[u8]) -> Option<Self> {
		if bytes.is_empty() || bytes.len() > DATAGRAM_MAX {
			return None;
		}
		let reply: Self = serde_json::from_slice(bytes).ok()?;
		(reply.talebox == FORMAT && is_root_key(&reply.root)).then_some(reply)
	}
}

/// **The one rule for what is an answer**: the exact probe and nothing else.
/// A malformed datagram gets silence — never a diagnostic, which would be
/// free amplification and a battery drain a stranger's port scan pays for.
pub fn answers(datagram: &[u8]) -> bool { datagram == PROBE }

/// 64 lowercase hex and nothing else — the same spelling `pair.js` writes and
/// `SignedDoc::verify` reads. Case is not folded, for the directory's own
/// reason: two spellings of one family would be two families.
pub fn is_root_key(text: &str) -> bool {
	text.len() == 64
		&& text
			.bytes()
			.all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The host part of a dialable address — `http://192.168.1.10:4000/x` →
/// `192.168.1.10`. One reader for the box's LAN filter and the app's rows, so
/// "the host" cannot mean two things on the two sides of the wire.
pub fn host_of(address: &str) -> &str {
	let rest = match address.split_once("://") {
		Some((_, rest)) => rest,
		None => address,
	};
	rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

/// **Is this address one a house can dial?** — a private or link-local IPv4,
/// or a unique-local/link-local IPv6, or loopback (a box and the app on one
/// machine, which is what a lane is). A public URL is not: the reply is for
/// *this network*, and a stranger reading it learns nothing it couldn't read
/// off a business card.
///
/// A host name is not a LAN address: the box answering knows its own IPs, and
/// a name in a reply would be a resolution the asker cannot check.
pub fn is_lan(address: &str) -> bool {
	let host = host_of(address);
	// `[fd00::1]:4000` is one bracket pair and a port; `10.0.0.2:4000` is a
	// colon and a port. Either way the address is what is left.
	let host = match host.strip_prefix('[') {
		Some(rest) => rest.split(']').next().unwrap_or(rest),
		None => host.split(':').next().unwrap_or(host),
	};
	match host.parse::<std::net::IpAddr>() {
		Ok(std::net::IpAddr::V4(v4)) => {
			v4.is_loopback() || v4.is_private() || v4.is_link_local()
		},
		Ok(std::net::IpAddr::V6(v6)) => {
			let head = v6.segments()[0];
			v6.is_loopback() || (head & 0xfe00) == 0xfc00 || (head & 0xffc0) == 0xfe80
		},
		Err(_) => false,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn key() -> String { "ab".repeat(32) }

	/// **A reply round-trips through its own bytes**, and the answer a stranger
	/// may read carries the four facts and nothing else — no secret has a
	/// field here to sit in.
	#[test]
	fn an_answer_round_trips_and_carries_nothing_secret() {
		let reply = Reply::new(
			key(),
			"losab_badub".into(),
			vec!["http://192.168.1.10:4000".into()],
			4000,
		);
		let text = reply.json().expect("a reply is a datagram");
		assert!(text.len() < DATAGRAM_MAX);
		assert_eq!(Reply::parse(text.as_bytes()), Some(reply));
	}

	/// **The probe is the only thing answered**, and the port is one number a
	/// lane can move.
	#[test]
	fn only_the_exact_probe_is_a_question() {
		assert!(answers(PROBE));
		for wrong in [
			b"TALEBOX-DISCOVER 2".as_slice(),
			b"TALEBOX-DISCOVER".as_slice(),
			b"TALEBOX-DISCOVER 1 ".as_slice(),
			b"hello".as_slice(),
			b"".as_slice(),
		] {
			assert!(
				!answers(wrong),
				"{:?} must be silence",
				String::from_utf8_lossy(wrong)
			);
		}
		assert_ne!(PORT, 0);
		assert!(PROBE.ends_with(b" 1"), "the probe names its version");
	}

	/// A datagram that is not a reply of this format, or whose root is not a
	/// key, is not taken for one — and neither is a megabyte of it.
	#[test]
	fn a_strangers_datagram_is_never_a_reply() {
		let good = Reply::new(key(), "n".into(), vec!["http://10.0.0.2:4000".into()], 4000);
		let text = good.json().unwrap();

		let future = text.replace("\"talebox\":1", "\"talebox\":2");
		assert_eq!(
			Reply::parse(future.as_bytes()),
			None,
			"a format from the future"
		);
		let wrong_key = text.replace(&key(), &"AB".repeat(32));
		assert_eq!(
			Reply::parse(wrong_key.as_bytes()),
			None,
			"uppercase hex is not the key"
		);
		assert_eq!(Reply::parse(b"{}"), None);
		assert_eq!(Reply::parse(b"not json at all"), None);

		let huge = vec![b'a'; DATAGRAM_MAX + 1];
		assert_eq!(Reply::parse(&huge), None, "nothing a person's box reflects");
	}

	/// **A house is dialled by address, not by name** — the LAN filter both
	/// halves read.
	#[test]
	fn only_a_private_address_is_on_this_network() {
		for lan in [
			"http://192.168.1.10:4000",
			"http://10.1.2.3",
			"http://172.16.4.5:80/x",
			"http://169.254.3.4",
			"http://127.0.0.1:4000",
			"[fd00::1]:4000",
			"[fe80::1]:4000",
		] {
			assert!(is_lan(lan), "{lan} is in this house");
		}
		for elsewhere in [
			"https://home.example:4000",
			"http://8.8.8.8:53",
			"http://172.32.0.1",
			"localhost:4000",
		] {
			assert!(!is_lan(elsewhere), "{elsewhere} is not");
		}
		assert_eq!(host_of("http://192.168.1.10:4000/x?y"), "192.168.1.10:4000");
		assert_eq!(host_of("[fd00::1]:4000"), "[fd00::1]:4000");
	}
}
