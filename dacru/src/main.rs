//! dacru — the filesystem door. A mount, not a screen.
//!
//! A client, forever: own device key, own token, own journal, own data
//! dir — on a laptop that also runs the app, dacru is a second device.
//! See `docs/dacru.md`.

mod fs;
mod names;
mod outbox;
mod sync;
mod title;
mod tree;
mod world;

use std::{
	io::{self, BufRead, Write},
	path::PathBuf,
	sync::{Arc, Mutex},
};

use clap::{Parser, Subcommand};
use client::{
	blobs::BlobCache,
	cache::Cache,
	conn::{self, Config},
	journal::Journal,
	secret::{DeviceKey, FileToken, TokenStore},
};
// The ingest pipeline and the rooms live in the library half
// (`dacru::ingest`, `dacru::hosts`, `dacru::canon`), where the talebox
// `it` suite can drive them for real — see `lib.rs`.
use dacru::{
	adopt,
	canon::TreeRoom,
	courier::Courier,
	facets::{FacetRooms, NodeFacets},
	history,
	hosts::HostsRoom,
	ingest, node_url, rehearse, watch,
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
	/// Mount your notes at a directory (stays in the foreground; M4 grows
	/// the user unit)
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
	/// The dry run: the same walk and skip ladder, nothing uploaded,
	/// nothing written — see the plan before you commit
	Rehearse {
		dir: PathBuf,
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
	/// One line of truth: signed in or out, and what's waiting
	Status,
	/// Prefetch a file's payload under the quota (arrives with the media
	/// room, M3)
	Pin { path: PathBuf },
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
	let data = data_dir(cli.data);
	let code = match cli.cmd {
		Cmd::Login { user, node } => login(&data, &user, node),
		Cmd::Mount { dir, node } => mount(&data, &dir, node),
		Cmd::Ingest { dir, yes } => ingest::run_cmd(&data, &dir, yes),
		Cmd::Rehearse { dir, fast } => rehearse::run(&data, &dir, fast),
		Cmd::Adopt { dir, undo } => adopt::run(&data, &dir, undo),
		Cmd::Trash { empty } => adopt::trash_cmd(&data, empty),
		Cmd::Logout => logout(&data),
		Cmd::Watch { dirs, every, once } => watch::run(&data, dirs, every, once),
		Cmd::Status => status(&data),
		Cmd::Pin { .. } => {
			eprintln!("Not yet — pins come with the media room.");
			2
		},
		Cmd::Rm { path } => rm(&path),
		Cmd::History { path } => history::run(&data, path.as_deref()),
		Cmd::Undo { path } => history::undo(&data, &path),
		Cmd::Restore { path, to } => history::restore(&data, &path, to),
	};
	std::process::exit(code);
}

/// The explicit delete verb. A root-level delete is still the one act
/// that takes a whole note off the tree — so this one asks — but it is no
/// longer the end: the owner keeps it for 30 days (`dacru history`).
fn rm(path: &std::path::Path) -> i32 {
	println!(
		"This deletes the note. Your node keeps it 30 days — `dacru history` finds it."
	);
	print!("Type 'yes' to continue: ");
	io::stdout().flush().ok();
	let answer = io::stdin().lock().lines().next();
	if !matches!(&answer, Some(Ok(v)) if v.trim() == "yes") {
		println!("Left alone.");
		return 0;
	}
	match std::fs::remove_file(path) {
		Ok(()) => {
			println!("Gone.");
			0
		},
		Err(err) => {
			eprintln!("Couldn't delete {}: {err}", path.display());
			1
		},
	}
}

fn data_dir(flag: Option<PathBuf>) -> PathBuf {
	flag
		.or_else(|| std::env::var_os("DACRU_DATA").map(PathBuf::from))
		.unwrap_or_else(|| {
			std::env::var_os("XDG_DATA_HOME")
				.map(PathBuf::from)
				.or_else(|| {
					std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))
				})
				.unwrap_or_else(|| PathBuf::from("."))
				.join("dacru")
		})
}

fn config(node: String) -> Config {
	Config {
		node,
		stream: "/chunk/stream".into(),
		// chunk speaks brotli-binary replies
		brotli: true,
		primary: true,
		pocket: None,
	}
}

/// A media-door config for the hosts room: same node, plain HTTP GETs.
fn media_config(node: String) -> Config {
	Config {
		node,
		stream: "/media/stream".into(),
		brotli: false,
		primary: false,
		pocket: None,
	}
}

