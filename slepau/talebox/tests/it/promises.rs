//! **The traceability the plan claims it has.**
//!
//! `docs/talebox_plan.md`'s promise list opens with:
//!
//! > The contract, collected. Each promise names the machinery that keeps it
//! > and the walkthrough that tests it. Revisions may weaken a promise — but
//! > only here, out loud, never silently in a mechanism section.
//!
//! No file linked a promise to a test, so the second sentence was unenforced
//! and the first was aspirational. That is the structural gap underneath every
//! specific one: the suite is organized by module, the plan by promise, and a
//! promise can therefore die without a red test. Promise 5 did, once —
//! `Ceremony::with_wire` had no production caller, so no tier's keys were ever
//! delivered, and every federation test passed. It has one now (`auth::serve`)
//! and the family key travels (FED-1, 2026-09-07); this registry is what keeps
//! the next one from dying the same way.
//!
//! This is the audit: the plan is the source of truth for *what* is promised,
//! `docs/promises.toml` is the source of truth for *what keeps it*, and the two
//! have to agree. It is deliberately cheap — no process, no network — because a
//! gate that guards eighteen promises should be the fastest test in the tree.

use std::{collections::BTreeSet, fs};

// One repo/read pair for every audit suite — docs/dedup_2026-08-30.md 2.20.
use crate::audit::{read, repo};

struct Promise {
	n: u64,
	says: String,
	covers: Vec<String>,
	pending: Vec<String>,
}

/// A `covers` entry that names the machinery rather than a test of it —
/// `code:path/symbol`, the plan's own sentence ("the machinery that keeps it
/// and the walkthrough that tests it") made checkable. Every other cover is a
/// test, and the two are told apart by this prefix alone.
const MACHINERY: &str = "code:";

fn registry() -> Vec<Promise> {
	// `toml::Table`, not `toml::Value`: a document's root is a table, and toml 1.x
	// refuses the `Value` form outright. The same shape `config_audit.rs` uses.
	let doc: toml::Table = read("docs/promises.toml")
		.parse()
		.expect("docs/promises.toml should parse");
	doc["promise"]
		.as_array()
		.expect("[[promise]] entries")
		.iter()
		.map(|row| {
			let list = |k: &str| {
				row
					.get(k)
					.and_then(|v| v.as_array())
					.map(|v| {
						v.iter()
							.map(|s| s.as_str().unwrap_or_default().to_owned())
							.collect()
					})
					.unwrap_or_default()
			};
			Promise {
				n: row["n"].as_integer().expect("n is a number") as u64,
				says: row["says"].as_str().expect("says is a string").to_owned(),
				covers: list("covers"),
				pending: list("pending"),
			}
		})
		.collect()
}

/// The promise numbers the plan itself lists: the numbered items under
/// `## The promises`, read out of the document rather than hard-coded, so
/// adding an eighteenth promise to the plan fails this test until it is mapped.
fn promised_in_the_plan() -> Vec<(u64, String)> {
	let plan = read("docs/talebox_plan.md");
	let section = plan
		.split("## The promises")
		.nth(1)
		.expect("the plan should have a '## The promises' section")
		.split("\n## ")
		.next()
		.unwrap();
	let mut out = vec![];
	for line in section.lines() {
		let trimmed = line.trim_start();
		let Some((number, rest)) = trimmed.split_once(". ") else {
			continue;
		};
		// A numbered list item, i.e. `1. **The itch.** …`, and not a sentence
		// that happens to contain a period after a digit.
		let Ok(n) = number.parse::<u64>() else {
			continue;
		};
		if !rest.starts_with("**") {
			continue;
		}
		out.push((n, rest.to_owned()));
	}
	out
}

#[test]
fn every_promise_in_the_plan_is_mapped_to_something_that_keeps_it() {
	let planned = promised_in_the_plan();
	assert!(
		planned.len() >= 17,
		"only {} numbered promises were found in the plan; the parser and the \
		 document have drifted apart, which would make every assertion below \
		 vacuous",
		planned.len()
	);

	let mapped: BTreeSet<u64> = registry().iter().map(|p| p.n).collect();
	for (n, text) in &planned {
		assert!(
			mapped.contains(n),
			"the plan promises #{n} \u{2014} {} \u{2014} and docs/promises.toml \
			 does not say what keeps it. A promise with no entry is a promise \
			 that can be weakened silently, which the plan's own preamble \
			 forbids",
			text.lines().next().unwrap_or(text)
		);
	}
}

#[test]
fn no_promise_is_mapped_that_the_plan_no_longer_makes() {
	let planned: BTreeSet<u64> =
		promised_in_the_plan().into_iter().map(|(n, _)| n).collect();
	for promise in registry() {
		assert!(
			planned.contains(&promise.n),
			"docs/promises.toml maps #{} ({}) and the plan doesn't promise it any \
			 more. A promise dropped from the plan has to be dropped here too, \
			 out loud",
			promise.n,
			promise.says
		);
	}
}

