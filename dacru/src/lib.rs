//! dacru, as a library — **the ingest half only**.
//!
//! The mount (fuser, the world, the rooms) stays in the binary: nothing
//! else may drive a FUSE session. The ingest pipeline is different — its
//! acceptance (docs/anchor.md, M1) is "kill -9 mid-send and resume", and
//! the talebox `it` suite proves that by running this very code in a real
//! process it can kill. A library is the difference between that suite
//! re-execing a test binary and a nested `cargo build` inside a test.
//!
//! `main.rs` is the clap surface over this and holds no ingest behaviour
//! of its own.

pub mod ingest;
pub mod send;

/// `--node`, then what login saved, then the dev door.
pub fn node_url(data: &std::path::Path, flag: Option<String>) -> String {
	flag
		.or_else(|| {
			std::fs::read_to_string(data.join("node"))
				.ok()
				.map(|v| v.trim().to_owned())
				.filter(|v| !v.is_empty())
		})
		.unwrap_or_else(|| "http://chunk.localhost:8000".into())
}
