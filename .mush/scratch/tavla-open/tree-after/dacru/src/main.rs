//! dacru — the filesystem door. A mount, not a screen.
//!
//! A client, forever: own device key, own token, own journal, own data
//! dir — on a laptop that also runs the app, dacru is a second device.
//! See `docs/dacru.md`.

// The mount's kernel door, and the unit that keeps one up. Everything else
// dacru does lives in the library half, where the talebox `it` suite can
// drive it for real — see `lib.rs`.
mod daemon;
mod fs;

use std::{
	io,
	path::{Path, PathBuf},
	sync::{
		Arc, Mutex,
		atomic::{AtomicBool, Ordering},
	},
};

use clap::{Parser, Subcommand};
use client::{
	blobs::BlobCache,
	cache::Cache,
	conn,
	journal::Journal,
	secret::{DeviceKey, TokenStore},
};
use dacru::{
	adopt,
	canon::TreeRoom,
	clock,
	courier::Courier,
	facets::{FacetRooms, NodeFacets},
	history,
	hosts::HostsRoom,
	ingest,
	kurji::{KurjiRoom, NodeCounter},
	lock::LockOk,
	machines, outbox, paths, pin, rehearse, rules, session, status, sync, takeout,
	versions, watch,
	world::World,
};
use fs::DacruFs;

#[derive(Parser)]
#[command(name = "dacru", about = "The filesystem door: a mount, not a screen")]
struct Cli {
	/// Where dacru keeps its things (token, device key, journal, cache).
	/// Defaults to `$DACRU_DATA`, then `~/.local/share/dacru`.
	#[arg(long, global = true)]
	data: Option<PathBuf>,
	#[command(subcommand)]
	cmd: Cmd,
}

#[derive(Subcommand)]
enum MachinesCmd {
	/// Relabel one of your machines — the tree is keyed by its id, so
	/// nothing moves
	Rename { name: String, to: String },
}

