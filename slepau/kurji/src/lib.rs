// `db`, `ends` and `socket` came out of `main.rs` so the `talebox` bin can
// build kurji's router; they say `use kurji::…`, which inside the crate
// resolves only through this alias.
extern crate self as kurji;

use std::path::PathBuf;

use common::conf::Conf;
use lazy_static::lazy_static;

pub mod attic;
pub mod canon;
pub mod db;
pub mod derive;
pub mod ends;
pub mod ingest;
pub mod librarian;
pub mod library;
pub mod library_ends;
pub mod read;
pub mod relay;
pub mod serve;
pub mod socket;
#[cfg(test)]
pub mod test_env;
pub mod views;

/// `KURJI_<NAME>`, else `<NAME>` — [`common::conf::Conf`]'s rule, for the
/// names only kurji reads. They were never a one-binary collision (one
/// kurji per process), but a config that scopes every other path and not
/// these would be a trap.
fn var(name: &str) -> Option<String> { Conf::var(serve::SERVICE, name) }

/// kurji's uploaded originals: the filesystem is the **live truth** here,
/// and the pool is the backup ([`crate::db::blobs`]), so this is where a
/// person's bytes live and what the pool seals *from*.
///
/// [`common::home::local`] — the box's home plus `kurji`. No environment
/// names it: one name decides where a box lives, and every folder under it
/// is that name and a word, so a "where are my files" answer cannot
/// disagree with the home.
pub fn media_folder() -> PathBuf { common::home::local("kurji") }

/// Where derivable conversions land — thumbnails, conversions, derived
/// renders. Never pooled and never the truth: the planner rebuilds them, so
/// a deletion here cannot hurt, and [`common::home::cache`] is the name
/// that says so (the one folder a full disk may clear).
pub fn cache_folder() -> PathBuf { common::home::cache("kurji") }

/// Where **derived artifacts** land — the f16 vector rows, a recording's
/// excerpt and its transcript (`docs/lanli_plan.md` §3). A folder of its
/// own, beside the conversions, because a derived artifact is not a media
/// version: it is a version *of a record*, keyed by the capability that
/// made it ([`db::version::VersionString::derived`]), and it is swept,
/// counted and removed on the same rules. `db::def::cache_sweep` covers
/// it at boot exactly as it covers [`cache_folder`].
pub fn derived_folder() -> PathBuf { common::home::cache("derived") }

lazy_static! {
	/// The history window, in seconds (default 90 days): op-log entries
	/// older than this are trimmed at boot (`db::spine`). The anchor's
	/// invariant — **blob GC's grace period ≥ this window** — lives here:
	/// the orphan sweep (`db::def::orphan_sweep`, at boot) reads this same
	/// constant as its grace, so the *sweep* never collects bytes an undo
	/// inside the window could still want (pinned by `db::blobs`'s
	/// `the_gc_grace_covers_the_history_window`).
	///
	/// A floor, not a guarantee: a last-owner delete releases its bytes at
	/// once, window or no window. The actual guard is the undo door's own
	/// reachability check (`canon::undo`, through `blobs::fare`): a re-link
	/// holds unless nobody this box can name has the bytes.
	pub static ref MEDIA_HISTORY_WINDOW_SECS: u64 = var("HISTORY_WINDOW_SECS")
		.and_then(|v| v.trim().parse().ok())
		.unwrap_or(90 * 24 * 60 * 60);
	/// How many records may sit in memory at once (docs/ram.md, K5) —	/// the record cache's bound, `0` for none. Read once, when the spine
	/// attaches: this is a shape decision for the process, not a knob a
	/// settings page turns.
	///
	/// **The default is a ceiling, not a diet.** Every box that exists
	/// today is well under it, so nothing about their behaviour changes;
	/// what it buys is that kurji's resident set stops being
	/// `O(corpus)` — a boot holds the indexes and no records at all, and
	/// residency grows to what people are actually looking at, and stops.
	///
	/// Lowering it is safe for everything except one access pattern:
	/// `DB::resolve_view` reads **every record one person owns** per
	/// request — a question with filters walks the corpus to match it, and
	/// the membership's last word (a record still crossing is not a member,
	/// `Media::still_arriving`) reads back whatever the question held
	/// (`db/views.rs`). Below the size of the largest single library on the
	/// box, that turns into a fault storm per view request. Fixing that
	/// — a facet projection the resolver can answer from, instead of the
	/// records — is what a smaller default is gated on.
	pub static ref MEDIA_CACHE_RECORDS: usize = var("CACHE_RECORDS")
		.and_then(|v| v.trim().parse().ok())
		.unwrap_or(250_000);
	/// **The box's own bound on rewind** (docs/anchor.md, "Rewind is prior
	/// pointers"): how many bytes of prior versions every entry's history may
	/// keep alive together, oldest evicted first — the bound is the box's,
	/// not the file's, so one giant file cannot keep a thousand versions and
	/// a small one is not refused its few. A version bigger than the whole
	/// budget is simply not kept (the live copy is untouched). 1 GiB by
	/// default, the same order as the mount's payload cache
	/// (`client::blobs::DEFAULT_QUOTA`).
	pub static ref REWIND_BUDGET_BYTES: u64 = var("REWIND_BUDGET_BYTES")
		.and_then(|v| v.trim().parse().ok())
		.unwrap_or(1024 * 1024 * 1024);
	/// …and the small per-entry count cap that rides with it: how many prior
	/// versions one entry keeps whatever the bytes. Eight is a rewind, not an
	/// archive.
	pub static ref REWIND_KEEP: usize = var("REWIND_KEEP")
		.and_then(|v| v.trim().parse().ok())
		.unwrap_or(8);
	/// Internal nginx location prefix to hand resolved files off to
	/// (`X-Accel-Redirect`), e.g. `/_media/`.
	///
	/// Unset means this process streams the bytes itself. It has to be opt-in:
	/// naming a location nginx doesn't declare turns every download into a 404,
	/// and nothing in the binary can detect that. See `docs/kurji_planner.md`.
	pub static ref MEDIA_XACCEL: Option<String> = var("MEDIA_XACCEL")		.map(|v| v.trim().to_string())
		.filter(|v| !v.is_empty())
		.map(|v| if v.ends_with('/') { v } else { format!("{v}/") })
		// A prefix that can't be a header value would be ignored per-request,
		// silently; say so once instead
		.filter(|v| {
			let ok = v.starts_with('/') && v.chars().all(|c| c.is_ascii_graphic());
			if !ok {
				log::error!("MEDIA_XACCEL '{v}' isn't an absolute ASCII path, ignoring it.");
			}
			ok
		});
}

