//! The third rule, pinned: **one instant, two clocks, two days.**
//!
//! Every cell hands its zone in (`zone_of`, `at`, `civil`), so none of them
//! depends on the machine this test runs on — a box in UTC and a laptop in
//! Auckland run the same cells to the same answers.

use chrono::{Offset, Timelike};
use serde_json::json;

use super::*;
use crate::knobs as knob_table;

/// `2026-10-04T01:20:00Z` — the box's own line for the owner's evening. The
/// host's `date` said `Sat Oct 3 21:20 EDT 2026` while the box said the 4th.
const BOX_SAID: u64 = 1_791_076_800;

fn ny() -> Tz { "America/New_York".parse().expect("a zone every tzfile has") }

/// **The rule this module exists for**: the same instant is the 3rd at nine in
/// the evening where the family lives, and the 4th at one in the morning on
/// UTC's clock — the disagreement the model was answering into.
#[test]
fn one_instant_is_two_days_and_two_hours_in_two_zones() {
	assert_eq!(civil(ny(), BOX_SAID), (2026, 10, 3));
	assert_eq!(civil(Tz::UTC, BOX_SAID), (2026, 10, 4));
	assert_eq!(at(ny(), BOX_SAID).hour(), 21);
	assert_eq!(at(Tz::UTC, BOX_SAID).hour(), 1);
}

/// **The zone is named, not the offset now.** A zone read off `chrono::Local`
/// as a `FixedOffset` would file a December photograph by July's −4; a named
/// zone carries the history that makes one month's offset the wrong one for
/// another's.
#[test]
fn a_named_zone_carries_its_own_history() {
	let jan = 1_767_225_600; // 2026-01-01T00:00:00Z
	let jul = 1_782_864_000; // 2026-07-01T00:00:00Z
	assert_eq!(at(ny(), jan).offset().fix().local_minus_utc(), -5 * 3600);
	assert_eq!(at(ny(), jul).offset().fix().local_minus_utc(), -4 * 3600);
}

/// The knob's own shape: it exists in the table, and **its default is empty**,
/// which is the one spelling of *the machine's own zone*. A build that shipped
/// a zone name here would be a house pinned to somebody else's clock.
#[test]
fn the_default_is_the_machines_own_and_not_a_zone_name() {
	let knob = knob_table::schema()
		.of(ZONE)
		.expect("config/knobs.toml is where the fact lives");
	assert_eq!(knob.default, json!(""), "empty means the machine's own");
	// **A pick, and never a field**: the names are the box's own tz database
	// (`zones`), so a keeper picks a clock instead of spelling one and a typo
	// cannot move the family's day.
	assert_eq!(knob.kind, knob_table::Kind::Zone);
}

/// **The list the page offers is the list the box honours, minus the aliases.**
/// Every name offered parses (so the settings door can never offer one the
/// reader would log about), the list is sorted and has no repeats (a `<select>`
/// built from it is stable), the aliases are out (`US/Eastern` is
/// `America/New_York` under an old name — but *settable*, because a machine's
/// own `/etc/localtime` says exactly that, which is what `knows` is for), and
/// `UTC` is the one name with no region.
#[test]
fn the_offered_list_is_the_boxes_and_has_no_aliases() {
	let zones = zones();
	// Not a hand-written list: the tz database chrono-tz was built with. Every
	// zone-prefixed name of it is here, so a house in any city can pick itself.
	// 490 on tzdata 2024b — the whole database minus the aliases. What the
	// floor is *for*: a build that stopped reading `TZ_VARIANTS` would offer a
	// handful or none, and a house in Wellington would have no row to pick.
	assert!(
		zones.len() > 400,
		"{} zones offered — the database is not being read",
		zones.len()
	);
	assert!(zones.windows(2).all(|w| w[0] < w[1]), "sorted and unique");
	for name in &zones {
		assert!(knows(name), "{name} is offered and cannot be parsed");
		match name.split_once('/') {
			// `UTC` is the one clock that is nobody's region — and the one name
			// this list carries that the tz database writes without a slash.
			None => assert_eq!(*name, "UTC", "{name} is offered under no region"),
			Some((region, city)) => assert!(
				REGIONS.contains(&region) && !city.is_empty(),
				"{name} is offered under a region the page has no group for"
			),
		}
	}
	assert!(zones.contains(&"America/New_York"), "the house's own");
	assert!(!zones.contains(&"US/Eastern"), "an alias is not offered");
	assert!(
		!zones.contains(&"Factory"),
		"nor is the tz database's litter"
	);

	// …and the parse is a different question from the offer: what a machine
	// reports, a keeper may type.
	assert!(knows("US/Eastern") && knows("UTC") && knows("Etc/GMT+5"));
	assert!(!knows("Nowhere/Else") && !knows("") && !knows("  "));
}

/// A keeper's word wins over the machine's, and only a word that *names* a zone
/// does: whitespace is the default, and a typo falls back to the machine's own
/// rather than to anything this file chose.
#[test]
fn a_keepers_word_wins_and_a_typo_falls_back_to_the_machine() {
	assert_eq!(
		zone_of("Asia/Tokyo", Some("America/New_York")),
		Tz::Asia__Tokyo
	);
	assert_eq!(zone_of("  ", Some("America/New_York")), ny(), "unset");
	assert_eq!(zone_of("Nowhere/Else", Some("America/New_York")), ny());
	assert_eq!(zone_of("", Some("America/New_York")), ny());
}

/// With no name for the machine's own zone at all — the last resort, and the
/// only place this crate says `UTC` — a clock is still answered.
#[test]
fn an_unnamable_machine_is_utc() {
	assert_eq!(zone_of("", None), Tz::UTC);
	assert_eq!(zone_of("Nowhere/Else", None), Tz::UTC);
}

/// **A machine's own zone is a backward link more often than not** — this
/// host's `/etc/localtime` points at `US/Eastern`, and iana-time-zone (the
/// crate `chrono::Local` callers read) reports exactly that name. A build that
/// cannot parse the links would move a house silently onto UTC while the log
/// blamed a typo, so the aliases the tz database keeps are pinned here.
#[test]
fn the_links_a_machine_reports_are_names_too() {
	for name in [
		"US/Eastern",
		"Europe/Kiev",
		"Asia/Calcutta",
		"Canada/Eastern",
	] {
		assert_ne!(zone_of(name, None), Tz::UTC, "{name}");
	}
	assert_eq!(zone_of("America/New_York", None).name(), "America/New_York");
}
