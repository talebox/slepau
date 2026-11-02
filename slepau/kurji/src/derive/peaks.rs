//! **The waveform, as numbers** — the recording's envelope handed out for the
//! UI to draw, instead of a PNG with the shape and the colour baked in.
//!
//! The baked picture (`db::task::convert::waveform`, ffmpeg's
//! `showwavespic`) was drawn once per width asked, so a gallery of sounds
//! decoded every track again for every cell size, the colour lived in the
//! bytes, and nothing could scrub, fill or animate it. What a drawing surface
//! actually needs is the amplitude per bucket; everything else — colour, the
//! bar geometry, the played part — is the client's.
//!
//! **The artifact is exactly [`BUCKETS`] bytes**, one per bucket, folded out
//! of one decode of the whole recording:
//!
//! 1. the audio only (`-vn`), downmixed to mono, resampled to [`RATE`], s16le;
//! 2. sample `s` falls in bucket `s * BUCKETS / total` — the brief's
//!    `[i*N/2000, (i+1)*N/2000)` written as one division;
//! 3. a bucket is the loudest `|sample|` in it, never the mean: a mean draws
//!    a quiet track flat;
//! 4. `round(sqrt(peak / 32768) * 255)` — the perceptual curve the PNG's
//!    `scale=sqrt` used, so a byte means the same thing it always did.
//!
//! The decode is **streamed and folded**, never spooled
//! (`docs/best_practices.md` §6): three hours of s16le is ~170 MB, and the
//! caller's answer is 2000 bytes, so the samples are folded as the pipe hands
//! them over ([`crate::db::tool::fold_stdout`]) and the only state is a
//! bucket array and a running index.
//!
//! **Why the bucket edges need the duration first**: bucket `i`'s range is a
//! function of the whole recording's length, so it can only be cut by a number
//! known before the first byte arrives. That number is the record's own probe
//! (`Probe::duration`); a recording it could not measure is left owed rather
//! than drawn against an invented length (the house rule: never a made-up
//! answer).

use std::path::Path;

use base64::Engine as _;
use serde_json::{Value, json};

use crate::db::tool;

/// How many buckets the artifact holds — 2000 for every recording, whatever
/// its length: one byte per bucket is what a client can scale to its own
/// width, and 2000 is finer than any waveform strip a phone or a stage draws
/// while staying a single small payload.
pub const BUCKETS: usize = 2000;

/// The sample rate the fold runs at. 8 kHz mono is plenty to find a bucket's
/// peak — a bucket of a five-minute recording is ~1200 samples, far wider
/// than any audible waveform detail — and it keeps the decode cheap.
pub const RATE: u32 = 8000;

/// The recipe's own version, and the whole reason the key is `@peaks:s1`:
/// any change to the rate, the bucket count, peak-instead-of-mean or the
/// curve invalidates the artifacts rather than reinterpreting them (the
/// house's rule — a changed recipe invalidates, never inherits).
pub const RECIPE: &str = "s1";

/// The recipe as the wire spells it: [`RECIPE`]'s `s1` is `1` in a body, and
/// the two move together — bump one and the key stops finding the old bytes.
pub const VERSION: u32 = 1;

/// The wire's name for a byte's mapping to an amplitude, so a client knows
/// what it is drawing without reading this file.
pub const SCALE: &str = "sqrt-peak";

/// s16's full scale, counted the way negative samples are: the most a sample
/// can be below zero is 32768 (and above it 32767), so dividing by this makes
/// a full-scale sample exactly 1.0 and a silent one 0.0.
const FULL_SCALE: f64 = 32768.0;

/// The recording's length in samples — the number every bucket edge is cut
/// from. Rounded to the centisecond [`secs_2dp`] hands the wire, so the door
/// that reports the duration and the fold that was drawn from it measure the
/// same recording.
pub fn samples_of(secs: f32) -> u64 {
	(secs_2dp(secs).max(0.) as f64 * f64::from(RATE)).round() as u64
}

/// Seconds at the two decimals the artifact's door reports: a probe's float
/// carries more digits than a playhead can use, and the client multiplying a
/// bucket count by this is the reason it is the same number the fold used.
pub fn secs_2dp(secs: f32) -> f32 { (secs * 100.0).round() / 100.0 }

