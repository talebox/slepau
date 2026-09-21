//! **Token refresh** — the first customer of the addressed envelope (D7).
//!
//! A mint-request (`client::envelope::MintRequest`) reaches this module
//! two ways, and both get the same answer from the same [`answer`]:
//!
//! - **by pocket**, riding entry-union like any fact — the cabin's path,
//!   where the fresh session rides back sealed to the asking device and
//!   sessions renew because somebody bought groceries;
//! - **at the door**, `POST /auth/refresh` from a device sitting at home
//!   (`ends::refresh`) — a mount or an app that is online all day and
//!   would otherwise walk off a daily cliff for want of a pocket.
//!
//! One minter, one set of refusals, whichever way the request arrived.
//! The token in the device's hand is never what proves the request —
//! the device's key is, and auth only knows that key because a good
//! token once presented it (`ends::user_device`). So an expired token is
//! never enough on its own, and a revoked member's devices are cleared.
//!
//! ## What a mint refuses, in order
//!
//! - **the fence**: a box that lost auth's pen mints nothing — minting is
//!   the pen, and the pen never travels;
//! - **the proof**: the request must verify under the device it names;
//! - **the window**: a request nine days stale expires, not applies;
//! - **the registry**: the device must be enrolled as the claimed user's
//!   (`auth::device`) — and revoking a member clears their devices, so a
//!   revoked member's pocket asks in vain;
//! - **the record**: the member must exist and be active, exactly as at
//!   login.
//!
//! ## What a refreshed token never carries
//!
//! `admin` and `super` are decided by a password at a door, never by a
//! pocket: a refresh mints a plain member session, whatever the requester
//! held before. The admin door costs a login, as it should.

use std::sync::Arc;

use client::envelope::{Envelope, MintRequest};
use common::{
	conf::Conf,
	gossip::Minter,
	utils::{LockRecover, LockedAtomic, get_secs},
};
use log::info;

use crate::{db::DBAuth, ends, revoke, session::Record, user::Role};

/// Auth's answer to a mint-request — registered on the node plane at
/// `serve::build`, asked by `common::gossip::exchange` wherever a request
/// comes off a pocket.
///
/// The record is the boot's ([`Record`]): the minter signs with the same CA
/// the doors verify against, and a test installs its own with the state.
pub struct Refresh {
	pub db: LockedAtomic<DBAuth>,
	pub record: Arc<Record>,
}

impl Minter for Refresh {
	fn mint(&self, request: &MintRequest) -> Result<Envelope, String> {
		answer(&self.db, &self.record, request, "pocket")
	}
}

/// **The one answer to a mint-request**, by pocket or at the door.
///
/// `via` is where the request came from, for the session record an admin
/// reads — `pocket`, or the address that knocked.
pub fn answer(
	db: &LockedAtomic<DBAuth>,
	record: &Record,
	request: &MintRequest,
	via: &str,
) -> Result<Envelope, String> {
	// The pen, before anything: a box that may not write auth's dataset
	// may not mint sessions against it either.
	common::node::fence(Conf::of("auth"))
		.check(true)
		.map_err(|fenced| fenced.to_string())?;
	if !request.verified() {
		return Err("the request doesn't prove itself".into());
	}
	let now = get_secs();
	if !request.fresh_at(now) {
		return Err("the request's freshness window has closed".into());
	}
	match crate::device::user_of(&request.device) {
		Some(owner) if owner == request.user => {},
		Some(owner) => {
			return Err(format!(
				"the device is {owner}'s, and the request claims to be {}'s",
				request.user
			));
		},
		None => {
			return Err(
				"the device isn't enrolled here \u{2014} it enrols at login, and a \
				 revoked member's devices are cleared"
					.into(),
			);
		},
	}
	// `rlock`, not `read`. These two were the last raw guards in auth, and
	// they were the ones that mattered: `std` poisons a lock forever, so one
	// panic under a guard anywhere in this process used to answer *every*
	// later refresh with "auth's DB is poisoned" until somebody restarted the
	// box — while `/login`, reading the same records to mint the same
	// session, recovered and let people in. Two doors, one DB, two answers,
	// and the one nobody sees is the phone in a pocket quietly failing to
	// renew (R1, docs/kurji.md, "Hardening (2026-09-09)"). Refusing heals
	// nothing; it turns a lock flag into an outage. The record's own guard
	// below (`record_session`) has always recovered — this only stops the
	// read from disagreeing with the write.
	let db = db.rlock();
	let user = db
		.users
		.get(&request.user)
		.ok_or("no such member here")?
		.rlock()
		.clone();
	if !user.active {
		return Err("that member is deactivated".into());
	}
	// A plain member session: standing is a password's to say.
	let minted = ends::mint(record, &user, &db.claims, Role::Member, db.max_age)
		.map_err(|why| why.to_string())?;
	if !revoke::accepts(&user.user, &ends::rfc3339(minted.at)) {
		return Err("that member is revoked".into());
	}
	let device = client::secret::device_id(&request.device).unwrap_or_else(|| "?".into());
	db.record_session(&user.user, minted.at, minted.exp, via, &device);
	Conf::of("auth").notify_saved();
	info!(
		"Minted a refresh session for {} ({via}, {}'s window), sealed to device {}.",
		user.user, request.host, device
	);
	Envelope::seal(
		&request.id,
		&request.device,
		"token",
		minted.token.as_bytes(),
		// Carriers may drop it when the request that asked for it would
		// have expired anyway — one window, no second clock.
		request.until_secs,
	)
	.ok_or_else(|| "the device key can't be sealed to".into())
}

