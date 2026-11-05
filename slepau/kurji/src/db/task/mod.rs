use std::{
	collections::HashMap,
	hash::{Hash, Hasher},
	time::{Duration, Instant},
};

use common::{
	socket::{ResourceMessage, SocketMessage},
	utils::{DbError, LockRecover, LockedAtomic},
};
use log::{info, warn};
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, mpsc, oneshot, watch};

use super::{
	DB, Media,
	probe::SourceKind,
	version::{VersionReference, VersionString},
};

pub mod convert;

use convert::Converted;

#[derive(Default, Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
pub struct TaskCriteria(String);
impl TaskCriteria {
	pub fn matches(&self, media: &Media) -> bool {
		if media.meta._type.starts_with(&self.0) {
			return true;
		}
		// The mime can be empty or lying (an svg uploaded as `text/plain` —
		// see `SourceKind::agrees_with`); the probe still knows the family,
		// and the family is what a criteria names. Without this, such a file
		// never gets a default version and its details view serves raw bytes
		// no element can render.
		media
			.meta
			.probe
			.as_ref()
			.and_then(|p| p.kind.mime_family())
			.is_some_and(|family| family.starts_with(&self.0))
	}
	/// How specific this criteria is. `audio` and `audio/mpeg` both match an
	/// mp3, and picking the winner by hash order would be a coin flip.
	pub fn specificity(&self) -> usize { self.0.len() }
}

fn is_false(b: &bool) -> bool { !(*b) }

#[derive(Default, Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
/// Holds data that that defines task initialization parameters
pub struct TaskQuery {
	pub version: VersionString,
	#[serde(skip_serializing_if = "is_false")]
	pub replace: bool,
}

pub type TaskOneshot = oneshot::Sender<Result<(), DbError>>;

#[derive(Default, Debug)]
pub struct Task {
	pub priority: usize,
	pub _ref: VersionReference,
	pub callbacks: Vec<TaskOneshot>,
	pub started: Option<Instant>,
	pub replace: bool,
	/// What this build costs in conversion slots, priced once at enqueue
	/// ([`Task::price`]) — and the parsed request it was priced from.
	///
	/// `pick_task` used to re-derive both for every candidate on every
	/// fill loop — a per-media lock plus a `VersionString → Version` serde
	/// round trip each — which on a 500-deep backlog is a full pass of
	/// both per spawned task, under the global write guard (the hardening
	/// plan's P11). Neither the record's probe nor the request moves while
	/// the task waits, so the number is settled the moment it lands.
	pub weight: usize,
	/// The slot budget `weight` was priced against — `available_cpus()`
	/// in every running box, so the cached price is always the right one
	/// there. A caller asking about a *different* budget (the scheduler's
	/// own tests, which pin the arithmetic at a fixed cpu count) gets a
	/// fresh price instead of a stale one.
	pub priced_for: usize,
	/// When this task first landed in the queue — the starvation warning's
	/// clock ([`starved`]). Merging keeps the oldest: the person waiting is
	/// the one who has waited longest.
	pub queued_at: Option<Instant>,
}

impl Task {
	/// Prices this task against the box it will run on. Called by
	/// [`DB::queue`] the moment the task lands, so the fill loop only ever
	/// reads the number.
	pub(crate) fn price(&mut self, db: &DB) {
		self.priced_for = available_cpus();
		self.weight = task_weight(db, &self._ref, self.priced_for);
	}
}
impl From<(usize, VersionReference)> for Task {
	fn from((priority, _ref): (usize, VersionReference)) -> Self {
		Self {
			priority,
			_ref,
			..Default::default()
		}
	}
}
impl From<(usize, VersionReference, TaskOneshot)> for Task {
	fn from((priority, _ref, callback): (usize, VersionReference, TaskOneshot)) -> Self {
		Self {
			priority,
			_ref,
			callbacks: vec![callback],
			..Default::default()
		}
	}
}
impl Hash for Task {
	fn hash<H: Hasher>(&self, state: &mut H) { self._ref.hash(state); }
}

/// The raster a conversion slot buys, in source pixels (MEDIA-3).
///
/// A still is decoded whole — RGBA, 4 bytes a pixel — and the webp
/// encoder takes a second full copy, so a decode peaks near 8 bytes a
/// pixel: 16 MP is ~128 MB, and a budget of `cpus` slots bounds the
/// aggregate at cpus × 128 MB — 2 GB on a 16-core box, where the plan
/// ceiling (`plan::MAX_SOURCE_PIXELS`, 250 MP) costs every slot. More
/// cores buy more concurrent decodes because they come with more memory.
/// Before this every raster cost one slot: sixteen 2 GB decodes at once,
/// and the OOM the per-decode limit exists to prevent.
pub const SLOT_PIXELS: u64 = 16_000_000;

/// The conversion-slot budget: `std::thread::available_parallelism()` is the
/// std answer to how many threads can run here — it reads the affinity mask
/// and the cgroup CPU limit, so a container- or taskset-capped box is sized
/// by what it may really use — and it needs no dependency. It replaces
/// `num_cpus::get()` (the same logical-cpu question) and keeps the same floor
/// of one when even std can't size the box.
fn available_cpus() -> usize {
	std::thread::available_parallelism().map_or(1, |n| n.get())
}

