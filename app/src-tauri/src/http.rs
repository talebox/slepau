//! The transport shim behind the bridge's `fetch`.
//!
//! The webview holds no cookie and no origin it could talk to: every
//! `/auth/...`, `/chunk/...` request the bundles make comes through here,
//! gets the core's cookie attached, and goes to the configured node. That
//! keeps the promise the plan makes — **all network belongs to the core** —
//! and it means a login form in any bundled SPA logs *the core* in, because
//! we keep the `Set-Cookie` it comes back with.

use std::{sync::Arc, time::Duration};

use base64::{engine::general_purpose::STANDARD, Engine};
use client::secret::TokenStore;
use log::{debug, info};
use serde::{Deserialize, Serialize};

use crate::core::Shell;

/// A request that never answers must not hang the UI
const TIMEOUT: Duration = Duration::from_secs(20);

/// Headers that describe *this* hop, not the answer. The webview rebuilds a
/// `Response` from what we hand back, and a `content-length` that no longer
/// matches (or an encoding we already undid) only confuses it.
const HOP_BY_HOP: [&str; 5] = [
	"content-encoding",
	"content-length",
	"transfer-encoding",
	"connection",
	"keep-alive",
];

#[derive(Deserialize)]
pub struct HttpRequest {
	pub method: String,
	/// A path (`/auth/user`) or an absolute URL on the configured node
	pub url: String,
	#[serde(default)]
	pub headers: Vec<(String, String)>,
	/// A text body: JSON APIs, form posts — everything `fetchE` sends
	#[serde(default)]
	pub body: Option<String>,
	/// A binary body, base64. An upload is a `File`/`Blob` in the webview and
	/// there is no honest way to make that text, so the bridge encodes it
	/// (see `bytes_of` there). Base64 rather than Tauri's raw-body IPC because
	/// this request also carries a method, a url and headers — one shape for
	/// every request beats two.
	#[serde(default)]
	pub body_base64: Option<String>,
}

#[derive(Serialize)]
pub struct HttpReply {
	pub status: u16,
	pub status_text: String,
	pub headers: Vec<(String, String)>,
	pub body: String,
}

pub async fn forward(shell: &Arc<Shell>, req: HttpRequest) -> Result<HttpReply, String> {
	let node = shell
		.node()
		.ok_or("No node configured yet — enter your home address first")?;
	let url = resolve(&node, &req.url)?;
	let method = reqwest::Method::from_bytes(req.method.to_uppercase().as_bytes())
		.map_err(|_| format!("'{}' is not an HTTP method", req.method))?;

	let mut out = shell.http.request(method, &url).timeout(TIMEOUT);
	let mut has_cookie = false;
	for (k, v) in &req.headers {
		if k.eq_ignore_ascii_case("cookie") {
			has_cookie = true;
		}
		out = out.header(k, v);
	}
	// One token, for the one node, presented the way auth sets it
	if !has_cookie {
		if let Some(token) = shell.token().get() {
			out = out.header("cookie", format!("auth={token}"));
		}
	}
	match (req.body, req.body_base64) {
		(_, Some(b64)) => {
			let bytes = STANDARD
				.decode(b64.as_bytes())
				.map_err(|err| format!("That upload didn't survive the trip: {err}"))?;
			debug!("{} carries {} bytes.", req.url, bytes.len());
			out = out.body(bytes);
		},
		(Some(body), None) => out = out.body(body),
		(None, None) => {},
	}

	debug!("Forwarding {} to the node.", req.url);
	let reply = out
		.send()
		.await
		.map_err(|err| format!("Couldn't reach {node}: {}", reason(&err)))?;

	let status = reply.status();
	let mut headers = Vec::new();
	// A login anywhere in the app logs the core in (we capture the Set-Cookie);
	// a logout logs it out (auth=; Max-Age=0). Both come through the bridge's
	// fetch, so any bundled SPA manages the token without a dedicated command.
	let mut minted = None;
	let mut cleared = false;
	for (k, v) in reply.headers() {
		let value = v.to_str().unwrap_or_default().to_owned();
		if k.as_str().eq_ignore_ascii_case("set-cookie") {
			match auth_cookie(&value) {
				CookieAction::Set(token) => minted = Some(token),
				CookieAction::Clear => cleared = true,
				CookieAction::None => {},
			}
		}
		if HOP_BY_HOP.contains(&k.as_str()) {
			continue;
		}
		headers.push((k.as_str().to_owned(), value));
	}
	let body = reply
		.text()
		.await
		.map_err(|err| format!("Couldn't read {node}'s answer: {}", reason(&err)))?;

	if let Some(token) = minted {
		info!("The node handed us a token; the core is signed in.");
		if let Err(err) = shell.token().set(&token) {
			// Worth saying out loud: the session works until the app closes
			info!("Couldn't save the token ({err}); it lives in memory only.");
		}
		if let Some(handle) = shell.handle() {
			handle.set_token(Some(token));
		}
	} else if cleared {
		info!("The node cleared the token; the core is signed out.");
		shell.token().clear().ok();
		if let Some(handle) = shell.handle() {
			handle.set_token(None);
		}
	}

	Ok(HttpReply {
		status: status.as_u16(),
		status_text: status.canonical_reason().unwrap_or("").to_owned(),
		headers,
		body,
	})
}

