use std::sync::{Arc, RwLock};

use rand::distr::{Alphanumeric, SampleString};
use serde_json::json;

use super::{
	invite::{InviteKind, InviteSet},
	stats::DBAuthStats,
	*,
};
use crate::{test_env, CAP_STATUS_READ};

#[test]
fn users() {
	let mut db = DBAuth::default();
	db.new_admin("john12", "john12").unwrap();
	let site_id = db.new_site("john12").unwrap();

	assert!(
		db.new_user("Nana3", "1234", site_id).is_err(),
		"Username characters invalid, only lowercase"
	);
	assert_eq!(
		db.new_user("isa", "123445", site_id),
		Ok(()),
		"Username characters valid, should succeed!"
	);
	assert!(
		db.new_user("Nana&", "1234", site_id).is_err(),
		"Username characters invalid, no special"
	);
	assert!(
		db.new_user(":nana", "1234", site_id).is_err(),
		"Username characters invalid, no special"
	);
	assert!(
		db.new_user("assphalt", "1234", site_id).is_err(),
		"No bad words"
	);
	assert!(
		db.new_user("tits_44", "1234", site_id).is_err(),
		"No bad words"
	);

	assert!(
		db.new_user("na", "1234", site_id).is_err(),
		"Username >= 3 in size"
	);
	assert!(
		db.new_user("nan", "12", site_id).is_err(),
		"Password >= 6 in size"
	);
	assert!(
		db.new_user(
			"nan",
			&Alphanumeric.sample_string(&mut rand::rng(), 70),
			site_id
		)
		.is_err(),
		"Password <= 64 in size"
	);
	assert!(db.new_user("nina", "nina's pass", site_id).is_ok());

	assert!(
		db.login("nina", "wrong_pass", Some(site_id)).is_err(),
		"Password is wrong"
	);
	assert!(
		db.login("nana", "wrong_pass", Some(site_id)).is_err(),
		"User nana doesn't exist"
	);

	assert!(
		db.login("nina", "nina's pass", Some(site_id)).is_ok(),
		"Login success"
	);
}

#[test]
fn visibility() {
	let mut db = DBAuth::default();
	// First admin is always super
	db.new_admin("john_s", "john_s").unwrap();
	db.new_admin("john123", "john123").unwrap();
	let site_id = db.new_site("john123").unwrap();
	db.new_user("nico", "nicopass", site_id).unwrap();

	assert_eq!(DBAuthStats::from(&db), DBAuthStats {
		sites: 1,
		hosts: 0,
		admins: 2,
		users: 1,
		invites: 0,
		sessions: 0,
		revoked: 0,
	});
}

#[test]
fn mod_site_unknown_site() {
	let mut db = DBAuth::default();
	db.new_admin("john_s", "john_s").unwrap();
	db.new_admin("john", "john123").unwrap();

	let site_set = || -> site::SiteSet {
		serde_json::from_value(json!({
			"name": "Site",
			"hosts": [],
			"max_age": 10,
			"claims": {}
		}))
		.unwrap()
	};

	let unknown = SiteId::default();

	// A non-super without access gets AuthError (access is checked first)
	assert!(matches!(
		db.mod_site("john", unknown, site_set()),
		Err(DbError::AuthError)
	));

	// A super editing a nonexistent site gets NotFound, not a panic
	assert_eq!(
		db.mod_site("john_s", unknown, site_set()),
		Err(DbError::NotFound),
		"Editing a nonexistent site returns NotFound instead of panicking"
	);

	// And the DB is still usable afterwards
	assert!(db.new_site("john_s").is_ok());
}

#[test]
fn get_users_unknown_site() {
	let mut db = DBAuth::default();
	db.new_admin("john_s", "john_s").unwrap();

	assert!(
		matches!(
			db.get_users("john_s", SiteId::default(), None, None),
			Err(DbError::NotFound)
		),
		"Getting users of a nonexistent site returns NotFound"
	);
}

