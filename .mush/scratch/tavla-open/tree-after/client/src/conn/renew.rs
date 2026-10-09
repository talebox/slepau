//! Renewing at the answering box: the same signed mint-request a pocket
//! carries, asked at the door instead — and the memory that keeps a mount
//! from asking on every connect.
//!
//! **The walk is the dial plan's**: the box the session is standing on is
//! asked first, and a transport failure or a refusal steps to the next
//! target, each box asked once. A family that names a single auth writer
//! refuses at every box but that one by name, so the walk lands there
//! instead of asking a door that may not mint. Every ask is signed for the
//! box it reaches ([`MintRequest::host`]), never for a remembered address.

use std::{path::Path, sync::Arc, time::Duration};

use log::{debug, warn};
use tokio::{sync::mpsc, time::Instant};

use super::{Config, Target, http::post_raw_at};
use crate::{
	envelope::{Envelope, MintRequest},
	journal::{Journal, now_secs},
	secret::{self, DeviceKey},
};

/// The furthest ahead of expiry a token asks for its successor (D7). Two
/// days: wide enough that one Saturday in town renews the whole cabin's
/// week. Shorter sessions ask at half their life — see [`refresh_ahead`].
const REFRESH_AHEAD_SECS: u64 = 2 * 24 * 3600;
/// The freshness window a refresh request rides a pocket under.
pub(super) const REFRESH_WINDOW_SECS: u64 = 7 * 24 * 3600;
/// The answering box's refresh (`/auth/refresh`): where a session renews,
/// with the same signed request a pocket would carry.
const REFRESH_POST: &str = "/auth/refresh";
/// A request asked at the door is answered now, so its window is only as
/// wide as the two clocks might disagree: this much either side.
const REFRESH_SKEW_SECS: u64 = 5 * 60;
/// How long a refused or failed renewal waits before asking again — long
/// enough not to be noise, short enough that a node that comes back
/// mid-morning renews before lunch.
const REFRESH_RETRY: Duration = Duration::from_secs(15 * 60);

/// How far ahead of expiry a session asks for its successor: half its
/// life, at most [`REFRESH_AHEAD_SECS`]. A day-long token asks at noon; a
/// week-long one two days out, as the pocket path always has. A token
/// that doesn't say when it was minted gets the two days.
pub fn refresh_ahead(life: Option<u64>) -> u64 {
	life.map_or(REFRESH_AHEAD_SECS, |life| {
		(life / 2).min(REFRESH_AHEAD_SECS)
	})
}

/// Should this session be asking for a fresh one at `now`? Near its
/// cliff, or past it — an expired token is the most due of all.
pub fn due(token: &str, now: u64) -> bool {
	secret::claims(token)
		.is_some_and(|c| c.exp.saturating_sub(now) < refresh_ahead(c.life()))
}

/// **Asks the answering box for a fresh session, then walks the plan**
/// (D7 without the pocket): `user`'s, signed by this device, answered with
/// an envelope only this device can open. The token in hand isn't sent —
/// the box knows this key from a login, and that is what vouches — so this
/// works exactly as well the morning after a cliff as the evening before
/// it.
///
/// The current target — the box the session is standing on, never a
/// remembered one — answers first. A transport failure or an HTTP refusal
/// steps to the next dial-plan target, each box asked at most once and
/// with a request built for *that* box, so `host` names the door the ask
/// actually reached. A family that names one auth writer refuses elsewhere
/// by name and this walk lands on the writer. `Err` is the last door's
/// reason in a person's words, or the wire's.
pub async fn refresh(
	cfg: &Config,
	key: &DeviceKey,
	user: &str,
) -> Result<String, String> {
	let mut last = None;
	for target in cfg.targets(&[]) {
		match refresh_at(&target, key, user).await {
			Ok(fresh) => return Ok(fresh),
			Err(reason) => last = Some(reason),
		}
	}
	Err(last.unwrap_or_else(|| "There's no box in this family to ask.".into()))
}

