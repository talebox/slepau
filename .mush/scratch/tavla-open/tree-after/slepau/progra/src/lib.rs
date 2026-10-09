//! progra — refs + objects over the anchor. A shim, deliberately; see
//! `docs/talebox_plan.md` ("### progra").
//!
//! v1 is the honest shim over what exists today: a repo is preserved as a
//! git **bundle** anchored in kurji (born `kept`, the pushing user's own
//! attic record — `docs/anchor.md`, the birth semantic), its refs are a
//! small journaled dataset here, and a claim (`/claims/progra`) keeps the
//! bytes alive through the reference registry. Pool-native objects are a
//! later chapter; nothing here waits for them.

pub mod anchor;
pub mod bundle;
pub mod db;
pub mod ends;
pub mod relay;
pub mod serve;
