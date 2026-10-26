//! One spelling of a door's cold-build wait.
//!
//! Two doors ask for a build the box has not made yet, and both have to
//! decide what to do with the connection while it happens —
//! `ends::media_get`'s versioned path (a picture a person opened: worth
//! holding on for, when it is the *stage's* own look) and `attic::thumb` (a
//! grid cell: one of hundreds sharing the same six connections, worth nothing
//! held, however fast the build is). The queueing, the caller's own callback,
//! and the answers a delete or a service that is going away leave the waiter
//! are the same in both doors, so they live here; [`Wait`] is the one thing
//! the two disagree about — and even that disagreement is the ask's own
//! (`docs/room.md` §6: a grid cell never holds a connection, the viewer door
//! is the only place a person waits on a build).

use common::utils::{DbError, LockRecover, LockedAtomic};
use tokio::sync::{mpsc, oneshot};

use super::{
	DB, plan,
	task::Task,
	version::{Max, Version, VersionReference},
};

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
	/// timeout. [`HOLD`] bounds the hold itself, so a prediction that was
	/// wrong answers the same way instead of meeting the proxy's `504`. The
	/// *stage's* own looks — the bare default, a video stage's `1000_2` — are
	/// these ([`media_wait`]).
	Viewer,
	/// A cell in a dense grid: hold nothing. One cell is one of hundreds on
	/// the same six connections, so every cold ask is queued at a viewer's
	/// priority and answered `202 + Retry-After` for the client to ask
	/// again. The predicted build is a *second* here, not the minutes
	/// `LONG_BUILD_SECS` guards against — but waiting even that second per
	/// cell is what turns a two-hundred-cell window into a minute of blank
	/// cells, and the queue behind it is what a browser cannot see. Every ask
	/// at the thumb door is one of these, and so is every grid rung at the
	/// media door ([`media_wait`], `web/common/utils/media.js`'s `POSTER_Q`).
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

/// The gallery's own rung, as a side in pixels: `500_2` — what the room's
/// poster asks name (`web/common/utils/media.js`'s `POSTER_Q`: the tile, the
/// strip, the mini) and the biggest look a grid ever paints. It is the line
/// between a grid's ask and a stage's, at the media door.
pub const GRID_RUNG: usize = 500;

/// Is this version a *grid's* ask? The rung decides, the way every ask at the
/// thumb door is a grid's (`attic::thumb` never holds): `max=N_2` is an area
/// bound whose side `N` walks the planner's ladder, so the gallery's own rung
/// is where a tile asks — the bare default, a video stage's `1000_2` and an
/// image's `2000_2` are above it, and those are the looks a person opened.
fn grid_sized(version: &Version) -> bool {
	match version.max {
		Some(Max::Area(a)) => (a as f64).sqrt() <= GRID_RUNG as f64,
		// A `WxH` bound: the longer side is what walks the rungs, so it is
		// the one the line is read off
		Some(Max::Absolute(x, y)) => x.max(y).is_none_or(|side| side <= GRID_RUNG),
		None => false,
	}
}

/// Which wait a *versioned* ask at the media door gets — the ask's own
/// business, the thumb door's rule applied to the other door. A grid rung
/// (the gallery's 500 and below) queues; anything above it is the stage's own
/// look and holds, exactly as `media_get` always did.
pub fn media_wait(version: &Version) -> Wait {
	if grid_sized(version) {
		Wait::Cell
	} else {
		Wait::Viewer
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

/// How long a *held* connection may actually hold, whatever the planner
/// predicted. The proxy in front gives up at 300 s (`scripts/nginx.nu`'s
/// `proxy_read_timeout`; the route's own ceiling is 600 s), so a door that
/// waits past it answers nobody: the client sees nginx's `504` instead of the
/// door's honest `202 + Retry-After`. Ten seconds under, which is room to
/// write that answer.
pub const HOLD: std::time::Duration = std::time::Duration::from_secs(290);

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
	match tokio::time::timeout(HOLD, receiver).await {
		Ok(Ok(Ok(()))) => Ok(Waited::Built),
		Ok(Ok(Err(DbError::NotFound))) => Err(Unbuilt::Deleted),
		Ok(Ok(Err(e))) => Err(Unbuilt::Failed(e)),
		// The far end went away: a box on its way down, not a door that should
		// wait for ever.
		Ok(Err(_)) => Err(Unbuilt::NoService),
		// The build outlasted the door's patience: answer "come back" while the
		// task keeps running, so the retry lands on a build already in flight
		// rather than on the proxy's `504`.
		Err(_) => Ok(Waited::ComeBack(eta)),
	}
}
