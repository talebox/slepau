//! **The wire, as a transport.** One authenticated connection per peer
//! pair, carrying [`Wire`]'s four messages and nothing else.
//!
//! [`common::wire`] is the message layer: the types, the handshake
//! arithmetic and every pure decision, all testable without a socket. This
//! module is the socket — the axum endpoint, the dial-out task, the
//! reconnect loop and the dispatch — and it lives in the `talebox` bin
//! because a solo dev service has no peers and must not grow a websocket
//! client to learn that.
//!
//! ```text
//!   north (talebox bin)                    south (talebox bin)
//!  ┌────────────────────┐   /fed/stream   ┌────────────────────┐
//!  │ WireHandle ── task ├═════════════════┤ task ── WireHandle │
//!  │  fed ─ heads ─ pool│  doc / beacon   │pool ─ heads ─ fed  │
//!  └────────────────────┘  head / ping    └────────────────────┘
//! ```
//!
//! ## This is a control plane
//!
//! [`common::wire::WIRE_MAX_BYTES`] is 4 KiB and [`Wire::encode`] refuses
//! anything larger, on the way out *and* on the way in. Blobs never ride
//! here: a holder pulls them over HTTP, by address, and verifies every byte
//! on arrival, so terabytes never flow through a middleman and the one
//! connection carrying every node's liveness never stalls behind a photo.
//! A message that wants to grow past a doc, a head, a beacon or a ping is a
//! message in the wrong plane — [`fit`] is the one place that bends, and it
//! drops head entries rather than the ceiling.
//!
//! ## Who dials whom
//!
//! Exactly one connection per *pair*, or two nodes spend their uptime
//! trading duplicate beacons and a ping arrives twice. Three rules, in
//! order, all of them in [`should_dial`] so they are a test and not a
//! comment:
//!
//! 1. A peer with **no `addrs`** in the doc cannot be dialed — a household
//!    behind NAT — so it dials us and we only ever accept.
//! 2. A node with **no `addrs` of its own** cannot be dialed either, so it
//!    dials everyone it can.
//! 3. Otherwise the **lexicographically lower node name dials**. Node names
//!    are one quint and the doc refuses duplicates, so this is a total
//!    order every node computes identically from the same file — no
//!    coordination, no coin flip, no race.
//!
//! [`Links`] is the belt to that pair of braces: a second connection for a
//! peer that already has one is closed at the end of the handshake, whoever
//! opened it — unless the first has been silent for two beacon intervals
//! (`STALE_SECS`), in which case the fresh authenticated dial takes its slot
//! and the wedged one is let go (FED-6). Rule 3 makes that rare; the
//! registry makes it harmless.
//!
//! ## Reconnect, and what "re-sync" means
//!
//! A dropped wire is re-dialed on [`Backoff`] (jittered, so a household's
//! uplink coming back doesn't become a dial storm). On connect each side
//! sends its beacon immediately, and a beacon carries every dataset's
//! high-water. [`datasets_behind`] turns the pair of maps into "here are
//! the heads you're missing", and only those heads are sent. **Never a
//! replay**: a replay costs the whole history to learn that nothing
//! changed, and it is the reason a head carries a sequence at all.
//!
//! ## Two things are terminal
//!
//! A **ping** is applied to one carried service's fanout and never
//! re-forwarded ([`common::node::Plane::deliver_ping`], hop count 1). A
//! **doc** is accepted, persisted and fenced on, and also never
//! re-forwarded: propagation is [`fence_by_delivery`] — a peer that beacons
//! an older epoch is handed the newer doc on sight. Both rules exist for
//! the same reason. Fanout with no hop limit is how two nodes trade one
//! message until one of them falls over, and a converging comparison needs
//! no fanout at all.
//!
//! ## Observability ships with the first replica, not last
//!
//! Operating a replica blind is how families lose data silently. So every
//! sync, every epoch observed, every fence, every peer that went quiet and
//! every beacon heard is a `fed/*` vreji record ([`vreji::fed`]) as it
//! happens — not a log line somebody might have kept. `talebox status` and
//! the safety screen read those rows and nothing else, which is why a
//! record written late is a column that lies.
//!
//! ## How the ping crosses
//!
//! There is exactly **one** fanout channel per carried service, and it is
//! the one the service already built. [`common::node::Plane`] is where the
//! two planes meet: `serve.rs` installs it before the first service is
//! built, each service registers its own `ResourceSender` through
//! `Slepau::with_resource`, and from then on
//!
//! - a local broadcast reaches [`WireHandle::broadcast_ping_from`] once,
//!   tagged with the service it came from, and
//! - an inbound [`common::wire::Ping`] is handed to
//!   [`common::node::Plane::deliver_ping`], which puts it on *that*
//!   service's channel and nowhere else — [`Delivered::Unknown`] for a
//!   slepau this box doesn't carry, because guessing would wake the wrong
//!   app's clients and leave the right one's asking nothing.
//!
//! Both directions go through **one** [`WireHandle`] — the one in
//! [`Node::wire`], which `serve.rs` hands to the plane — and that is what
//! arms the echo suppression: delivery remembers the local id it minted and
//! the plane's fanout forgets it again when that broadcast comes back
//! around. [`Node::at`] takes the handle as an argument rather than making
//! one, so "the same handle" is a thing the type system asks about instead
//! of a sentence in a comment. There is no fanout channel of this module's
//! own; a second one would be the thing everybody wired against.
//!
//! `a_ping_never_travels_two_hops_over_the_wire` pins the whole seam over a
//! real socket, and its second assertion has teeth only because its third
//! one exists: a locally-born broadcast on the same channel still leaves.
//!
//! ## What is still missing, named rather than papered over
//!
//! Two writers [`vreji::fed`] doesn't have:
//!
//! - a **refused peer** — an unenrolled key knocking is recorded through
//!   [`vreji::fed::log_epoch`], which is the closest honest fit and reads
//!   as "saw this name claim this epoch, didn't take it";
//! - a **remote scrub** — a neighbour's [`common::wire::ScrubSummary`]
//!   reaches [`Node::heard`], where corruption is `warn!`ed and nothing
//!   else. [`vreji::fed::log_heal`]'s columns are a local pass's.
//!
//! ## Where the code is
//!
//! | file | what lives there |
//! |---|---|
//! | [`node`] | [`Node`]: the doc in force, the peers heard from, the heads accepted, [`Node::heard`] and [`inbound`]'s dispatch, the demotion drains, the `fed/*` records |
//! | [`transport`] | the socket: [`routes`]'s accept side, [`dial`]ing, [`handshake`], [`session`], the reconnect [`Backoff`], and `doc push`'s short-lived [`deliver`] |
//! | [`join`] | the joiner's client: the one leg *before* a box has a doc, so it is HTTP and not this wire |
//! | [`gate`] | the release wave: [`Wave`], [`wave_ready`], [`wave_gate`] |
//!
//! The line between the first two is "does it await a peer": every rule
//! this doc describes is decided in [`node`] with no socket in reach, and
//! [`transport`] carries the bytes and owns none of the rules. That is what
//! lets `fed/tests.rs` drive nearly all of it through two channels.

mod gate;
pub mod join;
mod node;
mod transport;
// Weather on a [`Link`] — the network's third state (*up but bad*), as an
// instrument. Test-only by construction: no shipped binary carries a knob
// that degrades its own wire. See docs/net_testing.md.
#[cfg(test)]
mod weather;

pub use gate::*;
pub use node::*;
pub use transport::*;
#[cfg(test)]
pub use weather::*;

// `pub(crate)` so `crate::canon::tests` can take *this* binary's one
// installed [`common::node::Plane`] rather than racing to install a second:
// the plane's fanout is per-[`common::wire::WireHandle`], and a suite that
// installed its own would leave `tests::plane`'s handle joined to nothing.
#[cfg(test)]
pub(crate) mod tests;