/// An admin, a site they own, and a member already in it.
fn household() -> (DBAuth, SiteId) {
	let mut db = DBAuth::default();
	db.new_admin("john12", "john12").unwrap();
	let site_id = db.new_site("john12").unwrap();
	db.new_user("grandma", "grandma's pass", site_id).unwrap();
	(db, site_id)
}

fn invite(db: &mut DBAuth, site_id: SiteId, v: InviteSet) -> (invite::InviteId, String) {
	let out = db.new_invite("john12", site_id, v).unwrap();
	(out.id, out.secret)
}

#[test]
fn invite_creates_a_member_the_admin_never_had_a_password_for() {
	let (mut db, site_id) = household();
	let (id, secret) = invite(&mut db, site_id, InviteSet {
		user: "nina".into(),
		claims: [("caps".into(), json!([CAP_STATUS_READ]))].into(),
		..Default::default()
	});

	// The peek is what the landing page shows before asking for a password.
	let peek = db.peek_invite(id, &secret).unwrap();
	assert_eq!(peek.user, "nina");
	assert_eq!(peek.kind, InviteKind::Enroll);
	assert!(
		db.peek_invite(id, "not-the-secret").is_err(),
		"and it costs the secret to read"
	);

	assert!(
		db.redeem_invite(id, &secret, "", "12").is_err(),
		"REGEX_PASSWORD still applies to the password the invitee picks"
	);
	assert!(
		db.invites.contains_key(&id),
		"and a bounced attempt doesn't burn the link"
	);

	// The invitee's own choice of name loses to the one the admin picked.
	let (user, site, _) = db
		.redeem_invite(id, &secret, "someoneelse", "nina's pass")
		.unwrap();
	assert_eq!(user.user, "nina");
	assert_eq!(site.id, site_id);
	assert_eq!(user.claims.get("caps"), Some(&json!([CAP_STATUS_READ])));

	assert!(
		db.login("nina", "nina's pass", Some(site_id)).is_ok(),
		"and the member can log in with the password only they know"
	);
}

#[test]
fn invite_lets_the_invitee_pick_a_name() {
	let (mut db, site_id) = household();
	let (id, secret) = invite(&mut db, site_id, Default::default());

	assert!(db.peek_invite(id, &secret).unwrap().user.is_empty());
	assert!(
		db.redeem_invite(id, &secret, "grandma", "whatever pass")
			.is_err(),
		"a taken name is still taken"
	);

	let (user, _, _) = db
		.redeem_invite(id, &secret, "nina", "nina's pass")
		.unwrap();
	assert_eq!(user.user, "nina");
}

#[test]
fn invite_redeems_once_and_only_once() {
	let (mut db, site_id) = household();
	let (id, secret) = invite(&mut db, site_id, Default::default());

	assert!(db.redeem_invite(id, &secret, "nina", "nina's pass").is_ok());
	assert!(
		db.redeem_invite(id, &secret, "nico", "nico's pass")
			.is_err(),
		"the link is burned"
	);
	assert!(db.invites.is_empty());
}

#[test]
fn invite_is_single_use_under_concurrency() {
	let (mut db, site_id) = household();
	let (id, secret) = invite(&mut db, site_id, Default::default());
	let db = Arc::new(RwLock::new(db));

	// Every racer asks for a *different* username, so what stops the
	// losers is the burned invite and not a name collision.
	let racers: Vec<_> = (0..8)
		.map(|i| {
			let db = db.clone();
			let secret = secret.clone();
			std::thread::spawn(move || {
				db.write()
					.unwrap()
					.redeem_invite(id, &secret, &format!("nina{i}"), "nina's pass")
					.is_ok()
			})
		})
		.collect();

	let won = racers
		.into_iter()
		.map(|r| r.join().unwrap())
		.filter(|won| *won)
		.count();
	assert_eq!(won, 1, "exactly one of eight racers redeems");

	let db = db.read().unwrap();
	assert!(db.invites.is_empty());
	assert_eq!(
		DBAuthStats::from(&*db).users,
		2,
		"grandma plus exactly one new member"
	);
}

