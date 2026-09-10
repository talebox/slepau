//! The reference registry's first customer (`docs/anchor.md`, M0d).
//!
//! Notes embed media as `(media|image|video)/<id>` — the same shapes
//! [`crate::format`] renders. Media holds the registry that keeps those
//! bytes alive, answers "who points here", and refuses to lose a file a
//! note still shows. This module keeps the two in step: a background task
//! watches the same resource pings the apps do, re-derives every note's
//! references, and states them to kurji as idempotent per-note sets.
//!
//! Self-healing by construction rather than by care: a missed ping is
//! caught by the periodic sweep, a failed send by the retry, a lagged
//! subscription or a kurji that lost its DB by the next *full* statement —
//! which is also how every boot opens. The cut stays what the plan calls
//! it: per-dataset consistent, never transactional — a reference can
//! dangle for a debounce, and that is the named, bounded cost.

use std::{
	collections::{BTreeSet, HashMap},
	sync::RwLock,
};

use common::{
	conf::Conf,
	proquint::Quintable,
	socket::ResourceMessage,
	utils::{LockRecover, LockedAtomic, get_secs},
};
use hyper_util::{client::legacy::Client, rt::TokioExecutor};
use lazy_static::lazy_static;
use log::{error, info, warn};
use regex::Regex;
use tokio::sync::{broadcast, watch};

use crate::db::{self, DB};

/// A burst of edits is one statement.
const DEBOUNCE: std::time::Duration = std::time::Duration::from_secs(2);
/// How long a failed statement waits before restating. Short enough that
/// the boot race — this task can say its first word before kurji has bound
/// — heals in one beat; a statement is one tiny loopback request, so the
/// cadence costs nothing while kurji is genuinely down.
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

/// Where kurji listens, if this box knows: `CHUNK_KURJI_URL`, `KURJI_URL`
/// (the one binary's config and the stack set it), else `KURJI_SOCKET`
/// dressed as a loopback URL (first-boot's defaults). `None` disables the
/// reconciler — a box with no kurji has no registry to keep.
fn kurji_url() -> Option<String> {
	Conf::var("chunk", "KURJI_URL").or_else(|| {
		Conf::var("chunk", "KURJI_SOCKET")
			.map(|v| format!("http://{}", v.replace("0.0.0.0", "127.0.0.1")))
	})
}

/// No kurji on this box, so there is no registry to keep. A legitimate
/// configuration — and the reason the row below exists.
const OFF_NO_KURJI: &str = "no kurji here";
/// A `KURJI_URL` that isn't a URL: somebody meant to wire this and didn't.
const OFF_BAD_URL: &str = "KURJI_URL isn't a URL";
/// Before the reconciler's first poll. Microseconds, but never a lie.
const OFF_STARTING: &str = "starting";

/// What chunk can honestly say about the registry it feeds.
///
/// Served by chunk's `status:read`-gated door
/// ([`crate::ends::status_get`]), and this is the whole point of it: the
/// registry being **off is a legitimate configuration** — a box with no
/// kurji has no registry to keep — but off and *mis-wired* look identical
/// from the outside, and the boot warn that told them apart scrolled past
/// hours ago. A warn is something that was said once; this is something a
/// person can ask (the hardening plan's S9).
#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
pub struct ClaimsStatus {
	/// Whether this box states note references to media at all. `false`
	/// means delete-safety and reference GC are off **here** — kurji will
	/// happily lose a file a note still shows.
	pub on: bool,
	/// Why it isn't, when it isn't: the same reason the boot log gives.
	/// `None` while the reconciler is running.
	pub off: Option<&'static str>,
	/// Set while statements aren't landing. The registry is on, kurji
	/// isn't taking what this box says, and the two are drifting apart —
	/// a different illness from being off, and it needs a different fix.
	pub failing: bool,
	/// When kurji last took a statement from this box, epoch seconds.
	/// `None` means none has landed since boot.
	pub stated_at: Option<u64>,
	/// How many notes referenced media at that statement.
	pub notes: usize,
}

impl ClaimsStatus {
	/// The row for a box that isn't keeping a registry, and why.
	fn off(why: &'static str) -> Self {
		Self {
			on: false,
			off: Some(why),
			failing: false,
			stated_at: None,
			notes: 0,
		}
	}
}

