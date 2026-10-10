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

use client::conn::Config;
use serde_json::json as j;

use super::{Node, SUPER, cookie_of, json, request};

/// A door at the box's **front door** — the URL a `dacru login` would have
/// saved — with `stream` picking the app (`"/kurji/stream"`,
/// [`client::facets::STREAM`], …). One constructor for what used to be two
/// (`mount_hosts::door_config` vs the facet rooms' own copy, retired with
/// lanli's listener), which differed only in the stream
/// (docs/dedup_2026-08-30.md 2.17).
pub fn door_config(box_: &Node, stream: &str) -> Config {
	Config::at(box_.door(), stream, false, false)
		.expect("a running box's own door is a target")
}

/// The first `POST /register` on an empty DB is the bootstrap arm: it mints
/// the super. It hands back a sentence, not a session — the login is
/// separate. Only for gate-off boxes (`Spawn::new`): a *founded* box already
/// minted its super at the terminal, so sign in with [`login_admin`].
pub fn super_admin(box_: &Node, user: &str, pass: &str) -> String {
	let body = j!({ "user": user, "pass": pass }).to_string();
	let (status, res) = request(box_.ports.auth, "POST", "/register", Some(&body), None);
	assert_eq!(status, 200, "bootstrapping the super admin:\n{res}");
	login_admin(box_, user, pass)
}

/// [`super_admin`] with [`super::SUPER`] — the bootstrap every gate-off
/// suite opens with, sourced once instead of the pair spelled ~28×
/// (docs/dedup_2026-08-30.md 2.21).
pub fn super_cookie(box_: &Node) -> String { super_admin(box_, SUPER.0, SUPER.1) }

/// [`login`] as the same super on a box already past its ceremony — a
/// [`super::founded`] box (which minted [`super::SUPER`] at the terminal)
/// or a reboot (docs/dedup_2026-08-30.md 2.21).
pub fn login_super(box_: &Node) -> String { login(box_, SUPER.0, SUPER.1) }

/// One door for everyone now — the record says what you are. Kept beside
/// [`login`] so a suite still reads "the admin signs in" where it means to.
pub fn login_admin(box_: &Node, user: &str, pass: &str) -> String {
	login(box_, user, pass)
}

pub fn login(box_: &Node, user: &str, pass: &str) -> String {
	let body = j!({ "user": user, "pass": pass }).to_string();
	let (status, res) = request(box_.ports.auth, "POST", "/login", Some(&body), None);
	assert_eq!(status, 200, "{user} logs in:\n{res}");
	cookie_of(&res)
}

/// How long a token minted here lives.
///
/// There is no env var for this: `mint` takes the box's `signin.lasts`,
/// which defaults to 24 hours. So a test that wants a TTL it can wait out
/// has to set it the way the settings page does — one group's worth
/// (docs/auth_super.md, §9), which is what the door takes.
///
/// The keeper's door, so `admin` here has to be a super's cookie.
pub fn set_max_age(box_: &Node, keeper: &str, secs: usize) {
	let (status, res) = request(
		box_.ports.auth,
		"PUT",
		"/settings",
		Some(&j!({ "group": "signin", "values": { "signin.lasts": secs } }).to_string()),
		Some(keeper),
	);
	assert!(
		status == 200 || status == 204,
		"setting the box's token TTL:\n{res}"
	);
}

/// A member of the household. The body is the `(user, pass)` tuple
/// `post_user` deserializes, which is a JSON array and not an object.
pub fn new_member(box_: &Node, admin: &str, user: &str, pass: &str) {
	let (status, res) = request(
		box_.ports.auth,
		"POST",
		"/users",
		Some(&j!([user, pass]).to_string()),
		Some(admin),
	);
	assert!(status == 200 || status == 201, "creating {user}:\n{res}");
}

pub fn revoke_member(box_: &Node, admin: &str, user: &str) {
	let (status, res) = request(
		box_.ports.auth,
		"POST",
		&format!("/users/{user}/revoke"),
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
pub fn set_password(box_: &Node, admin: &str, user: &str, pass: &str) {
	let (status, res) = request(
		box_.ports.auth,
		"PATCH",
		&format!("/users/{user}"),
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
/// `value` is the whole note but its claim: line 1 (the title), the body,
/// and any block lines — `"# Groceries\nmilk, bread\n"`. The claim is added
/// here, under a minted id, because every stored note names its own
/// (`docs/notes.md` §Identity) and a birth with no `id` in the request is
/// born under the claim it carries. A value with no line 1 is no note and
/// the owner refuses it at the birth gate, so the harness says so here.
///
/// The reply is empty on purpose: a create's id reaches the author over
/// `/stream`, not in the response body, so an HTTP-only caller writes blind
/// and looks the note up by its words. [`find_note`] is that lookup.
pub fn write_note(box_: &Node, cookie: &str, value: &str) {
	assert!(
		value.starts_with("# ") && value.ends_with('\n'),
		"a note is a title line, a body and a block: {value:?}"
	);
	let value = claimed(value, &client::proto::mint_op());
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

/// A note's bytes with its own claim in the block (`docs/notes.md`
/// §Identity): line 1, the body, then `id: <id>`. Every value a door stores
/// is this shape, and a write whose text doesn't name the note it is being
/// written as is refused.
///
/// The splice is [`client::proto::set_claim`]'s — the one the client core
/// makes when it re-mints a note, pinned against literal bytes in that
/// crate's own tests — because the shape has a rule a string concat gets
/// wrong: a claim lands *inside* the block when the value already has one
/// (a blank line would end it and turn those lines into prose). A harness
/// value is then the bytes the app really sends, by construction.
pub fn claimed(value: &str, id: &str) -> String { client::proto::set_claim(value, id) }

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
