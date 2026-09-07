//! Pool object #0 — the family's keys under a generated passphrase.
//!
//! Everything else in the pool is sealed with the family key. The escrow
//! object cannot be, because the family key is one of the things inside it:
//! a kit you can only open if you still have the key it carries is not a
//! kit. So this envelope stands on its own — argon2id over a passphrase the
//! machine generated, XChaCha20-Poly1305 over the secrets — and is then
//! *also* stored in the pool as an ordinary snapshot, so it hangs from a
//! head (GC never sweeps it) and spreads with the pool the day a second
//! household joins. [`crate::exit::export`] additionally drops the envelope
//! at the archive root in the clear; that is the copy a recovery actually
//! opens, and publishing it is the whole design, not a leak.
//!
//! ```text
//! passphrase ──argon2id(salt, hostile params)──▶ 32-byte key
//!   secrets (a named map) ──XChaCha20-Poly1305──▶ Escrow.body
//! ```
//!
//! **The passphrase is generated, never invented.** There is no
//! supply-your-own path in this module's creation API — only
//! [`escrow_seal`], which hands one back. Opening obviously takes whatever
//! the human types.

use std::{
	collections::BTreeMap,
	fmt, fs,
	path::{Path, PathBuf},
	sync::OnceLock,
};

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::{
	XNonce,
	aead::{Aead, Payload},
};
use lazy_static::lazy_static;
use rand::RngExt;
use serde::{Deserialize, Serialize};

use crate::{Budget, Pool, PoolError, PoolResult, head::SignedHead, seal::cipher};

/// Escrow layout version. An envelope from a newer binary is refused the
/// same way a head from the future is.
pub const ESCROW_FORMAT: u32 = 1;

/// The dataset the envelope lives in, so it is reachable from a head.
pub const ESCROW_DATASET: &str = "escrow";

/// The file an export writes at the archive root.
pub const ESCROW_FILE: &str = "escrow.json";

// ── argon2id, hostile on purpose ───────────────────────────────────────
//
// The threat is somebody who has the sealed export and is guessing the
// passphrase offline on rented GPUs. Argon2id's answer is memory: a guess
// costs RAM × passes, and RAM is the one thing an attacker cannot buy ten
// thousand of cheaply.
//
// Memory first, and capped at 256 MiB rather than the 1 GiB a server could
// afford: the machine that *opens* this is whatever is at hand during a
// disaster, possibly the Pi itself, and an envelope that won't open on the
// family's own hardware is a lost estate with extra steps.
//
// Passes then buy the rest of the cost. Eight over 256 MiB measures at
// ~1.0s per guess on an ordinary x86 core (0.5s at t=4, measured on a
// release build) — slow enough that a dictionary attack against a 129-bit
// passphrase is absurd twice over, fast enough that a human at a recovery
// does not think it has hung. Expect several seconds on Pi-class hardware;
// that is the trade, and `escrow open` says so before it starts.
//
// They are stored *in* the envelope. A future binary that raises them must
// still open an old object, and the only way that stays true is if the old
// object says what it was made with.

/// Memory cost, in KiB. 256 MiB.
pub const ARGON2_M_COST_KIB: u32 = 256 * 1024;
/// Passes over that memory.
pub const ARGON2_T_COST: u32 = 8;
/// Lanes. One: parallelism helps the attacker at least as much as us, and
/// it makes the cost depend on the machine rather than on the parameters.
pub const ARGON2_P_COST: u32 = 1;

/// The most an honest kit ever asks for, as a multiple of [`Kdf::hostile`].
///
/// The KDF parameters have to sit outside the AEAD — they make the key that
/// checks it — so a doctored envelope can claim any cost it likes and stall
/// or OOM the recovery box before anything is authenticated. Generous on
/// purpose: a real future raise still fits under it.
pub const KDF_COST_CAP: u32 = 8;

/// Words in a generated passphrase. 7776 words is 12.9248 bits each, so ten
/// is 129.2 bits — over the floor with the first word to spare.
pub const DICEWARE_WORDS: usize = 10;

