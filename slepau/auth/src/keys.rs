//! PASETO key generation, shared by the `gen_key` bin and the `talebox`
//! first-boot gate so there is one implementation of "mint the node's
//! token keys" and not two.
//!
//! Two files are written, both flat in the box's home
//! ([`common::home::file`]):
//!
//! | file | what |
//! |---|---|
//! | `secret.k` | Ed25519 **signing** key. Mints service tokens. |
//! | `public.k` | Its public half. Verifies service tokens. |
//!
//! Login sessions are not minted here: a session is signed by the box's own
//! node key and verified against the record in force ([`crate::session`]).
//!
//! `family.k` / `node.k` (the pool's keys) are *not* minted here: the pool
//! mints them itself on first open (`Pool::open_at` → `load_or_mint`).

use std::path::PathBuf;

use pasetors::{
	keys::{AsymmetricKeyPair, AsymmetricPublicKey, AsymmetricSecretKey, Generate},
	version4::V4,
};

/// The PASETO **signing** key: `<home>/secret.k` ([`common::home::file`]).
///
/// Flat in the home rather than in a `keys/` folder, because that folder was
/// a second place a box's secrets lived and it defaulted to wherever the
/// process had been started from.
pub fn secret() -> PathBuf { common::home::file("secret.k") }

/// Its public half: `<home>/public.k`.
pub fn public() -> PathBuf { common::home::file("public.k") }

/// Are both PASETO key files present and loadable?
///
/// First-boot asks this to decide whether to generate; `gen_key --force`
/// ignores it.
pub fn present() -> bool {
	std::fs::read(public())
		.ok()
		.and_then(|b| AsymmetricPublicKey::<V4>::from(b.as_slice()).ok())
		.is_some()
		&& std::fs::read(secret())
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
	let (public, secret) = (self::public(), self::secret());
	let kp = AsymmetricKeyPair::<V4>::generate().unwrap();
	// The home has to exist before a flat file in it can be written, and
	// `home()` only ever answers.
	if let Some(dir) = public.parent().filter(|p| !p.as_os_str().is_empty()) {
		std::fs::create_dir_all(dir)?;
	}
	std::fs::write(&public, kp.public.as_bytes())?;
	std::fs::write(&secret, kp.secret.as_bytes())?;
	Ok(GeneratedKeys::Minted { secret, public })
}

/// What [`generate`] did, for printing.
pub enum GeneratedKeys {
	/// Both were already present and loadable.
	AlreadyThere,
	/// Minted and written to these paths.
	Minted { secret: PathBuf, public: PathBuf },
}
