//! **Onboarding a screen: a code on the wall, a hand that approves**
//! (`docs/vidni.md` §7.9).
//!
//! A television has a D-pad and no keyboard, so the family's usual road —
//! paste an invite link — is impossible on the one device this is for. The
//! screen shows six characters; a hand types them and signs the approval;
//! the screen collects a session and is an ordinary device from then on.
//!
//! This module is the **pending map**, and nothing else: the two facts a
//! mint draws (the member-visible [`code`] and the private `handle`), the
//! [`PAIR_TTL_MS`] clock they share, the bound that keeps a stranger from
//! filling memory, and the single-use transitions between pending, approved
//! and collected. The signatures, the enrolment and the token are the
//! door's (`crate::ends::pair`), because those need the roster and the
//! record and this module deliberately holds neither.
//!
//! **The clock is injected** ([`Pairing::with_clock`]). A 60 s expiry is
//! the whole safety surface of this door, and a test that proves it by
//! sleeping a minute is a test that is run once; the tests move the clock
//! instead.
//!
//! **Why a code and a handle, not one secret.** The code is read across a
//! room and typed by a person, so it has to be short and unambiguous; that
//! makes it low-entropy and guessable, and a token must never be collectable
//! with a guess. The handle is 256 random bits, stays on the screen and is
//! never drawn; only its holder can collect. The approval binds the pending
//! row to the **screen's own public key**, so a code read off the wall
//! cannot be replayed onto a different device: the device the hand approves
//! is the device whose key the screen minted into the row.

use std::{
	sync::{Arc, RwLock},
	time::{SystemTime, UNIX_EPOCH},
};

use common::utils::LockRecover;

/// **How long a code lives**, milliseconds (§7.9: "60 s from mint to
/// approval"). Long enough for a person to read a television and type six
/// characters on a phone, short enough that a code left on a wall — or
/// photographed from the street — is worthless. The row's whole life,
/// collection included: an approval that arrived at 59 s is not a code a
/// screen may still collect at 61 s.
pub const PAIR_TTL_MS: u64 = 60_000;

/// Six characters, the length a person can hold in their head while walking
/// from the sofa to the phone.
pub const CODE_LEN: usize = 6;

/// **The alphabet a code is drawn from** — consonants only, and no `I`, `O`,
/// `0` or `1`. A television is read from three metres and typed on a phone:
/// `B`/`8`, `G`/`6`, `S`/`5` and `Z`/`2` are the pairs a font makes alike,
/// so the alphabet is the twenty letters that stay apart. No digits at all,
/// which is what makes `0`/`O` and `1`/`I` a rule instead of an omission.
pub const ALPHABET: &[u8] = b"BCDFGHJKLMNPQRSTVWXZ";

/// **The most pending rows this box will hold.** A mint is anonymous, so
/// without a bound a stranger could fill memory with codes nobody will ever
/// approve. The oldest row goes first — the one closest to expiry, and the
/// least likely to be mid-approval.
pub const PENDING_MAX: usize = 32;

/// Where the clock comes from: milliseconds since the epoch. Production is
/// [`now_ms`]; a test hands in a counter it can move.
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

/// Milliseconds since the epoch, the one clock this module reads.
pub fn now_ms() -> u64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map(|d| d.as_millis() as u64)
		.unwrap_or(0)
}

/// A pending row — the whole of what a mint stores.
#[derive(Clone, Debug)]
pub struct Pending {
	/// The six characters the screen draws and the hand types.
	pub code: String,
	/// The private secret the screen polls with. Never drawn, never logged.
	handle: String,
	/// The screen's own public key, hex — the enrolment this approval is
	/// bound to (§7.9's "a stolen code cannot be replayed on another device").
	pub device_pub: String,
	/// A name the screen suggested, if it had one. The hand sees it beside
	/// the code; the box does not name anything with it (a screen's name is
	/// the stage row's, §7.4).
	pub name: String,
	/// When this row stops being usable, ms.
	pub expires: u64,
	/// A session minted by an approval, held here until the screen collects
	/// it. `None` is still pending.
	held: Option<Held>,
}