/// Paths resolve against the node; an absolute URL is only allowed if it
/// *is* the node. The webview doesn't get to pick who we talk to.
fn resolve(node: &str, url: &str) -> Result<String, String> {
	if url.starts_with('/') {
		return Ok(format!("{node}{url}"));
	}
	if let Some(rest) = url.strip_prefix(node) {
		return Ok(format!(
			"{node}{}",
			if rest.is_empty() { "/" } else { rest }
		));
	}
	// `tauri://localhost/auth/user` — the webview's own origin, which the
	// bundles produce when they resolve a relative URL
	if let Some((_, rest)) = url.split_once("://") {
		if let Some((host, path)) = rest.split_once('/') {
			if host == "localhost" || host.starts_with("localhost:") {
				return Ok(format!("{node}/{path}"));
			}
		}
	}
	Err(format!("'{url}' isn't on {node}"))
}

/// What a `Set-Cookie: auth=…` line tells us to do with the token
enum CookieAction {
	/// `auth=<value>` — store this token
	Set(String),
	/// `auth=; Max-Age=0` (or `Expires` in the past) — forget the token
	Clear,
	/// Not an `auth` cookie at all
	None,
}

/// `auth=<token>` out of one Set-Cookie line, the way `auth` sets it on
/// login (`auth=v4.local.…; …`) and clears it on logout
/// (`auth=; Max-Age=0; …`).
fn auth_cookie(line: &str) -> CookieAction {
	let Some(rest) = line.trim().strip_prefix("auth=") else {
		return CookieAction::None;
	};
	let value = rest.split(';').next().unwrap_or_default().trim();
	if value.is_empty() {
		CookieAction::Clear
	} else {
		CookieAction::Set(value.to_owned())
	}
}

/// Human-readable, because this ends up in front of a member
fn reason(err: &reqwest::Error) -> String {
	if err.is_timeout() {
		return "it didn't answer in time".into();
	}
	if err.is_connect() {
		return "nothing answered".into();
	}
	err.to_string()
}

#[cfg(test)]
mod tests {
	use super::*;

	const NODE: &str = "https://talebox.example";

	#[test]
	fn paths_resolve_against_the_node() {
		assert_eq!(
			resolve(NODE, "/auth/user").unwrap(),
			"https://talebox.example/auth/user"
		);
		assert_eq!(
			resolve(NODE, "https://talebox.example/chunk/chunks").unwrap(),
			"https://talebox.example/chunk/chunks"
		);
		assert_eq!(resolve(NODE, NODE).unwrap(), "https://talebox.example/");
		// The webview's own origin, which is where a relative URL ends up
		assert_eq!(
			resolve(NODE, "tauri://localhost/auth/user").unwrap(),
			"https://talebox.example/auth/user"
		);
		// Anywhere else is not ours to fetch
		assert!(resolve(NODE, "https://example.invalid/steal").is_err());
	}

	#[test]
	fn the_auth_cookie_is_read_the_way_auth_sets_it() {
		assert!(matches!(
			auth_cookie("auth=v4.local.tok; Path=/; HttpOnly; SameSite=Lax"),
			CookieAction::Set(t) if t == "v4.local.tok"
		));
		assert!(matches!(auth_cookie("other=1; Path=/"), CookieAction::None));
		// auth's logout: `auth=; Max-Age=0; HttpOnly; …`
		assert!(matches!(
			auth_cookie(
				"auth=; Domain=chunk.localhost; Path=/; SameSite=Strict; Max-Age=0; HttpOnly"
			),
			CookieAction::Clear
		));
	}
}
