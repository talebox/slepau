//! The allocator's two knobs (docs/ram.md, Lane A).
//!
//! The ratchet the RAM investigation measured — lanli 4.33 → 7.25 GB in
//! 45 min, kurji 2013 → 2962 MB in 6 min, neither returning — is glibc
//! arena *retention*, not live data. A service runs ~15 threads; glibc
//! hands each a per-thread arena; every arena keeps the high-water of the
//! transients that passed through it. Corpus-sized transients therefore
//! don't just cost their peak once, they cost it forever.
//!
//! Two moves, both in code so no lane has to remember an env var:
//!
//! - [`tune`] caps the arena count ([`M_ARENA_MAX`] = 2) — the peaks have
//!   two places to hide instead of fifteen.
//! - [`trim`] hands the freed pages back to the kernel after the big
//!   cycles (a seal, a sweep's landing, a save).
//!
//! Neither is the fix. Lanes S, L and K remove the transients that make
//! retention matter; these two make what remains honest. Both are no-ops
//! off linux-gnu, and both are safe to call from anywhere.

/// Cap glibc's per-thread arenas so a transient's peak has two places to
/// hide instead of one per thread.
///
/// Call it as early as a service can — `common::node::solo` and
/// `talebox`'s `main` do, which covers every binary this repo ships.
/// `M_ARENA_MAX` is a ceiling on arenas glibc will *create*, and threads
/// bind to an arena on their first contended allocation, so "early" only
/// has to beat the first big allocation, not the runtime's thread spawn.
///
/// A no-op on musl, macOS and Windows: `mallopt` is a glibc extension and
/// the other allocators don't have this failure mode.
pub fn tune() {
	#[cfg(all(target_os = "linux", target_env = "gnu"))]
	{
		// SAFETY: `mallopt` takes two ints and touches only the allocator's
		// own tunables. It is documented as safe to call at any point.
		unsafe {
			libc::mallopt(libc::M_ARENA_MAX, 2);
		}
	}
}

/// Return free arena pages to the kernel — a few milliseconds, off the hot
/// path, after a cycle that allocated a lot and freed it again.
///
/// The call sites are the big cycles by name: a completed seal (both
/// backup loops), `absorb_sweep`'s landing, `save_db`. Anywhere else and
/// it is either noise or a hot-path cost; the rule is *after* the peak,
/// never during it.
///
/// A no-op off linux-gnu, like [`tune`].
pub fn trim() {
	#[cfg(all(target_os = "linux", target_env = "gnu"))]
	{
		// SAFETY: `malloc_trim` walks the allocator's own free lists and
		// `madvise`s what it can. Nothing live is touched.
		unsafe {
			libc::malloc_trim(0);
		}
	}
}
