//! **What pins our bytes.**
//!
//! "Same state, same bytes" is what makes the pool dedup at all: two boxes
//! that hold the same record must seal it to the same address, and this
//! box must seal today's corpus to yesterday's addresses for everything
//! that didn't change. The rule is one line in `docs/ram.md` and it is
//! kept by at least seven unrelated things agreeing —
//! [`crate::chunker::CHUNKER_VERSION`] and the cut parameters,
//! `zstd` at [`crate::seal`]'s level, the plaintext-derived nonce,
//! `blake3` for the address, `MANIFEST_FORMAT`, the serialization order of
//! whatever produced the plaintext, and **serde_json's own number and
//! escape formatting**, because every persisted record with an `f32` in it
//! (kurji's `Probe`, in every `Media`) renders through `ryu`.
//!
//! Six of those seven live in different crates, and a bump to any of them
//! breaks *nothing visible*. Old blobs still unseal, new ones still verify,
//! every test still passes — and the pool quietly stores a second full copy
//! of the corpus because nothing dedups against what came before. That is
//! the worst shape a bug can have, so it gets one owner: this module.
//!
//! ## The ladder
//!
//! [`fixture`] is a corpus-shaped blob built the way a real head is built —
//! through `serde_json`, over a sorted map, with floats, with strings that
//! need escaping — and four constants pin what happens to it. They are
//! deliberately separate rungs, because each one names a **different**
//! suspect:
//!
//! | rung | constant | what moved if it fails |
//! |---|---|---|
//! | 1 | [`FIXTURE_LEN`] | `serde_json` (length only — the cheap signal) |
//! | 2 | [`FIXTURE_HASH`] | `serde_json`'s exact bytes: `ryu`, escapes, key order |
//! | 3 | [`CUTS`] / [`CUTS_HASH`] | `fastcdc`, `CHUNK_*`, `CHUNKER_VERSION` |
//! | 4 | [`MANIFEST`] | `zstd`, the nonce derivation, `blake3`, `MANIFEST_FORMAT` |
//!
//! A failure at rung 2 with rungs 3 and 4 unread means the *plaintext*
//! moved and every downstream address moved with it. A failure at rung 4
//! alone means the plaintext is identical and the sealing changed under it.
//!
//! ## What this does **not** pin
//!
//! The *shapes* — kurji's export order, the spine envelope's four fields —
//! are pinned where they live (`two_serializations_of_one_state_are_the_
//! same_bytes`, `a_streamed_envelope_is_the_buffered_one`). Those tests
//! catch a change to one service's own bytes. This one catches a change to
//! the substrate underneath **all** of them, which none of them can see:
//! they compare two runs of the same build against each other, so a
//! dependency bump moves both sides together and they stay green.
//!
//! ## Why it is not `#[cfg(test)]`
//!
//! So a crate that seals — `common`, or a service's suite — can re-run the
//! same fixture against its own pool and get the same answer. A pin only
//! one crate can reach is a pin the other participants have to remember,
//! and remembering is what this module exists to replace. It costs a
//! fixture builder in the binary; the alternative costs the corpus twice.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::{chunker, seal::Address};

/// The family key the fixture is sealed under.
///
/// Fixed, and that is the point: [`FamilyKey::mint`] would make every
/// address in here random and the constants below unwritable, which is
/// exactly why `dedup_is_deterministic` — which mints — cannot catch a
/// `zstd` bump. It compares two seals from the *same* build; this compares
/// one seal against a build from last year.
///
/// Not a secret and never used by a pool a person owns: a keyring is a
/// file, and this key is only ever handed to [`FamilyKey::from_bytes`] by
/// a test.
pub const FAMILY_KEY: [u8; 32] = [
	0x7a, 0x15, 0xc3, 0x08, 0x9e, 0x42, 0xbb, 0x61, 0x2d, 0xf7, 0x50, 0x88, 0x16, 0xa4,
	0xd9, 0x3c, 0x0b, 0x6e, 0x71, 0xca, 0x35, 0x9f, 0x24, 0x18, 0xe0, 0x5d, 0x83, 0xb2,
	0x47, 0x6a, 0xff, 0x91,
];