/// How many conversion slots a task takes.
///
/// ffmpeg self-threads, so N video tasks at 1 slot each means N×cpus threads
/// of oversubscription. A real audio/video encode is charged (and given, as
/// `-threads`) a share of the box; a single frame grab is one decode and
/// takes one slot. A still is priced by its pixels ([`SLOT_PIXELS`]) —
/// at least one slot, never more than the box has, so it still runs.
fn task_weight(db: &DB, _ref: &VersionReference, cpus: usize) -> usize {
	let Some(media) = db.get(_ref.id) else {
		return 1;
	};
	let media = media.rlock();
	let kind = media
		.meta
		.probe
		.as_ref()
		.map(|p| p.kind)
		.unwrap_or_else(|| SourceKind::from_mime(&media.meta._type));
	let version = _ref.version.to_version().ok();
	let targets_image = version
		.as_ref()
		.and_then(|v| v._type.as_deref())
		.is_some_and(|t| t.starts_with("image"));
	// A storyboard sheet's output is one image, but building it decodes the whole
	// media — it's priced as the encode it really is
	let sprite = version.is_some_and(|v| v.sprite.is_some());
	match kind {
		SourceKind::Video | SourceKind::Audio if !targets_image || sprite => {
			(cpus / 4).max(1)
		},
		// Decoded whole whatever the target — a raw's intermediate is the
		// full frame too. Unprobed is the old price of one: the probe
		// sweep sizes it before long
		SourceKind::Raster | SourceKind::Raw => {
			let pixels = media.meta.probe.as_ref().map_or(0, |p| p.pixels());
			(pixels.div_ceil(SLOT_PIXELS) as usize).clamp(1, cpus.max(1))
		},
		_ => 1,
	}
}

/// How long a queued task may sit unschedulable before the log says so.
///
/// Picking nothing is the ordinary state of a busy box — the queue holds
/// more than fits, by design — so the warning is about *duration*, not about
/// a refusal: half a minute is past any healthy wait for a slot, and a task
/// still refused then is either behind a slot that will not be released or
/// behind arithmetic that is wrong.
const STARVED_AFTER: Duration = Duration::from_secs(30);
/// How often that warning repeats while the queue stays stuck — a box that
/// is merely busy must not fill the journal, a wedged one must not go quiet.
const STARVED_REPEAT: Duration = Duration::from_secs(60);
/// How often the queue's own meter speaks while the queue holds anything.
const STATS_EVERY: Duration = Duration::from_secs(60);

/// What a candidate costs, on this box: its cached price when it was priced
/// for this budget, a fresh price when a test asked about another one.
fn price(db: &DB, task: &Task, cpus: usize) -> usize {
	if task.priced_for == cpus {
		task.weight
	} else {
		task_weight(db, &task._ref, cpus)
	}
}

/// Whether a price fits the budget as it stands — [`pick_task`]'s one rule,
/// read by the scheduler, the starvation warning and the queue's meter so the
/// three cannot disagree about what "cannot run" means.
///
/// `used` is the conversion slots in flight and `background` is the
/// derivation round's own ([`DB::derive_in_flight`]): real work, but not a
/// conversion, so it is charged against every price except the whole box's.
///
/// **A task priced `cpus` may take its slots from the round.** The round is
/// background work and a queued build is a person waiting, so a full-weight
/// task must not be starvable by a pass that is merely alive. The memory
/// argument says it costs no more than a core: a decode that needs every
/// slot runs alone however much the round holds, so the aggregate bound
/// ([`SLOT_PIXELS`] × cpus) is untouched — the oversubscription is one slot
/// of cpu, not one of memory. It may not take its slots from a *conversion*:
/// that one has its own promise, and its memory.
fn fits(weight: usize, used: usize, background: usize, cpus: usize) -> bool {
	weight <= cpus.saturating_sub(used + background) || (used == 0 && weight == cpus)
}

/// The next unstarted task that fits the free budget — the whole
/// concurrency cap, in one place.
///
/// A burst of 500 on-demand asks (one attic dir listing's thumbs) queues 500
/// tasks, but only what fits `cpus` ever runs at once. The walk reads each
/// candidate's cached price ([`price`]) — no per-media lock, no serde, no
/// planner (the hardening plan's P11).
fn pick_task(
	db: &DB,
	used: usize,
	background: usize,
	cpus: usize,
) -> Option<(VersionReference, usize)> {
	// A full budget starts nothing — say so without walking a (possibly
	// hundreds-long) backlog weighing every candidate on the way
	if cpus.saturating_sub(used + background) == 0 && used > 0 {
		return None;
	}
	db.task_queue
		.iter()
		.filter(|t| t.started.is_none())
		.map(|t| (t, price(db, t, cpus)))
		.find(|(_, weight)| fits(*weight, used, background, cpus))
		.map(|(t, weight)| (t._ref.to_owned(), weight))
}

/// The task that has waited longest past [`STARVED_AFTER`] for a slot it
/// still cannot get — the one line an undrainable queue owes the log.
fn starved<'a>(
	db: &'a DB,
	used: usize,
	background: usize,
	cpus: usize,
) -> Option<(&'a VersionReference, usize, Duration)> {
	db.task_queue
		.iter()
		.filter(|t| t.started.is_none())
		.filter_map(|t| {
			let weight = price(db, t, cpus);
			let waited = t.queued_at?.elapsed();
			(!fits(weight, used, background, cpus) && waited >= STARVED_AFTER)
				.then_some((&t._ref, weight, waited))
		})
		.max_by_key(|(_, _, waited)| *waited)
}

