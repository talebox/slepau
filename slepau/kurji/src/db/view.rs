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

/// The counter's kind facets (docs/ui/interiors.md, "media — the
/// warehouse") — **eight since 2026-09-08** (`docs/kurji.md`, item 4).
/// Text, archive and code used to collapse into "other files", which on
/// any machine with a checkout on it is the biggest, blindest pile in the
/// box.
///
/// Coarser than [`SourceKind`] on purpose: a raster, a camera raw and a
/// vector are all "an image" to the person at the counter — the split only
/// matters to the extractors. The eight words are decided in exactly one
/// place, [`smuni::rules::kind_of_parts`], which lanli's own `kind_of`
/// calls too — so the two can never drift, and `code` here means what
/// `kind/code` means over there.
///
/// The wire is the word, and it is read by hand ([`From<String>`]) rather
/// than by `rename_all`: serde's own `#[serde(other)]` catch-all only
/// works on a tagged enum, and a plain string enum that *hard-errors* on a
/// word it doesn't know is the whole of `docs/kurji.md`'s forward-compat
/// bug — one such value used to take every owner's views down with it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(from = "String", into = "String")]
pub enum KindFacet {
	Image,
	Video,
	Audio,
	Document,
	/// Plain words: notes, csv, json, a log.
	Text,
	/// A zip, a tarball, a disk image.
	Archive,
	/// Source, and the config that lives beside it.
	Code,
	/// None of the eight — *other*, never *unclassified*.
	Other,
	/// A kind a newer Talebox knows and this one doesn't. Matches nothing,
	/// and makes its filter unreadable so the view answers honest-absent
	/// rather than quietly meaning something else.
	Unknown,
}
impl From<String> for KindFacet {
	fn from(s: String) -> Self {
		match s.as_str() {
			"image" => Self::Image,
			"video" => Self::Video,
			"audio" => Self::Audio,
			"document" => Self::Document,
			"text" => Self::Text,
			"archive" => Self::Archive,
			"code" => Self::Code,
			"other" => Self::Other,
			_ => Self::Unknown,
		}
	}
}
impl From<KindFacet> for String {
	fn from(k: KindFacet) -> Self { k.wire().unwrap_or("unknown").to_string() }
}
impl KindFacet {
	/// The record's own kind, in [`smuni::rules`]' words — probe first,
	/// then mime, then the name's extension, which is the honest third leg
	/// because a magic-byte sniffer sees no mime at all on plain text and
	/// code.
	pub fn word_of(media: &Media) -> &'static str {
		let probe = media
			.meta
			.probe
			.as_ref()
			.map(|p| p.kind)
			.and_then(SourceKind::probe_word);
		smuni::rules::kind_of_parts(probe, &media.meta._type, &media.name)
	}

	/// This facet's own wire spelling — one of the eight
	/// [`KindFacet::word_of`] answers in, and `None` for a kind this build
	/// can't read.
	fn wire(self) -> Option<&'static str> {
		Some(match self {
			Self::Image => "image",
			Self::Video => "video",
			Self::Audio => "audio",
			Self::Document => "document",
			Self::Text => "text",
			Self::Archive => "archive",
			Self::Code => "code",
			Self::Other => "other",
			Self::Unknown => return None,
		})
	}

	pub fn matches(self, media: &Media) -> bool {
		self.wire() == Some(Self::word_of(media))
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
			Self::Text => "text files",
			Self::Archive => "archives",
			Self::Code => "code",
			Self::Other => "other files",
			Self::Unknown => "a kind I can't read",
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
			Self::Text => "a text file",
			Self::Archive => "an archive",
			Self::Code => "a code file",
			Self::Other | Self::Unknown => "that kind of file",
		}
	}

	/// Which facet a record's own kind names — one call to
	/// [`smuni::rules::kind_of_parts`], `Other` when it says so, never
	/// `Unknown` (this build knows all eight of its own words). Not on the
	/// hot listing path (that's [`KindFacet::matches`] alone); only a
	/// fence refusal needs to say what a file *is*.
	pub fn of(media: &Media) -> Self {
		match Self::word_of(media) {
			"image" => Self::Image,
			"video" => Self::Video,
			"audio" => Self::Audio,
			"document" => Self::Document,
			"text" => Self::Text,
			"archive" => Self::Archive,
			"code" => Self::Code,
			_ => Self::Other,
		}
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
	/// Answer **where each record on this page lives** too — the tree
	/// half a `tree` layout needs (`docs/kurji.md`, item 5), off by
	/// default because it costs one walk of the tree's file entries and
	/// a flat grid has no use for it. Only a view's own page
	/// (`views/{id}/paged`) answers it; the gallery has no layout to
	/// render. Asked-and-empty is a real answer ("no tree names these");
	/// not asking leaves the key out entirely, which is the same
	/// "you didn't ask" / "it couldn't be had" line every other door
	/// keeps.
	pub places: bool,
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
			places: false,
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