/// The token an approved row holds for its screen.
#[derive(Clone, Debug)]
pub struct Held {
	pub token: String,
	pub user: String,
	/// The token's own instants, so the collect's cookie can carry the same
	/// `Max-Age` the token does (a cookie that outlived its token is a screen
	/// that thinks it is still signed in).
	pub at: u64,
	pub exp: u64,
}

/// What a mint answers.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Mint {
	pub code: String,
	pub handle: String,
	/// Epoch milliseconds.
	pub expires: u64,
}

/// What a hand may learn about a code before approving it. No handle: a hand
/// needs the key and the name to sign, and nothing else.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Facts {
	pub code: String,
	pub device_pub: String,
	pub name: String,
	/// Epoch milliseconds.
	pub expires: u64,
}

/// What a poll answers.
#[derive(Debug)]
pub enum Poll {
	/// Nothing approved yet — the screen keeps drawing its code.
	Pending,
	/// Collected, once. The row is gone now.
	Ready(Held),
}

/// **The pending map.** One per auth process, in [`AppState`] so a test
/// builds its own clock rather than racing the one the box tells time by.
///
/// [`AppState`]: crate::serve::AppState
pub struct Pairing {
	rows: RwLock<Vec<Pending>>,
	clock: Clock,
}

impl Default for Pairing {
	fn default() -> Self { Self::open() }
}

impl Pairing {
	/// Production: the wall clock.
	pub fn open() -> Self { Self::with_clock(Arc::new(now_ms)) }

	/// The same map with a clock the caller owns.
	pub fn with_clock(clock: Clock) -> Self {
		Self {
			rows: RwLock::new(Vec::new()),
			clock,
		}
	}

	pub fn now(&self) -> u64 { (self.clock)() }

	/// **Draw a code.** Binds it to `device_pub` and evicts the oldest row when
	/// the map is full. The code is unique among the rows the map still holds; a
	/// collision is re-drawn (a six-character draw from twenty letters has room
	/// for a handful of live rows).
	///
	/// **Expired rows are kept until the bound evicts them, not swept on the
	/// next mint.** A hand that types the six characters it read two minutes ago
	/// is owed *that code expired*, and a row dropped the moment the screen drew
	/// its next one can only answer *no such code* — which is the one thing this
	/// door knows to be false. The map is bounded at 32 either way, and
	/// [`collect`](Self::collect) drops its own row as it consumes it.
	pub fn mint(&self, device_pub: &str, name: &str) -> Result<Mint, String> {
		let now = self.now();
		let expires = now.saturating_add(PAIR_TTL_MS);
		let mut rows = self.rows.wlock();
		let mut code = String::new();
		for _ in 0..64 {
			let candidate: String = (0..CODE_LEN)
				.map(|_| ALPHABET[rand::random_range(0..ALPHABET.len())] as char)
				.collect();
			if !rows.iter().any(|row| row.code == candidate) {
				code = candidate;
				break;
			}
		}
		if code.is_empty() {
			return Err("This box has too many codes waiting. Try again in a moment.".into());
		}
		let handle: String = (0..32)
			.map(|_| format!("{:02x}", rand::random::<u8>()))
			.collect();
		while rows.len() >= PENDING_MAX {
			rows.remove(0);
		}
		rows.push(Pending {
			code: code.clone(),
			handle: handle.clone(),
			device_pub: device_pub.to_owned(),
			name: name.to_owned(),
			expires,
			held: None,
		});
		Ok(Mint {
			code,
			handle,
			expires,
		})
	}