/// A lanli config for the facet rooms: same node, its own stream. lanli
/// is optional — a door that never answers just means no facet rooms.
fn lanli_config(node: String) -> Config {
	Config {
		node,
		stream: client::facets::STREAM.into(),
		brotli: false,
		primary: false,
		pocket: None,
	}
}

/// Ask, and read one line with the terminal told not to echo it.
///
/// `None` is "no answer" — end of input, or a terminal that went away.
///
/// A copy of `pool::prompt::hidden`, which is the original and carries the
/// reasoning. dacru depends on neither the pool nor anything the pool
/// depends on, and linking a content-addressed store for one prompt is a
/// worse trade than these twenty lines. Fix both if you fix either.
fn hidden(prompt: &str) -> Option<String> {
	print!("{prompt}");
	io::stdout().flush().ok();

	let fd = std::os::unix::io::AsRawFd::as_raw_fd(&io::stdin());
	let mut was: libc::termios = unsafe { std::mem::zeroed() };
	let masked = unsafe { libc::tcgetattr(fd, &mut was) } == 0;
	if masked {
		let mut quiet = was;
		quiet.c_lflag &= !libc::ECHO;
		unsafe { libc::tcsetattr(fd, libc::TCSAFLUSH, &quiet) };
	}

	let line = io::stdin().lock().lines().next();

	if masked {
		// Put the flag back however the read went — a shell left with no
		// echo is a broken terminal.
		unsafe { libc::tcsetattr(fd, libc::TCSANOW, &was) };
		// The Return the terminal was told not to echo.
		println!();
	}

	match line {
		Some(Ok(text)) => Some(text),
		_ => None,
	}
}

fn login(data: &std::path::Path, user: &str, node: Option<String>) -> i32 {
	let node = node_url(data, node);
	let Some(pass) = hidden("Password: ") else {
		eprintln!("No password — run `dacru login` again when you're ready.");
		return 1;
	};
	let cfg = config(node.clone());
	let rt = tokio::runtime::Runtime::new().expect("a tokio runtime");
	match rt.block_on(conn::login(&cfg, user, pass.trim())) {
		Ok(token) => {
			if let Err(err) = std::fs::create_dir_all(data)
				.and_then(|_| std::fs::write(data.join("node"), &node))
				.and_then(|_| FileToken::new(data.join("token")).set(&token))
			{
				eprintln!("Signed in, but couldn't save it ({err}).");
				return 1;
			}
			// A login is the one moment we certainly hold a good token, so
			// it is when this device says its name — which is what lets the
			// session renew itself from here on, password or no password.
			rt.block_on(enroll(data, &cfg, &token));
			println!(
				"Signed in. A mount that's up picks it up by itself; otherwise `dacru mount <dir>`."
			);
			0
		},
		Err(reason) => {
			eprintln!("{reason}");
			1
		},
	}
}

/// Tells the node which device this is, so it can renew the session
/// without a password later. Best-effort: writes land either way, they
/// just won't say who made them until a login gets through.
async fn enroll(data: &std::path::Path, cfg: &Config, token: &str) {
	let Ok(device) = DeviceKey::open(data.join("device.key")) else {
		return;
	};
	let body = serde_json::json!({ "key": device.public() }).to_string();
	match conn::post_raw(
		cfg,
		"/auth/user/device",
		Some(token),
		"application/json",
		body.as_bytes(),
	)
	.await
	{
		Ok((status, _)) if (200..300).contains(&status) => {},
		Ok((status, reason)) => log::warn!(
			"Your node didn't take this device ({status}: {reason}); the session won't \
			 renew on its own."
		),
		Err(reason) => log::warn!(
			"Couldn't tell your node about this device: {reason}; the session won't renew \
			 on its own."
		),
	}
}

/// Forgets the token without touching the journal — a re-`login` picks up
/// right where you left off, exactly like the app's own logout.
fn logout(data: &std::path::Path) -> i32 {
	match FileToken::new(data.join("token")).clear() {
		Ok(()) => {
			println!("Signed out. `dacru login <user>` when you're ready.");
			0
		},
		Err(err) => {
			eprintln!("Couldn't clear the token at {}: {err}", data.display());
			1
		},
	}
}