/// The plan's floor: *"passphrase generated (diceware, ≥128 bits)"*.
pub const ENTROPY_FLOOR_BITS: f64 = 128.0;

/// The EFF long list, 7776 words, embedded so a recovery needs no network.
/// Chosen over a short list because 7776 is the largest list where every
/// word is still unambiguous to read off paper and type back.
const WORDLIST: &str = include_str!("wordlist.txt");

lazy_static! {
	static ref WORDS: Vec<&'static str> = WORDLIST
		.lines()
		.map(str::trim)
		.filter(|w| !w.is_empty())
		.collect();
}

/// Bits of entropy in a passphrase of `words` words from the embedded list.
pub fn entropy_bits(words: usize) -> f64 { (WORDS.len() as f64).log2() * words as f64 }

/// The number of words the embedded list actually holds.
pub fn wordlist_len() -> usize { WORDS.len() }

/// **A test knob, and nothing else.** `ARGON2_LIGHT=1` drops every argon2
/// cost this tree pays *when creating* a secret — the escrow kit's KDF
/// ([`Kdf::sealing`]) and auth's password and invite hashes — to the
/// cheapest legal parameters.
///
/// It exists because argon2 at production cost is a second per call, and
/// the integration suites run `super_admin` + `login` on every one of
/// ~25 boxes to get to a test about sockets or routing. Correct in
/// production, pure tax there.
///
/// Two things keep it from becoming a production setting by accident: the
/// only place it is ever set is the test harness (`tests/it/node/mod.rs`),
/// and `tests/it/config_audit.rs` fails if any file under `config/` names
/// it. Read once — a box cannot change its mind about this mid-run.
pub fn argon2_light() -> bool {
	static LIGHT: OnceLock<bool> = OnceLock::new();
	*LIGHT.get_or_init(|| {
		matches!(
			std::env::var("ARGON2_LIGHT").as_deref(),
			Ok("1" | "on" | "true" | "yes")
		)
	})
}

/// The key-derivation parameters, carried inside the object they made.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Kdf {
	/// `"argon2id"`. Anything else is refused rather than guessed at.
	pub algorithm: String,
	/// Argon2's own version number, `0x13` today.
	pub version: u32,
	pub m_cost_kib: u32,
	pub t_cost: u32,
	pub p_cost: u32,
}

impl Default for Kdf {
	fn default() -> Self { Self::hostile() }
}

impl Kdf {
	/// The parameters above, which is what [`escrow_seal`] uses.
	pub fn hostile() -> Self {
		Self {
			algorithm: "argon2id".into(),
			version: 0x13,
			m_cost_kib: ARGON2_M_COST_KIB,
			t_cost: ARGON2_T_COST,
			p_cost: ARGON2_P_COST,
		}
	}

	/// What a *new* kit is sealed with: [`Kdf::hostile`], unless
	/// [`argon2_light`] — the one place the knob may change a shipped
	/// decision, and only ever for a kit made inside a test.
	///
	/// Opening needs no equivalent: the parameters ride inside the object,
	/// so a light kit opens light and a hostile one opens hostile, whatever
	/// the environment says.
	pub fn sealing() -> Self {
		if argon2_light() {
			Self {
				m_cost_kib: 8,
				t_cost: 1,
				..Self::hostile()
			}
		} else {
			Self::hostile()
		}
	}

	/// Refuses parameters no honest kit ever had — *before* any memory is
	/// spent on them. See [`KDF_COST_CAP`].
	pub fn check_cost(&self) -> PoolResult<()> {
		if self.m_cost_kib > ARGON2_M_COST_KIB.saturating_mul(KDF_COST_CAP)
			|| self.t_cost > ARGON2_T_COST.saturating_mul(KDF_COST_CAP)
			|| self.p_cost > ARGON2_P_COST.saturating_mul(KDF_COST_CAP)
		{
			return Err(PoolError::Refused(format!(
				"This kit says opening it takes {self} \u{2014} far more than any kit \
				 we ever sealed. It looks tampered-with; use another copy."
			)));
		}
		Ok(())
	}

