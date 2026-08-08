use std::sync::{Arc, RwLock};

use common::federation::Tier;
use rand::distr::{Alphanumeric, SampleString};
use serde_json::json;

use super::{
	invite::{InviteKind, InviteSet, NodeGrant},
	node::{JoinRequest, NodeInviteSet},
	stats::DBAuthStats,
	*,
};
use crate::{test_env, user::UserSet, CAP_STATUS_READ, CLAIM_HOME};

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

// ── the `home` claim ─────────────────────────────────────────────────

#[test]
fn home_round_trips_and_absent_is_chapter_two() {
	let (mut db, site_id) = household();

	// Absent: exactly what it was before `home` existed.
	assert_eq!(db.user_home("grandma", Some(site_id)), None);
	assert!(
		!serde_json::to_string(&db).unwrap().contains(CLAIM_HOME),
		"and a DB with no home in it writes no home out"
	);

	db.mod_user("john12", site_id, "grandma", UserSet {
		active: None,
		claims: Some([(CLAIM_HOME.into(), json!("lusab"))].into()),
		pass: None,
	})
	.unwrap();
	assert_eq!(
		db.user_home("grandma", Some(site_id)).as_deref(),
		Some("lusab")
	);

	// Through the DB's own serialization, both ways.
	let text = serde_json::to_string(&db).unwrap();
	let db: DBAuth = serde_json::from_str(&text).unwrap();
	assert_eq!(
		db.user_home("grandma", Some(site_id)).as_deref(),
		Some("lusab"),
		"a home survives a restart"
	);
}

#[test]
fn a_site_wide_home_is_a_default_the_member_overrides() {
	let (mut db, site_id) = household();
	db.mod_site("john12", site_id, site::SiteSet {
		name: "Home".into(),
		hosts: vec![],
		max_age: 60,
		claims: [(CLAIM_HOME.into(), json!("lusab"))].into(),
	})
	.unwrap();
	assert_eq!(
		db.user_home("grandma", Some(site_id)).as_deref(),
		Some("lusab"),
		"the household's default reaches a member with no home of their own"
	);

	db.mod_user("john12", site_id, "grandma", UserSet {
		active: None,
		claims: Some([(CLAIM_HOME.into(), json!("tusaf"))].into()),
		pass: None,
	})
	.unwrap();
	assert_eq!(
		db.user_home("grandma", Some(site_id)).as_deref(),
		Some("tusaf"),
		"and their own wins"
	);
}

#[test]
fn a_home_that_isnt_a_node_name_is_refused_at_the_write() {
	let (mut db, site_id) = household();
	let set = |v: serde_json::Value| UserSet {
		active: None,
		claims: Some([(CLAIM_HOME.into(), v)].into()),
		pass: None,
	};

	for bad in [json!("north"), json!("lusab-babab"), json!(""), json!(7)] {
		assert!(
			db.mod_user("john12", site_id, "grandma", set(bad.clone()))
				.is_err(),
			"'{bad}' is not one proquint"
		);
	}
	assert_eq!(
		db.user_home("grandma", Some(site_id)),
		None,
		"and none of them stuck"
	);

	// A site claim meets the same refusal, and so does an admin's.
	assert!(db
		.mod_site("john12", site_id, site::SiteSet {
			name: "Home".into(),
			hosts: vec![],
			max_age: 60,
			claims: [(CLAIM_HOME.into(), json!("nowhere"))].into(),
		})
		.is_err());
	assert!(db
		.mod_admin(
			"john12",
			"john12",
			serde_json::from_value(json!({
				"active": true,
				"claims": {"home": "nowhere"},
				"sites": [],
				"super": true
			}))
			.unwrap()
		)
		.is_err());
}

// ── node invites: the same plumbing, enrolling a box ─────────────────

fn node_key(n: u8) -> [u8; 32] {
	let mut k = [0u8; 32];
	k[0] = n;
	k[1] = n.wrapping_mul(31).wrapping_add(7);
	k
}

fn node_invite(db: &mut DBAuth, tier: Tier) -> (invite::InviteId, String) {
	let out = db
		.new_node_invite("john12", NodeInviteSet {
			grant: NodeGrant {
				tier,
				household: "south".into(),
				..Default::default()
			},
			max_age: 0,
		})
		.unwrap();
	(out.id, out.secret)
}

