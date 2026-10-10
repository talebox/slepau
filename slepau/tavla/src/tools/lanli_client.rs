//! The plain HTTP helpers the library's tools share to reach kurji's
//! read doors (`/search`, `/about`, `/told`) with the asking user's own
//! cookie — split out of the retired `review_filing` (docs/lanli.md,
//! seam 4: the cards tool never ships, but the parlor still finds and
//! tells the librarian things with the user's own rights).

use serde_json::Value;

use super::http_client;

pub(super) fn get_json(url: &str, cookie: &str) -> Result<Value, String> {
	let res = http_client()
		.get(url)
		.header(reqwest::header::COOKIE, format!("auth={cookie}"))
		// The chain is local and tavla speaks for the user
		// (`common::client_ip`).
		.header("x-real-ip", "127.0.0.1")
		.send()
		.map_err(|e| e.to_string())?;
	read(res)
}

pub(super) fn post_json(url: &str, cookie: &str, body: &Value) -> Result<Value, String> {
	let res = http_client()
		.post(url)
		.header(reqwest::header::COOKIE, format!("auth={cookie}"))
		.header("x-real-ip", "127.0.0.1")
		.json(body)
		.send()
		.map_err(|e| e.to_string())?;
	read(res)
}

pub(super) fn patch_json(url: &str, cookie: &str, body: &Value) -> Result<Value, String> {
	let res = http_client()
		.patch(url)
		.header(reqwest::header::COOKIE, format!("auth={cookie}"))
		.header("x-real-ip", "127.0.0.1")
		.json(body)
		.send()
		.map_err(|e| e.to_string())?;
	read(res)
}

/// A 2xx parses; anything else answers with the service's own sentence.
fn read(res: reqwest::blocking::Response) -> Result<Value, String> {
	let status = res.status();
	let text = res.text().unwrap_or_default();
	if !status.is_success() {
		return Err(if text.is_empty() {
			format!("{status}")
		} else {
			text
		});
	}
	serde_json::from_str(&text).map_err(|e| e.to_string())
}
