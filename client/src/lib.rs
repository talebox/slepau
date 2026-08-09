//! The Talebox client core.
//!
//! Everything the app needs to talk home, and nothing that only a server
//! needs: no axum, no tower, no hyper — this crate builds for Android.
//!
//! - [`proto`] — the wire types + codec, shared with every service
//!   (`common::socket` re-exports them).
//! - [`journal`] — writes land here first, always. Online is just a
//!   journal that drains instantly.
//! - [`cache`] — last-known views/values, served instantly on open, with
//!   the journal overlaid on top so pending edits are visible.
//! - [`demote`] — an ex-owner that comes back after a failover replays
//!   its divergent tail through that same journal: fast-forwards and
//!   conflict copies, never a silent loss (failure walkthrough 4).
//! - [`union`] — the one verb that moves entries *between* journals, so a
//!   write no longer needs the socket its author happened to be holding.
//! - [`conn`] — the one connection to the configured home node.
//! - [`upload`] — media uploads: bytes in a spool, a reference in the
//!   journal, drained over HTTP.
//! - [`secret`] — where the one token lives.

pub mod cache;
pub mod demote;
pub mod journal;
pub mod secret;
#[cfg(test)]
mod test_env;
pub mod union;
pub mod upload;

#[cfg(feature = "conn")]
pub mod conn;
pub mod proto;
