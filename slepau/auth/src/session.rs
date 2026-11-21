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
//! There is no other path: a box with no record in force names no key, so it
//! mints no session and verifies none. The one shared PASETO pair that
//! remains (`crate::validate::KP`) is for **service tokens**
//! ([`crate::service`]), which are not sessions and have no client half.
//!
//! The token's own word is trusted for nothing: the `iss` chooses which key
//! to try, the key that verifies must be the doc's for that name, and the
//! claims are read only after the signature stands.

use std::sync::Arc;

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

use crate::{UserClaims, revoke};

/// The domain a session signature is made under — a footer claim, which the
/// signature covers, so bytes signed for a head, a wire handshake or a
/// sealed key can never verify as a session.
pub const DOMAIN: &str = "talebox-session-v1";

/// The footer every box-signed session carries — part of the signed bytes,
/// so a token minted for another purpose can never pass as one.
fn footer() -> Footer {
	let mut footer = Footer::new();
	footer
		.add_additional("dom", DOMAIN)
		.expect("a one-claim footer");
	footer
}

/// What every session is for — pinned to the literal, never the host.
pub const AUDIENCE: &str = "talebox";

/// **This box's session key**, once there is a record to name it.
///
/// Built from `<home>/node.k` and the doc in force: the name the doc records
/// for this key is the token's `iss`, and the key itself does the signing.
/// No half of it travels.
pub struct Signer {
	/// The box's name in the record — what `iss` carries.
	pub name: String,
	secret: AsymmetricSecretKey<V4>,
}

impl Signer {
	/// The box's own signer, from the [`Record`] this process holds and a
	/// node key on disk.
	///
	/// `None` is a box before it has a record (or a dev binary with no
	/// plane): it signs nothing, and [`crate::ends::mint`] refuses.
	pub fn open(record: &Record) -> Option<Self> {
		let doc = record.in_force()?;
		let seed = pool::seal::read_key32(&common::home::file("node.k")).ok()??;
		Self::from_doc(&doc, seed)
	}

	/// The signer for `seed`, if the doc names its public half.
	pub fn from_doc(doc: &Doc, seed: [u8; 32]) -> Option<Self> {
		let public = common::wire::WireKey::from_bytes(seed).public();
		let (name, _) = doc.node_by_key(&public)?;
		Self::from_seed(name.to_owned(), seed)
	}

	/// The signer for a raw node seed — what the tests and the matrix cell
	/// use, where the doc exists but no `node.k` file does.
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

/// **This process's read of the record in force**: the plane's live `Fed`
/// when there is one, else a standalone reader of the record beside the
/// pool.
///
/// A handle, not a process global. The boot that opens the pool builds one
/// ([`Record::open`], `auth::serve::build`) and hands it to whoever
/// resolves or signs sessions — auth's [`AppState`](crate::serve::AppState)
/// and the refresh minter — so a test installs its own reader by building
/// state, and nothing has to be set process-wide first.
///
/// In the one binary the plane's `Fed` answers first — the box's live
/// record, epoch bumps noticed immediately. A standalone service has no
/// plane, so it reads the same record the way any long-lived reader does
/// ([`DocSource`]): `<pool>/fed/doc.json`, verified against the box's own
/// `<home>/root.pub`, re-read when the file moves. That is what lets a
/// service in a process of its own verify a box-signed session at all;
/// without a doc on disk the box is the federation of zero it always was,
/// and nobody's session verifies.
pub struct Record {
	/// The standalone half, opened once here because [`DocSource`] is the
	/// long-lived, re-reading handle — every read is then one `stat`, not a
	/// parse. `None` when this process has no root key or no record yet.
	source: Option<DocSource>,
}

impl Record {
	/// Opens the standalone reader from this process's own home —
	/// `<home>/root.pub` and `<home>/pool` — what `auth::serve::build` calls,
	/// once, before its doors exist.
	///
	/// No root key on this box means no reader — and that is the guard that
	/// keeps a test process from opening (and minting) a pool it never meant
	/// to touch. A record that is there and doesn't verify is warned about
	/// and reads as no record until it does; the plane, when this process
	/// has one, is consulted first anyway.
	pub fn open() -> Self {
		let root_pub = common::home::file("root.pub");
		if !root_pub.is_file() {
			return Self { source: None };
		}
		let pool_root = common::home::pool();
		match DocSource::open(&pool_root, &root_pub) {
			Ok(source) => Self { source },
			Err(err) => {
				log::warn!(
					"The record beside {pool_root:?} doesn't read ({err}); no session \
					 verifies until it does."
				);
				Self { source: None }
			},
		}
	}

