//! PASETO key generation, shared by the `gen_key` bin and the `talebox`
//! first-boot gate so there is one implementation of "mint the node's
//! token keys" and not two.
//!
//! Two files are written:
//!
//! | env | file (default) | what |
//! |---|---|---|
//! | `K_SECRET` | `keys/secret.k` | Ed25519 **signing** key. Mints service tokens. |
//! | `K_PUBLIC` | `keys/public.k` | Its public half. Verifies service tokens. |
//!
//! Login sessions are not minted here: a session is signed by the box's own
//! node key and verified against the record in force ([`crate::session`]).
//!
//! `K_FAMILY` / `K_NODE` (the pool's keys) are *not* minted here: the pool
//! mints them itself on first open (`Pool::open_at` → `load_or_mint`).

use std::path::Path;

use common::utils::{K_PUBLIC, K_SECRET};
use pasetors::{
	keys::{AsymmetricKeyPair, AsymmetricPublicKey, AsymmetricSecretKey, Generate},
	version4::V4,
};

/// Are both PASETO key files present and loadable?
///
/// First-boot asks this to decide whether to generate; `gen_key --force`
/// ignores it.
pub fn present() -> bool {
	std::fs::read(K_PUBLIC.as_str())
		.ok()
		.and_then(|b| AsymmetricPublicKey::<V4>::from(b.as_slice()).ok())
		.is_some()
		&& std::fs::read(K_SECRET.as_str())
			.ok()
			.and_then(|b| AsymmetricSecretKey::<V4>::from(b.as_slice()).ok())
			.is_some()
}

/// Mints and writes the two PASETO keys, unless both are already present
/// and `force` is false.
///
/// Returns where they landed, so first-boot can tell the human.
pub fn generate(force: bool) -> std::io::Result<GeneratedKeys> {
	if !force && present() {
		return Ok(GeneratedKeys::AlreadyThere);
	}
	let kp = AsymmetricKeyPair::<V4>::generate().unwrap();
	let dir = Path::new(K_PUBLIC.as_str())
		.parent()
		.filter(|p| !p.as_os_str().is_empty());
	if let Some(dir) = dir {
		std::fs::create_dir_all(dir)?;
	}
	std::fs::write(K_PUBLIC.as_str(), kp.public.as_bytes())?;
	std::fs::write(K_SECRET.as_str(), kp.secret.as_bytes())?;
	Ok(GeneratedKeys::Minted {
		secret: K_SECRET.to_string(),
		public: K_PUBLIC.to_string(),
	})
}

/// What [`generate`] did, for printing.
pub enum GeneratedKeys {
	/// Both were already present and loadable.
	AlreadyThere,
	/// Minted and written to these paths.
	Minted { secret: String, public: String },
}
