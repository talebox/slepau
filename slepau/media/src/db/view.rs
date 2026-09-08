/// ChunkView is meant for specific Chunk Data
/// It turns an Rc<Media> to an a specific View of it.
/// This will be customizable based on what the UI needs.
use common::utils::LockedAtomic;
use serde::{Deserialize, Serialize};

use super::{Media, probe::SourceKind};

// #[derive(Serialize, Debug, Default)]
// pub struct MediaView {
// 	pub id: MediaId,
// 	pub cache:
// 	pub created: Option<u64>,
// }

// #[derive(PartialEq, Eq, Clone, Copy)]
// pub enum ViewType {
// 	Edit,
// 	Notes,
// 	Well,
// 	Graph,
// }
// impl From<LockedAtomic<Media>> for MediaView {
// 	fn from(value: LockedAtomic<Media>) -> Self {
//       Self::from(&value)
//   }
// }
// impl From<&LockedAtomic<Media>> for MediaView {
// 	fn from(value: &LockedAtomic<Media>) -> Self {
//     let mut value = value.write().unwrap();

//   }
// }

impl From<LockedAtomic<Media>> for Media {
	fn from(rc: LockedAtomic<Media>) -> Self { rc.read().unwrap().clone() }
}

/**
 * ChunkId is meant for Views
 * It turns an Rc<Media> to an Id String
 */
#[derive(Serialize)]
pub struct MediaId(super::MediaId);
impl From<LockedAtomic<Media>> for MediaId {
	fn from(rc: LockedAtomic<Media>) -> Self { Self::from(&rc) }
}
impl From<&LockedAtomic<Media>> for MediaId {
	fn from(rc: &LockedAtomic<Media>) -> Self { Self(rc.read().unwrap().id) }
}

#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SortType {
	#[default]
	Created,
	Size,
}

/// The counter's kind facets (docs/ui/interiors.md, "media — the warehouse").
///
/// Coarser than [`SourceKind`] on purpose: a raster, a camera raw and a
/// vector are all "an image" to the person at the counter — the split only
/// matters to the extractors. Matching mirrors the frontend's `kind_of`
/// (`web/common/utils/media.js`): the probe is authoritative when it's
/// there, the mime is the fallback for media that predate probing.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum KindFacet {
	Image,
	Video,
	Audio,
	Document,
	Other,
}
impl KindFacet {
	pub fn matches(self, media: &Media) -> bool {
		let kind = media
			.meta
			.probe
			.as_ref()
			.map(|p| p.kind)
			.filter(|k| *k != SourceKind::Unknown)
			.unwrap_or_else(|| SourceKind::from_mime(&media.meta._type));
		match self {
			Self::Image => matches!(
				kind,
				SourceKind::Raster | SourceKind::Raw | SourceKind::Vector
			),
			Self::Video => kind == SourceKind::Video,
			Self::Audio => kind == SourceKind::Audio,
			Self::Document => kind == SourceKind::Document,
			Self::Other => kind == SourceKind::Unknown,
		}
	}

	/// The word a fence refusal names this facet by ("this view is
	/// *photos*") — `docs/kurji.md`'s write-semantics table: "That's a PDF
	/// and this view is photos."
	pub fn word(self) -> &'static str {
		match self {
			Self::Image => "photos",
			Self::Video => "videos",
			Self::Audio => "audio",
			Self::Document => "documents",
			Self::Other => "other files",
		}
	}

	/// The words a refusal names *this record* by — the other half of the
	/// same sentence ("That's *a PDF*...").
	pub fn singular(self) -> &'static str {
		match self {
			Self::Image => "a photo",
			Self::Video => "a video",
			Self::Audio => "an audio file",
			Self::Document => "a document",
			Self::Other => "that kind of file",
		}
	}

	/// Which facet a record's own kind names — the first of the four that
	/// matches, `Other` when none does. Never called on the hot listing
	/// path (that's [`KindFacet::matches`] alone); only a fence refusal
	/// needs to say what a file *is*.
	pub fn of(media: &Media) -> Self {
		[Self::Image, Self::Video, Self::Audio, Self::Document]
			.into_iter()
			.find(|k| k.matches(media))
			.unwrap_or(Self::Other)
	}
}

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Cursor {
	Before(super::MediaId),
	After(super::MediaId),
}
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct CursorQuery {
	pub cursor: Option<Cursor>,
	pub limit: usize,
	/// Case-insensitive substring matched against name and id
	pub search: Option<String>,
	/// Ids that count as search hits too — the librarian's answers joining
	/// the name hits. Only meaningful alongside `search`.
	#[serde(skip_serializing_if = "Vec::is_empty")]
	pub ids: Vec<super::MediaId>,
	/// Kind facet, applied before the cursor so pages stay dense
	pub kind: Option<KindFacet>,
	/// Newest first by default; `size` answers "what's big?"
	pub sort: SortType,
}
impl Default for CursorQuery {
	fn default() -> Self {
		Self {
			cursor: None,
			limit: 10,
			search: None,
			ids: Vec::new(),
			kind: None,
			sort: SortType::default(),
		}
	}
}

pub struct MediaVec(pub Vec<LockedAtomic<Media>>);
impl MediaVec {
	pub fn sort(&mut self, t: SortType) {
		self.0.sort_by_cached_key(|v| {
			-(match &t {
				SortType::Created => v.read().unwrap().created,
				SortType::Size => v.read().unwrap().meta.size,
			} as i64)
		})
	}
}

impl From<Vec<LockedAtomic<Media>>> for MediaVec {
	fn from(v: Vec<LockedAtomic<Media>>) -> Self { Self(v) }
}
/// Allows turning MediaVec into anything that
impl<T: From<LockedAtomic<Media>>> From<MediaVec> for Vec<T> {
	fn from(val: MediaVec) -> Self { val.0.into_iter().map(|v| v.into()).collect() }
}
