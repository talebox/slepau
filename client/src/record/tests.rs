//! The projection's own cells: a real envelope verifies, every clause of the
//! ladder refuses by name, and the family name's bytes are pinned. The
//! cross-crate pin — this projection against `common::Doc` — lives in
//! `common/src/federation/tests.rs`, because only `common` can hold both.

use ed25519_dalek::{Signer, SigningKey};

use super::*;

fn key(byte: u8) -> [u8; 32] { [byte; 32] }

fn a_pen() -> SigningKey { SigningKey::from_bytes(&rand::random()) }

fn root_of(pen: &SigningKey) -> [u8; 32] { pen.verifying_key().to_bytes() }

/// A body as a box writes it: `pen` is both the family's root and a dialable
/// box called `north`.
fn a_body(pen: &SigningKey, epoch: u64) -> String {
	format!(
		"format = 1\n\
		 epoch = {epoch}\n\
		 root = \"ed25519:{root}\"\n\
		 \n\
		 [boxes.north]\n\
		 key = \"ed25519:{north}\"\n\
		 at = [\"north.example:4000\"]\n\
		 root = true\n\
		 blind = false\n\
		 mobile = false\n",
		root = hex::encode(root_of(pen)),
		north = hex::encode(key(1)),
	)
}

/// The envelope a box signs: `talebox-doc-v1 ‖ len ‖ text` under `pen`.
fn sign(text: &str, pen: &SigningKey) -> SignedRecord {
	SignedRecord {
		doc: text.to_string(),
		root: root_of(pen),
		sig: pen.sign(&SignedRecord::signing_payload(text)).to_bytes(),
	}
}

#[test]
fn a_signed_record_verifies_and_projects_every_dialed_field() {
	let pen = a_pen();
	let signed = sign(&a_body(&pen, 7), &pen);
	let record = signed.verify(&root_of(&pen)).unwrap();
	assert_eq!(record.format, RECORD_FORMAT);
	assert_eq!(record.epoch, 7);
	assert_eq!(record.root, root_of(&pen));
	assert_eq!(record.boxes.len(), 1);
	let north = &record.boxes["north"];
	assert_eq!(north.key, key(1));
	assert_eq!(north.at, vec!["north.example:4000".to_string()]);
	assert!(north.root);
	assert!(!north.blind);
	assert!(!north.mobile);
}

#[test]
fn the_envelope_is_the_json_fed_doc_json_carries() {
	let pen = a_pen();
	let signed = sign(&a_body(&pen, 3), &pen);
	let json = serde_json::to_string(&signed).unwrap();
	assert!(json.starts_with("{\"doc\":\"format = 1\\n"), "{json}");
	assert!(json.contains(&format!("\"root\":\"{}\"", hex::encode(root_of(&pen)))));

	let back: SignedRecord = serde_json::from_str(&json).unwrap();
	assert_eq!(back, signed);
	assert_eq!(serde_json::to_string(&back).unwrap(), json);
}

#[test]
fn a_record_for_another_family_is_refused() {
	let pen = a_pen();
	let signed = sign(&a_body(&pen, 1), &pen);
	assert!(matches!(
		signed.verify(&key(9)),
		Err(RecordError::WrongRoot)
	));
}

#[test]
fn a_tampered_body_does_not_verify() {
	let pen = a_pen();
	let mut signed = sign(&a_body(&pen, 1), &pen);
	signed.doc = signed.doc.replace("4000", "4001");
	assert!(matches!(
		signed.verify(&root_of(&pen)),
		Err(RecordError::BadSignature)
	));
}

#[test]
fn a_body_with_no_root_is_refused_not_migrated() {
	let pen = a_pen();
	let body = a_body(&pen, 1).replace(
		&format!("root = \"ed25519:{}\"\n", hex::encode(root_of(&pen))),
		"",
	);
	let signed = sign(&body, &pen);
	assert!(matches!(
		signed.verify(&root_of(&pen)),
		Err(RecordError::NoRoot)
	));
}

#[test]
fn a_body_that_names_another_root_is_refused() {
	let pen = a_pen();
	let body = a_body(&pen, 1).replace(&hex::encode(root_of(&pen)), &hex::encode(key(9)));
	let signed = sign(&body, &pen);
	assert!(matches!(
		signed.verify(&root_of(&pen)),
		Err(RecordError::BodyRoot)
	));
}

#[test]
fn a_body_from_the_future_is_refused() {
	let pen = a_pen();
	let body =
		a_body(&pen, 1).replace("format = 1", &format!("format = {}", RECORD_FORMAT + 1));
	let signed = sign(&body, &pen);
	match signed.verify(&root_of(&pen)) {
		Err(RecordError::FromTheFuture { found }) => {
			assert_eq!(found, RECORD_FORMAT + 1);
		},
		other => panic!("a body from the future should be refused: {other:?}"),
	}
}

#[test]
fn a_body_that_does_not_read_is_refused() {
	let pen = a_pen();
	let signed = sign("format = 1\nbut = [\n", &pen);
	assert!(matches!(
		signed.verify(&root_of(&pen)),
		Err(RecordError::Body(_))
	));
}

#[test]
fn the_epoch_is_readable_off_the_bytes_without_a_parse() {
	let pen = a_pen();
	// Not TOML at all: the epoch reader only walks lines.
	let signed = sign("this is not a record\nepoch = 42\n", &pen);
	assert_eq!(signed.epoch().unwrap(), 42);

	let no_epoch = sign(&a_body(&pen, 1).replace("epoch = 1\n", ""), &pen);
	assert!(matches!(no_epoch.epoch(), Err(RecordError::NoEpoch)));
}

#[test]
fn the_digest_follows_the_signed_bytes() {
	let pen = a_pen();
	let one = sign(&a_body(&pen, 1), &pen);
	let two = sign(&a_body(&pen, 2), &pen);
	assert_eq!(one.digest(), one.digest());
	assert_ne!(one.digest(), two.digest());

	// The bytes are the body's, not the envelope's.
	let mut swapped = one.clone();
	swapped.doc = two.doc.clone();
	assert_eq!(swapped.digest(), two.digest());
}

#[test]
fn the_family_name_bytes_are_pinned() {
	// docs/family_directory.md ratified these bytes:
	// blake3("talebox-family-name-v1" ‖ root)[..4], read big-endian into a
	// u32 and rendered as two quints. The root below is [0x42; 32];
	// blake3's first four bytes are 4e d9 e8 f9, and they render as the
	// name asserted here. If this goes red, the domain, the concatenation
	// or the byte order moved.
	let root = [0x42u8; 32];
	assert_eq!(family_name(&root), "hurin_vogun");
	assert_ne!(family_name(&key(1)), family_name(&root));
}

#[test]
fn every_refusal_speaks_a_sentence() {
	for err in [
		RecordError::WrongRoot,
		RecordError::BodyRoot,
		RecordError::NoRoot,
		RecordError::BadRoot,
		RecordError::BadSignature,
		RecordError::FromTheFuture {
			found: RECORD_FORMAT + 1,
		},
		RecordError::NoEpoch,
	] {
		let sentence = err.to_string();
		assert!(sentence.ends_with('.'), "not a sentence: {sentence}");
		assert!(
			sentence.len() > 20,
			"too terse to be a sentence: {sentence}"
		);
	}

	// The unreadable body carries the parser's own words after ours, so it
	// leads with a sentence instead of ending in one.
	let body = toml::from_str::<Record>("not = [").unwrap_err();
	let wrapped = RecordError::Body(body).to_string();
	assert!(
		wrapped.starts_with("This record's body didn't read:"),
		"{wrapped}"
	);
}