/// How many queued tasks the budget refuses right now — the queue's meter,
/// without [`starved`]'s clock.
fn unschedulable(db: &DB, used: usize, background: usize, cpus: usize) -> usize {
	db.task_queue
		.iter()
		.filter(|t| t.started.is_none())
		.filter(|t| !fits(price(db, t, cpus), used, background, cpus))
		.count()
}

/// What one drained batch of completions left for the loop to do.
#[derive(Default)]
struct Finished {
	/// Artifacts that belong to nothing anymore — deleted records, evicted
	/// rows — for the caller to unlink off the runtime.
	stale: Vec<std::path::PathBuf>,
	/// Each finished task's waiters, with the error to hand them (`None`
	/// is success).
	waiters: Vec<(Vec<TaskOneshot>, Option<DbError>)>,
	/// Records whose rows moved — one `media/{id}` ping each.
	changed: Vec<super::MediaId>,
}

/// Records a whole batch of finished conversions — **one durable barrier
/// for the batch, not one fsync each** (the hardening plan's P4).
///
/// Every completion used to take the DB's read guard, write its row
/// durably (an fsync, on the async loop) and decode the artifact again
/// for a phash. The decode moved into `convert::do_convert`, which is on
/// the blocking pool and had just written the file; the rows ride the
/// batch lane and this ends with the one barrier that makes all of them
/// durable together.
///
/// Split out of the loop so it can be tested without a real conversion:
/// hand it the results a batch of builds would have produced.
fn record_completions(db: &LockedAtomic<DB>, done: Vec<Converted>) -> Finished {
	let mut out = Finished::default();
	let mut landed = Vec::with_capacity(done.len());
	for v in done {
		match v {
			Ok((_ref, meta, out_path)) => {
				info!("Task {_ref} success!");
				landed.push((_ref, Some(meta), Some(out_path), None));
			},
			Err((_ref, err)) => {
				log::error!("Task {_ref} failed: {err:?}");
				landed.push((_ref, None, None, Some(err)));
			},
		}
	}
	// The queue's bookkeeping for the whole batch, in one write hold
	let tasks: Vec<Option<Task>> = {
		let mut db = db.wlock();
		landed.iter().map(|(_ref, ..)| db.take_task(_ref)).collect()
	};

	let mut wrote = false;
	{
		let db = db.rlock();
		for ((_ref, meta, out_path, err), task) in landed.into_iter().zip(tasks) {
			// The artifact's fate: onto its record, or off the disk. A task
			// the queue no longer has finished a file all the same — its
			// media was deleted while the build ran (`DB::del` purges pending
			// work and answers its waiters) — and that file belongs to
			// nothing: it goes now, not at the next boot's sweep (MEDIA-5)
			let Some(task) = task else {
				out.stale.extend(out_path);
				continue;
			};
			// The queue stamps `started` when it spawns the task, so a
			// finished task always has one. If the invariant ever breaks, the
			// build still lands with an unknown build time — this runs
			// *outside* the conversion's `catch_unwind`, and a panic here
			// would kill the conversion service for the life of the process
			// (the hardening plan's R4).
			let time = task.started.map(|s| s.elapsed()).unwrap_or_else(|| {
				log::error!(
					"Task {_ref} finished without a start stamp — the queue's \
					 started-before-finished invariant broke"
				);
				Duration::default()
			});
			match db.get(_ref.id) {
				Some(m) => {
					// Only modify time/meta on versioninfo
					let mut info = m
						.rlock()
						.versions
						.get(&_ref.version)
						.cloned()
						.unwrap_or_default();
					info.time = time.as_secs_f32();
					info.meta = meta.unwrap_or_default();
					info.error = err.clone().map(|v| format!("{v:?}"));
					// Insertion is where the per-media cap is enforced, so an
					// evicted artifact's file comes back here to be deleted
					out
						.stale
						.extend(db.record_version(_ref.id, _ref.version.clone(), info));
					wrote = true;
				},
				// Remove the file, most likely the entry was deleted.
				None => out.stale.extend(out_path),
			}
			out.waiters.push((task.callbacks, err));
			out.changed.push(_ref.id);
		}
		// The batch's one fsync: every row above rode the batch lane, and
		// this is what makes all of them durable together
		if wrote {
			db.persist_barrier();
		}
	}
	out
}

