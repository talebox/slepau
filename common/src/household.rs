//! **The household's clock** — the zone every cut the box makes belongs to.
//!
//! The doctrine is three rules, and this module is the third. An instant is
//! rendered in the *reader's* zone (`web/apps/tavla/lib/time.js::day_of`, and
//! `web/apps/kurji/librarian.js::taken_label` for a record). A day somebody
//! typed is a *day*, not an instant (`web/apps/kurji/librarian.js::is_day`).
//! And a cut the **box** makes — *what time is it*, *which month does this
//! file under* — is the **household's**.
//!
//! Why the third was missing: the services run with no `TZ`, so `chrono::Local`
//! **is** UTC while the household lives in EDT. The host's `date` says
//! `Sat Oct 3 21:xx EDT 2026` and the box's own lines say `2026-10-04T01:xxZ`:
//! a picture the box drew at 20:21 local was stored with `taken` at 00:21 on
//! the 4th, and `slepau/tavla/src/proxy.rs::current_time_context` told the
//! model *"the local time is Oct 4, 1am"* to somebody still living on the 3rd
//! (the owner's report, 2026-10-04). The web greets a person from their own
//! device clock, so the two screens disagreed about the same evening.
//!
//! **The fact is the knob `household.zone`** (`config/knobs.toml`, a household
//! row like the models list: one answer, every service). Empty — its shipped
//! default — means **the machine's own zone**, read the way `chrono::Local`
//! reads it (`iana_time_zone::get_timezone`: `TZ`, then `/etc/localtime`).
//! **No zone name is written in code**: `Tz::UTC` is only what is left when the
//! machine's own cannot even be named, and that is a line in the log and not a
//! silence.

use chrono::{DateTime, Datelike, TimeZone, Utc};
/// A zone, named — re-exported so a caller can write a household clock into its
/// own signature (`slepau/samn` has no `chrono-tz` of its own) without a second
/// spelling of what this module hands back.
pub use chrono_tz::Tz;
use log::error;

use crate::knobs;

/// The knob this module is the reader of. Named here so the one spelling lives
/// in one place, the way `slepau/auth/src/knobs.rs::LASTS` does for its own.
pub const ZONE: &str = "household.zone";

/// **The zone this house keeps**, as a *named* zone.
///
/// Named rather than an offset, because an offset is the offset **now**: a
/// December photograph filed by July's −4 is an hour out, and `chrono::Local`'s
/// own `FixedOffset` has no history to ask.
pub fn zone() -> Tz {
	zone_of(
		&knobs::text(ZONE),
		iana_time_zone::get_timezone().ok().as_deref(),
	)
}

/// [`zone`] over the two facts it reads, handed in — the rule with no knob file
/// and no machine under it, for the same reason `knobs::resolve_from` takes its
/// rows and its environment as arguments.
pub fn zone_of(setting: &str, machine: Option<&str>) -> Tz {
	let named = |name: &str| name.trim().parse::<Tz>().ok();
	let wanted = setting.trim();
	if !wanted.is_empty() {
		if let Some(tz) = named(wanted) {
			return tz;
		}
		// A keeper's typo is a line in the log, never a panic on a turn's path
		// and never a silent move of the family's day back onto UTC: what is
		// underneath — the machine's own — is what runs.
		error!(
			"`{ZONE}` is '{wanted}', which is not an IANA zone name — reading the machine's own."
		);
	}
	machine.and_then(named).unwrap_or_else(|| {
		error!("This machine's own zone can't be named — reading UTC. Set `{ZONE}`.");
		Tz::UTC
	})
}

/// What the household's clock says now.
pub fn now() -> DateTime<Tz> { Utc::now().with_timezone(&zone()) }

/// An instant **on a given clock** — the same reading [`now`] takes, with the
/// instant handed in. This is what makes the third rule testable: a cell hands
/// a zone in and shows one instant as two days, the way
/// `web/apps/tavla/lib/time.js::stamp` takes `now` rather than reading it.
pub fn at(zone: Tz, secs: u64) -> DateTime<Tz> {
	i64::try_from(secs)
		.ok()
		.and_then(|secs| Utc.timestamp_opt(secs, 0).single())
		.unwrap_or(DateTime::<Utc>::MIN_UTC)
		.with_timezone(&zone)
}

/// The civil day an instant falls on **on a given clock** — the box-side twin of
/// `web/apps/kurji/librarian.js::day_of`, and the cut
/// `slepau/lanli/src/db/facts.rs::keys_of` files a month under.
///
/// A caller decides *which* clock from what it is cutting, and that is the whole
/// of the doctrine: an instant — a record the box made, a stamp a machine wrote
/// — is the household's, while a wall-clock date (a camera's `DateTimeOriginal`,
/// a date in a filename, a day somebody picked) is **read as written**, which is
/// what `smuni::rules::civil_ymd` already is.
pub fn civil(zone: Tz, secs: u64) -> (i32, u32, u32) {
	let at = at(zone, secs);
	(at.year(), at.month(), at.day())
}

/// The regions a zone name is written under — the tz database's own ten, and
/// the filter [`zones`] offers by. Alphabetical, which is also the order a
/// `<select>`'s groups come out in.
const REGIONS: [&str; 10] = [
	"Africa",
	"America",
	"Antarctica",
	"Arctic",
	"Asia",
	"Atlantic",
	"Australia",
	"Europe",
	"Indian",
	"Pacific",
];

/// **The zone names this box can be on** — the tz database `chrono-tz` compiled
/// in, which is the set [`zone_of`] parses, so a name the settings page offers
/// is a name the box will honour.
///
/// **The aliases are left out**: `US/Eastern`, `Japan`, `PRC`, `Factory`,
/// `Etc/GMT+5` — one zone under a second name, and the tz database keeps them
/// for old software, not for a person picking where they live. What is offered
/// is the ten regions plus `UTC`.
///
/// Nothing is *refused* for being an alias: [`knows`] is the question a **value**
/// is asked, and a machine whose `/etc/localtime` says `US/Eastern` is on the
/// same clock as `America/New_York`. A list is a thing to pick from; a parse is
/// the thing the box can be on.
pub fn zones() -> Vec<&'static str> {
	let mut out: Vec<&'static str> = chrono_tz::TZ_VARIANTS
		.iter()
		.map(|tz| tz.name())
		.filter(|name| match name.split_once('/') {
			Some((region, _)) => REGIONS.contains(&region),
			None => *name == "UTC",
		})
		.collect();
	out.sort_unstable();
	out
}

/// Would this box honour this name? The parse, and not [`zones`]: a keeper who
/// types an alias is naming a clock the box keeps.
pub fn knows(name: &str) -> bool { name.trim().parse::<Tz>().is_ok() }

#[cfg(test)]
mod tests;
