//! The blob plane's refusals, pinned.
//!
//! Each of these is a way the endpoint could be talked into handing bytes
//! (or disk) to somebody who shouldn't have them, so each is a test rather
//! than a comment: a good signature verifies, one made for another path or
//! another verb does not, an unenrolled key is refused by name, a clock
//! that is wrong is refused with the number of seconds, and a header that
//! is garbage comes back as an error rather than a panic.

use pool::PoolError;

use super::*;
use crate::federation::{CAP_BLIND, CAP_MEMBER, NodeEntry};

const NOW: u64 = 1_700_000_000;
const PATH: &str =
	"/pool/blob/ab00000000000000000000000000000000000000000000000000000000cd";

fn key(byte: u8) -> BlobKey { BlobKey::from_bytes([byte; 32]) }

fn entry(pk: [u8; 32], household: &str, cap: &str) -> NodeEntry {
	NodeEntry {
		addrs: vec![],
		node_pk: pk,
		household: household.into(),
		caps: [cap].iter().map(|c| c.to_string()).collect(),
		weight: 1,
		pin: vec![],
	}
}

/// Two nodes: this box (`north`, member) and a blind holder (`south`).
fn federation() -> (Doc, BlobKey, BlobKey) {
	let (me, peer) = (key(1), key(2));
	let mut doc = Doc::bootstrap(&Doc::node_name(&me.public()), me.public(), "north");
	doc.nodes.insert(
		Doc::node_name(&peer.public()),
		entry(peer.public(), "south", CAP_BLIND),
	);
	(doc, me, peer)
}

// ── the good path ──────────────────────────────────────────────────────

#[test]
fn an_enrolled_peer_is_let_in() {
	let (doc, _, peer) = federation();
	let header = peer.authorize("GET", PATH, NOW).header();
	let (name, entry) = verify(&header, "GET", PATH, NOW, &doc).unwrap();
	assert_eq!(name, Doc::node_name(&peer.public()));
	assert_eq!(entry.node_pk, peer.public());
	assert!(
		!entry.serves(),
		"the caller's tier comes back with it, so an endpoint reads it once \
		 rather than looking the peer up again and risking a second answer"
	);
}

#[test]
fn the_header_round_trips() {
	let (_, _, peer) = federation();
	let auth = peer.authorize("POST", "/pool/claim", NOW);
	let header = auth.header();
	assert!(
		header.starts_with("Node "),
		"the scheme is {BLOB_SCHEME}: {header}"
	);
	assert_eq!(header.split('.').count(), 4, "four dot-separated fields");
	assert_eq!(BlobAuth::parse(&header).unwrap(), auth);
}

/// A member of the doc is one of two tiers, and a blind holder can pull
/// blobs like anybody else — it holds ciphertext and verifies it by
/// address, which is the entire point of the tier.
#[test]
fn a_blind_holder_may_pull() {
	let (mut doc, _, peer) = federation();
	doc
		.nodes
		.insert("kilim".into(), entry([9u8; 32], "west", CAP_MEMBER));
	let header = peer.authorize("GET", PATH, NOW).header();
	assert!(verify(&header, "GET", PATH, NOW, &doc).is_ok());
}

// ── the request it was signed for, and no other ────────────────────────

#[test]
fn a_signature_for_another_path_is_refused() {
	let (doc, _, peer) = federation();
	let header = peer.authorize("GET", PATH, NOW).header();
	let elsewhere =
		"/pool/blob/ff00000000000000000000000000000000000000000000000000000000ff";
	assert!(matches!(
		verify(&header, "GET", elsewhere, NOW, &doc),
		Err(PoolError::Signature(_))
	));
}

/// The claim endpoint writes to disk and the blob endpoint does not. That
/// difference must not come down to a verb the signature never saw.
#[test]
fn a_signature_for_another_method_is_refused() {
	let (doc, _, peer) = federation();
	let header = peer.authorize("GET", "/pool/claim", NOW).header();
	assert!(matches!(
		verify(&header, "POST", "/pool/claim", NOW, &doc),
		Err(PoolError::Signature(_))
	));
}

/// The length prefixes, cashed in: without them a signature over
/// `GET` + `/pool/claim` and one over `GE` + `T/pool/claim` are the same
/// bytes, and one of those requests is not the other.
#[test]
fn the_fields_cannot_run_into_each_other() {
	assert_ne!(
		blob_payload("GET", "/pool/claim", NOW, &[0u8; 16]),
		blob_payload("GE", "T/pool/claim", NOW, &[0u8; 16])
	);
	assert_ne!(
		blob_payload("GET", "/pool/claim", NOW, &[0u8; 16]),
		blob_payload("GET", "/pool/claim", NOW + 1, &[0u8; 16])
	);
}

/// The domain string, cashed in: these bytes must never be readable as a
/// head, a doc, a release or a wire handshake.
#[test]
fn a_blob_signature_lives_on_its_own_plane() {
	let payload = blob_payload("GET", PATH, NOW, &[0u8; 16]);
	assert!(payload.starts_with(BLOB_DOMAIN));
	assert!(!payload.starts_with(crate::wire::WIRE_DOMAIN));
	assert!(!payload.starts_with(crate::federation::DOC_DOMAIN));
	assert!(!payload.starts_with(b"talebox-head-v1"));
}

