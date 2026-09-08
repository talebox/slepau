// `db`, `ends` and `socket` came out of `main.rs` so the `talebox` bin can
// build media's router; they say `use media::…`, which inside the crate
// resolves only through this alias.
extern crate self as media;

use common::conf::Conf;
use lazy_static::lazy_static;

pub mod attic;
pub mod canon;
pub mod db;
pub mod ends;
pub mod ingest;
pub mod librarian;
pub mod serve;
pub mod socket;
#[cfg(test)]
pub mod test_env;
pub mod timeline;
pub mod views;

/// `MEDIA_<NAME>`, else `<NAME>` — [`common::conf::Conf`]'s rule, for the
/// names only media reads. They were never a one-binary collision (one
/// media per process), but a config that scopes every other path and not
/// these would be a trap.
fn var(name: &str) -> Option<String> { Conf::var(serve::SERVICE, name) }

lazy_static! {
	pub static ref MEDIA_FOLDER: String =
		var("MEDIA_FOLDER").unwrap_or_else(|| "media_".into());
	/// Where derivable conversions land. Never pooled — the planner
	/// rebuilds them.
	pub static ref CACHE_FOLDER: String =
		var("CACHE_FOLDER").unwrap_or_else(|| "cache".into());
	/// Owner assigned to media files discovered on disk that the DB doesn't know about
	/// (e.g. after a crash where the DB wasn't saved). Defaults to the historical behavior.
	pub static ref MEDIA_LEGACY_OWNER: String =
		var("MEDIA_LEGACY_OWNER").unwrap_or_else(|| "rubend".into());
	/// The history window, in seconds (default 90 days): op-log entries
	/// older than this are trimmed at boot (`db::spine`). The anchor's
	/// invariant — **blob GC's grace period ≥ this window** — lives here:
	/// the orphan sweep (`db::def::orphan_sweep`, at boot) reads this same
	/// constant as its grace, so a retention-window undo never restores a
	/// name pointing at collected bytes.
	pub static ref MEDIA_HISTORY_WINDOW_SECS: u64 = var("HISTORY_WINDOW_SECS")
		.and_then(|v| v.trim().parse().ok())
		.unwrap_or(90 * 24 * 60 * 60);
	/// The cache dir's byte budget (`docs/kurji.md`: "the cache dir evicts
	/// by LRU") — the scheduling job's other half, now that conversion is
	/// demand-driven: bytes follow visibility, and this is the ceiling on
	/// how much visibility gets to cost. `0` (the default) means no
	/// budget — the per-record [`crate::db::plan::VERSIONS_CAP`] and the
	/// orphan sweep are the only backstops, same as before this existed.
	pub static ref MEDIA_CACHE_MAX_BYTES: u64 = var("CACHE_MAX_BYTES")
		.and_then(|v| v.trim().parse().ok())
		.unwrap_or(0);
	/// Internal nginx location prefix to hand resolved files off to
	/// (`X-Accel-Redirect`), e.g. `/_media/`.
	///
	/// Unset means this process streams the bytes itself. It has to be opt-in:
	/// naming a location nginx doesn't declare turns every download into a 404,
	/// and nothing in the binary can detect that. See `docs/media-planner.md`.
	pub static ref MEDIA_XACCEL: Option<String> = var("MEDIA_XACCEL")
		.map(|v| v.trim().to_string())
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
