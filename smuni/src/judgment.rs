//! The judgment cache's discipline (`docs/smuni.md`): what a cached
//! model answer is, how it is keyed, and when an old one still stands.
//!
//! The caller owns the *contract* — the prompt, its version string, the
//! versions before it, the shape of a good reply. This module owns
//! everything about caching one, and holds the honesty rules that make a
//! cached answer worth trusting:
//!
//! - **keyed by a capability and an input** — [`key_for`] is
//!   blake3(capability ‖ NUL ‖ version ‖ NUL ‖ input). Same question, same
//!   answer, zero tokens, on any machine. A judgment is invalidated by its
//!   input changing, never by time — and **the key names the capability,
//!   never the vendor**: a bound row's name is a mutable binding, so which
//!   row answers a capability must not move the key. That is a second
//!   question, and [`in_force`] is where a read asks it: the row another
//!   model wrote is not an answer.
//! - **an old answer is borrowed, never mixed** — bumping the version
//!   asks everything again, but an answer cached under an older version
//!   keeps *standing* until the fresh one lands ([`standing`]): what a
//!   person already saw stays until there is something better to show
//!   them, and it is never blended with the new vintage.
//! - **refusals are named** — a reply that isn't the shape becomes a
//!   [`refusal`] row like any other, so a malformed answer is neither
//!   re-asked every pass nor quietly turned into a made-up one. A
//!   refusal never stands for a newer version, and it cools off
//!   ([`Judgment::cooling`]) unless the caller's contract calls that
//!   reason final.
//!
//! No clock and no store: `when` and `now` are the caller's seconds, and
//! the lookup comes in as a closure, so the cache may be a savefile, a
//! map, or nothing at all.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// How long a refusal stays cached before the question may be asked
/// again: long enough that one bad reply isn't re-asked every pass,
/// short enough that a flaky model gets another go. A contract that
/// knows a reason is final ("nothing to hear") skips the TTL and never
/// asks again.
pub const REFUSAL_TTL_SECS: u64 = 3600;

/// One model-output cache row. `output` is the parsed reply, in whatever
/// shape the caller's contract promises — or a named refusal
/// (`{"refused": <reason>}`). Never raw model text.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct Judgment {
	/// The model that answered, as the caller names it.
	pub model: String,
	/// The parsed reply, or `{"refused": <reason>}`.
	pub output: Value,
	/// What the answer cost. Zero for a refusal: nothing was learned.
	pub tokens: u64,
	/// When it landed, in the caller's seconds.
	pub when: u64,
}

impl Judgment {
	/// The named reason this input was refused, when it was.
	pub fn refused(&self) -> Option<&str> {
		self.output.get("refused").and_then(|v| v.as_str())
	}

	/// Is this refusal still cooling off — inside `ttl` seconds of when
	/// it landed, so the question is not asked again yet? An answer that
	/// isn't a refusal never cools: it stands.
	pub fn cooling(&self, now: u64, ttl: u64) -> bool {
		self.refused().is_some() && now.saturating_sub(self.when) < ttl
	}
}

/// A named refusal as a cache row: the reason, and zero tokens. Kept for
/// [`REFUSAL_TTL_SECS`] — or forever, when the caller's contract calls
/// the reason final — so a malformed reply isn't re-asked every pass,
/// and is never mistaken for an answer.
pub fn refusal(model: &str, reason: &str, when: u64) -> Judgment {
	Judgment {
		model: model.into(),
		output: json!({ "refused": reason }),
		tokens: 0,
		when,
	}
}

/// The cache key: blake3(version ‖ NUL ‖ input), hex. The version rides
/// the key, so a contract bump asks everything again instead of quietly
/// mixing vintages — and the NUL keeps a version's tail from reading as
/// an input's head.
///
/// **For a row that is not a capability's derived fact** — the byte lease's
/// answers, which are kurji's word about a fetch rather than a model's
/// about a question. Everything a model derived goes through [`key_for`].
pub fn key(version: &str, input: &str) -> String {
	blake3::Hasher::new()
		.update(version.as_bytes())
		.update(b"\x00")
		.update(input.as_bytes())
		.finalize()
		.to_hex()
		.to_string()
}