/// The dataset name the fixture seals under — 1-32 chars of `[a-z0-9_]`,
/// per `Heads::check_name`, and never a release channel.
pub const DATASET: &str = "canon";

/// Bytes of [`fixture`]. The cheapest rung: a length that moved says
/// `serde_json` reformatted something before any hash is consulted.
pub const FIXTURE_LEN: usize = 570_830;

/// `blake3` of [`fixture`] — `serde_json`'s exact output for this shape.
pub const FIXTURE_HASH: &str =
	"d4e9f71367bb2ba5c226f8f5a8c3d761d81a6b4cd347916b144acaf446fed8e0";

/// How many chunks [`chunker::cut`] finds in [`fixture`].
pub const CUTS: usize = 11;

/// `blake3` of every cut boundary, little-endian — the chunker's whole
/// answer in one number.
pub const CUTS_HASH: &str =
	"2fe1a3b659af05e0e88f8782cdcbc505636437c996e291d90e62ac224b527c84";

/// The manifest address a snapshot of [`fixture`] under [`FAMILY_KEY`]
/// lands at — the whole seal path folded into one address.
pub const MANIFEST: &str =
	"bf06c7d33486e56138333566ee66fa6940731568aa2dd0169b12830346b0a286";

/// What every rung's failure means, once the reader knows which rung.
const MEANING: &str = "\
The pool's canonical addresses moved. Nothing here is broken and nothing \
will fail: old blobs still unseal, new heads still verify. What happens \
instead is that this build deduplicates against nothing an older build \
wrote — every chunk of every dataset re-seals at a new address and the \
store grows by a full copy of the corpus, silently, on the next seal.\n\n\
If you meant it: update the constant in pool/src/canon.rs, bump \
CHUNKER_VERSION if the *cuts* moved (rung 3), and say in the release notes \
that this version re-seals. If you did not: find the dependency that moved \
(`cargo tree -i serde_json -i zstd -i blake3 -i fastcdc`) and put \
Cargo.lock back.";

// ── the fixture ────────────────────────────────────────────────────────

/// The spine envelope's four fields, in its order, so the fixture's bytes
/// carry the same mix a real head does. The envelope's own field order is
/// pinned in `common::spine::seal`; what this shape is here for is to make
/// the fixture *representative* — a top-level object, a nested corpus, a
/// tail of ops.
#[derive(Serialize)]
struct Envelope {
	spine_seal: u32,
	checkpoint_seq: u64,
	data: Data,
	ops: Vec<Op>,
}

#[derive(Serialize)]
struct Data {
	/// A sorted map, because every persisted corpus in this repo is one and
	/// the order it serializes in is load-bearing.
	media: BTreeMap<String, Record>,
}

#[derive(Serialize)]
struct Record {
	id: u64,
	/// Strings that need `serde_json`'s escaper: quotes, backslashes, the
	/// control chars with shortcuts, the ones without, DEL (which is *not*
	/// escaped) and non-ASCII (which is *not* escaped either).
	name: String,
	probe: Probe,
	/// Bulk, high-entropy, so the chunker has real content to cut on and
	/// `zstd` cannot collapse the whole fixture into one chunk.
	bytes: String,
	versions: Vec<u64>,
}

/// The `f32` path — kurji's `Probe` is why this dimension is in the list at
/// all, and `ryu` is what renders it.
#[derive(Serialize)]
struct Probe {
	duration: f32,
	fps: f32,
	ratio: f32,
}

#[derive(Serialize)]
struct Op {
	seq: u64,
	op: String,
}

