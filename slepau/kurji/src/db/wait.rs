//! One spelling of a door's cold-build wait.
//!
//! Two doors ask for a build the box has not made yet, and both have to
//! decide what to do with the connection while it happens —
//! `ends::media_get`'s versioned path (the browse flow: one picture a
//! person is looking at, worth holding on for) and `attic::thumb` (a grid
//! cell: one of hundreds sharing the same six connections, worth nothing
//! held, however fast the build is). The queueing, the caller's own
//! callback, and the answers a delete or a service that is going away leave
//! the waiter are the same in both doors, so they live here; [`Wait`] is
//! the one thing the two disagree about.

use common::utils::{DbError, LockRecover, LockedAtomic};
use tokio::sync::{mpsc, oneshot};

use super::{DB, plan, task::Task, version::VersionReference};

/// How long a door will hold a connection for a cold build.
///
/// The predicted seconds come from the planner ([`DB::build_eta`], one
/// number for the whole ladder), and the policy is *who is asking* — which
/// is the honest reason the two doors differ, not a tuning knob.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
	/// A viewer of one picture: hold the connection for a build predicted
	/// under [`plan::LONG_BUILD_SECS`]; a longer one is queued and answered
	/// `202 + Retry-After` instead of holding toward the route's 600 s
	/// timeout. `media_get`'s rule, unchanged.
	Viewer,
	/// A cell in a dense grid: hold nothing. One cell is one of hundreds on
	/// the same six connections, so every cold ask is queued at a viewer's
	/// priority and answered `202 + Retry-After` for the client to ask
	/// again. The predicted build is a *second* here, not the minutes
	/// `LONG_BUILD_SECS` guards against — but waiting even that second per
	/// cell is what turns a two-hundred-cell window into a minute of blank
	/// cells, and the queue behind it is what a browser cannot see.
	Cell,
}

impl Wait {
	/// The predicted build time past which this door says "come back"
	/// instead of holding.
	fn sheds_past(self) -> f32 {
		match self {
			Wait::Viewer => plan::LONG_BUILD_SECS,
			Wait::Cell => 0.,
		}
	}
}

/// The answer to a cold build's wait.
pub enum Waited {
	/// The build answered: the version is ready, and the door resolves it
	/// again (a build can land and still not be the shape the door serves).
	Built,
	/// Queued behind us, not this connection's to wait on: the door should
	/// say come back in about this many seconds.
	ComeBack(f32),
}

/// Why a wait ended without a build. Each door renders these its own way —
/// `media_get` has a sentence and a status for each, the thumb door's
/// contract is that "couldn't" and "won't" both mean the glyph — but the
/// distinctions are the queue's, so they are made here once.
pub enum Unbuilt {
	/// The conversion service is gone: shutting down, so nothing will run
	/// this build.
	NoService,
	/// The record was deleted while it built (`DB::purge_tasks` answers its
	/// waiters rather than leaving them holding).
	Deleted,
	/// A build that ran and failed, with its own sentence.
	Failed(DbError),
}

/// Queue this build and wait for it — or, when the planner predicts past
/// the door's patience, queue it and say roughly when to come back.
///
/// The task carries the caller's own channel, so a build that finishes
/// answers the person waiting on it, and a delete or a shutdown answers
/// them too rather than holding the connection to the route's timeout. A
/// "come back" is not on the other foot: the build is queued either way,
/// at a viewer's priority.
pub async fn build_or_come_back(
	db: &LockedAtomic<DB>,
	task_tx: &mpsc::Sender<Task>,
	_ref: VersionReference,
	wait: Wait,
) -> Result<Waited, Unbuilt> {
	let eta = db.rlock().build_eta(_ref.id, &_ref.version);
	if eta > wait.sheds_past() {
		db.wlock().queue_build(10, _ref);
		return Ok(Waited::ComeBack(eta));
	}
	let (sender, receiver) = oneshot::channel();
	// Not `queue_build`: this task carries the caller's channel, so the
	// build answers the person waiting on it. The channel is also the only
	// way to know there *is* a service to run it — `task_rx`'s far end
	// lives in `conversion_service`, and a dropped one is a box on its way
	// down, not a door that should wait for ever.
	let task = Task::from((10, _ref.clone(), sender));
	if task_tx.send(task).await.is_err() {
		return Err(Unbuilt::NoService);
	}
	match receiver.await {
		Ok(Ok(())) => Ok(Waited::Built),
		Ok(Err(DbError::NotFound)) => Err(Unbuilt::Deleted),
		Ok(Err(e)) => Err(Unbuilt::Failed(e)),
		Err(_) => Err(Unbuilt::NoService),
	}
}