pub async fn conversion_service(
	db: LockedAtomic<DB>,
	mut shutdown_rx: watch::Receiver<()>,
	tx_resource: broadcast::Sender<ResourceMessage>,
	mut task_rx: mpsc::Receiver<Task>,
	mut swept: oneshot::Receiver<()>,
) {
	// The boot sweeps' all-clear (MEDIA-2). Until it arrives the queue
	// fills — the load's tasks, the doors' asks — and nothing starts, so
	// a sweep never reaps a `.part` mid-write or moves a legacy input out
	// from under a decode. A dropped sender counts as the all-clear: a
	// maintenance task that died must not wedge every conversion after it.
	let mut ready = false;
	let mut handles = tokio::task::JoinSet::new();
	// Slots currently taken, by task. Weights have to be released on *every*
	// exit path, which is why the spawned future hands its reference back
	// alongside the result.
	let mut in_flight: HashMap<VersionReference, usize> = HashMap::new();

	let cpus = available_cpus();
	// The starvation warning's own clock: a box that is merely busy says
	// nothing, a wedged one says so once a minute.
	let mut last_starved: Option<Instant> = None;
	// And the queue's meter, on its own slower clock.
	let mut last_stats: Option<Instant> = None;
	// Rung by `DB::queue` on every direct enqueue (media_get's wait path,
	// stand-in upgrades, `socket::prewarm_page`'s demand signal) — the producers
	// that don't go through `task_rx`. The sleep below is only a backstop.
	let wake = db.rlock().task_wake.clone();
	let send_tasks = |db: &DB| {
		tx_resource
			.send(SocketMessage::from(("tasks", &db.tasks_len())).into())
			.ok();
	};
	loop {
		if ready {
			let db_handle = db.clone();
			let mut db = db.wlock();
			let mut spawned = false;
			// This loop fills the JoinSet with tasks.
			loop {
				let used = in_flight.values().sum::<usize>();
				let background = usize::from(db.derive_in_flight);
				let Some((_ref, weight)) = pick_task(&db, used, background, cpus) else {
					break;
				};

				db.start_task(&_ref);
				in_flight.insert(_ref.clone(), weight);

				let db_handle = db_handle.clone();
				let _ref_task = _ref.clone();
				let _ref_done = _ref.clone();
				// A panic in the conversion (corrupt EXIF, bad image data, ...) is
				// turned into a normal task error so the task doesn't get stuck in the queue
				handles.spawn(async move {
					let result = tokio::task::spawn_blocking(move || {
						let _ref_panic = _ref_task.clone();
						std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
							convert::do_convert(db_handle, _ref_task, weight)
						}))
						.unwrap_or_else(|_| Err((_ref_panic, DbError::from("Conversion panicked"))))
					})
					.await;
					(_ref_done, result)
				});
				info!("Spawned task {_ref} at weight {weight}/{cpus}");
				spawned = true;
			}
			if spawned {
				send_tasks(&db);
			}
			// The budget as the loop last saw it — nothing moved between its
			// refusal and here, since a refusal spawns nothing.
			let used = in_flight.values().sum::<usize>();
			let background = usize::from(db.derive_in_flight);
			// **The log says it, or nobody knows.** The owner's node served
			// thirty hours of picture requests that merged onto one queued
			// task and never spawned it, and wrote nothing about it: the
			// queue was dead and the box looked healthy. One line names the
			// task and the arithmetic holding it.
			if let Some((_ref, weight, waited)) = starved(&db, used, background, cpus) {
				if last_starved.is_none_or(|at: Instant| at.elapsed() >= STARVED_REPEAT) {
					warn!(
						"Task {_ref} has waited {}s for a conversion slot it cannot get: it needs {weight} of {cpus}, {used} converting, the derivation holds {background}.",
						waited.as_secs()
					);
					last_starved = Some(Instant::now());
				}
			}
			// **The queue's meter** (`queue / unschedulable / budget`), once a
			// minute while there is work: the box that died for thirty hours
			// looked healthy partly because nothing ever said how many tasks
			// were waiting, or how many of them the budget refused.
			if db.tasks_len() > 0
				&& last_stats.is_none_or(|at: Instant| at.elapsed() >= STATS_EVERY)
			{
				let queued = db.tasks_len();
				let refused = unschedulable(&db, used, background, cpus);
				info!(
					"Conversion queue: {queued} waiting, {refused} the budget refuses right now; {used} of {cpus} slots converting, the derivation holds {background}."
				);
				last_stats = Some(Instant::now());
			}
		}

		tokio::select! {
			_ = shutdown_rx.changed() => {
				break;
			}
			// Polled once: a finished oneshot panics on the next poll
			_ = &mut swept, if !ready => {
				ready = true;
			}
			r = handles.join_next(), if !handles.is_empty() => {
				// Everything that has finished, in one go. Completions arrive
				// in waves — a page of thumbs finishes within milliseconds of
				// itself — and each one used to cost its own durable fsync
				// under the DB's read guard (the hardening plan's P4). Drained
				// together, they cost one barrier for the batch.
				let mut done = Vec::new();
				let mut next = r;
				while let Some(res) = next {
					match res {
						Ok((_ref_done, result)) => {
							// Release the slots first, whatever happened inside
							in_flight.remove(&_ref_done);
							match result {
								Ok(v) => done.push(v),
								Err(join_err) => log::error!("Task failed: {join_err}"),
							}
						},
						Err(join_err) => log::error!("Task failed: {join_err}"),
					}
					next = handles.try_join_next();
				}
				if !done.is_empty() {
					let finished = record_completions(&db, done);
					for path in finished.stale {
						tokio::fs::remove_file(path).await.ok();
					}
					// The count goes out *after* the file work, like the
					// callbacks do: anyone acting on "that build is done" —
					// a waiter, a listing, a test — finds the disk already
					// settled, by construction rather than by timing
					send_tasks(&db.rlock());
					for (callbacks, err) in finished.waiters {
						for callback in callbacks {
							match err.clone() {
								Some(err) => callback.send(Err(err)).ok(),
								None => callback.send(Ok(())).ok(),
							};
						}
					}
					for id in finished.changed {
						tx_resource.send(format!("media/{id}").as_str().into()).ok();
					}
				}
			}
			Some(task) = task_rx.recv() => {
				let mut db = db.wlock();
				db.queue(task);
				// The channel is a burst lane (a dir listing's thumbs): drain
				// what's already waiting so one scan starts the whole batch
				while let Ok(task) = task_rx.try_recv() {
					db.queue(task);
				}
			}
			_ = wake.notified() => {}
			_ = tokio::time::sleep(std::time::Duration::from_secs(5)) => {}
		}
	}

	// Anyone still awaiting a build gets an answer, not a hang that stalls
	// the graceful shutdown behind a request that can never finish
	for task in db.wlock().task_queue.iter_mut() {
		for callback in task.callbacks.drain(..) {
			callback.send(Err(DbError::from("Shutting down"))).ok();
		}
	}

	info!("Aborting all handles.");
}

