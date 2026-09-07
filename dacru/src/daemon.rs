//! The daemon — what turns `dacru mount` into a mount that behaves like
//! a disk.
//!
//! A foreground `dacru mount` is a program somebody started: it dies with
//! the terminal, and it isn't there at the next login. A mount is meant
//! to be present at login, survive any app quitting, and go at logout
//! (`docs/dacru.md` §Shape). On Linux that is a systemd **user** unit —
//! one person's notes, one person's token, nothing here wants root — and
//! this module is the two halves that make one real:
//!
//! - [`install`] renders the shipped unit with the path of the binary you
//!   actually ran, writes the one line that says where to mount, and
//!   hands both to systemd. A unit file nobody can install is a file, not
//!   a daemon; and rendering the real path is what gives a
//!   `cargo install`ed dacru a working unit with no package in sight.
//! - [`ready`] is the far end of the unit's `Type=notify`: the mount says
//!   READY the moment the kernel has it, so `systemctl --user start
//!   dacru` returns when there are really files at the mountpoint rather
//!   than when a process was exec'd.

use std::{
	io,
	os::unix::{ffi::OsStrExt, net::UnixDatagram},
	path::{Path, PathBuf},
	process::Command,
};

/// The shipped unit, `@DACRU@` still in it — the same file the package
/// installs under [`PACKAGED`].
const UNIT: &str = include_str!("../pkg/dacru.service");

/// Where a package drops its own copy. One already there that names this
/// same binary is the one to turn on; anything else and dacru writes its
/// own under your config, which wins.
const PACKAGED: &str = "/usr/lib/systemd/user/dacru.service";

/// The unit's name, everywhere.
const UNIT_NAME: &str = "dacru.service";

/// Where the mount goes when nobody said otherwise.
const DEFAULT_MOUNT: &str = "tale";

/// The one line the unit and the verb both read: which folder to mount.
const MOUNT_VAR: &str = "DACRU_MOUNT";

/// …and, beside it, the data dir this was set up from, so a daemon and a
/// terminal are never two different dacrus.
const DATA_VAR: &str = "DACRU_DATA";

/// The unit with the binary's real path in it. A dacru installed by cargo
/// lives in `~/.cargo/bin`, and a unit pointing at `/usr/bin` would start
/// the wrong one — or nothing at all — without ever saying so.
pub fn render(bin: &Path) -> String { UNIT.replace("@DACRU@", &bin.to_string_lossy()) }

/// Does dacru need to write its own copy of the unit? Only when there
/// isn't a packaged one, or the packaged one starts a different binary
/// than the one you just ran.
pub fn needs_own_unit(packaged: Option<&str>, bin: &Path) -> bool {
	let starts = format!("ExecStart={} ", bin.to_string_lossy());
	!packaged.is_some_and(|text| text.contains(&starts))
}

/// `$XDG_CONFIG_HOME`, then `~/.config` — the same folder the unit reads
/// its mountpoint from (`%E` to systemd).
fn config_home() -> PathBuf {
	std::env::var_os("XDG_CONFIG_HOME")
		.map(PathBuf::from)
		.or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
		.unwrap_or_else(|| PathBuf::from("."))
}

/// The one line that says where the mount goes.
fn conf_path() -> PathBuf { config_home().join("dacru/mount.conf") }

/// Where dacru writes the unit when it has to write one.
fn unit_path() -> PathBuf { config_home().join("systemd/user").join(UNIT_NAME) }

/// The mountpoint a previous `dacru daemon` settled on, if there was one.
fn configured_mount() -> Option<PathBuf> {
	let text = std::fs::read_to_string(conf_path()).ok()?;
	text
		.lines()
		.filter_map(|line| line.split_once('='))
		.find(|(key, _)| key.trim() == MOUNT_VAR)
		.map(|(_, at)| PathBuf::from(at.trim()))
		.filter(|at| !at.as_os_str().is_empty())
}

/// Runs `systemctl --user …` and lets it speak for itself. `Ok(true)` it
/// did the thing, `Ok(false)` systemd said no (and has already said why),
/// `Err` there is no systemd on this machine at all.
fn systemctl(args: &[&str]) -> io::Result<bool> {
	Command::new("systemctl")
		.arg("--user")
		.args(args)
		.status()
		.map(|status| status.success())
}

