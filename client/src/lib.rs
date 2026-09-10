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
//! - [`pocket`] — the freshness that rides back: registers, mint-requests,
//!   envelopes and wanted payload bytes, carried between nodes by whoever
//!   drove to town.
//! - [`envelope`] — values sealed to a device key, so bearer secrets can
//!   ride a pocket that cannot spend them.
//! - [`conn`] — the one connection to the configured home node.
//! - [`upload`] — media uploads: bytes in a spool, a reference in the
//!   journal, drained over HTTP.
//! - [`batch`] — many small things per request: the ingest doors' have /
//!   blobs / tree, bounded, retried, idempotent by content address.
//! - [`media`] — one file per request, the other way in: the drop door a
//!   bulk import (dacru's Takeout reader) crosses one photo at a time,
//!   streamed off disk, with the session renewed under it when it runs out
//!   mid-run.
//! - [`hosts`] — the tree read client: how a mount walks the `hosts/`
//!   provenance trees and faults bytes in.
//! - [`facets`] — the facet view client: how a mount renders lanli's
//!   derived rooms (`by-date/`, `by-kind/`, `dups/`), one ask per view.
//! - [`canon`] — the `tree/` write client: how a mount's journaled ops
//!   (mkdir, mv, rm, link) drain into the canonical tree's doors.
//! - [`chunk`] — the notes door's one write the journal has no verb for:
//!   deleting a note, sent the way the app's own delete button sends it.
//! - [`counter`] — the media room's client: the gallery's own paged view,
//!   walked flat, and the upload door a dropped file is born through.
//! - [`blobs`] — the content-addressed local blob cache those bytes land
//!   in: verified, size-bounded, pins never evicted.
//! - [`secret`] — where the one token lives.

pub mod batch;
pub mod blobs;
pub mod cache;
pub mod canon;
pub mod counter;
pub mod demote;
pub mod envelope;
pub mod facets;
pub mod hosts;
pub mod journal;
pub mod pocket;
pub mod secret;
#[cfg(test)]
mod test_env;
pub mod union;
pub mod upload;

/// The notes door's delete. Speaks HTTP, so it rides the `conn` feature.
#[cfg(feature = "conn")]
pub mod chunk;
#[cfg(feature = "conn")]
pub mod conn;
/// One file at a time through kurji's drop door — the wire half of a bulk
/// import. Needs a wire, so it rides the `conn` feature like `conn` itself.
#[cfg(feature = "conn")]
pub mod media;
pub mod proto;