#[derive(Subcommand)]
enum Cmd {
	/// Sign in to your family. A mount that's up picks it up by itself
	Login {
		user: String,
		/// The family root key in hex, or an invite `{root, secret, at?}` —
		/// saved, stored and dialled from then on. With no invite `at`, the
		/// record comes from `TALEBOX_RECORD` or the directory list
		#[arg(long)]
		family: Option<String>,
	},
	/// Mount your notes at a directory — stays in the foreground, Ctrl-C
	/// unmounts. `dacru daemon` keeps one up for you instead
	Mount { dir: PathBuf },
	/// Read a folder and send it to your node — a manifest and a receipt
	/// stay behind, and running it again picks up where it left off
	Ingest {
		dir: PathBuf,
		/// Skip the first-time summary and prompt
		#[arg(long)]
		yes: bool,
		/// Present this nice name instead of this machine's hostname — the
		/// tree is keyed by the device key, so this only relabels
		#[arg(long = "as", value_name = "NAME")]
		as_name: Option<String>,
		/// Claim the tree already filed under this nice name (a reinstall's
		/// road) — the old install's next ingest is refused
		#[arg(long, value_name = "NAME")]
		adopt: Option<String>,
	},
	/// This box's machines: the list, and the relabel — the tree is keyed
	/// by the device id, so a rename never moves an entry
	Machines {
		/// Print the list as JSON
		#[arg(long)]
		json: bool,
		#[command(subcommand)]
		cmd: Option<MachinesCmd>,
	},
	/// Move a Google Takeout in: your photos land in the gallery, with
	/// their albums and the dates Google had for them. Safe to run again
	Takeout { dir: PathBuf },
	/// The dry run: the same walk and skip ladder, nothing uploaded,
	/// nothing written — see the plan before you commit
	Rehearse {
		/// Folders to walk — the same list `watch` takes
		#[arg(required = true)]
		dirs: Vec<PathBuf>,
		/// Skip hashing — quicker, but no already-on-your-node line
		#[arg(long)]
		fast: bool,
	},
	/// The cutover ceremony: verify every byte is on your node, then swap
	/// the folder for a window into the mount — originals to your trash
	Adopt {
		dir: PathBuf,
		/// Put the originals back from the trash
		#[arg(long)]
		undo: bool,
	},
	/// What your trash holds — the folders adopt moved aside
	Trash {
		/// Let one entry go for good
		#[arg(long)]
		empty: Option<String>,
	},
	/// Forgets your token — the mount stops working until you log in again.
	/// Doesn't touch the journal, so a later `login` picks up right where
	/// you left off
	Logout,
	/// Keep folders flowing to your node — a look on a timer, receipts
	Watch {
		/// Folders to watch (remembered for next time)
		dirs: Vec<PathBuf>,
		/// Seconds between looks
		#[arg(long, default_value_t = 60)]
		every: u64,
		/// One look, then leave
		#[arg(long)]
		once: bool,
	},
	/// One line of truth: signed in or out, whether your mount is up, and
	/// what's waiting
	Status {
		/// The same, as JSON — for a machine to read
		#[arg(long)]
		json: bool,
	},
	/// Keep your mount up by itself: it's there when you log in, it
	/// survives anything you quit, and it's gone when you log out
	Daemon {
		/// Where to mount — remembered, and `~/tale` if you never say
		dir: Option<PathBuf>,
		/// Stop it coming back
		#[arg(long)]
		off: bool,
	},
	/// Keep a photo's bytes here — fetched ahead, under the quota, and
	/// never dropped to make room
	Pin {
		path: PathBuf,
		/// Let it go again: it can be dropped when the cache needs room
		#[arg(long)]
		off: bool,
	},
	/// The explicit delete verb — asks first. The note stays in your
	/// node's trash for 30 days: `dacru history` lists it, `dacru restore
	/// <id>` brings it back
	Rm { path: PathBuf },
	/// A note's steps back, newest first — or, with no path, your trash:
	/// what you deleted lately and can still bring back
	History { path: Option<PathBuf> },
	/// Back one step: the note is what it was before the last edit. An
	/// undo is a new version, so undoing it again puts you right back
	Undo { path: PathBuf },
	/// A tree entry's prior versions, newest first — when, the size, the
	/// short blake3, who held it. `restore <path>@<stamp|b3>` puts one back
	Versions { path: PathBuf },
	/// Pick a step from `dacru history <path>`, or bring a deleted note
	/// back by its id. A path with an `@<stamp>`/`@<b3>` pin is a tree
	/// entry's version instead — see `dacru versions`
	Restore {
		/// The file — `notes.md`, or `hosts/laptop/notes.txt@<stamp|b3>`
		spec: String,
		/// The step to go back to (`0` is the newest, what `undo` takes) —
		/// notes only
		#[arg(long, default_value_t = 0)]
		to: usize,
	},
}

fn main() {
	env_logger::init();
	let cli = Cli::parse();
	let data = session::data_dir(cli.data);
	let code = match cli.cmd {
		Cmd::Login { user, family } => session::login(&data, &user, family),
		Cmd::Mount { dir } => mount(&data, &dir),
		Cmd::Ingest {
			dir,
			yes,
			as_name,
			adopt,
		} => ingest::run_cmd(&data, &dir, yes, &ingest::Options { as_name, adopt }),
		Cmd::Takeout { dir } => takeout::run(&data, &dir),
		Cmd::Rehearse { dirs, fast } => rehearse::run(&data, &dirs, fast),
		Cmd::Adopt { dir, undo } => adopt::run(&data, &dir, undo),
		Cmd::Trash { empty } => adopt::trash_cmd(&data, empty),
		Cmd::Logout => session::logout(&data),
		Cmd::Machines { json, cmd } => machines::run(
			&data,
			json,
			cmd.map(|c| match c {
				MachinesCmd::Rename { name, to } => machines::Cmd::Rename { name, to },
			}),
		),
		Cmd::Watch { dirs, every, once } => watch::run(&data, dirs, every, once),
		Cmd::Status { json } => status::run(&data, json),
		Cmd::Daemon { dir, off } => daemon::install(&data, dir, off),
		Cmd::Pin { path, off } => pin::pin(&data, &path, off),
		Cmd::Rm { path } => session::rm(&path),
		Cmd::History { path } => history::run(&data, path.as_deref()),
		Cmd::Undo { path } => history::undo(&data, &path),
		Cmd::Versions { path } => versions::run(&data, &path),
		Cmd::Restore { spec, to } => match versions::split_pin(&spec) {
			(what, Some(pin)) => versions::restore(&data, Path::new(what), pin),
			(what, None) => history::restore(&data, Path::new(what), to),
		},
	};
	std::process::exit(code);
}