/// **The key of a derived fact**: blake3(capability ‖ NUL ‖ version ‖ NUL ‖
/// input), hex.
///
/// `capability` is the `models.*` knob's spelling — `models.quick`, never
/// the row the keeper bound it to. **A row's name is a mutable binding**
/// (the plan's own words: *it can be empty*), so naming it in the key would
/// re-key the whole corpus the day somebody picked a different model, and
/// two boxes that bound the same capability differently would stop sharing
/// a byte of what they derived. The key names *what was asked*; which row
/// answered is [`in_force`]'s question, and it is asked on the read.
///
/// The two NULs are load-bearing, and they hold: a knob spelling and a
/// version are both this code's own strings, and neither can contain one.
pub fn key_for(capability: &str, version: &str, input: &str) -> String {
	blake3::Hasher::new()
		.update(capability.as_bytes())
		.update(b"\x00")
		.update(version.as_bytes())
		.update(b"\x00")
		.update(input.as_bytes())
		.finalize()
		.to_hex()
		.to_string()
}

/// **Is this row this box's answer, under the model a capability is bound
/// to now?** The key cannot say — it names the capability, never the vendor
/// ([`key_for`]) — so every read of a cached derivation asks here.
///
/// A row another model wrote is **not an answer**: the question is asked
/// again rather than the old words being served, so a swapped model
/// invalidates and never inherits.
///
/// `model` is the **name of the row in force**, and an empty one is
/// *nothing is in force* — no binding and no fallback row. Then the guard
/// does not bite: a box with no mind for a capability is not inheriting
/// anything, and what it derived while a mind was there still stands.
pub fn in_force(j: &Judgment, model: &str) -> bool {
	model.is_empty() || j.model == model
}

/// The keys an old answer may still stand under — `previous` versions,
/// newest first, in that order.
pub fn standing_keys(previous: &[&str], input: &str) -> Vec<String> {
	previous.iter().map(|v| key(v, input)).collect()
}