#[test]
fn a_node_invite_is_single_use_under_concurrency() {
	let (mut db, _) = household();
	let (id, secret) = node_invite(&mut db, Tier::Blind);
	let db = Arc::new(RwLock::new(db));

	// Every racer presents a *different* node key, so what stops the losers
	// is the burned secret and not a name collision.
	let racers: Vec<_> = (0..8u8)
		.map(|i| {
			let db = db.clone();
			let secret = secret.clone();
			std::thread::spawn(move || {
				db.write()
					.unwrap()
					.redeem_node_invite(JoinRequest {
						id,
						secret,
						node_pk: hex::encode(node_key(i + 1)),
						addrs: vec![],
					})
					.is_ok()
			})
		})
		.collect();

	let won = racers
		.into_iter()
		.map(|r| r.join().unwrap())
		.filter(|won| *won)
		.count();
	assert_eq!(won, 1, "exactly one of eight boxes redeems");

	let db = db.read().unwrap();
	assert!(db.invites.is_empty(), "and the link is gone");
	assert_eq!(db.joins.len(), 1);
}

#[test]
fn a_node_invite_carries_its_tier_to_the_join() {
	let (mut db, _) = household();
	let (id, secret) = node_invite(&mut db, Tier::Blind);

	let join = db
		.redeem_node_invite(JoinRequest {
			id,
			secret,
			node_pk: hex::encode(node_key(9)),
			addrs: vec!["  https://south.example:4000 ".into(), "  ".into()],
		})
		.unwrap();

	assert_eq!(join.grant.tier, Tier::Blind);
	assert_eq!(join.grant.household, "south");
	assert_eq!(
		join.name,
		common::federation::Doc::node_name(&node_key(9)),
		"the box doesn't get to pick its own name"
	);
	assert_eq!(join.addrs, vec!["https://south.example:4000"]);
	assert_eq!(db.get_joins("john12").unwrap().len(), 1);
}

#[test]
fn a_node_invite_needs_a_household_and_a_real_key() {
	let (mut db, _) = household();
	assert!(
		db.new_node_invite("john12", Default::default()).is_err(),
		"`spread` counts households; a box with no house can't be counted \
		 away from another"
	);
	assert!(
		matches!(
			db.new_node_invite("nobody", NodeInviteSet {
				grant: NodeGrant {
					household: "south".into(),
					..Default::default()
				},
				max_age: 0,
			}),
			Err(DbError::AuthError)
		),
		"and an admin who doesn't exist mints nothing"
	);

	let (id, secret) = node_invite(&mut db, Tier::Member);
	assert!(db
		.redeem_node_invite(JoinRequest {
			id,
			secret: secret.clone(),
			node_pk: hex::encode([0u8; 32]),
			addrs: vec![],
		})
		.is_err());
	assert!(db
		.redeem_node_invite(JoinRequest {
			id,
			secret,
			node_pk: "not hex".into(),
			addrs: vec![],
		})
		.is_err());
	assert!(
		db.invites.contains_key(&id),
		"a bounced attempt doesn't burn the link"
	);
}

