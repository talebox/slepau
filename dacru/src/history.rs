//! `dacru history`, `dacru undo`, `dacru restore` — the log holds the
//! move, so you can walk it back (docs/dacru.md, "History").
//!
//! Three verbs over the owner's window (chunk's `db::history`): every
//! version of a note passed through the owner's one write door, and the
//! owner keeps the last few it replaced. `history <path>` lists them,
//! `undo <path>` steps back one, `restore <path> --to <n>` picks. With no
//! path, `history` is the trash — what you deleted lately — and `restore
//! <id>` brings one back under its old id, so every link to it works
//! again.
//!
//! A restore is a *new* version at the owner, never a rewrite of what came
//! before: undo an undo and you're where you were. The mount hears the
//! ping and refreshes the file like any other edit.
//!
//! These talk HTTP rather than the stream because a one-shot process can't
//! share the mount's journal — the same reason the true delete rides
//! `DELETE /chunk/chunks`. Nothing here is dacru-special on the wire:
//! `/chunk/history/<id>`, `/chunk/history/<id>/<n>` and `/chunk/trash` are
//! the app's doors too, and the reading of what they answer is the client
//! core's (`conn::get_json` / `conn::post_empty`), not a third copy.

use std::{ffi::CString, os::unix::ffi::OsStrExt, path::Path};

use client::conn::{self, Config};
use serde::Deserialize;

use crate::{clock, fmt, paths, session};

/// The badge the mount puts on every note — how a path names its id
const XATTR_ID: &str = "user.talebox.id";

/// The longest badge worth reading. A note's id is eleven bytes; this is
/// only here so a hostile (or simply strange) filesystem can't make us
/// allocate its idea of an xattr.
const XATTR_CAP: usize = 1024;

/// One step back, as the owner lists it
#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
pub(crate) struct Step {
	pub(crate) id: String,
	/// Steps back from now: `0` is the newest — what `undo` restores
	pub(crate) n: usize,
	/// When it was replaced
	pub(crate) at: u64,
	/// Who replaced it
	pub(crate) by: String,
	#[serde(default)]
	pub(crate) title: Option<String>,
	pub(crate) bytes: u64,
}

impl Step {
	fn name(&self) -> &str { self.title.as_deref().unwrap_or(&self.id) }
}

/// The note as the owner holds it right now — `GET /chunk/chunks/<id>`.
/// Only the words, which is all a restore has to check.
#[derive(Deserialize)]
struct Held {
	#[serde(default)]
	value: String,
}

/// `dacru history [<path>]`
pub fn run(data: &Path, what: Option<&Path>) -> i32 {
	let Some(what) = what else {
		return trash(data);
	};
	let id = match id_of(what) {
		Ok(id) => id,
		Err(reason) => {
			eprintln!("{reason}");
			return 1;
		},
	};
	session::block_on(async move {
		let (cfg, token) = match signed_in(data).await {
			Ok(v) => v,
			Err(code) => return code,
		};
		let steps: Vec<Step> = match ask(&cfg, &steps_at(&id), &token).await {
			Ok(Some(v)) => v,
			Ok(None) => {
				println!(
					"No steps back on {} — nothing's replaced it lately.",
					what.display()
				);
				return 0;
			},
			Err(code) => return code,
		};
		for line in step_lines(&steps, clock::now_secs()) {
			println!("{line}");
		}
		println!(
			"`dacru undo <path>` steps back one; `dacru restore <path> --to <n>` picks."
		);
		0
	})
}

/// `dacru history` with no path: the trash
fn trash(data: &Path) -> i32 {
	session::block_on(async move {
		let (cfg, token) = match signed_in(data).await {
			Ok(v) => v,
			Err(code) => return code,
		};
		let rows: Vec<Step> = match ask(&cfg, "/chunk/trash", &token).await {
			Ok(rows) => rows.unwrap_or_default(),
			Err(code) => return code,
		};
		if rows.is_empty() {
			println!("Nothing deleted lately.");
			return 0;
		}
		for line in trash_lines(&rows, clock::now_secs()) {
			println!("{line}");
		}
		println!("`dacru restore <id>` brings one back.");
		0
	})
}