// ── the doc is the CA ──────────────────────────────────────────────────

#[test]
fn an_unenrolled_key_is_refused_by_name() {
	let (doc, _, _) = federation();
	let stranger = key(9);
	let header = stranger.authorize("GET", PATH, NOW).header();
	// The signature is perfectly valid. Enrollment is the only way onto
	// this plane, so it is refused anyway — and the message says which key,
	// because "forbidden" is not something a human can act on.
	match verify(&header, "GET", PATH, NOW, &doc) {
		Err(PoolError::Refused(why)) => {
			assert!(why.contains(&hex::encode(stranger.public())), "{why}");
			assert!(why.contains("join ceremony"), "{why}");
		},
		other => panic!("an unenrolled key must be refused, got {other:?}"),
	}
}

// ── the replay window ──────────────────────────────────────────────────

#[test]
fn a_stale_signature_is_refused() {
	let (doc, _, peer) = federation();
	let header = peer
		.authorize("GET", PATH, NOW - BLOB_SKEW_SECS - 1)
		.header();
	assert!(matches!(
		verify(&header, "GET", PATH, NOW, &doc),
		Err(PoolError::Refused(_))
	));
}

/// **Both directions.** A peer whose clock runs fast is exactly as much of
/// a replay hazard as one whose clock runs slow, and a window that only
/// looked backwards would let a captured header be pre-dated into next
/// week.
#[test]
fn a_signature_from_the_future_is_refused() {
	let (doc, _, peer) = federation();
	let header = peer
		.authorize("GET", PATH, NOW + BLOB_SKEW_SECS + 1)
		.header();
	match verify(&header, "GET", PATH, NOW, &doc) {
		Err(PoolError::Refused(why)) => assert!(why.contains("clock"), "{why}"),
		other => panic!("a header from the future must be refused, got {other:?}"),
	}
}

#[test]
fn the_edge_of_the_window_is_still_inside_it() {
	let (doc, _, peer) = federation();
	for secs in [NOW - BLOB_SKEW_SECS, NOW + BLOB_SKEW_SECS] {
		let header = peer.authorize("GET", PATH, secs).header();
		assert!(
			verify(&header, "GET", PATH, NOW, &doc).is_ok(),
			"{secs} is on the boundary, which is inside"
		);
	}
}

// ── garbage is an error, never a panic ─────────────────────────────────

#[test]
fn a_malformed_header_is_refused_rather_than_a_panic() {
	let (doc, _, peer) = federation();
	let good = peer.authorize("GET", PATH, NOW).header();
	let body = good.strip_prefix("Node ").unwrap().to_string();
	let mut fields: Vec<&str> = body.split('.').collect();

	for bad in [
		// no scheme, the wrong scheme, the scheme with nothing after it
		body.as_str(),
		"Bearer abc",
		"Node",
		"Node ",
		// truncated field by field
		"Node aa",
		"Node aa.1700000000",
		"Node aa.1700000000.bb",
		// a timestamp that is not a number, and one that overflows u64
		&format!("Node {}.soon.{}.{}", fields[0], fields[2], fields[3]),
		&format!(
			"Node {}.99999999999999999999999.{}.{}",
			fields[0], fields[2], fields[3]
		),
		// hex that isn't
		&format!(
			"Node zz{}.{}.{}.{}",
			&fields[0][2..],
			fields[1],
			fields[2],
			fields[3]
		),
		// a fifth field
		&format!("{good}.ff"),
		// empty, and one that is only separators
		"",
		"Node ...",
	] {
		assert!(
			verify(bad, "GET", PATH, NOW, &doc).is_err(),
			"'{bad}' should be refused"
		);
	}

	// …and the one that matters most: the fields are all well-formed hex of
	// the right length, they just aren't a signature by anybody.
	fields[3] = "00";
	let forged = format!(
		"Node {}.{}.{}.{}",
		fields[0],
		fields[1],
		fields[2],
		"00".repeat(64)
	);
	assert!(matches!(
		verify(&forged, "GET", PATH, NOW, &doc),
		Err(PoolError::Signature(_))
	));
}

#[test]
fn the_parse_error_says_which_field_is_wrong() {
	// The only person who reads this message is holding a header that
	// didn't work and has no idea which quarter of it is at fault.
	let pk = "aa".repeat(32);
	let nonce = "bb".repeat(16);
	for (header, field) in [
		(format!("Node {pk}.1700000000.{nonce}"), "signature"),
		(
			format!("Node {pk}.1700000000.bb.{}", "cc".repeat(64)),
			"nonce",
		),
		(
			format!("Node aa.1700000000.{nonce}.{}", "cc".repeat(64)),
			"node key",
		),
	] {
		let why = BlobAuth::parse(&header).unwrap_err().to_string();
		assert!(why.contains(field), "{why}");
	}
}
