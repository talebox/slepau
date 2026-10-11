//! **Where the mind's input bytes come from** (`docs/lanli.md`:
//! *it takes X — bytes, a slice, words — never a `b3`, never a fetch*).
//!
//! Before stage 3 the pass fetched its own input over loopback from
//! kurji's librarian-only doors (`/librarian/blob`, `/librarian/thumb`,
//! `/librarian/hear`). Those doors existed *only* so the mind could fetch
//! its own input, and they retire with the listener; the loop runs in
//! kurji now, so the same bytes are read from the store the loop already
//! holds — a blob, a rendered thumb, a first-minute WAV — and handed to
//! the `lanli` contracts as the bytes they are.
//!
//! The one shape kept from the doors is the *answer*: the same four
//! outcomes a caller could branch on over HTTP (bytes, too big, nothing
//! there, not a thing this content has), so a refusal stays named and
//! cached rather than becoming a silent hole.

use std::{future::Future, pin::Pin};

use common::utils::{LockRecover, LockedAtomic};
use lanli::{db::B3, hear, look};

use crate::db::{
	self, DB, MediaId, meta::BlobHash, probe::SourceKind,
	task::Task, version::{VersionPath, VersionReference, VersionString},
};

/// One fetch, as the four answers the doors gave.
#[derive(Debug)]
pub enum Fetch {
	/// The bytes, and what they are.
	Got { bytes: Vec<u8>, mime: String },
	/// Past the cap the caller set — the 413.
	TooBig,
	/// Nothing there: a hash this box never held, a record mid-GC.
	Missing,
	/// This content has no such thing: no picture to make, nothing to
	/// hear — the 415, and a refusal the kind's own contract names.
	Wrong,
	/// The box *tried* and the work failed — ffmpeg's own sentence. About
	/// this try, not about the content: a cooling refusal that names it,
	/// never the kind's final "nothing to hear".
	Failed(String),
}

/// A boxed future, because [`Media`] is handed around as a trait object
/// (`async fn` in traits is not dyn-compatible).
pub type Fetching<'a> = Pin<Box<dyn Future<Output = Fetch> + Send + 'a>>;

/// The mind's input, from wherever the box keeps it. `Send + Sync` because
/// a pass holds one across awaits.
pub trait Media: Send + Sync {
	/// A content's own bytes, up to `max` — the head of a text, the thing
	/// the embedding reads.
	fn bytes<'a>(&'a self, b3: &'a B3, max: u64) -> Fetching<'a>;
	/// A picture the model can read — jpeg, or the png a tiny source
	/// stands for itself as — bounded by `max` on its longest side.
	fn thumb<'a>(&'a self, b3: &'a B3, max: u32) -> Fetching<'a>;
	/// The `secs` seconds of what a recording sounds like starting at
	/// `offset` seconds in, as 16 kHz mono WAV. The excerpt is
	/// `offset = 0`; a span of a whole-recording listen is the same render,
	/// further in.
	fn hear<'a>(&'a self, b3: &'a B3, offset: u32, secs: u32) -> Fetching<'a>;
}

/// **The running box's own store** — the real [`Media`], and the only one
/// a household ever has.
pub struct Store {
	pub media: LockedAtomic<DB>,
	pub task_tx: tokio::sync::mpsc::Sender<Task>,
}

impl Store {
	/// The record behind a content, by its hash.
	fn record(&self, b3: &B3) -> Option<(MediaId, SourceKind, String)> {
		let hash: BlobHash = b3.hex().parse().ok()?;
		let db = self.media.rlock();
		let media = db.get_by_hash(&hash)?;
		let m = media.rlock();
		let kind = m
			.meta
			.probe
			.as_ref()
			.map(|p| p.kind)
			.unwrap_or_else(|| SourceKind::from_mime(&m.meta._type));
		Some((m.id, kind, m.meta._type.to_string()))
	}

	/// A file behind the bytes' own address, capped before it is held —
	/// [`lanli::look::THUMB_BYTES_MAX`]'s rule, for every read here.
	async fn capped(path: &std::path::Path, max: u64) -> Fetch {
		let Ok(meta) = tokio::fs::metadata(path).await else {
			return Fetch::Missing;
		};
		if meta.len() > max {
			return Fetch::TooBig;
		}
		match tokio::fs::read(path).await {
			Ok(bytes) => Fetch::Got {
				bytes,
				mime: String::new(),
			},
			Err(_) => Fetch::Missing,
		}
	}
}

impl Media for Store {
	fn bytes<'a>(&'a self, b3: &'a B3, max: u64) -> Fetching<'a> {
		Box::pin(async move {
			let hash: BlobHash = match b3.hex().parse() {
				Ok(hash) => hash,
				Err(_) => return Fetch::Missing,
			};
			if self.record(b3).is_none() {
				return Fetch::Missing;
			}
			let path = db::blobs::path(&hash);
			let mut got = Self::capped(&path, max).await;
			if let Fetch::Got { mime, .. } = &mut got {
				*mime = "application/octet-stream".into();
			}
			got
		})
	}

