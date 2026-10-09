//! `dacru versions`, and the tree half of `dacru restore` — an entry's
//! prior versions, as pointers (docs/dacru.md §History; `docs/anchor.md`,
//! "Rewind is prior pointers").
//!
//! An update whose bytes differ (a re-scan of a changed file) keeps the
//! state it displaced: `dacru versions <path>` lists them newest first —
//! the pin, how long ago, the size, the short blake3, who held it — and
//! `dacru restore <path>@<pin>` puts one back. The pin is a version's stamp
//! (`20260926-144110`, as listed) or the front of its blake3; without a
//! pin, `restore` is the *note* verb (`crate::history`), untouched.
//!
//! **A restore is itself a normal write**: the state it displaces becomes
//! the newest version, the entry's provenance names the restorer, and the
//! mount hears the ping like any other edit. The verbs talk HTTP — a
//! one-shot process can't share the mount's journal — and the wire is the
//! tree client's ([`client::hosts`]), the app's own doors.

use std::path::Path;

use client::{conn::Config, hosts as wire};

use crate::{clock, fmt, history, session};

/// Which version a `@`-pin names, as the human spelled it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pin {
	/// A version's stamp, exactly as `dacru versions` printed it.
	Stamp(u64),
	/// The front of the bytes' blake3 (8+ hex characters).
	B3(String),
}

impl Pin {
	fn wire(&self) -> wire::Pin {
		match self {
			Pin::Stamp(secs) => wire::Pin::At(*secs),
			Pin::B3(prefix) => wire::Pin::B3(prefix.clone()),
		}
	}
}

/// **`<path>[@<stamp|b3>]`** split at its last `@`: everything before it is
/// the path, and a tail that isn't a stamp or 8+ hex characters leaves the
/// whole string a path (a file honestly named `notes@2.txt` stays one).
pub fn split_pin(spec: &str) -> (&str, Option<Pin>) {
	let Some((path, tail)) = spec.rsplit_once('@') else {
		return (spec, None);
	};
	if path.is_empty() {
		return (spec, None);
	}
	let pin = if let Some(secs) = clock::parse_stamp(tail) {
		Pin::Stamp(secs)
	} else if is_hex_prefix(tail) {
		Pin::B3(tail.to_ascii_lowercase())
	} else {
		return (spec, None);
	};
	(path, Some(pin))
}