	fn derive(&self, passphrase: &str, salt: &[u8]) -> PoolResult<[u8; 32]> {
		self.check_cost()?;
		if self.algorithm != "argon2id" {
			return Err(PoolError::Format(format!(
				"Escrow KDF is '{}'; this build only knows argon2id",
				self.algorithm
			)));
		}
		let version = match self.version {
			0x10 => Version::V0x10,
			0x13 => Version::V0x13,
			found => {
				return Err(PoolError::FromTheFuture {
					what: "escrow argon2 version",
					found,
					understood: 0x13,
				});
			},
		};
		let params = Params::new(self.m_cost_kib, self.t_cost, self.p_cost, Some(32))
			.map_err(|e| PoolError::Format(format!("argon2 parameters: {e}")))?;
		let mut key = [0u8; 32];
		Argon2::new(Algorithm::Argon2id, version, params)
			.hash_password_into(normalize(passphrase).as_bytes(), salt, &mut key)
			.map_err(|_| PoolError::Seal("argon2 refused to derive a key"))?;
		Ok(key)
	}
}

impl fmt::Display for Kdf {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		write!(
			f,
			"{} v{:#x}, m={} KiB, t={}, p={}",
			self.algorithm, self.version, self.m_cost_kib, self.t_cost, self.p_cost
		)
	}
}

/// Raw key bytes. Hex on the wire, redacted in `Debug` — a secret that
/// prints itself into a log the first time somebody derives `Debug` on a
/// struct that holds one is a secret you no longer have.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct SecretBytes(#[serde(with = "hex::serde")] pub Vec<u8>);

impl SecretBytes {
	pub fn as_slice(&self) -> &[u8] { &self.0 }
	pub fn len(&self) -> usize { self.0.len() }
	pub fn is_empty(&self) -> bool { self.0.is_empty() }
}

impl fmt::Debug for SecretBytes {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		write!(f, "<{} secret bytes>", self.0.len())
	}
}

/// The named-secret map.
///
/// A map and not a two-field struct on purpose: `K_SECRET` and the family
/// key are what chapter 2 escrows, but the release and APK signing keys
/// join `keys/` in workstream E and the kit has to rebuild the release lane
/// too. Names are *filenames* — `secret.k`, `family.k`, `release.jks` — so
/// `escrow open --out keys/` reconstitutes the keyring exactly.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq, Eq)]
pub struct Secrets(pub BTreeMap<String, SecretBytes>);

impl Secrets {
	pub fn new() -> Self { Self::default() }

	/// A name is a bare filename. No separators, no `..`: this map is
	/// written back to a folder, and an escrow object is a thing you
	/// receive.
	pub fn check_name(name: &str) -> PoolResult<()> {
		let bad = name.is_empty()
			|| name.len() > 64
			|| name == "."
			|| name == ".."
			|| name.contains('/')
			|| name.contains('\\')
			|| name.contains('\0');
		if bad {
			return Err(PoolError::Format(format!(
				"Secret name '{name}' is not a plain filename"
			)));
		}
		Ok(())
	}

	pub fn insert(&mut self, name: &str, bytes: Vec<u8>) -> PoolResult<()> {
		Self::check_name(name)?;
		self.0.insert(name.into(), SecretBytes(bytes));
		Ok(())
	}

	/// Reads a key file in, naming it after the file.
	pub fn insert_file(&mut self, path: &Path) -> PoolResult<()> {
		let name = path
			.file_name()
			.and_then(|n| n.to_str())
			.ok_or_else(|| PoolError::Format(format!("{path:?} has no usable filename")))?
			.to_string();
		let bytes = fs::read(path).map_err(|e| PoolError::Io(format!("{path:?}: {e}")))?;
		self.insert(&name, bytes)
	}

	pub fn get(&self, name: &str) -> Option<&SecretBytes> { self.0.get(name) }
	pub fn names(&self) -> Vec<String> { self.0.keys().cloned().collect() }
	pub fn len(&self) -> usize { self.0.len() }
	pub fn is_empty(&self) -> bool { self.0.is_empty() }