#[test]
fn a_node_invite_is_not_a_member_invite() {
	let (mut db, site_id) = household();
	let (id, secret) = node_invite(&mut db, Tier::Blind);

	assert!(
		db.redeem_invite(id, &secret, "nina", "nina's pass")
			.is_err(),
		"a box does not enrol by picking a password"
	);
	assert!(db.peek_invite(id, &secret).is_err());
	assert_eq!(
		db.get_invites("john12", site_id).unwrap().total,
		0,
		"and it isn't in the site's list"
	);
	assert_eq!(db.get_node_invites("john12").unwrap().total, 1);

	// The site's own housekeeping doesn't sweep the federation's links away.
	db.prune_invites(get_secs());
	assert!(db.invites.contains_key(&id));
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

/// **A password change is a revocation.** The one a family performs by
/// accident, and the one the help desk performs on purpose — both because
/// something was stolen. `reset_pass` alone leaves every token minted against
/// the old password verifying until its TTL, which is the thief still
/// reading.
#[test]
fn changing_a_password_watermarks_the_user_it_belongs_to() {
	let _guard = test_env::revoked_guard();
	let (mut db, site_id) = household();
	crate::revoke::publish(Default::default());

	// The help desk's surface: a `UserSet` patch with a password in it.
	db.mod_user("john12", site_id, "grandma", UserSet {
		active: None,
		claims: None,
		pass: Some("a new one entirely".into()),
	})
	.unwrap();
	assert!(
		db.revocations().get("grandma").copied().unwrap_or(0) > 0,
		"the old sessions have to stop, or a reset password leaves the thief \
		 connected"
	);
	crate::revoke::refresh();
	assert!(
		crate::revoke::revoked_at("grandma") > 0,
		"and every other slepau has to be able to read it"
	);
	assert!(
		db.login("grandma", "a new one entirely", Some(site_id))
			.is_ok(),
		"the new password still works — revoking tokens is not locking the \
		 member out"
	);

	// A patch that touches no password revokes nobody: promise 13's help desk
	// has to be usable, and 'the admin toggled active and logged the family
	// out' is how it stops being.
	db.new_user("nina", "nina's pass", site_id).unwrap();
	db.mod_user("john12", site_id, "nina", UserSet {
		active: Some(true),
		claims: None,
		pass: None,
	})
	.unwrap();
	assert_eq!(
		db.revocations().get("nina"),
		None,
		"toggling `active` is not a revocation"
	);

	// And the self-service door, which is the same event by another name.
	crate::revoke::publish(Default::default());
	db.reset(
		"grandma",
		"third one",
		Some("a new one entirely"),
		Some(site_id),
	)
	.unwrap();
	assert!(
		db.revocations().get("grandma").copied().unwrap_or(0) > 0,
		"changing your own password ends the sessions that used the old one"
	);

	crate::revoke::publish(Default::default());
}

/// A device key is a **name**, not a grant: it says who wrote something
/// and buys nothing else. What the registry has to get right is the one
/// question every other slepau asks it — whose key is this?
#[test]
fn a_device_enrols_under_whoever_is_holding_the_token() {
	let _guard = test_env::devices_guard();
	let (db, site_id) = household();
	crate::device::publish(Default::default());
	let phone = client::secret::DeviceKey::mint();

	assert!(
		db.enroll_device("grandma", Some(site_id), phone.public())
			.unwrap(),
		"a key nobody has seen is news"
	);
	assert!(
		!db
			.enroll_device("grandma", Some(site_id), phone.public())
			.unwrap(),
		"and the same phone logging in again is a heartbeat, not a second device"
	);
	assert!(
		db.enroll_device("grandma", Some(site_id), "not a key")
			.is_err(),
		"a row nothing could ever verify against only confuses the screen \
		 showing it"
	);
	assert!(db
		.enroll_device("nobody", Some(site_id), phone.public())
		.is_err());

	// Published for every other slepau to read: the whole point is that
	// chunk can attribute a write without asking auth anything.
	assert_eq!(
		crate::device::user_of(phone.public()).as_deref(),
		Some("grandma")
	);
	assert_eq!(crate::device::user_of("a key we never met"), None);

	// A login loop can't grow the record without bound; the oldest keys
	// fall off, and those devices enrol again next time they log in.
	for _ in 0..40 {
		let key = client::secret::DeviceKey::mint();
		db.enroll_device("grandma", Some(site_id), key.public())
			.unwrap();
	}
	let site = db.sites.get(&site_id).unwrap().read().unwrap();
	assert_eq!(
		site.users.get("grandma").unwrap().devices.len(),
		crate::device::DEVICES_MAX
	);
	drop(site);

	crate::device::publish(Default::default());
}

/// **Revoking is what stops a stolen phone signing.** A token's TTL is the
/// revocation latency for reading; without this, a thief's device would
/// keep proving authorship of writes forever, because a key has no TTL at
/// all.
#[test]
fn revoking_a_member_takes_their_devices_with_it() {
	let _revoked = test_env::revoked_guard();
	let _devices = test_env::devices_guard();
	let (db, site_id) = household();
	crate::device::publish(Default::default());
	let phone = client::secret::DeviceKey::mint();
	db.enroll_device("grandma", Some(site_id), phone.public())
		.unwrap();

	db.revoke("john12", "grandma", Some(site_id)).unwrap();
	assert!(db.devices().is_empty());
	assert_eq!(
		crate::device::user_of(phone.public()),
		None,
		"and every other slepau stops attributing writes to it in the same \
		 breath the tokens stop verifying"
	);

	crate::device::publish(Default::default());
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
	assert!(grandma.devices.is_empty());
	assert!(db.invites.is_empty());

	// And a DB with nothing new in it writes nothing new out.
	drop(site);
	let out = serde_json::to_string(&db).unwrap();
	assert!(!out.contains("invites"), "{out}");
	assert!(!out.contains("sessions"), "{out}");
	assert!(!out.contains("revoked_at"), "{out}");
	assert!(!out.contains("devices"), "{out}");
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