/// A blake3's front: hex only, long enough that it can't be an accident
/// (and short enough to be a prefix of one).
fn is_hex_prefix(s: &str) -> bool {
	(8..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `dacru versions <path>` — the entry's prior versions, newest first.
pub fn run(data: &Path, what: &Path) -> i32 {
	session::block_on(async move {
		let (cfg, token) = match session::renewed(data).await {
			Ok(v) => v,
			Err(code) => return code,
		};
		let rows = match steps(&cfg, &token, what).await {
			Ok(rows) => rows,
			Err(code) => return code,
		};
		if rows.is_empty() {
			println!(
				"No versions of {} — nothing's replaced it lately.",
				what.display()
			);
			return 0;
		}
		for line in lines(&rows, clock::now_secs()) {
			println!("{line}");
		}
		println!(
			"`dacru restore {}@<stamp|b3>` puts one back.",
			what.display()
		);
		0
	})
}

/// `dacru restore <path>@<pin>` — the tree half of the verb (no pin is the
/// note verb, `crate::history`).
pub fn restore(data: &Path, what: &Path, pin: Pin) -> i32 {
	session::block_on(async move {
		let (cfg, token) = match session::renewed(data).await {
			Ok(v) => v,
			Err(code) => return code,
		};
		let id = match history::id_of(what) {
			Ok(id) => id,
			Err(reason) => {
				eprintln!("{reason}");
				return 1;
			},
		};
		// Look before leaping, so the line at the end can say what came
		// back — and so a pin nothing here answers is said before a write.
		let rows = match wire::versions(&cfg, Some(&token), &id).await {
			Ok(Some(rows)) => rows,
			Ok(None) => {
				println!("That isn't a file in your tree — `dacru history` is a note's steps.");
				return 1;
			},
			Err(reason) => {
				eprintln!("Couldn't ask your node: {reason}");
				return 1;
			},
		};
		let Some(picked) = pick(&rows, &pin) else {
			println!(
				"No version on {} answers that pin — `dacru versions {}` shows what there is.",
				what.display(),
				what.display()
			);
			return 1;
		};
		if let Err(reason) = wire::restore(&cfg, Some(&token), &id, &pin.wire()).await {
			eprintln!("Couldn't restore {}: {reason}", what.display());
			return 1;
		}
		// …and what it holds now. The door's write is the answer; a state
		// that isn't the version picked means somebody wrote in between.
		let landed = match wire::stat(&cfg, Some(&token), &id).await {
			Ok(row) => row.and_then(|r| r.blake3),
			Err(reason) => {
				eprintln!("Couldn't ask your node: {reason}");
				return 1;
			},
		};
		if let (Some(want), Some(got)) = (picked.blake3.as_deref(), landed.as_deref())
			&& want != got
		{
			eprintln!(
				"Someone wrote while we were looking, so that put back a different version."
			);
			eprintln!(
				"`dacru versions {}` shows where it stands now.",
				what.display()
			);
			return 1;
		}
		let when = fmt::ago(clock::now_secs().saturating_sub(picked.at));
		println!(
			"{} is what it was {when} ({}).",
			what.display(),
			fmt::bytes(picked.size)
		);
		println!("The state it replaced is the newest version — rewindable in its turn.");
		0
	})
}

/// The entry's versions, or the exit code a refusal deserves.
async fn steps(
	cfg: &Config,
	token: &str,
	what: &Path,
) -> Result<Vec<wire::Version>, i32> {
	let id = match history::id_of(what) {
		Ok(id) => id,
		Err(reason) => {
			eprintln!("{reason}");
			return Err(1);
		},
	};
	match wire::versions(cfg, Some(token), &id).await {
		Ok(Some(rows)) => Ok(rows),
		Ok(None) => {
			println!("That isn't a file in your tree — `dacru history` is a note's steps.");
			Err(1)
		},
		Err(reason) => {
			eprintln!("Couldn't ask your node: {reason}");
			Err(1)
		},
	}
}

/// Which listed row the pin names — the door resolves it again for real
/// (it holds the history); this one is only what the line at the end and
/// the after-check mean by the pick.
pub(crate) fn pick<'a>(
	rows: &'a [wire::Version],
	pin: &Pin,
) -> Option<&'a wire::Version> {
	match pin {
		Pin::Stamp(when) => rows
			.iter()
			.filter(|v| v.at <= *when)
			.min_by_key(|v| (std::cmp::Reverse(v.at), v.n)),
		Pin::B3(prefix) => {
			let prefix = prefix.to_lowercase();
			let found: Vec<&wire::Version> = rows
				.iter()
				.filter(|v| {
					v.blake3
						.as_deref()
						.is_some_and(|hex| hex.starts_with(&prefix))
				})
				.collect();
			match found.as_slice() {
				[one] => Some(one),
				_ => None,
			}
		},
	}
}

/// The short form a person copies: twelve hex characters, the width the
/// rest of the tree's logs use.
fn short(hex: &str) -> &str { &hex[..hex.len().min(12)] }