/// **One decode of one recording**, folded: the artifact's 2000 bytes.
///
/// `secs` is the record's own probed duration. A tool failure is its own
/// sentence (the pass logs it and asks again next round) — an artifact is
/// never landed half-drawn, because a missing file is a `202` and a wrong one
/// is a waveform that lies.
pub fn build(path: &Path, secs: f32) -> Result<[u8; BUCKETS], String> {
	let mut command = tool::niced("ffmpeg");
	command.args(["-y", "-nostdin", "-i"]).arg(path).args([
		// The soundtrack alone: a cover picture is a video stream, and
		// decoding it into the fold would read an image as samples
		"-vn",
		// Mono: a hard-panned channel folded away is the recording's own
		// envelope, not half a silence per bucket
		"-ac",
		"1",
		"-ar",
		&RATE.to_string(),
		// The pipe, never a file: the fold is the only consumer
		"-f",
		"s16le",
		"-",
	]);
	let folded = tool::fold_stdout(
		command,
		// Decoding the whole track is what drawing the shape always cost;
		// the bound is the transcoder's own generous one.
		tool::transcode(Some(secs)),
		Fold::new(samples_of(secs)),
		Fold::push,
	)?;
	Ok(folded.finish())
}

/// The door's body — the whole contract in one place, beside the recipe it
/// names: the version, the bucket count, the recording's length, what a byte
/// means, and the base64 of the artifact's own bytes.
pub fn body(peaks: &[u8], secs: f32) -> Value {
	json!({
		"v": VERSION,
		"buckets": BUCKETS,
		"secs": secs_2dp(secs),
		"scale": SCALE,
		"peaks": base64::engine::general_purpose::STANDARD.encode(peaks),
	})
}

/// A recording's samples folded into [`BUCKETS`] peaks, as the pipe delivers
/// them.
///
/// `total` is known before the first byte (`samples_of`), which is the whole
/// reason this can stream: every sample's bucket is one division against it,
/// so no chunk boundary, and no whole file, ever has to be held.
pub struct Fold {
	total: u64,
	/// The index of the next sample to arrive — the running index.
	next: u64,
	/// A sample split across two chunks: s16le is two bytes and a pipe breaks
	/// where it likes.
	carry: Option<u8>,
	/// The loudest `|sample|` per bucket. Peaks, not means.
	peaks: [u16; BUCKETS],
}

impl Fold {
	/// An empty fold over `total` samples. A zero length is folded as one
	/// sample, so the division below never divides by zero: an empty
	/// recording is 2000 zeroes, not a panic.
	pub fn new(total: u64) -> Self {
		Self {
			total: total.max(1),
			next: 0,
			carry: None,
			peaks: [0; BUCKETS],
		}
	}

	/// Fold one chunk of s16le samples. Chunks may start or end mid-sample;
	/// the odd byte waits for the next chunk.
	pub fn push(&mut self, chunk: &[u8]) {
		let mut bytes = chunk;
		if let Some(first) = self.carry {
			let Some((&second, rest)) = bytes.split_first() else {
				// An empty chunk: the odd byte still waits for its other half
				return;
			};
			self.carry = None;
			self.fold_one(i16::from_le_bytes([first, second]));
			bytes = rest;
		}
		let (pairs, rest) = bytes.as_chunks::<2>();
		for pair in pairs {
			self.fold_one(i16::from_le_bytes(*pair));
		}
		self.carry = rest.first().copied();
	}

	/// One sample into its bucket. Samples past the probed length — a
	/// decoder's padding, a duration the probe rounded down — are the
	/// recording's too: they fold into the last bucket rather than falling
	/// off the end.
	fn fold_one(&mut self, sample: i16) {
		let bucket = (self.next * BUCKETS as u64 / self.total).min(BUCKETS as u64 - 1);
		// `unsigned_abs` so the negative extreme (32768) keeps its own size
		let peak = (sample as i32).unsigned_abs() as u16;
		let slot = &mut self.peaks[bucket as usize];
		*slot = (*slot).max(peak);
		self.next += 1;
	}

