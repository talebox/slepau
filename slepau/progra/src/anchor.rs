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
//!    honest cost of v1 — one extra copy across loopback.
//! 4. `POST /claims/progra` — the reference registry, under our own
//!    service token: this repo references that record, so GC keeps the
//!    bytes even if the owner tidies their attic. A new bundle restates
//!    the set and the old record's claim releases with it.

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
	/// record and answers the media id holding them.
	pub async fn keep(
		&self,
		token: &str,
		filename: &str,
		bytes: &[u8],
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

		// 2. blobs — only what's missing crosses
		if missing {
			let m = multipart(b3_hex, filename, bytes);
			let reply: serde_json::Value =
				as_user(self.client.post(format!("{base}/ingest/blobs")), token)
					.header(reqwest::header::CONTENT_TYPE, m.content_type)
					.body(m.body)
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
		// the record the ingest birthed and names it — tier untouched.
		let record: serde_json::Value =
			as_user(self.client.post(format!("{base}/kurji")), token)
				.header(
					reqwest::header::CONTENT_DISPOSITION,
					format!("attachment; filename=\"{filename}\""),
				)
				.body(bytes.to_vec())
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

struct Multipart {
	content_type: String,
	body: Vec<u8>,
}

/// One part, framed the way the blobs door reads it: the part's name is
/// the blake3, the filename rides along for the record's name. Hand-rolled
/// like the client core's (`client::batch::multipart`).
fn multipart(b3_hex: &str, filename: &str, bytes: &[u8]) -> Multipart {
	let boundary = format!("progra-{:032x}", rand::random::<u128>());
	let mut body = Vec::with_capacity(bytes.len() + 256);
	body.extend_from_slice(
		format!(
			"--{boundary}\r\ncontent-disposition: form-data; name=\"{b3_hex}\"; \
			 filename=\"{filename}\"\r\ncontent-type: application/octet-stream\r\n\r\n"
		)
		.as_bytes(),
	);
	body.extend_from_slice(bytes);
	body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
	Multipart {
		content_type: format!("multipart/form-data; boundary={boundary}"),
		body,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_part_is_named_by_hash_and_carries_the_filename() {
		let m = multipart(&"a".repeat(64), "repo.bundle", b"BYTES");
		let text = String::from_utf8_lossy(&m.body);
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
}