	/// **What a hand is approving** — by the code it read off the wall.
	pub fn peek(&self, code: &str) -> Result<Facts, String> {
		let now = self.now();
		let rows = self.rows.rlock();
		let row = find(&rows, code)?;
		if now >= row.expires {
			return Err(expired());
		}
		if row.held.is_some() {
			return Err(
				"That code has already been approved. If the screen is still waiting, \
				 it will show a new one."
					.into(),
			);
		}
		Ok(Facts {
			code: row.code.clone(),
			device_pub: row.device_pub.clone(),
			name: row.name.clone(),
			expires: row.expires,
		})
	}

	/// **Hold an approved session under the code** until the screen collects.
	/// Fails if the row expired or a second hand approved first — the
	/// single-use rule is here, where the transition is one lock.
	pub fn hold(&self, code: &str, held: Held) -> Result<(), String> {
		let now = self.now();
		let mut rows = self.rows.wlock();
		let at = rows
			.iter()
			.position(|row| same_code(&row.code, code))
			.ok_or_else(unknown)?;
		let row = &mut rows[at];
		if now >= row.expires {
			return Err(expired());
		}
		if row.held.is_some() {
			return Err(
				"That code has already been approved. If the screen is still waiting, \
				 it will show a new one."
					.into(),
			);
		}
		row.held = Some(held);
		Ok(())
	}

	/// **The screen's one poll.** `Pending` until an approval lands, then the
	/// held session exactly once; that row is consumed. An **expired** row is
	/// not consumed here: the screen answers it by minting, and the hand that
	/// typed the same six characters a moment later is still owed *expired*
	/// (the row leaves with the bound, [`mint`](Self::mint)).
	pub fn collect(&self, code: &str, handle: &str) -> Result<Poll, String> {
		let now = self.now();
		let mut rows = self.rows.wlock();
		let at = rows
			.iter()
			.position(|row| same_code(&row.code, code) && row.handle == handle)
			.ok_or_else(|| {
				"That pairing isn't on this box. The screen will show a new code.".to_owned()
			})?;
		if now >= rows[at].expires {
			return Err(expired());
		}
		match &rows[at].held {
			Some(held) => {
				let held = held.clone();
				rows.remove(at);
				Ok(Poll::Ready(held))
			},
			None => Ok(Poll::Pending),
		}
	}

	/// How many rows are live right now — the bound's own number, for the
	/// test that proves it.
	pub fn live(&self) -> usize {
		let now = self.now();
		self.rows.rlock().iter().filter(|r| now < r.expires).count()
	}
}

fn find<'a>(rows: &'a [Pending], code: &str) -> Result<&'a Pending, String> {
	rows
		.iter()
		.find(|row| same_code(&row.code, code))
		.ok_or_else(unknown)
}

/// A code typed by a person: upper-cased, and spaces and hyphens dropped, so
/// `"abc def"` is the same six characters a wall shows as `ABC DEF`. Anything
/// else is not a code this box draws.
pub fn normalize(code: &str) -> Option<String> {
	let clean: String = code
		.chars()
		.filter(|c| !c.is_whitespace() && *c != '-')
		.map(|c| c.to_ascii_uppercase())
		.collect();
	(clean.len() == CODE_LEN && clean.bytes().all(|b| ALPHABET.contains(&b)))
		.then_some(clean)
}

fn same_code(drawn: &str, typed: &str) -> bool {
	normalize(typed).as_deref() == Some(drawn)
}

fn unknown() -> String {
	"That code isn't on this box. Check the six characters on the screen.".into()
}

fn expired() -> String { "That code has expired. The screen will show a new one.".into() }

/// **What a hand signs** — one byte-for-byte spelling shared by the box and
/// the page, so the two ends can never drift over a newline. The fields are
/// the row's (`device_pub`, `name`) and the moment the hand pressed
/// (milliseconds since the epoch): a signature over a code's facts cannot be
/// re-used for a different key, a different name, or another minute.
pub fn payload(device_pub: &str, name: &str, at: u64) -> String {
	format!("talebox-pair-v1\n{device_pub}\n{name}\n{at}")
}

