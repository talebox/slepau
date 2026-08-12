use common::utils::get_secs;
use serde::Serialize;

use super::DBAuth;

/// What auth can honestly tell a status reader about itself.
///
/// Served by the `status:read`-gated endpoint, which is the safety
/// screen's only view of the auth door.
#[derive(Serialize, PartialEq, Eq, Debug)]
pub struct DBAuthStats {
	pub sites: usize,
	pub hosts: usize,
	pub users: usize,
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

impl DBAuth {
	/// How many **humans** this box knows.
	///
	/// Not [`DBAuthStats::users`], which is site users and carries `admins`
	/// beside it as a second number. This is the front door's question — *how
	/// many people are at this box* — and an admin is a person: on a family box
	/// the one human present is usually an admin and nothing else, so counting
	/// only site users answers "1 person" to a household of two.
	///
	/// By name, deduped: the same person may hold an admin record and a site
	/// account, and they are still one person.
	pub fn people(&self) -> usize {
		let mut names: std::collections::HashSet<String> =
			self.admins.keys().cloned().collect();
		for site in self.sites.values() {
			names.extend(site.read().unwrap().users.keys().cloned());
		}
		names.len()
	}
}

impl From<&DBAuth> for DBAuthStats {
	fn from(value: &DBAuth) -> Self {
		let now = get_secs();
		Self {
			sites: value.sites.len(),
			hosts: value.hosts.len(),
			admins: value.admins.len(),
			// Site users, and only those — `admins` above is the other half, and
			// a reader parsing both would double-count if this grew to mean
			// "humans". That question has its own answer in `DBAuth::people`.
			users: value
				.sites
				.values()
				.fold(0, |a, s| a + s.read().unwrap().users.len()),
			invites: value.invites.values().filter(|i| !i.expired(now)).count(),
			sessions: value.sites.values().fold(0, |a, s| {
				a + s
					.read()
					.unwrap()
					.users
					.values()
					.fold(0, |a, u| a + u.sessions_live(now).len())
			}) + value.admins.values().fold(0, |a, v| {
				a + v.read().unwrap().user.sessions_live(now).len()
			}),
			revoked: value.revocations().len(),
		}
	}
}
