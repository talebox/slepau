//! What a pass says in the journal — the lines that did not exist.
//!
//! The librarian's failures used to be invisible from outside the box: a
//! refusal was a row under the candidate's key ([`crate::derive::pass`]'s
//! `Meter::say`) and a counter, and the pass ended without a word. A loop
//! that refused the same content every sweep read exactly like a sweep
//! that did nothing at all, and nothing named the content, so a hundred
//! asks for one photo and a hundred for a hundred photos were the same
//! silence. The rules here are what the lines say, kept pure so a cell
//! can pin them: *what* is worth saying about one refusal, and whether a
//! pass's own numbers are worth a line.
//!
//! **Never a flood.** A (candidate, reason) pair is named once, and named
//! again only when the code itself has asked it a second time — see
//! [`Ledger`]. The queues are deterministic, so a content a door won't
//! take leads them every sweep ([`crate::derive::pass`]'s `Spend`), and a line per
//! pass would be the same line for hours.

use std::collections::HashMap;

use lanli::db::{B3, PassStats};

/// What the journal already said about one (candidate, reason).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Said {
	/// Named once as it cooled: the kind's own rule holds it for
	/// `cooldown` seconds and then asks this very candidate again.
	Cooling(u64),
	/// Named again when that happened — the journal has said the word and
	/// does not repeat it, however long the loop runs.
	Looped,
}

/// One refusal, as the journal should hear it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Word {
	/// The first sighting in this process: the refusal cools for the
	/// kind's own TTL, so the line is a note and not an alarm.
	Cooling,
	/// The same candidate and reason again, after that TTL lapsed and the
	/// queue asked it once more: it will keep being asked.
	AskedAgain,
	/// Already on the record: quiet.
	Quiet,
}

/// The rule, with no state of its own.
///
/// `said` is what this process already said about the pair, `cooldown` is
/// how long the kind's own refusal rule holds a reason back before asking
/// again — `None` when it never will ([`lanli::look::final_refusal`],
/// [`lanli::hear::final_refusal`]) — and `now` is the second the refusal
/// was written.
///
/// **A cooling refusal is a note; the second sighting is the warning.**
/// The first line is the ordinary event: the refusal has just been written
/// and the kind's own rule will not ask again until its TTL lapses, so
/// there is nothing to do but know it. A *second* sighting is the one
/// thing that proves the loop — the same candidate and reason can only
/// come round again because that TTL lapsed and `cached` answered `Ask` —
/// and a pair that has done that will go on doing it until a person
/// changes something. A reason the rule holds for good (`cooldown` `None`)
/// is never asked again, so it can never earn the second line at all.
pub fn word(said: Option<Said>, cooldown: Option<u64>, now: u64) -> Word {
	match said {
		None => Word::Cooling,
		Some(Said::Cooling(since)) => match cooldown {
			Some(cool) if now.saturating_sub(since) >= cool => Word::AskedAgain,
			_ => Word::Quiet,
		},
		Some(Said::Looped) => Word::Quiet,
	}
}

/// This process's memory of what it has said: (candidate, reason) →
/// [`Said`]. Not the savefile's — the *refusal row* is `judgment`'s, and
/// this is only the journal's manners, so a restart forgetting it costs
/// one repeated line at most.
///
/// Small by construction: one entry per content a door refused, bounded by
/// the corpus, and nothing ever needs to leave it — a pair named once is
/// not worth naming again, however long the box runs.
#[derive(Default)]
pub struct Ledger {
	said: HashMap<(B3, String), Said>,
}

impl Ledger {
	/// What to say about this refusal, and the memory that it was said.
	pub fn word(&mut self, b3: &B3, reason: &str, cooldown: Option<u64>, now: u64) -> Word {
		let key = (*b3, reason.to_string());
		let word = word(self.said.get(&key).copied(), cooldown, now);
		match word {
			Word::Cooling => {
				self.said.insert(key, Said::Cooling(now));
			},
			Word::AskedAgain => {
				self.said.insert(key, Said::Looped);
			},
			Word::Quiet => {},
		}
		word
	}
}

/// One refusal in one line: who refused, the candidate an operator can act
/// on, and the reason the row already carries. `again` is
/// [`Word::AskedAgain`]'s sighting — the line says what it means.
pub fn refusal_line(who: &str, b3: &B3, reason: &str, again: bool) -> String {
	if again {
		format!("{who} refused {b3} again: {reason} — it will keep being asked.")
	} else {
		format!("{who} refused {b3}: {reason}")
	}
}

