//! **The door a pair code points at** — `/pair?r=<root>&a=<address>`.
//!
//! The keeper's family page (`web/apps/auth/Federation.svelte`, the
//! super's) draws a code of the link `web/common/utils/pair.js` builds: the
//! family's root public key and one address per repeated `a`. Most people
//! will not read it with the app's own scanner (a sibling wave's, #207) —
//! they will point a phone's stock camera at the square, and the camera opens
//! whatever URL it read. So that URL has to answer.
//!
//! This page answers it, and it is **public and JavaScript-free on
//! purpose**: the device that scanned has no account, no app and no
//! session, so a page that needed a script to say who the family is would
//! say nothing to the one device that needs to hear it. It shows what the
//! link already carried — the family's root key, the box's addresses, the
//! link itself — and says what to do with it. Nothing here is a secret: the
//! root key and a box's `at` are already in the record every box hands out
//! (`GET /auth/fed/doc` on the front door, auth's own path being `/fed/doc`)
//! and in the directory (`GET /f/<key>`). The invite secret, the family key
//! and a password are not here and never were.
//!
//! | request | answer |
//! |---|---|
//! | `GET /pair?r=<64 hex>[&a=<address>…]` | the page |
//! | no `r`, or a non-hex one | `400`, [`common::federation::KEY_SENTENCE`] |
//!
//! The shape is `pair.js`'s and this module reads it, never rebuilds it:
//! `r` is the root key, `a` repeats one address each, percent-encoded as any
//! query value. The addresses a link omitted are filled in from the record's
//! own entry for this box — the link `pair.js` makes with no address falls
//! back to the page's origin, so there may be nothing to read. The string to
//! copy is the request's own path and query (byte for byte what the code
//! encoded), under the host it was dialed on and the scheme `https` the app
//! parses — `x-forwarded-proto` when a door in front stamped one.

use std::sync::Arc;

use axum::{
	Router,
	extract::Query,
	http::{HeaderMap, StatusCode, Uri, header},
	response::{IntoResponse, Response},
	routing::get,
};

use crate::web::routing;

/// Mounted by [`crate::web::routes`] above the dist fallback, at
/// [`routing::PAIR`]. The doc in force is read per request — it is swapped
/// under the door when a new record lands — from the wire's node when there
/// is one, the blob plane's otherwise, exactly as [`crate::web::serve`] does.
pub fn routes(
	node: Option<Arc<crate::fed::Node>>,
	blob: Option<Arc<crate::blob::Plane>>,
) -> Router {
	Router::new().route(
		routing::PAIR,
		get(
			move |Query(query): Query<Vec<(String, String)>>, uri: Uri, headers: HeaderMap| {
				let node = node.clone();
				let blob = blob.clone();
				async move {
					// The doc in force is swapped under the door when a new
					// record lands, so it is read per request, from the wire's
					// node when there is one and the blob plane's otherwise —
					// exactly as `web::serve` does.
					let doc = node
						.as_deref()
						.and_then(|n| n.doc())
						.or_else(|| blob.as_deref().and_then(|p| p.doc()));
					let me = node
						.as_deref()
						.and_then(|n| n.me())
						.or_else(|| blob.as_deref().map(|p| p.me()).filter(|m| !m.is_empty()));
					land(query, &uri, &headers, doc.as_deref(), me.as_deref()).await
				}
			},
		),
	)
}

/// The page, or the refusal. `r` must be a root key before anything is
/// rendered; a link that names no address borrows the record's own entry for
/// this box (`doc`/`me`), which is where the keeper's page read them from.
async fn land(
	query: Vec<(String, String)>,
	uri: &Uri,
	headers: &HeaderMap,
	doc: Option<&common::federation::Doc>,
	me: Option<&str>,
) -> Response {
	let root = query
		.iter()
		.rev()
		.find(|(k, _)| k == "r")
		.map(|(_, v)| v.as_str())
		.unwrap_or_default();
	if !is_root_key(root) {
		return refusal();
	}
	let mut addrs: Vec<String> = query
		.iter()
		.filter(|(k, _)| k == "a")
		.map(|(_, v)| v.trim().to_owned())
		.filter(|v| !v.is_empty())
		.collect();
	if addrs.is_empty() {
		addrs = doc
			.zip(me)
			.and_then(|(doc, me)| doc.node(me))
			.map(|entry| entry.at.clone())
			.unwrap_or_default();
	}
	(
		[(header::CONTENT_TYPE, "text/html; charset=utf-8")],
		render(root, &addrs, &link_of(uri, headers)),
	)
		.into_response()
}

