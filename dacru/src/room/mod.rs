//! What every room shares: the trait `fs.rs` dispatches, the one
//! `Meta`/`Entry`, the inode mint, the errand desk, the byte buffers and
//! the freshness ladder.
//!
//! Empty on purpose. **T2c** fills it — the `Room` trait, `Meta`/`Entry`
//! moved out of `hosts.rs`, `Mint` with its overflow assert and the
//! `route_bit` that replaces five hand-maintained exclusion masks, `Hold`,
//! `fault_in`, `read_at` and the errno helpers (D1).

pub mod queue;
