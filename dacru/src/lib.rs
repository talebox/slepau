//! dacru, as a library — **the ingest half, and the hosts room**.
//!
//! The mount (fuser, the world, the chunk room) stays in the binary:
//! nothing else may drive a FUSE session. The ingest pipeline is
//! different — its acceptance (docs/anchor.md, M1) is "kill -9 mid-send
//! and resume", and the talebox `it` suite proves that by running this
//! very code in a real process it can kill. A library is the difference
//! between that suite re-execing a test binary and a nested `cargo build`
//! inside a test. The [`hosts`] room (M2) is a library module for the
//! same reason: it is FUSE-agnostic by design, and the suite drives its
//! syscall surface directly against a real node — no kernel in the loop.
//!
//! `main.rs` is the clap surface over this and holds no ingest or room
//! behaviour of its own. The [`canon`] room (M3) — `tree/`, writable,
//! journaled — lives here for the same reason: the mv-torture and
//! two-machine gates drive its syscalls directly. So do the [`facets`]
//! rooms (M4's render), the [`adopt`] ceremony's mechanics (M6) and the
//! [`watch`] passes (M7) — each testable in-crate with no kernel and no
//! node in the loop. [`history`] (undo, restore, the trash) is the same
//! kind of one-shot verb as adopt: a path map and a door, no mount of its
//! own.
//!
//! The rooms hold no wire (D9): what they can't answer from local state
//! they hand the [`courier`], which owns the sockets, the deadlines, the
//! backoff and the tree room's [`drain`] — on the mount's sync thread, or
//! on a thread of its own for a one-shot consumer.

pub mod adopt;
pub mod canon;
pub(crate) mod clock;
pub mod courier;
#[cfg(test)]
pub(crate) mod door;
pub(crate) mod drain;
pub mod facets;
pub mod history;
pub mod hosts;
pub mod ingest;
pub mod media;
pub mod pin;
pub mod rehearse;
pub(crate) mod rules;
pub mod send;
pub mod takeout;
pub mod watch;

/// The dev lane's front door — `[lanes.dev]` nginx in `config/routes.toml`.
/// dacru ships to boxes that have no repo to read the table from, so the one
/// dev fallback is written down here, once, named for its source.
const DEV_DOOR: &str = "http://chunk.localhost:8000";

/// `--node`, then what login saved, then the dev door.
pub fn node_url(data: &std::path::Path, flag: Option<String>) -> String {
	flag
		.or_else(|| {
			std::fs::read_to_string(data.join("node"))
				.ok()
				.map(|v| v.trim().to_owned())
				.filter(|v| !v.is_empty())
		})
		.unwrap_or_else(|| DEV_DOOR.into())
}
