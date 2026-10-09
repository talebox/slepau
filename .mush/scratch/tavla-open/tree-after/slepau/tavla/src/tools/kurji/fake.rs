//! **A kurji in miniature**, on a loopback port, for the two makers' tests.
//!
//! It keeps what it is sent — a POST with a token behind it and bytes in it —
//! and answers an id, and it *remembers* what it was told ([`Seen`]): half of
//! what a maker's test has to hold is what the maker *sent* — the name a
//! download wears, the moment nothing in the bytes could tell, the token the
//! record belongs to, the bytes themselves. It is a fake and not a mock: a body
//! nobody sent is still a refusal, and the id it answers is the id the caller
//! must hand on.
//!
//! The port is the OS's to pick (`127.0.0.1:0`) — the machine is shared, and a
//! test that names a port is a test that fights its neighbours.

use std::sync::mpsc::{Receiver, Sender, channel};

use axum::{
	Router,
	body::Bytes,
	extract::State,
	http::{HeaderMap, StatusCode},
	response::IntoResponse,
	routing::post,
};
use tokio::net::TcpListener;

/// The id every miniature answers with: a u64 proquint, the shape a media id
/// has (`crate::claims`'s own cells spell them the same way).
pub(crate) const ID: &str = "hobab_dabab_kizuz_bogab";

/// One POST, as the box read it.
#[derive(Debug)]
pub(crate) struct Seen {
	/// The `Content-Disposition` filename, unquoted, or `None` if the POST
	/// carried no name at all.
	pub name: Option<String>,
	/// The `x-taken` moment, in seconds since the epoch.
	pub taken: Option<i64>,
	pub cookie: Option<String>,
	pub body: Bytes,
}

/// A kurji on a loopback port, and the POSTs it has answered.
pub(crate) struct Kurji {
	/// The base url to hand a `ToolContext`.
	pub base: String,
	seen: Receiver<Seen>,
}

impl Kurji {
	/// What the last POST carried. Blocks until one lands — by the time the
	/// caller's `keep` has returned, it already has.
	pub fn last(&self) -> Seen { self.seen.recv().expect("the box answered a POST") }
}

/// Start one, and hand back where it is.
pub(crate) fn a_kurji() -> Kurji {
	let (addr_tx, addr_rx) = channel();
	let (seen_tx, seen_rx) = channel();
	std::thread::spawn(move || {
		let rt = tokio::runtime::Builder::new_current_thread()
			.enable_all()
			.build()
			.unwrap();
		rt.block_on(async move {
			let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
			addr_tx.send(listener.local_addr().unwrap()).unwrap();
			let app = Router::new()
				.route("/kurji", post(keeps))
				.with_state(seen_tx);
			axum::serve(listener, app).await.unwrap();
		});
	});
	Kurji {
		base: format!("http://{}", addr_rx.recv().unwrap()),
		seen: seen_rx,
	}
}

/// The box's half: write down what arrived, refuse a body nobody sent, answer
/// the id the caller must be told.
async fn keeps(
	State(seen): State<Sender<Seen>>,
	headers: HeaderMap,
	body: Bytes,
) -> impl IntoResponse {
	let field = |key: &str| {
		headers
			.get(key)
			.and_then(|v| v.to_str().ok())
			.map(str::to_string)
	};
	let name = field("content-disposition").and_then(|v| {
		v.strip_prefix("attachment; filename=\"")
			.and_then(|v| v.strip_suffix('"'))
			.map(str::to_string)
	});
	let _ = seen.send(Seen {
		name,
		taken: field("x-taken").and_then(|v| v.parse().ok()),
		cookie: field("cookie"),
		body: body.clone(),
	});
	if body.is_empty() {
		return (
			StatusCode::BAD_REQUEST,
			r#"{"error":"no bytes"}"#.to_string(),
		);
	}
	(StatusCode::OK, format!(r#"{{"id":"{ID}"}}"#))
}