/// One ask at one door: the request is signed for this target, so the box
/// that answers is the box the request named. A non-200 is the box's word
/// — the caller decides whether it steps on.
async fn refresh_at(
	target: &Target,
	key: &DeviceKey,
	user: &str,
) -> Result<String, String> {
	let host = target.host.clone();
	let now = now_secs();
	let request = MintRequest::new(
		user,
		&host,
		key,
		now.saturating_sub(REFRESH_SKEW_SECS),
		2 * REFRESH_SKEW_SECS,
	);
	let body = serde_json::to_vec(&request).map_err(|err| err.to_string())?;
	let (status, answer) =
		post_raw_at(target, REFRESH_POST, None, "application/json", &body).await?;
	if status != 200 {
		let reason = answer.trim();
		return Err(if reason.is_empty() {
			format!("{host} wouldn't renew the session ({status})")
		} else {
			reason.to_owned()
		});
	}
	let envelope: Envelope = serde_json::from_str(&answer)
		.map_err(|_| format!("{host} answered with something that isn't a session"))?;
	let plain = envelope
		.unseal(key)
		.ok_or_else(|| format!("{host}'s answer isn't addressed to this device"))?;
	String::from_utf8(plain).map_err(|_| format!("{host}'s session isn't text"))
}

/// What the one token goes by in a data dir. Named here because the
/// renewal below reads it, and a second spelling of "token" would be a
/// second session.
pub const TOKEN_FILE: &str = "token";
/// …and this device's identity key, which is what vouches for a renewal.
pub const DEVICE_KEY_FILE: &str = "device.key";

/// **Asks the door for a fresh session and saves it** — [`refresh`] with
/// the data dir's keys found for you, and the answer written where the
/// next verb will look. No due check: this is for a caller the node has
/// just told its token is done (`crate::media`).
///
/// `Err` is the reason in a person's words, and nothing was written.
pub async fn renew_saved(cfg: &Config, data: &Path) -> Result<String, String> {
	renew_in(
		cfg,
		&secret::FileToken::new(data.join(TOKEN_FILE)),
		&data.join(DEVICE_KEY_FILE),
	)
	.await
}

/// [`renew_saved`] with the token's home and the device key handed in:
/// dacru's family layout keeps the session under
/// `families/<hex root>/token` while the device key stays above it.
async fn renew_in(
	cfg: &Config,
	store: &secret::FileToken,
	device_at: &Path,
) -> Result<String, String> {
	use secret::TokenStore;
	let token = store
		.get()
		.ok_or("there's no session here to renew — sign in first")?;
	let user = secret::claims(&token)
		.map(|c| c.user)
		.filter(|u| !u.is_empty())
		.ok_or("that session doesn't say whose it is")?;
	let key = DeviceKey::open(device_at)
		.map_err(|err| format!("couldn't read this device's key: {err}"))?;
	let fresh = refresh(cfg, &key, &user).await?;
	store
		.set(&fresh)
		.map_err(|err| format!("couldn't save the new session: {err}"))?;
	Ok(fresh)
}

/// **The token to send with, renewed at the door when it's due** — what a
/// mount's session does on its own ([`due`] → [`refresh`]), for the
/// one-shot verbs and the watcher that have no session running.
///
/// `None` means nobody is signed in here. A renewal that doesn't take
/// leaves the old token in hand — the node is the one who gets to judge
/// it, and a send that then fails says so — and hands `(user, why)` to
/// `on_trouble`, which is where a caller puts its one warm line.
///
/// Safe for two processes over one data dir (a mount and a CLI verb, which
/// is the normal case): both may ask, both get a usable session, and the
/// last writer wins. The token file is written whole and renamed
/// ([`secret::FileToken`]), so a reader sees one session or the other and
/// never half of one.
pub async fn keep_fresh_with(
	cfg: &Config,
	data: &Path,
	on_trouble: impl FnOnce(&str, &str),
) -> Option<String> {
	keep_fresh_at(
		cfg,
		&data.join(TOKEN_FILE),
		&data.join(DEVICE_KEY_FILE),
		on_trouble,
	)
	.await
}

