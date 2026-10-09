//! Content-defined chunking, so a snapshot pays for what changed.
//!
//! Without it, snapshot dedup is ~zero and every cadence ships the whole DB.
//! Cutting on content (not on offset) is what keeps an insertion in the
//! middle of a serialized graph from re-addressing every chunk after it.

use std::{io::Read, ops::Range};

use fastcdc::v2020::{FastCDC, StreamCDC};

use crate::{PoolError, PoolResult};

/// Chunker parameters. 16K/64K/256K is the borg/restic neighbourhood, chosen
/// for a DB-graph JSON in the tens of megabytes: a 64K average keeps the
/// manifest at ~16 addresses per MiB (~0.1% overhead) while still letting a
/// one-line edit re-seal a single chunk. Smaller averages dedup marginally
/// better and make manifests that dominate small datasets; larger ones make
/// every edit expensive. Pinned by `chunker_parameters_are_pinned`.
pub const CHUNK_MIN: usize = 16 * 1024;
pub const CHUNK_AVG: usize = 64 * 1024;
pub const CHUNK_MAX: usize = 256 * 1024;

/// Bumped whenever the three constants above (or the FastCDC variant) move.
/// Every manifest records it, so a parameter change can't silently split
/// every address without anybody noticing which cut produced what.
pub const CHUNKER_VERSION: u32 = 1;

/// Cuts `data` into content-defined ranges, in order and gapless.
pub fn cut(data: &[u8]) -> Vec<Range<usize>> {
	if data.is_empty() {
		return vec![];
	}
	FastCDC::new(data, CHUNK_MIN, CHUNK_AVG, CHUNK_MAX)
		.map(|c| c.offset..c.offset + c.length)
		.collect()
}

/// The same cut, over a stream — one chunk in memory at a time instead of
/// the whole dataset.
///
/// [`StreamCDC`] with the same parameters (and the same normalization
/// level, 1, which both constructors default to) finds exactly the
/// boundaries [`cut`] finds, so the two paths dedup against each other and
/// [`CHUNKER_VERSION`] covers both. Pinned by
/// `a_streamed_snapshot_is_the_buffered_one`.
pub fn cut_stream<R: Read>(source: R) -> impl Iterator<Item = PoolResult<Vec<u8>>> {
	StreamCDC::new(source, CHUNK_MIN, CHUNK_AVG, CHUNK_MAX).map(|chunk| match chunk {
		Ok(chunk) => Ok(chunk.data),
		Err(e) => Err(PoolError::Io(format!("chunking: {e}"))),
	})
}
