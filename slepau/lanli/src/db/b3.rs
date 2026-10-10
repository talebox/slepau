//! `B3` — a full blake3: thirty-two bytes here, lowercase hex at the door.
//!
//! This used to be `pub type B3 = String`, and the hex spelling was the
//! only form that existed: sixty-four characters plus a `String`'s own
//! twenty-four, heap-allocated, in **every** dataset here at once. A hash
//! is a key in `facts`, `judgments`, `leases` and the vector offsets; a
//! member in the facet index, the near-dup cuts, the rule labels and every
//! walked directory; and a *value* again in `media_index`, `dup_index` and
//! every candidate queue a pass builds. At 274k rows that was 160–270 MB
//! of duplicated hex, and roughly a gigabyte at a million.
//!
//! Thirty-two plain bytes are `Copy`, so a clone is a register move, a
//! `BTreeMap` node holds three times as many keys per cache line, and no
//! index anywhere allocates to remember a hash.
//!
//! **The hex is the compatibility story.** [`Serialize`] writes a string
//! and [`Deserialize`] reads one, map keys included, so a `BTreeMap<B3, _>`
//! still crosses the spine's rows as a JSON object with 64-character hex
//! keys in exactly the order it always had — the shape did not move when
//! the truth did. Byte order over the raw array and byte order over the
//! hex agree (`'0'..'9'` then `'a'..'f'`, both ascending), which is what
//! makes that true of the *order* as well as the spelling.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// How many characters a hash is spelled with.
pub const HEX_LEN: usize = 64;

/// A full blake3 — the key every dataset in [`crate::db`] joins on.
///
/// Doors speak hex and this speaks bytes: parse once where a request or a
/// feed arrives ([`B3::parse`]), render once where an answer leaves
/// ([`B3::hex`], [`std::fmt::Display`]).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct B3([u8; 32]);

impl B3 {
	/// The raw hash, for a hasher or a byte-addressed sidecar.
	pub fn as_bytes(&self) -> &[u8; 32] { &self.0 }

	/// The hex spelling, on the stack — no allocation, for the many
	/// callers that only want to hand sixty-four characters to a hasher, a
	/// formatter or a serializer.
	pub fn hex(&self) -> Hex {
		const DIGITS: &[u8; 16] = b"0123456789abcdef";
		let mut out = [0u8; HEX_LEN];
		for (i, byte) in self.0.iter().enumerate() {
			out[i * 2] = DIGITS[(byte >> 4) as usize];
			out[i * 2 + 1] = DIGITS[(byte & 0x0f) as usize];
		}
		Hex(out)
	}

	/// The first eight bytes as one `u64`, little-endian — what
	/// [`crate::db::quint_of`] spells as a proquint. The same eight bytes
	/// the hex-keyed version read off characters 0–15.
	pub(super) fn head_u64(&self) -> u64 {
		let mut head = [0u8; 8];
		head.copy_from_slice(&self.0[..8]);
		u64::from_le_bytes(head)
	}

	/// A hash out of hex — the one door every string comes through.
	///
	/// Refuses anything that isn't exactly [`HEX_LEN`] hex characters,
	/// with a sentence a door can hand back as-is. Upper case decodes
	/// (a hash is a hash however it was typed) and renders lowercase.
	pub fn parse(hex: &str) -> Result<Self, String> {
		let mut raw = [0u8; 32];
		if hex.len() != HEX_LEN {
			return Err(refusal(hex));
		}
		for (byte, pair) in raw.iter_mut().zip(hex.as_bytes().as_chunks::<2>().0) {
			let (Some(hi), Some(lo)) = (nibble(pair[0]), nibble(pair[1])) else {
				return Err(refusal(hex));
			};
			*byte = (hi << 4) | lo;
		}
		Ok(Self(raw))
	}