/// `dacru undo <path>` — back one step
pub fn undo(data: &Path, what: &Path) -> i32 { restore(data, what, 0) }

/// `dacru restore <path> --to <n>`
///
/// **The index is only true while nobody else writes** (R20). The door
/// restores by position — step `n` counting back from now — and a write
/// that lands between our reading of the list and our POST shifts every
/// position by one, so the node puts back the version *next to* the one
/// you picked and says nothing about it. Until it grows a door that pins
/// a step by *when* (the chunk-side ask), the honest thing is to check
/// afterwards: read the words that step held before the POST, and read
/// what the note holds after it. Same words, and you got what you picked;
/// different, and somebody wrote while we were looking — which is worth
/// saying out loud, with the list as it stands now, rather than reporting
/// a restore that didn't happen.
pub fn restore(data: &Path, what: &Path, to: usize) -> i32 {
	let id = match id_of(what) {
		Ok(id) => id,
		Err(reason) => {
			eprintln!("{reason}");
			return 1;
		},
	};
	session::block_on(async move {
		let (cfg, token) = match signed_in(data).await {
			Ok(v) => v,
			Err(code) => return code,
		};
		// Look before leaping, so the line at the end can say what came back
		let steps: Vec<Step> = match ask(&cfg, &steps_at(&id), &token).await {
			Ok(v) => v.unwrap_or_default(),
			Err(code) => return code,
		};
		let Some(step) = steps.iter().find(|s| s.n == to).cloned() else {
			println!(
				"No step {to} on {} — `dacru history {}` shows what there is.",
				what.display(),
				what.display()
			);
			return 1;
		};
		// The words that step holds, before anything moves
		let picked: Option<String> = match ask(&cfg, &step_at(&id, to), &token).await {
			Ok(v) => v,
			Err(code) => return code,
		};

		if let Err(reason) = conn::post_empty(&cfg, &step_at(&id, to), Some(&token)).await {
			eprintln!("Couldn't restore {}: {reason}", step.name());
			return 1;
		}

		// …and the words it holds now. Anything but a match means the
		// position moved under us.
		let landed: Option<Held> =
			match ask(&cfg, &format!("/chunk/chunks/{id}"), &token).await {
				Ok(v) => v,
				Err(code) => return code,
			};
		let same = match (&picked, &landed) {
			(Some(picked), Some(landed)) => *picked == landed.value,
			_ => false,
		};
		if !same {
			eprintln!(
				"Someone wrote while we were looking, so that put back a different version."
			);
			if let Ok(Some(now)) = ask::<Vec<Step>>(&cfg, &steps_at(&id), &token).await {
				eprintln!("Here's where {} stands now:", step.name());
				for line in step_lines(&now, clock::now_secs()) {
					eprintln!("{line}");
				}
			}
			eprintln!("`dacru undo {}` takes it back one.", what.display());
			return 1;
		}

		let when = fmt::ago(clock::now_secs().saturating_sub(step.at));
		if xattr_id(what).is_some() {
			println!("{} is what it was {when}.", step.name());
		} else {
			println!(
				"{} is back. It'll show in the mount in a moment.",
				step.name()
			);
		}
		0
	})
}

/// What `<path>` names: a note in the mount (by its badge), or an id
/// typed as-is — the only handle a deleted note has left.
pub(crate) fn id_of(what: &Path) -> Result<String, String> {
	if let Some(id) = xattr_id(what) {
		return Ok(id);
	}
	let name = what.to_string_lossy();
	if looks_like_id(&name) {
		return Ok(name.into_owned());
	}
	Err(format!(
		"{} isn't a note in the mount, or a note's id.",
		what.display()
	))
}

/// `konud_gabov`: proquint words joined by `_`, nothing else
pub(crate) fn looks_like_id(s: &str) -> bool {
	const CONSONANTS: &[u8] = b"bdfghjklmnprstvz";
	const VOWELS: &[u8] = b"aiou";
	!s.is_empty()
		&& s.split('_').all(|word| {
			word.len() == 5
				&& word.bytes().enumerate().all(|(i, c)| {
					if i % 2 == 0 {
						CONSONANTS.contains(&c)
					} else {
						VOWELS.contains(&c)
					}
				})
		})
}