/// What each room's write queue may hold, as a fraction of the payload
/// cache's quota.
///
/// A queued op is a line of JSON — a few hundred bytes — and the bytes it
/// names live in the spool beside the cache, so this is not a size meant
/// to match the payloads. It is the bound that makes a runaway queue an
/// `ENOSPC` a person can see (DACRU-4/5) instead of a data dir that grows
/// until the disk stops: a sixteenth of a laptop's default gigabyte is
/// room for a few hundred thousand queued writes — far more work than the
/// cache beside it can hold — and it shrinks with the cache on a box that
/// sets a smaller one. Both queues get the same share: neither the tree
/// nor the dock is the one that matters more.
const QUEUE_SHARE: u64 = 16;

/// The mount's way to end itself from another thread, once there is a
/// mount to end. `None` until the kernel has it.
type Unmounter = Arc<Mutex<Option<fuser::SessionUnmounter>>>;

/// A mount whose wire half stopped serves a cache nobody is refreshing:
/// every read is yesterday's and every save waits for a thread that isn't
/// there. So if this thread ever ends before the teardown does — a panic,
/// a runtime that wouldn't start — the mount is told (the badge `dacru
/// status` and the app already read), the person is told, and the mount
/// comes down (R21).
struct Deaf {
	world: Arc<Mutex<World>>,
	data: PathBuf,
	dir: PathBuf,
	unmounter: Unmounter,
	/// Set by the teardown before it stops the core: an orderly end says
	/// nothing at all.
	torn_down: Arc<AtomicBool>,
}

impl Drop for Deaf {
	fn drop(&mut self) {
		if self.torn_down.load(Ordering::SeqCst) {
			return;
		}
		// The same badge a signed-out session wears, for the same reason:
		// nothing here is reaching your node. Both halves of it, so the
		// xattr on the root and `dacru status` in another terminal agree.
		let now = clock::now_secs();
		self.world.lock_ok().signed_out = Some(now);
		std::fs::write(paths::signed_out(&self.data), now.to_string()).ok();
		eprintln!(
			"Lost the half of the mount that talks to your node — nothing here would \
			 reach it. Unmounting {}; `dacru mount {}` starts over.",
			self.dir.display(),
			self.dir.display()
		);
		let unmounted = match self.unmounter.lock_ok().as_mut() {
			Some(unmounter) => unmounter.unmount(),
			None => Ok(()), // nothing mounted yet — nothing to strand
		};
		if let Err(err) = unmounted {
			eprintln!(
				"Couldn't unmount {} ({err}) — something still using it? Close it and \
				 run `fusermount -u {}`.",
				self.dir.display(),
				self.dir.display()
			);
		}
	}
}

