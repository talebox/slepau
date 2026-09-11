use std::sync::{Arc, RwLock};

use common::{federation::Tier, utils::LockRecover};
use rand::distr::{Alphanumeric, SampleString};
use serde_json::json;

use super::{
	invite::{InviteKind, InviteSet, NodeGrant},
	node::{JoinRequest, NodeInviteSet},
	stats::DBAuthStats,
	*,
};
use crate::{
	CAP_STATUS_READ, CLAIM_HOME, test_env,
	user::{Push, UserSet},
};

#[test]
fn users() {
	let mut db = DBAuth::default();

	assert!(
		db.new_user("Nana3", "1234", Role::Member).is_err(),
		"Username characters invalid, only lowercase"
	);
	assert_eq!(
		db.new_user("isa", "123445", Role::Member),
		Ok(()),
		"Username characters valid, should succeed!"
	);
	assert!(
		db.new_user("Nana&", "1234", Role::Member).is_err(),
		"Username characters invalid, no special"
	);
	assert!(
		db.new_user(":nana", "1234", Role::Member).is_err(),
		"Username characters invalid, no special"
	);
	assert!(
		db.new_user("assphalt", "1234", Role::Member).is_err(),
		"No bad words"
	);
	assert!(
		db.new_user("tits_44", "1234", Role::Member).is_err(),
		"No bad words"
	);

	assert!(
		db.new_user("na", "1234", Role::Member).is_err(),
		"Username >= 3 in size"
	);
	assert!(
		db.new_user("nan", "12", Role::Member).is_err(),
		"Password >= 6 in size"
	);
	assert!(
		db.new_user(
			"nan",
			&Alphanumeric.sample_string(&mut rand::rng(), 70),
			Role::Member
		)
		.is_err(),
		"Password <= 64 in size"
	);
	assert!(db.new_user("nina", "nina's pass", Role::Member).is_ok());
	assert!(
		db.new_user("nina", "other pass", Role::Member).is_err(),
		"One map makes the name unique"
	);

	assert!(db.login("nina", "wrong_pass").is_err(), "Password is wrong");
	assert!(
		db.login("nana", "wrong_pass").is_err(),
		"User nana doesn't exist"
	);

	assert!(db.login("nina", "nina's pass").is_ok(), "Login success");
}

#[test]
fn visibility() {
	let mut db = DBAuth::default();
	db.new_user("john_s", "john_s", Role::Super).unwrap();
	db.new_user("john123", "john123", Role::Admin).unwrap();
	db.new_user("nico", "nicopass", Role::Member).unwrap();

	assert_eq!(DBAuthStats::from(&db), DBAuthStats {
		users: 3,
		admins: 2,
		invites: 0,
		sessions: 0,
		revoked: 0,
	});
	assert_eq!(db.people(), 3, "an admin is a person, and always was");
	// The family strip draws the same humans the count counts — the row and
	// the number must never disagree about who lives here.
	let people = db.people_list();
	assert_eq!(people.len(), db.people());
	assert_eq!(
		people.iter().map(|p| p.user.as_str()).collect::<Vec<_>>(),
		["john123", "john_s", "nico"],
		"named, in the map's own order"
	);
	assert!(
		people.iter().all(|p| p.photo.is_none()),
		"nobody has set a face yet, and that is the normal state"
	);
}

/// A super, and a member already in the house.
fn household() -> DBAuth {
	let mut db = DBAuth::default();
	db.new_user("john12", "john12", Role::Super).unwrap();
	db.new_user("grandma", "grandma's pass", Role::Member)
		.unwrap();
	db
}

fn invite(db: &mut DBAuth, v: InviteSet) -> (invite::InviteId, String) {
	let out = db.new_invite("john12", v).unwrap();
	(out.id, out.secret)
}

