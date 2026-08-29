//! The reference registry's first customer (`docs/anchor.md`, M0d).
//!
//! Notes embed media as `(media|image|video)/<id>` — the same shapes
//! [`crate::format`] renders. Media holds the registry that keeps those
//! bytes alive, answers "who points here", and refuses to lose a file a
//! note still shows. This module keeps the two in step: a background task
//! watches the same resource pings the apps do, re-derives every note's
//! references, and states them to media as idempotent per-note sets.
//!
//! Self-healing by construction rather than by care: a missed ping is
//! caught by the periodic sweep, a failed send by the retry, a lagged
//! subscription or a media that lost its DB by the next *full* statement —
//! which is also how every boot opens. The cut stays what the plan calls
//! it: per-dataset consistent, never transactional — a reference can
//! dangle for a debounce, and that is the named, bounded cost.

use std::collections::{BTreeSet, HashMap};

use common::{
	conf::Conf, proquint::Quintable, socket::ResourceMessage, utils::LockedAtomic,
};
use hyper_util::{client::legacy::Client, rt::TokioExecutor};
use lazy_static::lazy_static;
use log::{error, info, warn};
use regex::Regex;
use tokio::sync::{broadcast, watch};

use crate::db::DB;

/// A burst of edits is one statement.
const DEBOUNCE: std::time::Duration = std::time::Duration::from_secs(2);
/// How long a failed statement waits before restating. Short enough that
/// the boot race — this task can say its first word before media has bound
/// — heals in one beat; a statement is one tiny loopback request, so the
/// cadence costs nothing while media is genuinely down.
const RETRY: std::time::Duration = std::time::Duration::from_secs(5);

lazy_static! {
	/// The same shapes `format.rs` renders — one grammar, two readers.
	static ref REGEX_REFS: Regex = Regex::new(concat!(
		r"\((?:media|image|video)/(",
		env!("REGEX_PROQUINT"),
		r")\)"
	))
	.unwrap();
}

/// The media ids a value references.
///
/// Only well-formed media ids (u64 quints) count: the proquint grammar
/// also matches shorter ids — chunk's own, in `(chunk/…)` links the same
/// regex family reads — and a claim on a non-id is junk in the registry.
pub fn refs_in(value: &str) -> BTreeSet<String> {
	REGEX_REFS
		.captures_iter(value)
		.map(|c| c[1].to_string())
		.filter(|v| u64::from_quint(v).is_ok())
		.collect()
}

/// Where media listens, if this box knows: `CHUNK_MEDIA_URL`, `MEDIA_URL`
/// (the one binary's config and the stack set it), else `MEDIA_SOCKET`
/// dressed as a loopback URL (first-boot's defaults). `None` disables the
/// reconciler — a box with no media has no registry to keep.
fn media_url() -> Option<String> {
	Conf::var("chunk", "MEDIA_URL").or_else(|| {
		Conf::var("chunk", "MEDIA_SOCKET")
			.map(|v| format!("http://{}", v.replace("0.0.0.0", "127.0.0.1")))
	})
}

/// Current references, whole-DB: note id → media ids. Values are small and
/// few (a household's notes), so re-deriving the lot on every statement
/// beats trusting any event stream to have been complete.
fn snapshot(db: &LockedAtomic<DB>) -> HashMap<String, BTreeSet<String>> {
	let mut refs = HashMap::new();
	db.read().unwrap().for_each_value(|id, value| {
		let r = refs_in(value);
		if !r.is_empty() {
			refs.insert(id.to_quint(), r);
		}
	});
	refs
}

/// What `current` says that `sent` didn't — the incremental statement:
/// changed notes carry their new set, vanished notes an empty one.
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
	client: &Client<hyper_util::client::legacy::connect::HttpConnector, String>,
	url: &hyper::Uri,
	full: bool,
	refs: &HashMap<String, BTreeSet<String>>,
) -> Result<(), String> {
	let req = hyper::Request::post(url.clone())
		.header(hyper::header::CONTENT_TYPE, "application/json")
		.header(
			hyper::header::AUTHORIZATION,
			format!("Bearer {}", auth::service::mint("chunk")),
		)
		// Services take their client ip from this header and refuse a
		// request without one (`axum_client_ip::XRealIp`); nginx sets it
		// for browsers, a service speaking for itself says so itself.
		.header("x-real-ip", "127.0.0.1")
		.body(serde_json::to_string(&ClaimsOut { full, refs }).unwrap())
		.map_err(|err| err.to_string())?;
	let res = client.request(req).await.map_err(|err| err.to_string())?;
	if !res.status().is_success() {
		return Err(res.status().to_string());
	}
	Ok(())
}

/// The reconciler. Wake on a `chunks*` ping (the same ones the apps react
/// to), debounce, state; open with a full statement so media drops
/// whatever this box no longer says.
pub async fn claims_service(
	db: LockedAtomic<DB>,
	mut resource_rx: broadcast::Receiver<ResourceMessage>,
	mut shutdown_rx: watch::Receiver<()>,
) {
	let Some(base) = media_url() else {
		warn!(
			"No MEDIA_URL/MEDIA_SOCKET; media won't learn what notes reference \
			 (delete-safety and reference GC are off)."
		);
		return;
	};
	let url: hyper::Uri = match format!("{base}/claims/chunk").parse() {
		Ok(v) => v,
		Err(err) => {
			error!("MEDIA_URL '{base}' isn't a URL ({err}); the registry is off.");
			return;
		},
	};
	let client: Client<_, String> = Client::builder(TokioExecutor::new()).build_http();

	// What media has acked. `None` means the next statement is full.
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
			msg = resource_rx.recv() => match msg {
				Ok(m)
					if m.message.resource == "chunks"
						|| m.message.resource.starts_with("chunks/") =>
				{
					due.get_or_insert_with(|| tokio::time::Instant::now() + DEBOUNCE);
				},
				// Missed pings: resync fully rather than wonder what they said
				Err(broadcast::error::RecvError::Lagged(_)) => {
					sent = None;
					due.get_or_insert_with(tokio::time::Instant::now);
				},
				Err(broadcast::error::RecvError::Closed) => break,
				_ => {},
			},
			_ = tokio::time::sleep_until(deadline), if due.is_some() => {
				let current = snapshot(&db);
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
								"Stated {} note references to media{}.",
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
								"Couldn't tell media what notes reference ({err}); \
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

	#[test]
	fn refs_are_media_shaped_and_deduped() {
		let value = "\
			# Trip\n\
			(image/hobab_dabab_kizuz_bogab)\n\
			(video/hobab_dabab_kizuz_bodab) and again (media/hobab_dabab_kizuz_bogab)\n\
			a chunk link (chunk/babab_dabab) stays out,\n\
			(media/babab) is too short to be a media id";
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
			("a".into(), ["1".to_string()].into()),
			("b".into(), ["2".to_string()].into()),
		]
		.into();
		let current: HashMap<String, BTreeSet<String>> = [
			("a".into(), ["1".to_string()].into()),
			("c".into(), ["3".to_string()].into()),
		]
		.into();
		let d = diff(&sent, &current);
		assert_eq!(d.len(), 2);
		assert_eq!(d["b"], BTreeSet::new(), "a vanished note releases");
		assert_eq!(d["c"], ["3".to_string()].into(), "a new note claims");
		assert!(!d.contains_key("a"), "unchanged notes say nothing");
	}
}
