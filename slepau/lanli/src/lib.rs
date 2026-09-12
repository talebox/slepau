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
pub mod relay;
pub mod resolve;
pub mod rhythm;
pub mod search;
pub mod serve;
pub mod socket;
pub mod sweep;
#[cfg(test)]
pub(crate) mod test_env;
pub mod tier2;
pub mod told;
pub mod when;

/// `LANLI_<NAME>`, else `<NAME>` — [`common::conf::Conf`]'s rule.
pub(crate) fn var(name: &str) -> Option<String> { Conf::var(serve::SERVICE, name) }

/// Key files for the tokens the tests mint — `auth::validate::KP` panics
/// without them, and a fresh clone has none. tavla grows its own for the
/// same reason (`tavla::lifecycle`): auth's `test_env` is `pub(crate)`
/// over there. Sessions are not minted with this pair any more: the box
/// key and record behind a member's cookie live in [`test_env`].
///
/// **One pair per test process**, which is why it lives here and not in
/// each test module. The pair goes in this process's own leaf under the
/// repo's gitignored `.tmp/test_lanli_keys`
/// ([`common::test_env::process_dir`], the same folder [`test_env::init`]
/// fills): a fixed path had every process of a nextest run (one process per
/// test, docs/testing.md) rewriting the pair the others were signing with.
/// Two `Once`s writing two pairs can still interleave — `K_PUBLIC` from the
/// second, `K_SECRET` from the first — and `KP` then holds halves of
/// different keys for the life of the process: every token it signs verifies
/// against nothing, and every door reads the asker as `public`.
#[cfg(test)]
pub(crate) fn test_keys() {
	static ONCE: std::sync::Once = std::sync::Once::new();
	ONCE.call_once(|| {
		use pasetors::{
			keys::{AsymmetricKeyPair, Generate},
			version4::V4,
		};
		let dir = test_keys_dir();
		let kp = AsymmetricKeyPair::<V4>::generate().unwrap();
		std::fs::write(dir.join("public.k"), kp.public.as_bytes()).unwrap();
		std::fs::write(dir.join("secret.k"), kp.secret.as_bytes()).unwrap();
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("K_PUBLIC", dir.join("public.k")) };
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("K_SECRET", dir.join("secret.k")) };
	});
}

/// The one `.tmp/test_lanli_keys/<pid>-<start>/` folder this test process
/// owns — shared by [`test_keys`] and [`test_env::init`], so the token
/// keypair, the node key and the record always land together. One tag, one
/// folder per process; the next run of either sweeps it once this process is
/// gone (one process per test under nextest, docs/testing.md).
#[cfg(test)]
pub(crate) fn test_keys_dir() -> std::path::PathBuf {
	common::test_env::process_dir("test_lanli_keys")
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
