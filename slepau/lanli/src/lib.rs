//! lanli — the librarian (`docs/lanli.md`): derivable meaning over the
//! household's bytes. The founding division of labor, enforced here:
//!
//! > media states facts about bytes; lanli derives meaning from facts.
//!
//! lanli reads kurji's facts through views (its service token,
//! `lanli:read`), runs the deterministic rules of tiers 0–1 over them,
//! and serves the result back as facet views any app can render —
//! `by-date/`, `by-kind/` — scoped at query time to what the asker's own
//! token can read. The look, the listen and the big model's descriptions
//! sit on top, still zero cloud: text goes — through kurji's size-capped
//! byte lease, the one narrow exception to "never holds a byte", counted
//! and size-capped — to the household embeddings endpoint, and near-dups
//! cluster by stem and cosine. Every judgment is cached by input hash,
//! every call budgeted and metered. The look shows each photo once to the
//! small model for a caption and tags; told facts keep what people said in
//! their own words;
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
pub mod test_env;
pub mod told;
pub mod when;
pub mod witness;

/// `LANLI_<NAME>`, else `<NAME>` — [`common::conf::Conf`]'s rule.
pub(crate) fn var(name: &str) -> Option<String> { Conf::var(serve::SERVICE, name) }

/// Where lanli's vector sidecars live: `<home>/cache/lanli/`
/// ([`common::home::cache`]). Derived bytes — a rebuild at inference cost —
/// so a deletion cannot hurt and "what may go on a full disk" is one
/// folder's answer. The models' own names are composed inside it
/// ([`smuni::vectors::VectorFile::in_dir`]), and the compaction's scratch
/// keeps them company: the rename it ends with never crosses a filesystem.
///
/// **`pub` since the read path moved** (`docs/lanli_plan.md` §5.2): the
/// doors that hand [`crate::db::DB::members`] its vectors are kurji's now,
/// and the sidecar's folder stays one definition rather than a path
/// composed twice. The artifacts themselves follow the store in stage 3.
pub fn vectors_dir() -> std::path::PathBuf { common::home::cache("lanli") }

/// Key files for the tokens a sibling's doors take — [`auth::validate::KP`]
/// panics without them, and a fresh clone has none. tavla grows its own for
/// the same reason (`tavla::lifecycle`): auth's `test_env` is `pub(crate)`
/// over there. Sessions are not minted with this pair any more: the box
/// key and record behind a member's cookie live in [`test_env`].
///
/// **`pub`, not `cfg(test)`**, since the store moved
/// (`docs/lanli_plan.md` §5.1): the doors that mint a member's cookie are
/// kurji's now, and kurji's `cfg(test)` lanes reach this fixture through
/// the dependency rather than growing a second copy of it. Nothing in a
/// running box calls either function.
///
/// **One pair per test process, in that process's own home.** A shared
/// folder had every process of a nextest run (one process per test,
/// docs/testing.md) rewriting the pair the others were signing with: two
/// `Once`s writing two pairs can still interleave — `public.k` from the
/// second, `secret.k` from the first — and `KP` then holds halves of
/// different keys for the life of the process, so every token it signs
/// verifies against nothing and every door reads the asker as `public`.
/// [`common::test_env::own_home`] is what makes the home this process's own,
/// and it runs first so both files land inside it.
pub fn test_keys() {
	static ONCE: std::sync::Once = std::sync::Once::new();
	ONCE.call_once(|| {
		common::test_env::own_home();
		auth::keys::generate(true).expect("the process's own home takes a key pair");
	});
}

/// Where media listens, if this box knows: `LANLI_KURJI_URL`, `KURJI_URL`
/// (the one binary's config and the stack set it), else `KURJI_SOCKET`
/// dressed as a loopback URL. `None` means there are no facts to read —
/// the librarian idles instead of erroring.
pub fn kurji_url() -> Option<String> {
	var("KURJI_URL").or_else(|| {
		var("KURJI_SOCKET").map(|v| format!("http://{}", v.replace("0.0.0.0", "127.0.0.1")))
	})
}