/// 64 lowercase hex and nothing else — the spelling `pair.js` writes and
/// `SignedDoc::verify` reads. Case is not folded for the same reason the
/// directory's lookup key is not: two spellings of one family would be two.
fn is_root_key(text: &str) -> bool {
	text.len() == 64
		&& text
			.bytes()
			.all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The record's own sentence about what a key is, and nothing else: a bare
/// 404 tells a camera nothing, and this request is one a stranger may make.
fn refusal() -> Response {
	(
		StatusCode::BAD_REQUEST,
		[(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
		format!("{}\n", common::federation::KEY_SENTENCE),
	)
		.into_response()
}

/// The link the code carried: the request's own path and query, under the
/// host it was dialed on. The scheme is what the request arrived with when a
/// door in front says so (nginx stamps `X-Forwarded-Proto`), the contract's
/// `https` otherwise — the app parses `https`, and that is what the code
/// encoded.
fn link_of(uri: &Uri, headers: &HeaderMap) -> String {
	let scheme = headers
		.get("x-forwarded-proto")
		.and_then(|v| v.to_str().ok())
		.and_then(|v| v.split(',').next())
		.map(str::trim)
		.filter(|v| !v.is_empty())
		.unwrap_or("https");
	let host = headers
		.get(header::HOST)
		.and_then(|v| v.to_str().ok())
		.unwrap_or_default();
	let path = uri.path_and_query().map(|v| v.as_str()).unwrap_or("/pair");
	format!("{scheme}://{host}{path}")
}

/// The page itself. No script, no image, no fetch: a device that scanned
/// with its camera has none of those to offer and this has to read anyway.
/// There is deliberately no "open the app" button — the app registers no
/// `talebox://` scheme today, and a button that can't work is worse than the
/// sentence telling a person to open the app and paste.
fn render(root: &str, addrs: &[String], link: &str) -> String {
	let addresses = if addrs.is_empty() {
		"<p>This link names no address. Open the app on the box's own \
		 network, or ask the keeper for one.</p>"
			.to_owned()
	} else {
		let mut list = String::from("<ul>");
		for addr in addrs {
			list.push_str(&format!("<li><code>{}</code></li>", escape(addr)));
		}
		list.push_str("</ul>");
		list
	};
	format!(
		"<!doctype html>\n\
		 <html lang=\"en\">\n\
		 <head>\n\
		 <meta charset=\"utf-8\">\n\
		 <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
		 <meta name=\"robots\" content=\"noindex\">\n\
		 <title>Pair a device — Talebox</title>\n\
		 <style>\n\
		 :root {{ color-scheme: light dark; }}\n\
		 body {{ margin: 0; font: 16px/1.55 system-ui, sans-serif; }}\n\
		 main {{ max-width: 34rem; margin: 0 auto; padding: 1.5rem; }}\n\
		 h1 {{ font-size: 1.4rem; }}\n\
		 h2 {{ font-size: 1rem; margin: 1.2rem 0 .3rem; }}\n\
		 code, textarea {{ font-family: ui-monospace, SFMono-Regular, monospace; }}\n\
		 code {{ word-break: break-all; }}\n\
		 code.key {{ display: block; padding: .5rem; font-size: .85rem; \
		 background: rgba(127, 127, 127, .14); border-radius: 6px; }}\n\
		 ul {{ padding-left: 1.2rem; }}\n\
		 textarea {{ width: 100%; box-sizing: border-box; font-size: .8rem; }}\n\
		 </style>\n\
		 </head>\n\
		 <body>\n\
		 <main>\n\
		 <h1>Pair a device</h1>\n\
		 <p>You scanned the family's pair code. It carries the family's \
		 <b>root key</b> and a box to dial — reach, not a secret. Joining \
		 still needs an account: a new person needs an invite from the \
		 family, someone already here their password.</p>\n\
		 <h2>Family root key</h2>\n\
		 <code class=\"key\">{key}</code>\n\
		 <h2>This box's addresses</h2>\n\
		 {addresses}\n\
		 <h2>What to do next</h2>\n\
		 <p>Open the Talebox app and paste the string below on its first \
		 screen. The code is the same string, so scanning it there works \
		 too.</p>\n\
		 <h2>The string to copy</h2>\n\
		 <textarea readonly rows=\"3\">{link}</textarea>\n\
		 </main>\n\
		 </body>\n\
		 </html>\n",
		key = escape(root),
		addresses = addresses,
		link = escape(link),
	)
}

/// The characters that can change the markup this page is.
///
/// `&` is deliberately not among them: this page's whole point is that the
/// string it hands a person is the link **byte for byte** — the same bytes
/// the code encoded — and a bare `&` in HTML text opens no tag. A character
/// reference only ever decodes into *text* (`&lt;` renders a less-than
/// sign, never a tag), so leaving it alone is exact and still safe. `<`, `>`,
/// `"` and `'` do change the parse, so a hostile query cannot smuggle markup
/// or break out of the textarea with them.
fn escape(text: &str) -> String {
	let mut out = String::with_capacity(text.len());
	for c in text.chars() {
		match c {
			'<' => out.push_str("&lt;"),
			'>' => out.push_str("&gt;"),
			'"' => out.push_str("&quot;"),
			'\'' => out.push_str("&#39;"),
			_ => out.push(c),
		}
	}
	out
}

#[cfg(test)]
mod tests {
	use axum::{
		body::Body,
		http::{Request, StatusCode, header},
	};
	use tower::ServiceExt;

	use super::*;

	const ROOT: &str = "ab";

	fn root() -> String { ROOT.repeat(32) }

	async fn answer(res: Response) -> (StatusCode, String, String) {
		let status = res.status();
		let ctype = res
			.headers()
			.get(header::CONTENT_TYPE)
			.and_then(|v| v.to_str().ok())
			.unwrap_or_default()
			.to_owned();
		let bytes = axum::body::to_bytes(res.into_body(), 1 << 20)
			.await
			.unwrap();
		(status, ctype, String::from_utf8_lossy(&bytes).into_owned())
	}

	async fn get(path: &str) -> (StatusCode, String, String) {
		let res = routes(None, None)
			.oneshot(
				Request::builder()
					.uri(path)
					.header(header::HOST, "talebox.example")
					.body(Body::empty())
					.unwrap(),
			)
			.await
			.unwrap();
		answer(res).await
	}

	/// **The good case is the page, and the page carries the link's exact
	/// string** — the same bytes the QR encodes (`pair.js`'s output), so a
	/// camera that scanned the square lands on the road it read.
	#[tokio::test]
	async fn a_pair_link_lands_on_the_page_it_encoded_with_the_same_string() {
		let root = root();
		let at = "http://192.168.1.10:4000";
		let link =
			format!("https://talebox.example/pair?r={root}&a=http%3A%2F%2F192.168.1.10%3A4000");
		let (status, ctype, body) = get(&format!(
			"/pair?r={root}&a=http%3A%2F%2F192.168.1.10%3A4000"
		))
		.await;
		assert_eq!(status, StatusCode::OK);
		assert_eq!(ctype, "text/html; charset=utf-8");
		// The link's exact string, under the host it was dialed on.
		assert!(body.contains(&link), "the page must carry {link}");
		// The root key, and the address decoded out of the query.
		assert!(body.contains(&root));
		assert!(body.contains(at));
		// No script: the device that scanned has no app and no session.
		assert!(!body.contains("<script"));
	}

	/// **No `r`, or a `r` that is not a key, is the record's own refusal** —
	/// never a bare 404 with no sentence.
	#[tokio::test]
	async fn a_link_without_a_root_key_is_refused_in_the_records_own_words() {
		for path in [
			"/pair",
			"/pair?r=",
			"/pair?r=nothex",
			&format!("/pair?r={}", "AB".repeat(32)),
		] {
			let (status, _ctype, body) = get(path).await;
			assert_eq!(status, StatusCode::BAD_REQUEST, "{path}");
			assert!(
				body.contains(common::federation::KEY_SENTENCE),
				"{path} must answer with the record's sentence"
			);
		}
	}

	/// A link that names no address still answers, and says so rather than
	/// printing an empty list.
	#[tokio::test]
	async fn a_link_with_no_address_answers_and_says_there_is_none() {
		let (status, _ctype, body) = get(&format!("/pair?r={}", root())).await;
		assert_eq!(status, StatusCode::OK);
		assert!(body.contains("names no address"));
	}

	/// A link with no address borrows the record's own entry for this box —
	/// the same addresses the keeper's page read from the record to build the
	/// link in the first place.
	#[tokio::test]
	async fn a_link_with_no_address_borrows_the_records_own() {
		let me = common::federation::Doc::node_name(&[1u8; 32]);
		let doc = common::federation::Doc::bootstrap_at(&me, [1u8; 32], "north", vec![
			"http://192.168.1.10:4000".into(),
		]);
		let uri: Uri = format!("/pair?r={}", root()).parse().unwrap();
		let res = land(
			vec![("r".into(), root())],
			&uri,
			&HeaderMap::new(),
			Some(&doc),
			Some(&me),
		)
		.await;
		let (status, _ctype, body) = answer(res).await;
		assert_eq!(status, StatusCode::OK);
		assert!(body.contains("http://192.168.1.10:4000"));
	}

	/// **Nothing on it is a secret.** The page carries the root key and the
	/// addresses — both already public in the record (`GET /auth/fed/doc`)
	/// and in the directory — and no other key-shaped string: every 64-hex
	/// run in the bytes is the root the link named.
	#[tokio::test]
	async fn nothing_on_the_page_is_a_secret() {
		let root = root();
		let (_, _, body) = get(&format!(
			"/pair?r={root}&a=http%3A%2F%2F192.168.1.10%3A4000"
		))
		.await;
		let bytes = body.as_bytes();
		let mut keys: Vec<String> = Vec::new();
		for i in 0..bytes.len().saturating_sub(63) {
			let window = &bytes[i..i + 64];
			if window
				.iter()
				.all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
			{
				keys.push(String::from_utf8_lossy(window).into_owned());
			}
		}
		assert!(!keys.is_empty(), "the page should carry the root key");
		assert!(
			keys.iter().all(|k| k == &root),
			"the page carries key material that is not the root the link named: {keys:?}"
		);
	}

	/// The query is a stranger's; it can't become markup.
	#[tokio::test]
	async fn a_hostile_address_is_escaped_not_injected() {
		let (status, _ctype, body) = get(&format!(
			"/pair?r={}&a=%3Cscript%3Ealert(1)%3C%2Fscript%3E",
			root()
		))
		.await;
		assert_eq!(status, StatusCode::OK);
		assert!(!body.contains("<script>alert(1)</script>"));
		assert!(body.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
	}

	/// **The front door itself answers it, not just this router.** The route is
	/// merged above the dist fallback (`crate::web::routes`); without that a
	/// phone's camera gets the fallback's 404, which is the bug this page
	/// exists to end.
	#[tokio::test]
	async fn the_front_door_itself_answers_pair() {
		let res = crate::web::routes(crate::web::Dist::Dir("web/dist".into()), None, None)
			.oneshot(
				Request::builder()
					.uri(format!("/pair?r={}", root()))
					.header(header::HOST, "talebox.example")
					.body(Body::empty())
					.unwrap(),
			)
			.await
			.unwrap();
		let (status, _ctype, body) = answer(res).await;
		assert_eq!(status, StatusCode::OK);
		assert!(body.contains("Pair a device"));
	}

	/// The root key is validated before anything renders, so the refusal
	/// carries no key material at all.
	#[test]
	fn a_key_is_64_lowercase_hex_and_nothing_else() {
		assert!(is_root_key(&root()));
		assert!(!is_root_key(&"A".repeat(64)));
		assert!(!is_root_key(&"a".repeat(63)));
		assert!(!is_root_key("ed25519:"));
	}
}