	/// Writes every secret into `dir` as `dir/<name>`, owner-only. The last
	/// step of a recovery, and the reason names are filenames.
	///
	/// A file already there with the same bytes is left alone; one that
	/// differs is refused ([`Secrets::overwrite_into`] is the override).
	/// Opening an old kit over a live keyring must never quietly replace
	/// `family.k` — everything sealed under the live key dies with it.
	/// All-or-nothing: the conflict check runs before the first byte lands.
	/// And only "not there" passes the guard: a live key this process can't
	/// read is still a live key, not room to write into.
	pub fn write_into(&self, dir: &Path) -> PoolResult<Vec<PathBuf>> {
		for (name, bytes) in &self.0 {
			Self::check_name(name)?;
			let path = dir.join(name);
			let existing = match fs::read(&path) {
				Ok(existing) => Some(existing),
				Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
				Err(e) => return Err(PoolError::Io(format!("{path:?}: {e}"))),
			};
			if let Some(existing) = existing {
				if existing != bytes.0 {
					return Err(PoolError::Refused(format!(
						"{path:?} is already there, with different contents. \
						 Overwriting a live key can lose everything sealed under it \
						 \u{2014} move that file away first, or pass --force if this \
						 kit is the one you trust."
					)));
				}
			}
		}
		self.overwrite_into(dir)
	}

	/// [`Secrets::write_into`] without the guard — the CLI's `--force`. A
	/// file that already matches is still left alone.
	pub fn overwrite_into(&self, dir: &Path) -> PoolResult<Vec<PathBuf>> {
		crate::store::mkdir(dir)?;
		let mut written = vec![];
		for (name, bytes) in &self.0 {
			Self::check_name(name)?;
			let path = dir.join(name);
			// Identical bytes are a quiet no-op — the key is already home.
			if fs::read(&path).ok().as_deref() != Some(bytes.as_slice()) {
				crate::seal::write_key(&path, bytes.as_slice())?;
			}
			written.push(path);
		}
		Ok(written)
	}
}

/// A generated recovery passphrase. Redacted in `Debug`, explicit in
/// `Display` — printing it is a deliberate act.
#[derive(Clone, PartialEq, Eq)]
pub struct Passphrase {
	words: usize,
	text: String,
}

impl Passphrase {
	pub fn as_str(&self) -> &str { &self.text }
	pub fn words(&self) -> usize { self.words }
	pub fn entropy_bits(&self) -> f64 { entropy_bits(self.words) }
}

impl fmt::Display for Passphrase {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str(&self.text) }
}
impl fmt::Debug for Passphrase {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		write!(f, "<passphrase, {} words, redacted>", self.words)
	}
}

/// What actually reaches argon2: trimmed, single-spaced, lowercased.
///
/// A human retyping ten words off a card will add a stray space or a
/// capital. That must not be the thing that loses the estate. The generated
/// form is already normal, so this costs no entropy.
pub fn normalize(passphrase: &str) -> String {
	passphrase
		.split_whitespace()
		.collect::<Vec<_>>()
		.join(" ")
		.to_lowercase()
}

/// [`DICEWARE_WORDS`] words from the embedded list.
pub fn generate_passphrase() -> PoolResult<Passphrase> {
	generate_passphrase_words(DICEWARE_WORDS)
}

/// A generated passphrase of `words` words. Refuses anything under
/// [`ENTROPY_FLOOR_BITS`] — the floor is the point, so it is enforced here
/// rather than left to the caller's discipline.
pub fn generate_passphrase_words(words: usize) -> PoolResult<Passphrase> {
	if entropy_bits(words) < ENTROPY_FLOOR_BITS {
		return Err(PoolError::Format(format!(
			"{words} words from a {}-word list is {:.1} bits; the floor is {ENTROPY_FLOOR_BITS:.0}",
			WORDS.len(),
			entropy_bits(words)
		)));
	}
	let mut rng = rand::rng();
	let text = (0..words)
		.map(|_| WORDS[rng.random_range(0..WORDS.len())])
		.collect::<Vec<_>>()
		.join(" ");
	Ok(Passphrase { words, text })
}

