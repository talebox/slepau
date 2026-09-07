//! The chunk room's outbox: what a syscall decided, on disk before the
//! syscall answers.
//!
//! An `fsync` or a last close used to answer OK once its [`Action`] sat
//! on an in-memory channel to the wire half — durable only when the
//! syncer got round to it (minutes, under a rate limit), never if that
//! thread had died: a closed channel was `.ok()`'d, success forever, no
//! badge. The ack was a promise the process couldn't keep (DACRU-3).
//!
//! Now the FUSE thread appends the action here first — one fsync'd line
//! in a [`Journal`] of its own, the shape the tree room already uses —
//! and only then answers. The channel that remains is a nudge; the syncer
//! reads the actions back from the journal, oldest first, and clears each
//! once it has carried it out. A mount that starts finds what the last
//! one didn't get to. This is the shape the D9 rewrite keeps: the journal
//! is the ack, the syncer owns the wire.

use std::{
	io,
	path::Path,
	sync::{Arc, Mutex},
};

use client::{
	journal::{Journal, Outcome},
	proto::mint_op,
};
use log::warn;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::world::Action;

/// Under the data dir, beside `journal/` and `tree-journal/`.
pub const DIR: &str = "outbox";

/// Every line's resource starts with this; the rest is minted, so no two
/// actions ever coalesce — each one is its own save.
const RESOURCE_PREFIX: &str = "dacru/outbox/";

/// Both ends of the seam: the fs side pushes, the syncer reads back.
#[derive(Clone)]
pub struct Outbox {
	journal: Arc<Mutex<Journal>>,
	nudge: UnboundedSender<()>,
}

impl Outbox {
	/// Opens `data/outbox` — replaying what a previous mount left — and
	/// the nudge the syncer waits on.
	pub fn open(data: &Path) -> io::Result<(Self, UnboundedReceiver<()>)> {
		let journal = Journal::open(data.join(DIR))?;
		let (nudge, nudges) = unbounded_channel();
		Ok((
			Self {
				journal: Arc::new(Mutex::new(journal)),
				nudge,
			},
			nudges,
		))
	}

	/// Every action durable, then the nudge. `ENOSPC`/`EIO` when a line
	/// won't land; `EIO` when nobody is there to carry them — the lines
	/// are on disk for the next mount, but this one can't send, and an
	/// honest error beats a silent success.
	pub fn push(&self, actions: Vec<Action>) -> Result<(), i32> {
		if actions.is_empty() {
			return Ok(());
		}
		{
			let mut journal = self.journal.lock().unwrap();
			for action in &actions {
				let resource = format!("{RESOURCE_PREFIX}{}_{}", mint_op(), mint_op());
				let value =
					serde_json::to_string(action).expect("an action is always serializable");
				journal.push(&resource, &value, None).map_err(|err| {
					warn!("Couldn't journal a save: {err}");
					if err.kind() == io::ErrorKind::StorageFull {
						libc::ENOSPC
					} else {
						libc::EIO
					}
				})?;
			}
		}
		if self.nudge.send(()).is_err() {
			warn!("The wire half is gone; the save is on disk for the next mount.");
			return Err(libc::EIO);
		}
		Ok(())
	}

	/// The oldest action not yet carried out, with the op to [`Self::done`]
	/// it under. Stays the same until it's done — the syncer is the one
	/// reader, in order.
	pub fn next(&self) -> Option<(String, Action)> {
		let mut journal = self.journal.lock().unwrap();
		loop {
			let entry = journal.next_unsent()?.clone();
			match serde_json::from_str::<Action>(&entry.value) {
				Ok(action) => return Some((entry.op, action)),
				Err(_) => {
					warn!(
						"A queued save wasn't readable, letting it go ({}).",
						entry.op
					);
					journal.ack(&entry.op, Outcome::Dropped, None).ok();
				},
			}
		}
	}

	/// Carried out: the line leaves the journal.
	pub fn done(&self, op: &str) {
		self
			.journal
			.lock()
			.unwrap()
			.ack(op, Outcome::Applied, None)
			.ok();
	}

	/// Saves still waiting for the wire half.
	pub fn pending_count(&self) -> usize { self.journal.lock().unwrap().pending_count() }
}

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;

	use super::*;

	fn save(id: &str) -> Action {
		Action::Write {
			resource: format!("chunks/{id}/value"),
			value: "# Hi\n".into(),
			base: None,
		}
	}

	/// DACRU-3: the syncer is dead (its end of the nudge is gone). The
	/// save is on disk anyway, the syscall hears EIO instead of a success
	/// nobody will honour, and the next mount finds the line.
	#[test]
	fn a_dead_syncer_cant_black_hole_a_save() {
		let dir = TmpDir::new("dacru_outbox", "dead_syncer");
		let (outbox, nudges) = Outbox::open(&dir).unwrap();
		drop(nudges);
		assert_eq!(
			outbox.push(vec![save("babab")]),
			Err(libc::EIO),
			"nobody will send it: say so"
		);
		assert_eq!(outbox.pending_count(), 1, "…but it's on disk");
		drop(outbox);

		// The next mount
		let (outbox, _nudges) = Outbox::open(&dir).unwrap();
		let (op, action) = outbox.next().expect("the save survived the restart");
		assert_eq!(action, save("babab"));
		outbox.done(&op);
		assert!(outbox.next().is_none());
		assert_eq!(outbox.pending_count(), 0);
	}

	/// The ack is the journal: a live syncer is nudged after the lines are
	/// down, reads them back in order, and clears each as it goes.
	#[test]
	fn the_line_is_down_before_the_nudge() {
		let dir = TmpDir::new("dacru_outbox", "live");
		let (outbox, mut nudges) = Outbox::open(&dir).unwrap();
		assert_eq!(outbox.push(vec![]), Ok(()));
		assert!(nudges.try_recv().is_err(), "nothing to say about nothing");

		let rm = Action::Delete { id: "dabab".into() };
		assert_eq!(outbox.push(vec![save("babab"), rm.clone()]), Ok(()));
		assert_eq!(outbox.pending_count(), 2);
		assert!(nudges.try_recv().is_ok(), "the nudge comes after the lines");

		let (op1, first) = outbox.next().unwrap();
		assert_eq!(first, save("babab"));
		assert_eq!(
			outbox.next().unwrap().0,
			op1,
			"the same one until it's done"
		);
		outbox.done(&op1);
		let (op2, second) = outbox.next().unwrap();
		assert_eq!(second, rm);
		outbox.done(&op2);
		assert!(outbox.next().is_none());
	}
}
