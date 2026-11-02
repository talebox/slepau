//! Running external tools (ffmpeg, ffprobe, ...) under bounds.
//!
//! A public endpoint queues work here, so every spawn is capped: niced (a
//! rebuild storm must not starve the web server), stdin-less (never block on a
//! tty), output captured under a cap, and killed on a wall-clock deadline.
//! Bounds are generous multiples on purpose — the point is "never wedged
//! forever", not a tight SLA.

use std::{
	io::Read,
	process::{Command, ExitStatus, Stdio},
	time::{Duration, Instant},
};

use lazy_static::lazy_static;

lazy_static! {
	/// `nice` is coreutils, but a stripped container might not have it —
	/// losing every probe over a missing wrapper would be a silly failure mode.
	static ref HAS_NICE: bool = Command::new("nice")
		.arg("--version")
		.stdin(Stdio::null())
		.stdout(Stdio::null())
		.stderr(Stdio::null())
		.status()
		.is_ok();
}

/// Timeout for one ffprobe call.
pub const PROBE: Duration = Duration::from_secs(15);
/// Timeout for grabbing a single frame.
pub const THUMBNAIL: Duration = Duration::from_secs(60);
/// Nothing external is allowed to run longer than this.
const CAP: Duration = Duration::from_secs(60 * 60);

/// Remuxing is a stream copy, so it's bound by disk, not CPU — but a
/// faststart rewrite of a multi-gigabyte camera file still moves real bytes.
pub fn remux(duration: Option<f32>) -> Duration {
	bounded(60.0 + duration.unwrap_or(0.).max(0.))
}

/// Transcoding is the expensive one: a very slow encoder still gets 6× the
/// media's own duration before we call it wedged.
pub fn transcode(duration: Option<f32>) -> Duration {
	bounded(60.0 + 6.0 * duration.unwrap_or(0.).max(0.))
}

fn bounded(secs: f32) -> Duration { Duration::from_secs_f32(secs).min(CAP) }

/// A command running `program` under `nice -n 10`.
///
/// Note the spawned binary is `nice` itself, not the tool — error text still
/// says "ffmpeg failed" because that's what failed; don't "fix" a process
/// name check into existence.
pub fn niced(program: &str) -> Command {
	if *HAS_NICE {
		let mut command = Command::new("nice");
		command.args(["-n", "10", program]);
		command
	} else {
		Command::new(program)
	}
}

/// How much of one stream [`run`] keeps. A tool's output is unbounded —
/// ffmpeg prints an error per damaged frame, so a corrupt source writes
/// hundreds of kilobytes a media-second, and the process that would hold it
/// serves every other route — while the caller's error sentence keeps only
/// the first 500 chars anyway. The rest is drained and discarded.
pub const OUT_CAP: usize = 64 * 1024;

/// What a finished [`run`] captured: the first [`OUT_CAP`] bytes of each
/// stream, and whether either had more (the surplus went nowhere, but it was
/// never left unread either — a full pipe wedges the child).
#[derive(Debug)]
pub struct Output {
	pub status: ExitStatus,
	pub stdout: Vec<u8>,
	pub stderr: Vec<u8>,
	pub truncated: bool,
}

/// Runs a command to completion under a wall-clock deadline, capturing output.
pub fn run(mut command: Command, timeout: Duration) -> Result<Output, String> {
	command
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped());
	let mut child = command.spawn().map_err(|e| format!("spawn failed: {e}"))?;

	// Drain both pipes on threads: ffmpeg is chatty, and a full pipe buffer
	// would deadlock it against us while we poll for exit.
	let stdout = child.stdout.take().map(drain);
	let stderr = child.stderr.take().map(drain);

	let start = Instant::now();
	let status = loop {
		match child.try_wait() {
			Ok(Some(status)) => break status,
			Ok(None) => {},
			Err(e) => return Err(format!("wait failed: {e}")),
		}
		if start.elapsed() > timeout {
			child.kill().ok();
			child.wait().ok();
			return Err(format!("timed out after {}s", timeout.as_secs()));
		}
		std::thread::sleep(Duration::from_millis(100));
	};

	let joined = |h: Option<std::thread::JoinHandle<Capture>>| {
		h.and_then(|h| h.join().ok()).unwrap_or_default()
	};
	let stdout = joined(stdout);
	let stderr = joined(stderr);
	Ok(Output {
		status,
		truncated: stdout.truncated || stderr.truncated,
		stdout: stdout.bytes,
		stderr: stderr.bytes,
	})
}

