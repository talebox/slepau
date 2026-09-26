//! The bundle's trip into kurji — progra is the ingest wire's second
//! customer (`docs/anchor.md`, the birth semantic, settled):
//!
//! 1. `POST /ingest/have` — is this bundle's blake3 already anchored?
//! 2. `POST /ingest/blobs` — if not, land it. The door births a `kept`
//!    record owned by the pushing user (their attic: invisible,
//!    unpublishable) — that's the semantic, and we ride it, so both calls
//!    carry the *user's* forwarded token.
//! 3. `POST /kurji` with the same bytes — the dedup echo. The ingest doors
//!    answer in hashes, the claims door speaks media ids; kurji's own
//!    dedup (`by_hash`) is the one door that translates: identical content
//!    finds the existing record and answers with it, tier untouched. The
//!    honest cost of v1 — the bytes cross loopback twice; in RAM they are
//!    one refcounted buffer end to end.
//! 4. `POST /claims/progra` — the reference registry, under our own
//!    service token: this repo references that record, so GC keeps the
//!    bytes even if the owner tidies their attic. A new bundle restates
//!    the set and the old record's claim releases with it.

use std::convert::Infallible;

use axum::body::Bytes;
use common::conf::Conf;

use crate::serve::SERVICE;

/// Where kurji listens: `PROGRA_KURJI_URL`, `KURJI_URL`, else
/// `KURJI_SOCKET` dressed as a loopback URL. `None` means bundles have
/// nowhere to live and pushes refuse.
pub fn kurji_url() -> Option<String> {
	Conf::var(SERVICE, "KURJI_URL").or_else(|| {
		Conf::var(SERVICE, "KURJI_SOCKET")
			.map(|v| format!("http://{}", v.replace("0.0.0.0", "127.0.0.1")))
	})
}

/// The anchor's client half: one pooled connection to kurji.
#[derive(Clone)]
pub struct Anchor {
	base: String,
	client: reqwest::Client,
}

/// The user's token, dressed the way kurji's doors read it. The chain is
/// local and progra speaks for itself (`common::client_ip`), hence the
/// `x-real-ip`.
fn as_user(req: reqwest::RequestBuilder, token: &str) -> reqwest::RequestBuilder {
	req
		.header(reqwest::header::COOKIE, format!("auth={token}"))
		.header("x-real-ip", "127.0.0.1")
}

impl Anchor {
	/// `None` when this box has no kurji — the caller says so at boot.
	pub fn from_env() -> Option<Self> {
		Some(Self {
			base: kurji_url()?,
			client: reqwest::Client::new(),
		})
	}

	/// Lands a bundle's bytes in the anchor as the user's own `kept`
	/// record and answers the media id holding them. Takes the `Bytes`
	/// handle itself: both trips below share the one buffer the door
	/// received (refcounts, not copies), so a push holds a bundle in RAM
	/// once.
	pub async fn keep(
		&self,
		token: &str,
		filename: &str,
		bytes: Bytes,
		b3_hex: &str,
	) -> Result<String, String> {
		let base = &self.base;
		// 1. have — the O(1) truth test
		let have: serde_json::Value =
			as_user(self.client.post(format!("{base}/ingest/have")), token)
				.json(&serde_json::json!({ "hashes": [b3_hex] }))
				.send()
				.await
				.map_err(|e| format!("couldn't reach kurji: {e}"))?
				.error_for_status()
				.map_err(|e| format!("kurji said no: {e}"))?
				.json()
				.await
				.map_err(|_| "kurji's answer didn't make sense".to_string())?;
		let missing = have["missing"]
			.as_array()
			.is_some_and(|v| v.iter().any(|h| h == b3_hex));

		// 2. blobs — only what's missing crosses; the frame streams around
		// the one buffer, the bundle is never copied whole again
		if missing {
			let m = multipart(b3_hex, filename);
			let reply: serde_json::Value =
				as_user(self.client.post(format!("{base}/ingest/blobs")), token)
					.header(reqwest::header::CONTENT_TYPE, m.content_type.clone())
					.body(m.body(bytes.clone()))
					.send()
					.await
					.map_err(|e| format!("couldn't reach kurji: {e}"))?
					.error_for_status()
					.map_err(|e| format!("kurji said no: {e}"))?
					.json()
					.await
					.map_err(|_| "kurji's answer didn't make sense".to_string())?;
			let landed = reply["landed"]
				.as_array()
				.is_some_and(|v| v.iter().any(|h| h == b3_hex));
			if !landed {
				let why = reply["refused"][0]["why"]
					.as_str()
					.unwrap_or("no reason given");
				return Err(format!("kurji refused the bundle: {why}"));
			}
		}

		// 3. The dedup echo: same bytes to the upload door, which now finds
		// the record the ingest birthed and names it — tier untouched. The
		// last refcount moves in whole — no copy — and the door's ceiling is
		// the plane's 200M (kurji's `media_post`), the same cap as our own
		// door, so what we admitted lands; the ladder catches what any hop
		// refuses.
		let record: serde_json::Value =
			as_user(self.client.post(format!("{base}/kurji")), token)
				.header(
					reqwest::header::CONTENT_DISPOSITION,
					format!("attachment; filename=\"{filename}\""),
				)
				.body(bytes)
				.send()
				.await
				.map_err(|e| format!("couldn't reach kurji: {e}"))?
				.error_for_status()
				.map_err(|e| format!("kurji said no: {e}"))?
				.json()
				.await
				.map_err(|_| "kurji's answer didn't make sense".to_string())?;
		record["id"]
			.as_str()
			.map(String::from)
			.ok_or_else(|| "kurji answered without an id".to_string())
	}