/// Registers the minter on the node plane, if this process has one. Called
/// once, from `serve::build`; a solo auth with no plane simply never hears
/// a pocket, and behaves exactly as it did before.
pub fn register(db: LockedAtomic<DBAuth>, record: Arc<Record>) {
	if let Some(plane) = common::node::Plane::current() {
		plane.register_minter(Arc::new(Refresh { db, record }));
	}
}

#[cfg(test)]
mod tests {
	use std::sync::{Arc, RwLock};

	use client::secret::DeviceKey;

	use super::*;
	use crate::user::Role;

	/// One household: john12 the super, grandma a member.
	fn household() -> LockedAtomic<DBAuth> {
		let mut db = DBAuth::default();
		db.new_user("john12", "john12", Role::Super).unwrap();
		db.new_user("grandma", "grandma's pass", Role::Member)
			.unwrap();
		Arc::new(RwLock::new(db))
	}

	#[test]
	fn a_fresh_session_comes_back_sealed_to_the_asking_device() {
		let _devices = crate::test_env::devices_guard();
		let key = DeviceKey::mint();
		crate::device::enroll(key.public(), "grandma");
		let minter = Refresh {
			db: household(),
			record: Arc::new(crate::session::Record::open()),
		};
		let now = common::utils::get_secs();
		let request = MintRequest::new("grandma", "tale.box", &key, now, 3_600);

		let envelope = minter.mint(&request).expect("a session");
		assert_eq!(envelope.id, request.id, "the answer wears the ask's name");
		assert_eq!(envelope.until_secs, request.until_secs);
		let token = String::from_utf8(envelope.unseal(&key).expect("ours to open")).unwrap();
		assert!(token.starts_with("v4.public."), "a real signed session");
		// A refresh never escalates: no admin, no super, whatever the door.
		assert!(!token.contains("admin"));
		// The carrier that brought it opens nothing.
		assert_eq!(envelope.unseal(&DeviceKey::mint()), None);
		// …and the session was recorded, so an admin can revoke it.
		let db = minter.db.rlock();
		assert!(!db.users.get("grandma").unwrap().rlock().sessions.is_empty());
	}

	#[test]
	fn the_minter_refuses_what_the_module_docs_promise_it_refuses() {
		let _devices = crate::test_env::devices_guard();
		let key = DeviceKey::mint();
		crate::device::enroll(key.public(), "grandma");
		let minter = Refresh {
			db: household(),
			record: Arc::new(crate::session::Record::open()),
		};
		let now = common::utils::get_secs();

		// A window that has already closed: expire, not apply.
		let mut stale = MintRequest::new("grandma", "tale.box", &key, now - 9_000, 3_600);
		stale.sig = key.sign(&stale.signing_payload());
		assert!(minter.mint(&stale).unwrap_err().contains("window"));

		// A device that is somebody else's: the registry, not the pocket, says
		// whose it is.
		let johns = DeviceKey::mint();
		crate::device::enroll(johns.public(), "john12");
		let forged = MintRequest::new("grandma", "tale.box", &johns, now, 3_600);
		assert!(minter.mint(&forged).unwrap_err().contains("john12's"));

		// A device nobody enrolled — and enrolment happens at login, so a
		// revoked member's cleared devices land here too.
		let stranger = DeviceKey::mint();
		let unknown = MintRequest::new("grandma", "tale.box", &stranger, now, 3_600);
		assert!(minter.mint(&unknown).unwrap_err().contains("enrolled"));

		// A bent proof is no proof.
		let mut bent = MintRequest::new("grandma", "tale.box", &key, now, 3_600);
		bent.host = "evil.example".into();
		assert!(minter.mint(&bent).unwrap_err().contains("prove"));
	}
}