	fn thumb<'a>(&'a self, b3: &'a B3, max: u32) -> Fetching<'a> {
		Box::pin(async move {
			let Some((media_id, kind, mime)) = self.record(b3) else {
				return Fetch::Missing;
			};
			let Some(version) = crate::librarian::thumb_key(kind, Some(max)) else {
				log::debug!("No picture to make of {mime}.");
				return Fetch::Wrong;
			};
			let _ref = VersionReference::from((media_id, version));
			// Bound first so the read guard drops before any await
			// (`media_get`'s rule)
			let resolved = {
				let db = self.media.rlock();
				db.version_path(_ref.clone())
			};
			let path = match resolved {
				VersionPath::Ready(path) => path,
				VersionPath::Failed(_) => return Fetch::Wrong,
				VersionPath::Queue(_ref) => {
					let (sender, receiver) = tokio::sync::oneshot::channel();
					let queued = self
						.task_tx
						.send(Task::from((10, _ref.clone(), sender)))
						.await
						.is_ok();
					if !queued || !matches!(receiver.await, Ok(Ok(()))) {
						return Fetch::Wrong;
					}
					let built = _ref.path_out();
					if built.exists() {
						built
					} else {
						match self.media.rlock().version_path(_ref) {
							VersionPath::Ready(path) => path,
							_ => return Fetch::Wrong,
						}
					}
				},
			};
			// The byte cap is the caller's own rule
			// ([`look::THUMB_BYTES_MAX`]) and is answered as what it is:
			// past it the refusal is "too big", never "no picture".
			let bytes = match Self::capped(&path, look::THUMB_BYTES_MAX as u64).await {
				Fetch::Got { bytes, .. } => bytes,
				other => return other,
			};
			// A small-enough original stands for its own look; sniff what
			// is really there and hold the promise: jpeg or png leaves,
			// nothing else does (the model server hallucinates over webp
			// in silence)
			let sniffed = infer::get(&bytes)
				.map(|t| t.mime_type())
				.filter(|t| matches!(*t, "image/jpeg" | "image/png"));
			match sniffed {
				Some(mime) => Fetch::Got {
					bytes,
					mime: mime.to_string(),
				},
				None => Fetch::Wrong,
			}
		})
	}

	fn hear<'a>(&'a self, b3: &'a B3, offset: u32, secs: u32) -> Fetching<'a> {
		Box::pin(async move {
			let Some((media_id, kind, mime)) = self.record(b3) else {
				return Fetch::Missing;
			};
			let has_audio = {
				let hash: BlobHash = match b3.hex().parse() {
					Ok(hash) => hash,
					Err(_) => return Fetch::Missing,
				};
				let db = self.media.rlock();
				let Some(media) = db.get_by_hash(&hash) else {
					return Fetch::Missing;
				};
				let m = media.rlock();
				m.meta
					.probe
					.as_ref()
					.is_none_or(|p| p.has_audio || p.kind == SourceKind::Audio)
			};
			if !matches!(kind, SourceKind::Audio | SourceKind::Video) || !has_audio {
				log::debug!("Nothing to hear in {mime}.");
				return Fetch::Wrong;
			}
			let secs = secs.clamp(1, hear::EXCERPT_SECS);
			// **A derived artifact**, keyed like the transcript beside it:
			// the excerpt is the listen's input, and it belongs to the
			// recording the same way the words do. Before this it was a
			// loose file at a version path — the boot sweep reaped it
			// (nothing referenced it) and a record delete left it behind.
			// A span names its own offset, so two spans of one recording
			// are two excerpts. The key names the renderer's own recipe
			// ([`hear::EXCERPT_VERSION`]): changing how an excerpt is
			// rendered re-renders rather than serving the old bytes.
			let _ref = VersionReference {
				id: media_id,
				version: VersionString::derived(
					"hear",
					&format!(
						"excerpt:{}:{offset}:{secs}",
						hear::EXCERPT_VERSION
					),
				),
			};
			let path = _ref.path_out();
			if !path.exists() {
				let original = {
					let db = self.media.rlock();
					let Some(media) = db.get(media_id) else {
						return Fetch::Missing;
					};
					let m = media.rlock();
					m.original_path()
				};
				// A box whose first derive never landed an f16 row has no
				// `cache/derived` yet, and ffmpeg cannot open its output:
				// the folder is the listen's to make, not the row's.
				if let Some(parent) = path.parent()
					&& let Err(err) = std::fs::create_dir_all(parent)
				{
					return Fetch::Failed(format!(
						"couldn't make the excerpt folder ({err})"
					));
				}
				let (src, out) = (original, path.clone());
				let rendered = tokio::task::spawn_blocking(move || {
					crate::librarian::render_excerpt(&src, &out, offset, secs)
				})
				.await
				.unwrap_or_else(|_| Err("the render didn't finish".into()));
				// A render failure is the box's, not the content's: say so,
				// cool off, and ask again — never the final "nothing to
				// hear", which would write a recording off for good.
				if let Err(why) = rendered {
					return Fetch::Failed(format!("couldn't render the excerpt ({why})"));
				}
			}
			if let Ok(meta) = std::fs::metadata(&path) {
				for gone in self.media.rlock().record_derived(
					media_id,
					_ref.version.clone(),
					meta.len(),
					"audio/wav",
				) {
					std::fs::remove_file(gone).ok();
				}
			}
			let mut got = Self::capped(&path, hear::EXCERPT_BYTES_MAX as u64).await;
			if let Fetch::Got { mime, .. } = &mut got {
				*mime = "audio/wav".into();
			}
			got
		})
	}
}