	/// A box with **no record in force at all**, for the one test that is about
	/// exactly that state.
	///
	/// It used to delete `<pool>/fed/doc.json` for the length of a request and
	/// put it back. That is the state, but it is the *process's* state: every
	/// other test's `resolve` in the same process watched the file go and came
	/// back with no record, so a login that had nothing to do with this door
	/// answered `public` at random (`cargo test -p auth` was flaky by a file
	/// operation). A record with no source is the same fact, private to this
	/// test.
	#[cfg(test)]
	pub(crate) fn none() -> Self { Self { source: None } }

	/// The record in force: the plane's when this process has one, else the
	/// file read standalone.
	pub fn in_force(&self) -> Option<Arc<Doc>> {
		plane_doc().or_else(|| self.source.as_ref().and_then(DocSource::doc))
	}
}

fn plane_doc() -> Option<Arc<Doc>> { common::node::Plane::current()?.fed()?.doc() }

/// **The record in force, for a caller with no handle to hold** — the
/// shared [`validate::authenticate`](crate::validate::authenticate)
/// middleware, which every slepau mounts and none of them builds state
/// for. The plane is asked first, exactly as a [`Record`] does, so the one
/// binary pays nothing; only a process with no plane builds the standalone
/// reader, and it builds one per call — there is no cache to install and
/// none to go stale.
pub fn doc_in_force() -> Option<Arc<Doc>> {
	plane_doc().or_else(|| Record::open().in_force())
}

/// **Who a cookie says on a box that knows `doc`** — the one read path.
///
/// The untrusted `iss` picks the key: it must be a box named in the record,
/// and that box's key is the only one its tokens can verify under. A box the
/// record no longer names has its tokens refused here — that is the eviction.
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
	let Some(token) = public::verify(&key, &token, &rules, Some(&footer()), None).ok()
	else {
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
	// **A token that names a device lives only while that device is enrolled**
	// (`crate::ends::pair`). Ordinary logins carry no `device` claim and are
	// untouched; a paired screen's token does, and *Forget this screen* removes
	// the key from the roster — so the screen is nobody at its next request,
	// on every slepau at once, while the member's own phone keeps reading.
	let device = text("device");
	if !device.is_empty() && crate::device::user_of(device).as_deref() != Some(text("user"))
	{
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
		)
		.expect("north is in the record");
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

	/// **A box with no record signs nothing.** First boot signs the record
	/// before any login, so a `None` signer is a box that never joined a
	/// family: it refuses to mint rather than fall back to a key no record
	/// names.
	#[test]
	fn a_box_with_no_record_refuses_to_mint() {
		test_env::init();
		let user = User::new("sara", "sara's pass").unwrap();
		let refusal = ends::mint_with(&user, &Default::default(), Role::Member, 3600, None)
			.err()
			.expect("a box with no record refuses to mint");
		assert_eq!(
			refusal,
			common::utils::DbError::Refused(
				"There is no record in force on this box, so there is nothing to \
				 sign you in with."
					.into()
			),
			"the refusal is the door's sentence, not a panic"
		);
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

	/// **`home` is ordinary data now.** C4 deleted the homing claim, so a
	/// `home` key on a member is copied into the token like any other
	/// additional claim — no layering, no parse, no reader: the wire carries
	/// it, and the shape every slepau reads comes back with nothing home in
	/// it.
	#[test]
	fn a_home_claim_rides_a_token_as_ordinary_data() {
		test_env::init();
		let _unrevoked = test_env::unrevoked_guard();
		let (seed_a, seed_b) = ([3u8; 32], [7u8; 32]);
		let doc = doc_of(public(seed_a), public(seed_b), 1);
		let signer = Signer::from_doc(&doc, seed_a).expect("north is in the record");

		let mut user = User::new("sara", "sara's pass").unwrap();
		user
			.claims
			.insert("home".into(), serde_json::json!("lusab"));

		let minted = ends::mint_with(
			&user,
			&Default::default(),
			Role::Member,
			3600,
			Some(&signer),
		)
		.expect("north is in the record");
		let (claims, trusted) = resolve(&minted.token, Some(&doc))
			.expect("a good session")
			.expect("sara's");

		// It rides as an ordinary claim — no `home` arm in `mint_with` put
		// it there.
		assert_eq!(
			trusted.payload_claims().unwrap().get_claim("home"),
			Some(&serde_json::json!("lusab")),
			"an ordinary additional claim"
		);
		// And there is no home to read out of the shape every slepau acts on:
		// it is dropped by `UserClaims`, and its absence is not a refusal.
		let read = serde_json::to_value(&claims).unwrap();
		assert!(
			read.get("home").is_none(),
			"nothing home-shaped survives the read: {read}"
		);
	}
}
