//! One rule for a poisoned lock: **take it anyway, and say so once.**
//!
//! Every `Mutex` in dacru used to be taken with `.lock().unwrap()` — about
//! a hundred of them, seventy-odd in the mount's kernel door alone (R10).
//! That spelling turns any panic anywhere into the end of the mount: the
//! thread that panicked poisons whatever it was holding, and the *next*
//! thread to want that lock unwraps an `Err` and panics too. On the FUSE
//! thread, a panic is not an error path — it unwinds out of fuser's
//! dispatch loop, the process exits, and the kernel is left holding a
//! mount that answers nothing until somebody runs `fusermount -u`. One
//! bad note, one arithmetic slip in a room, and every open file under
//! `~/talebox` turns to stone.
//!
//! So dacru recovers. That is not a shrug — it is the same claim the rest
//! of the crate already makes about where the truth lives:
//!
//! - **What a lock guards here is a projection, not a record.** The world,
//!   the rooms, the inode mints, the listing caches: every one of them is
//!   rebuilt from `cache.json` and the wire on the next remount. Half-
//!   written *state* is a wrong answer to one syscall; it is not a lost
//!   note.
//! - **The durable half never sits behind one of these locks.** Writes are
//!   acked only once they are `fsync`'d into a journal — "the ack is the
//!   journal" (`docs/dacru.md`) — and the journal's own writer is not a
//!   thing this helper hands out. A panic mid-`push` loses the *call*, and
//!   the caller is told; it cannot lose a line the caller was told landed.
//! - **A wedged mount is the worse failure.** Answering EIO for one path
//!   is a bug report. Dying with the kernel still mounted is a machine the
//!   user has to go rescue, and it takes every other app's open fds with
//!   it.
//!
//! [`LockOk::lock_ok`] is therefore the only spelling in production code.
//! Tests keep `.lock().unwrap()` on purpose: in a test a poisoned lock is
//! a *finding*, and it should be loud.
//!
//! **That exemption is deliberate and it is not a leftover.** A repo-wide
//! count of raw guard takes finds ~70 in dacru; every one of them is in a
//! `#[cfg(test)]` block or in `door.rs`, the scripted door that is
//! itself test-only. When the clippy gate lands (`docs/ram.md`, G2) and
//! it is asked to lint test targets too, what dacru owes it is one
//! `#![allow(clippy::disallowed_methods)]` per test module — not a
//! conversion. Converting them would delete the loudness this note exists
//! to keep.
//!
//! This is `common::utils::MutexRecover::mlock`'s rule with two things
//! `mlock` doesn't do — the once-per-poisoning line, and clearing the
//! flag — and it is spelled here rather than borrowed because dacru is a
//! client, not a slepau: it links `client`, and `common` only as a
//! dev-dependency (see its `Cargo.toml`, and the line above it saying so).

use std::sync::{Mutex, MutexGuard};

/// Take a lock, poisoned or not.
///
/// Implemented for every [`Mutex`], so the call site reads
/// `self.world.lock_ok()` where it used to read `self.world.lock()
/// .unwrap()` — the same shape, without the cliff.
pub trait LockOk<T: ?Sized> {
	/// The guard, whatever the last holder did with it.
	#[track_caller]
	fn lock_ok(&self) -> MutexGuard<'_, T>;
}

impl<T: ?Sized> LockOk<T> for Mutex<T> {
	#[track_caller]
	fn lock_ok(&self) -> MutexGuard<'_, T> {
		match self.lock() {
			Ok(guard) => guard,
			Err(poisoned) => {
				// Said once per poisoning, not once per acquisition: clearing
				// the flag is what keeps a wedged room from filling the log
				// with the same line at syscall rate. The panic that set it
				// has already printed its own backtrace.
				log::warn!(
					"a lock on {} was left poisoned by a panic ({}) — carrying on with \
					 what's there; your notes are in the journal, not in here.",
					std::any::type_name::<T>(),
					std::panic::Location::caller()
				);
				self.clear_poison();
				poisoned.into_inner()
			},
		}
	}
}

#[cfg(test)]
mod tests {
	use std::sync::{Arc, Mutex};

	use super::*;

	/// The whole point: a panic while holding a lock does not take the
	/// next holder with it.
	#[test]
	fn a_poisoned_lock_still_hands_out_its_guard() {
		let shared = Arc::new(Mutex::new(vec!["before".to_string()]));
		let held = shared.clone();
		let died = std::thread::spawn(move || {
			let mut guard = held.lock_ok();
			guard.push("mid-write".into());
			panic!("something went wrong while holding the lock");
		});
		assert!(died.join().is_err(), "the thread really did panic");

		assert!(shared.is_poisoned(), "…and really did poison the lock");
		let mut guard = shared.lock_ok();
		assert_eq!(guard.len(), 2, "the half-written state is still readable");
		guard.push("after".into());
		drop(guard);
		assert!(
			!shared.is_poisoned(),
			"the flag is cleared, so the line is said once and not per syscall"
		);
		assert_eq!(shared.lock_ok().len(), 3, "and the lock still works");
	}
}
