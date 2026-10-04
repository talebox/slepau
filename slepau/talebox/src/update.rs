//! **The self-update seam.** Everything a re-exec needs, and nothing that
//! decides when one should happen.
//!
//! The release lane splits in two (`docs/talebox_release.md`):
//! the one binary is this crate, and the release channel, root-signed
//! heads, staging and rollback live in `pool`
//! (`pool::release`, `pool::cli::ReleaseCmd`). This module is where those
//! two halves meet, and they are joined: [`poll_once`] is the join.
//!
//! ## The process lifecycle
//!
//! The part only the one binary can own:
//!
//! - [`Paths`] — where this binary is, and the `<binary>.next` /
//!   `<binary>.prev` names `pool::release::Updater` writes beside it.
//! - the poll loop ([`spawn_gated`]) — ticks on an interval, stops on the
//!   same shutdown every service listens to, and takes a SIGHUP as "look
//!   now": `release deploy` sends one after its import so the box doesn't
//!   sit out the rest of an hour-long tick.
//! - [`request_restart`] — asks the node to come down *properly*. Not a
//!   detail: a re-exec that skips the shutdown skips every service's
//!   final seal and its DB write, which turns an update into data loss.
//!   `serve::run` fans the request out over the same `watch` channel a
//!   SIGTERM uses, so an update and a `systemctl stop` take the identical
//!   path — listeners drain, `backup_service` takes the final seal, the DB
//!   and cache files are written — and only then does anything re-exec.
//! - [`restart_pending`] / [`reexec`] — checked and called by `serve::run`
//!   *after* every service has joined and finished.
//!
//! ## The other half
//!
//! [`poll_once`] is check → stage → promote against `pool::release`, and
//! nothing else. It returns [`Outcome::Promoted`], which makes [`spawn`]
//! call [`request_restart`], and the node comes up on the new binary.
//!
//! One seam runs through it: [`spawn_gated`]'s predicate, asked between
//! the stage and the promote. That is where chapter 3's release wave hangs
//! (`fed::wave_gate`), and the position is the whole point — a node whose
//! turn hasn't come still downloads and verifies its binary, so when the
//! wave opens it is a rename away from the new build rather than a
//! download away.
//!
//! The crash-loop half of the same contract is *not* here, because it
//! must run before anything else does: `main.rs` marks the boot and rolls
//! back before the runtime is even built, and `serve.rs` marks the node
//! healthy once its listeners are bound. Between them they are
//! `Updater::{mark_started, should_roll_back, roll_back, boot_ok,
//! retire_previous}` — see `docs/talebox_release.md`, "the supervisor's
//! contract". `mark_started` first finishes a promote or rollback a crash
//! cut short (`Updater::heal`, the flip journal); when that put a
//! different build in front, this process is the old one and should hand
//! over — `main.rs` re-execs after a rollback, and `heal()` returning
//! `Some` deserves the same exit.
//!
//! ## Configuration
//!
//! The channel is a **setting**, not an env var: `updates.channel`
//! (`config/knobs.toml`), asked once a tick by [`channel`]. `off` — the
//! default, and what a dev run wants — means the tick does nothing, and
//! the loop is still there, so a box that shipped `off` can be turned on
//! from a phone without anybody finding a shell. `TALEBOX_UPDATE` is the
//! installer's spelling of the same thing and still works.
//!
//! | env | default | meaning |
//! |---|---|---|
//! | `TALEBOX_UPDATE` | `off` | the installer's alias for `updates.channel` (`stable`, `canary`) |
//! | `TALEBOX_UPDATE_SECS` | `3600` | how often to look; tuning, no UI |
//! | `TALEBOX_BINARY` | `current_exe()` | the binary to re-exec, for a supervisor that puts it somewhere else |

use std::{
	env,
	path::PathBuf,
	sync::atomic::{AtomicBool, Ordering},
	time::Duration,
};

use log::{error, info, warn};
use pool::release::{Release, Updater, version_number};
use tokio::{sync::watch, task::JoinHandle};

use crate::VERSION;

/// The default channel poll interval. A release is a rare event and a
/// pool read is not free; an hour is often enough that a family node is
/// never more than a day behind, and rare enough to be invisible.
pub const CHECK_SECS: u64 = 3600;

/// How soon a loop that has already staged asks its gate again.
///
/// Not [`CHECK_SECS`]: the download is done and the only thing left is one
/// question, so an owner that waited another hour after its last reader
/// came back healthy would make the release wave feel broken on a fleet of
/// three. Re-asking is a channel head read against a local pool, it is
/// cheap, and it only happens while something is actually being held back.
const HELD_SECS: u64 = 60;

/// Set by [`request_restart`], read by `serve::run` after everything has
/// been saved and sealed. Process-global because the process is what
/// restarts.
static RESTART: AtomicBool = AtomicBool::new(false);