#[cfg(test)]
mod tests {
	use std::sync::atomic::{AtomicU64, Ordering};

	use super::*;

	fn at_clock() -> (Pairing, Arc<AtomicU64>) {
		let now = Arc::new(AtomicU64::new(1_700_000_000_000));
		let clock = now.clone();
		(
			Pairing::with_clock(Arc::new(move || clock.load(Ordering::SeqCst))),
			now,
		)
	}

	const KEY: &str = "0000000000000000000000000000000000000000000000000000000000000001";

	#[test]
	fn a_code_is_six_letters_from_the_unambiguous_alphabet() {
		let (pairing, _) = at_clock();
		let minted = pairing.mint(KEY, "the television").unwrap();
		assert_eq!(minted.code.len(), CODE_LEN);
		assert!(
			minted.code.bytes().all(|b| ALPHABET.contains(&b)),
			"{}",
			minted.code
		);
		assert_eq!(minted.handle.len(), 64, "32 random bytes, hex");
		assert_ne!(minted.code, minted.handle);
		assert_eq!(minted.expires, 1_700_000_000_000 + PAIR_TTL_MS);
		// and it is the row's own facts a hand reads
		let facts = pairing.peek(&minted.code).unwrap();
		assert_eq!(facts.device_pub, KEY);
		assert_eq!(facts.name, "the television");
	}

	#[test]
	fn a_person_may_type_it_with_spaces_or_lower_case() {
		let (pairing, _) = at_clock();
		let minted = pairing.mint(KEY, "").unwrap();
		let typed = format!(" {} ", minted.code.to_lowercase());
		assert_eq!(pairing.peek(&typed).unwrap().device_pub, KEY);
		assert!(normalize("bcd-fgh").is_some(), "spaces and hyphens are air");
		assert!(normalize("ABCDE0").is_none(), "no digit can be a code");
		assert!(normalize("ABCDE").is_none(), "five is not six");
		assert!(normalize("ABCDEI").is_none(), "`I` is not in the alphabet");
	}

	#[test]
	fn the_code_expires_at_sixty_seconds() {
		let (pairing, now) = at_clock();
		let minted = pairing.mint(KEY, "").unwrap();
		now.fetch_add(PAIR_TTL_MS - 1, Ordering::SeqCst);
		assert!(pairing.peek(&minted.code).is_ok(), "one millisecond short");
		now.fetch_add(1, Ordering::SeqCst);
		let why = pairing.peek(&minted.code).unwrap_err();
		assert!(why.contains("expired"), "{why}");
	}

	#[test]
	fn a_session_held_before_expiry_cannot_be_collected_after_it() {
		let (pairing, now) = at_clock();
		let minted = pairing.mint(KEY, "").unwrap();
		pairing
			.hold(&minted.code, Held {
				token: "the-token".into(),
				user: "grandma".into(),
				at: 1,
				exp: 2,
			})
			.unwrap();
		now.fetch_add(PAIR_TTL_MS, Ordering::SeqCst);
		let why = pairing.collect(&minted.code, &minted.handle).unwrap_err();
		assert!(why.contains("expired"), "{why}");
		assert_eq!(pairing.live(), 0, "no expired row is a live pairing");
		// The row is still there for the hand that types it late, and the held
		// token is worth nothing now.
		let why = pairing.peek(&minted.code).unwrap_err();
		assert!(why.contains("expired"), "{why}");
	}

