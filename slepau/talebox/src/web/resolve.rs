//! **The one decision that takes a socket.** A universal link this box
//! answers names an id and no slepau: `/x/{id}` is the whole scheme, and
//! which service minted the id is written nowhere the door can read. So
//! the door asks — each kind's public face in turn, with the caller's own
//! headers — and the first face that answers is the answer.
//!
//! The face and the page are the same request on purpose. A separate
//! existence probe would cost every hit a second round trip and a second
//! log line (chunk records a page read and kurji the bytes it moved, and a
//! HEAD runs both handlers), and would have to re-derive each service's
//! access rule to stay honest. Asking for the page *is* the probe: the
//! cookie rides along, so what the caller may see is decided by the
//! service that owns the answer, and a miss is one cheap 4xx on loopback.

use std::{future::Future, pin::Pin};

use axum::{
	http::{Method, StatusCode},
	response::{IntoResponse, Response},
};

use super::{
	Route,
	door::{routing, table},
};

/// One slepau a local universal link can belong to.
pub(super) struct Kind {
	// Read by `web/tests.rs`'s kinds test; the dev lib check compiles no tests.
	#[allow(dead_code)]
	pub(super) service: &'static str,
	/// The door path that renders one of its ids — the public face, in the
	/// shape a browser dials. It goes through [`table`] like any other
	/// request, so the prefix the service is mounted under is stripped by
	/// the one rule that strips it and not by a second copy here.
	pub(super) face: fn(&str) -> String,
}

/// The kinds, in the order they are asked. chunk first: it is where every
/// local `/x/` went before there was a second kind, and its ids are the
/// ones humans paste.
pub(super) static KINDS: &[Kind] = &[
	// The guest face — `[front].x_local`, the one public resolver a replica
	// can answer from while the owner is down.
	Kind {
		service: "chunk",
		face: |id| format!("{}{id}", routing::X_LOCAL),
	},
	// A record's own door: the default rendition to a member, the shared
	// original to a guest, 404 to everyone else. kurji has no page for one
	// id — the island opens tiles, not urls, and `apps/kurji/page.html` is
	// a fixture nothing builds — so the bytes are the page, the way every
	// `<img src="/kurji/…">` already reads them.
	Kind {
		service: "kurji",
		face: |id| format!("/kurji/{id}"),
	},
];

/// What a face's status says about the id.
enum Word {
	/// 2xx: it is here, and this is it.
	Hit,
	/// 400: not even this kind's shape of id — `Path<ChunkId>` on four
	/// quints, `Path<MediaId>` on two — so the next kind's turn.
	NotMine,
	/// 401, 403, 404: the kind that knows this shape says no, and says why
	/// in its own words — chunk's page with the login button, kurji's "ask
	/// its owner for a link". Those are the words to keep; the door's own
	/// line is for an id nobody recognises at all.
	Refused,
	/// Anything else — 429, 5xx, the 502 a kind that isn't running gets —
	/// is no answer about the id. Kept apart so that "couldn't ask" is
	/// never read back as "nobody has it".
	Unsure,
}

fn word(status: StatusCode) -> Word {
	match status {
		s if s.is_success() => Word::Hit,
		StatusCode::BAD_REQUEST => Word::NotMine,
		StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND => {
			Word::Refused
		},
		_ => Word::Unsure,
	}
}

/// One knock's answer, on its way. Boxed and `Send` by name rather than an
/// `AsyncFn`, because the door's fallback handler has to *prove* its future
/// is `Send`, and an async closure's future can't be named for that proof
/// (rust-lang/rust#100013); one allocation per knock is nothing next to
/// the round trip.
pub(super) type Knocked<'a> = Pin<Box<dyn Future<Output = Response> + Send + 'a>>;

/// Which local slepau holds `id`, found by asking: the first face that
/// answers is the response, as it came.
///
/// `ask` is the knock — `(service, the path on the service)` to whatever
/// it answered — and a parameter so the tests next door script it while
/// the door hands it its loopback proxy.
pub(super) async fn resolve<'a>(
	id: &str,
	ask: impl Fn(&'static str, String) -> Knocked<'a>,
) -> Response {
	let mut refused = None;
	let mut unsure = None;
	for kind in KINDS {
		let Route::Proxy { service, path } = table(&(kind.face)(id), &Method::GET) else {
			// A kind whose face the table no longer routes — a box built
			// without that slepau — simply isn't here to ask.
			continue;
		};
		let answer = ask(service, path).await;
		match word(answer.status()) {
			Word::Hit => return answer,
			Word::NotMine => {},
			Word::Refused => {
				refused.get_or_insert(answer);
			},
			Word::Unsure => {
				unsure.get_or_insert(answer);
			},
		}
	}
	// A kind that knew the id and said no beats one that couldn't say: the
	// shapes don't overlap, so the refusal is about *this* id and the
	// silence was about some other kind's.
	refused.or(unsure).unwrap_or_else(|| nobody(id))
}

/// No kind here knows the id's shape. One line, the door's own.
fn nobody(id: &str) -> Response {
	(
		StatusCode::NOT_FOUND,
		format!("Nothing here answers to {id}.\n"),
	)
		.into_response()
}
