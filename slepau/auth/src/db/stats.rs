use common::utils::get_secs;
use serde::Serialize;

use super::DBAuth;

/// What auth can honestly tell a status reader about itself.
///
/// Served by the `status:read`-gated endpoint, which is the safety
/// screen's only view of the auth door.
#[derive(Serialize, PartialEq, Eq, Debug)]
pub struct DBAuthStats {
	/// Everyone with a record — one map, so one number (the old shape
	/// carried `sites`, `hosts` and a separate `admins` count beside it).
	pub users: usize,
	/// How many of them hold the desk (admins and supers).
	pub admins: usize,
	/// Enrollment links still redeemable right now — members *and* nodes
	/// ([`crate::db::invite::InviteKind`]), since chapter 3 they are one
	/// record in one map.
	///
	/// Deliberately still one number and not two: the safety screen's
	/// question is "how many single-use secrets are outstanding", and that
	/// question doesn't care what they enrol. Splitting it would change the
	/// shape every reader of `/status` already parses.
	pub invites: usize,
	/// Tokens handed out that would still verify — not devices, see
	/// [`crate::user::Session`].
	pub sessions: usize,
	/// Users carrying a revocation watermark.
	pub revoked: usize,
}

/// One member, as the family strip draws them: a face and a name, and
/// nothing else. Deliberately not [`crate::user::UserView`] — that one is
/// the admin's record (role, sessions, devices, every claim) and this is
/// the household's answer to "who lives here", which every member may ask.
#[derive(Serialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct Person {
	pub user: String,
	/// Their photo's media id, when they have set one. `None` is the normal
	/// state — `UserImg` draws a mark from the name instead.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub photo: Option<String>,
}

impl DBAuth {
	/// How many **humans** this box knows. One map makes this the map's
	/// size — an admin is a person, and always was.
	pub fn people(&self) -> usize { self.users.len() }

	/// The same humans, named — the family strip shows faces, not a count.
	///
	/// Everyone [`Self::people`] counts, in the map's own (alphabetical)
	/// order, so the row and the number can never disagree about who is in
	/// the house. The photo is the claim `GET /user/{user}/photo` serves;
	/// carrying it here is what keeps the home island at one request to
	/// auth instead of one per face.
	pub fn people_list(&self) -> Vec<Person> {
		self
			.users
			.iter()
			.map(|(user, u)| Person {
				user: user.clone(),
				photo: u
					.read()
					.unwrap()
					.claims
					.get("photo")
					.and_then(|v| v.as_str())
					.map(str::to_owned),
			})
			.collect()
	}
}

impl From<&DBAuth> for DBAuthStats {
	fn from(value: &DBAuth) -> Self {
		let now = get_secs();
		Self {
			users: value.users.len(),
			admins: value
				.users
				.values()
				.filter(|u| u.read().unwrap().role.is_admin())
				.count(),
			invites: value.invites.values().filter(|i| !i.expired(now)).count(),
			sessions: value
				.users
				.values()
				.fold(0, |a, u| a + u.read().unwrap().sessions_live(now).len()),
			revoked: value.revocations().len(),
		}
	}
}