/// The all-clear a service with no sweeps ahead of it starts on: tests.
#[cfg(test)]
pub fn swept() -> oneshot::Receiver<()> {
	let (tx, rx) = oneshot::channel();
	tx.send(()).ok();
	rx
}

#[cfg(test)]
mod test {
	use super::*;
	use crate::db::{MediaId, meta::FileMeta, probe::Probe};

	fn db_with_media(mime: &str) -> (DB, MediaId) {
		let mut db = DB::default();
		let mut meta = FileMeta::default();
		meta._type = mime.into();
		let media = Media {
			id: 1u64.into(),
			meta,
			..Default::default()
		};
		let id = db.add(media, "alice".into()).rlock().id;
		(db, id)
	}

	/// A probed still of `w`×`h` — what the probe sweep or an upload leaves
	fn raster_meta(kind: SourceKind, w: u32, h: u32) -> FileMeta {
		let mut meta = FileMeta::default();
		meta._type = "image/png".into();
		meta.probe = Some(Box::new(Probe {
			kind,
			width: Some(w),
			height: Some(h),
			..Default::default()
		}));
		meta
	}

	/// MEDIA-3: a raster is decoded whole, so the slots it takes are priced
	/// by its pixels — a phone photo costs one, the plan ceiling costs the
	/// box — and the aggregate decode memory is bounded by the budget.
	#[test]
	fn raster_decodes_are_priced_by_their_pixels() {
		let cpus = 16;
		let thumb = VersionString::from("type=image/webp&max=500_2");
		let weight = |kind, w, h, cpus| {
			let mut db = DB::default();
			let media = Media {
				id: 1u64.into(),
				meta: raster_meta(kind, w, h),
				..Default::default()
			};
			let id = db.add(media, "alice".into()).rlock().id;
			task_weight(&db, &VersionReference::from((id, thumb.clone())), cpus)
		};
		assert_eq!(
			weight(SourceKind::Raster, 100, 100, cpus),
			1,
			"a tiny image is one slot"
		);
		assert_eq!(
			weight(SourceKind::Raster, 4000, 3000, cpus),
			1,
			"a 12 MP phone photo is one slot"
		);
		assert_eq!(
			weight(SourceKind::Raster, 8000, 6000, cpus),
			3,
			"48 MP: ⌈48 / 16⌉"
		);
		assert_eq!(
			weight(SourceKind::Raster, 20_000, 12_500, cpus),
			cpus,
			"the plan ceiling (250 MP) costs the whole box"
		);
		assert_eq!(
			weight(SourceKind::Raster, 20_000, 12_500, 4),
			4,
			"…and never more than the box has, so it still runs"
		);
		assert_eq!(
			weight(SourceKind::Raw, 8000, 6000, cpus),
			3,
			"a raw decodes to the same frame"
		);
		// An unprobed still is the old price: the probe sweep fills it in
		let (db, id) = db_with_media("image/png");
		assert_eq!(
			task_weight(&db, &VersionReference::from((id, thumb)), cpus),
			1
		);
	}

	/// **A decode priced at the whole box may run beside the derivation,
	/// and only beside a background occupant.**
	///
	/// [`pick_task`]'s rule was `used == 0 || weight <= free` over a budget
	/// the derivation round had already subtracted its own slot from, so a
	/// task whose weight *is* `cpus` could not start while the round's flag
	/// was set. One stuck flag was enough to starve it for ever: the loop
	/// filled nothing, the queue merged every later ask onto the waiting row
	/// (`Merged task …`, no `Spawned task …`), and the reader waited on a
	/// build that could not be scheduled — the owner's node, 2026-11-04:
	/// 4 cpus, 48 MP photos, three and a half hours of picture requests with
	/// no answer and no warning in the log.
	///
	/// A person waiting on a build outranks a pass that is merely alive, so
	/// the whole-box price may take its slots from the round — never from a
	/// conversion, which has its own promise and its own memory — and this
	/// cell holds the scheduler's guarantee from then on: **any weight the box
	/// can physically run starts while nothing but background work is in
	/// flight.**
	#[test]
	fn a_full_weight_decode_runs_beside_the_derivation_round() {
		let cpus = 4;
		let mut db = DB::default();
		db.add(
			Media {
				id: 1u64.into(),
				meta: raster_meta(SourceKind::Raster, 20_000, 12_500),
				..Default::default()
			},
			"anna".into(),
		);
		let _ref = VersionReference::from((
			MediaId::from(1u64),
			VersionString::from("type=image/webp&max=1000_2"),
		));
		db.queue((10, _ref.clone()).into());

		assert_eq!(
			pick_task(&db, 0, 0, cpus).map(|(_, weight)| weight),
			Some(cpus),
			"an idle box runs the whole-box decode, at the whole budget"
		);
		assert_eq!(
			pick_task(&db, 0, 1, cpus).map(|(_, weight)| weight),
			Some(cpus),
			"…and the derivation's own slot does not starve it: a person is waiting"
		);
		for used in 1..=cpus {
			assert!(
				pick_task(&db, used, 0, cpus).is_none(),
				"a conversion's slot is not the round's to give: {used} + {cpus} > {cpus}"
			);
			assert!(
				pick_task(&db, used, 1, cpus).is_none(),
				"…nor is one plus the round's ({used} used)"
			);
		}

		// **The log says it, or nobody knows.** A task the budget has refused
		// this long is the incident's shape, and now it names itself.
		db.task_queue[0].queued_at = Some(Instant::now() - Duration::from_secs(31));
		let (refused, weight, waited) =
			starved(&db, 1, 0, cpus).expect("a task refused past the grace is reported");
		assert_eq!(refused, &_ref);
		assert_eq!((weight, waited.as_secs()), (cpus, 31));
		assert!(
			starved(&db, 0, 1, cpus).is_none(),
			"the same task fits beside the round, so there is nothing to warn about"
		);
	}