/// The cache dir's byte budget (`docs/kurji.md`: "the cache dir evicts by
/// LRU") — the scheduling job's other half, now that conversion is
/// demand-driven: bytes follow visibility, and this is the ceiling on how
/// much visibility gets to cost.
///
/// `0` — the schema's default, and so what a box nobody has turned this on
/// answers — is **no budget at all**: the per-record
/// [`crate::db::plan::VERSIONS_CAP`] and the orphan sweep are the only
/// backstops, same as before this existed. That is the binary's own answer,
/// and it is this function that keeps it.
///
/// Asked at the moment of use, never pinned at boot, so a keeper who gives
/// the thumbnails more room in Settings gets it on the next conversion
/// rather than the next restart.
pub fn cache_max_bytes() -> u64 { common::knobs::bytes("media.cache_max") }

/// May somebody with no account post a photo here?
///
/// The knob (`media.guest_posts`) is the answer whenever anybody has given
/// one — turned on this box, or shipped in the installer's env. `legacy` is
/// the old `allow_public_post` spine row, and it speaks only for a box
/// where nobody has: media is not a writer of `knobs.json` (auth is the
/// only one), so the row stays readable underneath instead of being
/// carried over, and the first save from the settings page retires it for
/// good.
pub fn guest_posts(legacy: bool) -> bool {
	settled(common::knobs::resolve("media.guest_posts"), legacy)
}

/// [`guest_posts`]'s rule over an answer somebody else resolved — the same
/// separation [`common::knobs::resolve_from`] makes, and for the same
/// reason: the rule is the thing worth pinning, and a test that had to
/// `set_var` to ask would be a test racing every other test in the process.
fn settled(
	(value, origin): (serde_json::Value, common::knobs::Origin),
	legacy: bool,
) -> bool {
	match origin {
		common::knobs::Origin::Default => legacy,
		_ => value.as_bool().unwrap_or(legacy),
	}
}

#[cfg(test)]
mod tests {
	use common::knobs::Origin;
	use serde_json::json;

	use super::*;

	/// The lift, without a second writer: a box nobody has told anything
	/// keeps honouring the row it was set up with, and one touch of the
	/// setting — on the page, or in the installer's env — takes it over, in
	/// both directions.
	#[test]
	fn the_old_row_speaks_only_while_nobody_has_turned_the_knob() {
		// Nobody has said: the row is the answer, whichever way it points.
		assert!(
			settled((json!(false), Origin::Default), true),
			"an old guestbook stays a guestbook"
		);
		assert!(!settled((json!(false), Origin::Default), false));

		// Somebody has: the knob is — and it can close a door the row opened
		assert!(!settled((json!(false), Origin::Set), true));
		assert!(settled((json!(true), Origin::Set), false));
		assert!(!settled(
			(json!(false), Origin::Env {
				name: "MEDIA_GUEST_POSTS".into()
			}),
			true
		));
	}

	/// …and the wiring behind it: a test binary has turned nothing, so the
	/// door is exactly where the spine row left it.
	#[test]
	fn an_unturned_box_answers_off_its_own_row() {
		assert!(guest_posts(true));
		assert!(!guest_posts(false));
	}
}