fn mount(data: &std::path::Path, dir: &std::path::Path) -> i32 {
	let cfg = session::config(data, None);
	let token = session::token_store(data).get();
	if token.is_none() {
		eprintln!("Not signed in — `dacru login <user>` first. Mounting the cache anyway.");
	}

	let cache = match Cache::open(paths::cache(data)) {
		Ok(c) => c,
		Err(err) => {
			eprintln!("Couldn't open {}: {err}", data.display());
			return 1;
		},
	};
	let world = Arc::new(Mutex::new(World::new()));
	sync::prime(&world, &cache);
	world.lock_ok().load_grace(paths::grace(data));

	// The rooms share one payload cache under the data dir (verified,
	// size-bounded, ENOSPC when the quota's spent): hosts/ reads through
	// it, the tree room (mounted at the root itself) reads and births
	// through it
	let payloads = client::blobs::DEFAULT_QUOTA;
	let blob_cache = match BlobCache::open(paths::blobs(data), payloads) {
		Ok(c) => Arc::new(Mutex::new(c)),
		Err(err) => {
			eprintln!("Couldn't open the blob cache at {}: {err}", data.display());
			return 1;
		},
	};
	// …and both write queues are bounded off it (R16). They used to be
	// `None` — unlimited — which left the whole ENOSPC design firing only
	// on a truly full disk, and a runaway drainer filling the data dir
	// with nobody to tell.
	let queue = Some(payloads / QUEUE_SHARE);
	// One courier for every room: the rooms answer from what they hold and
	// hand it what they don't — it dials, on the sync thread's runtime,
	// with the token the syncer hands it (D9: the FUSE thread never
	// touches a socket)
	let (courier, errands) = Courier::new(
		session::media_config(cfg.target.base.clone()),
		Some(session::lanli_config(cfg.target.base.clone())),
		token.clone(),
	);
	let hosts_room = Arc::new(Mutex::new(HostsRoom::with_courier(
		courier.clone(),
		blob_cache.clone(),
	)));
	// The tree room: the canonical root, writable — its ops journal under
	// the data dir and the courier drains them whenever the node answers
	let tree_room =
		match TreeRoom::with_courier(courier.clone(), blob_cache.clone(), data, queue) {
			Ok(r) => Arc::new(Mutex::new(r)),
			Err(err) => {
				eprintln!("Couldn't start the tree room: {err}");
				return 1;
			},
		};
	// The facet rooms (by-date/, by-kind/, …): lanli's derived views,
	// rendered under kurji/ when lanli answers — absent, they just don't
	// appear
	let facet_rooms = Arc::new(Mutex::new(FacetRooms::new(
		Box::new(NodeFacets::with_courier(courier.clone())),
		blob_cache.clone(),
	)));
	// The dock: the counter as files — flat, mostly reads, and a dropped
	// file rides its own spool to the gallery's upload door. Assembled by
	// hand rather than through `with_courier`, which is the same three
	// lines with no room for a quota.
	let media_room = match KurjiRoom::with_wire(
		Box::new(NodeCounter::with_courier(courier.clone())),
		Some(courier.clone()),
		blob_cache,
		data,
		queue,
	) {
		Ok(r) => Arc::new(Mutex::new(r)),
		Err(err) => {
			eprintln!("Couldn't start the media room: {err}");
			return 1;
		},
	};

	// Everything a syscall decides lands in the outbox — on disk before
	// the syscall answers — and the wire half is nudged to carry it out
	let (outbox, nudges) = match outbox::Outbox::open(data) {
		Ok(o) => o,
		Err(err) => {
			eprintln!("Couldn't open the outbox at {}: {err}", data.display());
			return 1;
		},
	};
	// A second device in every sense: its own key, its own journal. Opened
	// before the mount, so a journal that won't open is a mount that never
	// happens — not one that serves and drops every save (DACRU-3).
	let device = match DeviceKey::open(paths::device_key(data)) {
		Ok(k) => Arc::new(k),
		Err(err) => {
			eprintln!("Couldn't open your device key at {}: {err}", data.display());
			return 1;
		},
	};
	let journal = match Journal::open(paths::journal(data)) {
		Ok(j) => j.signed_by(device),
		Err(err) => {
			eprintln!("Couldn't open the journal at {}: {err}", data.display());
			return 1;
		},
	};

	// ── the wire's own thread, up *before* the mount ────────────────────
	//
	// The signal handlers have to be installed before there is a kernel
	// mount to strand, and tokio installs one where it is asked to: a
	// SIGTERM between `Session::new` and a handler registered after it was
	// plain default death, and default death leaves "Transport endpoint is
	// not connected" behind for a person to clean up by hand (R21). The
	// other way to close that window is fuse's own `auto_unmount`, which
	// wants `allow_other` — every account on the machine reading your
	// notes — so: registered first, and the main thread waits below until
	// they are up.
	//
	// Nothing dials until the mount says go, which keeps the property the
	// order used to keep: a doomed start says only what went wrong.
	let unmounter: Unmounter = Arc::new(Mutex::new(None));
	let torn_down = Arc::new(AtomicBool::new(false));
	let (armed, listening) = std::sync::mpsc::channel::<Result<(), String>>();
	let (say_go, go) = tokio::sync::oneshot::channel::<()>();
	let (took_mount, mounted) = tokio::sync::oneshot::channel::<fuser::SessionUnmounter>();
	let (dialed, core) = std::sync::mpsc::channel::<conn::Handle>();
	let wire = std::thread::spawn({
		let world = world.clone();
		let data = data.to_owned();
		let dir = dir.to_owned();
		let outbox = outbox.clone();
		let unmounter = unmounter.clone();
		let torn_down = torn_down.clone();
		move || {
			let rt = match tokio::runtime::Runtime::new() {
				Ok(rt) => rt,
				Err(err) => {
					armed.send(Err(err.to_string())).ok();
					return;
				},
			};
			let listeners = {
				use tokio::signal::unix::{SignalKind, signal};
				// `signal` installs the handler where it is called, and needs
				// a runtime to hang it on — the one below, which then delivers
				// what it caught. A signal that arrives before the mount does
				// waits in the channel and unmounts the moment there is
				// something to unmount.
				let _on = rt.enter();
				match (
					signal(SignalKind::interrupt()),
					signal(SignalKind::terminate()),
				) {
					(Ok(int), Ok(term)) => Ok((int, term)),
					(Err(err), _) | (_, Err(err)) => Err(err.to_string()),
				}
			};
			let (mut int, mut term) = match listeners {
				Ok(both) => {
					if armed.send(Ok(())).is_err() {
						return; // nobody is mounting after all
					}
					both
				},
				Err(why) => {
					armed.send(Err(why)).ok();
					return;
				},
			};
			// From here on this thread stopping is a mount nobody is
			// refreshing — including a panic, which is why this is a guard
			let _deaf = Deaf {
				world: world.clone(),
				data: data.clone(),
				dir: dir.clone(),
				unmounter,
				torn_down,
			};
			rt.block_on(async move {
				let (signals, heard) = tokio::sync::mpsc::unbounded_channel();
				tokio::spawn(async move {
					loop {
						tokio::select! {
							_ = int.recv() => {},
							_ = term.recv() => {},
						}
						if signals.send(()).is_err() {
							break;
						}
					}
				});
				tokio::spawn(async move {
					// A kill must not strand the kernel mount ("Transport
					// endpoint is not connected") — unmount on SIGINT/SIGTERM,
					// which ends `run()`.
					let Ok(mut unmounter) = mounted.await else {
						return; // the mount never happened
					};
					unmount_on_signals(heard, || unmounter.unmount(), &dir).await;
				});
				if go.await.is_err() {
					return; // a doomed start: not a byte on the wire
				}
				// The rooms' errands run here too — one runtime for the whole
				// wire
				tokio::spawn(errands.run());
				let (handle, events) = conn::spawn(cfg.clone(), token.clone(), journal);
				// The teardown's end of the core, so it can stop this loop and
				// then wait for its last flush (R21)
				if dialed.send(handle.clone()).is_err() {
					return;
				}
				let syncer = sync::Syncer {
					handle,
					cache,
					world,
					cfg,
					token,
					courier,
					data: data.clone(),
					signed_out_since: None,
					waiting: 0,
					outbox,
					retry_at: None,
				};
				syncer
					.run(events, nudges, session::token_store(&data))
					.await;
			});
		}
	});

	// The handlers first, then the mount — so a failure (bad dir, fuse
	// missing) is the only output, and no signal in between is a stranded
	// mountpoint.
	match listening.recv() {
		Ok(Ok(())) => {},
		Ok(Err(why)) => {
			eprintln!("Couldn't get ready to unmount cleanly ({why}) — not mounting.");
			return 1;
		},
		Err(_) => {
			eprintln!("Couldn't start the half that talks to your node — not mounting.");
			return 1;
		},
	}
	let mut options = fuser::Config::default();
	options.mount_options = vec![
		fuser::MountOption::FSName("dacru".into()),
		fuser::MountOption::NoAtime,
		fuser::MountOption::DefaultPermissions,
	];
	let mut session = match fuser::Session::new(
		DacruFs::new(
			world.clone(),
			hosts_room,
			tree_room,
			facet_rooms,
			media_room,
			outbox.clone(),
		),
		dir,
		&options,
	) {
		Ok(s) => s,
		Err(err) => {
			eprintln!("Couldn't mount {}: {err}", dir.display());
			// Nothing was mounted and nothing dialed: an orderly end, so the
			// wire thread's guard has nothing to announce on its way out.
			torn_down.store(true, Ordering::SeqCst);
			return 1;
		},
	};
	// Both ends of the mount's own kill switch: the signals task waits for
	// one, the wire thread's guard keeps the other for the day it stops
	// without being asked to.
	*unmounter.lock_ok() = Some(session.unmount_callable());
	took_mount.send(session.unmount_callable()).ok();
	// Adopt reads this: where the window is, while a mount is up
	if let Ok(here) = dir.canonicalize() {
		std::fs::write(paths::mountpoint(data), here.to_string_lossy().as_bytes()).ok();
	}

	// A stale marker from a previous run says nothing about this one
	std::fs::remove_file(paths::signed_out(data)).ok();

	// The mount is real: the wire may dial
	say_go.send(()).ok();
	let handle = match core.recv() {
		Ok(handle) => handle,
		Err(_) => {
			// The guard on that thread has already said so and taken the
			// mount down; there is nothing left here to serve.
			return 1;
		},
	};

	println!(
		"Mounted at {} — .by-id/, hosts/, chunks/, kurji/ inside, plus your own \
		 folders. Ctrl-C to unmount.",
		dir.display()
	);
	// The kernel has it now, so a `Type=notify` unit can stop waiting: this
	// is the moment there really are files at the mountpoint. Nothing at
	// all when nobody started us (`daemon::ready`).
	daemon::ready();
	let ran = session.run();

	// ── the teardown ───────────────────────────────────────────────────
	//
	// In this order, and the order is the point (R21): the flag first, so
	// the wire thread's guard knows this end is ours; then the core stops,
	// which ends the syncer's loop; then we *wait* for that loop, because
	// its last act is the cache flush that makes the next cold start
	// honest; and only then is grace cleared — a syncer still running
	// could otherwise write `grace.json` back out after the unmount and
	// leave names behind that nothing will ever answer for.
	torn_down.store(true, Ordering::SeqCst);
	handle.shutdown();
	if wire.join().is_err() {
		eprintln!(
			"The half that talks to your node ended badly — your last changes may still be waiting here."
		);
	}
	world.lock_ok().clear_grace();
	// …and the mount is no longer a wall the other verbs walk around —
	// unless the marker now names a newer mount of this data dir, whose
	// claim must outlive ours (`rules::forget_mount` says why).
	rules::forget_mount(data, dir);
	match ran {
		Ok(()) => 0,
		Err(err) => {
			eprintln!("The mount at {} broke: {err}", dir.display());
			1
		},
	}
}