/// `dacru daemon [dir]` / `dacru daemon --off`.
pub fn install(data: &Path, dir: Option<PathBuf>, off: bool) -> i32 {
	if off {
		return match systemctl(&["disable", "--now", UNIT_NAME]) {
			Ok(true) => {
				println!(
					"Your mount won't come back at login. `dacru daemon` when you want it \
					 again."
				);
				0
			},
			Ok(false) => 1,
			Err(_) => {
				println!("No systemd here — nothing was coming back on its own.");
				0
			},
		};
	}
	let data = std::path::absolute(data).unwrap_or_else(|_| data.to_owned());
	let mount = match dir.map(|at| std::path::absolute(&at)) {
		Some(Ok(at)) => at,
		Some(Err(err)) => {
			eprintln!("Couldn't make sense of that folder: {err}");
			return 1;
		},
		None => configured_mount().unwrap_or_else(|| home().join(DEFAULT_MOUNT)),
	};
	// A mount over dacru's own folder would hide the token and the journal
	// behind the very mount that needs them to work.
	if mount.starts_with(&data) {
		eprintln!(
			"{} is where your token and journal live — pick another spot.",
			mount.display()
		);
		return 1;
	}
	if let Err(err) = std::fs::create_dir_all(&mount) {
		eprintln!("Couldn't make {}: {err}", mount.display());
		return 1;
	}

	// Where to mount, and which dacru's things to mount — one file, read
	// by the unit, so a daemon and a terminal never disagree about either.
	let conf = conf_path();
	let text = format!(
		"{MOUNT_VAR}={}\n{DATA_VAR}={}\n",
		mount.display(),
		data.display()
	);
	if let Err(err) = write_under(&conf, &text) {
		eprintln!("Couldn't write {}: {err}", conf.display());
		return 1;
	}

	let bin = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("/usr/bin/dacru"));
	let packaged = std::fs::read_to_string(PACKAGED).ok();
	let unit = unit_path();
	if needs_own_unit(packaged.as_deref(), &bin) {
		if let Err(err) = write_under(&unit, &render(&bin)) {
			eprintln!("Couldn't write {}: {err}", unit.display());
			return 1;
		}
	} else {
		// The package's unit already starts this binary, so let it be the
		// one in force: a copy left here by an older install would shadow
		// it forever, pointing at a dacru that may not even be there.
		std::fs::remove_file(&unit).ok();
	}

	// A mount that's already up owns that folder; starting a second one
	// there would only fail loudly. Turn it on for next login and say so.
	let up = dacru::rules::mount_here(&data);
	let mut args = vec!["enable", UNIT_NAME];
	if up.is_none() {
		args.insert(1, "--now");
	}
	match systemctl(&["daemon-reload"]).and_then(|_| systemctl(&args)) {
		Ok(true) => {},
		Ok(false) => return 1,
		Err(_) => {
			eprintln!(
				"This machine doesn't run systemd, so nothing will start it for you — the \
				 unit is at {}.",
				unit.display()
			);
			return 1;
		},
	}
	match up {
		Some(at) => println!(
			"Set up — your mount comes back at login. The one at {} keeps going until you \
			 quit it.",
			at.display()
		),
		None => println!(
			"Mounted at {} — and it comes back every time you log in.",
			mount.display()
		),
	}
	0
}

fn home() -> PathBuf {
	std::env::var_os("HOME")
		.map(PathBuf::from)
		.unwrap_or_else(|| PathBuf::from("."))
}

fn write_under(path: &Path, text: &str) -> io::Result<()> {
	if let Some(parent) = path.parent() {
		std::fs::create_dir_all(parent)?;
	}
	std::fs::write(path, text)
}

// ── readiness ──────────────────────────────────────────────────────────

/// Tells systemd the mount is up — the unit is `Type=notify` because a
/// mount is only a mount once the kernel has it, and this is that moment.
///
/// Silent and free anywhere else: no `NOTIFY_SOCKET`, nothing sent. It is
/// one datagram, so it is written here rather than pulled in as a
/// dependency for `write`.
pub fn ready() {
	let Some(socket) = std::env::var_os("NOTIFY_SOCKET") else {
		return;
	};
	if let Err(err) = notify(Path::new(&socket), b"READY=1\n") {
		log::warn!("Couldn't tell systemd the mount is up: {err}");
	}
}

