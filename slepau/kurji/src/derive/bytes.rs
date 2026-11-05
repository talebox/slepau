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
	self, DB, MediaId,
	meta::BlobHash,
	probe::SourceKind,
	task::Task,
	version::{VersionPath, VersionReference, VersionString},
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

/// How long the pass waits for a thumb it queued before calling it a
/// refusal for this try.
///
/// A raster's thumb is a decode — seconds even at the whole-box price — and
/// the budget arithmetic below is what makes it start at all. Five minutes is
/// past any decode this box makes, and short enough that a wedged build costs
/// one look, not the round: the next round asks again.
const BUILD_WAIT: std::time::Duration = std::time::Duration::from_secs(300);

/// **A wait must not hold the slot it is waiting on.**
///
/// The round takes one conversion slot (`DB::derive_in_flight`) for as long
/// as it runs, and the conversion budget is charged against it. A thumb the
/// pass asks for can be priced at the whole box — a 48 MP photo decodes whole,
/// deliberately ([`db::task::SLOT_PIXELS`]) — so a pass that kept its slot
/// while parked on that build made its own ask unschedulable by
/// construction: `free = cpus - 1 < cpus`, the oneshot never fired, and the
/// round (and the flag with it) stayed for ever. The owner's node was dead
/// for thirty hours exactly this way (2026-11-04: a boot round, whole-box
/// rungs `Scheduled`, not one `Spawned task` after).
///
/// The pass is not decoding while it waits, so the slot is doing nothing:
/// give it back for the wait and take it again when the wait ends. A
/// conversion that starts meanwhile may fill the box, and the round's flag
/// then oversubscribes cpu by one slot when it returns — never memory, since
/// nothing here is a decode. [`super::ROUND_DEADLINE`] is the net under
/// this.
struct SlotYield<'a> {
	media: &'a LockedAtomic<DB>,
	taken: bool,
}

impl<'a> SlotYield<'a> {
	fn give(media: &'a LockedAtomic<DB>) -> Self {
		let taken = std::mem::take(&mut media.wlock().derive_in_flight);
		Self { media, taken }
	}
}

impl Drop for SlotYield<'_> {
	fn drop(&mut self) {
		if self.taken {
			self.media.wlock().derive_in_flight = true;
		}
	}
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
					// **An await must never hold a slot it then needs.** The
					// round's own slot is given back for the wait; without that a
					// whole-box thumb can never be scheduled beside it, and this
					// oneshot would never fire.
					let _slot = SlotYield::give(&self.media);
					let (sender, receiver) = tokio::sync::oneshot::channel();
					let queued = self
						.task_tx
						.send(Task::from((10, _ref.clone(), sender)))
						.await
						.is_ok();
					if !queued {
						log::warn!("The pass needs {_ref} and the conversion service is gone.");
						return Fetch::Wrong;
					}
					// **A stuck fetch is a refusal for this try, never a lost
					// slot**: the round must not park on a build nobody started.
					match tokio::time::timeout(BUILD_WAIT, receiver).await {
						Ok(Ok(Ok(()))) => {},
						Ok(Ok(Err(err))) => {
							log::warn!("The pass needs {_ref} and its build failed ({err:?}).");
							return Fetch::Wrong;
						},
						Ok(Err(_)) => {
							log::warn!("The pass needs {_ref} and its build went away unbuilt.");
							return Fetch::Wrong;
						},
						Err(_) => {
							log::warn!(
								"The pass needs {_ref} and the box can't spare the slot for it: still waiting after {}s.",
								BUILD_WAIT.as_secs()
							);
							return Fetch::Wrong;
						},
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
					&format!("excerpt:{}:{offset}:{secs}", hear::EXCERPT_VERSION),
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
					return Fetch::Failed(format!("couldn't make the excerpt folder ({err})"));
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

#[cfg(test)]
mod test {
	use super::*;
	use crate::db::{Media as Record, meta::FileMeta, probe::Probe};
	use common::utils::DbError;

	/// **A pass that queues its own thumb and awaits it always completes.**
	///
	/// The round holds one conversion slot for as long as it runs, and a
	/// raster's thumb is priced by its pixels — a 48 MP photo is the whole
	/// box — so a pass that kept its slot while parked on the build it asked
	/// for made its own ask unschedulable by construction. The owner's node
	/// was dead for thirty hours that way (2026-11-04: a boot round, four
	/// whole-box rungs `Scheduled`, not one `Spawned task` after).
	///
	/// The fake service below is the fill loop's arithmetic: it starts the
	/// build only once the round's slot is free, and answers "failed" if it
	/// never is. So this cell fails unless the wait gives the slot back.
	#[tokio::test]
	async fn a_pass_that_waits_on_its_own_thumb_gives_its_slot_back() {
		crate::test_env::init();
		let db = LockedAtomic::new(std::sync::RwLock::new(DB::default()));
		let dir = crate::test_env::TmpDir::new("derive_bytes", "pass_thumb");
		let staged = dir.join("tiny.png");
		image::RgbImage::new(4, 4)
			.save_with_format(&staged, image::ImageFormat::Png)
			.unwrap();
		let png = std::fs::read(&staged).unwrap();
		let hash = crate::db::blobs::hash_file(&staged).unwrap();
		let b3: B3 = hash.hex().parse().unwrap();
		let mut meta = FileMeta::default();
		meta._type = "image/png".into();
		meta.set_b3(hash);
		meta.probe = Some(Box::new(Probe {
			kind: SourceKind::Raster,
			// The plan ceiling: on any box this prices the whole budget
			// ([`task_weight`](crate::db::task::SLOT_PIXELS))
			width: Some(20_000),
			height: Some(12_500),
			..Default::default()
		}));
		db.wlock().add(
			Record {
				id: 9001u64.into(),
				meta,
				counted: false,
				..Default::default()
			},
			"anna".into(),
		);
		// The round holds its conversion slot while the pass runs.
		db.wlock().derive_in_flight = true;

		let (task_tx, mut task_rx) = tokio::sync::mpsc::channel::<Task>(8);
		let service_db = db.clone();
		let service = tokio::spawn(async move {
			let task = task_rx.recv().await.expect("the pass asks");
			// **The old fill loop's arithmetic**: a whole-box price saw
			// `free = cpus - 1 < cpus` and nothing started while the round's
			// slot was held. So this is the incident in one process: without
			// the yield the build never starts and the fetch refuses.
			let given = tokio::time::timeout(std::time::Duration::from_secs(2), async {
				while service_db.rlock().derive_in_flight {
					tokio::time::sleep(std::time::Duration::from_millis(2)).await;
				}
			})
			.await;
			let callback = task.callbacks.into_iter().next().unwrap();
			if given.is_err() {
				// Answer anyway, so the test fails on the refusal and not on
				// the five-minute fetch deadline.
				callback
					.send(Err(DbError::from("the round kept its slot")))
					.ok();
				return;
			}
			let out = task._ref.path_out();
			std::fs::create_dir_all(out.parent().unwrap()).unwrap();
			std::fs::write(&out, png).unwrap();
			callback.send(Ok(())).ok();
		});

		let store = Store {
			media: db.clone(),
			task_tx,
		};
		let got = store.thumb(&b3, 500).await;
		assert!(
			matches!(got, Fetch::Got { .. }),
			"the wait ends in the picture: the pass's own ask was schedulable"
		);
		assert!(
			db.rlock().derive_in_flight,
			"and the round takes its slot back when the wait is over"
		);
		service.await.unwrap();
	}
}