/// The envelope. Plain JSON on purpose: a human who finds this file in ten
/// years can read what it is and what it will cost to open, without a
/// binary and without the passphrase.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Escrow {
	pub format: u32,
	pub created_secs: u64,
	/// The same instant, for the human reading the file.
	pub created: String,
	pub kdf: Kdf,
	#[serde(with = "hex::serde")]
	pub salt: [u8; 32],
	#[serde(with = "hex::serde")]
	pub nonce: [u8; 24],
	/// XChaCha20-Poly1305 over the secrets' JSON.
	#[serde(with = "hex::serde")]
	pub body: Vec<u8>,
	/// Which secrets are inside — the envelope, not the contents. Knowing
	/// that a `family.k` is in here tells an attacker nothing they couldn't
	/// guess, and tells a recovering human everything they need.
	pub names: Vec<String>,
	pub note: String,
}

impl Escrow {
	/// The AEAD's associated data: the format and every KDF parameter. A
	/// tamperer who rewrites `m_cost_kib` down to 8 to make guessing cheap
	/// gets an authentication failure instead.
	fn binding(&self) -> Vec<u8> {
		let mut out = Vec::with_capacity(96);
		out.extend_from_slice(b"talebox-escrow-v1");
		out.extend_from_slice(&self.format.to_le_bytes());
		out.extend_from_slice(self.kdf.algorithm.as_bytes());
		out.extend_from_slice(&self.kdf.version.to_le_bytes());
		out.extend_from_slice(&self.kdf.m_cost_kib.to_le_bytes());
		out.extend_from_slice(&self.kdf.t_cost.to_le_bytes());
		out.extend_from_slice(&self.kdf.p_cost.to_le_bytes());
		out.extend_from_slice(&self.salt);
		out
	}

	/// Whatever the human typed. A wrong passphrase is an error, never a
	/// panic and never a partial answer.
	pub fn open(&self, passphrase: &str) -> PoolResult<Secrets> {
		if self.format > ESCROW_FORMAT {
			return Err(PoolError::FromTheFuture {
				what: "escrow object",
				found: self.format,
				understood: ESCROW_FORMAT,
			});
		}
		let key = self.kdf.derive(passphrase, &self.salt)?;
		let plain = cipher(&key)
			.decrypt(&XNonce::from(self.nonce), Payload {
				msg: &self.body,
				aad: &self.binding(),
			})
			.map_err(|_| PoolError::Seal("Wrong recovery passphrase (or a tampered object)"))?;
		let secrets: Secrets = serde_json::from_slice(&plain)
			.map_err(|e| PoolError::Format(format!("escrow contents: {e}")))?;
		// The name list is the envelope's public label, outside the AEAD —
		// the one thing a tamperer can rewrite without tripping the tag,
		// into "nothing useful in here", say. The contents are the truth; a
		// label that disagrees is an edit.
		if secrets.names() != self.names {
			return Err(PoolError::Refused(
				"This kit's label doesn't match what's inside \u{2014} the envelope was \
				 edited. The keys decrypted fine; use another copy of the kit."
					.into(),
			));
		}
		Ok(secrets)
	}

	pub fn from_json(bytes: &[u8]) -> PoolResult<Self> {
		serde_json::from_slice(bytes)
			.map_err(|e| PoolError::Format(format!("escrow object: {e}")))
	}

	pub fn to_json(&self) -> PoolResult<Vec<u8>> {
		serde_json::to_vec_pretty(self)
			.map_err(|e| PoolError::Format(format!("escrow object: {e}")))
	}

	pub fn read(path: &Path) -> PoolResult<Self> {
		Self::from_json(&fs::read(path).map_err(|e| PoolError::Io(format!("{path:?}: {e}")))?)
	}