	/// A judgment-cache key, back in 32-byte form.
	///
	/// Every key in that namespace is minted by [`smuni::judgment::key`] or
	/// [`smuni::judgment::key_for`], which is a blake3's own `to_hex` — so
	/// this can only fail if that contract broke under us, which is a bug
	/// here and not a door's bad input. Named rather than inlined so there is
	/// one place to look when it ever does.
	pub fn of_key(hex: String) -> Self {
		Self::parse(&hex).expect("a judgment key is a blake3's hex")
	}
}

/// One hex character's value, or `None` — the whole of what makes a
/// 64-character string a hash rather than a sentence.
fn nibble(c: u8) -> Option<u8> {
	match c {
		b'0'..=b'9' => Some(c - b'0'),
		b'a'..=b'f' => Some(c - b'a' + 10),
		b'A'..=b'F' => Some(c - b'A' + 10),
		_ => None,
	}
}

/// Why a string isn't a hash, in a sentence a door can show. The offending
/// text is capped: a hash is 64 characters and whatever arrived instead
/// came from a stranger's request body.
fn refusal(hex: &str) -> String {
	let shown: String = hex.chars().take(HEX_LEN).collect();
	format!("'{shown}' isn't a content hash — those are {HEX_LEN} hex characters.")
}

impl From<blake3::Hash> for B3 {
	fn from(hash: blake3::Hash) -> Self { Self(*hash.as_bytes()) }
}

impl FromStr for B3 {
	type Err = String;

	fn from_str(s: &str) -> Result<Self, String> { Self::parse(s) }
}

impl fmt::Display for B3 {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(&self.hex()) }
}

/// The hex, not a struct dump: a hash in a failed assertion or a log line
/// is only ever useful as the thing a person can grep for.
impl fmt::Debug for B3 {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(&self.hex()) }
}

impl Serialize for B3 {
	fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
		// A **string**, not a struct and not a byte array: serde's map-key
		// path only admits `serialize_str`, and that path is what keeps a
		// `BTreeMap<B3, _>` crossing the spine as the hex-keyed object it
		// always was.
		s.serialize_str(&self.hex())
	}
}

impl<'de> Deserialize<'de> for B3 {
	fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
		struct Visitor;
		impl de::Visitor<'_> for Visitor {
			type Value = B3;

			fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
				write!(f, "a content hash — {HEX_LEN} hex characters")
			}

			fn visit_str<E: de::Error>(self, s: &str) -> Result<B3, E> {
				B3::parse(s).map_err(E::custom)
			}
		}
		d.deserialize_str(Visitor)
	}
}

/// [`B3`]'s hex spelling, on the stack: sixty-four ASCII characters with
/// no allocation behind them. Derefs to `&str`, so it goes anywhere a
/// borrowed string goes — a hasher, a `format!`, a serializer.
#[derive(Clone, Copy)]
pub struct Hex([u8; HEX_LEN]);

impl std::ops::Deref for Hex {
	type Target = str;

	fn deref(&self) -> &str {
		// Written by `B3::hex` out of a fixed table of ASCII digits.
		std::str::from_utf8(&self.0).expect("hex digits are ascii")
	}
}

impl AsRef<str> for Hex {
	fn as_ref(&self) -> &str { self }
}

impl fmt::Display for Hex {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(self) }
}

impl fmt::Debug for Hex {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str(self) }
}