/// Where the running binary lives, and the names `pool::release::Updater`
/// writes beside it.
#[derive(Clone, Debug)]
pub struct Paths {
	/// The folder holding the binary — `Updater::at`'s first argument.
	pub dir: PathBuf,
	/// The binary's filename — `Updater::at`'s second argument, and the
	/// default `--binary` of every `talebox release` subcommand.
	pub binary: String,
	/// The file this process is running, and the one [`reexec`] runs.
	pub current: PathBuf,
}

impl Paths {
	/// `TALEBOX_BINARY` if set, else `std::env::current_exe()`.
	///
	/// Resolve **at boot and keep it**: `current_exe()` follows the inode
	/// (`/proc/self/exe`), and a promote renames the running inode to
	/// `<binary>.prev` — so resolving after one answers the rollback name,
	/// and a re-exec through it runs the build that was just replaced.
	pub fn resolve() -> std::io::Result<Self> {
		let current = match env::var("TALEBOX_BINARY") {
			Ok(v) if !v.is_empty() => PathBuf::from(v),
			_ => env::current_exe()?,
		};
		Ok(Self {
			dir: current
				.parent()
				.map(PathBuf::from)
				.unwrap_or_else(|| PathBuf::from(".")),
			binary: current
				.file_name()
				.map(|v| v.to_string_lossy().into_owned())
				.unwrap_or_else(|| "talebox".into()),
			current,
		})
	}

	/// The staged binary a `talebox release stage` writes.
	pub fn next(&self) -> PathBuf { self.dir.join(format!("{}.next", self.binary)) }

	/// The build a promote keeps, and a crash-loop rolls back to.
	pub fn prev(&self) -> PathBuf { self.dir.join(format!("{}.prev", self.binary)) }
}

/// What one look at the channel found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
	/// Nothing newer, or nothing readable — never an error: a node that
	/// can't reach its channel keeps running the build it has.
	Unchanged,
	/// A new binary is verified and staged, but not in place yet.
	Staged(String),
	/// The new binary is in place. [`spawn`] turns this into a restart.
	Promoted(String),
}

/// **The join.** One look at the release channel.
///
/// It takes [`Paths`] and the channel name because those are the two
/// things only the running process knows, and it returns an [`Outcome`]
/// rather than restarting itself because "should this node restart now"
/// is [`spawn`]'s question and the shutdown ordering is `serve::run`'s.
///
/// It never returns an `Err` for a channel it merely couldn't read. An
/// unreachable pool, a node with no `release.pub`, an unsigned head, a
/// release for another arch: all of those are [`Outcome::Unchanged`],
/// logged and no more. Refusing to update is safe; refusing to *run*
/// because an update check failed is not.
///
/// `may_install` is asked once, between the stage and the promote — see
/// [`poll_channel`], which is this function with the pool already opened.
async fn poll_once(
	paths: &Paths,
	channel: &str,
	// `Sync`, so a reference to it can cross the `tokio::spawn` in
	// [`spawn_gated`] — the same bound that signature already asks for
	may_install: &(dyn Fn(&Release) -> bool + Sync),
	staged: &mut Option<String>,
) -> Outcome {
	use pool::release::{Channel, Updater, root_public};
	let Some(node_pool) = common::init::pool() else {
		return Outcome::Unchanged;
	};
	let root = match root_public(std::path::Path::new(pool::K_RELEASE_PUB.as_str())) {
		Ok(v) => v,
		Err(err) => {
			warn!("[talebox] No release check: {err}");
			return Outcome::Unchanged;
		},
	};
	let chan = match Channel::open(node_pool, root, channel) {
		Ok(v) => v,
		Err(err) => {
			warn!("[talebox] No release check: {err}");
			return Outcome::Unchanged;
		},
	};
	// `poll_channel` is sync, and not briefly so: a stage unseals, hashes
	// and writes the whole node binary, and the promote reads and hashes it
	// twice more to check what it is about to rename. That is gigabytes of
	// disk and blake3 for one tick — a couple of seconds on a laptop, most
	// of a minute on the ARM boxes this ships to. Left on a runtime worker
	// it starves every task that worker was carrying, which on a four-core
	// Pi is a quarter of the box's HTTP.
	//
	// `block_in_place` moves the rest of that worker's work aside instead.
	// It needs the multi-thread runtime, which is the one `main` builds
	// (`new_multi_thread`) — the tests here never come through this
	// function, they call `poll_channel` directly.
	//
	// The shutdown deliberately still waits for this. There is nothing to
	// cancel — no `.await` inside — and waiting is the right answer anyway:
	// the wait is local I/O rather than a network timeout, and a promote
	// cut short is finished by the flip journal at the next boot regardless
	// (`pool::release::Updater::heal`).
	tokio::task::block_in_place(|| {
		poll_channel(
			&chan,
			&Updater::at(&paths.dir, &paths.binary),
			may_install,
			staged,
		)
	})
}