	pub fn write(&self, path: &Path) -> PoolResult<()> {
		if let Some(parent) = path.parent() {
			crate::store::mkdir(parent)?;
		}
		crate::store::write_atomic(path, &self.to_json()?)
	}
}

impl fmt::Display for Escrow {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		writeln!(f, "escrow object #0, format {}", self.format)?;
		writeln!(f, "  sealed  {}", self.created)?;
		writeln!(f, "  kdf     {}", self.kdf)?;
		writeln!(f, "  holds   {}", self.names.join(", "))?;
		write!(f, "  note    {}", self.note)
	}
}

/// Seals the secrets under a **generated** passphrase, with the hostile
/// parameters. Returns the envelope and the passphrase — write the second
/// one on paper, now, because nothing else in the system will ever know it.
pub fn escrow_seal(secrets: &Secrets) -> PoolResult<(Escrow, Passphrase)> {
	escrow_seal_with(secrets, &Kdf::sealing(), DICEWARE_WORDS)
}

/// [`escrow_seal`] with explicit parameters and word count. Crate-only:
/// the KDF knob is the passphrase decision one step removed, so nothing
/// outside gets to turn it — callers take [`escrow_seal`].
///
/// Still no supply-your-own-passphrase path: the human-invented passphrase
/// is refused this once, and an API that offered one would be the way that
/// decision quietly stopped being true.
pub(crate) fn escrow_seal_with(
	secrets: &Secrets,
	kdf: &Kdf,
	words: usize,
) -> PoolResult<(Escrow, Passphrase)> {
	if secrets.is_empty() {
		return Err(PoolError::Format("Refusing to escrow nothing".into()));
	}
	for name in secrets.0.keys() {
		Secrets::check_name(name)?;
	}
	let passphrase = generate_passphrase_words(words)?;
	let secs = crate::now_secs();
	let mut escrow = Escrow {
		format: ESCROW_FORMAT,
		created_secs: secs,
		created: crate::exit::stamp(secs),
		kdf: kdf.clone(),
		salt: rand::random(),
		nonce: rand::random(),
		body: vec![],
		names: secrets.names(),
		note: "Talebox recovery kit, object #0. Open it with the recovery \
		       passphrase on the card: `talebox escrow open`. See \
		       docs/talebox_recovery.md."
			.into(),
	};

	let key = escrow.kdf.derive(passphrase.as_str(), &escrow.salt)?;
	let plain = serde_json::to_vec(secrets)
		.map_err(|e| PoolError::Format(format!("escrow contents: {e}")))?;
	escrow.body = cipher(&key)
		.encrypt(&XNonce::from(escrow.nonce), Payload {
			msg: &plain,
			aad: &escrow.binding(),
		})
		.map_err(|_| PoolError::Seal("Escrow encrypt failed"))?;

	Ok((escrow, passphrase))
}

/// The mirror of [`escrow_seal`].
pub fn escrow_open(escrow: &Escrow, passphrase: &str) -> PoolResult<Secrets> {
	escrow.open(passphrase)
}

impl Pool {
	/// Stores the envelope in the pool as an ordinary snapshot.
	///
	/// That is what makes it reachable from a head — GC marks from heads, so
	/// object #0 is never swept — and what makes it land in every export
	/// without the exit hatch knowing it exists.
	pub fn escrow_put(&self, escrow: &Escrow) -> PoolResult<SignedHead> {
		let (head, _) =
			self.snapshot(ESCROW_DATASET, &escrow.to_json()?, &Budget::unlimited())?;
		Ok(head)
	}

	/// The newest escrow object this pool holds, if it has one. Needs the
	/// family key (it is a pool blob like any other) — the copy a recovery
	/// opens is the one at an archive's root, which needs no key at all.
	pub fn escrow_get(&self) -> PoolResult<Option<Escrow>> {
		match self.latest_head(ESCROW_DATASET)? {
			None => Ok(None),
			Some(head) => Ok(Some(Escrow::from_json(&self.restore_head(&head)?)?)),
		}
	}
}