	#[test]
	fn the_handle_collects_once_and_only_once() {
		let (pairing, _) = at_clock();
		let minted = pairing.mint(KEY, "").unwrap();
		assert!(matches!(
			pairing.collect(&minted.code, &minted.handle).unwrap(),
			Poll::Pending
		));
		// the wrong handle is not a guessable way in
		assert!(pairing.collect(&minted.code, "not-the-handle").is_err());
		pairing
			.hold(&minted.code, Held {
				token: "the-token".into(),
				user: "grandma".into(),
				at: 1,
				exp: 2,
			})
			.unwrap();
		match pairing.collect(&minted.code, &minted.handle).unwrap() {
			Poll::Ready(held) => assert_eq!(held.token, "the-token"),
			Poll::Pending => panic!("the approval landed"),
		}
		assert!(
			pairing.collect(&minted.code, &minted.handle).is_err(),
			"the row is consumed"
		);
	}

	#[test]
	fn a_code_is_approved_once() {
		let (pairing, _) = at_clock();
		let minted = pairing.mint(KEY, "").unwrap();
		let held = || Held {
			token: "the-token".into(),
			user: "grandma".into(),
			at: 1,
			exp: 2,
		};
		pairing.hold(&minted.code, held()).unwrap();
		let why = pairing.hold(&minted.code, held()).unwrap_err();
		assert!(why.contains("already been approved"), "{why}");
	}

	#[test]
	fn the_pending_map_is_bounded_and_evicts_the_oldest() {
		let (pairing, now) = at_clock();
		let mut codes = Vec::new();
		for _ in 0..PENDING_MAX {
			codes.push(pairing.mint(KEY, "").unwrap().code);
			now.fetch_add(1, Ordering::SeqCst);
		}
		assert_eq!(pairing.live(), PENDING_MAX);
		let newest = pairing.mint(KEY, "").unwrap().code;
		assert_eq!(pairing.live(), PENDING_MAX, "the bound holds");
		assert!(
			pairing.peek(&codes[0]).is_err(),
			"the oldest row was evicted to make room"
		);
		assert!(pairing.peek(&codes[PENDING_MAX - 1]).is_ok());
		assert!(pairing.peek(&newest).is_ok());
	}

	#[test]
	fn a_stranger_cannot_fill_memory_with_expired_codes_either() {
		let (pairing, now) = at_clock();
		for _ in 0..PENDING_MAX {
			pairing.mint(KEY, "").unwrap();
		}
		now.fetch_add(PAIR_TTL_MS, Ordering::SeqCst);
		assert_eq!(pairing.live(), 0, "no expired row is a live pairing");
		pairing.mint(KEY, "").unwrap();
		assert_eq!(pairing.live(), 1, "and the bound still holds");
	}

	#[test]
	fn a_code_typed_after_the_screen_drew_its_next_still_says_expired() {
		let (pairing, now) = at_clock();
		let minted = pairing.mint(KEY, "").unwrap();
		now.fetch_add(PAIR_TTL_MS, Ordering::SeqCst);
		// The screen re-mints at the wall (the second row is the new code)…
		pairing.mint(KEY, "").unwrap();
		// …and the hand that typed the first one is told what happened to it.
		let why = pairing.peek(&minted.code).unwrap_err();
		assert!(why.contains("expired"), "{why}");
	}

	#[test]
	fn the_signed_bytes_name_the_key_the_name_and_the_moment() {
		let one = payload(KEY, "the television", 1_700_000_000_000);
		assert_eq!(
			one,
			"talebox-pair-v1\n0000000000000000000000000000000000000000000000000000000000000001\n\
			 the television\n1700000000000"
		);
		assert_ne!(one, payload(KEY, "another name", 1_700_000_000_000));
		assert_ne!(one, payload(KEY, "the television", 1_700_000_000_001));
	}

	#[test]
	fn an_unknown_code_is_a_sentence_not_an_error_word() {
		let (pairing, _) = at_clock();
		let why = pairing.peek("ZZZZZZ").unwrap_err();
		assert!(why.contains("isn't on this box"), "{why}");
		let why = pairing.collect("ZZZZZZ", "handle").unwrap_err();
		assert!(why.contains("isn't on this box"), "{why}");
	}
}
