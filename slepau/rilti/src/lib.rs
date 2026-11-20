//! rilti, as a library — so the `talebox` bin can mount its router.
//!
//! The listening (`docs/rilti.md`). Slice 1 is the shelf: one door and a pure
//! grouping. Slice 2 is the playing: a play is a fact, kept in the box's own
//! spine and folded on read. Slice 3 is what's next: one pure ranker over that
//! history, and the door that asks it.

pub mod ends;
pub mod play;
pub mod playlist;
pub mod rank;
pub mod relay;
pub mod serve;
pub mod shelf;
pub mod spine;
pub mod suggest;
