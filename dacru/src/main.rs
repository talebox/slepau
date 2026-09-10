//! dacru — the filesystem door. A mount, not a screen.
//!
//! A client, forever: own device key, own token, own journal, own data
//! dir — on a laptop that also runs the app, dacru is a second device.
//! See `docs/dacru.md`.

mod daemon;
mod fs;
mod names;
mod outbox;
mod status;
mod sync;
mod title;
mod tree;
mod world;

use std::{
	io,
	path::PathBuf,
	sync::{Arc, Mutex},
};

use clap::{Parser, Subcommand};
use client::{
	blobs::BlobCache,
	cache::Cache,
	conn,
	journal::Journal,
	secret::{DeviceKey, FileToken, TokenStore},
};
// The ingest pipeline, the rooms and the session verbs live in the library
// half (`dacru::ingest`, `dacru::hosts`, `dacru::canon`, `dacru::session`),
// where the talebox `it` suite can drive them for real — see `lib.rs`.
use dacru::{
	adopt,
	canon::TreeRoom,
	courier::Courier,
	facets::{FacetRooms, NodeFacets},
	history,
	hosts::HostsRoom,
	ingest,
	kurji::KurjiRoom,
	paths, pin, rehearse, session, takeout, watch,
};
use fs::DacruFs;
use world::World;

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
enum Cmd {
	/// Sign in to your node. A mount that's up picks it up by itself
	Login {
		user: String,
		/// Your node, e.g. `https://tale.example` — saved for `mount`
		#[arg(long)]
		node: Option<String>,
	},
	/// Mount your notes at a directory — stays in the foreground, Ctrl-C
	/// unmounts. `dacru daemon` keeps one up for you instead
	Mount {
		dir: PathBuf,
		#[arg(long)]
		node: Option<String>,
	},
	/// Read a folder and send it to your node — a manifest and a receipt
	/// stay behind, and running it again picks up where it left off
	Ingest {
		dir: PathBuf,
		/// Skip the first-time summary and prompt
		#[arg(long)]
		yes: bool,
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
		/// The same, as JSON — what the app reads over your shoulder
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
	/// Pick a step from `dacru history <path>`, or bring a deleted note
	/// back by its id
	Restore {
		path: PathBuf,
		/// The step to go back to (`0` is the newest, what `undo` takes)
		#[arg(long, default_value_t = 0)]
		to: usize,
	},
}

fn main() {
	env_logger::init();
	let cli = Cli::parse();
	let data = session::data_dir(cli.data);
	let code = match cli.cmd {
		Cmd::Login { user, node } => session::login(&data, &user, node),
		Cmd::Mount { dir, node } => mount(&data, &dir, node),
		Cmd::Ingest { dir, yes } => ingest::run_cmd(&data, &dir, yes),
		Cmd::Takeout { dir } => takeout::run(&data, &dir),
		Cmd::Rehearse { dirs, fast } => rehearse::run(&data, &dirs, fast),
		Cmd::Adopt { dir, undo } => adopt::run(&data, &dir, undo),
		Cmd::Trash { empty } => adopt::trash_cmd(&data, empty),
		Cmd::Logout => session::logout(&data),
		Cmd::Watch { dirs, every, once } => watch::run(&data, dirs, every, once),
		Cmd::Status { json } => status::run(&data, json),
		Cmd::Daemon { dir, off } => daemon::install(&data, dir, off),
		Cmd::Pin { path, off } => pin::pin(&data, &path, off),
		Cmd::Rm { path } => session::rm(&path),
		Cmd::History { path } => history::run(&data, path.as_deref()),
		Cmd::Undo { path } => history::undo(&data, &path),
		Cmd::Restore { path, to } => history::restore(&data, &path, to),
	};
	std::process::exit(code);
}

fn mount(data: &std::path::Path, dir: &std::path::Path, node: Option<String>) -> i32 {
	let cfg = session::config(data, node);
	let token = FileToken::new(paths::token(data)).get();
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
	world.lock().unwrap().load_grace(paths::grace(data));

	// The rooms share one payload cache under the data dir (verified,
	// size-bounded, ENOSPC when the quota's spent): hosts/ reads through
	// it, the tree room (mounted at the root itself) reads and births
	// through it
	let blob_cache = match BlobCache::open(paths::blobs(data), client::blobs::DEFAULT_QUOTA)
	{
		Ok(c) => Arc::new(Mutex::new(c)),
		Err(err) => {
			eprintln!("Couldn't open the blob cache at {}: {err}", data.display());
			return 1;
		},
	};
	// One courier for every room: the rooms answer from what they hold and
	// hand it what they don't — it dials, on the sync thread's runtime,
	// with the token the syncer hands it (D9: the FUSE thread never
	// touches a socket)
	let (courier, errands) = Courier::new(
		session::media_config(cfg.node.clone()),
		Some(session::lanli_config(cfg.node.clone())),
		token.clone(),
	);
	let hosts_room = Arc::new(Mutex::new(HostsRoom::with_courier(
		courier.clone(),
		blob_cache.clone(),
	)));
	// The tree room: the canonical root, writable — its ops journal under
	// the data dir and the courier drains them whenever the node answers
	let tree_room =
		match TreeRoom::with_courier(courier.clone(), blob_cache.clone(), data, None) {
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
	// file rides its own spool to the gallery's upload door
	let media_room = match KurjiRoom::with_courier(courier.clone(), blob_cache, data) {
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

	// The mount next, so a failure (bad dir, fuse missing) is the only
	// output — no wire chatter after a doomed start.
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
			return 1;
		},
	};
	let mut unmounter = session.unmount_callable();
	// Adopt reads this: where the window is, while a mount is up
	if let Ok(here) = dir.canonicalize() {
		std::fs::write(paths::mountpoint(data), here.to_string_lossy().as_bytes()).ok();
	}

	// A stale marker from a previous run says nothing about this one
	std::fs::remove_file(paths::signed_out(data)).ok();

	// The wire lives on its own thread: fuser owns this one until unmount
	let sync_world = world.clone();
	let data_owned = data.to_owned();
	let mount_dir = dir.to_owned();
	std::thread::spawn(move || {
		let rt = tokio::runtime::Runtime::new().expect("a tokio runtime");
		// A kill must not strand the kernel mount ("Transport endpoint is
		// not connected") — unmount on SIGINT/SIGTERM, which ends `run()`.
		rt.spawn(async move {
			use tokio::signal::unix::{SignalKind, signal};
			let mut int = signal(SignalKind::interrupt()).expect("a signal handler");
			let mut term = signal(SignalKind::terminate()).expect("a signal handler");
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
			unmount_on_signals(heard, || unmounter.unmount(), &mount_dir).await;
		});
		// The rooms' errands run here too — one runtime for the whole wire
		rt.spawn(errands.run());
		rt.block_on(async move {
			let (handle, events) = conn::spawn(cfg.clone(), token.clone(), journal);
			let syncer = sync::Syncer {
				handle,
				cache,
				world: sync_world,
				cfg,
				token,
				courier,
				data: data_owned.clone(),
				signed_out_since: None,
				waiting: 0,
				outbox,
				retry_at: None,
			};
			syncer
				.run(events, nudges, FileToken::new(paths::token(&data_owned)))
				.await;
		});
	});

	println!(
		"Mounted at {} — .by-id/, hosts/, chunks/, kurji/ inside, plus your own \
		 folders. Ctrl-C to unmount.",
		dir.display()
	);
	// The kernel has it now, so a `Type=notify` unit can stop waiting: this
	// is the moment there really are files at the mountpoint. Nothing at
	// all when nobody started us (`daemon::ready`).
	daemon::ready();
	match session.run() {
		Ok(()) => {
			// Grace names live until TTL *or unmount* — this is the unmount
			world.lock().unwrap().clear_grace();
			// …and the mount is no longer a wall the other verbs walk around
			std::fs::remove_file(paths::mountpoint(data)).ok();
			0
		},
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

	/// D14: the journal names live in `paths::journal_dirs` now, and the
	/// outbox's is one of them. This is the seam where drift would come
	/// back — `outbox` still owns its own `DIR` constant, so the two have
	/// to be checked against each other until that module moves lib-side
	/// and the constant becomes a re-export.
	#[test]
	fn the_outbox_is_the_directory_the_paths_table_names() {
		let data = std::path::Path::new("/d");
		let listed = paths::journal_dirs(data);
		assert!(
			listed
				.iter()
				.any(|(name, at)| *name == outbox::DIR && *at == data.join(outbox::DIR)),
			"outbox::DIR is `{}`, and journal_dirs names {:?}",
			outbox::DIR,
			listed.iter().map(|(name, _)| *name).collect::<Vec<_>>()
		);
	}
}
