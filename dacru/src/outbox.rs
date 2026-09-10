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

use crate::{paths, world::Action};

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
	/// the nudge the syncer waits on. The directory's name is
	/// [`paths::outbox`]'s: this module used to hold a `DIR` constant of its
	/// own and `status` a third copy of the string, which is exactly the
	/// drift D14 exists to kill.
	pub fn open(data: &Path) -> io::Result<(Self, UnboundedReceiver<()>)> {
		let journal = Journal::open(paths::outbox(data))?;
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
	///
	/// **One syscall's actions ride whole or not at all** (R14). They used
	/// to go down one line at a time and stop at the first refusal, leaving
	/// the lines before it queued: the syscall answered `ENOSPC`, and the
	/// syncer then carried out the *prefix* of a decision the program had
	/// been told didn't happen. So a refusal takes the batch's own lines
	/// back out ([`Self::roll_back`]) before it answers.
	pub fn push(&self, actions: Vec<Action>) -> Result<(), i32> {
		if actions.is_empty() {
			return Ok(());
		}
		{
			let mut journal = self.journal.lock().unwrap();
			let mut down: Vec<String> = Vec::with_capacity(actions.len());
			for action in &actions {
				let resource = format!("{RESOURCE_PREFIX}{}_{}", mint_op(), mint_op());
				let value =
					serde_json::to_string(action).expect("an action is always serializable");
				match journal.push(&resource, &value, None) {
					Ok(op) => down.push(op),
					Err(err) => {
						warn!("Couldn't journal a save: {err}");
						Self::roll_back(&mut journal, &down);
						return Err(if err.kind() == io::ErrorKind::StorageFull {
							libc::ENOSPC
						} else {
							libc::EIO
						});
					},
				}
			}
		}
		if self.nudge.send(()).is_err() {
			warn!("The wire half is gone; the save is on disk for the next mount.");
			return Err(libc::EIO);
		}
		Ok(())
	}

	/// The lines a refused batch had already got down, taken back out.
	///
	/// A `Dropped` ack leaves the journal's own memory of the op first and
	/// writes the ack line second, so the syncer of *this* mount can never
	/// see the prefix again even when the ack line itself won't land — which
	/// is exactly the case that got us here, a disk with no room on it. What
	/// a crash in that window leaves behind is a queued prefix the next mount
	/// would carry out; the actions are idempotent value writes and the
	/// world already holds every one of them, so it converges — but it is the
	/// one seam where "whole or not at all" is best-effort, and it is named
	/// rather than papered over.
	fn roll_back(journal: &mut Journal, down: &[String]) {
		for op in down {
			if let Err(err) = journal.ack(op, Outcome::Dropped, None) {
				warn!("Couldn't take a half-queued save back out ({err}).");
			}
		}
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

	/// What the queued lines cost against a budget, for the test that sets one.
	#[cfg(test)]
	fn held(&self) -> u64 { self.journal.lock().unwrap().held_bytes() }

	/// [`Self::open`] with a byte budget on the journal — the one way to make
	/// a line refuse on demand, which is what R14's test needs.
	#[cfg(test)]
	fn open_with_quota(
		data: &Path,
		bytes: u64,
	) -> io::Result<(Self, UnboundedReceiver<()>)> {
		let journal = Journal::open(paths::outbox(data))?.with_quota(bytes);
		let (nudge, nudges) = unbounded_channel();
		Ok((
			Self {
				journal: Arc::new(Mutex::new(journal)),
				nudge,
			},
			nudges,
		))
	}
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

	/// R14: one syscall's actions used to go down one line at a time and
	/// stop where the disk did — the syscall answered an error and the
	/// syncer carried out the lines before it anyway. The batch takes its
	/// own lines back out now, so a refused push leaves nothing queued and
	/// nothing to carry.
	#[test]
	fn a_batch_that_cant_land_whole_leaves_nothing_behind() {
		// What one line of this shape costs, measured rather than guessed
		let measure = TmpDir::new("dacru_outbox", "one_line");
		let (sizer, _keep) = Outbox::open(&measure).unwrap();
		sizer.push(vec![save("babab")]).unwrap();
		let line = sizer.held();
		assert!(line > 0, "a queued line costs something");

		let dir = TmpDir::new("dacru_outbox", "torn_batch");
		// Room for two lines of that size, and a batch of three
		let (outbox, mut nudges) = Outbox::open_with_quota(&dir, line * 2).unwrap();
		let batch = vec![save("babab"), save("dabab"), save("fabab")];
		assert!(outbox.push(batch).is_err(), "the disk said no");
		assert_eq!(outbox.pending_count(), 0, "…so nothing is queued");
		assert!(outbox.next().is_none(), "and there is nothing to carry");
		assert!(nudges.try_recv().is_err(), "nobody was told there was news");

		// And a batch that fits still rides whole
		assert_eq!(outbox.push(vec![save("gabab")]), Ok(()));
		assert_eq!(outbox.pending_count(), 1);
		assert_eq!(outbox.next().unwrap().1, save("gabab"));
	}

	/// D14: `status` sums the journals [`paths::journal_dirs`] names, and this
	/// is one of them. The pin used to be a string comparison against a `DIR`
	/// constant of our own (in `main.rs`, the only place that could see both
	/// halves); now there is one spelling, so the honest question is the
	/// behavioural one — a queued save really shows up where the reader looks
	/// for it.
	#[test]
	fn the_outbox_is_the_directory_the_paths_table_names() {
		let dir = TmpDir::new("dacru_outbox", "paths");
		let (outbox, _nudges) = Outbox::open(&dir).unwrap();
		outbox.push(vec![save("babab")]).unwrap();

		let listed = paths::journal_dirs(&dir);
		let (name, at) = listed
			.iter()
			.find(|(_, at)| *at == paths::outbox(&dir))
			.unwrap_or_else(|| {
				panic!(
					"journal_dirs names {:?} — none of them is the outbox",
					listed.iter().map(|(name, _)| *name).collect::<Vec<_>>()
				)
			});
		assert_eq!(*name, "outbox", "the label is the directory on disk");
		assert!(at.is_dir(), "…and opening the outbox made it");
		assert_eq!(
			Journal::open(at).unwrap().pending_count(),
			1,
			"a reader counting that directory sees the queued save"
		);
	}
}