#[test]
fn invite_creates_a_member_the_admin_never_had_a_password_for() {
	let mut db = household();
	let (id, secret) = invite(&mut db, InviteSet {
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
	let (user, _) = db
		.redeem_invite(id, &secret, "someoneelse", "nina's pass")
		.unwrap();
	assert_eq!(user.user, "nina");
	assert_eq!(user.role, Role::Member, "an invite mints a member");
	assert_eq!(user.claims.get("caps"), Some(&json!([CAP_STATUS_READ])));

	assert!(
		db.login("nina", "nina's pass").is_ok(),
		"and the member can log in with the password only they know"
	);
}

#[test]
fn invite_lets_the_invitee_pick_a_name() {
	let mut db = household();
	let (id, secret) = invite(&mut db, Default::default());

	assert!(db.peek_invite(id, &secret).unwrap().user.is_empty());
	assert!(
		db.redeem_invite(id, &secret, "grandma", "whatever pass")
			.is_err(),
		"a taken name is still taken"
	);

	let (user, _) = db
		.redeem_invite(id, &secret, "nina", "nina's pass")
		.unwrap();
	assert_eq!(user.user, "nina");
}

#[test]
fn invite_redeems_once_and_only_once() {
	let mut db = household();
	let (id, secret) = invite(&mut db, Default::default());

	assert!(db.redeem_invite(id, &secret, "nina", "nina's pass").is_ok());
	assert!(
		db.redeem_invite(id, &secret, "nico", "nico's pass")
			.is_err(),
		"the link already named nina, and a register doesn't hand the name back"
	);
	assert_eq!(
		db.invites[&id].claim.as_ref().map(|c| c.by.as_str()),
		Some("nina"),
		"claimed, not burned"
	);
	// The same person redeeming the same link again is idempotent: one
	// member, a fresh password.
	assert!(
		db.redeem_invite(id, &secret, "nina", "nina's new pass")
			.is_ok()
	);
	assert!(db.login("nina", "nina's new pass").is_ok());
	assert!(db.login("nina", "nina's pass").is_err());
	assert_eq!(db.users.len(), 3, "still exactly one nina");
}

#[test]
fn invite_is_single_use_under_concurrency() {
	let mut db = household();
	let (id, secret) = invite(&mut db, Default::default());
	let db = Arc::new(RwLock::new(db));

	// Every racer asks for a *different* username, so what stops the
	// losers is the first claim and not a name collision.
	let racers: Vec<_> = (0..8)
		.map(|i| {
			let db = db.clone();
			let secret = secret.clone();
			std::thread::spawn(move || {
				db.wlock()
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
	assert_eq!(won, 1, "exactly one of eight racers names the link");

	let db = db.rlock();
	assert!(
		db.invites[&id].claim.is_some(),
		"the link is claimed, not burned"
	);
	assert_eq!(
		DBAuthStats::from(&*db).users,
		3,
		"the household plus exactly one new member"
	);
}

#[test]
fn expired_invite_is_refused() {
	let mut db = household();
	let (id, secret) = invite(&mut db, InviteSet {
		max_age: 60,
		..Default::default()
	});

	// Wind it back rather than sleeping.
	db.invites.get_mut(&id).unwrap().expires = get_secs() - 1;

	assert!(db.peek_invite(id, &secret).is_err());
	assert!(
		db.redeem_invite(id, &secret, "nina", "nina's pass")
			.is_err()
	);

	db.prune_invites(get_secs());
	assert!(db.invites.is_empty(), "and it stops taking up room");
}

#[test]
fn invite_max_age_is_capped() {
	let mut db = household();

	let default = db.new_invite("john12", Default::default()).unwrap();
	assert!(default.expires <= get_secs() + invite::INVITE_DEFAULT_AGE);

	let forever = db
		.new_invite("john12", InviteSet {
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
	let mut db = household();

	assert!(
		db.new_invite("john12", InviteSet {
			user: "nobody".into(),
			kind: InviteKind::Reset,
			..Default::default()
		})
		.is_err(),
		"a reset link has to name someone who exists"
	);

	let (id, secret) = invite(&mut db, InviteSet {
		user: "grandma".into(),
		kind: InviteKind::Reset,
		..Default::default()
	});

	let (user, _) = db.redeem_invite(id, &secret, "", "a new pass").unwrap();
	assert_eq!(user.user, "grandma");
	assert!(db.login("grandma", "a new pass").is_ok());
	assert!(
		db.login("grandma", "grandma's pass").is_err(),
		"the old one is gone"
	);
}

#[test]
fn only_an_admin_mints_invites() {
	let mut db = household();

	assert!(matches!(
		db.new_invite("grandma", Default::default()),
		Err(DbError::AuthError)
	));
	assert!(matches!(db.get_invites("grandma"), Err(DbError::AuthError)));
	assert!(
		matches!(
			db.new_invite("nobody", Default::default()),
			Err(DbError::AuthError)
		),
		"and neither does somebody who doesn't exist"
	);
}

// ── roles: promotion is a field flip, demotion is a revocation ────────

#[test]
fn promotion_is_a_field_flip_and_only_a_supers() {
	let _guard = test_env::revoked_guard();
	// A revocation republishes the device registry too, so this holds both
	// files' guards — always in this order.
	let _devices = test_env::devices_guard();
	let mut db = household();
	crate::revoke::publish(Default::default());
	db.new_user("bob", "bob's pass", Role::Admin).unwrap();

	assert!(
		db.mod_user("bob", "grandma", UserSet {
			role: Some(Role::Admin),
			..Default::default()
		})
		.is_err(),
		"an admin doesn't hand out roles"
	);
	db.mod_user("john12", "grandma", UserSet {
		role: Some(Role::Admin),
		..Default::default()
	})
	.unwrap();
	assert_eq!(
		db.users.get("grandma").unwrap().rlock().role,
		Role::Admin,
		"no record moved, no second password"
	);
	assert_eq!(
		db.revocations().get("grandma"),
		None,
		"a promotion may simply wait for the next login"
	);
	assert!(
		db.login("grandma", "grandma's pass").is_ok(),
		"same password: they were always one person"
	);

	// The way back down ends the sessions that carried the old standing.
	db.mod_user("john12", "grandma", UserSet {
		role: Some(Role::Member),
		..Default::default()
	})
	.unwrap();
	assert!(
		db.revocations().get("grandma").copied().unwrap_or(0) > 0,
		"the role rides the token, so the token dies with the standing"
	);

	crate::revoke::publish(Default::default());
}

#[test]
fn an_admin_manages_members_and_only_a_super_touches_admins() {
	// Deactivating and revoking below publish the process-wide watermark
	// and device files, which other tests log in under.
	let _guard = test_env::revoked_guard();
	let _devices = test_env::devices_guard();
	let mut db = household();
	db.new_user("bob", "bob's pass", Role::Admin).unwrap();

	assert!(
		db.mod_user("bob", "grandma", UserSet {
			active: Some(false),
			..Default::default()
		})
		.is_ok(),
		"an admin manages members"
	);
	assert!(
		db.mod_user("bob", "john12", UserSet {
			active: Some(false),
			..Default::default()
		})
		.is_err(),
		"an admin doesn't touch a super's record"
	);
	assert!(
		matches!(db.revoke("bob", "john12"), Err(DbError::AuthError)),
		"nor their sessions"
	);
	assert!(db.revoke("john12", "bob").is_ok());
	assert!(
		matches!(
			db.mod_user("grandma", "bob", UserSet::default()),
			Err(DbError::AuthError)
		),
		"a member manages nobody"
	);

	crate::revoke::publish(Default::default());
	crate::device::publish(Default::default());
}

#[test]
fn the_last_super_can_not_be_lost() {
	// The successful step-down at the end is a demotion, and a demotion
	// publishes the process-wide watermark.
	let _guard = test_env::revoked_guard();
	let _devices = test_env::devices_guard();
	let mut db = household();

	for (what, set) in [
		("demoted", UserSet {
			role: Some(Role::Member),
			..Default::default()
		}),
		("deactivated", UserSet {
			active: Some(false),
			..Default::default()
		}),
	] {
		assert!(
			db.mod_user("john12", "john12", set).is_err(),
			"the last super can't be {what}, not even by themselves"
		);
	}
	assert!(
		db.del_user("john12", "john12").is_err(),
		"nor deleted — an empty map has to mean an unclaimed box"
	);

	// With a second super, the first is free to step down.
	db.new_user("bob", "bob's pass", Role::Super).unwrap();
	assert!(
		db.mod_user("john12", "john12", UserSet {
			role: Some(Role::Member),
			..Default::default()
		})
		.is_ok()
	);
	assert!(db.has_super());

	crate::revoke::publish(Default::default());
	crate::device::publish(Default::default());
}

// ── deletion: a revocation plus a tombstone ───────────────────────────

#[test]
fn deletion_revokes_and_the_name_is_not_reusable() {
	let _guard = test_env::revoked_guard();
	let _devices = test_env::devices_guard();
	let mut db = household();
	crate::revoke::publish(Default::default());

	db.del_user("john12", "grandma").unwrap();
	assert!(db.users.get("grandma").is_none());
	assert!(
		db.revocations().get("grandma").copied().unwrap_or(0) > 0,
		"the watermark outlives the record — deletion used to *remove* it"
	);
	crate::revoke::refresh();
	assert!(
		crate::revoke::revoked_at("grandma") > 0,
		"and every other slepau can read it"
	);

	// A departed name is identity, not inventory.
	assert!(
		db.new_user("grandma", "stranger's pass", Role::Member)
			.is_err(),
		"not by an admin"
	);
	assert!(
		db.new_invite("john12", InviteSet {
			user: "grandma".into(),
			..Default::default()
		})
		.is_err(),
		"not by invite"
	);

	// …unless a super hands it over, deliberately.
	assert!(
		db.reclaim_name("grandma", "grandma", "x").is_err(),
		"and only a super"
	);
	db.reclaim_name("john12", "grandma", "the new grandma's pass")
		.unwrap();
	let (user, _) = db.login("grandma", "the new grandma's pass").unwrap();
	assert!(
		user.revoked_at > 0,
		"the new record inherits the watermark, so the old holder's \
		 unexpired tokens stay refused"
	);

	crate::revoke::publish(Default::default());
}

// ── the box settings ──────────────────────────────────────────────────

#[test]
fn settings_are_the_boxs_and_reach_every_login() {
	let _knobs = test_env::knobs_guard();
	let mut db = household();
	assert_eq!(db.settings().max_age, MAX_AGE_DEFAULT);

	assert!(
		db.set_settings("grandma", 60, Default::default()).is_err(),
		"a member doesn't set the house rules"
	);
	db.set_settings("john12", 60, [("media_limit".into(), json!(1000))].into())
		.unwrap();

	let (_, max_age) = db.login("grandma", "grandma's pass").unwrap();
	assert_eq!(max_age, 60, "the box says how long a login lasts");
	assert_eq!(db.settings().claims.get("media_limit"), Some(&json!(1000)));
}

// ── the `home` claim ─────────────────────────────────────────────────

#[test]
fn home_round_trips_and_absent_is_chapter_two() {
	let mut db = household();

	// Absent: exactly what it was before `home` existed.
	assert_eq!(db.user_home("grandma"), None);
	assert!(
		!serde_json::to_string(&db).unwrap().contains(CLAIM_HOME),
		"and a DB with no home in it writes no home out"
	);

	db.mod_user("john12", "grandma", UserSet {
		claims: Some([(CLAIM_HOME.into(), json!("lusab"))].into()),
		..Default::default()
	})
	.unwrap();
	assert_eq!(db.user_home("grandma").as_deref(), Some("lusab"));

	// Through the DB's own serialization, both ways.
	let text = serde_json::to_string(&db).unwrap();
	let db: DBAuth = serde_json::from_str(&text).unwrap();
	assert_eq!(
		db.user_home("grandma").as_deref(),
		Some("lusab"),
		"a home survives a restart"
	);
}

#[test]
fn a_box_wide_home_is_a_default_the_member_overrides() {
	let _knobs = test_env::knobs_guard();
	let mut db = household();
	db.set_settings("john12", 60, [(CLAIM_HOME.into(), json!("lusab"))].into())
		.unwrap();
	assert_eq!(
		db.user_home("grandma").as_deref(),
		Some("lusab"),
		"the household's default reaches a member with no home of their own"
	);

	db.mod_user("john12", "grandma", UserSet {
		claims: Some([(CLAIM_HOME.into(), json!("tusaf"))].into()),
		..Default::default()
	})
	.unwrap();
	assert_eq!(
		db.user_home("grandma").as_deref(),
		Some("tusaf"),
		"and their own wins"
	);
}

#[test]
fn a_home_that_isnt_a_node_name_is_refused_at_the_write() {
	let _knobs = test_env::knobs_guard();
	let mut db = household();
	let set = |v: serde_json::Value| UserSet {
		claims: Some([(CLAIM_HOME.into(), v)].into()),
		..Default::default()
	};

	for bad in [json!("north"), json!("lusab-babab"), json!(""), json!(7)] {
		assert!(
			db.mod_user("john12", "grandma", set(bad.clone())).is_err(),
			"'{bad}' is not one proquint"
		);
	}
	assert_eq!(db.user_home("grandma"), None, "and none of them stuck");

	// The box claims meet the same refusal.
	assert!(
		db.set_settings("john12", 60, [(CLAIM_HOME.into(), json!("nowhere"))].into())
			.is_err()
	);
}

/// **A claim that wouldn't read back is refused where it is written.**
///
/// `UserClaims` is what every slepau's middleware reads a verified token
/// into; a value of the wrong shape in it — `media_limit: "10gb"` typed
/// into the box settings — is a login every service dies on, for every
/// member, for up to the whole TTL (AUTH-1). The three doors an admin
/// writes claims through all say no, with the claim's name in the sentence.
#[test]
fn a_claim_that_wouldnt_read_back_is_refused_at_the_write() {
	let _knobs = test_env::knobs_guard();
	let mut db = household();
	for (name, bad) in [
		("media_limit", json!("10gb")),
		("photo", json!(5)),
		("birthday", json!(true)),
	] {
		assert!(
			db.mod_user("john12", "grandma", UserSet {
				claims: Some([(name.into(), bad.clone())].into()),
				..Default::default()
			})
			.is_err(),
			"'{name}: {bad}' on a member"
		);
		assert!(
			db.set_settings("john12", 60, [(name.into(), bad.clone())].into())
				.is_err(),
			"'{name}: {bad}' on the box"
		);
		assert!(
			db.new_invite("john12", InviteSet {
				user: "nina".into(),
				claims: [(name.into(), bad)].into(),
				..Default::default()
			})
			.is_err(),
			"'{name}' on an invite"
		);
	}
	assert!(db.settings().claims.is_empty(), "and none of them stuck");

	// The refusal is a sentence naming the claim, not a code.
	let Err(DbError::Custom(why)) =
		db.set_settings("john12", 60, [("media_limit".into(), json!("10gb"))].into())
	else {
		panic!("a refusal the admin can read")
	};
	assert!(why.contains("media_limit"), "{why}");

	// The same names in the right shape land — and a claim auth has never
	// heard of is the services' business, exactly as before.
	db.set_settings(
		"john12",
		60,
		[
			("media_limit".into(), json!(10_000_000_000u64)),
			("tavla_voice".into(), json!({ "pitch": "low" })),
		]
		.into(),
	)
	.unwrap();
	assert_eq!(
		db.settings().claims.get("media_limit"),
		Some(&json!(10_000_000_000u64))
	);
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
fn a_node_invite_books_one_join_under_concurrency() {
	let mut db = household();
	let (id, secret) = node_invite(&mut db, Tier::Blind);
	let db = Arc::new(RwLock::new(db));

	// Every racer presents a *different* node key, so what stops the losers
	// is the first claim and not a name collision.
	let racers: Vec<_> = (0..8u8)
		.map(|i| {
			let db = db.clone();
			let secret = secret.clone();
			std::thread::spawn(move || {
				db.wlock()
					.redeem_node_invite(JoinRequest {
						secret,
						node_pk: hex::encode(node_key(i + 1)),
						..Default::default()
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
	assert_eq!(won, 1, "exactly one of eight boxes claims the link");

	let db = db.rlock();
	assert_eq!(db.joins.len(), 1, "one secret books one join");
	assert!(db.invites[&id].claim.is_some(), "and the link stays, named");
}

/// **The same secret and key twice books one join.** A box that re-posts
/// (a reboot, a retry, a moved address) is the same claim: the booking is
/// refreshed in place, never duplicated, and the link still names it.
#[test]
fn redeeming_the_same_secret_and_key_twice_books_one_join() {
	let mut db = household();
	let (id, secret) = node_invite(&mut db, Tier::Member);
	let pk = hex::encode(node_key(21));

	let first = db
		.redeem_node_invite(JoinRequest {
			secret: secret.clone(),
			node_pk: pk.clone(),
			at: vec!["https://first.example:4000".into()],
			household: "east".into(),
			..Default::default()
		})
		.unwrap();
	let second = db
		.redeem_node_invite(JoinRequest {
			secret: secret.clone(),
			node_pk: pk.clone(),
			at: vec!["https://moved.example:4000".into()],
			household: "east".into(),
			..Default::default()
		})
		.expect("the same box re-claiming is idempotent");

	assert_eq!(first.id, second.id);
	assert_eq!(db.joins.len(), 1, "one join, not two");
	assert_eq!(
		db.joins[&id].addrs,
		vec!["https://moved.example:4000".to_string()],
		"and the booking carries the box's latest word"
	);
	assert_eq!(
		db.invites[&id].claim.as_ref().map(|c| c.by.clone()),
		Some(pk),
		"the link names the box key"
	);

	// A *different* key is refused: the secret already names someone.
	let refused = db.redeem_node_invite(JoinRequest {
		secret,
		node_pk: hex::encode(node_key(22)),
		..Default::default()
	});
	match refused {
		Err(DbError::Custom(why)) => assert!(
			why.contains("another box"),
			"the refusal says the link named someone: {why}"
		),
		other => panic!("a second key must be refused by sentence: {other:?}"),
	}
	assert_eq!(db.joins.len(), 1, "and books no second join");
}

#[test]
fn a_node_invite_carries_its_tier_to_the_join() {
	let mut db = household();
	let (_, secret) = node_invite(&mut db, Tier::Blind);

	let join = db
		.redeem_node_invite(JoinRequest {
			secret,
			node_pk: hex::encode(node_key(9)),
			at: vec!["  https://south.example:4000 ".into(), "  ".into()],
			..Default::default()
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
	assert_eq!(
		join.household(),
		"south",
		"a join that posted no word falls back to the invite's suggestion"
	);
	assert_eq!(db.get_joins("john12").unwrap().len(), 1);
}

/// **The box's own word beats the invite's suggestion.** The admin minting
/// the link is guessing where the box lives; the box knows. The invitation's
/// household is what an older joiner's silence falls back to, and nothing
/// more.
#[test]
fn the_boxs_own_household_beats_the_invites_suggestion() {
	let mut db = household();
	let (_, secret) = node_invite(&mut db, Tier::Member);

	let join = db
		.redeem_node_invite(JoinRequest {
			secret,
			node_pk: hex::encode(node_key(11)),
			household: "  cousins \n".into(),
			..Default::default()
		})
		.unwrap();

	assert_eq!(
		join.household, "cousins",
		"trimmed, as the record will carry it"
	);
	assert_eq!(join.household(), "cousins");
	assert_eq!(
		join.grant.household, "cousins",
		"the queue carries the effective word — the approval screen reads \
		 `grant.household`, and the click signs what the screen says"
	);
}

/// **The record's invite has no id**, so the secret is the lookup: one
/// verify per live link instead of one lookup by id. The join comes out
/// under the invite's real id, and the claim names the box's key.
#[test]
fn a_secret_finds_its_link_without_an_id() {
	let mut db = household();
	let (id, secret) = node_invite(&mut db, Tier::Member);
	// A second live link, so the scan has to pick the right one.
	let (_, other_secret) = node_invite(&mut db, Tier::Blind);

	let pk = hex::encode(node_key(13));
	let join = db
		.redeem_node_invite(JoinRequest {
			secret: secret.clone(),
			node_pk: pk.clone(),
			household: "east".into(),
			..Default::default()
		})
		.unwrap();

	assert_eq!(join.id, id, "the join is booked under the link's real id");
	assert_eq!(join.grant.tier, Tier::Member);
	assert_eq!(
		db.invites[&id].claim.as_ref().map(|c| c.by.clone()),
		Some(pk),
		"the link names the box"
	);
	assert!(
		db.invites.values().any(|i| i.verify(&other_secret).is_ok()),
		"the other link is untouched"
	);
	assert!(
		db.invites[&id].verify(&secret).is_ok(),
		"and the claimed link keeps its secret hash — the claim is the gate"
	);
}

/// A bare secret that belongs to nothing is the same refusal as a wrong
/// secret with an id — there is no id to be wrong about.
#[test]
fn a_bare_secret_that_matches_nothing_is_refused() {
	let mut db = household();
	let (id, _) = node_invite(&mut db, Tier::Member);
	assert!(
		db.redeem_node_invite(JoinRequest {
			secret: "not the secret".into(),
			node_pk: hex::encode(node_key(15)),
			..Default::default()
		})
		.is_err()
	);
	assert!(
		db.invites.contains_key(&id),
		"a bounced attempt claims nothing"
	);
}

/// The address the joining box posts is the record's word, `at` — now the
/// *only* spelling the join reads. W5 dropped `addrs` (the pre-`family.md`
/// fallback), so a body that still posts it books with no addresses rather
/// than half-migrating them.
#[test]
fn the_join_reads_the_joiners_at_and_not_the_old_addrs() {
	let mut db = household();
	let (_, secret) = node_invite(&mut db, Tier::Member);

	let at: JoinRequest = serde_json::from_value(json!({
		"secret": secret,
		"node_pk": hex::encode(node_key(17)),
		"at": ["https://at.example:4000"],
		"household": "east",
	}))
	.unwrap();
	let join = db.redeem_node_invite(at).unwrap();
	assert_eq!(join.addrs, vec!["https://at.example:4000"]);

	let (_, secret) = node_invite(&mut db, Tier::Member);
	let old: JoinRequest = serde_json::from_value(json!({
		"secret": secret,
		"node_pk": hex::encode(node_key(19)),
		"addrs": ["https://addrs.example:4000"],
	}))
	.unwrap();
	let join = db.redeem_node_invite(old).unwrap();
	assert!(
		join.addrs.is_empty(),
		"the old spelling is not read, so it is not an address list: {join:?}"
	);
}

#[test]
fn a_node_invite_needs_a_household_and_a_real_key() {
	let mut db = household();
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
	assert!(
		db.redeem_node_invite(JoinRequest {
			secret: secret.clone(),
			node_pk: hex::encode([0u8; 32]),
			..Default::default()
		})
		.is_err()
	);
	assert!(
		db.redeem_node_invite(JoinRequest {
			secret,
			node_pk: "not hex".into(),
			..Default::default()
		})
		.is_err()
	);
	assert!(
		db.invites.contains_key(&id),
		"a bounced attempt claims nothing"
	);
}

#[test]
fn a_node_invite_is_not_a_member_invite() {
	let mut db = household();
	let (id, secret) = node_invite(&mut db, Tier::Blind);

	assert!(
		db.redeem_invite(id, &secret, "nina", "nina's pass")
			.is_err(),
		"a box does not enrol by picking a password"
	);
	assert!(db.peek_invite(id, &secret).is_err());
	assert_eq!(
		db.get_invites("john12").unwrap().total,
		0,
		"and it isn't in the member list"
	);
	assert_eq!(db.get_node_invites("john12").unwrap().total, 1);
	assert!(
		db.del_invite("john12", id).is_err(),
		"the member door doesn't revoke it either"
	);
}

#[test]
fn service_account_is_a_user_with_caps() {
	let mut db = household();
	db.new_service(
		"john12",
		"screen",
		"screen's pass",
		[CAP_STATUS_READ.into()].into(),
	)
	.unwrap();

	let (user, _) = db.login("screen", "screen's pass").unwrap();
	assert_eq!(user.role, Role::Member, "it is nobody special");
	assert_eq!(
		user.claims.get("caps"),
		Some(&json!([CAP_STATUS_READ])),
		"it just carries a capability, in the same claims map everyone has"
	);
}

#[test]
fn shrinking_a_services_caps_revokes_it() {
	let _guard = test_env::revoked_guard();
	let _devices = test_env::devices_guard();
	let mut db = household();
	crate::revoke::publish(Default::default());
	db.new_service(
		"john12",
		"screen",
		"screen's pass",
		[CAP_STATUS_READ.into()].into(),
	)
	.unwrap();

	db.mod_user("john12", "screen", UserSet {
		claims: Some(Default::default()),
		..Default::default()
	})
	.unwrap();
	assert!(
		db.revocations().get("screen").copied().unwrap_or(0) > 0,
		"a grant that went away must not keep spending until TTL"
	);

	crate::revoke::publish(Default::default());
}

#[test]
fn revoke_watermarks_the_user() {
	let _guard = test_env::revoked_guard();
	let _devices = test_env::devices_guard();
	let mut db = household();
	db.new_user("bob", "bob's pass", Role::Admin).unwrap();
	crate::revoke::publish(Default::default());

	assert!(db.revocations().is_empty());
	assert!(
		matches!(db.revoke("grandma", "bob"), Err(DbError::AuthError)),
		"a member revokes nobody, and only a super revokes an admin"
	);

	db.revoke("bob", "grandma").unwrap();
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
	let _devices = test_env::devices_guard();
	let mut db = household();
	crate::revoke::publish(Default::default());

	// The help desk's surface: a `UserSet` patch with a password in it.
	db.mod_user("john12", "grandma", UserSet {
		pass: Some("a new one entirely".into()),
		..Default::default()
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
		db.login("grandma", "a new one entirely").is_ok(),
		"the new password still works — revoking tokens is not locking the \
		 member out"
	);

	// A patch that touches no password revokes nobody: promise 13's help desk
	// has to be usable, and 'the admin toggled active and logged the family
	// out' is how it stops being.
	db.new_user("nina", "nina's pass", Role::Member).unwrap();
	db.mod_user("john12", "nina", UserSet {
		active: Some(true),
		..Default::default()
	})
	.unwrap();
	assert_eq!(
		db.revocations().get("nina"),
		None,
		"toggling `active` on is not a revocation"
	);

	// And the self-service door, which is the same event by another name.
	crate::revoke::publish(Default::default());
	db.reset("grandma", "third one", Some("a new one entirely"))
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
	let db = household();
	crate::device::publish(Default::default());
	let phone = client::secret::DeviceKey::mint();

	assert!(
		db.enroll_device("grandma", phone.public(), None).unwrap(),
		"a key nobody has seen is news"
	);
	assert!(
		!db.enroll_device("grandma", phone.public(), None).unwrap(),
		"and the same phone logging in again is a heartbeat, not a second device"
	);
	assert!(
		db.enroll_device("grandma", "not a key", None).is_err(),
		"a row nothing could ever verify against only confuses the screen \
		 showing it"
	);
	assert!(db.enroll_device("nobody", phone.public(), None).is_err());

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
		db.enroll_device("grandma", key.public(), None).unwrap();
	}
	assert_eq!(
		db.users.get("grandma").unwrap().rlock().devices.len(),
		crate::device::DEVICES_MAX
	);

	crate::device::publish(Default::default());
}

/// **`admin` rides the row, because auth is the only one who knows.**
///
/// That single field is what makes "wake the admins" a filter on a file
/// every slepau already reads, instead of a question one service has to ask
/// another (`docs/notifications.md`). And the endpoint rides the *device*,
/// so it is capped with the keys and falls off with them — there is no
/// second store with a second lifetime to keep in step.
#[test]
fn the_push_registry_says_who_is_an_admin_and_falls_off_with_the_key() {
	let _guard = test_env::devices_guard();
	let db = household();
	crate::device::publish(Default::default());
	crate::push::publish(Default::default());

	let up = |name: &str| Push {
		kind: "unifiedpush".into(),
		endpoint: format!("https://up.example/{name}"),
	};
	let grandmas = client::secret::DeviceKey::mint();
	let johns = client::secret::DeviceKey::mint();
	db.enroll_device("grandma", grandmas.public(), Some(up("grandma")))
		.unwrap();
	db.enroll_device("john12", johns.public(), Some(up("john")))
		.unwrap();

	let rows = crate::push::published();
	assert_eq!(rows.len(), 2, "one row per registered device: {rows:?}");
	let grandma = rows.iter().find(|r| r.user == "grandma").unwrap();
	assert_eq!(grandma.endpoint, "https://up.example/grandma");
	assert_eq!(grandma.kind, "unifiedpush");
	assert_eq!(grandma.role, "member", "a member is not who a join wakes");
	assert_eq!(
		rows.iter().find(|r| r.user == "john12").unwrap().role,
		"super",
		"the keeper of the box is who a join or a red safety screen wakes"
	);

	// A device that never registered an endpoint is a device nothing can
	// ring, and it is not a row.
	db.enroll_device("grandma", client::secret::DeviceKey::mint().public(), None)
		.unwrap();
	assert_eq!(crate::push::published().len(), 2);

	// The cap is the device cap, because this *is* the device list. Forty
	// logins from forty phones leave the last eight, and the endpoints of
	// the ones that fell off go with their keys.
	for i in 0..40 {
		let key = client::secret::DeviceKey::mint();
		db.enroll_device("grandma", key.public(), Some(up(&format!("phone-{i}"))))
			.unwrap();
	}
	let rows = crate::push::published();
	assert_eq!(
		rows.iter().filter(|r| r.user == "grandma").count(),
		crate::device::DEVICES_MAX,
		"the registry cannot outgrow the key list it is a projection of"
	);
	assert!(
		!rows.iter().any(|r| r.endpoint.ends_with("/grandma")),
		"the oldest phone's endpoint fell off with its key: {rows:?}"
	);

	crate::device::publish(Default::default());
	crate::push::publish(Default::default());
}

/// **Revoking is what stops a stolen phone signing.** A token's TTL is the
/// revocation latency for reading; without this, a thief's device would
/// keep proving authorship of writes forever, because a key has no TTL at
/// all.
#[test]
fn revoking_a_member_takes_their_devices_with_it() {
	let _revoked = test_env::revoked_guard();
	let _devices = test_env::devices_guard();
	let db = household();
	crate::device::publish(Default::default());
	let phone = client::secret::DeviceKey::mint();
	db.enroll_device(
		"grandma",
		phone.public(),
		Some(Push {
			kind: "unifiedpush".into(),
			endpoint: "https://up.example/stolen".into(),
		}),
	)
	.unwrap();

	db.revoke("john12", "grandma").unwrap();
	assert!(db.devices().is_empty());
	assert_eq!(
		crate::device::user_of(phone.public()),
		None,
		"and every other slepau stops attributing writes to it in the same \
		 breath the tokens stop verifying"
	);
	assert!(
		crate::push::published().is_empty(),
		"a revoked phone stops being rung too, or the one thing revocation \
		 was for leaks out the side"
	);

	crate::device::publish(Default::default());
	crate::push::publish(Default::default());
	crate::revoke::publish(Default::default());
}

#[test]
fn sessions_are_only_the_tokens_that_still_verify() {
	let db = household();
	let now = get_secs();

	db.record_session("grandma", now, now + 60, "1.2.3.4", "Mozilla/5.0 Firefox");
	db.record_session("grandma", now, now - 1, "5.6.7.8", "");

	{
		let grandma = db.users.get("grandma").unwrap().rlock();
		let live = grandma.sessions_live(now);
		assert_eq!(live.len(), 1, "the expired one is gone");
		assert_eq!(live[0].ip, "1.2.3.4");
		assert_eq!(
			live[0].device, "Mozilla/5.0 Firefox",
			"what the browser said it was rides the record"
		);
	}

	// And a login loop can't grow the record without bound.
	for _ in 0..40 {
		db.record_session("grandma", now, now + 60, "1.2.3.4", "");
	}
	assert_eq!(
		db.users.get("grandma").unwrap().rlock().sessions.len(),
		crate::user::SESSIONS_MAX
	);
}

// ── the migration: sites out, roles in (docs/auth_roles.md) ───────────

#[test]
fn a_pre_role_db_folds_into_the_one_map() {
	// Exactly the shape auth wrote before roles existed: sites holding
	// members, admins beside them, hosts pointing at sites.
	let old = json!({
		"sites": [{
			"id": "babab_babab",
			"name": "Default Site",
			"max_age": 3600,
			"allow_admin": false,
			"claims": { "home": "lusab" },
			"users": {
				"grandma": {
					"user": "grandma",
					"pass": "$argon2id$v=19$m=1,t=1,p=1$c29tZXNhbHQ$hash",
					"active": true,
					"claims": {}
				}
			}
		}],
		"hosts": [["any", "babab_babab"]],
		"admins": [
			{
				"user": {
					"user": "john12",
					"pass": "$argon2id$v=19$m=1,t=1,p=1$c29tZXNhbHQ$hash",
					"active": true,
					"claims": {}
				},
				"sites": ["babab_babab"],
				"super": true
			},
			{
				"user": {
					"user": "bob",
					"pass": "$argon2id$v=19$m=1,t=1,p=1$c29tZXNhbHQ$hash",
					"active": true,
					"claims": {}
				},
				"sites": [],
				"super": false
			}
		]
	});

	let db: DBAuth = serde_json::from_value(old).unwrap();

	// Admins became roles; site users became members.
	assert_eq!(db.users.get("john12").unwrap().rlock().role, Role::Super);
	assert_eq!(db.users.get("bob").unwrap().rlock().role, Role::Admin);
	assert_eq!(db.users.get("grandma").unwrap().rlock().role, Role::Member);
	// The site's max_age and claims became the box settings.
	assert_eq!(db.max_age, 3600);
	assert_eq!(db.user_home("grandma").as_deref(), Some("lusab"));

	// Nothing else came along.
	assert_eq!(grandma_fresh_fields(&db), (0, 0, 0));

	// …and what it writes back is the new shape, version and all.
	let out = serde_json::to_string(&db).unwrap();
	assert!(out.contains("\"version\":1"), "{out}");
	assert!(!out.contains("sites"), "{out}");
	assert!(!out.contains("hosts"), "{out}");
	assert!(!out.contains("admins"), "{out}");
	let back: DBAuth = serde_json::from_str(&out).unwrap();
	assert_eq!(
		back.users.get("john12").unwrap().rlock().role,
		Role::Super,
		"the fold round-trips"
	);
}

fn grandma_fresh_fields(db: &DBAuth) -> (u64, usize, usize) {
	let grandma = db.users.get("grandma").unwrap().rlock();
	(
		grandma.revoked_at,
		grandma.sessions.len(),
		grandma.devices.len(),
	)
}

/// The two old namespaces could hold one name twice. Merging would guess at
/// identity, so the boot refuses — loudly, with both records printed — and
/// deliberately by panic: a serde `Err` would send `common::init` down its
/// recovery ladder and boot an *empty* DB over a full house.
#[test]
#[should_panic(expected = "exists twice")]
fn a_name_collision_refuses_the_boot_loudly() {
	let record = json!({
		"user": "bob",
		"pass": "$argon2id$v=19$m=1,t=1,p=1$c29tZXNhbHQ$hash",
		"active": true,
		"claims": {}
	});
	let old = json!({
		"sites": [{
			"id": "babab_babab",
			"name": "Default Site",
			"max_age": 86400,
			"claims": {},
			"users": { "bob": record }
		}],
		"hosts": [],
		"admins": [{ "user": record, "sites": [], "super": true }]
	});
	let _: DBAuth = serde_json::from_value(old).unwrap();
}

#[test]
fn a_db_written_today_reads_back_and_member_records_stay_lean() {
	let mut db = household();
	db.new_user("nina", "nina's pass", Role::Member).unwrap();

	let text = serde_json::to_string(&db).unwrap();
	// A member record says nothing about roles — defaulted + skipped, like
	// everything added after the DB existed.
	assert_eq!(
		text.matches("\"role\"").count(),
		1,
		"only the super carries the field: {text}"
	);
	assert!(!text.contains("sessions"), "{text}");
	assert!(!text.contains("revoked_at"), "{text}");
	assert!(!text.contains("devices"), "{text}");
	assert!(!text.contains("departed"), "{text}");

	let back: DBAuth = serde_json::from_str(&text).unwrap();
	assert_eq!(back.users.len(), 3);
	assert!(back.has_super());
}

#[test]
#[should_panic(expected = "version")]
fn a_future_version_refuses_instead_of_rewriting() {
	// A newer shape is not ours to guess at — refusing beats rewriting.
	let future = json!({ "version": 2, "max_age": 60 });
	let _: DBAuth = serde_json::from_value(future).unwrap();
}