impl Default for ClaimsStatus {
	fn default() -> Self { Self::off(OFF_STARTING) }
}

lazy_static! {
	/// The standing answer. One writer — the reconciler — and as many
	/// readers as ask the door.
	static ref STATUS: RwLock<ClaimsStatus> = RwLock::new(ClaimsStatus::default());
}

/// The registry's standing answer, for [`crate::ends::status_get`].
pub fn status() -> ClaimsStatus { STATUS.rlock().clone() }

/// The reconciler is up and has somewhere to state to.
fn running() {
	let mut status = STATUS.wlock();
	status.on = true;
	status.off = None;
}

/// A statement kurji took: `notes` notes reference media as of now.
fn stated(notes: usize) {
	let mut status = STATUS.wlock();
	status.failing = false;
	status.stated_at = Some(get_secs());
	status.notes = notes;
}

/// A statement kurji didn't take. Still on, and now drifting.
fn drifting() { STATUS.wlock().failing = true; }

/// What a note claims: the media ids it references, and whether the note
/// itself is publicly readable — sharing the note shares its media.
type Notes = HashMap<String, (BTreeSet<String>, bool)>;

/// Current references, whole-DB: note id → (media ids, public). Values are
/// small and few (a household's notes), so re-deriving the lot on every
/// statement beats trusting any event stream to have been complete.
fn snapshot(db: &LockedAtomic<DB>) -> Notes {
	let mut notes = Notes::new();
	let graph = db::read(db).snapshot();
	graph.for_each_value(|id, value, public| {
		let r = refs_in(value);
		if !r.is_empty() {
			notes.insert(id.to_quint(), (r, public));
		}
	});
	notes
}

/// What `current` says that `sent` didn't — the incremental statement:
/// changed notes carry their new set, vanished notes an empty one. A
/// public flip counts as a change, so a re-shared or un-shared note is
/// restated even when its references stood still.
fn diff(sent: &Notes, current: &Notes) -> Notes {
	let mut out = Notes::new();
	for (id, note) in current {
		if sent.get(id) != Some(note) {
			out.insert(id.clone(), note.clone());
		}
	}
	for id in sent.keys() {
		if !current.contains_key(id) {
			out.insert(id.clone(), Default::default());
		}
	}
	out
}

/// The wire shape kurji's `/claims/chunk` door reads: per-note reference
/// sets, plus which of those notes are publicly readable — so a shared
/// note's media arrives with it. With `full: true` the public set is
/// authoritative: a note absent from it is no longer public.
#[derive(serde::Serialize)]
struct ClaimsOut<'a> {
	full: bool,
	refs: HashMap<&'a String, &'a BTreeSet<String>>,
	public: BTreeSet<&'a String>,
}

impl<'a> ClaimsOut<'a> {
	fn new(full: bool, notes: &'a Notes) -> Self {
		Self {
			full,
			refs: notes.iter().map(|(id, (refs, _))| (id, refs)).collect(),
			public: notes
				.iter()
				.filter_map(|(id, (_, public))| public.then_some(id))
				.collect(),
		}
	}
}