/// [`poll_once`] against a channel somebody else opened — the decision
/// itself, so it can be tested against a pool in a temp folder instead of
/// the process-wide one `common::init::pool()` hands out.
///
/// `staged` is what this loop last wrote to `<binary>.next`, and it is here
/// because `Channel::stage` is *not* idempotent: it clears the staged
/// binary and downloads again. A node held by a gate for six hours would
/// otherwise pull the same artifact six times, which is a bug wearing a
/// correct answer's clothes. Held across ticks and not across restarts: a
/// process that comes up to a `.next` it didn't write has no way to know
/// what is in it, and staging once is cheaper than trusting a filename.
fn poll_channel(
	chan: &pool::release::Channel<'_>,
	updater: &pool::release::Updater,
	may_install: &(dyn Fn(&Release) -> bool + Sync),
	staged: &mut Option<String>,
) -> Outcome {
	use pool::release::Want;
	// A boot state that won't read is no ground for a decision: it may say
	// the build on offer crash-looped here (POOL-7). One line, nothing staged.
	let boots = match updater.read_boots() {
		Ok(boots) => boots,
		Err(err) => {
			error!("[talebox] No release check: the boot state won't read ({err}).");
			return Outcome::Unchanged;
		},
	};
	let check = chan.check(crate::VERSION, Some(&boots));
	// Nothing to install is nothing worth keeping staged: the next release
	// stages from scratch rather than promoting a build this channel has
	// stopped pointing at.
	if !check.actionable() {
		info!("[talebox] {check}");
		*staged = None;
		return Outcome::Unchanged;
	}
	// `head` is the document the verdict was read from, and an actionable
	// verdict is never reached without one
	let Some(release) = check.head.clone() else {
		*staged = None;
		return Outcome::Unchanged;
	};

	let held = staged.as_deref() == Some(release.version.as_str());
	let version = if held && updater.next().is_file() {
		release.version.clone()
	} else {
		match chan.stage(updater, &Want::default()) {
			Ok(v) => {
				info!("[talebox] {v}");
				v.version
			},
			Err(err) => {
				warn!("[talebox] Not staging: {err}");
				*staged = None;
				return Outcome::Unchanged;
			},
		}
	};
	*staged = Some(version.clone());

	// The gate, at the last possible moment: the bytes are already down and
	// verified, so a no costs nothing and a yes costs one rename.
	if !may_install(&release) {
		return Outcome::Staged(version);
	}
	match updater.promote(&version) {
		Ok(promotion) => {
			// `_now`: the next thing this process does is re-exec, and an
			// exec doesn't flush the log writer's task or its transaction
			common::vreji::log_node_now("release_update", promotion.vreji());
			Outcome::Promoted(promotion.to)
		},
		Err(err) => {
			error!("[talebox] Staged but not promoted: {err}");
			Outcome::Staged(version)
		},
	}
}

// ── the boot's account of itself ───────────────────────────────────────

/// The record that last said this box runs different software, as the log
/// holds it: which record, what it names, and when it was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Claim {
	/// [`KIND_UPDATE`] or [`KIND_ROLLBACK`] — which record's word this is.
	kind: u64,
	/// Its `to` column: the build this box should be running.
	to: u64,
	/// When the record was written (seconds) — not the `when` column it
	/// carries, so both records are ordered by one clock, the log's own.
	when: u64,
}

/// The values of a `release_mismatch` row's fourth column: which record's
/// word the row is measured against.
const KIND_NONE: u64 = 0;
const KIND_UPDATE: u64 = 1;
const KIND_ROLLBACK: u64 = 2;

/// **A promote that did not take is never remembered as one.**
///
/// `release_update` is written where the promote happens — before the
/// re-exec, because that write is the last chance a process that is about
/// to be replaced gets ([`poll_channel`], and `main`'s heal) — so it is a
/// statement of *intent*, and the box can walk away from it: the exec can
/// die in the linker, the new build can fail to boot, and the box comes
/// back on the one it left, with a log whose newest word says it moved.
/// The audit's box did exactly that: six `release_update` rows, a build
/// that never booted, and the healthy build with no row at all.
///
/// So the boot that *actually ran* reconciles the two: the newest record
/// that moved this box must name the build that is running, and a boot
/// state that names another build is the same disagreement — `mark_started`
/// relabels a disagreeing boot state silently, which is the other half of
/// the same bug. A disagreement is a node record ([`common::vreji`]'s
/// `release_mismatch`, committed so a re-exec cannot lose it) and a loud
/// line: the log is the only witness an operator has, and "the account is
/// wrong" has to be sayable from the log itself.
///
/// **The road not taken**: writing `release_update` from the boot that ran
/// instead of at the promote. It reads better — every row would name a
/// build that booted — but it throws away the case this machinery exists
/// for: a promote whose build never reaches `main` (a symbol version this
/// box's libc has not got, `docs/talebox_release.md`, "When the binary
/// never reaches `main`"). No boot, no row — and the one record that would
/// have said "something was moved in front at 03:00" is the record the
/// promote writes. This boot's row sits beside it and says which build the
/// box is actually on.
pub fn reconcile(updater: &Updater) {
	// The log is where this is said: a box with no `DB_PATH_LOG`, or whose
	// log won't open, has nowhere for the row and nothing to read the claim
	// from — and `log_node_now` would answer by dropping it with an error.
	let Some(dir) = common::sonnerie::log_dir() else {
		return;
	};
	match newest_claim(&dir) {
		Ok(claim) => reconcile_with(updater, claim),
		Err(err) => warn!(
			"[talebox] No release reconciliation: the log at {dir:?} won't open \
			 ({err}), so nothing can say whether it names the build this box is \
			 running."
		),
	}
}