#[test]
fn expired_invite_is_refused() {
	let (mut db, site_id) = household();
	let (id, secret) = invite(&mut db, site_id, InviteSet {
		max_age: 60,
		..Default::default()
	});

	// Wind it back rather than sleeping.
	db.invites.get_mut(&id).unwrap().expires = get_secs() - 1;

	assert!(db.peek_invite(id, &secret).is_err());
	assert!(db
		.redeem_invite(id, &secret, "nina", "nina's pass")
		.is_err());

	db.prune_invites(get_secs());
	assert!(db.invites.is_empty(), "and it stops taking up room");
}

#[test]
fn invite_max_age_is_capped() {
	let (mut db, site_id) = household();

	let default = db
		.new_invite("john12", site_id, Default::default())
		.unwrap();
	assert!(default.expires <= get_secs() + invite::INVITE_DEFAULT_AGE);

	let forever = db
		.new_invite("john12", site_id, InviteSet {
			max_age: 60 * 60 * 24 * 365,
			..Default::default()
		})
		.unwrap();
	assert!(
		forever.expires <= get_secs() + invite::INVITE_MAX_AGE,
		"no admin mints a link that lives a year"
	);
}

#[test]
fn reset_invite_resets_without_the_admin_learning_the_password() {
	let (mut db, site_id) = household();

	assert!(
		db.new_invite("john12", site_id, InviteSet {
			user: "nobody".into(),
			kind: InviteKind::Reset,
			..Default::default()
		})
		.is_err(),
		"a reset link has to name someone who exists"
	);

	let (id, secret) = invite(&mut db, site_id, InviteSet {
		user: "grandma".into(),
		kind: InviteKind::Reset,
		..Default::default()
	});

	let (user, _, _) = db.redeem_invite(id, &secret, "", "a new pass").unwrap();
	assert_eq!(user.user, "grandma");
	assert!(db.login("grandma", "a new pass", Some(site_id)).is_ok());
	assert!(
		db.login("grandma", "grandma's pass", Some(site_id))
			.is_err(),
		"the old one is gone"
	);
}

#[test]
fn only_an_admin_of_the_site_mints_invites() {
	let (mut db, site_id) = household();
	db.new_admin("nosy12", "nosy12").unwrap();

	assert!(matches!(
		db.new_invite("nosy12", site_id, Default::default()),
		Err(DbError::AuthError)
	));
	assert!(matches!(
		db.get_invites("nosy12", site_id),
		Err(DbError::AuthError)
	));
}

#[test]
fn service_account_is_a_user_with_caps() {
	let (mut db, site_id) = household();
	db.new_service(
		"john12",
		site_id,
		"screen",
		"screen's pass",
		[CAP_STATUS_READ.into()].into(),
	)
	.unwrap();

	let (user, _, is_admin, is_super, _) =
		db.login("screen", "screen's pass", Some(site_id)).unwrap();
	assert!(!is_admin && !is_super, "it is nobody special");
	assert_eq!(
		user.claims.get("caps"),
		Some(&json!([CAP_STATUS_READ])),
		"it just carries a capability, in the same claims map everyone has"
	);
}

#[test]
fn revoke_watermarks_the_user() {
	let _guard = test_env::revoked_guard();
	let (mut db, site_id) = household();
	db.new_admin("nosy12", "nosy12").unwrap();

	assert!(db.revocations().is_empty());
	assert!(
		matches!(
			db.revoke("nosy12", "grandma", Some(site_id)),
			Err(DbError::NotFound)
		),
		"an admin who doesn't own the site can't revoke in it"
	);
	assert!(
		matches!(db.revoke("nosy12", "john12", None), Err(DbError::AuthError)),
		"and only a super revokes an admin"
	);

	db.revoke("john12", "grandma", Some(site_id)).unwrap();
	let watermark = db.revocations();
	assert!(watermark.get("grandma").copied().unwrap_or(0) > 0);
	assert_eq!(watermark.len(), 1);

	// Published for every other slepau to read.
	crate::revoke::refresh();
	assert_eq!(crate::revoke::revoked_at("grandma"), watermark["grandma"]);

	// Leave the shared file the way we found it.
	crate::revoke::publish(Default::default());
}

