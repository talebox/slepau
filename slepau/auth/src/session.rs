//! **Box-signed sessions** (`docs/replication.md`, "Identity under
//! replication").
//!
//! One key per box, one domain per job. A box's node key — the same Ed25519
//! key that signs its heads and proves it on the wire — signs its sessions
//! under `talebox-session-v1`; the token carries `iss = <box>`; and
//! verification looks that box's key up **in the record in force**. The
//! record is the CA, so evicting a box — one epoch bump that drops its key —
//! kills every token it ever minted, without a shared secret having to be
//! delivered or rotated.
//!
//! ## The old path, until the deletion wave
//!
//! Tokens minted before this wave carry `iss = talebox` and verify against
//! `K_PUBLIC` (`crate::validate::KP`) — the one shared signing key the
//! family has always had. Both paths are read here, [`Signer::open`] picks
//! the per-box path whenever there *is* a record in force and a node key,
//! and the old path stays until the deletion wave retires it.
//!
//! Neither path trusts the token's own word for anything: the `iss` chooses
//! which key to try, the key that verifies must be the doc's for that name,
//! and the claims are read only after the signature stands.

use std::{path::Path, sync::Arc};

use common::federation::{Doc, doc_source::DocSource};
use pasetors::{
	Public,
	claims::ClaimsValidationRules,
	footer::Footer,
	keys::{AsymmetricPublicKey, AsymmetricSecretKey},
	public,
	token::{TrustedToken, UntrustedToken},
	version4::V4,
};
use serde_json::Value;

use crate::{UserClaims, revoke, validate::KP};

/// The domain a session signature is made under — a footer claim, which the
/// signature covers, so bytes signed for a head, a wire handshake or a
/// sealed key can never verify as a session.
pub const DOMAIN: &str = "talebox-session-v1";

/// The footer every box-signed session carries; the old shared-key tokens
/// have none, which is one way the two paths can never be confused.
fn footer() -> Footer {
	let mut footer = Footer::new();
	footer
		.add_additional("dom", DOMAIN)
		.expect("a one-claim footer");
	footer
}

/// Who the old, shared-key tokens say they are.
pub const ISSUER: &str = "talebox";
/// What every session is for — pinned to the literal, never the host.
pub const AUDIENCE: &str = "talebox";

/// **This box's session key**, once there is a record to name it.
///
/// Built from `K_NODE` and the doc in force: the name the doc records for
/// this key is the token's `iss`, and the key itself does the signing. No
/// half of it travels.
pub struct Signer {
	/// The box's name in the record — what `iss` carries.
	pub name: String,
	secret: AsymmetricSecretKey<V4>,
}

impl Signer {
	/// The box's own signer, if this process carries a plane with a record
	/// in force and a node key on disk.
	///
	/// `None` is a box before it has a record (or a dev binary with no
	/// plane), where [`crate::ends::mint`] falls back to the shared key and
	/// mints exactly the tokens it always did.
	pub fn open() -> Option<Self> {
		let doc = doc_in_force()?;
		let seed = pool::seal::read_key32(Path::new(pool::K_NODE.as_str())).ok()??;
		Self::from_doc(&doc, seed)
	}

	/// The signer for `seed`, if the doc names its public half.
	pub fn from_doc(doc: &Doc, seed: [u8; 32]) -> Option<Self> {
		let public = common::wire::WireKey::from_bytes(seed).public();
		let (name, _) = doc.node_by_key(&public)?;
		Self::from_seed(name.to_owned(), seed)
	}

	/// The signer for a raw node seed — what the tests and the matrix cell
	/// use, where the doc exists but no `K_NODE` file does.
	pub fn from_seed(name: impl Into<String>, seed: [u8; 32]) -> Option<Self> {
		// PASETO's Ed25519 secret is the seed concatenated with its public
		// half; the public half is derived the same way the pool derives
		// it (`WireKey`, RFC 8032) — one key, read two ways.
		let public = common::wire::WireKey::from_bytes(seed).public();
		let mut bytes = [0u8; 64];
		bytes[..32].copy_from_slice(&seed);
		bytes[32..].copy_from_slice(&public);
		let secret = AsymmetricSecretKey::<V4>::from(&bytes).ok()?;
		Some(Self {
			name: name.into(),
			secret,
		})
	}

	/// Signs `claims` as this box, under [`DOMAIN`].
	pub fn sign(&self, claims: &pasetors::claims::Claims) -> Result<String, String> {
		public::sign(&self.secret, claims, Some(&footer()), None).map_err(|e| e.to_string())
	}
}