/// One line for one pass, from the counters the pass already keeps
/// ([`PassStats`]) — `None` when nothing moved, because a pass that spent
/// nothing has nothing to say.
///
/// The pass used to end without a word: its judgments, refusals, looks and
/// listens were a row in `status` and five `log_node` meters, and nothing
/// a person reading the journal could see at all.
pub fn pass_line(stats: &PassStats, moved: bool) -> Option<String> {
	if !moved {
		return None;
	}
	Some(format!(
		"The pass moved something in {}ms: judged {} ({} on the cache, {} refused), \
		 looked {} ({} hits, {} refused), heard {} ({} hits, {} refused), leased {}, \
		 embedded {} ({} built in), {} clusters.",
		stats.ms,
		stats.judge_calls,
		stats.judge_hits,
		stats.judge_refusals,
		stats.look_calls,
		stats.look_hits,
		stats.look_refusals,
		stats.hear_calls,
		stats.hear_hits,
		stats.hear_refusals,
		stats.leased,
		stats.embedded,
		stats.vectored,
		stats.clusters,
	))
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::test_env::b3;

	/// **Revert proof.** With `word`'s `None => Word::Cooling` arm reverted
	/// to `Word::Quiet` — the first sighting treated as already said — the
	/// first assertion fails: `left: Quiet, right: Cooling`. Run.
	#[test]
	fn a_refusal_is_new_until_the_kinds_own_ttl_lets_it_be_asked_again() {
		let (b, reason) = (b3("ab"), "the reply wasn't JSON");
		let mut ledger = Ledger::default();
		// The TTL is the code's own hour, and the first sighting is the note
		assert_eq!(ledger.word(&b, reason, Some(3600), 100), Word::Cooling);
		// Inside the cooldown the queue cannot have asked again: quiet
		assert_eq!(ledger.word(&b, reason, Some(3600), 100 + 3599), Word::Quiet);
		// The TTL lapsed — the code's own rule asked this very content
		// once more, and the same refusal came back: the loop
		assert_eq!(
			ledger.word(&b, reason, Some(3600), 100 + 3600),
			Word::AskedAgain
		);
		// …and it is on the record: never a line per pass again
		assert_eq!(ledger.word(&b, reason, Some(3600), 100 + 7200), Word::Quiet);
		// Another reason, or another candidate, is its own pair
		assert_eq!(
			ledger.word(&b, "the reply had no caption", Some(3600), 100),
			Word::Cooling
		);
		assert_eq!(
			ledger.word(&b3("cd"), reason, Some(3600), 100),
			Word::Cooling
		);
	}

	/// **Revert proof.** With the `Said::Cooling` arm's `None` cooldown
	/// falling through to `AskedAgain` instead of `Quiet`, the second
	/// assertion fails: `left: AskedAgain, right: Quiet`. Run.
	#[test]
	fn a_refusal_held_for_good_is_never_a_loop() {
		let b = b3("ef");
		let mut ledger = Ledger::default();
		// `look::final_refusal`'s reason: there is no cooldown to lapse
		assert_eq!(
			ledger.word(&b, "the picture is too big to look at", None, 7),
			Word::Cooling
		);
		assert_eq!(
			ledger.word(&b, "the picture is too big to look at", None, 7 + 100_000),
			Word::Quiet
		);
	}

	/// **Revert proof.** With `refusal_line`'s `again` branch
	/// short-circuited (`if again` → `if false`), the second assertion
	/// fails: `left` the plain sentence against `right` the one that says
	/// it will keep being asked. Run.
	#[test]
	fn the_refusal_line_names_the_kind_the_candidate_and_the_reason() {
		let b = b3("11");
		assert_eq!(
			refusal_line("the quick model", &b, "the reply wasn't JSON", false),
			format!("the quick model refused {b}: the reply wasn't JSON")
		);
		assert_eq!(
			refusal_line("the quick model", &b, "the reply wasn't JSON", true),
			format!(
				"the quick model refused {b} again: the reply wasn't JSON — it will keep being asked."
			)
		);
	}

	/// **Revert proof.** With `pass_line` ignoring `moved` (always
	/// `Some(..)`), the last assertion fails: `left: Some(..), right:
	/// None`. Run.
	#[test]
	fn a_pass_that_moved_says_so_and_one_that_did_not_is_quiet() {
		let stats = PassStats {
			look_calls: 3,
			look_hits: 1,
			look_refusals: 2,
			ms: 40,
			..Default::default()
		};
		let line = pass_line(&stats, true).unwrap();
		assert!(line.contains("in 40ms"), "{line}");
		assert!(line.contains("looked 3 (1 hits, 2 refused)"), "{line}");
		assert_eq!(
			pass_line(&stats, false),
			None,
			"nothing moved, nothing said"
		);
	}
}