/// Unmounts on the first signal — and tries again on every one after
/// while it keeps failing. A shell sitting inside the mount, an editor
/// with a note open, keep the kernel's mount busy; the failure used to be
/// swallowed and the one-shot handler never fired again, which left
/// `kill -9` and a stranded mount as the only way out. Ends once the
/// unmount took (which ends `session.run()`), or when nobody sends
/// signals anymore.
async fn unmount_on_signals(
	mut signals: tokio::sync::mpsc::UnboundedReceiver<()>,
	mut unmount: impl FnMut() -> io::Result<()>,
	dir: &std::path::Path,
) {
	while signals.recv().await.is_some() {
		match unmount() {
			Ok(()) => return,
			Err(err) => eprintln!(
				"Couldn't unmount {} ({err}) — something still using it? Ctrl-C again to retry.",
				dir.display()
			),
		}
	}
}

#[cfg(test)]
mod tests {
	use std::sync::atomic::{AtomicUsize, Ordering};

	use super::*;

	/// DACRU-2: the unmount failing (a busy mount) isn't swallowed, and
	/// the next Ctrl-C tries again — the handler is not one-shot.
	#[tokio::test]
	async fn a_second_ctrl_c_tries_the_unmount_again() {
		let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
		let tries = Arc::new(AtomicUsize::new(0));
		let counted = tries.clone();
		let unmount = move || {
			if counted.fetch_add(1, Ordering::SeqCst) == 0 {
				Err(io::Error::other("Device or resource busy"))
			} else {
				Ok(())
			}
		};
		tx.send(()).unwrap();
		tx.send(()).unwrap();
		tx.send(()).unwrap();
		unmount_on_signals(rx, unmount, std::path::Path::new("/mnt/notes")).await;
		assert_eq!(
			tries.load(Ordering::SeqCst),
			2,
			"failed once, took the second time, done"
		);
	}
}