/// The answer under the current `key` — else the one still standing
/// under an older version's (`older`, newest first), flagged `true`.
/// **A refusal never stands**: it was no answer, and the new version
/// deserves its own try.
///
/// A refusal doesn't *shadow* one either. The walk skips refused rows
/// and keeps going down the vintages, so a v1 that broke the model
/// cannot hide the good answer v0 gave: what the person already saw
/// stays on screen until something better lands, and a version that
/// only ever refused is as good as a version that never answered.
///
/// `get` is the cache: a savefile's dataset, a map, or nothing.
pub fn standing<'a>(
	key: &str,
	older: &[String],
	get: impl Fn(&str) -> Option<&'a Judgment>,
) -> Option<(&'a Judgment, bool)> {
	if let Some(j) = get(key) {
		return Some((j, false));
	}
	older
		.iter()
		.find_map(|k| get(k).filter(|j| j.refused().is_none()))
		.map(|j| (j, true))
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeMap;

	use super::*;

	const V2: &str = "contract-v2";
	const V1: &str = "contract-v1";
	const V0: &str = "contract-v0";
	const PREVIOUS: &[&str] = &[V1];

	fn answer(when: u64) -> Judgment {
		Judgment {
			model: "small".into(),
			output: json!({ "what": "a pile of scans" }),
			tokens: 12,
			when,
		}
	}

	#[test]
	fn a_key_names_the_capability_and_never_the_row() {
		let input = "dir: a\nfiles: 1\n";
		// The capability's spellings, as `common::models` writes them — this
		// crate has no dependency on it, so they are literals here and
		// `lanli::db::cache`'s pin holds the constants to these words.
		let caps = [
			"models.quick",
			"models.hear",
			"models.judge",
			"models.embed",
		];
		for (i, a) in caps.iter().enumerate() {
			assert_eq!(
				key_for(a, V2, input),
				key_for(a, V2, input),
				"same in, same key"
			);
			for b in &caps[i + 1..] {
				assert_ne!(
					key_for(a, V2, input),
					key_for(b, V2, input),
					"'{a}' and '{b}' are two different questions"
				);
			}
		}
		// **A bumped contract is a new question**, capability or not — the
		// rule every contract's own version pin rests on.
		assert_ne!(
			key_for("models.quick", V1, input),
			key_for("models.quick", V2, input)
		);
		// **The vendor never rides a key.** A bound row's name is a mutable
		// binding, not a capability: naming one here is simply a different
		// key, which is why no call site may pass one.
		for row in ["household-small", "household-big", ""] {
			assert_ne!(key_for(row, V2, input), key_for("models.quick", V2, input));
		}
		// The two NULs hold the three fields apart.
		assert_ne!(key_for("ab", V2, "c"), key_for("a", V2, "bc"));
		assert_ne!(key_for("a", "b", "c"), key_for("a", "b\u{0}c", ""));
		// …and the key is a pure function of the three: the same question is
		// the same address in **any process, any build**. The literal is that
		// claim, kept honest by the compiler rather than by a second hash.
		assert_eq!(
			key_for("models.quick", V2, input),
			"3d73f999628ff91e79906959c57129482725c279c5f1cc1cb1284b126c6b04f8"
		);
	}

	/// **An unbound capability inherits nothing.** The guard is the row's
	/// model against the name in force, and *nothing in force* is the empty
	/// name: a box with no mind for a capability still stands on what it
	/// derived while a mind was there.
	#[test]
	fn a_row_is_in_force_under_its_own_model_or_nobody() {
		let j = answer(100);
		assert!(in_force(&j, "small"), "the model that answered it");
		assert!(
			!in_force(&j, "big"),
			"another model's words are not an answer"
		);
		assert!(in_force(&j, ""), "nothing in force bites nobody");
		assert!(in_force(
			&refusal("small", "the reply wasn't JSON", 5),
			"small"
		));
		assert!(!in_force(
			&refusal("small", "the reply wasn't JSON", 5),
			"big"
		));
	}

	#[test]
	fn the_key_is_stable_and_the_version_rides_it() {
		let input = "dir: a\nfiles: 1\n";
		assert_eq!(key(V2, input), key(V2, input), "same in, same key");
		assert_ne!(
			key(V2, input),
			key(V2, "dir: a\nfiles: 2\n"),
			"any input change is a new question"
		);
		assert_ne!(key(V1, input), key(V2, input), "a bump is a new question");
		// The NUL is load-bearing: without it these two would collide
		assert_ne!(key("ab", "c"), key("a", "bc"));
		assert_eq!(
			standing_keys(PREVIOUS, input),
			vec![key(V1, input)],
			"the old keys, newest first"
		);
	}

	#[test]
	fn an_old_answer_is_borrowed_never_mixed() {
		let input = "one pile";
		let (fresh, old) = (key(V2, input), key(V1, input));
		let older = standing_keys(PREVIOUS, input);
		let mut cache: BTreeMap<String, Judgment> = BTreeMap::new();
		let get = |c: &BTreeMap<String, Judgment>, k: &str| c.get(k).cloned();

		// Nothing cached: nothing stands
		assert!(standing(&fresh, &older, |k| cache.get(k)).is_none());

		// Only the old version answered: it stands, and says so
		cache.insert(old.clone(), answer(100));
		let (j, borrowed) = standing(&fresh, &older, |k| cache.get(k)).unwrap();
		assert!(borrowed, "an answer from an older version is borrowed");
		assert_eq!(j.when, 100);

		// The fresh answer lands: it wins, unflagged — never mixed
		cache.insert(fresh.clone(), answer(200));
		let (j, borrowed) = standing(&fresh, &older, |k| cache.get(k)).unwrap();
		assert!(!borrowed);
		assert_eq!(j.when, 200);
		assert_eq!(
			get(&cache, &old).map(|j| j.when),
			Some(100),
			"the old row is left where it was"
		);
	}

	#[test]
	fn a_refusal_never_stands_for_a_newer_version() {
		let input = "a pile that broke the model";
		let (fresh, older) = (key(V2, input), standing_keys(PREVIOUS, input));
		let mut cache: BTreeMap<String, Judgment> = BTreeMap::new();
		cache.insert(key(V1, input), refusal("small", "the reply wasn't JSON", 5));
		assert!(
			standing(&fresh, &older, |k| cache.get(k)).is_none(),
			"a refusal was no answer: the new version gets its own try"
		);
		// …but a refusal under the *current* key is a row like any other,
		// so the caller can see it and decide by its TTL
		cache.insert(fresh.clone(), refusal("small", "the reply wasn't JSON", 5));
		let (j, borrowed) = standing(&fresh, &older, |k| cache.get(k)).unwrap();
		assert_eq!(
			(j.refused(), borrowed),
			(Some("the reply wasn't JSON"), false)
		);
	}

	/// **A refusal doesn't shadow an older answer either.** With two
	/// vintages behind the current one, a v1 that broke the model used to
	/// stop the walk — the first version with *any* row won — and the good
	/// v0 answer the person was already looking at vanished from under
	/// them. "An old answer is borrowed" means the walk skips refusals and
	/// keeps going, not that it gives up at the newest one it finds.
	#[test]
	fn a_refusal_under_a_newer_vintage_does_not_hide_an_older_answer() {
		let input = "a pile two contracts old";
		let fresh = key(V2, input);
		let older = standing_keys(&[V1, V0], input);
		let mut cache: BTreeMap<String, Judgment> = BTreeMap::new();
		cache.insert(key(V0, input), answer(100));
		cache.insert(key(V1, input), refusal("small", "the reply wasn't JSON", 5));

		let (j, borrowed) = standing(&fresh, &older, |k| cache.get(k)).unwrap();
		assert!(borrowed, "v0's answer is borrowed, not fresh");
		assert_eq!(j.when, 100, "the v1 refusal was no answer to hide behind");

		// Refusals all the way down are still no answer at all.
		cache.insert(key(V0, input), refusal("small", "nothing to hear", 5));
		assert!(standing(&fresh, &older, |k| cache.get(k)).is_none());

		// And the newest *answer* still wins over an older one.
		cache.insert(key(V1, input), answer(200));
		let (j, borrowed) = standing(&fresh, &older, |k| cache.get(k)).unwrap();
		assert_eq!((j.when, borrowed), (200, true), "newest first, still");
	}

	#[test]
	fn a_refusal_is_named_costs_nothing_and_cools_off() {
		let j = refusal("small", "the reply wasn't JSON", 7);
		assert_eq!(j.refused(), Some("the reply wasn't JSON"));
		assert_eq!((j.tokens, j.when, j.model.as_str()), (0, 7, "small"));
		assert!(
			j.cooling(7, REFUSAL_TTL_SECS),
			"just refused, still cooling"
		);
		assert!(j.cooling(7 + REFUSAL_TTL_SECS - 1, REFUSAL_TTL_SECS));
		assert!(
			!j.cooling(7 + REFUSAL_TTL_SECS, REFUSAL_TTL_SECS),
			"past the TTL the question may be asked again"
		);
		assert!(
			j.cooling(0, REFUSAL_TTL_SECS),
			"a clock that went backwards keeps cooling — never a stampede of re-asks"
		);
		assert!(
			!answer(7).cooling(7, REFUSAL_TTL_SECS),
			"an answer is not a refusal: it never cools"
		);
	}

	#[test]
	fn a_row_from_before_a_field_existed_still_loads() {
		// `#[serde(default)]` is the savefile's forward compatibility: a
		// row written by an older build loads, and means what it meant.
		let j: Judgment =
			serde_json::from_str(r#"{"output": {"label": "home/taxes"}}"#).unwrap();
		assert_eq!(j.output["label"], json!("home/taxes"));
		assert_eq!((j.model.as_str(), j.tokens, j.when), ("", 0, 0));
		assert_eq!(j.refused(), None);
		let round: Judgment =
			serde_json::from_str(&serde_json::to_string(&j).unwrap()).unwrap();
		assert_eq!(round, j);
	}
}
