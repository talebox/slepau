//! **The boundary vocabulary**: five words for what went wrong, and the
//! house's own sentence beside each one.
//!
//! Errors used to cross every boundary in this repo as a `String`, which
//! made a sentence load-bearing. Code that had to branch on *what* went
//! wrong grepped the words — `client/src/conn.rs`'s `text.contains(
//! "NotFound")`, `client/src/media.rs`'s `body.contains("AuthError")` —
//! so rewording a refusal changed behaviour somewhere else, silently, and
//! a door with nothing but a string to go on answered `403` to almost
//! everything ([`crate::utils::DbError`], and see below).
//!
//! So an error carries two things now: the **kind**, which code matches
//! on, and the **sentence**, which only a person reads. They are separate
//! on purpose. A kind never appears in a body; a sentence is never parsed.
//!
//! ## Five kinds, and why not fifteen
//!
//! [`Kind`] is a *boundary* vocabulary: the distinctions a caller on the
//! other side of a door can actually act on differently. Five is already
//! the whole of HTTP's useful 4xx for this repo's purposes, and a
//! vocabulary that grows a word per call site is a `String` with extra
//! steps. If a sixth is genuinely needed, it needs an argument first —
//! naming the caller that would branch on it.
//!
//! ## The house voice lives in `Display`
//!
//! The sentence a person sees is the one `AGENTS.md`'s "User-facing
//! strings" section specifies, written once, in the `Display` impl, and
//! rendered at the door. Nothing formats an error with `{:?}` where a
//! person can see it — a debug print (`InvalidChunk("A note can't be its
//! own parent.")`) reads as a machine word to somebody who typed a note.

use axum::response::{IntoResponse, Response};
use hyper::StatusCode;

/// What went wrong, in the words a boundary can act on.
///
/// Deliberately `Copy` and field-free: a kind is for matching, and a kind
/// that carried a payload would grow the second half of the string problem
/// back. The words live in [`Error`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
	/// **The caller may not.** They are who they say; the answer is still
	/// no. Whether the thing exists is not part of this answer.
	Refused,
	/// **The thing isn't here.** For this asker, right now — which in this
	/// repo is sometimes indistinguishable from "not for you" on purpose
	/// (see [`Kind::status`]).
	NotFound,
	/// **Someone else moved first.** The request was well formed and the
	/// world's state is what says no — a name already taken, a pen that
	/// moved ([`crate::fenced::Fenced`]), an invite already redeemed.
	Conflict,
	/// **The input is wrong.** Nothing about the caller or the world would
	/// make this request work; the bytes they sent are what to fix.
	Invalid,
	/// **We broke.** The one kind that is nobody's fault but ours, and the
	/// only one whose sentence is written for a log rather than a person.
	Internal,
}

impl Kind {
	/// The status a door answers this kind with.
	///
	/// **[`Kind::NotFound`] is a `403`, not a `404`, and that is
	/// deliberate.** Whether an id exists here is its owner's business —
	/// `slepau/kurji/src/ends.rs:66` and `attic.rs:556` say so out loud,
	/// and chunk answers the same way for an id a session has no window
	/// on. A `404` would turn every refusal into an existence oracle. Two
	/// readers already depend on the shape:
	/// `client/src/conn.rs`'s `get_json` (`403` + `NotFound` is its second
	/// spelling of "not here for you") and `web/apps/auth/Account.svelte`
	/// (`String(e).startsWith("403")` is how a wiped box's Account page
	/// learns its cookie names nobody).
	///
	/// A ceremony door wants the opposite — "you may not" and "it isn't
	/// there" are the two states a human confuses when a link has already
	/// been used — and `slepau/auth/src/fed.rs`'s `From<DbError> for
	/// Refused` overrides it there, per door, with the reason written
	/// down. That is the right shape for an exception: local, and argued.
	pub fn status(self) -> StatusCode {
		match self {
			Kind::Refused | Kind::NotFound => StatusCode::FORBIDDEN,
			Kind::Conflict => StatusCode::CONFLICT,
			Kind::Invalid => StatusCode::BAD_REQUEST,
			Kind::Internal => StatusCode::INTERNAL_SERVER_ERROR,
		}
	}
}

