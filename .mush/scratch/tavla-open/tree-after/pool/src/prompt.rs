//! The prompts that must not echo.
//!
//! One implementation, because there are three of them and a password that
//! is hidden in two places out of three is a password on the screen: the
//! first-boot account (`talebox`'s ceremony), the recovery passphrase
//! (`escrow open`), and dacru's sign-in. What is typed at any of them ends
//! up in the scrollback, over the shoulder, and in whatever recorded the
//! SSH session.
//!
//! Termios through `rustix`, which the pool already carries for `flock`, so
//! nothing joins the tree for this. dacru is the one caller that keeps a
//! copy of these twenty lines — it depends on neither the pool nor anything
//! the pool depends on, and a content-addressed store is a heavy thing to
//! link for a prompt.

use std::io::{self, BufRead, Write};

/// Ask, and read one line with the terminal told not to echo it.
///
/// `None` is "no answer" — end of input, or a terminal that went away. The
/// sentence for that belongs to the caller, who knows what was being asked
/// for; this only knows that nothing came back.
///
/// The flag goes back the way it was even when the read fails: a shell left
/// with no echo is a broken terminal, and whoever hit this is already having
/// a bad day. A stdin that is no terminal (a pipe, a systemd unit, a test)
/// has no flag to clear, and this is then an ordinary line read.
pub fn hidden(prompt: &str) -> Option<String> {
	use rustix::termios::{LocalModes, OptionalActions, tcgetattr, tcsetattr};

	print!("{prompt}");
	io::stdout().flush().ok();

	let stdin = io::stdin();
	let was = tcgetattr(&stdin).ok();
	if let Some(was) = &was {
		let mut quiet = was.clone();
		quiet.local_modes -= LocalModes::ECHO;
		// `Flush`, so anything typed ahead of the prompt is dropped rather
		// than taken for the answer.
		tcsetattr(&stdin, OptionalActions::Flush, &quiet).ok();
	}

	let line = stdin.lock().lines().next();

	if let Some(was) = &was {
		tcsetattr(&stdin, OptionalActions::Now, was).ok();
		// The Return the terminal was told not to echo.
		println!();
	}

	match line {
		Some(Ok(text)) => Some(text),
		_ => None,
	}
}
