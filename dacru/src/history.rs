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
//! the app's doors too.

use std::{ffi::CString, os::unix::ffi::OsStrExt, path::Path};

use client::{
	conn::{self, Config},
	secret::TokenStore,
};
use serde::Deserialize;

use crate::{clock, ingest::fmt_bytes, watch::ago};

/// The badge the mount puts on every note — how a path names its id
const XATTR_ID: &str = "user.talebox.id";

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
	let (cfg, token) = match session(data) {
		Ok(v) => v,
		Err(code) => return code,
	};
	let rt = tokio::runtime::Runtime::new().expect("a tokio runtime");
	let steps: Vec<Step> =
		match rt.block_on(get_json(&cfg, &format!("/chunk/history/{id}"), &token)) {
			Ok(Some(v)) => v,
			Ok(None) => {
				println!(
					"No steps back on {} — nothing's replaced it lately.",
					what.display()
				);
				return 0;
			},
			Err(reason) => {
				eprintln!("Couldn't ask your node: {reason}");
				return 1;
			},
		};
	for line in step_lines(&steps, clock::now_secs()) {
		println!("{line}");
	}
	println!("`dacru undo <path>` steps back one; `dacru restore <path> --to <n>` picks.");
	0
}

/// `dacru history` with no path: the trash
fn trash(data: &Path) -> i32 {
	let (cfg, token) = match session(data) {
		Ok(v) => v,
		Err(code) => return code,
	};
	let rt = tokio::runtime::Runtime::new().expect("a tokio runtime");
	let rows: Vec<Step> = match rt.block_on(get_json(&cfg, "/chunk/trash", &token)) {
		Ok(rows) => rows.unwrap_or_default(),
		Err(reason) => {
			eprintln!("Couldn't ask your node: {reason}");
			return 1;
		},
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
}

/// `dacru undo <path>` — back one step
pub fn undo(data: &Path, what: &Path) -> i32 { restore(data, what, 0) }

/// `dacru restore <path> --to <n>`
pub fn restore(data: &Path, what: &Path, to: usize) -> i32 {
	let id = match id_of(what) {
		Ok(id) => id,
		Err(reason) => {
			eprintln!("{reason}");
			return 1;
		},
	};
	let (cfg, token) = match session(data) {
		Ok(v) => v,
		Err(code) => return code,
	};
	let rt = tokio::runtime::Runtime::new().expect("a tokio runtime");
	// Look before leaping, so the receipt can say what came back
	let step = match rt.block_on(get_json::<Vec<Step>>(
		&cfg,
		&format!("/chunk/history/{id}"),
		&token,
	)) {
		Ok(Some(steps)) => steps.into_iter().find(|s| s.n == to),
		Ok(None) => None,
		Err(reason) => {
			eprintln!("Couldn't ask your node: {reason}");
			return 1;
		},
	};
	let Some(step) = step else {
		println!(
			"No step {to} on {} — `dacru history {}` shows what there is.",
			what.display(),
			what.display()
		);
		return 1;
	};
	match rt.block_on(post(&cfg, &format!("/chunk/history/{id}/{to}"), &token)) {
		Ok(()) => {
			let when = ago(clock::now_secs().saturating_sub(step.at));
			if xattr_id(what).is_some() {
				println!("{} is what it was {when}.", step.name());
			} else {
				println!(
					"{} is back. It'll show in the mount in a moment.",
					step.name()
				);
			}
			0
		},
		Err(reason) => {
			eprintln!("Couldn't restore {}: {reason}", step.name());
			1
		},
	}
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

/// The mount's `user.talebox.id` on a path, when it's in a mount
fn xattr_id(path: &Path) -> Option<String> {
	let path = CString::new(path.as_os_str().as_bytes()).ok()?;
	let name = CString::new(XATTR_ID).ok()?;
	let mut buf = [0u8; 64];
	// SAFETY: both strings are NUL-terminated and outlive the call; the
	// buffer's length is what we pass, so the kernel writes within it.
	let n = unsafe {
		libc::getxattr(
			path.as_ptr(),
			name.as_ptr(),
			buf.as_mut_ptr().cast(),
			buf.len(),
		)
	};
	if n <= 0 {
		return None;
	}
	std::str::from_utf8(&buf[..n as usize])
		.ok()
		.map(|v| v.trim().to_owned())
		.filter(|v| !v.is_empty())
}

/// A note's steps, one line each — newest first, as the owner lists them
pub(crate) fn step_lines(steps: &[Step], now: u64) -> Vec<String> {
	steps
		.iter()
		.map(|s| {
			format!(
				"{:>3}  {:<10} {:<12} {}",
				s.n,
				ago(now.saturating_sub(s.at)),
				s.by,
				fmt_bytes(s.bytes)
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
				ago(now.saturating_sub(s.at)),
				fmt_bytes(s.bytes),
				s.name()
			)
		})
		.collect()
}

// ── the wire ───────────────────────────────────────────────────────────

fn config(node: String) -> Config {
	Config {
		node,
		stream: "/chunk/stream".into(),
		brotli: true,
		primary: false,
		pocket: None,
	}
}

/// The saved token and node, or the one-line reason there isn't one
fn session(data: &Path) -> Result<(Config, String), i32> {
	let Some(token) = client::secret::FileToken::new(data.join("token")).get() else {
		eprintln!("Sign in first: `dacru login <user> --node <url>`.");
		return Err(1);
	};
	Ok((config(crate::node_url(data, None)), token))
}

fn reason_of(status: u16, body: &str) -> String {
	let body = body.trim();
	if body.is_empty() {
		format!("the node answered {status}")
	} else {
		format!("{status}: {body}")
	}
}

/// One GET: 2xx parses as `T`, a not-found (the node's own, or an id it
/// has no window on) is `None`, everything else is the node's reason.
async fn get_json<T: for<'de> Deserialize<'de>>(
	cfg: &Config,
	endpoint: &str,
	token: &str,
) -> Result<Option<T>, String> {
	let (status, body) = conn::get_raw(cfg, endpoint, Some(token)).await?;
	let text = String::from_utf8_lossy(&body);
	if status == 404 || (status == 403 && text.contains("NotFound")) {
		return Ok(None);
	}
	if !(200..300).contains(&status) {
		return Err(reason_of(status, &text));
	}
	serde_json::from_str(&text)
		.map(Some)
		.map_err(|_| "the node's answer didn't make sense".into())
}

/// One empty POST: 2xx is done, everything else is the node's reason.
async fn post(cfg: &Config, endpoint: &str, token: &str) -> Result<(), String> {
	let (status, body) =
		conn::post_raw(cfg, endpoint, Some(token), "application/json", b"").await?;
	if (200..300).contains(&status) {
		return Ok(());
	}
	Err(reason_of(status, &body))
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
}