/// [`reconcile`] over a claim somebody else read — the decision itself, so
/// a cell can ask it its question without racing every other test in the
/// process for one shared log (`common::test_env::log_db`).
fn reconcile_with(updater: &Updater, claim: Option<Claim>) {
	let running = version_number(VERSION);
	// An unreadable boot state is no ground for a *decision*, and
	// `Boots::read` has already said so out loud; here it is one of two
	// columns, so the claim still gets its answer.
	let boots = updater.read_boots().unwrap_or_default();
	let ledger = boots.version.trim();
	let disagrees =
		claim.is_some_and(|c| c.to != running) || (!ledger.is_empty() && ledger != VERSION);
	if !disagrees {
		return;
	}
	let said = claim.map(|c| c.to).unwrap_or(0);
	let who = match claim.map(|c| c.kind) {
		Some(KIND_ROLLBACK) => "release_rollback",
		Some(KIND_UPDATE) => "release_update",
		_ => "no release_ record",
	};
	// What five numbers can say: the build that is running, the build the
	// newest record names, when it was written, which record it was, and the
	// build the boot state had written down.
	common::vreji::log_node_now("release_mismatch", [
		running,
		said,
		claim.map(|c| c.when).unwrap_or(0),
		claim.map(|c| c.kind).unwrap_or(KIND_NONE),
		version_number(ledger),
	]);
	error!(
		"[talebox] The log's account of this box is not the box: {who} names {said}, \
		 this process is {VERSION}, and the boot state names '{ledger}'. A promote \
		 whose exec never ran, a build put in front by hand, or a record the log \
		 never got \u{2014} the release_mismatch row carries the same numbers."
	);
}

/// The newest word on which build this box runs: `release_update` or
/// `release_rollback`, whichever was written last.
///
/// A rollback is always after the update it undoes, so a tie at one second
/// goes to the rollback — and that rule is what keeps a deliberate rollback
/// from crying mismatch on every boot: the `release_update` that moved the
/// bad build in stays in the log forever, and reading only it would name a
/// build the box walked away from on purpose.
fn newest_claim(dir: &std::path::Path) -> std::io::Result<Option<Claim>> {
	let db = common::sonnerie::open_at(dir)?;
	// `from` is read off the row by whoever digs into a mismatch; the
	// comparison only ever wants what was named and when it was said.
	let update = vreji::fed::newest_node(&db, "release_update")
		.map(|(at, row)| claim_of(KIND_UPDATE, at, row));
	let rollback = vreji::fed::newest_node(&db, "release_rollback")
		.map(|(at, row)| claim_of(KIND_ROLLBACK, at, row));
	Ok(later(update, rollback))
}

/// The claim one change record makes, out of its row.
///
/// Both shapes put the build moved **to** in column 1 — `release_update`
/// is `[from, to, when, —, —]`, `release_rollback` is `[from, to, failed
/// starts, grace window, when]` — and the moment is the stamp the log
/// wrote it at, never the `when` column, so the two records are ordered by
/// one clock ([`later`]).
fn claim_of(kind: u64, at: u64, row: [u64; 5]) -> Claim {
	Claim {
		kind,
		to: row[1],
		when: at,
	}
}

/// The later of the two words on the same question — separated from the
/// read so the rule has a cell that needs no log and no clock.
fn later(update: Option<Claim>, rollback: Option<Claim>) -> Option<Claim> {
	match (update, rollback) {
		(Some(update), Some(rollback)) if rollback.when >= update.when => Some(rollback),
		(Some(update), _) => Some(update),
		(None, rollback) => rollback,
	}
}

/// Asks the node to shut down and come back up on the binary at
/// [`Paths::current`].
///
/// Signals over the same `watch` channel SIGTERM uses, so every service
/// drains, takes its final seal and writes its DB before anything
/// re-execs. `serve::run` calls [`reexec`] once they all have.
pub fn request_restart(shutdown_tx: &watch::Sender<()>, why: &str) {
	RESTART.store(true, Ordering::SeqCst);
	info!("[talebox] Restarting: {why}. Saving and sealing first.");
	shutdown_tx.send(()).ok();
}

/// Whether the shutdown now finishing was a restart rather than a stop.
pub fn restart_pending() -> bool { RESTART.load(Ordering::SeqCst) }

/// The channel this node follows **right now**, or `None` for a node that
/// follows none.
///
/// Asked per tick, never kept: `updates.channel` is a setting, and the
/// point of it being one is that a keeper turns updates on from a phone and
/// the box is following the channel by the next look.
///
/// [`crate::release`] reads the same name but treats `None` as `stable`:
/// handing a phone the family's APK is not the same decision as replacing
/// this box's own binary, and a node that has opted out of the second
/// still serves the first.
pub fn channel() -> Option<String> { named(&common::knobs::text("updates.channel")) }