/// A promise with neither a test nor a named absence. This is the state the
/// whole file exists to make impossible: silence.
///
/// The machinery that *implements* a promise is not a test of it: a `covers`
/// entry that names production code says so with a `code:` prefix, and a
/// promise whose only covers are machinery needs a `pending` saying which
/// test is missing. Otherwise a promise can be "kept" by the very file it
/// promises about, and nothing would ever go red.
#[test]
fn a_promise_is_either_covered_or_its_absence_is_named() {
	for promise in registry() {
		assert!(
			!promise.covers.is_empty() || !promise.pending.is_empty(),
			"#{} \u{2014} {} \u{2014} has no `covers` and no `pending`. Say which \
			 test keeps it, or say why nothing can yet",
			promise.n,
			promise.says
		);
		assert!(
			!promise.pending.is_empty()
				|| promise.covers.iter().any(|c| !c.starts_with(MACHINERY)),
			"#{} \u{2014} {} \u{2014} names only the machinery that keeps it \
			 (`code:` covers) and no test. A promise the code keeps alone is a \
			 promise nothing checks",
			promise.n,
			promise.says
		);
	}
}

/// Every `covers` entry points at something that exists. A test renamed out
/// from under a promise is the same event as a test deleted, and it is the
/// quieter of the two. A `code:` entry names production machinery, so the
/// existence check is the same one — the prefix only says which half of the
/// plan's sentence the entry is.
#[test]
fn every_test_named_as_keeping_a_promise_is_in_the_tree() {
	for promise in registry() {
		for entry in &promise.covers {
			let entry = entry.strip_prefix(MACHINERY).unwrap_or(entry);
			let (file, name) = match entry.split_once(':') {
				Some((f, n)) => (f, Some(n)),
				None => (entry, None),
			};
			let path = repo(file);
			assert!(
				path.exists(),
				"#{} names {file} as keeping it, and that file is gone",
				promise.n
			);
			// A whole file is a legitimate reference (a suite keeps a promise).
			// A named test has to actually be in it.
			if let Some(name) = name {
				let text = fs::read_to_string(&path).unwrap_or_default();
				assert!(
					text.contains(name),
					"#{} names '{name}' in {file}, and it isn't there. A rename \
					 that unhooks a promise from its test is the bug this file \
					 exists to catch",
					promise.n
				);
			}
		}
	}
}

/// A pending entry has to say what would make it reachable. "Not tested yet" is
/// a note; "not tested yet *because X, unblocked by Y*" is a plan. The lane
/// scripts already hold this line (`fed_pending`), and it is worth holding here
/// for the same reason.
#[test]
fn every_named_absence_says_what_would_close_it() {
	for promise in registry() {
		for gap in &promise.pending {
			assert!(
				gap.len() > 40,
				"#{}'s pending entry {gap:?} is too short to carry a reason and an \
				 unblocker",
				promise.n
			);
			let says_why = ["because", "no ", "nothing", "unbuilt", "has no", "does not"]
				.iter()
				.any(|w| gap.to_lowercase().contains(w));
			let says_how = ["unblock", "needs", "once ", "when ", "would "]
				.iter()
				.any(|w| gap.to_lowercase().contains(w));
			assert!(
				says_why && says_how,
				"#{}'s pending entry has to name both the reason and the thing that \
				 would close it: {gap:?}",
				promise.n
			);
		}
	}
}

/// The plan's own five walkthroughs, each with a lane. The plan calls
/// walkthrough 5 *"the design's acid test"*, and it had none — while
/// `scripts/fed.nu` already wrote its camping Pi into the doc, so the lane had
/// the fixture and skipped the test.
#[test]
fn every_failure_walkthrough_in_the_plan_has_a_lane() {
	let plan = read("docs/talebox_plan.md");
	let section = plan
		.split("## Failure walkthroughs")
		.nth(1)
		.expect("the plan should have a '## Failure walkthroughs' section")
		.split("\n## ")
		.next()
		.unwrap();
	let numbered: Vec<u64> = section
		.lines()
		.filter_map(|line| line.trim_start().split_once(". "))
		.filter(|(_, rest)| rest.starts_with("**"))
		.filter_map(|(n, _)| n.parse().ok())
		.collect();
	assert!(
		numbered.len() >= 5,
		"found {} walkthroughs in the plan; the parser has drifted",
		numbered.len()
	);

	let lanes = read("scripts/test.nu");
	for n in numbered {
		assert!(
			lanes.contains(&format!("fed_walk_{n}")),
			"the plan's walkthrough {n} has no lane in scripts/test.nu. A \
			 walkthrough that exists only in prose is the design's acid test run \
			 by nobody"
		);
	}
}

/// The seam the plan describes as temporary, pinned so it cannot stay temporary
/// quietly. `Ceremony::with_wire` is documented in three places as the handover
/// the `talebox` bin performs, and no production code calls it — which is
/// promise 5's key delivery, silently absent.
#[test]
fn the_handover_the_plan_documents_has_a_caller_outside_its_own_tests() {
	let callers = [
		"slepau/auth/src/serve.rs",
		"slepau/talebox/src/serve.rs",
		"slepau/talebox/src/main.rs",
	];
	// Comments stripped, because this test passed on `auth/src/serve.rs`'s own
	// doc comment describing the handover — which is the exact failure mode it
	// exists to catch, one level up: prose standing in for a call site.
	let handed_over = callers.iter().any(|rest| {
		read(rest)
			.lines()
			.map(str::trim_start)
			.filter(|line| !line.starts_with("//"))
			.any(|line| line.contains("with_wire"))
	});
	assert!(
		handed_over,
		"`Ceremony::with_wire` is called only from auth's own tests, so \
		 `Ceremony::wired()` is always false in the shipped binary, \
		 `Approved.delivered` is always false, the admin screen always tells a \
		 family to copy doc.json by hand, and every peer-fencing flip requires \
		 --dead. The plan documents this as a seam; nothing made it fail while it \
		 stayed open"
	);
}