	/// States what `repo` references — one repo, one record. Restating
	/// with a new record releases the old one's claim.
	pub async fn claim(&self, repo: &str, media_id: &str) -> Result<(), String> {
		let res = self
			.client
			.post(format!("{}/claims/{SERVICE}", self.base))
			.header(
				reqwest::header::AUTHORIZATION,
				format!("Bearer {}", auth::service::mint(SERVICE)),
			)
			.header("x-real-ip", "127.0.0.1")
			.json(&serde_json::json!({ "full": false, "refs": { repo: [media_id] } }))
			.send()
			.await
			.map_err(|e| e.to_string())?;
		if !res.status().is_success() {
			return Err(res.status().to_string());
		}
		Ok(())
	}

	/// The bundle's bytes back out of the anchor, as the user — kurji
	/// answers only for content they own a record of.
	pub async fn fetch(
		&self,
		token: &str,
		b3_hex: &str,
	) -> Result<reqwest::Response, String> {
		let res = as_user(
			self.client.get(format!("{}/blob/{b3_hex}", self.base)),
			token,
		)
		.send()
		.await
		.map_err(|e| format!("couldn't reach kurji: {e}"))?;
		if !res.status().is_success() {
			return Err(format!("kurji answered {}", res.status()));
		}
		Ok(res)
	}
}

/// The multipart frame, split around the payload so the payload is never
/// copied into it.
struct Multipart {
	content_type: String,
	prologue: Vec<u8>,
	epilogue: Vec<u8>,
}

impl Multipart {
	/// The frame and the payload as one streamed body — prologue, the
	/// `Bytes` themselves (a refcount, not a copy), epilogue.
	fn body(self, bytes: Bytes) -> reqwest::Body {
		reqwest::Body::wrap_stream(futures_util::stream::iter([
			Ok::<Bytes, Infallible>(self.prologue.into()),
			Ok(bytes),
			Ok(self.epilogue.into()),
		]))
	}
}

/// One part, framed the way the blobs door reads it: the part's name is
/// the blake3, the filename rides along for the record's name. Hand-rolled
/// like the client core's (`client::batch::multipart`), but in two pieces
/// — the ~300 B of framing are the only bytes built here.
fn multipart(b3_hex: &str, filename: &str) -> Multipart {
	let boundary = format!("progra-{:032x}", rand::random::<u128>());
	Multipart {
		content_type: format!("multipart/form-data; boundary={boundary}"),
		prologue: format!(
			"--{boundary}\r\ncontent-disposition: form-data; name=\"{b3_hex}\"; \
			 filename=\"{filename}\"\r\ncontent-type: application/octet-stream\r\n\r\n"
		)
		.into_bytes(),
		epilogue: format!("\r\n--{boundary}--\r\n").into_bytes(),
	}
}

#[cfg(test)]
mod tests {
	use common::utils::MutexRecover;

	use super::*;

