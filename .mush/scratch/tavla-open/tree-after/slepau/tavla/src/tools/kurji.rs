//! **What the box made, kept where the household keeps things** — one door, two
//! makers.
//!
//! A picture (`gen_image`) and a chart (`gen_chart`) are both things tavla
//! *rendered*, and neither belongs in tavla's data dir: kurji is the household's
//! library, where a file is a **record** — an id, a date, a name, renders at
//! every rung, facets, a download — and a conversation references one as
//! `/kurji/<id>`. `crate::claims` is the other half of that: it re-derives every
//! conversation's references off the disk and tells kurji's registry, which is
//! what keeps its GC off these bytes.
//!
//! The POST carries the asking user's own token (`engine::context::ToolContext`),
//! so the record is *theirs*; the name in the `Content-Disposition` is the name
//! the library keeps and a download wears — which is how a chart's `.svg`
//! survives to whoever saves it, and `X-Taken` is the maker's own moment, the
//! one date nothing in a rendered file could tell (`docs/kurji_planner.md`; the
//! viewer's clock reads a *told* instant as the household's, not as UTC).
//!
//! **One reason for the two callers to share this and not a copy each**: a chart
//! used to be the odd one out — rendered into `data_dir()/charts` and served by
//! tavla's own route, so it was a picture in the chat and nothing at all in the
//! library (no record to open in kurji's stage, no date, no backup, and an
//! export button standing in for a download). It is the same bytes, the same
//! door and the same promise as a generated picture, so it is the same function.

use common::{proquint::Quintable, utils::get_secs, vreji};
use reqwest::header::{CONTENT_DISPOSITION, COOKIE};
use serde_json::Value;

use super::http_client;
use crate::engine::context::ToolContext;

/// **A kurji in miniature**, for the two makers' tests — it keeps what it is
/// sent, answers an id, and remembers what it was told, so a maker's own test
/// can hold the name and the moment it sent.
#[cfg(test)]
pub(crate) mod fake;

/// One record kurji made of the bytes.
#[derive(Debug)]
pub struct Kept {
	/// The media id — what the conversation and the chat's stage reference.
	pub id: String,
	/// The url as everything on the box spells it: relative, because every door
	/// routes kurji on the same origin (`/kurji/<id>`).
	pub url: String,
	pub size: u64,
}

/// POST `bytes` to kurji as the asking user's own record, named `name` and dated
/// now. `actor` is what lands in vreji's log (`tavla_image`, `tavla_chart`) — a
/// person reading the log should see *what made it*.
///
/// Every failure is a sentence, never a silent nothing: the caller decides what
/// its own surface does about it (a picture reports it per image in its result,
/// a chart falls back to the route it used to have).
pub fn keep(
	ctx: &ToolContext,
	bytes: &[u8],
	name: &str,
	actor: &str,
) -> Result<Kept, String> {
	let Some(base) = ctx.kurji_url.as_deref() else {
		return Err(
			"No kurji on this box — a made thing needs a media record to live in.".into(),
		);
	};
	let Some(cookie) = ctx.auth_cookie.as_deref() else {
		return Err("No token to keep it with.".into());
	};
	let res = http_client()
		.post(format!("{}/kurji", base.trim_end_matches('/')))
		.header(COOKIE, format!("auth={cookie}"))
		.header(
			CONTENT_DISPOSITION,
			format!("attachment; filename=\"{name}\""),
		)
		// The maker knows the moment; nothing in the bytes or the name could
		// tell it (`kurji::ends::media_post`).
		.header("x-taken", get_secs().to_string())
		// The chain is local and tavla speaks for itself (`common::client_ip`).
		.header("x-real-ip", "127.0.0.1")
		.body(bytes.to_vec())
		.send()
		.and_then(|r| r.error_for_status());
	let media: Value = match res {
		Ok(r) => r.json().unwrap_or_default(),
		Err(e) => return Err(format!("Couldn't save it: {e}")),
	};
	let Some(id) = media.get("id").and_then(|v| v.as_str()).map(String::from) else {
		return Err("Media answered without an id.".into());
	};
	let size = bytes.len() as u64;
	if let (Some(ip), Ok(id_u64)) = (ctx.ip, u64::from_quint(&id)) {
		vreji::log_actor_id_bytes(actor, ip, &ctx.user, id_u64, size);
	}
	Ok(Kept {
		url: format!("/kurji/{id}"),
		id,
		size,
	})
}

