//! **The family, as a test needs it.** One function per thing a human does
//! through a screen: register the super admin, log in, add a member, revoke
//! one, write a note, read the safety page.
//!
//! Every one of them is an HTTP call at a *running box* — [`super::request`]
//! against the port [`super::Node`] booted — so this file is not a second
//! harness, it is the vocabulary the suites assert in. It sits apart from
//! [`super`] for the reason `web/door.rs` sits apart from `web/plane.rs`:
//! one file boots processes and moves bytes, the other knows what `auth` and
//! `chunk` call things. A suite reading `revoke_member(&box_, …)` should not
//! have to scroll past a pty to find it.

use serde_json::json as j;

use super::{cookie_of, json, request, Node};

/// The first `POST /register` on an empty DB is the bootstrap: it mints the
/// super admin *and* the "Default Site" that answers any host. It hands back a
/// sentence, not a session — the login is separate, and a super logs in with
/// `?admin=true` because a super is not a member of any site.
pub fn super_admin(box_: &Node, user: &str, pass: &str) -> String {
	let body = j!({ "user": user, "pass": pass }).to_string();
	let (status, res) = request(box_.ports.auth, "POST", "/register", Some(&body), None);
	assert_eq!(status, 200, "bootstrapping the super admin:\n{res}");
	login_admin(box_, user, pass)
}

pub fn login_admin(box_: &Node, user: &str, pass: &str) -> String {
	let body = j!({ "user": user, "pass": pass }).to_string();
	let (status, res) = request(
		box_.ports.auth,
		"POST",
		"/login?admin=true",
		Some(&body),
		None,
	);
	assert_eq!(status, 200, "admin login:\n{res}");
	cookie_of(&res)
}

pub fn login(box_: &Node, user: &str, pass: &str) -> String {
	let body = j!({ "user": user, "pass": pass }).to_string();
	let (status, res) = request(box_.ports.auth, "POST", "/login", Some(&body), None);
	assert_eq!(status, 200, "{user} logs in:\n{res}");
	cookie_of(&res)
}

/// The household's one site, as the bootstrap made it. Every user endpoint is
/// under `/sites/{id}/`, so a test that touches a member needs this first.
///
/// The listing is a `DataSlice`, so the sites are under `items` — not the bare
/// array a reader would guess.
pub fn site_id(box_: &Node, admin: &str) -> String {
	let (status, res) = request(box_.ports.auth, "GET", "/sites", None, Some(admin));
	assert_eq!(status, 200, "listing sites:\n{res}");
	json(&res)["items"][0]["id"]
		.as_str()
		.map(str::to_owned)
		.unwrap_or_else(|| panic!("the bootstrap should have left one site:\n{res}"))
}

/// How long a token minted here lives.
///
/// There is no env var for this: `mint` takes the *site's* `max_age`, and the
/// bootstrap hardcodes the Default Site to 24 hours. So a test that wants a
/// TTL it can wait out has to set it the way the admin screen does — a whole
/// `SiteSet`, because the endpoint is a PUT and not a patch.
pub fn set_site_max_age(box_: &Node, admin: &str, site: &str, secs: usize) {
	let (status, res) = request(
		box_.ports.auth,
		"PUT",
		&format!("/sites/{site}"),
		Some(
			&j!({
				"name": "Default Site",
				"hosts": ["any"],
				"max_age": secs,
				"claims": {},
			})
			.to_string(),
		),
		Some(admin),
	);
	assert!(
		status == 200 || status == 204,
		"setting the site's token TTL:\n{res}"
	);
}

/// A member of the household. The body is the `(user, pass)` tuple
/// `post_user` deserializes, which is a JSON array and not an object.
pub fn new_member(box_: &Node, admin: &str, site: &str, user: &str, pass: &str) {
	let (status, res) = request(
		box_.ports.auth,
		"POST",
		&format!("/sites/{site}/users"),
		Some(&j!([user, pass]).to_string()),
		Some(admin),
	);
	assert!(status == 200 || status == 201, "creating {user}:\n{res}");
}

pub fn revoke_member(box_: &Node, admin: &str, site: &str, user: &str) {
	let (status, res) = request(
		box_.ports.auth,
		"POST",
		&format!("/sites/{site}/users/{user}/revoke"),
		None,
		Some(admin),
	);
	assert!(
		status == 200 || status == 204,
		"revoking {user} through the admin door:\n{res}"
	);
}

/// The help desk resetting somebody's password: a `UserSet` patch, which is
/// the surface the admin screen uses.
pub fn set_password(box_: &Node, admin: &str, site: &str, user: &str, pass: &str) {
	let (status, res) = request(
		box_.ports.auth,
		"PATCH",
		&format!("/sites/{site}/users/{user}"),
		Some(&j!({ "pass": pass }).to_string()),
		Some(admin),
	);
	assert!(
		status == 200 || status == 204,
		"resetting {user}'s password:\n{res}"
	);
}

/// An authenticated read on chunk.
///
/// There is no `GET /chunks` — the app reads over `/stream` — so search is the
/// smallest read the HTTP door offers behind `auth_required`. Returned rather
/// than asserted: half the callers want the status code itself.
pub fn chunk_read(box_: &Node, cookie: &str, term: &str) -> (u16, String) {
	request(
		box_.ports.chunk,
		"GET",
		&format!("/search/{}", escaped(term)),
		None,
		Some(cookie),
	)
}

/// Percent-encodes everything a request line can't carry literally. A term
/// with a space in it is a 400 before it ever reaches a handler, which reads
/// as "the search refused me" rather than "the test wrote a bad URL".
fn escaped(term: &str) -> String {
	term
		.bytes()
		.map(|b| match b {
			b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
				(b as char).to_string()
			},
			_ => format!("%{b:02X}"),
		})
		.collect()
}

/// Writes a note.
///
/// The reply is empty on purpose: a create's id reaches the author over
/// `/stream`, not in the response body, so an HTTP-only caller writes blind
/// and looks the note up by its words. [`find_note`] is that lookup.
pub fn write_note(box_: &Node, cookie: &str, value: &str) {
	let (status, res) = request(
		box_.ports.chunk,
		"PUT",
		"/chunks",
		Some(&j!({ "value": value }).to_string()),
		Some(cookie),
	);
	assert_eq!(
		status,
		200,
		"writing a note:\n{res}\n— the box said —\n{}",
		box_.output()
	);
}

/// The id of the one note matching `term`. Search answers a bare array of
/// `ChunkView`, capped at ten.
pub fn find_note(box_: &Node, cookie: &str, term: &str) -> String {
	let (status, res) = chunk_read(box_, cookie, term);
	assert_eq!(status, 200, "searching for {term:?}:\n{res}");
	json(&res)[0]["id"]
		.as_str()
		.unwrap_or_else(|| panic!("no note matching {term:?}:\n{res}"))
		.to_owned()
}

/// The safety screen. Gated on `status:read`, which an admin short-circuits —
/// a plain member cannot see it, and that is the point of the capability.
pub fn safety(box_: &Node, admin: &str) -> serde_json::Value {
	let (status, res) = request(box_.ports.vreji, "GET", "/safety", None, Some(admin));
	assert_eq!(status, 200, "the safety view:\n{res}");
	json(&res)
}