/// [`channel`]'s rule over an answer somebody else read — separable so the
/// spellings are pinned by a test that isn't racing every other test in the
/// process for one env var.
///
/// `off` is the schema's default and the word the page shows; the rest are
/// what installers have written into `TALEBOX_UPDATE` over the years and
/// what a hand-edited file might still say.
fn named(said: &str) -> Option<String> {
	match said.trim() {
		"" | "0" | "off" | "false" | "no" => None,
		v => Some(v.to_owned()),
	}
}

/// Replaces this process with [`Paths::current`], argv and environment
/// intact.
///
/// Only ever returns an error: on success there is no "after". Call it
/// last, after every DB is written — an `exec` does not unwind, run
/// destructors, or flush anything.
pub fn reexec(paths: &Paths) -> std::io::Error {
	let args: Vec<String> = env::args().skip(1).collect();
	info!(
		"[talebox] exec {:?} {}",
		paths.current,
		args.join(" ").trim()
	);
	let mut cmd = std::process::Command::new(&paths.current);
	cmd.args(&args);

	// Same pid, so a systemd unit doesn't see the service die
	#[cfg(unix)]
	let err = {
		use std::os::unix::process::CommandExt;
		cmd.exec()
	};
	#[cfg(not(unix))]
	let err = match cmd.spawn() {
		Ok(_) => std::process::exit(0),
		Err(err) => err,
	};
	err
}

/// The poll loop, with nothing standing in front of it.
///
/// [`spawn_gated`] with nothing to wait for. A single-node box, and a
/// federated one whose release carries no gate, take a new build the moment
/// they see it — which is chapter 2's behaviour, unchanged.
pub fn spawn(
	shutdown_tx: watch::Sender<()>,
	shutdown_rx: watch::Receiver<()>,
) -> Option<JoinHandle<()>> {
	spawn_gated(shutdown_tx, shutdown_rx, |_| true)
}

/// The poll loop with something standing between the stage and the promote.
///
/// One `tokio::spawn` alongside the services, sharing their shutdown, so
/// a node that is going down doesn't start an update on the way out.
///
/// `may_install` is asked *after* the binary has been pulled, verified and
/// written to `<binary>.next`, and it is asked again on every tick until it
/// says yes. That ordering is the contract: the answer decides when a build
/// goes in, never whether it gets fetched, so a node held back by
/// chapter 3's release wave spends the wait ready rather than idle. Its
/// [`Outcome`] while held is [`Outcome::Staged`], which is what that
/// variant has always meant.
///
/// The predicate is a plain `Fn`, so anything it wants to remember across
/// ticks it must own — the loop keeps no state on its behalf beyond the
/// version it has staged.
///
/// **It always spawns.** A box following no channel gets a loop whose every
/// tick does nothing, which costs one sleeping task and buys the thing a
/// shipped `off` used to make impossible: somebody turns updates on in
/// Settings, and this box starts looking without a restart.
pub fn spawn_gated(
	shutdown_tx: watch::Sender<()>,
	mut shutdown_rx: watch::Receiver<()>,
	may_install: impl Fn(&Release) -> bool + Send + Sync + 'static,
) -> Option<JoinHandle<()>> {
	let paths = match Paths::resolve() {
		Ok(v) => v,
		Err(err) => {
			// Not fatal: a node that can't find its own binary can still
			// serve, it just can't replace itself
			warn!("[talebox] No self-update: can't locate this binary ({err}).");
			return None;
		},
	};
	// Tuning, so it stays env: nobody turns the poll interval from a phone.
	let secs = env::var("TALEBOX_UPDATE_SECS")
		.ok()
		.and_then(|v| v.parse().ok())
		.filter(|v| *v > 0)
		.unwrap_or(CHECK_SECS);

	// What the channel says now, so the box announces itself at boot exactly
	// as it always did — and says a word later only when the answer changes.
	// A box with updates off says nothing, which is what a dev run wants.
	let mut following = channel();
	if let Some(name) = &following {
		info!(
			"[talebox] Following the '{name}' channel, every {secs}s ({:?}).",
			paths.current
		);
	}

	Some(tokio::spawn(async move {
		// The deploy's nudge: `release deploy` sends a SIGHUP after its
		// import, and the sleep ends now instead of at the next tick.
		#[cfg(unix)]
		let mut hup =
			tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup()).ok();
		let mut staged: Option<String> = None;
		let mut announced: Option<String> = None;
		loop {
			// Sleep first: a restart shouldn't re-check before the node has
			// finished coming up. A loop holding a staged build asks again
			// on `HELD_SECS`, because all that is left to do is ask.
			let wait = match staged.is_some() {
				true => HELD_SECS.min(secs),
				false => secs,
			};
			let nudged = async {
				#[cfg(unix)]
				if let Some(hup) = hup.as_mut() {
					hup.recv().await;
					return;
				}
				std::future::pending::<()>().await
			};
			tokio::select! {
				_ = shutdown_rx.changed() => return,
				_ = tokio::time::sleep(Duration::from_secs(wait)) => {},
				_ = nudged => info!("[talebox] Nudged; checking the channel now."),
			}
			// The setting, every tick. Turn updates on from a phone and the
			// next look is against the channel you picked; turn them off and
			// this loop goes back to costing one sleeping task.
			let said = channel();
			if said != following {
				match &said {
					Some(name) => info!(
						"[talebox] Following the '{name}' channel, every {secs}s ({:?}).",
						paths.current
					),
					None => info!("[talebox] Updates are off; nothing arrives on its own."),
				}
				following = said;
				// A build staged off the channel we just left isn't an answer
				// to the one we're on now.
				staged = None;
				announced = None;
			}
			let Some(name) = following.as_deref() else {
				continue;
			};
			match poll_once(&paths, name, &may_install, &mut staged).await {
				Outcome::Unchanged => announced = None,
				Outcome::Staged(version) => {
					// Once per build, not once a tick: a held node saying the
					// same thing every minute is how a log stops being read.
					if announced.as_deref() != Some(version.as_str()) {
						info!(
							"[talebox] {version} is staged at {:?}, not in place yet.",
							paths.next()
						);
						announced = Some(version);
					}
				},
				Outcome::Promoted(version) => {
					request_restart(&shutdown_tx, &format!("{version} is in place"));
					return;
				},
			}
		}
	}))
}