async fn post(
	client: &Client<hyper_util::client::legacy::connect::HttpConnector, String>,
	url: &hyper::Uri,
	full: bool,
	notes: &Notes,
) -> Result<(), String> {
	let req = hyper::Request::post(url.clone())
		.header(hyper::header::CONTENT_TYPE, "application/json")
		.header(
			hyper::header::AUTHORIZATION,
			format!("Bearer {}", auth::service::mint("chunk")),
		)
		// Services take their client ip from this header when the chain is
		// local (`common::client_ip`); nginx sets it for browsers, a service
		// speaking for itself says so itself.
		.header("x-real-ip", "127.0.0.1")
		.body(serde_json::to_string(&ClaimsOut::new(full, notes)).unwrap())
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
	let Some(base) = kurji_url() else {
		// Both halves, deliberately: the warn is for whoever is watching
		// the boot, the row is for everyone who wasn't.
		*STATUS.wlock() = ClaimsStatus::off(OFF_NO_KURJI);
		warn!(
			"No KURJI_URL/KURJI_SOCKET; media won't learn what notes reference \
			 (delete-safety and reference GC are off)."
		);
		return;
	};
	let url: hyper::Uri = match format!("{base}/claims/chunk").parse() {
		Ok(v) => v,
		Err(err) => {
			*STATUS.wlock() = ClaimsStatus::off(OFF_BAD_URL);
			error!("KURJI_URL '{base}' isn't a URL ({err}); the registry is off.");
			return;
		},
	};
	let client: Client<_, String> = Client::builder(TokioExecutor::new()).build_http();
	running();

	// What media has acked. `None` means the next statement is full.
	let mut sent: Option<Notes> = None;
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
				let (full, notes) = match &sent {
					Some(sent) => (false, diff(sent, &current)),
					None => (true, current.clone()),
				};
				if notes.is_empty() && !full {
					due = None;
					continue;
				}
				match post(&client, &url, full, &notes).await {
					Ok(()) => {
						if failing || full {
							info!(
								"Stated {} note references to media{}.",
								notes.len(),
								if full { " (full)" } else { "" }
							);
						}
						failing = false;
						// The row carries the *corpus* — how many notes reference
						// media at all — not this statement's diff, which would
						// flap between a full open and every edit after it.
						stated(current.len());
						sent = Some(current);
						due = None;
					},
					Err(err) => {
						drifting();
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

	/// S9's whole point: three states, not two. A box with no kurji is a
	/// choice; a box that can't reach the kurji it was told about is a
	/// fault; and neither of them is "the boot warn scrolled past".
	///
	/// The only test in this file that touches `STATUS`, deliberately —
	/// it is one global, and two tests racing on it would be flaky in the
	/// way globals always are.
	#[test]
	fn the_row_tells_off_from_mis_wired_from_drifting() {
		*STATUS.wlock() = ClaimsStatus::off(OFF_NO_KURJI);
		let s = status();
		assert!(!s.on, "no kurji here, so nothing keeps a registry");
		assert_eq!(s.off, Some(OFF_NO_KURJI), "and the row says which");

		*STATUS.wlock() = ClaimsStatus::off(OFF_BAD_URL);
		assert_eq!(
			status().off,
			Some(OFF_BAD_URL),
			"a mis-wired box is off for a different reason, and says so"
		);

		running();
		drifting();
		let s = status();
		assert!(s.on, "a registry kurji won't take from is still on");
		assert_eq!(s.off, None);
		assert!(s.failing, "…and it says the two are drifting apart");

		stated(7);
		let s = status();
		assert!(!s.failing, "a statement that landed clears the drift");
		assert_eq!(s.notes, 7, "and says how much of the corpus it covers");
		assert!(s.stated_at.is_some(), "and when");
	}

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
		let sent: Notes = [
			("a".into(), (["1".to_string()].into(), false)),
			("b".into(), (["2".to_string()].into(), false)),
		]
		.into();
		let current: Notes = [
			("a".into(), (["1".to_string()].into(), false)),
			("c".into(), (["3".to_string()].into(), true)),
		]
		.into();
		let d = diff(&sent, &current);
		assert_eq!(d.len(), 2);
		assert_eq!(d["b"], Default::default(), "a vanished note releases");
		assert_eq!(
			d["c"],
			(["3".to_string()].into(), true),
			"a new note claims, public bit and all"
		);
		assert!(!d.contains_key("a"), "unchanged notes say nothing");
	}

	#[test]
	fn a_public_flip_alone_restates_the_note() {
		let sent: Notes = [("a".into(), (["1".to_string()].into(), false))].into();
		let current: Notes = [("a".into(), (["1".to_string()].into(), true))].into();
		let d = diff(&sent, &current);
		assert_eq!(
			d["a"],
			(["1".to_string()].into(), true),
			"same refs, new public state — still a change"
		);
		assert!(
			diff(&current, &current).is_empty(),
			"and a steady state stays quiet"
		);
	}

	#[test]
	fn the_wire_carries_the_public_subset() {
		use serde_json::json;
		let notes: Notes = [
			("open".into(), (["1".to_string()].into(), true)),
			("closed".into(), (["2".to_string()].into(), false)),
		]
		.into();
		let out = serde_json::to_value(ClaimsOut::new(true, &notes)).unwrap();
		assert_eq!(out["full"], json!(true));
		assert_eq!(out["refs"]["open"], json!(["1"]));
		assert_eq!(out["refs"]["closed"], json!(["2"]));
		assert_eq!(
			out["public"],
			json!(["open"]),
			"only publicly readable notes make the public set"
		);
	}
}