/// **The record in force on this process**, if it has one.
///
/// In the one binary this is the plane's `Fed` — the box's live record,
/// epoch bumps noticed immediately. A standalone service has no plane, so
/// it reads the same record the way any long-lived reader does
/// ([`DocSource`]): `<pool>/fed/doc.json`, verified against `K_ROOT_PUB`,
/// re-read when the file moves. That is what lets a service in a process of
/// its own verify a box-signed session at all; without a doc on disk the
/// box is the federation of zero it always was, and the shared-key path
/// stands in.
pub fn doc_in_force() -> Option<Arc<Doc>> {
	if let Some(doc) = plane_doc() {
		return Some(doc);
	}
	disk_doc()
}

fn plane_doc() -> Option<Arc<Doc>> { common::node::Plane::current()?.fed()?.doc() }

/// The standalone reader's copy, opened once per process because
/// [`DocSource`] is the long-lived, re-reading handle — every resolve is
/// then one `stat`, not a parse.
fn disk_doc() -> Option<Arc<Doc>> {
	use std::sync::OnceLock;
	static SOURCE: OnceLock<Option<DocSource>> = OnceLock::new();
	let source = SOURCE.get_or_init(|| {
		let root_pub = Path::new(pool::K_ROOT_PUB.as_str());
		// No root key on this box means no record to read — and this is the
		// guard that keeps a test process from opening (and minting) a pool
		// it never meant to touch.
		if !root_pub.is_file() {
			return None;
		}
		let pool_root = Path::new(common::utils::POOL_FOLDER.as_str());
		match DocSource::open(pool_root, root_pub) {
			Ok(source) => source,
			Err(err) => {
				log::warn!(
					"The record beside {pool_root:?} doesn't read ({err}); verifying \
					 sessions against the shared key until it does."
				);
				None
			},
		}
	});
	source.as_ref().and_then(DocSource::doc)
}

/// **Who a cookie says on a box that knows `doc`** — the whole read path,
/// old and new.
///
/// The untrusted `iss` picks the key: `talebox` is the shared `K_PUBLIC`
/// path, anything else must be a box named in the record, and its key is
/// the only one its tokens can verify under. A box the record no longer
/// names has its tokens refused here — that is the eviction.
///
/// `Ok(None)` is `public`: a token that doesn't verify, has expired, or is
/// issued at or before its holder's revocation watermark. `Err` is a token
/// that verifies, is not revoked, and still can't be read, which is a
/// sentence for its holder.
pub fn resolve(
	cookie: &str,
	doc: Option<&Doc>,
) -> Result<Option<(UserClaims, TrustedToken)>, String> {
	let Ok(token) = UntrustedToken::<Public, V4>::try_from(cookie) else {
		return Ok(None);
	};
	let iss = serde_json::from_slice::<Value>(token.untrusted_payload())
		.ok()
		.and_then(|raw| raw.get("iss").and_then(Value::as_str).map(str::to_owned))
		.unwrap_or_default();

	let verified = if iss.is_empty() || iss == ISSUER {
		let mut rules = ClaimsValidationRules::new();
		rules.validate_issuer_with(ISSUER);
		rules.validate_audience_with(AUDIENCE);
		public::verify(&KP.public, &token, &rules, None, None).ok()
	} else {
		// A box-signed token: the record is the CA, and the footer is the
		// session domain — one without the other never verifies.
		let Some(entry) = doc.and_then(|doc| doc.boxes.get(&iss)) else {
			return Ok(None);
		};
		let Ok(key) = AsymmetricPublicKey::<V4>::from(entry.key.as_slice()) else {
			return Ok(None);
		};
		let mut rules = ClaimsValidationRules::new();
		rules.validate_issuer_with(&iss);
		rules.validate_audience_with(AUDIENCE);
		public::verify(&key, &token, &rules, Some(&footer()), None).ok()
	};
	let Some(token) = verified else {
		return Ok(None);
	};

	// Always present on a token verified with rules; a missing one is nobody.
	let Some(raw) = token.payload_claims().cloned() else {
		return Ok(None);
	};
	let text = |name: &str| {
		raw
			.get_claim(name)
			.and_then(Value::as_str)
			.unwrap_or_default()
	};
	if !revoke::accepts(text("user"), text("iat")) {
		return Ok(None);
	}

	let claims = UserClaims::try_from(&raw).map_err(|why| {
		format!(
			"Your login carries a claim this box can't read: {why} An admin needs to fix it."
		)
	})?;
	Ok(Some((claims, token)))
}