#[test]
fn sessions_are_only_the_tokens_that_still_verify() {
	let (db, site_id) = household();
	let now = get_secs();

	db.record_session("grandma", Some(site_id), now, now + 60, "1.2.3.4");
	db.record_session("grandma", Some(site_id), now, now - 1, "5.6.7.8");

	let site = db.sites.get(&site_id).unwrap().read().unwrap();
	let grandma = site.users.get("grandma").unwrap();
	let live = grandma.sessions_live(now);
	assert_eq!(live.len(), 1, "the expired one is gone");
	assert_eq!(live[0].ip, "1.2.3.4");

	// And a login loop can't grow the record without bound.
	drop(site);
	for _ in 0..40 {
		db.record_session("grandma", Some(site_id), now, now + 60, "1.2.3.4");
	}
	let site = db.sites.get(&site_id).unwrap().read().unwrap();
	assert_eq!(
		site.users.get("grandma").unwrap().sessions.len(),
		crate::user::SESSIONS_MAX
	);
}

#[test]
fn old_db_records_still_deserialize() {
	// Exactly the shape written before invites, sessions and watermarks.
	let site_id = SiteId::default();
	let old = json!({
		"sites": [{
			"id": site_id.to_quint(),
			"name": "Default Site",
			"max_age": 86400,
			"allow_admin": false,
			"claims": {},
			"users": {
				"grandma": {
					"user": "grandma",
					"pass": "$argon2id$v=19$m=1,t=1,p=1$c29tZXNhbHQ$hash",
					"active": true,
					"claims": {}
				}
			}
		}],
		"hosts": [],
		"admins": []
	});

	let db: DBAuth = serde_json::from_value(old).unwrap();
	let site = db.sites.get(&site_id).unwrap().read().unwrap();
	let grandma = site.users.get("grandma").unwrap();

	assert_eq!(grandma.revoked_at, 0);
	assert!(grandma.sessions.is_empty());
	assert!(db.invites.is_empty());

	// And a DB with nothing new in it writes nothing new out.
	drop(site);
	let out = serde_json::to_string(&db).unwrap();
	assert!(!out.contains("invites"), "{out}");
	assert!(!out.contains("sessions"), "{out}");
	assert!(!out.contains("revoked_at"), "{out}");
}

#[test]
fn modify() {
	let mut db = DBAuth::default();
	// First admin is always super
	db.new_admin("john_s", "john_s").unwrap();
	db.new_admin("john_123", "john_123").unwrap();

	// Can supers do this?
	{
		assert!(
			db.mod_admin(
				"john_s",
				"john_s",
				serde_json::from_value(json! ({
					"active": true,
					"claims": {"test":"yes"},
					"sites": [],
					"super": true
				}))
				.unwrap()
			)
			.is_ok(),
			"Can indeed edit themselves"
		);

		assert!(
			db.mod_admin(
				"john_s",
				"john_123",
				serde_json::from_value(json! ({
					"active": false,
					"claims": {},
					"sites": [],
					"super": true
				}))
				.unwrap()
			)
			.is_ok(),
			"Can modify other's active and super"
		);
		assert!(
			db.mod_admin(
				"john_s",
				"john_123",
				serde_json::from_value(json! ({
					"active": true,
					"claims": {},
					"sites": [],
					"super": false
				}))
				.unwrap()
			)
			.is_ok(),
			"Can modify other's active and super"
		);

		assert!(
			db.mod_admin(
				"john_s",
				"john_s",
				serde_json::from_value(json! ({
					"active": false,
					"claims": {},
					"sites": [],
					"super": true
				}))
				.unwrap()
			)
			.is_err(),
			"Cannot remove their own active status"
		);

		assert!(
			db.mod_admin(
				"john_s",
				"john_s",
				serde_json::from_value(json! ({
					"active": true,
					"claims": {},
					"sites": [],
					"super": false
				}))
				.unwrap()
			)
			.is_err(),
			"Cannot remove their own super status"
		);
	}
}
