//! The reference registry's second customer (`docs/anchor.md`, M0d).
//!
//! Generated images are not derivable — same prompt, different image — so
//! they live in kurji as the asking user's own records, and conversations
//! reference them as `/kurji/<id>`. kurji holds the registry that keeps
//! those bytes alive; this module keeps it told, the way chunk's
//! `claims.rs` does for notes: a background task wakes when a conversation
//! is saved, re-derives every conversation's references off the files on
//! disk, and states them as idempotent per-conversation sets.
//!
//! Self-healing by construction: a missed wake is caught by the boot-time
//! full statement, a failed send by the retry, a kurji that lost its DB by
//! the next full statement. A reference can dangle for a debounce — the
//! same named, bounded cost chunk pays.

use std::collections::{BTreeSet, HashMap};

use common::{proquint::Quintable, utils::REGEX_PROQUINT};
use lazy_static::lazy_static;
use log::{error, info, warn};
use regex::Regex;
use tokio::sync::{Notify, watch};

use crate::config::{data_dir, kurji_url};

/// A burst of saves is one statement.
const DEBOUNCE: std::time::Duration = std::time::Duration::from_secs(2);
/// How long a failed statement waits before restating. Short enough that
/// the boot race — this task can say its first word before kurji has bound
/// — heals in one beat.
const RETRY: std::time::Duration = std::time::Duration::from_secs(5);

lazy_static! {
	/// `/kurji/<id>` wherever it appears in a saved conversation — the
	/// markdown image the model wrote *and* the `"url"` in a stored tool
	/// result are both this shape.
	///
	/// `/media/<id>` too, and forever: conversations are markdown on disk,
	/// and every one written before `docs/kurji.md`'s seam 5 spells it that
	/// way. The service renamed; what people already wrote did not.
	static ref REGEX_REFS: Regex =
		Regex::new(&format!(r"/(?:kurji|media)/({REGEX_PROQUINT})")).unwrap();

	static ref SAVED: Notify = Notify::new();
}

/// A conversation moved; the reconciler should debounce and restate.
/// Called by `conversation::save_conversation` — cheap, coalescing, sync.
pub fn notify_saved() { SAVED.notify_one(); }

/// The media ids a conversation's text references.
///
/// Only well-formed media ids (u64 quints) count: the proquint grammar also
/// matches shorter ids, and a claim on a non-id is junk in the registry.
pub fn refs_in(value: &str) -> BTreeSet<String> {
	REGEX_REFS
		.captures_iter(value)
		.map(|c| c[1].to_string())
		.filter(|v| u64::from_quint(v).is_ok())
		.collect()
}

/// Current references, whole-disk: `<user>/<conversation>` → media ids.
/// Conversations are small markdown files and few (a household's chats),
/// so re-reading the lot on every statement beats trusting any event
/// stream to have been complete.
fn snapshot() -> HashMap<String, BTreeSet<String>> {
	let mut refs = HashMap::new();
	let root = data_dir().join("conversations");
	let Ok(users) = std::fs::read_dir(&root) else {
		return refs;
	};
	for user in users.flatten().filter(|e| e.path().is_dir()) {
		let user_name = user.file_name().to_string_lossy().to_string();
		let Ok(files) = std::fs::read_dir(user.path()) else {
			continue;
		};
		for file in files.flatten() {
			let path = file.path();
			if path.extension().and_then(|e| e.to_str()) != Some("md") {
				continue;
			}
			let Ok(text) = std::fs::read_to_string(&path) else {
				continue;
			};
			let r = refs_in(&text);
			if !r.is_empty() {
				let id = path
					.file_stem()
					.map(|s| s.to_string_lossy().to_string())
					.unwrap_or_default();
				refs.insert(format!("{user_name}/{id}"), r);
			}
		}
	}
	refs
}

/// What `current` says that `sent` didn't — the incremental statement:
/// changed conversations carry their new set, vanished ones an empty one.
fn diff(
	sent: &HashMap<String, BTreeSet<String>>,
	current: &HashMap<String, BTreeSet<String>>,
) -> HashMap<String, BTreeSet<String>> {
	let mut out = HashMap::new();
	for (id, refs) in current {
		if sent.get(id) != Some(refs) {
			out.insert(id.clone(), refs.clone());
		}
	}
	for id in sent.keys() {
		if !current.contains_key(id) {
			out.insert(id.clone(), Default::default());
		}
	}
	out
}

#[derive(serde::Serialize)]
struct ClaimsOut<'a> {
	full: bool,
	refs: &'a HashMap<String, BTreeSet<String>>,
}

async fn post(
	client: &reqwest::Client,
	url: &str,
	full: bool,
	refs: &HashMap<String, BTreeSet<String>>,
) -> Result<(), String> {
	let res = client
		.post(url)
		.header(
			reqwest::header::AUTHORIZATION,
			format!("Bearer {}", auth::service::mint("tavla")),
		)
		// Services take their client ip from this header when the chain is
		// local (`common::client_ip`); a service speaking for itself says so.
		.header("x-real-ip", "127.0.0.1")
		.json(&ClaimsOut { full, refs })
		.send()
		.await
		.map_err(|err| err.to_string())?;
	if !res.status().is_success() {
		return Err(res.status().to_string());
	}
	Ok(())
}

