//! Running external tools (ffmpeg, ffprobe, ...) under bounds.
//!
//! A public endpoint queues work here, so every spawn is capped: niced (a
//! rebuild storm must not starve the web server), stdin-less (never block on a
//! tty), output captured, and killed on a wall-clock deadline. Bounds are
//! generous multiples on purpose — the point is "never wedged forever", not a
//! tight SLA.

use std::{
	process::{Command, Output, Stdio},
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

	let joined = |h: Option<std::thread::JoinHandle<Vec<u8>>>| {
		h.and_then(|h| h.join().ok()).unwrap_or_default()
	};
	Ok(Output {
		status,
		stdout: joined(stdout),
		stderr: joined(stderr),
	})
}

fn drain<R: std::io::Read + Send + 'static>(
	mut r: R,
) -> std::thread::JoinHandle<Vec<u8>> {
	std::thread::spawn(move || {
		let mut buf = Vec::new();
		std::io::Read::read_to_end(&mut r, &mut buf).ok();
		buf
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