/// A refusal that carries both halves: the [`Kind`] code matches on, and
/// the sentence a person reads.
///
/// `Display` is the sentence, verbatim — that is the whole contract. Every
/// variant holds the house's own words and hands them back unchanged, so a
/// door can render `err.to_string()` and be sure it printed what the tale
/// says rather than a variant name.
#[derive(Debug, thiserror::Error)]
pub enum Error {
	/// The caller may not — see [`Kind::Refused`].
	#[error("{0}")]
	Refused(String),
	/// The thing isn't here — see [`Kind::NotFound`].
	#[error("{0}")]
	NotFound(String),
	/// Someone else moved first — see [`Kind::Conflict`].
	#[error("{0}")]
	Conflict(String),
	/// The input is wrong — see [`Kind::Invalid`].
	#[error("{0}")]
	Invalid(String),
	/// We broke — see [`Kind::Internal`].
	///
	/// The source is boxed rather than a `String` so a real error keeps its
	/// chain for a log; `Box<dyn Error>` has `From<String>` in std, so the
	/// many places that only have a sentence still fit without a wrapper.
	///
	/// **There is deliberately no `From<String> for Error`.** A blanket
	/// conversion would let every `Result<_, String>` in the tree become an
	/// `Internal` by adding a `?`, which reaches zero string boundaries by
	/// answering `500` to refusals — worse than the strings it replaced.
	/// Callers name the kind.
	#[error("{0}")]
	Internal(#[source] Box<dyn std::error::Error + Send + Sync>),
}

impl Error {
	/// What this is, for code. The sentence is `Display`.
	pub fn kind(&self) -> Kind {
		match self {
			Error::Refused(_) => Kind::Refused,
			Error::NotFound(_) => Kind::NotFound,
			Error::Conflict(_) => Kind::Conflict,
			Error::Invalid(_) => Kind::Invalid,
			Error::Internal(_) => Kind::Internal,
		}
	}

	pub fn refused(why: impl Into<String>) -> Self { Self::Refused(why.into()) }
	pub fn not_found(why: impl Into<String>) -> Self { Self::NotFound(why.into()) }
	pub fn conflict(why: impl Into<String>) -> Self { Self::Conflict(why.into()) }
	pub fn invalid(why: impl Into<String>) -> Self { Self::Invalid(why.into()) }

	/// We broke, and here is what broke. Takes anything `Box<dyn Error>`
	/// takes — an error to keep its chain, or a `String` where a sentence is
	/// all there is.
	pub fn internal(source: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Self {
		Self::Internal(source.into())
	}
}

impl IntoResponse for Error {
	/// The kind picks the status; `Display` is the whole body.
	///
	/// A bare sentence, not a JSON object: `web`'s `fetchE` renders
	/// `${status} ${body}`, so the body *is* what a person reads, and a
	/// serde blob (`{"Invalid":"…"}`) reads as a machine word. Same
	/// decision, and same reason, as [`crate::utils::DbError::Refused`].
	fn into_response(self) -> Response {
		(self.kind().status(), self.to_string()).into_response()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The contract in one line: what a door prints is what the caller
	/// wrote, with nothing added and no variant name in it.
	#[test]
	fn display_is_the_sentence_verbatim() {
		let sentence = "That name is taken.";
		for err in [
			Error::refused(sentence),
			Error::not_found(sentence),
			Error::conflict(sentence),
			Error::invalid(sentence),
			Error::internal(sentence.to_string()),
		] {
			assert_eq!(err.to_string(), sentence, "{err:?}");
		}
	}

	/// A kind is not a sentence: two different words, one kind, and code
	/// that matches on the kind never sees either.
	#[test]
	fn the_kind_survives_a_reword() {
		assert_eq!(Error::refused("Nope.").kind(), Error::refused("No.").kind());
		assert_eq!(Error::refused("x").kind(), Kind::Refused);
	}

	/// `NotFound` answering 403 is the pin, not an oversight — see
	/// [`Kind::status`]. If this goes red, read that doc comment before
	/// changing it: two readers and a privacy doctrine hang off it.
	#[test]
	fn not_found_is_still_a_403() {
		assert_eq!(Kind::NotFound.status(), StatusCode::FORBIDDEN);
		assert_eq!(Kind::Refused.status(), StatusCode::FORBIDDEN);
		assert_eq!(Kind::Conflict.status(), StatusCode::CONFLICT);
		assert_eq!(Kind::Invalid.status(), StatusCode::BAD_REQUEST);
		assert_eq!(Kind::Internal.status(), StatusCode::INTERNAL_SERVER_ERROR);
	}
}
