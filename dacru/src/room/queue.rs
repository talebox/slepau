//! A journal and its spool, and the one drainer that empties them.
//!
//! Empty on purpose. **T3a** fills it: `SpooledQueue`, the `Carry` trait
//! and one `drain` loop with one backoff and one sweep discipline — the
//! tree drainer's shape, which computes a path under the queue lock and
//! streams the bytes outside it rather than reading a whole photo while
//! every other syscall waits (D2/R3/P5).