#[cfg(test)]
mod tests {
	use common::federation::BoxEntry;

	use super::*;
	use crate::{
		ends, test_env,
		user::{Role, User},
	};

	fn entry(key: [u8; 32], root: bool) -> BoxEntry {
		BoxEntry {
			key,
			household: "north".into(),
			share: 1,
			at: vec![],
			root,
			blind: false,
			mobile: false,
			pin: vec![],
		}
	}

	/// A record naming two boxes: `north` at `pk_a`, `south` at `pk_b`.
	fn doc_of(pk_a: [u8; 32], pk_b: [u8; 32], epoch: u64) -> Doc {
		let name_a = Doc::node_name(&pk_a);
		let name_b = Doc::node_name(&pk_b);
		let mut doc = Doc {
			epoch,
			..Doc::bootstrap(&name_a, pk_a, "north")
		};
		doc.boxes.insert(name_a, entry(pk_a, true));
		doc.boxes.insert(name_b, entry(pk_b, false));
		doc
	}

	/// A node seed's public half — what a record enrolls.
	fn public(seed: [u8; 32]) -> [u8; 32] {
		common::wire::WireKey::from_bytes(seed).public()
	}

	fn name_of(pk: [u8; 32]) -> String { Doc::node_name(&pk) }

	/// A token minted at `north` verifies anywhere the record is known; an
	/// epoch that drops north's key refuses every token it ever minted.
	#[test]
	fn a_boxes_tokens_live_and_die_with_its_place_in_the_record() {
		test_env::init();
		let _unrevoked = test_env::unrevoked_guard();
		let (seed_a, seed_b) = ([3u8; 32], [7u8; 32]);
		let (pk_a, pk_b) = (public(seed_a), public(seed_b));
		let doc = doc_of(pk_a, pk_b, 1);
		let signer = Signer::from_doc(&doc, seed_a).expect("north is in the record");
		assert_eq!(signer.name, name_of(pk_a), "iss is the box's own name");

		let user = User::new("sara", "sara's pass").unwrap();
		let minted = ends::mint_with(
			&user,
			&Default::default(),
			Role::Member,
			3600,
			Some(&signer),
		);
		let (claims, _) = resolve(&minted.token, Some(&doc))
			.expect("a good session")
			.expect("sara's");
		assert_eq!(claims.user, "sara");

		// Evicted: epoch 2 drops north's key, and the same token is nobody.
		let mut after = doc_of(pk_a, pk_b, 2);
		after.boxes.remove(&name_of(pk_a));
		assert!(
			resolve(&minted.token, Some(&after)).unwrap().is_none(),
			"a box the record no longer names is nobody"
		);
		// The token still says `iss = north`; without a record that names
		// north there is no key to try.
		assert!(resolve(&minted.token, None).unwrap().is_none());
	}

	/// The old shared-key path still reads: a token with `iss = talebox`
	/// verifies against `K_PUBLIC` regardless of any record.
	#[test]
	fn the_old_token_path_still_reads() {
		test_env::init();
		let _unrevoked = test_env::unrevoked_guard();
		let user = User::new("john12", "john12").unwrap();
		let minted = ends::mint_with(&user, &Default::default(), Role::Super, 3600, None);
		let (claims, _) = resolve(&minted.token, None).unwrap().expect("old path");
		assert_eq!(claims.user, "john12");
		assert!(claims.role.is_super());
	}

	/// A token signed for *another* purpose — here, the same box key but no
	/// session domain — is refused: the footer is part of the signature.
	#[test]
	fn a_signature_from_another_domain_is_refused() {
		test_env::init();
		let _unrevoked = test_env::unrevoked_guard();
		let (seed_a, seed_b) = ([11u8; 32], [13u8; 32]);
		let doc = doc_of(public(seed_a), public(seed_b), 1);
		let signer = Signer::from_doc(&doc, seed_a).unwrap();

		let mut claims = pasetors::claims::Claims::new().unwrap();
		claims.issuer(&signer.name).unwrap();
		claims.audience(AUDIENCE).unwrap();
		claims.add_additional("user", "sara").unwrap();
		let raw = pasetors::public::sign(&signer.secret, &claims, None, None).unwrap();
		assert!(resolve(&raw, Some(&doc)).unwrap().is_none());
	}
}