	/// The scheduler's promise in pixels: N queued decodes of P pixels
	/// run ⌊budget / weight(P)⌋ at a time, and what's in flight never
	/// adds up past the budget.
	#[test]
	fn a_burst_of_big_rasters_stays_inside_the_decode_budget() {
		let cpus = 16;
		let pixels_each: u64 = 50_000_000;
		let mut db = DB::default();
		for i in 0..20u64 {
			db.add(
				Media {
					id: i.into(),
					meta: raster_meta(SourceKind::Raster, 10_000, 5_000),
					counted: false,
					..Default::default()
				},
				"anna".into(),
			);
		}
		for i in 0..20u64 {
			let _ref = VersionReference::from((
				MediaId::from(i),
				VersionString::from("type=image/webp&max=500_2"),
			));
			db.queue((10, _ref).into());
		}

		let mut used = 0;
		let mut started = 0u64;
		while let Some((_ref, weight)) = pick_task(&db, used, 0, cpus) {
			db.task_queue
				.iter_mut()
				.find(|t| t._ref == _ref)
				.unwrap()
				.started = Some(Instant::now());
			used += weight;
			started += 1;
		}
		let per = pixels_each.div_ceil(SLOT_PIXELS) as usize;
		assert_eq!(
			started as usize,
			cpus / per,
			"⌊B / weight(P)⌋ at once; the rest wait"
		);
		assert!(used <= cpus, "in flight never exceeds the budget");
		assert!(
			started * pixels_each <= cpus as u64 * SLOT_PIXELS,
			"…so the decode memory is bounded by it"
		);
		assert!(
			pick_task(&db, used, 0, cpus).is_none(),
			"a full budget starts nothing new"
		);
	}

	#[test]
	fn video_encodes_weigh_more_than_frame_grabs() {
		let cpus = 8;
		let (db, id) = db_with_media("video/mp4");
		let encode =
			VersionReference::from((id, VersionString::from("type=video/mp4&c_v=libx264")));
		let poster =
			VersionReference::from((id, VersionString::from("type=image/webp&max=1000_2")));
		assert_eq!(task_weight(&db, &encode, cpus), 2);
		assert_eq!(
			task_weight(&db, &poster, cpus),
			1,
			"a frame grab is one decode"
		);
		assert_eq!(
			task_weight(&db, &encode, 1),
			1,
			"a small box still runs heavy work, just one at a time"
		);
		let sprite =
			VersionReference::from((id, VersionString::from("type=image/webp&sprite=160")));
		assert_eq!(
			task_weight(&db, &sprite, cpus),
			2,
			"a storyboard sheet decodes the whole video"
		);

		let (db, id) = db_with_media("image/png");
		let resize = VersionReference::from((id, VersionString::from("max=500_2")));
		assert_eq!(task_weight(&db, &resize, cpus), 1);

		// A reference to media we don't have costs nothing to (not) convert
		let gone = VersionReference::from((9u64.into(), VersionString::default()));
		assert_eq!(task_weight(&db, &gone, cpus), 1);
	}

	/// The budget is the std's answer, floored at one — and a task queued
	/// against it is priced once, for that same budget, so the cache
	/// `pick_task` reads is always a hit on a running box.
	#[test]
	fn the_slot_budget_is_the_std_answer_floored_at_one() {
		let expected = std::thread::available_parallelism().map_or(1, |n| n.get());
		assert_eq!(available_cpus(), expected);
		let (db, id) = db_with_media("image/png");
		let _ref =
			VersionReference::from((id, VersionString::from("type=image/webp&max=500_2")));
		let mut task = Task::from((10, _ref));
		task.price(&db);
		assert_eq!(
			task.priced_for, expected,
			"priced against the box's real budget"
		);
		assert_eq!(task.weight, task_weight(&db, &task._ref, expected));
	}