/// One version's line: the pin first (a person copies it), then how long
/// ago, the size, the short address and who held it. An address the node
/// didn't tell this asker prints as a dash — the row still lists.
pub(crate) fn lines(rows: &[wire::Version], now: u64) -> Vec<String> {
	rows
		.iter()
		.map(|v| {
			format!(
				"{:>3}  {:<15} {:<9} {:<7} {:<13} {}",
				v.n,
				clock::stamp(v.at),
				fmt::ago(now.saturating_sub(v.at)),
				fmt::bytes(v.size),
				v.blake3.as_deref().map(short).unwrap_or("-"),
				v.by
			)
		})
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn version(n: usize, at: u64, b3: &str) -> wire::Version {
		wire::Version {
			n,
			at,
			by: "anna".into(),
			size: 412,
			mtime: 1,
			blake3: Some(b3.into()),
		}
	}

	/// The `@`-pin grammar: only a stamp or 8+ hex characters is a pin, so
	/// a filename that carries an `@` stays a filename.
	#[test]
	fn a_pin_is_a_stamp_or_a_hex_front_and_nothing_else() {
		let at = clock::parse_stamp("20260926-144110").expect("a stamp");
		assert_eq!(split_pin("notes.txt"), ("notes.txt", None));
		assert_eq!(split_pin("a@2.txt"), ("a@2.txt", None), "not a pin");
		assert_eq!(split_pin("@20260926-144110"), ("@20260926-144110", None));
		assert_eq!(
			split_pin("notes.txt@20260926-144110"),
			("notes.txt", Some(Pin::Stamp(at)))
		);
		assert_eq!(
			split_pin("notes.txt@1A2B3C4D"),
			("notes.txt", Some(Pin::B3("1a2b3c4d".into()))),
			"the hex is lowercased, the way addresses print"
		);
		assert_eq!(
			split_pin("a@b@20260926-144110"),
			("a@b", Some(Pin::Stamp(at)))
		);
		assert_eq!(split_pin("notes@zzzzzzzz"), ("notes@zzzzzzzz", None));
	}

	/// `pick` is the door's rule read locally: the newest state current at
	/// a stamp, exactly one row for a front.
	#[test]
	fn a_pin_picks_the_row_the_door_would() {
		let rows = vec![
			version(0, 300, &"aa".repeat(32)),
			version(1, 200, &"bb".repeat(32)),
			version(2, 100, &"cc".repeat(32)),
		];
		assert_eq!(pick(&rows, &Pin::Stamp(250)).map(|v| v.n), Some(1));
		assert_eq!(pick(&rows, &Pin::Stamp(300)).map(|v| v.n), Some(0));
		assert_eq!(pick(&rows, &Pin::Stamp(50)), None, "older than every row");
		let front = "bb".repeat(4);
		assert_eq!(pick(&rows, &Pin::B3(front)).map(|v| v.n), Some(1));
		assert_eq!(pick(&rows, &Pin::B3("dd".repeat(4))), None);
		// Two rows over one front: ambiguous, so nothing is picked
		let twins = vec![
			version(0, 300, &"ee".repeat(32)),
			version(1, 200, &"ee".repeat(32)),
		];
		assert_eq!(pick(&twins, &Pin::B3("ee".repeat(4))), None);
	}

	/// One line leads with the pin a person copies, and says the rest.
	#[test]
	fn a_line_is_the_pin_how_old_the_size_the_front_and_who() {
		let at = clock::parse_stamp("20260926-144110").expect("a stamp");
		let now = at + 7_200;
		let listed = lines(&[version(0, at, &"ab".repeat(32))], now);
		assert_eq!(listed.len(), 1);
		let line = &listed[0];
		assert!(line.starts_with("  0  20260926-144110"), "{line}");
		let cols: Vec<&str> = line.split_whitespace().collect();
		assert_eq!(cols[2..4], ["2h", "ago"], "{line}");
		assert_eq!(cols[4], "412B", "{line}");
		assert_eq!(cols[5], "ab".repeat(6), "{line}");
		assert_eq!(cols[6], "anna", "{line}");

		// A withheld address prints as a gap, never a lie
		let mut withheld = version(1, at, &"ab".repeat(32));
		withheld.blake3 = None;
		let line = &lines(&[withheld], now)[0];
		assert_eq!(line.split_whitespace().nth(5), Some("-"), "{line}");
	}
}