#[cfg(test)]
mod tests {
	use super::{fake, *};

	fn ctx(base: &str) -> ToolContext {
		ToolContext {
			kurji_url: Some(base.to_string()),
			auth_cookie: Some("test-token".into()),
			..Default::default()
		}
	}

	/// **What a maker sends is what the library keeps** — the name a download
	/// wears, the bytes, the token the record belongs to, and, as `X-Taken`, the
	/// moment the maker knew and nothing in a rendered file could tell.
	#[test]
	fn what_the_box_made_is_a_record_with_a_name_and_a_date() {
		let kor = fake::a_kurji();
		let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>";
		let kept = keep(&ctx(&kor.base), svg, "tavla_chart_lipug.svg", "tavla_chart")
			.expect("kurji keeps it");
		assert_eq!(kept.id, fake::ID);
		assert_eq!(
			kept.url,
			format!("/kurji/{}", fake::ID),
			"the conversation references the record"
		);
		assert_eq!(kept.size, svg.len() as u64, "the size is the bytes' own");

		let seen = kor.last();
		assert_eq!(
			seen.name.as_deref(),
			Some("tavla_chart_lipug.svg"),
			"the uploader's name is the download's"
		);
		assert_eq!(
			seen.cookie.as_deref(),
			Some("auth=test-token"),
			"the record is the asking user's"
		);
		assert_eq!(
			seen.body.as_ref(),
			svg,
			"…and it holds the bytes we rendered"
		);
		let taken = seen.taken.expect("a made thing is dated");
		assert!(
			(1_600_000_000..=get_secs() as i64).contains(&taken),
			"by the maker's own moment, not by a file's: {taken}"
		);
	}

	/// **No box, no record — said, not swallowed.** A chart falls back to
	/// tavla's own route and a picture reports it per image, but neither may
	/// pretend the bytes are in the library.
	#[test]
	fn a_box_without_kurji_or_a_token_says_so() {
		let why = keep(&ToolContext::default(), b"x", "c.svg", "tavla_chart").unwrap_err();
		assert!(why.contains("kurji"), "{why}");
		let no_token = ToolContext {
			kurji_url: Some("http://127.0.0.1:1".into()),
			..Default::default()
		};
		let why = keep(&no_token, b"x", "c.svg", "tavla_chart").unwrap_err();
		assert!(why.contains("token"), "{why}");
		// A body nobody sent is the box's refusal, not ours: it comes back as a
		// sentence, with the box's own words in it.
		let kor = fake::a_kurji();
		let why = keep(&ctx(&kor.base), b"", "c.svg", "tavla_chart").unwrap_err();
		assert!(why.contains("Couldn't save it"), "{why}");
	}

	/// The reference and the registry are one story: the url a conversation
	/// writes is the id `crate::claims` re-derives off the markdown
	/// (`/kurji/<id>`), so the bytes cannot be collected while it mentions them.
	#[test]
	fn the_url_is_the_shape_the_reference_registry_scans_for() {
		let kor = fake::a_kurji();
		let kept = keep(
			&ctx(&kor.base),
			b"<svg/>",
			"tavla_chart_lipug.svg",
			"tavla_chart",
		)
		.unwrap();
		// What a maker writes into her words…
		let refs = crate::claims::refs_in(&format!("![a chart]({})", kept.url));
		// …is the reference the reconciler keeps alive.
		assert!(refs.contains(fake::ID), "{refs:?}");
	}
}
