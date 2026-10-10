//! lanli — **the library**, not the listener (`docs/lanli_plan.md` §2).
//!
//! The founding division of labor, unchanged:
//!
//! > media states facts about bytes; lanli derives meaning from facts.
//!
//! What changed in stage 3 is where the deriving *runs*: the loop is
//! kurji's task now (`kurji::derive`), the store is kurji's, and the
//! listener, its routes, its governor and its knobs row are gone.
//!
//! What is left here is the **ask** and the read half's vocabulary:
//!
//! - the prompt contracts — [`look`] at a picture, [`hear`] at a sound,
//!   [`judge`] at a pile, and the embeddings the cluster ladder reads;
//! - the reply parse, and the refusal **names** a model's no earns, so a
//!   model that says no is a row with a reason and never a retry loop;
//! - the cap→row resolution ([`common::models::ask`]) every job's binding
//!   goes through, and the names those bindings answer under;
//! - the meaning vocabulary the read half is written in — [`resolve`],
//!   [`near`], [`search`], [`about`], [`groups`], [`told`], [`profile`],
//!   [`labels`] — answered by kurji's views over rows kurji owns.
//!
//! **What is not here, and why.** The *wire* — a status read as a refusal
//! or a stall, a garbled body, a silence, and the per-call deadline that
//! bounds one — stayed with the loop in kurji (`kurji::derive::pass`),
//! because a door's own failures are the door owner's business once the
//! door is kurji's. And the loop's spend policy (which candidate to ask,
//! what to cache, when to give a model room) is the task's, not a
//! contract's.
//!
//! **It takes X and returns Y.** X is the thing itself: bytes, a slice,
//! words. Never a `b3`, never a fetch. The mind does not know kurji's
//! doors, holds no token and scopes nothing by owner.
//!
//! **It holds nothing.** No spine, no cache of its own, no clock: a
//! judgment it computed is a row kurji writes, and the next ask finds it
//! there or asks again. Losing the mind costs warmth, never knowledge.
//!
//! **`models.*` is the switch.** Unset already means *no mind for this
//! capability*; after stage 3 it is the whole of the removability story —
//! the `lanli` cargo feature is gone with the router it gated.

// `db` and friends say `use lanli::…`, which inside the crate resolves
// only through this alias — same shape as media/auth.
extern crate self as lanli;

use common::conf::Conf;

pub mod about;
pub mod arrivals;
pub mod caps;
pub mod db;
pub mod groups;
pub mod hear;
pub mod judge;
pub mod labels;
pub mod look;
pub mod near;
pub mod profile;
pub mod resolve;
pub mod rhythm;
pub mod search;
pub mod test_env;
pub mod told;
pub mod when;

/// The library's service name — the union intake's own
/// (`slepau/kurji/src/library.rs`, `FactsFace::SERVICE`) and the name the
/// pre-stage-3 service token carried. It survives the listener because the
/// dataset does: a box's facts face answers under it.
pub const SERVICE: &str = "lanli";

/// `LANLI_<NAME>`, else `<NAME>` — [`common::conf::Conf`]'s rule. What is
/// left of the environment is plumbing: the lease's own cap.
pub(crate) fn var(name: &str) -> Option<String> { Conf::var(SERVICE, name) }

/// Where lanli's vector sidecars live: `<home>/cache/lanli/`
/// ([`common::home::cache`]). Derived bytes — a rebuild at inference cost —
/// so a deletion cannot hurt and "what may go on a full disk" is one
/// folder's answer. The models' own names are composed inside it
/// ([`smuni::vectors::VectorFile::in_dir`]), and the compaction's scratch
/// keeps them company: the rename it ends with never crosses a filesystem.
///
/// **Stage 3 leaves this path where it is, and says so.** The sidecar is
/// still one file per model with the offsets in the rows; making each of
/// them a *version* of its record — counted by the cache budget, evicted
/// and removed with the record (`docs/lanli_plan.md` §3's artifacts
/// bullet) — is named here as still owed, because it is a change to what
/// the offsets point at, not a change of folder.
pub fn vectors_dir() -> std::path::PathBuf { common::home::cache("lanli") }

/// Key files for the tokens a sibling's doors take — [`auth::validate::KP`]
/// panics without them, and a fresh clone has none. tavla grows its own for
/// the same reason (`tavla::lifecycle`): auth's `test_env` is `pub(crate)`
/// over there. Sessions are not minted with this pair any more: the box
/// key and record behind a member's cookie live in `kurji::test_env`.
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
