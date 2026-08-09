//! **Asynchronous token refresh** — the first customer of the addressed
//! envelope (D7).
//!
//! A mint-request rides pockets like any fact
//! (`client::envelope::MintRequest`); this module is what answers it, on
//! the one box entitled to: the holder of auth's pen. The fresh session
//! rides back sealed to the asking device — carriers hold ciphertext they
//! cannot spend — and the cabin's token cliff closes: sessions renew
//! because somebody bought groceries.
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
//! - **the site**: the host must resolve, exactly as it must at login.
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
	utils::{get_secs, LockedAtomic},
};
use log::info;

use crate::{db::DBAuth, ends, revoke};

/// Auth's answer to a mint-request — registered on the node plane at
/// `serve::build`, asked by `common::gossip::exchange` wherever a request
/// comes off a pocket.
pub struct Refresh {
	pub db: LockedAtomic<DBAuth>,
}

impl Minter for Refresh {
	fn mint(&self, request: &MintRequest) -> Result<Envelope, String> {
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
				))
			},
			None => {
				return Err(
					"the device isn't enrolled here \u{2014} it enrols at login, and a \
					 revoked member's devices are cleared"
						.into(),
				)
			},
		}
		let db = self.db.read().map_err(|_| "auth's DB is poisoned")?;
		let (_, site_id) = db.host_to_site_id(&request.host);
		let site_id = site_id.ok_or("no site answers for that host")?;
		let site = db
			.sites
			.get(&site_id)
			.ok_or("no site answers for that host")?
			.read()
			.map_err(|_| "auth's DB is poisoned")?
			.clone();
		let user = site
			.users
			.get(&request.user)
			.ok_or("no such member at that site")?
			.clone();
		if !user.active {
			return Err("that member is deactivated".into());
		}
		// A plain member session: admin and super are a password's to say.
		let minted = ends::mint(&user, Some(&site), false, false, site.max_age);
		if !revoke::accepts(&user.user, &ends::rfc3339(minted.at)) {
			return Err("that member is revoked".into());
		}
		db.record_session(&user.user, Some(site_id), minted.at, minted.exp, "pocket");
		info!(
			"Minted a refresh session for {} via {}'s window, sealed to device {}.",
			user.user,
			request.host,
			client::secret::device_id(&request.device).unwrap_or_else(|| "?".into())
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
}

/// Registers the minter on the node plane, if this process has one. Called
/// once, from `serve::build`; a solo auth with no plane simply never hears
/// a pocket, and behaves exactly as it did before.
pub fn register(db: LockedAtomic<DBAuth>) {
	if let Some(plane) = common::node::Plane::current() {
		plane.register_minter(Arc::new(Refresh { db }));
	}
}

#[cfg(test)]
mod tests {
	use std::sync::{Arc, RwLock};

	use client::secret::DeviceKey;

	use super::*;
	use crate::db::site::SiteSet;

	/// One household, one site answering any host, grandma on it.
	fn household() -> LockedAtomic<DBAuth> {
		let mut db = DBAuth::default();
		db.new_admin("john12", "john12").unwrap();
		let site_id = db.new_site("john12").unwrap();
		db.mod_site("john12", site_id, SiteSet {
			name: "Default Site".into(),
			hosts: vec!["any".into()],
			max_age: 60 * 60 * 24,
			claims: Default::default(),
		})
		.unwrap();
		db.new_user("grandma", "grandma's pass", site_id).unwrap();
		Arc::new(RwLock::new(db))
	}

	#[test]
	fn a_fresh_session_comes_back_sealed_to_the_asking_device() {
		let _devices = crate::test_env::devices_guard();
		let key = DeviceKey::mint();
		crate::device::enroll(key.public(), "grandma");
		let minter = Refresh { db: household() };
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
		let db = minter.db.read().unwrap();
		let (_, site_id) = db.host_to_site_id("tale.box");
		let site = db.sites.get(&site_id.unwrap()).unwrap().read().unwrap();
		assert!(!site.users.get("grandma").unwrap().sessions.is_empty());
	}

	#[test]
	fn the_minter_refuses_what_the_module_docs_promise_it_refuses() {
		let _devices = crate::test_env::devices_guard();
		let key = DeviceKey::mint();
		crate::device::enroll(key.public(), "grandma");
		let minter = Refresh { db: household() };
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