/// The mount's `user.talebox.id` on a path, when it's in a mount.
///
/// A note's id is eleven bytes, so one small buffer answers every badge
/// there really is — but a buffer that's too small comes back as an
/// error, and reading that error as "no badge" is how a longer one used
/// to make `history <path>` say the file wasn't a note at all. So a value
/// that doesn't fit is asked about rather than given up on.
fn xattr_id(path: &Path) -> Option<String> {
	let path = CString::new(path.as_os_str().as_bytes()).ok()?;
	let name = CString::new(XATTR_ID).ok()?;
	let mut buf = vec![0u8; 64];
	let mut n = read_xattr(&path, &name, &mut buf);
	if n < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ERANGE) {
		let want = read_xattr(&path, &name, &mut []);
		if want <= 0 || want as usize > XATTR_CAP {
			return None;
		}
		buf = vec![0u8; want as usize];
		n = read_xattr(&path, &name, &mut buf);
	}
	if n <= 0 {
		return None;
	}
	std::str::from_utf8(&buf[..n as usize])
		.ok()
		.map(|v| v.trim().to_owned())
		.filter(|v| !v.is_empty())
}

/// One `getxattr` — or, with an empty buffer, how long the value is.
fn read_xattr(path: &CString, name: &CString, buf: &mut [u8]) -> isize {
	// SAFETY: both strings are NUL-terminated and outlive the call, and the
	// length passed is the buffer's own, so the kernel writes within it. An
	// empty buffer passes a length of zero, which only asks the size.
	unsafe {
		libc::getxattr(
			path.as_ptr(),
			name.as_ptr(),
			buf.as_mut_ptr().cast(),
			buf.len(),
		)
	}
}

/// A note's steps, one line each — newest first, as the owner lists them
pub(crate) fn step_lines(steps: &[Step], now: u64) -> Vec<String> {
	steps
		.iter()
		.map(|s| {
			format!(
				"{:>3}  {:<10} {:<12} {}",
				s.n,
				fmt::ago(now.saturating_sub(s.at)),
				s.by,
				fmt::bytes(s.bytes)
			)
		})
		.collect()
}

/// The trash, one line each — newest delete first
pub(crate) fn trash_lines(rows: &[Step], now: u64) -> Vec<String> {
	rows
		.iter()
		.map(|s| {
			format!(
				"{}  {:<10} {}  {}",
				s.id,
				fmt::ago(now.saturating_sub(s.at)),
				fmt::bytes(s.bytes),
				s.name()
			)
		})
		.collect()
}

// ── the wire ───────────────────────────────────────────────────────────

fn steps_at(id: &str) -> String { format!("/chunk/history/{id}") }

fn step_at(id: &str, n: usize) -> String { format!("/chunk/history/{id}/{n}") }

/// The saved session and the door it belongs to, or the exit code after
/// the one line that says why there isn't one.
///
/// The token is renewed here when it's near its end, so a verb typed
/// after a long lunch doesn't fail on a session that ran out while
/// nothing was watching it.
/// The token to send with, renewed at the answering box when it is due —
/// the session's home is the active family's leaf when one is booted, the
/// legacy leaf otherwise, and the renewal writes back to the same place
/// (`client::conn::keep_fresh_at`; the mount has its own long-running
/// renewal, this is the one-shot verbs').
async fn signed_in(data: &Path) -> Result<(Config, String), i32> {
	if let Err(line) = session::require_token(data) {
		eprintln!("{line}");
		return Err(1);
	}
	let cfg = session::config(data, None);
	match conn::keep_fresh_at(
		&cfg,
		&session::token_path(data),
		&paths::device_key(data),
		|user, why| log::warn!("Couldn't renew {user}'s session: {why}"),
	)
	.await
	{
		Some(token) => Ok((cfg, token)),
		None => {
			eprintln!("{}", fmt::sign_in_line());
			Err(1)
		},
	}
}

