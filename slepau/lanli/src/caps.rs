//! **The doors' ceilings**, one copy ([`MAX_FILTERS`]'s own note): the
//! read doors moved to kurji in stage 2 and the model doors follow in
//! stage 3, and a ceiling two crates can disagree about is a ceiling that
//! drifts. They were `crate::ends`'s while lanli had an HTTP face; the
//! face is gone (`docs/lanli_plan.md` §5.3), the numbers are not.

use hyper::StatusCode;

/// Clauses in one `/resolve`, `/members` or `/closest` — each is its own
/// pass over what the asker owns.
pub const MAX_FILTERS: usize = 32;

/// Hashes named in one `/told`, `/correct` or `/guesses` body.
pub const MAX_B3S: usize = 4096;

/// Records or folders one `/colours` ask may place.
pub const MAX_COLOUR_IDS: usize = 1024;

/// How many words one ask may colour. A rail is sixty slabs; a caller
/// sending thousands is asking this box to run the model thousands of
/// times for one hover, which is the cost the whole one-walk shape
/// exists to remove.
pub const MAX_COLOUR_WORDS: usize = 128;

/// The one refusal all of them answer with, so every door says it the
/// same way.
pub fn at_most(got: usize, cap: usize, what: &str) -> Result<(), (StatusCode, String)> {
	if got > cap {
		return Err((
			StatusCode::BAD_REQUEST,
			format!("That's more than {cap} {what} at once."),
		));
	}
	Ok(())
}