/// Floats picked for what they make `serde_json` print, not for what they
/// mean: a value shorter than its literal, a negative zero (whose sign
/// survives), an integral one (which prints `1.0`, not `1`), both ends of
/// the exponent range — a positive exponent is written `e+38` and a
/// negative one `e-38`, an asymmetry nobody would guess and every address
/// in the pool depends on — and a repeating fraction.
const FLOATS: [f32; 8] = [
	0.1,
	-0.0,
	1.0,
	3.402_823_5e38,
	1.175_494_4e-38,
	0.333_333_34,
	123_456.79,
	2.5e-7,
];

/// Names picked for what they make the escaper do. See [`Record::name`].
const NAMES: [&str; 6] = [
	"plain",
	"quote\"and\\slash",
	"tab\tnewline\n",
	"ctrl\u{1}\u{1f}",
	"café — 中文 🎈",
	"del\u{7f}",
];

/// **The renderings this fixture exists to pin**, each with the name of the
/// thing that produces it.
///
/// [`FIXTURE_HASH`] already covers all of them, in one number — but a hash
/// says only *that* something moved. These say *which*: a `serde_json` that
/// starts escaping DEL, or a `ryu` that renders `-0.0` as `0.0`, names
/// itself here before the hash gets a chance to be cryptic about it.
const WITNESSES: [(&str, &str); 13] = [
	(
		"ryu: a fraction shorter than its literal",
		"\"duration\":0.1",
	),
	("ryu: negative zero keeps its sign", ":-0.0"),
	("ryu: an integral float keeps its point", ":1.0,"),
	("ryu: a positive exponent carries a +", ":3.4028235e+38"),
	("ryu: a negative one does not carry a -0", ":1.1754944e-38"),
	("ryu: a repeating fraction", ":0.33333334"),
	("ryu: six figures, no exponent", ":123456.79"),
	("ryu: a small exponent", ":2.5e-7"),
	("escaper: quote and backslash", "quote\\\"and\\\\slash"),
	(
		"escaper: tab and newline take the short forms",
		"tab\\tnewline\\n",
	),
	(
		"escaper: control chars with no short form",
		"ctrl\\u0001\\u001f",
	),
	("escaper: DEL is *not* escaped", "del\u{7f}"),
	("escaper: non-ASCII is *not* escaped", "café — 中文 🎈"),
];
/// Hand-rolled, because a fixture has to mean the same thing on every
/// machine and across dependency bumps — the same reason `tests::dbish` is
/// hand-rolled. No float arithmetic anywhere: the floats come off
/// [`FLOATS`] by index, so a different FPU cannot move a byte.
fn xorshift(state: &mut u64) -> u64 {
	*state ^= *state << 13;
	*state ^= *state >> 7;
	*state ^= *state << 17;
	*state
}

/// **The canonical plaintext** — corpus-shaped, ~557 KiB, deterministic.
///
/// Big enough that [`chunker::cut`] finds eleven chunks rather than one,
/// which is what puts the CDC boundaries on the ladder.
pub fn fixture() -> Vec<u8> {
	let mut x = 0x5eed_1234_abcd_0001u64;
	let mut media = BTreeMap::new();
	for i in 0..800u64 {
		let a = xorshift(&mut x);
		let b = xorshift(&mut x);
		let c = xorshift(&mut x);
		let mut bytes = String::with_capacity(512);
		for _ in 0..32 {
			bytes.push_str(&format!("{:016x}", xorshift(&mut x)));
		}
		media.insert(format!("{a:016x}"), Record {
			id: i,
			name: NAMES[(b % NAMES.len() as u64) as usize].to_string(),
			probe: Probe {
				duration: FLOATS[(a % FLOATS.len() as u64) as usize],
				fps: FLOATS[(b % FLOATS.len() as u64) as usize],
				ratio: FLOATS[(c % FLOATS.len() as u64) as usize],
			},
			bytes,
			versions: (0..3).map(|v| a.wrapping_add(v)).collect(),
		});
	}
	let ops = (0..64u64)
		.map(|seq| Op {
			seq,
			op: NAMES[(seq % NAMES.len() as u64) as usize].to_string(),
		})
		.collect();
	serde_json::to_vec(&Envelope {
		spine_seal: 1,
		checkpoint_seq: 42,
		data: Data { media },
		ops,
	})
	.expect("the fixture has no un-serializable value in it")
}

