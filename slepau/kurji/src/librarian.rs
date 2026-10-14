//! **The household reader, and the grammar the bytes are fetched under**
//! (`docs/kurji.md`).
//!
//! One door here is a *person's*:
//!
//! - `GET /about?b3=` — the household reader ([`about`]): one content as
//!   the library sees it, the derived columns and the told rows, for
//!   whoever owns it. No lanli process stands behind it — the store is
//!   kurji's own ([`crate::library`]), so the answer comes from the box
//!   that holds the bytes, which is the stage's whole witness.
//!
//! **The librarian-only doors retired with the listener**. They
//! existed so a separate lanli process could read this box over loopback:
//! the facts feed (`/facts`), the byte lease (`/librarian/blob`), the look
//! (`/librarian/thumb`), the listen (`/librarian/hear`), and the four it
//! booted from, wrote through and polled (`/librarian/{state,rows,seq,
//! union}`). The loop is a kurji task now ([`crate::derive`]), so it reads
//! the facts feed, the tree and the bytes **in process**, and the
//! `lanli:read` grant those doors were gated on — a cap on a person, or
//! the interim `lanli` service token — retired with them: nothing asks, so
//! nothing carries the grant. The socket's gate went the same way: a
//! member logs in, and no service token opens it.
//!
//! What stayed is the *grammar* a model's bytes are fetched under, because
//! the pass that shows a model a picture or an excerpt still reads this
//! box's planner and its ffmpeg ([`crate::derive::bytes`]): [`thumb_key`]
//! (a jpeg, bounded and strict — the one format the model reads) and
//! [`render_excerpt`] (the listen's 16 kHz mono WAV).

use auth::UserClaims;
use axum::{
	Extension, Json,
	extract::{Query, State},
	http::StatusCode,
};
use common::utils::{LockRecover, LockedAtomic};
use lanli::db::{B3, DB as Library};
use serde::Deserialize;

use crate::db::{probe::SourceKind, version::VersionString};