/// Logs the failure `serve::run` can't recover from: the node saved and
/// sealed, meant to come back, and couldn't run its own binary.
pub fn reexec_failed(err: &std::io::Error, paths: &Paths) {
	error!(
		"[talebox] Everything is saved and sealed, but exec {:?} failed: {err}. \
		Exiting so a supervisor restarts us; {:?} is the build before this one.",
		paths.current,
		paths.prev()
	);
}

#[cfg(test)]
mod tests {
	use std::{fs, path::Path};

	use pool::{
		Pool,
		release::{
			Channel, Kind, NewArtifact, PublishOptions, RootKey, Updater, host_target,
		},
	};

	use super::*;

	/// The publisher, for the length of one test. Not `K_RELEASE`: these
	/// tests open every key and every pool inside their own folder, because
	/// the alternative is a test that passes or fails depending on what the
	/// box it runs on happens to have in `keys/`.
	const ROOT: [u8; 32] = [7u8; 32];
	/// Newer than anything this repo will ship, so `check` is actionable
	/// without the test having to know what `VERSION` is today.
	const NEXT: &str = "99.0.0";

	/// A staged-update box on the repo's `.tmp/`, kept for the post-mortem
	/// on failure. The guard is the workspace's one
	/// (`common::test_env::TmpDir`, docs/dedup_2026-08-30.md 2.16); this
	/// shim only keeps the module's one-argument call shape.
	struct TmpDir(common::test_env::TmpDir);

	impl TmpDir {
		fn new(what: &str) -> Self {
			Self(common::test_env::TmpDir::new_disk(
				"test_talebox_update",
				what,
			))
		}
	}

	/// A pool of this box's own with one release published to it.
	///
	/// The channel borrows the pool, so the pool comes back and the caller
	/// opens the channel — which is also what [`poll_channel`] exists for:
	/// the join is testable precisely because the pool is an argument here
	/// and a process-wide `common::init::pool()` only in [`poll_once`].
	fn published(dir: &Path, bytes: &[u8]) -> Pool {
		let pool =
			Pool::open_at(dir.join("pool"), &dir.join("family.k"), &dir.join("node.k"))
				.expect("a pool");
		let built = dir.join("built-talebox");
		fs::write(&built, bytes).unwrap();
		let key = RootKey::from_bytes(ROOT);
		Channel::open(&pool, key.public(), "test")
			.unwrap()
			.publish(&key, &PublishOptions {
				version: NEXT.into(),
				artifacts: vec![NewArtifact {
					kind: Kind::Node,
					target: host_target(),
					path: built,
					name: None,
				}],
				..Default::default()
			})
			.expect("to publish");
		pool
	}

	/// **The wave's whole point.** A node whose turn hasn't come still
	/// downloads and verifies the binary; what it doesn't do is put it in
	/// front of the running one.
	#[test]
	fn a_gated_poll_stages_but_puts_nothing_in_place() {
		let tmp = TmpDir::new("gated");
		let pool = published(&tmp.0, b"the new build");
		let chan = Channel::open(&pool, RootKey::from_bytes(ROOT).public(), "test").unwrap();
		let updater = Updater::at(&*tmp.0, "talebox");
		let mut staged = None;

		let outcome = poll_channel(&chan, &updater, &|_| false, &mut staged);

		assert_eq!(outcome, Outcome::Staged(NEXT.into()));
		assert_eq!(fs::read(updater.next()).unwrap(), b"the new build");
		assert!(
			!updater.current().is_file(),
			"the gate said no, so nothing may have been promoted"
		);
		assert_eq!(staged.as_deref(), Some(NEXT));
	}