// ── the rungs ──────────────────────────────────────────────────────────

/// Rungs 1-3: the plaintext and its cuts, with no pool and no I/O.
///
/// Panics, with the sentence that says what a moved constant means — an
/// assertion helper is the whole product here, and a `Result` would let a
/// caller drop it.
pub fn assert_plaintext(plain: &[u8]) {
	assert_eq!(
		plain.len(),
		FIXTURE_LEN,
		"rung 1: serde_json wrote {} bytes for the canon fixture, not {FIXTURE_LEN}. \
		 Something reformatted numbers or escapes.\n\n{MEANING}",
		plain.len()
	);
	// UTF-8 by construction: serde_json never writes anything else.
	let text = std::str::from_utf8(plain).expect("serde_json wrote UTF-8");
	for (what, needle) in WITNESSES {
		assert!(
			text.contains(needle),
			"rung 2: the canon fixture no longer contains {needle:?} ({what}). That is \
			 the change, and every address downstream of it moved.\n\n{MEANING}"
		);
	}

	let hash = blake3::hash(plain).to_hex();
	assert_eq!(
		hash.as_str(),
		FIXTURE_HASH,
		"rung 2: serde_json wrote different bytes for the canon fixture ({hash}). \
		 The length held, so this is a float rendering (ryu), an escape, or a key \
		 order — not a shape change.\n\n{MEANING}"
	);

	let cuts = chunker::cut(plain);
	let boundaries: Vec<u8> = cuts
		.iter()
		.flat_map(|r| (r.end as u64).to_le_bytes())
		.collect();
	let cuts_hash = blake3::hash(&boundaries).to_hex();
	assert_eq!(
		(cuts.len(), cuts_hash.as_str()),
		(CUTS, CUTS_HASH),
		"rung 3: the chunker cut the canon fixture differently. The plaintext is \
		 byte-identical (rungs 1 and 2 passed), so this is fastcdc, CHUNK_MIN/AVG/MAX, \
		 or a gearhash change — and it re-cuts every dataset in the world, which is \
		 what CHUNKER_VERSION is for.\n\n{MEANING}"
	);
}

/// Rung 4: the address a real snapshot of [`fixture`] put its manifest at.
///
/// The caller runs the **production** seal path — [`crate::Pool::snapshot`]
/// on a pool whose family key is [`FAMILY_KEY`] — and hands the result
/// here, rather than this module re-deriving it. A second implementation of
/// chunk → seal → manifest would be a second opinion about the very thing
/// being pinned.
pub fn assert_manifest(manifest: &Address, chunks: usize) {
	assert_eq!(
		chunks, CUTS,
		"rung 4: the snapshot sealed {chunks} chunks where the chunker finds {CUTS}. \
		 The seal loop and `chunker::cut` disagree about the same bytes.\n\n{MEANING}"
	);
	let hex = manifest.to_hex();
	assert_eq!(
		hex.as_str(),
		MANIFEST,
		"rung 4: the canon fixture sealed to manifest {hex}. The plaintext and the \
		 cuts are unchanged (rungs 1-3 passed), so what moved is under the seal: \
		 zstd's output at level 3, the plaintext-derived nonce, blake3, or \
		 MANIFEST_FORMAT.\n\n{MEANING}"
	);
}

/// The key a pool has to be holding for [`assert_manifest`] to mean
/// anything — written to `path` before [`crate::Pool::open_at`] mints one.
pub fn install_key(path: &std::path::Path) -> crate::PoolResult<()> {
	crate::seal::write_key32(path, &FAMILY_KEY)
}