/// The one answer for a box that holds no librarian's store at all — a
/// fresh `AppState::for_test`, or a box whose `boot_at` never ran. Also
/// what every door in [`crate::read`] answers, for the same reason.
pub(crate) fn no_store() -> (StatusCode, String) {
	(
		StatusCode::SERVICE_UNAVAILABLE,
		"This box holds no librarian's store.".into(),
	)
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct AboutQuery {
	b3: String,
}

/// `GET /about?b3=` — **the household reader**: one content as the library
/// sees it, for whoever owns it (`lanli::about::DB::about` — the derived
/// columns and the told rows, newest first).
///
/// No lanli process stands behind this. The store is kurji's own
/// (`AppState::library`), so the meaning filters, the caption and the
/// register answer from the box that holds the bytes — the stage's whole
/// witness (`docs/kurji.md`). Not yours, or never heard of, is a
/// 404 in the same words lanli's own door used.
pub async fn about(
	Query(query): Query<AboutQuery>,
	State(library): State<LockedAtomic<Library>>,
	Extension(user_claims): Extension<UserClaims>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
	// What isn't a hash is nothing this box has heard of — the same
	// answer an unknown hash gets, in the same words
	let nothing = || (StatusCode::NOT_FOUND, "Nothing there.".to_string());
	let b3: B3 = query.b3.parse().map_err(|_| nothing())?;
	library
		.rlock()
		.about(&user_claims.user, &b3)
		.map(Json)
		.ok_or_else(nothing)
}

/// The look's default side, and the most it will ever be.
const THUMB_MAX: u32 = 800;
const THUMB_CAP: u32 = 1600;

/// The version key behind a look: a jpeg, bounded by `max`² pixels — the
/// gallery's own grammar (`max=500_2`), in the one format the model can
/// read, and `strict=1` so it *is* that format: without the flag a webp
/// or a gif whose jpeg came out heavier gets its own bytes handed back
/// (`Version::strict`). Video grabs the `ss=1` frame the curated poster
/// uses; a document renders its first page (`page=0`, the default —
/// poppler or mupdf, whichever the box has). `None` is "this kind has no
/// picture".
///
/// **The pixels that come back are not the ones this number names.**
/// `max=800_2` is a 640,000-pixel bound, and the planner's `quantize`
/// snaps every bound *up* to the ladder ([`crate::db::plan::DIM_LADDER`]:
/// 125, 250, 500, 1000, 2000, 4000), so 800 becomes 1000 and the artifact
/// is built at 1,000,000 pixels — 1.56× the ask, measured on a real look
/// (2026-10-14: `max=800_2&strict=1&type=image/jpeg` served a 1265×791
/// jpeg of a 1920×1200 screenshot). There is **no 640,000 rung**; the
/// reachable areas are the squares of the ladder. Snapping up is right for
/// a display bound (a browser downscales the extra away invisibly) and
/// costs real prefill for a model, which downscales nothing.
///
/// It was the `/librarian/thumb` door's key and is now the pass's own
/// ([`crate::derive::bytes`]): the door retired, the grammar — the part a
/// model's eyes depend on — did not.
pub(crate) fn thumb_key(kind: SourceKind, max: Option<u32>) -> Option<VersionString> {
	let max = max.unwrap_or(THUMB_MAX).clamp(1, THUMB_CAP);
	match kind {
		SourceKind::Raster | SourceKind::Raw | SourceKind::Vector | SourceKind::Document => {
			Some(
				format!("max={max}_2&strict=1&type=image/jpeg")
					.as_str()
					.into(),
			)
		},
		SourceKind::Video => Some(
			format!("max={max}_2&ss=1&strict=1&type=image/jpeg")
				.as_str()
				.into(),
		),
		SourceKind::Audio | SourceKind::Unknown => None,
	}
}

/// ffmpeg, from `offset`: `secs` seconds, mono, 16 kHz, 16-bit PCM in a
/// WAV — into a `.part` beside the target, renamed whole.
///
/// The `/librarian/hear` door's own renderer, and now the pass's
/// ([`crate::derive::bytes`]): the listen is the same excerpt whether a
/// model asks through a door or from inside the box, and a span of a long
/// recording is the same render `offset` seconds further in.
pub(crate) fn render_excerpt(
	src: &std::path::Path,
	out: &std::path::Path,
	offset: u32,
	secs: u32,
) -> Result<(), String> {
	let part = out.with_extension("part");
	let mut command = crate::db::tool::niced("ffmpeg");
	command
		.args(["-y", "-nostdin", "-v", "error"])
		// `-ss` before `-i`: a seek, not a decode-and-throw-away.
		.args(["-ss", &offset.to_string(), "-i"])
		.arg(src)
		.args(["-t", &secs.to_string(), "-vn", "-ac", "1", "-ar", "16000"])
		.args(["-c:a", "pcm_s16le", "-f", "wav"])
		.arg(&part);
	let res = crate::db::tool::run(command, crate::db::tool::transcode(Some(secs as f32)));
	match res {
		Ok(o) if o.status.success() => std::fs::rename(&part, out).map_err(|e| e.to_string()),
		Ok(o) => {
			std::fs::remove_file(&part).ok();
			Err(
				String::from_utf8_lossy(&o.stderr)
					.chars()
					.take(300)
					.collect(),
			)
		},
		Err(e) => {
			std::fs::remove_file(&part).ok();
			Err(e)
		},
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The keys a look rides: jpeg always and strictly, the side defaulted
	/// and capped, the poster's `ss=1` for video, a document's first page,
	/// and none for kinds with no picture.
	#[test]
	fn looks_speak_jpeg_and_bound_their_side() {
		use SourceKind::*;
		for kind in [Raster, Raw, Vector, Document] {
			assert_eq!(
				thumb_key(kind, None),
				Some("max=800_2&strict=1&type=image/jpeg".into()),
				"{kind:?} defaults to 800"
			);
		}
		assert_eq!(
			thumb_key(Raster, Some(5000)),
			Some("max=1600_2&strict=1&type=image/jpeg".into()),
			"the cap holds"
		);
		assert_eq!(
			thumb_key(Video, Some(400)),
			Some("max=400_2&ss=1&strict=1&type=image/jpeg".into()),
			"video skips the routinely-black frame 0"
		);
		for kind in [Audio, Unknown] {
			assert_eq!(thumb_key(kind, None), None, "{kind:?} has no picture");
		}
		// Strict is what keeps a webp original from answering for itself
		let key = thumb_key(Raster, None).unwrap().to_version().unwrap();
		assert!(key.strict);
	}
}
