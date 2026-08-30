//! lanli — the librarian (`docs/lanli.md`): derivable meaning over the
//! household's bytes. The founding division of labor, enforced here:
//!
//! > media states facts about bytes; lanli derives meaning from facts.
//!
//! lanli never holds a byte. It reads media's facts through views (its
//! service token, `lanli:read`), runs the deterministic rules of tiers
//! 0–1 over them, and serves the result back as facet views any app can
//! render — `by-date/`, `by-kind/` — scoped at query time to what the
//! asker's own token can read. Everything it knows is recomputable: a
//! lost savefile is a re-sweep, never a loss. Zero LLM calls in v1.

// `serve` and friends say `use lanli::…`, which inside the crate resolves
// only through this alias — same shape as media/auth.
extern crate self as lanli;

use common::conf::Conf;

pub mod db;
pub mod ends;
pub mod rules;
pub mod serve;
pub mod socket;
pub mod sweep;

/// `LANLI_<NAME>`, else `<NAME>` — [`common::conf::Conf`]'s rule.
pub(crate) fn var(name: &str) -> Option<String> { Conf::var(serve::SERVICE, name) }

/// Where media listens, if this box knows: `LANLI_MEDIA_URL`, `MEDIA_URL`
/// (the one binary's config and the stack set it), else `MEDIA_SOCKET`
/// dressed as a loopback URL. `None` means there are no facts to read —
/// the librarian idles instead of erroring.
pub fn media_url() -> Option<String> {
	var("MEDIA_URL").or_else(|| {
		var("MEDIA_SOCKET").map(|v| format!("http://{}", v.replace("0.0.0.0", "127.0.0.1")))
	})
}
