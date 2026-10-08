//! **The one decision that takes a socket.** A universal link this box
//! answers names an id and no slepau: `/x/{id}` is the whole scheme, and
//! which service minted the id is written nowhere the door can read. So
//! the door asks — each kind's public face in turn, with the caller's own
//! headers — and the first face that *has* the id is the answer.
//!
//! The face and the page are the same request on purpose. A separate
//! existence probe would cost every hit a second round trip and a second
//! log line (chunk records a page read and kurji the bytes it moved, and a
//! HEAD runs both handlers), and would have to re-derive each service's
//! access rule to stay honest. Asking for the page *is* the probe: the
//! cookie rides along, so what the caller may see is decided by the
//! service that owns the answer, and a miss is one cheap 4xx on loopback.
//!
//! The shapes collide, and that is why the asking has to run to the end:
//! a two-quint id is chunk's note *and* tavla's conversation, a four-quint
//! one is kurji's media *and* a node key in a tavla transcript. chunk's 404
//! about an id tavla minted proves nothing about tavla, so a refusal is
//! remembered, not believed, until every kind has had its turn — and a hit,
//! or a redirect, wins wherever it is found.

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
///
/// The order decides only *among non-hits*: a hit wins wherever it is, and
/// a refusal is remembered but not believed until every kind has answered,
/// because the shapes overlap (two quints: chunk's note and tavla's
/// conversation; four: kurji's media and tavla's node keys).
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
	// tavla has no standalone page, so the shell opened on a room *is* the
	// page: its face is the 307 that puts the browser there. The id is a
	// member's own — the door's cookie rides the knock like any other — and
	// a chat that isn't theirs answers the same 404 the export door makes.
	Kind {
		service: "tavla",
		face: |id| format!("/tavla/conversations/{id}"),
	},
	// A **message node key** — tavla's four-quint ids, the very shape kurji's
	// media share. Its face is the shell opened on the chat that draws the
	// key *at that message*: a 307 like the conversation face, and a key no
	// conversation of the caller's draws answers the same 404. **Last**, so a
	// two-quint conversation id still settles at the room above and a
	// four-quint media id at kurji: this face is reached only once the kinds
	// before it had nothing (kurji's 4xx on a media-shaped id, tavla's own on
	// a conversation).
	Kind {
		service: "tavla",
		face: |id| format!("/tavla/messages/{id}"),
	},
];

/// What a face's status says about the id.
enum Word {
	/// 2xx, or a 3xx redirect: it is here, and this is it — or this is
	/// where it is. A face that redirects has answered (tavla's 307 to the
	/// shell on the room), and the browser follows it; reading that as
	/// [`Word::Unsure`] would send a live conversation away as an id nobody
	/// recognises.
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
		s if s.is_success() || s.is_redirection() => Word::Hit,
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
			// A hit ends the asking, whoever it is and however late: the
			// common case still costs one knock.
			Word::Hit => return answer,
			Word::NotMine => {},
			// Remembered, not believed: the shapes overlap, so a refusal
			// about *this* id has to wait for every other kind that may
			// own the same shape (tavla after chunk on two quints).
			Word::Refused => {
				refused.get_or_insert(answer);
			},
			Word::Unsure => {
				unsure.get_or_insert(answer);
			},
		}
	}
	// A kind that knew the id and said no beats one that couldn't say, and
	// only the first of each is kept: among non-hits the earliest kind in
	// `KINDS` order — the one whose ids people paste — speaks.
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