/// The handshake itself, with the socket handed in so it can be tested
/// against a real one. systemd writes an abstract name with a leading
/// `@`, and an abstract socket has no file to connect to by path.
fn notify(socket: &Path, msg: &[u8]) -> io::Result<()> {
	let sock = UnixDatagram::unbound()?;
	match socket.as_os_str().as_bytes().strip_prefix(b"@") {
		Some(name) => {
			use std::os::linux::net::SocketAddrExt;
			let addr = std::os::unix::net::SocketAddr::from_abstract_name(name)?;
			sock.connect_addr(&addr)?;
			sock.send(msg)?;
		},
		None => {
			sock.send_to(msg, socket)?;
		},
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use clap::Parser;
	use common::test_env::TmpDir;

	use super::*;

	/// The unit as a map of `key` → every value it was given, which is how
	/// systemd reads it: `ExecStartPre=` twice is two lines, not one
	/// overwriting the other.
	fn directives(unit: &str) -> Vec<(&str, &str)> {
		unit
			.lines()
			.map(str::trim)
			.filter(|line| !line.starts_with('#') && !line.starts_with('['))
			.filter_map(|line| line.split_once('='))
			.collect()
	}

	fn values<'a>(unit: &'a str, key: &str) -> Vec<&'a str> {
		directives(unit)
			.into_iter()
			.filter(|(k, _)| *k == key)
			.map(|(_, v)| v)
			.collect()
	}

	/// The `config_audit` promise, for a unit: what ships must name a
	/// binary and a subcommand that actually exist. A renamed `mount` is a
	/// daemon that fails at every login, and nothing else in the tree would
	/// notice.
	#[test]
	fn the_unit_starts_a_dacru_that_exists() {
		let rendered = render(Path::new("/usr/bin/dacru"));
		assert!(
			!rendered.contains('@'),
			"nothing left to fill in:\n{rendered}"
		);
		let start = values(&rendered, "ExecStart");
		assert_eq!(start.len(), 1, "one thing starts, and it's the mount");
		let mut args = start[0].split_whitespace();
		assert_eq!(args.next(), Some("/usr/bin/dacru"));
		// The rest is a command line dacru's own clap has to accept
		let line: Vec<&str> = args
			.map(|a| {
				if a == "${DACRU_MOUNT}" {
					"/home/anna/tale"
				} else {
					a
				}
			})
			.collect();
		let cli = crate::Cli::try_parse_from(std::iter::once("dacru").chain(line))
			.expect("the unit's command line is one dacru understands");
		assert!(matches!(cli.cmd, crate::Cmd::Mount { .. }));
	}

	/// The details that make it a daemon rather than a script that happens
	/// to run: it says when it's ready, it stops without stranding the
	/// mount, and a mount that flaps gives up instead of looping forever.
	#[test]
	fn the_unit_keeps_the_promises_the_shape_needs() {
		let unit = render(Path::new("/usr/bin/dacru"));
		assert_eq!(values(&unit, "Type"), vec!["notify"], "READY means mounted");
		assert_eq!(values(&unit, "NotifyAccess"), vec!["main"]);
		assert_eq!(values(&unit, "ExitType"), vec!["main"], "not the cgroup");
		// A flap must not burn the session down
		assert_eq!(values(&unit, "Restart"), vec!["on-failure"]);
		assert!(!values(&unit, "StartLimitBurst").is_empty());
		assert!(!values(&unit, "StartLimitIntervalSec").is_empty());
		// Ctrl-C already unmounts; the stop path must be no worse — SIGTERM
		// to the mount alone (its `fusermount3` child has to survive), and
		// a detach after the timeout so a busy mount never strands.
		assert_eq!(values(&unit, "KillMode"), vec!["mixed"]);
		let stop = values(&unit, "ExecStopPost");
		assert!(
			stop
				.iter()
				.any(|v| v.contains("fusermount3") && v.contains("-u")),
			"something unmounts at stop: {stop:?}"
		);
		// Present at login, gone at logout
		assert_eq!(values(&unit, "WantedBy"), vec!["default.target"]);
		// Every path the unit touches is the same mountpoint — a start that
		// mounts one folder and a stop that unmounts another is a stranded
		// mount waiting to happen
		for key in ["ExecStart", "ExecStartPre", "ExecStopPost"] {
			for line in values(&unit, key) {
				assert!(
					line.contains("${DACRU_MOUNT}"),
					"{key} works on a different folder: {line}"
				);
			}
		}
		assert!(
			values(&unit, "Environment")
				.iter()
				.any(|v| v.starts_with("DACRU_MOUNT=")),
			"and it has a default"
		);
	}

	#[test]
	fn a_packaged_unit_that_already_starts_this_dacru_is_left_alone() {
		let packaged = render(Path::new("/usr/bin/dacru"));
		assert!(!needs_own_unit(
			Some(&packaged),
			Path::new("/usr/bin/dacru")
		));
		// A cargo-installed dacru beside a packaged unit needs its own, or
		// `dacru daemon` would quietly start somebody else's binary
		assert!(needs_own_unit(
			Some(&packaged),
			Path::new("/home/anna/.cargo/bin/dacru")
		));
		assert!(needs_own_unit(None, Path::new("/usr/bin/dacru")));
	}

	/// `Type=notify` is only honest if the mount really says so — one
	/// datagram, on the socket systemd handed us.
	#[test]
	fn the_mount_says_ready_on_the_socket_it_was_given() {
		let t = TmpDir::new("dacru_daemon", "notify");
		let at = t.path().join("notify");
		std::fs::create_dir_all(t.path()).unwrap();
		let listener = UnixDatagram::bind(&at).expect("systemd's end of it");
		notify(&at, b"READY=1\n").expect("the handshake");
		let mut buf = [0u8; 64];
		let read = listener.recv(&mut buf).expect("one datagram");
		assert_eq!(&buf[..read], b"READY=1\n");
	}

	#[test]
	fn a_socket_with_nobody_behind_it_errors_rather_than_panicking() {
		let t = TmpDir::new("dacru_daemon", "nosocket");
		std::fs::create_dir_all(t.path()).unwrap();
		assert!(
			notify(&t.path().join("nobody-home"), b"READY=1\n").is_err(),
			"a socket nobody is listening on is an error, not a panic"
		);
	}
}
