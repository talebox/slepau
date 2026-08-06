//! PASETO key generation, shared by the `gen_key` bin and the `talebox`
//! first-boot gate so there is one implementation of "mint the node's
//! token keys" and not two.
//!
//! Three files are written:
//!
//! | env | file (default) | what |
//! |---|---|---|
//! | `K_SECRET` | `keys/secret.k` | Ed25519 **signing** key. Mints every login token. |
//! | `K_PUBLIC` | `keys/public.k` | Its public half. Verifies tokens. |
//! | `K_PRIVATE` | `keys/private.k` | Legacy symmetric key. Out of the token path since M0; written so older slepau still boot. |
//!
//! `K_FAMILY` / `K_NODE` (the pool's keys) are *not* minted here: the pool
//! mints them itself on first open (`Pool::open_at` → `load_or_mint`).

use std::path::Path;

use common::utils::{K_PRIVATE, K_PUBLIC, K_SECRET};
use pasetors::{
	keys::{
		AsymmetricKeyPair, AsymmetricPublicKey, AsymmetricSecretKey, Generate, SymmetricKey,
	},
	version4::V4,
};

/// Are all three PASETO key files present and loadable?
///
/// First-boot asks this to decide whether to generate; `gen_key --force`
/// ignores it.
pub fn present() -> bool {
	std::fs::read(K_PRIVATE.as_str())
		.ok()
		.and_then(|b| SymmetricKey::<V4>::from(b.as_slice()).ok())
		.is_some()
		&& std::fs::read(K_PUBLIC.as_str())
			.ok()
			.and_then(|b| AsymmetricPublicKey::<V4>::from(b.as_slice()).ok())
			.is_some()
		&& std::fs::read(K_SECRET.as_str())
			.ok()
			.and_then(|b| AsymmetricSecretKey::<V4>::from(b.as_slice()).ok())
			.is_some()
}

/// Mints and writes the three PASETO keys, unless all are already present
/// and `force` is false.
///
/// Returns where they landed, so first-boot can tell the human.
pub fn generate(force: bool) -> std::io::Result<GeneratedKeys> {
	if !force && present() {
		return Ok(GeneratedKeys::AlreadyThere);
	}
	let kpr = SymmetricKey::<V4>::generate().unwrap();
	let kp = AsymmetricKeyPair::<V4>::generate().unwrap();
	let dir = Path::new(K_PRIVATE.as_str())
		.parent()
		.filter(|p| !p.as_os_str().is_empty());
	if let Some(dir) = dir {
		std::fs::create_dir_all(dir)?;
	}
	std::fs::write(K_PRIVATE.as_str(), kpr.as_bytes())?;
	std::fs::write(K_PUBLIC.as_str(), kp.public.as_bytes())?;
	std::fs::write(K_SECRET.as_str(), kp.secret.as_bytes())?;
	Ok(GeneratedKeys::Minted {
		secret: K_SECRET.to_string(),
		public: K_PUBLIC.to_string(),
		private: K_PRIVATE.to_string(),
	})
}

/// What [`generate`] did, for printing.
pub enum GeneratedKeys {
	/// All three were already present and loadable.
	AlreadyThere,
	/// Minted and written to these paths.
	Minted {
		secret: String,
		public: String,
		private: String,
	},
}