	#[test]
	fn the_part_is_named_by_hash_and_carries_the_filename() {
		let m = multipart(&"a".repeat(64), "repo.bundle");
		let text = format!(
			"{}BYTES{}",
			String::from_utf8_lossy(&m.prologue),
			String::from_utf8_lossy(&m.epilogue)
		);
		assert!(text.contains(&format!("name=\"{}\"", "a".repeat(64))));
		assert!(text.contains("filename=\"repo.bundle\""));
		assert!(text.contains("BYTES"));
		let boundary = m
			.content_type
			.strip_prefix("multipart/form-data; boundary=")
			.unwrap();
		assert!(text.starts_with(&format!("--{boundary}\r\n")));
		assert!(text.ends_with(&format!("\r\n--{boundary}--\r\n")));
	}

	/// The whole trip against a pretend kurji: the blobs frame arrives with
	/// the payload whole inside it, and the echo's body is byte-for-byte
	/// the bundle — identity preserved through the de-copied path.
	#[tokio::test]
	async fn the_frame_and_the_echo_carry_the_bundle_untouched() {
		use std::sync::{Arc, Mutex};

		use axum::{Json, Router, http::HeaderMap, routing::post};

		// Not valid UTF-8, so any string-y handling on the way would corrupt it
		let payload = Bytes::from(
			(0..64 * 1024u32)
				.map(|i| (i % 251) as u8)
				.collect::<Vec<u8>>(),
		);
		let b3_hex = blake3::hash(&payload).to_hex().to_string();

		// What the scripted ingest was shown, spelled where the stub keeps it.
		#[allow(
			clippy::type_complexity,
			reason = "the stub's own seen-so-far shapes, spelled where the stub records them"
		)]
		let blobs_seen: Arc<Mutex<Option<(String, Vec<u8>)>>> = Default::default();
		let echo_seen: Arc<Mutex<Option<Vec<u8>>>> = Default::default();

		let app = Router::new()
			.route("/ingest/have", {
				let hex = b3_hex.clone();
				post(move || async move { Json(serde_json::json!({ "missing": [hex] })) })
			})
			.route("/ingest/blobs", {
				let hex = b3_hex.clone();
				let seen = blobs_seen.clone();
				post(move |headers: HeaderMap, body: Bytes| async move {
					let ct = headers
						.get(axum::http::header::CONTENT_TYPE)
						.and_then(|v| v.to_str().ok())
						.unwrap_or_default()
						.to_string();
					*seen.mlock() = Some((ct, body.to_vec()));
					Json(serde_json::json!({ "landed": [hex] }))
				})
			})
			.route("/kurji", {
				let seen = echo_seen.clone();
				post(move |body: Bytes| async move {
					*seen.mlock() = Some(body.to_vec());
					Json(serde_json::json!({ "id": "vovab_kimuk" }))
				})
			});
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let base = format!("http://{}", listener.local_addr().unwrap());
		tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

		let anchor = Anchor {
			base,
			client: reqwest::Client::new(),
		};
		let id = anchor
			.keep("a-token", "repo.bundle", payload.clone(), &b3_hex)
			.await
			.expect("keep lands");
		assert_eq!(id, "vovab_kimuk");

		let (content_type, blobs_body) = blobs_seen
			.mlock()
			.take()
			.expect("the blobs door was knocked");
		let boundary = content_type
			.strip_prefix("multipart/form-data; boundary=")
			.expect("multipart content-type");
		// The frame is intact around the payload: part headers up to the
		// blank line, the bytes whole, then the closing boundary.
		let head_end = blobs_body
			.windows(4)
			.position(|w| w == b"\r\n\r\n")
			.expect("part headers end")
			+ 4;
		let tail = format!("\r\n--{boundary}--\r\n").into_bytes();
		assert!(blobs_body.starts_with(format!("--{boundary}\r\n").as_bytes()));
		assert!(blobs_body.ends_with(&tail));
		assert_eq!(
			&blobs_body[head_end..blobs_body.len() - tail.len()],
			&payload[..],
			"the payload crossed whole inside the frame"
		);

		let echoed = echo_seen.mlock().take().expect("the echo crossed");
		assert_eq!(
			&echoed[..],
			&payload[..],
			"the echo's body is the bundle, byte for byte"
		);
	}
}