/// The reconciler. Wake on [`notify_saved`], debounce, state; open with a
/// full statement so kurji drops whatever this box no longer says.
pub async fn claims_service(mut shutdown_rx: watch::Receiver<()>) {
	let Some(base) = kurji_url() else {
		warn!(
			"No KURJI_URL/KURJI_SOCKET; kurji won't learn what conversations \
			 reference (generated images would be GC bait)."
		);
		return;
	};
	let url = format!("{base}/claims/tavla");
	if reqwest::Url::parse(&url).is_err() {
		error!("KURJI_URL '{base}' isn't a URL; the registry is off.");
		return;
	}
	let client = reqwest::Client::new();

	// What kurji has acked. `None` means the next statement is full.
	let mut sent: Option<HashMap<String, BTreeSet<String>>> = None;
	// When the next statement is due; `None` while all quiet.
	let mut due = Some(tokio::time::Instant::now());
	// Failures repeat on the retry cadence; say so once, not once per try.
	let mut failing = false;

	loop {
		let deadline = due.unwrap_or_else(|| {
			tokio::time::Instant::now() + std::time::Duration::from_secs(3600)
		});
		tokio::select! {
			_ = shutdown_rx.changed() => break,
			_ = SAVED.notified() => {
				due.get_or_insert_with(|| tokio::time::Instant::now() + DEBOUNCE);
			},
			_ = tokio::time::sleep_until(deadline), if due.is_some() => {
				let current = tokio::task::spawn_blocking(snapshot)
					.await
					.unwrap_or_default();
				let (full, refs) = match &sent {
					Some(sent) => (false, diff(sent, &current)),
					None => (true, current.clone()),
				};
				if refs.is_empty() && !full {
					due = None;
					continue;
				}
				match post(&client, &url, full, &refs).await {
					Ok(()) => {
						if failing || full {
							info!(
								"Stated {} conversation references to kurji{}.",
								refs.len(),
								if full { " (full)" } else { "" }
							);
						}
						failing = false;
						sent = Some(current);
						due = None;
					},
					Err(err) => {
						if !failing {
							warn!(
								"Couldn't tell kurji what conversations reference ({err}); \
								 retrying every {}s.",
								RETRY.as_secs()
							);
							failing = true;
						}
						due = Some(tokio::time::Instant::now() + RETRY);
					},
				}
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The old spelling, which is what every conversation written before
	/// `docs/kurji.md`'s seam 5 says. A registry that stopped seeing those
	/// would let their images be collected.
	#[test]
	fn a_conversation_written_before_the_rename_still_counts() {
		assert_eq!(
			refs_in("![a cat](/media/hobab_dabab_kizuz_bogab)"),
			["hobab_dabab_kizuz_bogab".to_string()].into()
		);
	}

	/// A message's file clause is a reference like any markdown image: the
	/// registry keeps the bytes because the line says where they are.
	#[test]
	fn a_file_clause_is_a_reference() {
		let line = "user      [1705340000 babab]: what is this? \
			[File: cat.png /kurji/hobab_dabab_kizuz_bogab]";
		assert_eq!(
			refs_in(line),
			["hobab_dabab_kizuz_bogab".to_string()].into(),
			"the clause is the whole reason the bytes survive GC"
		);
	}

	#[test]
	fn refs_are_media_shaped_and_deduped() {
		let value = "\
			![a cat](/kurji/hobab_dabab_kizuz_bogab)\n\
			\"url\": \"/kurji/hobab_dabab_kizuz_bodab\" and again \
			(/kurji/hobab_dabab_kizuz_bogab)\n\
			a chart (/charts/babab_dabab.svg) stays out,\n\
			/kurji/babab is too short to be a media id";
		let refs = refs_in(value);
		assert_eq!(
			refs,
			[
				"hobab_dabab_kizuz_bogab".to_string(),
				"hobab_dabab_kizuz_bodab".to_string()
			]
			.into()
		);
	}

	#[test]
	fn a_statement_says_only_what_changed_and_what_vanished() {
		let sent: HashMap<String, BTreeSet<String>> = [
			("u/a".into(), ["1".to_string()].into()),
			("u/b".into(), ["2".to_string()].into()),
		]
		.into();
		let current: HashMap<String, BTreeSet<String>> = [
			("u/a".into(), ["1".to_string()].into()),
			("u/c".into(), ["3".to_string()].into()),
		]
		.into();
		let d = diff(&sent, &current);
		assert_eq!(d.len(), 2);
		assert_eq!(d["u/b"], BTreeSet::new(), "a deleted conversation releases");
		assert_eq!(d["u/c"], ["3".to_string()].into(), "a new one claims");
		assert!(
			!d.contains_key("u/a"),
			"unchanged conversations say nothing"
		);
	}
}