	/// The artifact: one byte per bucket, `round(sqrt(peak / 32768) * 255)`.
	/// A bucket with no samples in it is 0, as is silence.
	pub fn finish(self) -> [u8; BUCKETS] {
		std::array::from_fn(|i| {
			let amplitude = f64::from(self.peaks[i]) / FULL_SCALE;
			(amplitude.sqrt() * 255.0).round() as u8
		})
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// `samples` as s16le bytes — what the pipe hands over, chunked at
	/// `chunk` bytes by [`pushed`].
	fn pcm(samples: &[i16]) -> Vec<u8> {
		samples.iter().flat_map(|s| s.to_le_bytes()).collect()
	}

	/// A fold over `total` samples fed `samples` in `chunk`-byte pieces —
	/// a pipe's boundaries, which land mid-sample often enough to matter.
	fn pushed(total: u64, samples: &[i16], chunk: usize) -> Fold {
		let bytes = pcm(samples);
		let mut fold = Fold::new(total);
		for piece in bytes.chunks(chunk) {
			fold.push(piece);
		}
		fold
	}

	/// Silence, as long as the recording says it is.
	fn silent(total: u64) -> Fold { Fold::new(total) }

	#[test]
	fn a_long_recording_folds_into_exactly_two_thousand_bytes() {
		// 100_000 samples is fifty buckets' worth of recording at this
		// width; the artifact is 2000 whatever comes in
		let samples: Vec<i16> = (0..100_000).map(|i| (i % 1000) as i16).collect();
		let out = pushed(100_000, &samples, 4096).finish();
		assert_eq!(out.len(), BUCKETS);
	}

	#[test]
	fn silence_is_two_thousand_zeroes() {
		let out = silent(50_000).finish();
		assert_eq!(out, [0u8; BUCKETS]);
		// …and zeros that were actually pushed are the same as zeros that
		// never arrived
		let zeroes = vec![0i16; 50_000];
		assert_eq!(pushed(50_000, &zeroes, 8192).finish(), [0u8; BUCKETS]);
	}

	#[test]
	fn a_tail_shorter_than_the_probe_is_zeroes_not_a_panic() {
		// The decoder gave 1000 samples for a recording the probe measured at
		// 20_000: the first hundredth of the buckets carry them, the rest is
		// silence
		let loud = vec![i16::MAX; 1000];
		let out = pushed(20_000, &loud, 512).finish();
		assert_eq!(out[0], 255, "a full-scale sample is 255");
		assert_eq!(out[1], 255, "1000 samples cover 100 of the 2000 buckets");
		assert_eq!(&out[100..], [0u8; BUCKETS - 100].as_slice());
	}

	#[test]
	fn one_loud_sample_lands_in_the_bucket_its_index_names() {
		// Sample 5_000 of 20_000 is the 500th bucket — the brief's
		// `[i*N/2000, (i+1)*N/2000)` with i = 500
		let mut samples = vec![0i16; 20_000];
		samples[5_000] = 16_384;
		let out = pushed(20_000, &samples, 1024).finish();
		let loud: Vec<usize> = out
			.iter()
			.enumerate()
			.filter(|(_, b)| **b != 0)
			.map(|(i, _)| i)
			.collect();
		assert_eq!(loud, vec![500], "one sample, one bucket: {loud:?}");
		assert_eq!(out[500], 180);
	}

	#[test]
	fn full_scale_below_zero_is_255() {
		// The negative extreme is 32768 counts, the divisor's own scale
		let mut samples = vec![0i16; 20_000];
		samples[0] = i16::MIN;
		assert_eq!(pushed(20_000, &samples, 1024).finish()[0], 255);
		// …and the positive one is a hair under, which rounds to the same
		let mut top = vec![0i16; 20_000];
		top[0] = i16::MAX;
		assert_eq!(pushed(20_000, &top, 1024).finish()[0], 255);
	}

	#[test]
	fn a_quarter_amplitude_draws_half_height_not_a_quarter() {
		// 8192/32768 = 0.25 → sqrt = 0.5 → 127.5 → 128. A linear mapping
		// would draw 64 and a quiet recording would be a flat line (this is
		// the PNG's own `scale=sqrt`, kept).
		let mut samples = vec![0i16; 20_000];
		samples[0] = 8192;
		assert_eq!(pushed(20_000, &samples, 1024).finish()[0], 128);
	}

	#[test]
	fn a_sample_split_across_two_chunks_is_still_one_sample() {
		// Odd-sized chunks break every sample across a boundary
		let samples: Vec<i16> = (0..200).map(|_| 8_192).collect();
		let whole = pushed(20_000, &samples, 4_096).finish();
		let split = pushed(20_000, &samples, 3).finish();
		assert_eq!(whole, split);
	}

	#[test]
	fn a_duration_and_its_samples_are_the_same_number_twice() {
		// The door reports `samples_of`'s own centiseconds, so a client's
		// playhead and the fold measure one recording
		assert_eq!(samples_of(279.32), 2_234_560);
		assert_eq!(secs_2dp(279.321_35), 279.32);
		assert_eq!(secs_2dp(1.0), 1.0);
		// A recording the probe could not measure, or one shorter than the
		// fold's own sample period, still folds without dividing by zero
		assert_eq!(samples_of(0.0), 0);
		assert_eq!(silent(0).finish(), [0u8; BUCKETS]);
	}
}