	/// A dir listing's worth of on-demand thumbs queues politely: only
	/// what fits the cpu budget runs at once, the rest wait their turn.
	#[test]
	fn a_burst_of_thumbs_fills_the_slots_not_the_process_table() {
		let cpus = 8;
		let mut db = DB::default();
		for i in 0..500u64 {
			let mut meta = FileMeta::default();
			meta._type = "image/png".into();
			db.add(
				Media {
					id: i.into(),
					meta,
					counted: false,
					..Default::default()
				},
				"anna".into(),
			);
		}
		assert_eq!(db.tasks_len(), 0, "nothing pre-warms at birth anymore");
		for i in 0..500u64 {
			let _ref = VersionReference::from((
				MediaId::from(i),
				VersionString::from("type=image/webp&max=500_2"),
			));
			db.queue((10, _ref).into());
		}
		assert_eq!(db.tasks_len(), 500);

		// What the service would start right now: the budget, no more
		let mut used = 0;
		let mut started = 0;
		while let Some((_ref, weight)) = pick_task(&db, used, 0, cpus) {
			db.task_queue
				.iter_mut()
				.find(|t| t._ref == _ref)
				.unwrap()
				.started = Some(Instant::now());
			used += weight;
			started += 1;
		}
		assert_eq!(started, cpus, "≤cap in flight; the other 492 wait");

		// One finishing frees one slot: exactly one more fits
		assert!(pick_task(&db, used - 1, 0, cpus).is_some());
		assert!(
			pick_task(&db, used, 0, cpus).is_none(),
			"a full budget starts nothing new"
		);
	}

	/// The hardening plan's P4: a batch of finished conversions costs
	/// **one** durable barrier, not one fsync each — and no durable row
	/// commit at all, since the batch lane plus that barrier is what makes
	/// them durable together.
	#[test]
	fn completion_batches_share_one_barrier() {
		use crate::db::def::test_counters as c;
		crate::test_env::init();
		let db = LockedAtomic::new(std::sync::RwLock::new(DB::default()));
		let key = VersionString::from("type=image/webp");
		let mut done = Vec::new();
		{
			let mut w = db.wlock();
			for i in 60..64u64 {
				let mut meta = FileMeta::default();
				meta._type = "image/png".into();
				let id = w
					.add(
						Media {
							id: i.into(),
							meta,
							..Default::default()
						},
						"anna".into(),
					)
					.rlock()
					.id;
				let _ref = VersionReference::from((id, key.clone()));
				w.queue((10, _ref.clone()).into());
				w.start_task(&_ref);
				done.push(Ok((_ref.clone(), FileMeta::default(), _ref.path_out())));
			}
		}

		let barriers = c::get(&c::BARRIERS);
		let durable = c::get(&c::DURABLE_ROWS);
		let finished = record_completions(&db, done);
		assert_eq!(
			c::get(&c::BARRIERS) - barriers,
			1,
			"four completions, one barrier"
		);
		assert_eq!(
			c::get(&c::DURABLE_ROWS) - durable,
			0,
			"the rows ride the batch lane; the barrier is what syncs them"
		);
		assert_eq!(finished.changed.len(), 4, "each record pinged once");
		assert_eq!(finished.waiters.len(), 4);
		assert_eq!(db.rlock().tasks_len(), 0, "the queue is drained");
		for i in 60..64u64 {
			assert!(
				db.rlock()
					.get(MediaId::from(i))
					.unwrap()
					.rlock()
					.versions
					.contains_key(&key),
				"every build landed on its record"
			);
		}
		assert!(finished.stale.is_empty());
	}

	/// A handler awaiting a build must get an answer on shutdown — an
	/// error, a result, or a dropped channel — never a hang that stalls
	/// the graceful exit behind a request that can no longer finish.
	#[tokio::test]
	async fn shutdown_answers_waiting_callbacks() {
		let db = LockedAtomic::new(std::sync::RwLock::new(DB::default()));
		let (task_tx, task_rx) = mpsc::channel(8);
		let (shutdown_tx, shutdown_rx) = watch::channel(());
		let (resource_tx, _) = broadcast::channel(16);
		let service = tokio::spawn(conversion_service(
			db.clone(),
			shutdown_rx,
			resource_tx,
			task_rx,
			swept(),
		));

		let (sender, receiver) = oneshot::channel();
		let _ref = VersionReference::from((
			MediaId::from(9u64),
			VersionString::from("type=image/webp&max=500_2"),
		));
		task_tx.send(Task::from((10, _ref, sender))).await.unwrap();
		shutdown_tx.send(()).unwrap();

		// Whatever the race resolved to (task ran, task queued then drained,
		// task still in the channel), the waiter is unblocked promptly
		tokio::time::timeout(std::time::Duration::from_secs(5), receiver)
			.await
			.expect("shutdown answers, not hangs")
			.ok();
		service.await.unwrap();
	}

	/// The still this test writes and the build then decodes: the delete lands
	/// 50 ms into a build that runs ~1.8 s (debug, on the box this was
	/// measured on), and writing the fixture costs ~0.4 s of it. It was
	/// 5000×5000 — 25 MP that nothing here asserted, and most of what the test
	/// cost.
	const STILL: u32 = 2000;