/// One GET, with the node's own reason said out loud and turned into the
/// exit code the verb answers with. `None` is the node's honest "not
/// here" — a note with no window on it, an id it doesn't know.
async fn ask<T: for<'de> Deserialize<'de>>(
	cfg: &Config,
	endpoint: &str,
	token: &str,
) -> Result<Option<T>, i32> {
	conn::get_json(cfg, endpoint, Some(token))
		.await
		.map_err(|reason| {
			eprintln!("Couldn't ask your node: {reason}");
			1
		})
}

#[cfg(test)]
mod tests {
	use super::*;

	fn step(n: usize, at: u64, by: &str, bytes: u64, title: Option<&str>) -> Step {
		Step {
			id: "konud_gabov".into(),
			n,
			at,
			by: by.into(),
			title: title.map(Into::into),
			bytes,
		}
	}

	#[test]
	fn an_id_is_proquint_words_and_nothing_else() {
		assert!(looks_like_id("konud_gabov"));
		assert!(looks_like_id("lusab_babad"));
		// Ordinary words are valid proquint shapes — that's fine here, the
		// node still has to know them
		assert!(looks_like_id("human_sonar"));
		assert!(!looks_like_id("groceries.md"));
		assert!(!looks_like_id("konud-gabov"));
		assert!(!looks_like_id("konud_gabo"));
		assert!(!looks_like_id(""));
	}

	#[test]
	fn a_path_that_is_neither_mounted_nor_an_id_says_so() {
		let err = id_of(Path::new("/nowhere/groceries.md")).unwrap_err();
		assert!(err.contains("groceries.md"), "{err}");
		// …and a bare id passes through, mount or no mount
		assert_eq!(id_of(Path::new("konud_gabov")).unwrap(), "konud_gabov");
	}

	#[test]
	fn step_lines_read_newest_first_with_who_and_when() {
		let now = 100_000;
		let lines = step_lines(
			&[
				step(0, now - 7_200, "anna", 412, Some("Groceries")),
				step(1, now - 90_000, "john", 380, None),
			],
			now,
		);
		assert_eq!(lines.len(), 2);
		assert!(lines[0].starts_with("  0  2h ago"), "{}", lines[0]);
		assert!(lines[0].contains("anna"), "{}", lines[0]);
		assert!(lines[0].ends_with("412B"), "{}", lines[0]);
		assert!(lines[1].starts_with("  1  1d ago"), "{}", lines[1]);
		assert!(lines[1].contains("john"), "{}", lines[1]);
	}

	#[test]
	fn trash_lines_lead_with_the_id_you_restore_by() {
		let now = 100_000;
		let lines = trash_lines(&[step(0, now - 120, "john", 1_200, Some("Trip"))], now);
		assert_eq!(lines.len(), 1);
		assert!(lines[0].starts_with("konud_gabov  2m ago"), "{}", lines[0]);
		assert!(lines[0].ends_with("Trip"), "{}", lines[0]);
		// No title: the id stands in
		let lines = trash_lines(&[step(0, now, "john", 3, None)], now);
		assert!(lines[0].ends_with("konud_gabov"), "{}", lines[0]);
	}

	/// The three doors this module knocks on, spelled once each. A verb
	/// that reaches for `/chunk/history/<id>/<n>` when it means the list is
	/// the sort of thing R20's re-verification would then blame on a
	/// concurrent writer.
	#[test]
	fn the_doors_are_the_apps_own() {
		assert_eq!(steps_at("konud_gabov"), "/chunk/history/konud_gabov");
		assert_eq!(step_at("konud_gabov", 0), "/chunk/history/konud_gabov/0");
		assert_eq!(step_at("konud_gabov", 12), "/chunk/history/konud_gabov/12");
	}

	/// A badge nobody put there is no badge — and a path that isn't in a
	/// mount at all answers the same way, rather than an error nobody can
	/// act on.
	#[test]
	fn a_path_with_no_badge_has_no_id() {
		let dir = common::test_env::TmpDir::new("dacru_history", "xattr");
		let file = dir.join("plain.md");
		std::fs::write(&file, b"# Plain\n").expect("a file");
		assert_eq!(xattr_id(&file), None);
		assert_eq!(xattr_id(&dir.join("nothing-here.md")), None);
	}
}
