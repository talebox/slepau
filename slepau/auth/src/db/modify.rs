use std::collections::{BTreeMap, BTreeSet};

use common::{
	proquint::Proquint,
	utils::{DbError, LockRecover, get_secs},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
	DBAuth,
	spine::{Op, Rows},
};
use crate::user::{Role, UserSet};

impl DBAuth {
	/// The one endpoint that edits a person. Admins edit members; touching
	/// an admin or a super — and changing anybody's `role` — takes a super.
	///
	/// **Every demotion revokes** (docs/auth_roles.md, Decision 4): role
	/// down, `active` off, a new password, or caps shrinking on a service.
	/// The standing rides the token, so the token must die with it;
	/// promotion simply waits for the next login.
	pub fn mod_user(&mut self, actor: &str, user: &str, v: UserSet) -> Result<(), DbError> {
		let target = self.users.get(user).cloned().ok_or(DbError::NotFound)?;
		let (old_role, old_active, old_caps) = {
			let t = target.rlock();
			(t.role, t.active, claimed_caps(&t.claims))
		};
		self.assert_may_manage(actor, old_role)?;

		let new_role = v.role.unwrap_or(old_role);
		let new_active = v.active.unwrap_or(old_active);
		if new_role != old_role {
			self.assert_super(actor)?;
		}
		// The last-super invariant: no edit — by anyone, including
		// themselves — may leave the box without an active super.
		if old_role == Role::Super
			&& old_active
			&& (new_role < Role::Super || !new_active)
			&& !self.another_active_super(user)
		{
			return Err(
				"The house keeps at least one active super. Make somebody else super \
				 first."
					.into(),
			);
		}

		let mut revoke = new_role < old_role || (old_active && !new_active);
		// **Parsed, and answered, before the record is locked.** A standing
		// check reads the *actor's* record — their own, when somebody edits
		// their own page — so asking it with the target's write lock held is a
		// self-deadlock: the request never answers, and a browser reports the
		// hang as a 499. (`assert_may_manage` above is safe for the same
		// reason: no lock is held there yet.)
		let claims = match v.claims {
			Some(sent) => Some(parse_claims(sent)?),
			None => None,
		};
		if let Some(claims) = &claims
			&& let Some(c) = crate::claims::keeper_only_change(&target.rlock().claims, claims)
		{
			// **A `super` claim is the keeper's** (docs/auth_super.md, §11): a
			// change to one — a new value, or a removal, both of which the map
			// can carry — takes a super, whatever standing the person being
			// edited has. A map that sends the grant back exactly as it stands
			// is not a change, which is what keeps an admin able to save the
			// rest of the page without dropping it.
			self.assert_super(actor).map_err(|_| {
				DbError::Refused(format!(
					"{} is the keeper's to give: only a super may change it.",
					c.title
				))
			})?;
		}
		{
			let mut t = target.wlock();
			t.role = new_role;
			t.active = new_active;
			if let Some(claims) = claims {
				// A grant that went away is a demotion too — a service whose
				// caps shrank must not keep spending the old ones until TTL.
				revoke |= old_caps.difference(&claimed_caps(&claims)).next().is_some();
				t.claims = claims;
			}
			if let Some(pass) = v.pass {
				t.reset_pass(None, &pass)?;
				// The help desk's password reset is a revocation: the sessions
				// the old password opened stop, here and on the wire.
				revoke = true;
			}
			if revoke {
				t.revoke(get_secs());
			}
			let post = t.clone();
			self.commit(
				Rows::user(post.clone()),
				vec![Op::UserMod { user: post.into() }],
				actor,
			);
		}
		if revoke {
			self.revoked(user);
		}

		Ok(())
	}

	/// Allows a user to modify certain fields of themselves
	pub fn mod_user_self(&mut self, user: &str, v: Value) -> Result<(), DbError> {
		let claims: ClaimPatch = serde_json::from_value(v).map_err(|_| DbError::AuthError)?;
		let held = self.users.get(user).ok_or(DbError::AuthError)?;
		let post = {
			let mut guard = held.wlock();
			guard
				.claims
				.extend(json!(claims).as_object().unwrap().clone());
			guard.clone()
		};
		self.commit(
			Rows::user(post.clone()),
			vec![Op::UserSelfMod { user: post.into() }],
			user,
		);
		Ok(())
	}
}

/// The caps a claims map grants, for the shrink check above.
fn claimed_caps(claims: &BTreeMap<String, Value>) -> BTreeSet<String> {
	claims
		.get("caps")
		.map(crate::caps_parse)
		.unwrap_or_default()
}

#[derive(Deserialize, Serialize, Default)]
#[serde(default)]
pub struct ClaimPatch {
	#[serde(skip_serializing_if = "Option::is_none")]
	photo: Option<Proquint<u64>>,
	/// A free-form birthdate string the clock parses with chrono-node. Rides
	/// the token so it follows the member across devices.
	#[serde(skip_serializing_if = "Option::is_none")]
	birthday: Option<String>,
}

/// Try parsing string claims as JSON values, keep them as-is otherwise,
/// then refuse the ones a login couldn't act on.
pub(crate) fn parse_claims(
	claims: BTreeMap<String, Value>,
) -> Result<BTreeMap<String, Value>, DbError> {
	let claims: BTreeMap<String, Value> = claims
		.into_iter()
		.map(|(k, v)| {
			(
				k,
				if let Value::String(s) = &v {
					serde_json::from_str(s).unwrap_or(v)
				} else {
					v
				},
			)
		})
		.collect();
	check_claims(&claims)?;
	Ok(claims)
}

/// The few claims auth knows the shape of ([`crate::claim_shape`]), checked
/// *here*, at the write, where the admin is still at the keyboard. Everything
/// else stays opaque — `claims` is an open map and the point of an open map
/// is that services add meanings without auth learning them.
///
/// A claim of the wrong shape isn't a cosmetic wrong: `UserClaims` is what
/// every slepau's middleware reads a token into, so `media_limit: "10gb"`
/// saved here is every member's next login refused at every door, for up to
/// the whole TTL, and the refusal arriving days later on somebody else's
/// screen. The verify door answers that with a sentence now instead of a
/// panic; this door is where the sentence is *useful*.
pub(crate) fn check_claims(claims: &BTreeMap<String, Value>) -> Result<(), DbError> {
	for (name, v) in claims {
		// **The box's own, refused by name** (docs/auth_super.md, §11).
		// `user`, `role`, `iat` and `exp` are decided by the login and the
		// clock; a screen used to say they "get overwritten", which is a
		// sentence somebody reads *after* saving a claim that does nothing.
		if crate::claims::reserved(name) {
			return Err(DbError::Refused(format!(
				"'{name}' is the box's to say, not a claim \u{2014} it's decided when \
				 somebody signs in."
			)));
		}
		crate::claim_shape(name, v).map_err(DbError::Refused)?;
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;

	#[test]
	fn claims_strings_parsed_as_json() {
		let claims = parse_claims(
			[
				("num".into(), json!("123")),
				("str".into(), json!("hi")),
				("raw".into(), json!(5)),
			]
			.into_iter()
			.collect(),
		)
		.unwrap();
		// JSON-looking strings are parsed
		assert_eq!(claims.get("num"), Some(&json!(123)));
		// Plain strings are kept as-is
		assert_eq!(claims.get("str"), Some(&json!("hi")));
		// Non-strings are kept as-is
		assert_eq!(claims.get("raw"), Some(&json!(5)));
	}
}