	/// MEDIA-5: a record deleted while its conversion runs. The artifact that
	/// finishes afterwards belongs to nothing and goes at once too — not at
	/// the next boot's sweep. That the delete *also* purges the queue and
	/// answers whoever waited on it is `db::def`'s claim, and has its own test
	/// there (`deleting_a_record_answers_its_conversions_waiters`).
	#[tokio::test]
	async fn a_delete_mid_conversion_cleans_up_the_artifact() {
		crate::test_env::init();
		let db = LockedAtomic::new(std::sync::RwLock::new(DB::default()));
		// Into the blob store, the way an upload lands: the record knows its
		// bytes' full hash and the original sits in the fanout
		let id = MediaId::from(5000u64);
		let dir = crate::test_env::TmpDir::new("media_delete", "mid_conversion");
		let staged = dir.join("still.png");
		image::RgbImage::new(STILL, STILL)
			.save_with_format(&staged, image::ImageFormat::Png)
			.unwrap();
		let b3 = crate::db::blobs::hash_file(&staged).unwrap();
		let mut meta = raster_meta(SourceKind::Raster, STILL, STILL);
		meta.set_b3(b3);
		let original = crate::db::blobs::path(&b3);
		crate::db::blobs::stage(&staged, &b3).unwrap();
		db.wlock().add(
			Media {
				id,
				meta,
				counted: false,
				..Default::default()
			},
			"alice".into(),
		);

		let (task_tx, task_rx) = mpsc::channel(8);
		let (shutdown_tx, shutdown_rx) = watch::channel(());
		let (resource_tx, mut resource_rx) = broadcast::channel(64);
		let service = tokio::spawn(conversion_service(
			db.clone(),
			shutdown_rx,
			resource_tx,
			task_rx,
			swept(),
		));
		let _ref =
			VersionReference::from((id, VersionString::from("type=image/webp&max=500_2")));
		let out = _ref.path_out();
		// The waiter the delete answers, kept — but not asserted on here: what
		// it is told is `db::def`'s cell
		let (sender, _waiter) = oneshot::channel();
		task_tx
			.send(Task::from((10, _ref.clone(), sender)))
			.await
			.unwrap();

		// In flight…
		tokio::time::timeout(std::time::Duration::from_secs(10), async {
			loop {
				let started = db
					.rlock()
					.task_queue
					.iter()
					.any(|t| t._ref == _ref && t.started.is_some());
				if started {
					break;
				}
				tokio::time::sleep(std::time::Duration::from_millis(1)).await;
			}
		})
		.await
		.expect("the build starts");
		// …and past its first look at the record (the build's opening step),
		// into a decode that takes a good while longer than this
		tokio::time::sleep(std::time::Duration::from_millis(50)).await;
		while resource_rx.try_recv().is_ok() {}

		// That the delete really lands mid-build is worth saying, since every
		// assertion below is about a build that was still running: the
		// artifact is renamed into place at the very end of the conversion,
		// so its absence here is the race itself
		assert!(
			!out.exists(),
			"the build finished before the delete: {}",
			out.display()
		);
		assert!(matches!(db.wlock().del(id, "alice"), Ok(Some(_))));

		// The build finishes into nothing; the loop's next task count is it
		tokio::time::timeout(std::time::Duration::from_secs(120), async {
			loop {
				match resource_rx.recv().await {
					Ok(m) if m.message.resource == "tasks" => break,
					Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {},
					Err(_) => panic!("the service went away"),
				}
			}
		})
		.await
		.expect("the build finishes");
		assert!(
			!out.exists(),
			"a deleted record's artifact goes at once: {}",
			out.display()
		);

		shutdown_tx.send(()).unwrap();
		service.await.unwrap();
		std::fs::remove_file(original).ok();
	}

	/// MEDIA-2: the boot sweeps go first. The load fills the queue before
	/// the sweeps have looked at the folders, so a task that started right
	/// away could have its `.part` reaped as an orphan, or the legacy file
	/// it reads moved out from under it. The service takes the all-clear:
	/// it queues in the meantime, and starts nothing.
	#[tokio::test]
	async fn the_service_waits_for_the_boot_sweeps() {
		// This process's own home, emptied: the all-clear below drives a real
		// conversion, whose output folder is `<home>/cache/kurji`
		// (`db::task::convert::do_convert`).
		crate::test_env::init();
		let db = LockedAtomic::new(std::sync::RwLock::new(DB::default()));
		let (task_tx, task_rx) = mpsc::channel(8);
		let (shutdown_tx, shutdown_rx) = watch::channel(());
		let (resource_tx, _) = broadcast::channel(16);
		let (swept_tx, swept_rx) = oneshot::channel();
		let service = tokio::spawn(conversion_service(
			db.clone(),
			shutdown_rx,
			resource_tx,
			task_rx,
			swept_rx,
		));

		let (sender, mut receiver) = oneshot::channel();
		let _ref = VersionReference::from((
			MediaId::from(9u64),
			VersionString::from("type=image/webp&max=500_2"),
		));
		task_tx
			.send(Task::from((10, _ref.clone(), sender)))
			.await
			.unwrap();

		tokio::time::sleep(std::time::Duration::from_millis(300)).await;
		assert!(
			matches!(
				receiver.try_recv(),
				Err(oneshot::error::TryRecvError::Empty)
			),
			"nothing converts before the sweeps are done"
		);
		{
			let db = db.rlock();
			let task = db
				.task_queue
				.iter()
				.find(|t| t._ref == _ref)
				.expect("queued meanwhile, not dropped");
			assert!(task.started.is_none(), "queued, not started");
		}

		// The all-clear starts the backlog. This media doesn't exist, so
		// the build answers an error — the point is that it answers now.
		swept_tx.send(()).unwrap();
		tokio::time::timeout(std::time::Duration::from_secs(5), receiver)
			.await
			.expect("the all-clear starts the queue")
			.ok();

		shutdown_tx.send(()).unwrap();
		service.await.unwrap();
	}
}
