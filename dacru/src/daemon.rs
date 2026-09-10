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
//!
//! Setting up splits in two on purpose: [`settle`] decides everything and
//! touches nothing, [`apply`] is the only half that writes. So a refusal —
//! no systemd, a mountpoint that would swallow the data dir — leaves the
//! machine exactly as it found it.

use std::{
	io,
	os::unix::{ffi::OsStrExt, net::UnixDatagram},
	path::{Component, Path, PathBuf},
	process::{Command, Stdio},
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
///
/// The unit supplies the quotes around `@DACRU@` (so the packaged copy,
/// filled in by a plain text replace in `release.nu`, is quoted too); what
/// goes between them is [`escaped`]. Call [`unwritable`] first — a path
/// this can only write down wrong is refused, not rendered.
pub fn render(bin: &Path) -> String {
	UNIT.replace("@DACRU@", &escaped(&bin.to_string_lossy()))
}

/// A path for the inside of the unit's quotes. The quotes already make a
/// space part of the name instead of the end of it; what is left is
/// everything systemd reads as syntax anyway: `\` and `"` are C-escapes to
/// it, and a bare `%` is a specifier — `%h` in a path expands to your home
/// dir, `%u` to your username, and a `%` in front of anything else is a
/// complaint about a specifier nobody meant. `%%` is how one is written
/// down.
///
/// A `$` is deliberately left alone. systemd expands variables in a
/// command's *arguments*, never in the path it execs, so a folder with a
/// `$` in it starts fine — while a `$$` written here would be exec'd
/// literally by that same rule. (The copy handed to dacru as argv[0] does
/// go through the expansion and may come out short a `$`; nothing reads
/// it — dacru finds itself through `/proc/self/exe`.)
///
/// Control characters are escaped too, so a rendered unit is always one
/// line per directive. They still don't make it this far in practice:
/// systemd won't run a command with one in it, and [`unwritable`] refuses
/// the path before anything is written.
fn escaped(bin: &str) -> String {
	let mut out = String::with_capacity(bin.len());
	for c in bin.chars() {
		match c {
			'\\' => out.push_str("\\\\"),
			'"' => out.push_str("\\\""),
			'%' => out.push_str("%%"),
			'\n' => out.push_str("\\n"),
			'\r' => out.push_str("\\r"),
			'\t' => out.push_str("\\t"),
			c if c.is_control() && (c as u32) < 0x80 => {
				out.push_str(&format!("\\x{:02x}", c as u32))
			},
			c => out.push(c),
		}
	}
	out
}

/// Why a path can't be written into the unit or the one line beside it —
/// `None` when it can. Both files are read a line at a time, so a folder
/// whose name holds a newline isn't something either can say; a path that
/// isn't valid UTF-8 can only be written down wrong; and systemd starts a
/// full path, never a relative one (a full path is also what keeps the
/// command clear of systemd's `@`, `-`, `:`, `+` prefixes, which it strips
/// off the front whether the quotes are there or not).
fn unwritable(path: &Path) -> Option<String> {
	let Some(text) = path.to_str() else {
		return Some(format!(
			"{} isn't a name that can be written down",
			path.display()
		));
	};
	if !path.is_absolute() {
		return Some(format!("{text} isn't a full path"));
	}
	if text.contains(char::is_control) {
		return Some(format!(
			"{text:?} has a character in it that systemd reads as the end of the line"
		));
	}
	None
}

/// Why a mountpoint can't be handed to the unit — [`unwritable`], plus the
/// one thing that is only true of the line beside it: `mount.conf` says
/// `DACRU_MOUNT=<path>`, and systemd trims the value it reads there. So a
/// folder whose name ends in a space is a folder the unit would mount a
/// different version of, and saying so beats mounting one place and
/// recording another.
fn unmountable(mount: &Path) -> Option<String> {
	if let Some(why) = unwritable(mount) {
		return Some(why);
	}
	// `unwritable` has already refused a name that isn't text.
	let text = mount.to_str()?;
	(text.trim() != text).then(|| {
		format!(
			"{text:?} starts or ends with a space, which the one line the unit reads \
			 would lose"
		)
	})
}

/// Does dacru need to write its own copy of the unit? Only when there
/// isn't a packaged one, or the packaged one starts a different binary
/// than the one you just ran.
pub fn needs_own_unit(packaged: Option<&str>, bin: &Path) -> bool {
	let Some(text) = packaged else {
		return true;
	};
	let bin = bin.to_string_lossy();
	// What dacru writes today, quotes and all…
	if text.contains(&format!("ExecStart=\"{}\" ", escaped(&bin))) {
		return false;
	}
	// …and what an older release wrote: the path bare. That is the same
	// command line, as long as the path holds nothing systemd would read as
	// syntax — and if it does, that unit starts something else and ours has
	// to win.
	let bare_says_the_same = escaped(&bin) == bin && !bin.contains(char::is_whitespace);
	!(bare_says_the_same && text.contains(&format!("ExecStart={bin} ")))
}

/// `$XDG_CONFIG_HOME`, then `~/.config` — the same folder the unit reads
/// its mountpoint from (`%E` to systemd).
fn config_home() -> PathBuf {
	std::env::var_os("XDG_CONFIG_HOME")
		.map(PathBuf::from)
		.or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
		.unwrap_or_else(|| PathBuf::from("."))
}

/// The mountpoint a previous `dacru daemon` settled on, if there was one.
fn configured_mount(conf: &Path) -> Option<PathBuf> {
	let text = std::fs::read_to_string(conf).ok()?;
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

/// What asking about systemd came back with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Systemd {
	/// It's here, and this session's own manager is answering.
	Ready,
	/// `systemctl` ran and got nowhere: a container, a box with no login
	/// session behind it.
	Deaf,
	/// No `systemctl` at all.
	Missing,
}

/// One read-only question — the user manager's version — which answers
/// both halves at once: is systemd on this machine, and is the session it
/// would have to live in answering. Asked *before* anything is written, so
/// a box that can't run a user unit hears so instead of finding a
/// `mount.conf` nobody will ever read.
fn ask_systemd() -> Systemd {
	match Command::new("systemctl")
		.args(["--user", "show", "--property=Version"])
		.stdout(Stdio::null())
		.stderr(Stdio::null())
		.status()
	{
		Ok(status) if status.success() => Systemd::Ready,
		Ok(_) => Systemd::Deaf,
		Err(_) => Systemd::Missing,
	}
}

/// Everything `install` would otherwise go and ask the machine, in one
/// place — so [`settle`] is a decision about values and a test needs no
/// systemd, no home dir and no package to make one.
struct Asked {
	systemd: Systemd,
	home: PathBuf,
	configured: Option<PathBuf>,
	bin: PathBuf,
	packaged: Option<String>,
	conf: PathBuf,
	unit: PathBuf,
}

impl Asked {
	fn current() -> Self {
		let conf = config_home().join("dacru/mount.conf");
		Self {
			systemd: ask_systemd(),
			home: home(),
			configured: configured_mount(&conf),
			bin: std::env::current_exe().unwrap_or_else(|_| PathBuf::from("/usr/bin/dacru")),
			packaged: std::fs::read_to_string(PACKAGED).ok(),
			conf,
			unit: config_home().join("systemd/user").join(UNIT_NAME),
		}
	}
}

/// A settled `dacru daemon`: which files get which bytes, and nothing done
/// yet.
#[derive(Debug)]
struct Plan {
	data: PathBuf,
	mount: PathBuf,
	conf: PathBuf,
	conf_text: String,
	unit: PathBuf,
	/// The unit to write, or `None` when the package's copy already starts
	/// this binary and dacru's own copy has to go.
	own_unit: Option<String>,
	/// The unit that ends up in force — what to point at when systemd turns
	/// out not to be there for us. Never the file we just took away.
	in_force: PathBuf,
}

/// Every refusal `dacru daemon` can make, made before a byte is written.
fn settle(data: &Path, dir: Option<PathBuf>, asked: &Asked) -> Result<Plan, String> {
	match asked.systemd {
		Systemd::Ready => {},
		Systemd::Deaf => {
			return Err(
				"systemd is here, but not for your session — nothing was set up. Try this \
				 from a normal login."
					.into(),
			);
		},
		Systemd::Missing => {
			return Err(
				"No systemd here, so nothing can bring your mount back at login. `dacru \
				 mount <dir>` still works."
					.into(),
			);
		},
	}
	if let Some(why) = unwritable(&asked.bin) {
		return Err(format!("Can't write a unit for this dacru — {why}."));
	}
	let data = std::path::absolute(data).unwrap_or_else(|_| data.to_owned());
	let mount = match dir.map(std::path::absolute) {
		Some(Ok(at)) => at,
		Some(Err(err)) => return Err(format!("Couldn't make sense of that folder: {err}")),
		// Whatever the last `dacru daemon` settled on, and failing that the
		// default beside your things — but never a guess relative to
		// whatever folder you happened to run this from: that would be
		// written into a unit and mounted there at every login.
		None => match asked.configured.clone() {
			Some(at) => at,
			None if asked.home.is_absolute() => asked.home.join(DEFAULT_MOUNT),
			None => {
				return Err(
					"Couldn't tell where your home is — say where to mount: `dacru daemon \
					 <dir>`."
						.into(),
				);
			},
		},
	};
	if let Some(why) = unmountable(&mount) {
		return Err(format!("Can't mount there — {why}."));
	}
	if let Some(why) = swallowed(&mount, &data) {
		return Err(why);
	}
	// Where to mount, and which dacru's things to mount — one file, read
	// by the unit, so a daemon and a terminal never disagree about either.
	let conf_text = format!(
		"{MOUNT_VAR}={}\n{DATA_VAR}={}\n",
		mount.display(),
		data.display()
	);
	let own_unit =
		needs_own_unit(asked.packaged.as_deref(), &asked.bin).then(|| render(&asked.bin));
	let in_force = if own_unit.is_some() {
		asked.unit.clone()
	} else {
		PathBuf::from(PACKAGED)
	};
	Ok(Plan {
		data,
		mount,
		conf: asked.conf.clone(),
		conf_text,
		unit: asked.unit.clone(),
		own_unit,
		in_force,
	})
}

/// The two ways a mountpoint and dacru's own folder can swallow each
/// other. Either way round the token and the journal end up behind the
/// very mount that needs them to work, so both are refused — in words that
/// say which way round it was.
fn swallowed(mount: &Path, data: &Path) -> Option<String> {
	let (at, own) = (tidied(mount), tidied(data));
	if at == own {
		return Some(format!(
			"{} is your data dir — mount somewhere else, or your token and journal end up \
			 behind the mount that needs them.",
			mount.display()
		));
	}
	if at.starts_with(&own) {
		return Some(format!(
			"{} is inside {}, where your token and journal live — the mount would hide \
			 them. Pick a spot outside it.",
			mount.display(),
			data.display()
		));
	}
	if own.starts_with(&at) {
		return Some(format!(
			"Your token and journal are at {}, inside {} — the mount would hide them. \
			 Mount somewhere that isn't above your data dir.",
			data.display(),
			mount.display()
		));
	}
	None
}

/// A path with its `.`s dropped and its `..`s climbed — enough to compare
/// two of them for nesting without asking the disk (`std::path::absolute`
/// leaves `..` alone, since a symlink can make it mean somewhere else).
/// That same symlink can still hide a nesting from this; what it catches is
/// the honest typo, on the plain reading of what you typed.
fn tidied(path: &Path) -> PathBuf {
	let mut out = PathBuf::new();
	for part in path.components() {
		match part {
			Component::CurDir => {},
			Component::ParentDir => {
				// `/..` is `/`, so a climb off the root is nothing at all.
				if !out.pop() && !out.has_root() {
					out.push("..");
				}
			},
			other => out.push(other.as_os_str()),
		}
	}
	out
}

/// The writing half, and the only thing in the setup path that touches the
/// disk.
fn apply(plan: &Plan) -> Result<(), String> {
	std::fs::create_dir_all(&plan.mount)
		.map_err(|err| format!("Couldn't make {}: {err}", plan.mount.display()))?;
	write_under(&plan.conf, &plan.conf_text)
		.map_err(|err| format!("Couldn't write {}: {err}", plan.conf.display()))?;
	match &plan.own_unit {
		Some(text) => write_under(&plan.unit, text)
			.map_err(|err| format!("Couldn't write {}: {err}", plan.unit.display()))?,
		// The package's unit already starts this binary, so let it be the
		// one in force: a copy left here by an older install would shadow
		// it forever, pointing at a dacru that may not even be there.
		None => {
			std::fs::remove_file(&plan.unit).ok();
		},
	}
	Ok(())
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
	let plan = match settle(data, dir, &Asked::current()) {
		Ok(plan) => plan,
		Err(why) => {
			eprintln!("{why}");
			return 1;
		},
	};
	if let Err(why) = apply(&plan) {
		eprintln!("{why}");
		return 1;
	}

	// A mount that's already up owns that folder; starting a second one
	// there would only fail loudly. Turn it on for next login and say so.
	let up = dacru::rules::mount_here(&plan.data);
	let mut args = vec!["enable", UNIT_NAME];
	if up.is_none() {
		args.insert(1, "--now");
	}
	match systemctl(&["daemon-reload"]).and_then(|_| systemctl(&args)) {
		Ok(true) => {},
		Ok(false) => return 1,
		Err(_) => {
			// systemd answered a moment ago and is gone now. Point at the
			// unit that is really there — which, when dacru just took its
			// own copy away, is the package's.
			eprintln!(
				"systemd went away mid-setup, so nothing will start it for you — the unit \
				 is at {}.",
				plan.in_force.display()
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
			plan.mount.display()
		),
	}
	0
}

fn home() -> PathBuf {
	std::env::var_os("HOME")
		.map(PathBuf::from)
		.unwrap_or_else(|| PathBuf::from("."))
}

/// Writes a file where half of one is worse than none of it: a sibling
/// tmp, fsync'd, then renamed over the name — so a crash mid-write leaves
/// yesterday's file rather than a torn `DACRU_MOUNT=/hom` that every verb
/// then dials. The parent's own fsync is best-effort: the rename already
/// keeps the old contents whatever happens, and a filesystem that won't
/// sync a directory shouldn't fail an install over it.
///
/// Wave 2 folds this into one `dacru::atomic::write` call — same
/// tmp+fsync+rename policy, one copy of it — once that module exists.
fn write_under(path: &Path, text: &str) -> io::Result<()> {
	use std::io::Write as _;
	if let Some(parent) = path.parent() {
		std::fs::create_dir_all(parent)?;
	}
	// Beside the real file, so the rename is a rename and not a copy.
	let mut tmp = path.as_os_str().to_owned();
	tmp.push(".tmp");
	let tmp = PathBuf::from(tmp);
	let done = (|| -> io::Result<()> {
		let mut file = std::fs::File::create(&tmp)?;
		file.write_all(text.as_bytes())?;
		file.sync_all()?;
		std::fs::rename(&tmp, path)
	})();
	if let Err(err) = done {
		std::fs::remove_file(&tmp).ok();
		return Err(err);
	}
	if let Some(parent) = path.parent() {
		if let Err(err) = std::fs::File::open(parent).and_then(|dir| dir.sync_all()) {
			log::debug!("Couldn't fsync {}: {err}", parent.display());
		}
	}
	Ok(())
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

	/// systemd's half of the deal: the words it makes of a command line —
	/// split on unquoted whitespace, quotes taken off, C-escapes decoded,
	/// then `%%` back to one `%`. Rendering a path is only right if this
	/// hands back the path we put in, so every path below round-trips
	/// through it rather than being eyeballed.
	fn words(line: &str) -> Vec<String> {
		let mut out = Vec::new();
		let mut word = String::new();
		let mut started = false;
		let mut quote: Option<char> = None;
		let mut chars = line.chars();
		while let Some(c) = chars.next() {
			match c {
				'\\' => {
					let next = chars.next().expect("an escape has something after it");
					word.push(match next {
						'n' => '\n',
						'r' => '\r',
						't' => '\t',
						'x' => {
							let hex: String = [chars.next(), chars.next()]
								.into_iter()
								.map(|c| c.expect("two hex digits"))
								.collect();
							char::from(u8::from_str_radix(&hex, 16).expect("hex"))
						},
						other => other,
					});
					started = true;
				},
				'"' | '\'' if quote.is_none() => {
					quote = Some(c);
					started = true;
				},
				c if Some(c) == quote => quote = None,
				c if c.is_whitespace() && quote.is_none() => {
					if started {
						out.push(std::mem::take(&mut word));
						started = false;
					}
				},
				c => {
					word.push(c);
					started = true;
				},
			}
		}
		assert!(quote.is_none(), "a quote systemd never sees closed: {line}");
		if started {
			out.push(word);
		}
		out.into_iter().map(|w| w.replace("%%", "%")).collect()
	}

	/// The command line the unit starts, as systemd would read it.
	fn started(bin: &str) -> Vec<String> {
		let unit = render(Path::new(bin));
		let start = values(&unit, "ExecStart");
		assert_eq!(start.len(), 1, "one thing starts, and it's the mount");
		words(start[0])
	}

	/// An `Asked` whose every write lands inside a folder of its own, so a
	/// plan can be settled — or even applied — with no systemd, no home dir
	/// and no package anywhere near it.
	fn asked(t: &TmpDir, systemd: Systemd) -> Asked {
		Asked {
			systemd,
			home: t.path().join("home"),
			configured: None,
			bin: PathBuf::from("/usr/bin/dacru"),
			packaged: None,
			conf: t.path().join("config/dacru/mount.conf"),
			unit: t.path().join("config/systemd/user").join(UNIT_NAME),
		}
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
		// R19: the path is quoted now, so read it back the way systemd does
		let line = started("/usr/bin/dacru");
		assert_eq!(line[0], "/usr/bin/dacru");
		// The rest is a command line dacru's own clap has to accept
		let rest: Vec<&str> = line[1..]
			.iter()
			.map(|a| {
				if a == "${DACRU_MOUNT}" {
					"/home/anna/tale"
				} else {
					a.as_str()
				}
			})
			.collect();
		let cli = crate::Cli::try_parse_from(std::iter::once("dacru").chain(rest))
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

	/// R19: a dacru under a folder with a space in its name. Unquoted, the
	/// unit told systemd to start `/home/anna/My` with `Tools/dacru` as its
	/// first argument — every login, silently.
	#[test]
	fn a_space_in_the_path_is_part_of_the_name() {
		let line = started("/home/anna/My Tools/dacru");
		assert_eq!(line[0], "/home/anna/My Tools/dacru");
		assert_eq!(line.len(), 3, "path, `mount`, the mountpoint: {line:?}");
		assert_eq!(line[1], "mount");
		assert_eq!(line[2], "${DACRU_MOUNT}");
	}

	/// R19: a `%` is systemd's, not ours. Left bare, `%h` is your home dir
	/// and everything else is a complaint about a specifier nobody meant —
	/// either way, not the folder the dacru is in.
	#[test]
	fn a_percent_in_the_path_is_not_a_specifier() {
		for (bin, spelled) in [
			("/home/anna/100% mine/dacru", "100%% mine"),
			("/srv/%h/dacru", "/srv/%%h/dacru"),
			("/home/anna/%/dacru", "/home/anna/%%/dacru"),
		] {
			assert_eq!(started(bin)[0], bin);
			let unit = render(Path::new(bin));
			assert!(
				unit.contains(spelled),
				"the `%` is spelled out for systemd:\n{unit}"
			);
		}
	}

	/// The quotes only work if what's inside them can't close them early.
	#[test]
	fn a_quote_or_a_backslash_in_the_path_survives_the_quotes() {
		for bin in [
			r#"/home/anna/say "hi"/dacru"#,
			r"/home/anna/back\slash/dacru",
			r#"/home/anna/anna's/dacru"#,
			r#"/home/anna/"quoted whole"/dacru"#,
		] {
			let line = started(bin);
			assert_eq!(line[0], bin, "the path came back changed");
			assert_eq!(line.len(), 3, "and as one word: {line:?}");
		}
	}

	/// A rendered unit is one line per directive, whatever the path. A
	/// newline written straight in would turn the ExecStart into two
	/// directives — the second of them garbage — and systemd won't run a
	/// command with a control character in it either way, so the path is
	/// also refused before anything is written.
	#[test]
	fn a_newline_in_the_path_never_breaks_the_unit_in_two() {
		let bin = "/home/anna/two\nlines/dacru";
		let unit = render(Path::new(bin));
		assert_eq!(
			values(&unit, "ExecStart").len(),
			1,
			"still one ExecStart:\n{unit}"
		);
		assert_eq!(started(bin)[0], bin, "and it still means that path");
		let why = unwritable(Path::new(bin)).expect("and install refuses it");
		assert!(why.contains("end of the line"), "{why}");
		// A tab is the same class of thing
		assert!(unwritable(Path::new("/home/anna/a\tb/dacru")).is_some());
	}

	/// systemd starts a full path or a bare name; a relative path with
	/// slashes in it, it refuses — and a name that isn't valid UTF-8 can
	/// only be written into a unit wrong. Both are worth saying out loud
	/// rather than writing a unit that never starts.
	#[test]
	fn only_a_path_that_can_be_written_down_goes_in_a_unit() {
		assert!(unwritable(Path::new("/usr/bin/dacru")).is_none());
		assert!(unwritable(Path::new("dacru")).is_some());
		let why = unwritable(Path::new("./target/debug/dacru")).expect("relative");
		assert!(why.contains("full path"), "{why}");
		let bad = PathBuf::from(std::ffi::OsStr::from_bytes(b"/home/anna/\xff/dacru"));
		assert!(
			unwritable(&bad).is_some(),
			"a name that isn't text can't be written down"
		);
		// The binary this test is running from is always one we could write
		// down — `current_exe` hands back a resolved absolute path, so a
		// dacru reached through a symlink is already the real file here.
		let me = std::env::current_exe().expect("the test binary");
		assert!(unwritable(&me).is_none(), "{}", me.display());
		assert_eq!(started(me.to_str().unwrap())[0], me.to_str().unwrap());
	}

	/// A symlinked dacru — `~/bin/dacru` → the cargo one — renders like any
	/// other path. (`Asked::current` never sees it: `current_exe` resolves
	/// the link. This is the belt to that braces.)
	#[test]
	fn a_symlinked_binary_path_renders_like_any_other() {
		let t = TmpDir::new("dacru_daemon", "symlink");
		std::fs::create_dir_all(t.path()).unwrap();
		let link = t.path().join("my dacru");
		std::os::unix::fs::symlink(std::env::current_exe().unwrap(), &link).unwrap();
		assert!(unwritable(&link).is_none());
		assert_eq!(started(link.to_str().unwrap())[0], link.to_str().unwrap());
	}

	/// Folders have names in every language, and none of it is systemd
	/// syntax.
	#[test]
	fn a_unicode_folder_is_just_a_folder() {
		let bin = "/home/ana/Notas Diárias/日記/dacru";
		assert!(unwritable(Path::new(bin)).is_none());
		assert_eq!(started(bin)[0], bin);
	}

	/// A `$` is left exactly as it is: systemd expands variables in a
	/// command's arguments, never in the path it execs, so this path starts
	/// — while a `$$` written here would be exec'd with both dollars in it.
	#[test]
	fn a_dollar_in_the_path_is_handed_over_verbatim() {
		let bin = "/home/anna/$HOME is mine/dacru";
		let unit = render(Path::new(bin));
		assert!(
			unit.contains("$HOME is mine"),
			"one dollar, not two:\n{unit}"
		);
		assert_eq!(started(bin)[0], bin);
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

	/// The unit an older release shipped spells the path bare. For
	/// `/usr/bin/dacru` that is the same command line, so it stays in
	/// force; for a path systemd would read as syntax it isn't, and dacru's
	/// own quoted copy has to shadow it.
	#[test]
	fn an_older_bare_packaged_unit_is_read_for_what_it_says() {
		let bare = "ExecStart=/usr/bin/dacru mount ${DACRU_MOUNT}\n";
		assert!(!needs_own_unit(Some(bare), Path::new("/usr/bin/dacru")));
		// …and it must not be mistaken for a unit that starts a longer path
		assert!(needs_own_unit(Some(bare), Path::new("/usr/bin/dacru-old")));
		let spaced = "ExecStart=/home/anna/My Tools/dacru mount ${DACRU_MOUNT}\n";
		assert!(
			needs_own_unit(Some(spaced), Path::new("/home/anna/My Tools/dacru")),
			"that unit starts `/home/anna/My`, so ours wins"
		);
		let percent = "ExecStart=/home/anna/100%/dacru mount ${DACRU_MOUNT}\n";
		assert!(needs_own_unit(
			Some(percent),
			Path::new("/home/anna/100%/dacru")
		));
	}

	/// The other half of "written down wrong": the mountpoint goes in a line
	/// of its own, and systemd reads that line back one line at a time and
	/// trims it. A folder whose name holds a newline would come back as two
	/// settings; one that ends in a space would come back as a different
	/// folder than the one dacru just made and reported.
	#[test]
	fn a_mountpoint_the_one_line_cant_say_is_refused() {
		let t = TmpDir::new("dacru_daemon", "mountname");
		let data = t.path().join("data");
		let asked = asked(&t, Systemd::Ready);
		for (dir, said) in [
			(t.path().join("two\nlines"), "end of the line"),
			(t.path().join("a\ttab"), "end of the line"),
			(t.path().join("trailing "), "ends with a space"),
		] {
			let why = settle(&data, Some(dir.clone()), &asked).expect_err("refused");
			assert!(why.contains(said), "{}: {why}", dir.display());
			assert!(!dir.exists(), "and the folder was never made");
		}
		// A space in the middle is a folder like any other
		assert!(settle(&data, Some(t.path().join("My tale")), &asked).is_ok());
	}

	/// The mountpoint is always `${DACRU_MOUNT}`, never `$DACRU_MOUNT`:
	/// braces make it exactly one argument whatever is in it, while the bare
	/// form is split at whitespace — a mount at `~/My tale` would reach
	/// dacru as two arguments and mount neither.
	#[test]
	fn the_mountpoint_reaches_the_mount_as_one_argument() {
		let unit = render(Path::new("/usr/bin/dacru"));
		assert_eq!(
			unit.matches("$DACRU_MOUNT").count(),
			0,
			"the bare form splits on spaces:\n{unit}"
		);
		assert!(
			unit.matches("${DACRU_MOUNT}").count() >= 3,
			"start, pre, stop"
		);
	}

	/// R19: the refusal comes first, so a box that can't run a user unit is
	/// told plainly instead of being left with a `mount.conf` and a unit
	/// nothing will ever read.
	#[test]
	fn nothing_is_written_when_there_is_no_systemd() {
		let t = TmpDir::new("dacru_daemon", "nosystemd");
		let data = t.path().join("data");
		let mount = t.path().join("tale");
		for (found, said) in [
			(Systemd::Missing, "No systemd here"),
			(Systemd::Deaf, "not for your session"),
		] {
			let asked = asked(&t, found);
			let why = settle(&data, Some(mount.clone()), &asked).expect_err("refused");
			assert!(why.contains(said), "{found:?} says: {why}");
			assert!(!asked.conf.exists(), "no mount.conf");
			assert!(!asked.unit.exists(), "no unit");
			assert!(!mount.exists(), "and not even the folder");
		}
	}

	/// With no folder named, the mount is the one a previous `dacru daemon`
	/// settled on, and failing that the one beside your things. What it must
	/// never be is a guess relative to the folder you ran this from — that
	/// would go into a unit and be mounted there at every login.
	#[test]
	fn the_default_mountpoint_is_never_a_guess_from_here() {
		let t = TmpDir::new("dacru_daemon", "default");
		let data = t.path().join("data");
		let mut asked = asked(&t, Systemd::Ready);
		let plan = settle(&data, None, &asked).expect("a plan");
		assert_eq!(plan.mount, t.path().join("home").join(DEFAULT_MOUNT));
		// What last time settled on beats the default
		asked.configured = Some(t.path().join("elsewhere"));
		let plan = settle(&data, None, &asked).expect("a plan");
		assert_eq!(plan.mount, t.path().join("elsewhere"));
		// A hand-edited line that isn't a full path is said out loud, not
		// resolved against whatever folder this ran in
		asked.configured = Some(PathBuf::from("tale"));
		let why = settle(&data, None, &asked).expect_err("refused");
		assert!(why.contains("isn't a full path"), "{why}");
		// …and with no home to fall back on, likewise
		asked.configured = None;
		asked.home = PathBuf::from(".");
		let why = settle(&data, None, &asked).expect_err("refused");
		assert!(why.contains("where your home is"), "{why}");
	}

	/// R19: a mount and dacru's own folder swallow each other both ways
	/// round, and the words have to say which way it was — the fix is
	/// different for each.
	#[test]
	fn a_mount_and_a_data_dir_may_not_swallow_each_other() {
		let t = TmpDir::new("dacru_daemon", "nested");
		let data = t.path().join("data");
		let asked = asked(&t, Systemd::Ready);
		// The mount inside the data dir: the old check
		let inside = settle(&data, Some(data.join("tale")), &asked).expect_err("refused");
		assert!(inside.contains("is inside"), "{inside}");
		assert!(inside.contains("Pick a spot outside it"), "{inside}");
		// The data dir inside the mount: the one that used to sail through
		let over = t.path().join("data/deeper/dacru");
		let around = settle(&over, Some(t.path().join("data")), &asked)
			.expect_err("a mount above the data dir is refused too");
		assert!(around.contains("Your token and journal are at"), "{around}");
		assert_ne!(inside, around, "and the two say which way round it was");
		// The same folder twice
		let same = settle(&data, Some(data.clone()), &asked).expect_err("refused");
		assert!(same.contains("is your data dir"), "{same}");
		// Nothing was created on the way to any of those refusals
		assert!(!asked.conf.exists() && !asked.unit.exists());
	}

	/// `std::path::absolute` leaves `..` where it finds it, so the nesting
	/// check tidies before it compares — otherwise `~/data/../data/tale`
	/// walks straight into the data dir.
	#[test]
	fn a_dotdot_doesnt_sneak_a_mount_into_the_data_dir() {
		let t = TmpDir::new("dacru_daemon", "dotdot");
		let data = t.path().join("data");
		let asked = asked(&t, Systemd::Ready);
		let sneaky = t.path().join("data/../data/tale");
		let why = settle(&data, Some(sneaky), &asked).expect_err("refused anyway");
		assert!(why.contains("is inside"), "{why}");
		// …and a `..` that climbs somewhere else entirely is still fine
		let fine = t.path().join("data/../tale");
		assert!(settle(&data, Some(fine), &asked).is_ok());
		assert_eq!(tidied(Path::new("/..")), PathBuf::from("/"), "/.. is /");
		assert_eq!(tidied(Path::new("/a/./b/../c")), PathBuf::from("/a/c"));
	}

	/// R19: when the package's unit is the one in force, dacru deletes its
	/// own copy — so an error must never point at that file. The path it
	/// names has to be one that is still there.
	#[test]
	fn an_error_points_at_a_unit_that_still_exists() {
		let t = TmpDir::new("dacru_daemon", "inforce");
		let data = t.path().join("data");
		let mount = t.path().join("tale");
		let mut asked = asked(&t, Systemd::Ready);
		// Nothing packaged: ours is the one in force
		let mine = settle(&data, Some(mount.clone()), &asked).expect("a plan");
		assert!(mine.own_unit.is_some());
		assert_eq!(mine.in_force, asked.unit);
		// A packaged unit that already starts this binary: ours goes away,
		// and the package's is what's left to point at
		asked.packaged = Some(render(&asked.bin));
		let theirs = settle(&data, Some(mount), &asked).expect("a plan");
		assert!(theirs.own_unit.is_none(), "ours is removed");
		assert_eq!(theirs.in_force, PathBuf::from(PACKAGED));
	}

	/// The writing half, for real, into a folder of its own: the two files
	/// it promises and nothing beside them — no half-written `.tmp` left
	/// where the next boot would read it.
	#[test]
	fn a_settled_plan_writes_two_files_and_leaves_no_scraps() {
		let t = TmpDir::new("dacru_daemon", "apply");
		let asked = asked(&t, Systemd::Ready);
		let data = t.path().join("data");
		let mount = t.path().join("My tale");
		let plan = settle(&data, Some(mount.clone()), &asked).expect("a plan");
		apply(&plan).expect("the writing half");
		assert!(mount.is_dir(), "the mountpoint is there to mount on");
		let conf = std::fs::read_to_string(&asked.conf).expect("the one line");
		assert_eq!(
			conf,
			format!(
				"{MOUNT_VAR}={}\n{DATA_VAR}={}\n",
				mount.display(),
				data.display()
			)
		);
		assert_eq!(
			configured_mount(&asked.conf),
			Some(mount.clone()),
			"and the next `dacru daemon` reads back the same folder"
		);
		assert_eq!(
			std::fs::read_to_string(&asked.unit).unwrap(),
			render(&asked.bin)
		);
		assert!(
			!asked.conf.with_file_name("mount.conf.tmp").exists(),
			"no half-written file left beside it"
		);
		// Writing again over what's there is the normal case
		apply(&plan).expect("again");
		assert_eq!(std::fs::read_to_string(&asked.conf).unwrap(), conf);
	}

	/// R19: `mount.conf` is written through a tmp and a rename, so a crash
	/// mid-write leaves the old line rather than half of the new one — and
	/// a write that can't land leaves no tmp behind either.
	#[test]
	fn a_half_written_conf_never_lands() {
		let t = TmpDir::new("dacru_daemon", "atomic");
		let conf = t.path().join("deep/down/mount.conf");
		let tmp = t.path().join("deep/down/mount.conf.tmp");
		write_under(&conf, "DACRU_MOUNT=/home/anna/tale\n").expect("the first write");
		assert!(!tmp.exists(), "the tmp is gone once it lands");
		write_under(&conf, "DACRU_MOUNT=/home/anna/elsewhere\n").expect("and over it");
		assert_eq!(
			std::fs::read_to_string(&conf).unwrap(),
			"DACRU_MOUNT=/home/anna/elsewhere\n"
		);
		assert!(!tmp.exists());
		// A name that can't be renamed over — a folder with something in it
		// — is an error, and still no scrap left
		let taken = t.path().join("deep/down/taken");
		std::fs::create_dir_all(taken.join("inside")).unwrap();
		assert!(write_under(&taken, "no").is_err(), "can't land on a folder");
		assert!(
			!t.path().join("deep/down/taken.tmp").exists(),
			"and the tmp it tried through is cleaned up"
		);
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