	/// `Channel::stage` clears and re-downloads, so a held owner would pull
	/// the same artifact once a tick for as long as the wave holds it. The
	/// marker written over `.next` is how the test can tell a download from
	/// a decision.
	#[test]
	fn a_held_loop_does_not_download_what_it_already_staged() {
		let tmp = TmpDir::new("held");
		let pool = published(&tmp.0, b"the new build");
		let chan = Channel::open(&pool, RootKey::from_bytes(ROOT).public(), "test").unwrap();
		let updater = Updater::at(&*tmp.0, "talebox");
		let mut staged = None;
		poll_channel(&chan, &updater, &|_| false, &mut staged);
		fs::write(updater.next(), b"not fetched again").unwrap();

		let outcome = poll_channel(&chan, &updater, &|_| false, &mut staged);

		assert_eq!(outcome, Outcome::Staged(NEXT.into()));
		assert_eq!(
			fs::read(updater.next()).unwrap(),
			b"not fetched again",
			"the second tick staged again instead of just asking"
		);
	}

	/// A boot state that won't read is no ground for a release decision —
	/// it may say the build on offer crash-looped here. One loud line and
	/// nothing staged, rather than a check against a fresh state (POOL-7).
	#[test]
	fn an_unreadable_boot_state_stops_the_release_check_before_it_stages() {
		let tmp = TmpDir::new("torn_boots");
		let pool = published(&tmp.0, b"the new build");
		let chan = Channel::open(&pool, RootKey::from_bytes(ROOT).public(), "test").unwrap();
		let updater = Updater::at(&*tmp.0, "talebox");
		fs::write(updater.boots_path(), "{\"version\": ").unwrap();
		let mut staged = None;

		let outcome = poll_channel(&chan, &updater, &|_| true, &mut staged);

		assert_eq!(outcome, Outcome::Unchanged);
		assert!(!updater.next().is_file(), "nothing was staged on a guess");
		assert!(!updater.current().is_file());
		assert_eq!(staged, None);
	}

	/// …and when the turn comes, the wait cost one rename and no download.
	#[test]
	fn an_open_gate_promotes_what_was_already_staged() {
		let tmp = TmpDir::new("open");
		let pool = published(&tmp.0, b"the new build");
		let chan = Channel::open(&pool, RootKey::from_bytes(ROOT).public(), "test").unwrap();
		let updater = Updater::at(&*tmp.0, "talebox");
		let mut staged = None;
		poll_channel(&chan, &updater, &|_| false, &mut staged);

		// The predicate is handed the release it is deciding about, which is
		// what lets `fed::wave_gate` answer per version rather than per boot.
		let outcome = poll_channel(&chan, &updater, &|r| r.version == NEXT, &mut staged);

		assert_eq!(outcome, Outcome::Promoted(NEXT.into()));
		assert_eq!(fs::read(updater.current()).unwrap(), b"the new build");
		assert!(
			!updater.next().is_file(),
			"the staged binary moved, not copied"
		);
	}

	#[test]
	fn the_updater_gets_the_names_it_writes_beside() {
		let paths = Paths {
			dir: PathBuf::from("/srv/talebox"),
			binary: "talebox".into(),
			current: PathBuf::from("/srv/talebox/talebox"),
		};
		// `pool::cli`'s ReleaseStageArgs: "<binary>.next lands here"
		assert_eq!(paths.next(), PathBuf::from("/srv/talebox/talebox.next"));
		assert_eq!(paths.prev(), PathBuf::from("/srv/talebox/talebox.prev"));
	}

	#[test]
	fn a_binary_resolves_to_its_own_folder_and_name() {
		// Tests in this binary don't race on TALEBOX_BINARY.
		unsafe { env::set_var("TALEBOX_BINARY", "/opt/node/talebox-arm") };
		let paths = Paths::resolve().unwrap();
		assert_eq!(paths.dir, PathBuf::from("/opt/node"));
		assert_eq!(paths.binary, "talebox-arm");
		unsafe { env::remove_var("TALEBOX_BINARY") };
	}

	/// The loop is always there now, so `off` has to be a word the tick
	/// understands rather than a reason not to exist. Every spelling an
	/// installer has ever written into `TALEBOX_UPDATE` means the same
	/// thing, and the schema's own default — `off` — is one of them.
	#[test]
	fn off_is_a_channel_the_tick_does_nothing_about() {
		for said in ["off", "", "  ", "0", "false", "no"] {
			assert_eq!(named(said), None, "'{said}' is not a channel");
		}
		assert_eq!(named("stable"), Some("stable".into()));
		assert_eq!(named(" canary "), Some("canary".into()), "typed by hand");
	}

	/// …and a box nobody has turned follows none, which is what keeps a
	/// dev run and this very test binary from looking for a release.
	#[test]
	fn an_unturned_box_follows_no_channel() {
		assert_eq!(channel(), None);
	}

