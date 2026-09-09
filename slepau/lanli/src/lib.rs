//! lanli — the librarian (`docs/lanli.md`): derivable meaning over the
//! household's bytes. The founding division of labor, enforced here:
//!
//! > media states facts about bytes; lanli derives meaning from facts.
//!
//! lanli reads kurji's facts through views (its service token,
//! `lanli:read`), runs the deterministic rules of tiers 0–1 over them,
//! and serves the result back as facet views any app can render —
//! `by-date/`, `by-kind/` — scoped at query time to what the asker's own
//! token can read. Tiers 2–3 sit on top, still zero cloud: ambiguous
//! directory *listings* (never contents) go to the household model,
//! text goes — through kurji's size-capped byte lease, the one narrow
//! exception to "never holds a byte", counted and size-capped — to the
//! household embeddings endpoint, and near-dups cluster by stem and
//! cosine. Every judgment is cached by input hash, every call budgeted
//! and metered. The look shows each photo once to the small model for a
//! caption and tags; told facts keep what people said in their own words;
//! search ranks the asker's contents over all of it. Everything it
//! derives is recomputable: a lost savefile is a re-sweep plus one
//! semantic pass, never a loss — except what people told it, which rides
//! the savefile whole — and a lanli with no model configured is still
//! useful (the deterministic tiers and the stem clusters spend zero
//! tokens, forever).
//!
//! The portable half of all that is [`smuni`] (`docs/smuni.md`) — the
//! floor rules, the near-dup ladder, the vector sidecar and the
//! discipline a judgment cache keeps, as a library with no door and no
//! state. What stays here is the household: the sweep, the groups, the
//! budgets, the doors, and every prompt contract.

// `serve` and friends say `use lanli::…`, which inside the crate resolves
// only through this alias — same shape as media/auth.
extern crate self as lanli;

use common::conf::Conf;

pub mod about;
pub mod arrivals;
pub mod db;
pub mod ends;
pub mod groups;
pub mod hear;
pub mod judge;
pub mod look;
pub mod near;
pub mod pass;
pub mod profile;
pub mod resolve;
pub mod rhythm;
pub mod search;
pub mod serve;
pub mod socket;
pub mod sweep;
pub mod tier2;
pub mod told;
pub mod when;

/// `LANLI_<NAME>`, else `<NAME>` — [`common::conf::Conf`]'s rule.
pub(crate) fn var(name: &str) -> Option<String> { Conf::var(serve::SERVICE, name) }

/// Where media listens, if this box knows: `LANLI_KURJI_URL`, `KURJI_URL`
/// (the one binary's config and the stack set it), else `KURJI_SOCKET`
/// dressed as a loopback URL. `None` means there are no facts to read —
/// the librarian idles instead of erroring.
pub fn kurji_url() -> Option<String> {
	var("KURJI_URL").or_else(|| {
		var("KURJI_SOCKET").map(|v| format!("http://{}", v.replace("0.0.0.0", "127.0.0.1")))
	})
}
