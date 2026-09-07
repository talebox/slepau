//! The push registry: which endpoint wakes whom, and who is an admin.
//!
//! auth's third publication, beside [`crate::revoke`] and
//! [`crate::device`], and written the same way for the same reason —
//! `keys/` is the one folder every slepau on the box already resolves
//! identically, and a file with an mtime is a projection every process can
//! read without asking auth anything. [`common::push`] is the reader.
//!
//! **`admin` rides along because auth is the only service that knows
//! roles.** That one field is what turns "wake the admins" into a filter on
//! a row instead of a service-to-service question, and it cannot go stale:
//! every demotion revokes (`docs/auth_roles.md`, Decision 4), a revocation
//! clears the member's devices, and a cleared device has no endpoint left
//! to ring. The person enrols again at their next login, as themselves.
//!
//! The rows hold bare endpoints, which are capability URLs — anyone with
//! one can ring that phone, and nothing else, since the wake carries no
//! body. They belong in `keys/` and nowhere a screen or a log can see
//! them.

use std::{fs, path::Path};

use common::push::{PUSH_PATH, Registration};
use log::error;

/// Writes the registry out, tmp-then-rename like [`crate::device::publish`].
///
/// Best-effort in the same way and for the same reason: a file we failed to
/// write is logged and never propagated, because the DB already holds the
/// devices this is only a projection of. The cost of losing it is that
/// nobody's phone is rung until the next enrolment — which is the floor
/// this whole feature sits on anyway.
pub fn publish(rows: Vec<Registration>) {
	let path = PUSH_PATH.as_str();
	if let Some(parent) = Path::new(path).parent() {
		fs::create_dir_all(parent).ok();
	}
	let tmp = format!("{path}.tmp");
	let data = serde_json::to_string(&rows).unwrap();
	if let Err(err) = fs::write(&tmp, &data).and_then(|()| fs::rename(&tmp, path)) {
		error!("Writing {path}: {err}");
	}
}

/// The registry as it stands **on disk**, for the tests that assert what
/// this crate published.
///
/// Read here rather than through [`common::push::registrations`] on
/// purpose: that one answers off an mtime cache it refreshes at most once a
/// second, which is right for a pusher and wrong for a test that just
/// enrolled a phone and wants to see the row.
#[cfg(test)]
pub fn published() -> Vec<Registration> {
	match fs::read(PUSH_PATH.as_str()) {
		Ok(bytes) => serde_json::from_slice(&bytes).expect("push.json is a list of rows"),
		Err(_) => vec![],
	}
}