/// Runs a command whose **stdout is folded as it arrives**, never captured.
///
/// [`run`] keeps [`OUT_CAP`] bytes, which is right for a tool that *talks*
/// about its work and wrong for one that emits it: a three-hour recording is
/// ~170 MB of s16le, and the caller wants a running number, not the bytes
/// (`docs/best_practices.md` §6). `state` is the folder's own and `fold` its
/// step; the state comes back when the pipe reaches EOF, so a caller keeps
/// its accumulator instead of a share of it.
///
/// Everything else is [`run`]'s: niced stdin-less spawn, stderr captured
/// under the cap, and a wall-clock deadline that kills a wedged tool rather
/// than holding the caller for ever.
pub fn fold_stdout<S, F>(
	mut command: Command,
	timeout: Duration,
	state: S,
	mut fold: F,
) -> Result<S, String>
where
	S: Send + 'static,
	F: FnMut(&mut S, &[u8]) + Send + 'static,
{
	command
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped());
	let mut child = command.spawn().map_err(|e| format!("spawn failed: {e}"))?;

	// The fold runs on its own thread, so this one is free to watch the
	// clock: a blocking read cannot also be a deadline.
	let stdout = child.stdout.take().map(|mut out| {
		std::thread::spawn(move || {
			let mut state = state;
			let mut chunk = [0u8; 16 * 1024];
			loop {
				match out.read(&mut chunk) {
					Ok(0) => break,
					Ok(n) => fold(&mut state, &chunk[..n]),
					Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
					// A failed read is the child's exit, which the status below
					// answers with its own sentence
					Err(_) => break,
				}
			}
			state
		})
	});
	let stderr = child.stderr.take().map(drain);

	let start = Instant::now();
	let status = loop {
		match child.try_wait() {
			Ok(Some(status)) => break status,
			Ok(None) => {},
			Err(e) => return Err(format!("wait failed: {e}")),
		}
		if start.elapsed() > timeout {
			child.kill().ok();
			child.wait().ok();
			return Err(format!("timed out after {}s", timeout.as_secs()));
		}
		std::thread::sleep(Duration::from_millis(100));
	};

	let state = stdout
		.and_then(|h| h.join().ok())
		.ok_or_else(|| "the tool had no stdout to fold".to_string())?;
	let said = stderr.and_then(|h| h.join().ok()).unwrap_or_default();
	if !status.success() {
		return Err(format!(
			"{}{}",
			String::from_utf8_lossy(&said.bytes),
			if said.truncated {
				" (output truncated)"
			} else {
				""
			}
		));
	}
	Ok(state)
}

/// One stream's bounded capture.
#[derive(Default)]
struct Capture {
	bytes: Vec<u8>,
	truncated: bool,
}

/// Reads a tool's pipe to the end, keeping only the first [`OUT_CAP`] bytes.
///
/// The read *must* run to EOF — stopping at the cap would fill the pipe and
/// block a child that still had more to say. What stops is the buffering.
fn drain<R: Read + Send + 'static>(mut r: R) -> std::thread::JoinHandle<Capture> {
	std::thread::spawn(move || {
		let mut capture = Capture::default();
		let mut chunk = [0u8; 16 * 1024];
		loop {
			match r.read(&mut chunk) {
				Ok(0) => break,
				Ok(n) => {
					let room = OUT_CAP - capture.bytes.len();
					let keep = room.min(n);
					capture.bytes.extend_from_slice(&chunk[..keep]);
					capture.truncated |= keep < n;
				},
				Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
				Err(_) => break,
			}
		}
		capture
	})
}

#[cfg(test)]
mod test {
	use super::*;

	#[test]
	fn captures_output() {
		let mut c = niced("echo");
		c.arg("hi");
		let out = run(c, Duration::from_secs(5)).unwrap();
		assert!(out.status.success());
		assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "hi");
	}

	#[test]
	fn a_chatty_tool_is_bounded() {
		// Far more than the cap on both pipes: a corrupt source makes ffmpeg
		// print an error per frame, and that used to be buffered whole — a
		// 2h source near the deadline could buy hundreds of megabytes inside
		// the process that serves every route.
		let n = OUT_CAP * 4;
		let mut c = niced("sh");
		c.args([
			"-c",
			&format!(
				"head -c {n} /dev/zero | tr '\\000' x; head -c {n} /dev/zero | tr '\\000' y >&2"
			),
		]);
		let out = run(c, Duration::from_secs(30)).unwrap();
		// The child reached EOF and exited cleanly: a cap that stopped
		// *reading* would leave it wedged on a full pipe, and this run would
		// time out instead
		assert!(out.status.success());
		assert!(out.truncated);
		assert_eq!(out.stdout.len(), OUT_CAP);
		assert_eq!(out.stderr.len(), OUT_CAP);
		assert!(out.stdout.iter().all(|b| *b == b'x'));
		assert!(out.stderr.iter().all(|b| *b == b'y'));

		// A tool that says little is still captured whole, and says so
		let mut c = niced("echo");
		c.arg("hi");
		let out = run(c, Duration::from_secs(5)).unwrap();
		assert!(!out.truncated);
		assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "hi");
	}

	#[test]
	fn kills_on_deadline() {
		let mut c = niced("sleep");
		c.arg("30");
		let err = run(c, Duration::from_millis(200)).unwrap_err();
		assert!(err.contains("timed out"), "{err}");
	}

	#[test]
	fn timeouts_are_capped() {
		// A 10-hour video must not buy a 60-hour ffmpeg
		assert_eq!(transcode(Some(10.0 * 3600.0)), CAP);
		assert!(transcode(None) > Duration::from_secs(0));
		assert_eq!(remux(Some(-5.0)), Duration::from_secs(60));
	}
}
