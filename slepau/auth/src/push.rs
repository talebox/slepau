//! The push registry: which endpoint wakes whom, and who is an admin.
//!
//! auth's third publication, beside [`crate::revoke`] and
//! [`crate::device`], and written the same way for the same reason — the
//! box's home is the one place every slepau on it resolves identically
//! ([`common::home::file`]), and a file with an mtime is a projection every
//! process can read without asking auth anything. [`common::push`] is the
//! reader.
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
//! body. They belong in the box's own home and nowhere a screen or a log
//! can see them.

use std::fs;

use common::push::Registration;
use log::error;

/// Writes the registry out through [`common::init::write_atomic`] — the
/// box's one tmp-then-rename, which fsyncs the bytes and the directory, so a
/// power cut cannot leave half a registry where a whole one was.
///
/// Best-effort in the same way and for the same reason: a file we failed to
/// write is logged and never propagated, because the DB already holds the
/// devices this is only a projection of. The cost of losing it is that
/// nobody's phone is rung until the next enrolment — which is the floor
/// this whole feature sits on anyway.
pub fn publish(rows: Vec<Registration>) {
	let file = common::push::path();
	if let Some(parent) = file.parent().filter(|p| !p.as_os_str().is_empty()) {
		fs::create_dir_all(parent).ok();
	}
	let data = serde_json::to_string(&rows).unwrap();
	if let Err(err) = common::init::write_atomic(&file, data.as_bytes()) {
		error!("Writing {}: {err}", file.display());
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
	match fs::read(common::push::path()) {
		Ok(bytes) => serde_json::from_slice(&bytes).expect("push.json is a list of rows"),
		Err(_) => vec![],
	}
}