fn status(data: &std::path::Path) -> i32 {
	let token = FileToken::new(data.join("token")).get();
	let cache = Cache::open(data.join("cache.json"));
	let notes = cache
		.ok()
		.and_then(|c| {
			c.get("dacru/ids")
				.and_then(|v| serde_json::from_str::<Vec<String>>(v).ok())
		})
		.map(|v| v.len())
		.unwrap_or(0);
	let now = std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.map(|d| d.as_secs())
		.unwrap_or(0);
	// This device's own edits still waiting for the owner: the notes'
	// journal, the tree room's, and the saves the mount hadn't handed the
	// wire half yet — read the way the mount reads them
	let waiting: usize = ["journal", "tree-journal", outbox::DIR]
		.iter()
		.filter(|dir| data.join(dir).is_dir())
		.filter_map(|dir| Journal::open(data.join(dir)).ok())
		.map(|j| j.pending_count())
		.sum();
	// Signed out is either a token past its cliff or a node that stopped
	// knowing us while the token looked fine (the mount leaves a marker).
	let claims = token.as_deref().and_then(client::secret::claims);
	let since = std::fs::read_to_string(data.join(sync::SIGNED_OUT))
		.ok()
		.and_then(|v| v.trim().parse::<u64>().ok())
		.or_else(|| claims.as_ref().filter(|c| c.expired_at(now)).map(|c| c.exp));
	match (&token, since) {
		(None, _) if waiting > 0 => println!(
			"Not signed in, {} — `dacru login <user>` to send it.",
			sync::waiting(waiting)
		),
		(None, _) => println!("Not signed in — `dacru login <user>` first."),
		(Some(_), Some(since)) => println!(
			"Signed out since {}, {}. `dacru login {}` to reconnect.",
			watch::ago(now.saturating_sub(since)),
			sync::waiting(waiting),
			claims
				.as_ref()
				.map(|c| c.user.as_str())
				.filter(|u| !u.is_empty())
				.unwrap_or("<user>")
		),
		(Some(_), None) => {
			let who = claims
				.as_ref()
				.filter(|c| !c.user.is_empty())
				.map(|c| format!(" as {}", c.user))
				.unwrap_or_default();
			let tail = if waiting > 0 {
				format!(" {}.", sync::waiting(waiting))
			} else {
				String::new()
			};
			println!(
				"Signed in to {}{who}. {notes} notes cached at {}.{tail}",
				node_url(data, None),
				data.display()
			)
		},
	}
	if let Some(w) = watch::status_of(data)
		&& w.watching > 0
	{
		println!(
			"Watching {} — last sync {}, {} files today.",
			match w.watching {
				1 => "1 folder".to_string(),
				n => format!("{n} folders"),
			},
			watch::ago(now.saturating_sub(w.last_sync)),
			w.files_today
		);
	}
	0
}

fn mount(data: &std::path::Path, dir: &std::path::Path, node: Option<String>) -> i32 {
	let cfg = config(node_url(data, node));
	let token = FileToken::new(data.join("token")).get();
	if token.is_none() {
		eprintln!("Not signed in — `dacru login <user>` first. Mounting the cache anyway.");
	}

	let cache = match Cache::open(data.join("cache.json")) {
		Ok(c) => c,
		Err(err) => {
			eprintln!("Couldn't open {}: {err}", data.display());
			return 1;
		},
	};
	let world = Arc::new(Mutex::new(World::new()));
	sync::prime(&world, &cache);
	world.lock().unwrap().load_grace(data.join("grace.json"));

	// The rooms share one payload cache under the data dir (verified,
	// size-bounded, ENOSPC when the quota's spent): hosts/ reads through
	// it, tree/ reads and births through it
	let blob_cache = match BlobCache::open(data.join("blobs"), client::blobs::DEFAULT_QUOTA)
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
		media_config(cfg.node.clone()),
		Some(lanli_config(cfg.node.clone())),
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
	// The facet rooms (by-date/, by-kind/, …): lanli's derived views, when
	// lanli answers — absent, they just don't appear
	let facet_rooms = Arc::new(Mutex::new(FacetRooms::new(
		Box::new(NodeFacets::with_courier(courier.clone())),
		blob_cache,
	)));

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
	let device = match DeviceKey::open(data.join("device.key")) {
		Ok(k) => Arc::new(k),
		Err(err) => {
			eprintln!("Couldn't open your device key at {}: {err}", data.display());
			return 1;
		},
	};
	let journal = match Journal::open(data.join("journal")) {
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
		std::fs::write(data.join("mountpoint"), here.to_string_lossy().as_bytes()).ok();
	}

	// A stale marker from a previous run says nothing about this one
	std::fs::remove_file(data.join(sync::SIGNED_OUT)).ok();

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
				.run(events, nudges, FileToken::new(data_owned.join("token")))
				.await;
		});
	});

	println!(
		"Mounted at {} — chunks/, hosts/, tree/ inside. Ctrl-C to unmount.",
		dir.display()
	);
	match session.run() {
		Ok(()) => {
			// Grace names live until TTL *or unmount* — this is the unmount
			world.lock().unwrap().clear_grace();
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
}
