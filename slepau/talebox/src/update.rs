//! **The self-update seam.** Everything a re-exec needs, and nothing that
//! decides when one should happen.
//!
//! Workstream E splits in two (`docs/talebox_family.md`, "E. Releases"):
//! point 1 is the one binary — this crate — and points 2-5 are the release
//! channel, root-signed heads, staging and rollback, which live in `pool`
//! (`pool::release`, `pool::cli::ReleaseCmd`). This module is where those
//! two halves meet, and they are joined: [`poll_once`] is the join.
//!
//! ## The process lifecycle
//!
//! The part only the one binary can own:
//!
//! - [`Paths`] — where this binary is, and the `<binary>.next` /
//!   `<binary>.prev` names `pool::release::Updater` writes beside it.
//! - the poll loop ([`spawn`]) — ticks on an interval, stops on the same
//!   shutdown every service listens to.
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
//! The crash-loop half of the same contract is *not* here, because it
//! must run before anything else does: `main.rs` marks the boot and rolls
//! back before the runtime is even built, and `serve.rs` marks the node
//! healthy once its listeners are bound. Between them they are
//! `Updater::{mark_started, should_roll_back, roll_back, boot_ok,
//! retire_previous}` — see `docs/talebox_release.md`, "the supervisor's
//! contract".
//!
//! ## Configuration
//!
//! | env | default | meaning |
//! |---|---|---|
//! | `TALEBOX_UPDATE` | unset | the channel to follow (`stable`, `canary`). Unset or `off`/`0` and the loop never spawns — which is what a dev run wants |
//! | `TALEBOX_UPDATE_SECS` | `3600` | how often to look |
//! | `TALEBOX_BINARY` | `current_exe()` | the binary to re-exec, for a supervisor that puts it somewhere else |

use std::{
	env,
	path::PathBuf,
	sync::atomic::{AtomicBool, Ordering},
	time::Duration,
};

use log::{error, info, warn};
use tokio::{sync::watch, task::JoinHandle};

/// The default channel poll interval. A release is a rare event and a
/// pool read is not free; an hour is often enough that a family node is
/// never more than a day behind, and rare enough to be invisible.
pub const CHECK_SECS: u64 = 3600;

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
async fn poll_once(paths: &Paths, channel: &str) -> Outcome {
	use pool::release::{root_public, Channel, Updater, Want};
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
	let updater = Updater::at(&paths.dir, &paths.binary);
	let check = chan.check(crate::VERSION, Some(&updater.boots()));
	if !check.actionable() {
		info!("[talebox] {check}");
		return Outcome::Unchanged;
	}
	let staged = match chan.stage(&updater, &Want::default()) {
		Ok(v) => v,
		Err(err) => {
			warn!("[talebox] Not staging: {err}");
			return Outcome::Unchanged;
		},
	};
	info!("[talebox] {staged}");
	match updater.promote(&staged.version) {
		Ok(promotion) => {
			// `_now`: the next thing this process does is re-exec, and an
			// exec doesn't flush the log writer's task or its transaction
			common::vreji::log_node_now("release_update", promotion.vreji());
			Outcome::Promoted(promotion.to)
		},
		Err(err) => {
			error!("[talebox] Staged but not promoted: {err}");
			Outcome::Staged(staged.version)
		},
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

/// The channel this node follows, or `None` for a node that follows none.
///
/// [`crate::release`] reads the same name but treats `None` as `stable`:
/// handing a phone the family's APK is not the same decision as replacing
/// this box's own binary, and a node that has opted out of the second
/// still serves the first.
pub fn channel_from_env() -> Option<String> {
	match env::var("TALEBOX_UPDATE") {
		Ok(v) if !matches!(v.trim(), "" | "0" | "off" | "false" | "no") => {
			Some(v.trim().to_owned())
		},
		_ => None,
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

/// The poll loop, or `None` when this node doesn't follow a channel.
///
/// One `tokio::spawn` alongside the services, sharing their shutdown, so
/// a node that is going down doesn't start an update on the way out.
pub fn spawn(
	shutdown_tx: watch::Sender<()>,
	mut shutdown_rx: watch::Receiver<()>,
) -> Option<JoinHandle<()>> {
	let channel = channel_from_env()?;
	let paths = match Paths::resolve() {
		Ok(v) => v,
		Err(err) => {
			// Not fatal: a node that can't find its own binary can still
			// serve, it just can't replace itself
			warn!("[talebox] No self-update: can't locate this binary ({err}).");
			return None;
		},
	};
	let secs = env::var("TALEBOX_UPDATE_SECS")
		.ok()
		.and_then(|v| v.parse().ok())
		.filter(|v| *v > 0)
		.unwrap_or(CHECK_SECS);

	info!(
		"[talebox] Following the '{channel}' channel, every {secs}s ({:?}).",
		paths.current
	);
	Some(tokio::spawn(async move {
		let mut tick = tokio::time::interval(Duration::from_secs(secs));
		// The first tick is immediate; a restart shouldn't re-check before
		// the node has finished coming up
		tick.tick().await;
		loop {
			tokio::select! {
				_ = shutdown_rx.changed() => return,
				_ = tick.tick() => {},
			}
			match poll_once(&paths, &channel).await {
				Outcome::Unchanged => {},
				Outcome::Staged(version) => {
					info!("[talebox] {version} is staged at {:?}.", paths.next())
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
	use super::*;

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
		env::set_var("TALEBOX_BINARY", "/opt/node/talebox-arm");
		let paths = Paths::resolve().unwrap();
		assert_eq!(paths.dir, PathBuf::from("/opt/node"));
		assert_eq!(paths.binary, "talebox-arm");
		env::remove_var("TALEBOX_BINARY");
	}

	#[test]
	fn a_restart_is_asked_for_over_the_shutdown_channel() {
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