/// [`keep_fresh_with`] for a caller whose token and device key don't live
/// under one data dir: dacru's family layout keeps the session under
/// `families/<hex root>/token` while the device key stays above it.
pub async fn keep_fresh_at(
	cfg: &Config,
	token_at: &Path,
	device_at: &Path,
	on_trouble: impl FnOnce(&str, &str),
) -> Option<String> {
	use secret::TokenStore;
	let token = secret::FileToken::new(token_at).get()?;
	if !due(&token, now_secs()) {
		return Some(token);
	}
	match renew_in(cfg, &secret::FileToken::new(token_at), device_at).await {
		Ok(fresh) => Some(fresh),
		Err(why) => {
			let user = secret::claims(&token).map(|c| c.user).unwrap_or_default();
			on_trouble(&user, &why);
			Some(token)
		},
	}
}

/// [`keep_fresh_with`], with the trouble logged rather than said out loud
/// — for a caller with nowhere to say it.
pub async fn keep_fresh(cfg: &Config, data: &Path) -> Option<String> {
	keep_fresh_with(cfg, data, |user, why| {
		warn!("Couldn't renew {user}'s session: {why}")
	})
	.await
}

/// The renewal's memory across sessions: when it last asked, and whether
/// the person has been told it isn't working. One line the first time, a
/// debug line after — a mount that can't renew is news once, not every
/// quarter hour.
#[derive(Default)]
pub(super) struct Renewal {
	asked: Option<Instant>,
	pub(super) told: bool,
	/// An ask is out and its answer hasn't landed yet. Lives across
	/// reconnects with the rest of `Renewal`, so a socket that dies between
	/// the ask and the door's answer doesn't count as a refusal: the reply
	/// channel outlives the session (owned by `run`, not `session`), so the
	/// answer lands in the next session, and a session that finds the ask
	/// still out stays quiet rather than flashing `SignedOut` (CLIENT-4).
	pending: bool,
}

impl Renewal {
	/// Time to ask again? Never sooner than [`REFRESH_RETRY`] after the last try.
	pub(super) fn may_ask(&self) -> bool {
		self.asked.is_none_or(|at| at.elapsed() >= REFRESH_RETRY)
	}
	/// An ask is out and no answer has come back — through this session or
	/// a past one. While it's true a `public` whoami is not yet a signed-out
	/// person: the token that ran out overnight may be renewing right now.
	pub(super) fn awaiting(&self) -> bool { self.pending }
	/// Who asks, for whom. `None` when this session can't: no key to sign
	/// with, or a token that doesn't say whose it is.
	pub(super) fn asker(
		journal: &Journal,
		token: Option<&str>,
	) -> Option<(Arc<DeviceKey>, String)> {
		let key = journal.device_key()?.clone();
		let user = journal
			.me()
			.map(str::to_owned)
			.or_else(|| secret::claims(token?).map(|c| c.user))
			.filter(|u| !u.is_empty())?;
		Some((key, user))
	}
	/// Sends the ask, on a task of its own — a renewal must never hold the
	/// socket. `false` when there's nobody to ask as.
	pub(super) fn ask(
		&mut self,
		cfg: &Config,
		journal: &Journal,
		token: Option<&str>,
		reply: &mpsc::UnboundedSender<Result<String, String>>,
	) -> bool {
		let Some((key, user)) = Self::asker(journal, token) else {
			return false;
		};
		self.asked = Some(Instant::now());
		self.pending = true;
		debug!("Asking {} for a fresh session as {user}.", cfg.target.base);
		let (cfg, reply) = (cfg.clone(), reply.clone());
		tokio::spawn(async move {
			reply.send(refresh(&cfg, &key, &user).await).ok();
		});
		true
	}
	pub(super) fn renewed(&mut self) {
		self.asked = None;
		self.told = false;
		self.pending = false;
	}
	/// The door said no, or never answered. Said once out loud.
	pub(super) fn failed(&mut self, reason: &str, signed_out: bool) {
		self.pending = false;
		let line = if signed_out {
			format!(
				"Signed out — the box wouldn't renew the session: {reason}. Waiting for a login."
			)
		} else {
			format!("Couldn't renew the session ({reason}); trying again later.")
		};
		if self.told {
			debug!("{line}");
		} else {
			self.told = true;
			warn!("{line}");
		}
	}
}