	fn claim(kind: u64, to: u64, when: u64) -> Claim { Claim { kind, to, when } }

	/// **A promote that did not take is never reported as one.** The log's
	/// newest word names a build this process is not, so the boot that
	/// really ran writes the one row that says the account is wrong — with
	/// both halves of it: what the record claims and what the boot state had
	/// written down.
	#[test]
	fn a_boot_the_log_does_not_name_is_a_release_mismatch_row() {
		common::test_env::log_db();
		let since = common::test_env::log_db_since();
		let tmp = TmpDir::new("reconcile");
		let updater = Updater::at(&*tmp.0, "talebox");
		updater.mark_healthy("0.0.1").unwrap();

		// The intended promotion, and the build that booted instead
		reconcile_with(&updater, Some(claim(KIND_UPDATE, 99000, 1234)));

		let rows = common::test_env::node_logged_since("release_mismatch", since);
		assert_eq!(rows.len(), 1, "one boot, one verdict");
		assert_eq!(rows[0][0], version_number(VERSION), "the build that ran");
		assert_eq!(rows[0][1], 99000, "the build the log claims");
		assert_eq!(rows[0][2], 1234, "when it claims to have happened");
		assert_eq!(rows[0][3], KIND_UPDATE, "which record said it");
		assert_eq!(
			rows[0][4],
			version_number("0.0.1"),
			"and what the boot state had written down"
		);
	}

	/// The other half of the same disagreement: a boot state naming another
	/// build. `mark_started` relabels it silently — a clean slate — and this
	/// row is what says so out loud.
	#[test]
	fn a_boot_state_that_names_another_build_is_a_row_too() {
		common::test_env::log_db();
		let since = common::test_env::log_db_since();
		let tmp = TmpDir::new("reconcile_ledger");
		let updater = Updater::at(&*tmp.0, "talebox");
		updater.mark_healthy("0.0.1").unwrap();

		reconcile_with(&updater, None);

		assert_eq!(
			common::test_env::node_logged_since("release_mismatch", since).len(),
			1
		);
	}

	/// …and the quiet case, which is every ordinary boot: the account agrees
	/// with the build, so nothing is written. A row here would be the log
	/// crying wolf, which is how a real mismatch gets ignored.
	#[test]
	fn a_boot_the_log_names_writes_nothing() {
		common::test_env::log_db();
		let since = common::test_env::log_db_since();
		let tmp = TmpDir::new("reconcile_agree");
		let updater = Updater::at(&*tmp.0, "talebox");
		updater.mark_healthy(VERSION).unwrap();

		reconcile_with(
			&updater,
			Some(claim(KIND_UPDATE, version_number(VERSION), 1234)),
		);

		assert!(common::test_env::node_logged_since("release_mismatch", since).is_empty());
	}

	/// A claim is read out of the column the record put it in: both shapes
	/// carry the build moved to in column 1, and the moment is the log's own
	/// stamp — a promote's `when` column and a rollback's are in different
	/// places, and reading either would order the two records by a clock
	/// that is not the log's.
	#[test]
	fn a_claim_reads_the_column_the_record_put_it_in() {
		assert_eq!(
			claim_of(KIND_UPDATE, 100, [7, 99000, 99, 0, 0]),
			claim(KIND_UPDATE, 99000, 100)
		);
		assert_eq!(
			claim_of(KIND_ROLLBACK, 200, [99000, 7, 3, 600, 199]),
			claim(KIND_ROLLBACK, 7, 200)
		);
	}

	/// Which record's word counts. A rollback is always the later of the two,
	/// so reading only `release_update` would call every boot after a
	/// deliberate rollback a mismatch — a false alarm that costs the row its
	/// meaning.
	#[test]
	fn a_rollback_is_the_later_word_on_the_same_question() {
		let update = claim(KIND_UPDATE, 99000, 100);
		let rollback = claim(KIND_ROLLBACK, 7, 200);
		assert_eq!(later(Some(update), Some(rollback)), Some(rollback));
		// One second, both: the rollback was still written after it
		assert_eq!(
			later(Some(update), Some(claim(KIND_ROLLBACK, 7, 100))),
			Some(claim(KIND_ROLLBACK, 7, 100))
		);
		// …and a box that has only ever promoted reads its update
		assert_eq!(later(Some(update), None), Some(update));
		assert_eq!(later(None, Some(rollback)), Some(rollback));
		assert_eq!(later(None, None), None);
	}

	#[test]
	fn a_restart_is_asked_for_over_the_shutdown_channel() {
		// The whole point: an update takes the SIGTERM path, so every
		// service saves and seals before anything re-execs
		// The whole point: an update takes the SIGTERM path, so every
		// service saves and seals before anything re-execs
		let (tx, rx) = watch::channel(());
		assert!(!rx.has_changed().unwrap());
		request_restart(&tx, "a test");
		assert!(rx.has_changed().unwrap(), "the services were told");
		assert!(restart_pending());
		RESTART.store(false, Ordering::SeqCst);
	}
}