/// A hash for a fixture, spelled out of `stem`: the stem's own bytes in
/// hex, repeated to length — `b3("aa")` is `6161…`, `b3("s1")` is
/// `7331…`. Any stem works, hex or not, which is why the fixtures can go
/// on naming their hashes `"s1"` and `"tu0"`.
///
/// Fixtures name their hashes so a test reads (`b3("aa")` is the picture,
/// `b3("bb")` its near-dup), and the names have to keep **sorting** the
/// way they read: the hash-smallest member is who keeps the clean file
/// name, who represents a near-dup cut and who wins a tie in every
/// candidate queue here. Hex-encoding a stem's bytes preserves its order,
/// so they do.
#[cfg(test)]
pub(crate) fn b3(stem: &str) -> B3 {
	assert!(!stem.is_empty(), "a fixture hash needs a stem");
	let mut hex = String::with_capacity(HEX_LEN);
	while hex.len() < HEX_LEN {
		for byte in stem.bytes() {
			hex.push_str(&format!("{byte:02x}"));
		}
	}
	hex.truncate(HEX_LEN);
	B3::parse(&hex).expect("a stem's own bytes are hex")
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeMap;

	use super::*;

	#[test]
	fn hex_goes_round_and_anything_else_is_refused() {
		let one = b3("aa");
		assert_eq!(B3::parse(&one.hex()).unwrap(), one, "parse(format(x)) == x");
		assert_eq!(one.hex().len(), HEX_LEN);
		assert_eq!(one.to_string(), one.hex().as_ref());
		// Upper case is the same hash, spelled back in lower
		let upper = one.hex().to_uppercase();
		assert_eq!(B3::parse(&upper).unwrap(), one);
		assert_eq!(B3::parse(&upper).unwrap().to_string(), one.hex().as_ref());
		for bad in ["", "aa", &"z".repeat(HEX_LEN), &"a".repeat(HEX_LEN - 1)] {
			let why = B3::parse(bad).unwrap_err();
			assert!(why.contains("64 hex characters"), "{why}");
		}
		// A stranger's novel doesn't come back in the refusal
		let why = B3::parse(&"x".repeat(10_000)).unwrap_err();
		assert!(why.len() < 200, "{} characters", why.len());
	}

	/// The crossing's pin: hex keys, in hex order, in a plain JSON object.
	/// Every byte of `facts`, `judgments`, `leases` and the vector offsets
	/// rides on this being true — the shape's bytes are the spine's bytes.
	#[test]
	fn a_map_of_hashes_is_a_map_of_hex_strings() {
		let map: BTreeMap<B3, u64> = [(b3("cc"), 3), (b3("aa"), 1), (b3("bb"), 2)]
			.into_iter()
			.collect();
		let json = serde_json::to_string(&map).unwrap();
		let hex: BTreeMap<String, u64> = map
			.iter()
			.map(|(b3, n)| (b3.hex().to_string(), *n))
			.collect();
		assert_eq!(json, serde_json::to_string(&hex).unwrap());
		assert!(
			json.starts_with(&format!("{{\"{}\":1", b3("aa").hex())),
			"{json}"
		);
		let back: BTreeMap<B3, u64> = serde_json::from_str(&json).unwrap();
		assert_eq!(back, map);
		// A key that isn't a hash is refused, not quietly kept
		let bogus = serde_json::from_str::<BTreeMap<B3, u64>>(r#"{"nope":1}"#);
		assert!(bogus.is_err());
	}

	/// Byte order over the raw array **is** byte order over the lowercase
	/// hex — map iteration order is export order, and export order is
	/// a pinned byte sequence.
	#[test]
	fn raw_order_and_hex_order_are_the_same_order() {
		let mut raw: Vec<B3> = Vec::new();
		for i in 0..64u8 {
			let mut bytes = [0u8; 32];
			bytes[i as usize % 32] = i.wrapping_mul(7);
			bytes[0] = i.wrapping_mul(31);
			raw.push(B3(bytes));
		}
		let mut by_bytes = raw.clone();
		by_bytes.sort();
		let mut by_hex = raw.clone();
		by_hex.sort_by_key(|b| b.hex().to_string());
		assert_eq!(by_bytes, by_hex);
	}

	/// Fixture stems sort the way they read, whatever they spell.
	#[test]
	fn fixture_stems_keep_their_order() {
		assert!(b3("aa") < b3("bb"));
		assert!(b3("bb") < b3("cc"));
		assert!(b3("11") < b3("aa"));
		assert!(b3("s1") < b3("s2"));
		assert_ne!(b3("aa"), b3("ab"));
	}
}
