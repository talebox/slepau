use std::{collections::HashMap, fmt::Display, path::PathBuf, str::FromStr};

use common::utils::DbError;
use kurji::{cache_folder, derived_folder};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{
	MediaId,
	meta::{FileMeta, hash_stable},
};

/// Every path into a `Version` is string-valued — query strings and version
/// keys — so its fields serialize as the strings they arrive as.
macro_rules! serde_as_str {
	($t:ty) => {
		impl Serialize for $t {
			fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
				self.to_string().serialize(s)
			}
		}
		impl<'de> Deserialize<'de> for $t {
			fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
				String::deserialize(d)?
					.parse()
					.map_err(serde::de::Error::custom)
			}
		}
	};
}

impl<'de> Deserialize<'de> for Max {
	fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
	where
		D: serde::Deserializer<'de>,
		D::Error: serde::de::Error,
	{
		let s = String::deserialize(deserializer)?;
		let split_x = s.split('x').collect::<Vec<_>>();

		if split_x.len() == 2 {
			// An empty side is a real "no bound here" (`max=100x`); a
			// non-empty side that isn't a number is a typo, and swallowing
			// it as `None` would quietly widen the ask to "no bound at all".
			fn side<E: serde::de::Error>(s: &str) -> Result<Option<usize>, E> {
				if s.is_empty() {
					return Ok(None);
				}
				s.parse().map(Some).map_err(|_| E::custom("Max invalid"))
			}

			Ok(Self::Absolute(side(split_x[0])?, side(split_x[1])?))
		} else if s.ends_with("_2") {
			Ok(Self::Area(
				s.replace("_2", "")
					.parse::<usize>()
					.map(|v| v * v)
					.map_err(|_| serde::de::Error::custom("Area invalid"))?,
			))
		} else {
			let u = s
				.parse()
				.map_err(|_| serde::de::Error::custom("Max invalid"))?;
			Ok(Self::Absolute(Some(u), Some(u)))
		}
	}
}
impl Serialize for Max {
	fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
	where
		S: serde::Serializer,
	{
		match self {
			Max::Absolute(x, y) => format!(
				"{}x{}",
				x.map(|v| v.to_string()).unwrap_or_default(),
				y.map(|v| v.to_string()).unwrap_or_default()
			)
			.serialize(serializer),
			Max::Area(a) => {
				format!("{}_2", (a.to_owned() as f32).sqrt() as usize).serialize(serializer)
			},
		}
	}
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Max {
	Absolute(Option<usize>, Option<usize>),
	/// Defines a max ^2 squared size for the image.
	///
	/// Such a way that if max = 100, that means image will be capped at 100*100 px.
	/// That means image can be 10 * 1000, or 1 * 10000, this cap is only pixel-wize.
	Area(usize),
}

/// Milliseconds as the shortest seconds string that parses back exactly.
fn fmt_secs(ms: u64) -> String {
	if ms.is_multiple_of(1000) {
		return (ms / 1000).to_string();
	}
	format!(
		"{}.{}",
		ms / 1000,
		format!("{:03}", ms % 1000).trim_end_matches('0')
	)
}
/// Seconds (possibly fractional) to milliseconds. Rejects anything that isn't a
/// finite, non-negative number.
fn parse_secs(s: &str) -> Result<u64, String> {
	let secs: f64 = s
		.parse()
		.map_err(|_| format!("'{s}' isn't a number of seconds."))?;
	if !secs.is_finite() || secs < 0.0 {
		return Err(format!("'{s}' isn't a positive number of seconds."));
	}
	Ok((secs * 1000.).round() as u64)
}

/// A crop rectangle in source (display-space) pixels: `crop=800x600+10+20`.
///
/// A *transform*: it changes the identity of the content, so an uncropped
/// artifact never satisfies a crop request, no matter its quality.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Crop {
	pub w: u32,
	pub h: u32,
	pub x: u32,
	pub y: u32,
}
impl Display for Crop {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "{}x{}+{}+{}", self.w, self.h, self.x, self.y)
	}
}
impl FromStr for Crop {
	type Err = String;
	fn from_str(s: &str) -> Result<Self, Self::Err> {
		// A bare '+' in a query string decodes to a space, so accept both rather
		// than rejecting hand-typed URLs
		let s = s.replace(' ', "+");
		let mut parts = s.split('+');
		let num = |v: &str| {
			v.parse::<u32>()
				.map_err(|_| format!("'{v}' isn't a whole number of pixels."))
		};
		let (w, h) = parts
			.next()
			.and_then(|size| size.split_once('x'))
			.ok_or_else(|| "Crop is WxH+X+Y.".to_string())?;
		let crop = Self {
			w: num(w)?,
			h: num(h)?,
			x: parts.next().map(num).transpose()?.unwrap_or(0),
			y: parts.next().map(num).transpose()?.unwrap_or(0),
		};
		if parts.next().is_some() {
			return Err("Crop is WxH+X+Y.".into());
		}
		if crop.w == 0 || crop.h == 0 {
			return Err("Crop can't be empty.".into());
		}
		Ok(crop)
	}
}
serde_as_str!(Crop);

/// A trim range: `cut=1.5-30`, `cut=-30`, `cut=10-` (seconds in, milliseconds
/// stored). Integers, because `Version` derives `Eq`/`Hash` and floats would
/// forfeit both.
///
/// A *transform*.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cut {
	pub start: u64,
	/// None means "to the end"
	pub end: Option<u64>,
}
impl Display for Cut {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		if self.start > 0 {
			write!(f, "{}", fmt_secs(self.start))?;
		}
		write!(f, "-")?;
		if let Some(end) = self.end {
			write!(f, "{}", fmt_secs(end))?;
		}
		Ok(())
	}
}
impl FromStr for Cut {
	type Err = String;
	fn from_str(s: &str) -> Result<Self, Self::Err> {
		let (a, b) = s
			.split_once('-')
			.ok_or_else(|| "Cut is START-END, either side may be empty.".to_string())?;
		let opt = |v: &str| {
			if v.is_empty() {
				Ok(None)
			} else {
				parse_secs(v).map(Some)
			}
		};
		let start = opt(a)?.unwrap_or(0);
		let end = opt(b)?;
		if end.is_some_and(|end| end <= start) {
			return Err("Cut ends before it starts.".into());
		}
		Ok(Self { start, end })
	}
}
serde_as_str!(Cut);

/// Where to grab a frame from: `ss=5` (seconds) or `ss=50%` of the duration.
/// The percentage form is resolved against the probe in normalization.
///
/// A *transform*.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ss {
	Ms(u64),
	Percent(u8),
}
impl Display for Ss {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Ss::Ms(ms) => write!(f, "{}", fmt_secs(*ms)),
			Ss::Percent(p) => write!(f, "{p}%"),
		}
	}
}
impl FromStr for Ss {
	type Err = String;
	fn from_str(s: &str) -> Result<Self, Self::Err> {
		if let Some(p) = s.strip_suffix('%') {
			let p: u8 = p
				.parse()
				.map_err(|_| format!("'{p}' isn't a whole percentage."))?;
			if p > 100 {
				return Err("A percentage of the duration can't exceed 100.".into());
			}
			return Ok(Self::Percent(p));
		}
		parse_secs(s).map(Self::Ms)
	}
}
serde_as_str!(Ss);

/// Numeric version fields arrive as strings like every other one, but are stored
/// as numbers because they're bounds and indices, compared against measured
/// values rather than echoed back.
macro_rules! de_num {
	($name:ident, $min:expr_2021, $what:expr_2021) => {
		fn $name<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
			let s = String::deserialize(d)?;
			match s.parse::<u32>() {
				Ok(n) if n >= $min => Ok(Some(n)),
				_ => Err(serde::de::Error::custom(format!(
					"'{s}' isn't a whole number of {} (at least {}).",
					$what, $min
				))),
			}
		}
	};
}
de_num!(de_fps, 1, "frames per second");
de_num!(de_sprite, 1, "pixels per tile");
/// Pages are zero-based, so there is no minimum to enforce — only "is it a whole
/// number".
fn de_page<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
	let s = String::deserialize(d)?;
	s.parse()
		.map(Some)
		.map_err(|_| serde::de::Error::custom(format!("'{s}' isn't a whole page number.")))
}
fn ser_num<S: serde::Serializer>(v: &Option<u32>, s: S) -> Result<S::Ok, S::Error> {
	match v {
		Some(v) => v.to_string().serialize(s),
		None => s.serialize_none(),
	}
}

/// A flag field arrives as a string like everything else: `1`/`true` set
/// it, `0`/`false` leave it off (and off is dropped from the key, so the
/// two spellings of "not strict" are one key). Anything else is a typo.
fn de_flag<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
	let s = String::deserialize(d)?;
	match s.as_str() {
		"1" | "true" => Ok(true),
		"0" | "false" => Ok(false),
		_ => Err(serde::de::Error::custom(format!(
			"'{s}' isn't a flag — say 1 or 0."
		))),
	}
}
fn ser_flag<S: serde::Serializer>(_: &bool, s: S) -> Result<S::Ok, S::Error> {
	"1".serialize(s)
}
fn is_false(v: &bool) -> bool { !*v }

/// The transform chain of a version, as one value.
///
/// Transforms must match *exactly* for one artifact to substitute for another,
/// and comparing them as a single tuple is what keeps that honest: `transform()`
/// destructures `Version`, so adding a field is a compile error until it has
/// been classified as a transform or a bound.
pub type Transform<'a> = (
	&'a Option<Crop>,
	&'a Option<Cut>,
	&'a Option<Ss>,
	&'a Option<u32>,
	&'a Option<u32>,
);

#[derive(Default, Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Hash)]
#[serde(deny_unknown_fields, default)]
pub struct Version {
	/// File container
	#[serde(rename = "type", skip_serializing_if = "Option::is_none")]
	pub _type: Option<String>,

	/// Max resolution
	#[serde(skip_serializing_if = "Option::is_none")]
	pub max: Option<Max>,

	/// Codec video
	#[serde(skip_serializing_if = "Option::is_none")]
	pub c_v: Option<String>,
	/// Codec audio
	#[serde(skip_serializing_if = "Option::is_none")]
	pub c_a: Option<String>,

	/// Bitrate video
	#[serde(skip_serializing_if = "Option::is_none")]
	pub b_v: Option<String>,
	/// Bitrate audio
	#[serde(skip_serializing_if = "Option::is_none")]
	pub b_a: Option<String>,

	/// Max frames per second. A *bound*, not a transform: a 24fps artifact
	/// satisfies `fps=30`, and content identity is preserved.
	#[serde(
		skip_serializing_if = "Option::is_none",
		serialize_with = "ser_num",
		deserialize_with = "de_fps"
	)]
	pub fps: Option<u32>,

	/// Crop rectangle (transform)
	#[serde(skip_serializing_if = "Option::is_none")]
	pub crop: Option<Crop>,
	/// Trim range (transform)
	#[serde(skip_serializing_if = "Option::is_none")]
	pub cut: Option<Cut>,
	/// Frame-grab offset (transform)
	#[serde(skip_serializing_if = "Option::is_none")]
	pub ss: Option<Ss>,

	/// Which page of a document to render, zero-based (transform). `page=0` is
	/// what a plain render does, so it normalizes away.
	#[serde(
		skip_serializing_if = "Option::is_none",
		serialize_with = "ser_num",
		deserialize_with = "de_page"
	)]
	pub page: Option<u32>,
	/// Storyboard sheet: tile width in pixels (transform). The sampling interval
	/// isn't part of the request — it's derived from the duration, so every sprite
	/// request for one media converges on one artifact.
	#[serde(
		skip_serializing_if = "Option::is_none",
		serialize_with = "ser_num",
		deserialize_with = "de_sprite"
	)]
	pub sprite: Option<u32>,

	/// `strict=1`: exactly the `type` asked for, or fail. Without it a
	/// request names constraints and the planner answers with the lightest
	/// bytes that meet them — which may be the original itself, in its own
	/// format, when the transcode came out heavier. A caller that needs the
	/// *format* (the librarian's look: a model loader that can't decode
	/// webp) says so here: the original only answers when it already is
	/// that type, no other-typed artifact stands in, and the executor's
	/// "never heavier than the source" backstop is skipped. Qualifies
	/// `type`, so it normalizes away when the source is that type already
	/// or no type was asked; off is never written into a key.
	#[serde(
		default,
		skip_serializing_if = "is_false",
		serialize_with = "ser_flag",
		deserialize_with = "de_flag"
	)]
	pub strict: bool,
}
impl Version {
	/// A version with no constraints at all maps back to the original file
	pub fn is_empty(&self) -> bool {
		// Destructured on purpose: a new field must be considered here.
		// `strict` qualifies `type`; alone it asks for nothing
		let Version {
			_type,
			max,
			c_v,
			c_a,
			b_v,
			b_a,
			fps,
			crop,
			cut,
			ss,
			page,
			sprite,
			strict: _,
		} = self;
		_type.is_none()
			&& max.is_none()
			&& c_v.is_none()
			&& c_a.is_none()
			&& b_v.is_none()
			&& b_a.is_none()
			&& fps.is_none()
			&& crop.is_none()
			&& cut.is_none()
			&& ss.is_none()
			&& page.is_none()
			&& sprite.is_none()
	}
	/// See [`Transform`] — the destructuring is the point.
	pub fn transform(&self) -> Transform<'_> {
		let Version {
			_type: _,
			max: _,
			c_v: _,
			c_a: _,
			b_v: _,
			b_a: _,
			fps: _,
			crop,
			cut,
			ss,
			page,
			sprite,
			strict: _,
		} = self;
		(crop, cut, ss, page, sprite)
	}
	/// Does this request change the *content*, not just its quality?
	///
	/// The transform key space can't be quantized, so creating one is gated to
	/// authenticated users (see `docs/kurji_planner.md`, "Bounded resources").
	pub fn has_transform(&self) -> bool {
		self.transform() != (&None, &None, &None, &None, &None)
	}
}

/// Encodes a version as a string.
///
/// The encoding should be normalized so if two versions have the same data, they are the same.
///
/// # Derived artifacts
///
/// A record's versions are mostly *media conversions* — the planner's
/// artifact space, keyed by the constraints a request named. Beside them
/// a record may hold **derived artifacts**: a version whose input is
/// another artifact of the record, produced by a capability rather than
/// asked for by a client ([`VersionString::derived`]). The f16 vector
/// row and a recording's transcript are the two.
///
/// A derived key is spelled `@<kind>:<of>`, and `of` **inherits the base
/// artifact's own constraint** — the capability and its contract version,
/// never a `models.*` row name (a mutable binding, and one that can be
/// empty). A key is canonical, and nothing is served under a key that
/// lies about what it holds: a later ask under a different capability is
/// a different key, so it is never answered with the older one's words.
/// The `@` prefix keeps the key out of the media planner's space:
/// [`VersionString::to_version`] refuses it, `find_satisfying` skips it,
/// and no HTTP request can name one — `plan` never sees a derived key.
#[derive(Default, Serialize, Clone, Debug, PartialEq, Eq, Hash)]
pub struct VersionString(pub String);
// pub type VersionString = String;

/// A version reference has everything needed to figure out a path to the data.
///
/// It's the combination of Media + Version
#[derive(Default, Clone, Debug, PartialEq, Eq, Hash)]
pub struct VersionReference {
	pub id: MediaId,
	pub version: VersionString,
}

impl From<(MediaId, VersionString)> for VersionReference {
	fn from((id, version): (MediaId, VersionString)) -> Self { Self { id, version } }
}
impl VersionReference {
	// The original's path is the *record's* to answer now, not the id's:
	// blobs are content-addressed (`db::blobs`), so resolving it takes the
	// media's full hash — see `Media::original_path`/`DB::original_path`.
	/// Where this version's file lives: a conversion under
	/// [`cache_folder`], a **derived artifact** under [`derived_folder`] —
	/// its own folder, so the conversion cache and the derived one are
	/// swept, counted and removed by one rule but never confusable.
	pub fn path_out(&self) -> PathBuf {
		let folder = if self.version.is_derived() {
			derived_folder()
		} else {
			cache_folder()
		};
		folder.join(self.filename_out())
	}
	/// Stable across compiler versions, so cache files survive upgrades
	pub fn filename_out(&self) -> String {
		hash_stable(format!("{}:{}", self.id, self.version).as_bytes()).to_quint()
	}
}

/// What a **read-only** resolve answers ([`super::DB::resolve_version_read`],
/// [`super::DB::resolve_default_read`]) — the 99% serving path, decided
/// entirely under the DB's read guard with no redb transaction anywhere in
/// it (the hardening plan's P2/P3/R5).
///
/// The old shape ([`VersionPath`], plus `default_version_path`'s
/// `(path, is_final, eta)` triple) folded three different answers into a
/// path and a flag, and needed `&mut self` to say "not built" because
/// saying it also queued the build. Here the four answers are four
/// variants, none of them writes, and the caller decides — in its own
/// `wlock()`, once — whether to escalate to [`super::DB::queue_build`].
#[derive(Debug)]
pub enum ReadResolved {
	/// Serve this file now; the [`FileMeta`] is the version row's own.
	Serve(PathBuf, FileMeta),
	/// Nothing built yet, but a rung of the same family is on disk: serve
	/// that as a stand-in, and tell the asker roughly how many seconds
	/// until the real thing. Never a final answer — no cache pins it.
	///
	/// The reference is the **planner's own normalized one** — the key the
	/// real artifact will live under, which a caller cannot reconstruct
	/// from the request it made. Serving the rung is only half the answer:
	/// the caller must also `queue_build` this, or the stand-in becomes
	/// permanent (contract amendment 1).
	StandIn(PathBuf, u64, VersionReference),
	/// Not built and nothing to stand in for it. The caller escalates to
	/// [`super::DB::queue_build`] and waits as it always did.
	NeedsBuild(VersionReference),
	/// Unknown media, an impossible version, or a recorded failure — a
	/// deterministic answer about the URL, not "come back later".
	///
	/// The error is carried, not flattened into a bare "no": the sentence
	/// *is* the answer here ("No converter for 'application/pdf' on this
	/// server.", "Can't turn 'image/png' into 'video/mp4'.") and the door
	/// hands it straight to the person as a 400 (`ends::version_error`).
	/// `DbError::NotFound` is the genuinely-absent case.
	Failed(DbError),
}

/// The result of resolving a version to a servable path.
pub enum VersionPath {
	/// File exists and can be served
	Ready(PathBuf),
	/// Version isn't built (or its file went missing), queue this reference for conversion
	Queue(VersionReference),
	/// Something went wrong (media missing, conversion previously failed)
	Failed(DbError),
}
impl Display for VersionReference {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "({}, {})", self.id, self.version)
	}
}

impl From<&Version> for VersionString {
	fn from(value: &Version) -> Self {
		// Sorted explicitly: the canonical order must not depend on
		// serde_json's Map flavor — `preserve_order` unifies in from any
		// sibling crate (tavla) and would otherwise flip this to field
		// order, forking equivalent versions into duplicate cache entries
		let mut pairs = serde_json::to_value(value)
			.unwrap()
			.as_object()
			.unwrap()
			.iter()
			.map(|(k, v)| {
				format!(
					"{k}={}",
					v.as_str().map(|v| v.to_string()).unwrap_or(v.to_string())
				)
			})
			.collect::<Vec<_>>();
		pairs.sort();
		Self(pairs.join("&"))
	}
}
impl From<&VersionString> for Version {
	fn from(value: &VersionString) -> Self { value.to_version().unwrap() }
}

/// **Code literals only.** Panics on anything that isn't a version key —
/// which is what you want for a constant written in this repo, and never
/// what you want for a string that came off a disk or a wire. Everything
/// with an untrusted string in hand goes through [`VersionString::new`]
/// (fallible) or `Deserialize` (forgiving, see below).
impl From<&str> for VersionString {
	fn from(value: &str) -> Self { Self::new(value).unwrap() }
}
impl VersionString {
	/// A **derived artifact's** version key — see the type's own note.
	///
	/// `kind` names what the artifact is (`embed`, `hear`); `of` is the
	/// constraint it inherits from its base — the capability and contract
	/// version that produced it. Both are this code's own strings, and a
	/// derived key never parses as a media [`Version`].
	pub fn derived(kind: &str, of: &str) -> Self { Self(format!("@{kind}:{of}")) }

	/// Is this a derived artifact's key, and so outside the media
	/// planner's space? See the type's own note.
	pub fn is_derived(&self) -> bool { self.0.starts_with('@') }

	pub fn new(value: &str) -> Result<Self, DbError> {
		// &str -> VersionString
		let s = Self(value.into());
		// VersionString -> Version
		let s = s.to_version()?;
		// Version -> VersionString
		let s = Self::from(&s);
		Ok(s)
	}
	pub fn to_version(&self) -> Result<Version, DbError> {
		if self.0.is_empty() {
			return Ok(Default::default());
		}

		let value = self.0.split('&').map(|v| v.split('=').collect::<Vec<_>>());

		if value.clone().any(|v| v.len() != 2) {
			return Err("All records (separated by '&') to have exactly 1 key and 1 value separated by an '='.".into());
		}
		let value = value
			.map(|v| {
				let key = v[0];
				let value = v[1];
				(key.to_string(), json!(value))
			})
			.collect::<HashMap<_, _>>();

		serde_json::from_value(json!(value))
			.map_err(|err| DbError::from(format!("Serde parsing Error: {err}").as_str()))
	}
}

impl Display for VersionString {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "{}", self.0)
	}
}
/// Forgiving by design, and deliberately *not* routed through the
/// panicking [`From<&str>`]: these keys come off the spine's record rows
/// and the op log (`super::spine`, `super::oplog`), so a single malformed
/// one used to be a boot panic-loop — the box would never come up again
/// (the hardening plan's R6). A key that doesn't parse is kept verbatim,
/// un-normalized, with one warning: it resolves to nothing, serves
/// nothing, and stays visible instead of taking the whole record with it.
/// The HTTP doors never reach this — they parse a [`Version`]'s fields and
/// answer 400 — so nothing lenient here loosens a request.
impl<'de> Deserialize<'de> for VersionString {
	fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
	where
		D: serde::Deserializer<'de>,
	{
		let raw = String::deserialize(deserializer)?;
		// A derived artifact's key is *meant* to be unparseable as a
		// media version — that is what keeps it out of the planner's
		// space — so it loads verbatim without the warning a malformed
		// conversion key earns.
		if raw.starts_with('@') {
			return Ok(Self(raw));
		}
		Ok(Self::new(&raw).unwrap_or_else(|e| {
			log::warn!("Version key '{raw}' doesn't parse ({e:?}) — kept as written");
			Self(raw)
		}))
	}
}

#[cfg(test)]
mod test {
	use serde_json::json;

	use super::{Crop, Cut, Max, Ss, Version, VersionString};

	/// A derived artifact's key names an artifact, not a media request:
	/// it round-trips arbitrarily, refuses to parse as a [`Version`] (so
	/// the planner's search skips it), and loads off a row verbatim rather
	/// than earning the malformed-key warning.
	#[test]
	fn a_derived_key_is_outside_the_planners_space() {
		let key = VersionString::derived("embed", "potion-base-8M-f16+r1");
		assert_eq!(key.0, "@embed:potion-base-8M-f16+r1");
		assert!(key.is_derived());
		assert!(!VersionString::from("type=image/webp").is_derived());
		assert!(key.to_version().is_err(), "never a media request");
		// A base and its projection are different keys, so a later ask
		// under another capability is never the older one's answer.
		assert_ne!(key, VersionString::derived("embed", "other-model"));
		assert_ne!(
			VersionString::derived("hear", "lanli-hear-v1"),
			VersionString::derived("embed", "lanli-hear-v1")
		);
		// It survives the spine's forgiving loader without a warning and
		// without being rewritten.
		let back: VersionString =
			serde_json::from_str(&serde_json::to_string(&key).unwrap()).unwrap();
		assert_eq!(back, key);
	}

	#[test]
	fn version_string() {
		assert_eq!(
			"type=img/test",
			VersionString::from("type=img/test").0,
			"Should parse strings without quotes correctly."
		);
		assert_eq!(
			"max=100x100&type=img/test",
			VersionString::from("max=100&type=img/test").0,
			"Should only allow Version key and should reorder alphabetically."
		);
		assert_eq!(
			"max=x100&type=img/test",
			VersionString::from("max=x100&type=img/test").0,
			"Should only allow Version key and should reorder alphabetically."
		);
		assert_eq!(
			"max=100x&type=img/test",
			VersionString::from("max=100x&type=img/test").0,
			"Should only allow Version key and should reorder alphabetically."
		);
		assert_eq!(
			"max=100_2&type=img/test",
			VersionString::from("max=100_2&type=img/test").0,
			"Should only allow Version key and should reorder alphabetically."
		);
	}

	/// A two-part `max` whose sides aren't numbers used to be swallowed:
	/// both `parse().ok()`s turned into `None`, and the key was rewritten as
	/// `max=x` — the spelling of "no bound at all" — so a typo asked for
	/// less than it meant to. An empty side is a real "no bound here"
	/// (`max=100x`); a non-empty side that doesn't parse is a 400.
	#[test]
	fn a_malformed_two_part_max_is_refused_not_read_as_no_bound() {
		let answer = VersionString::new("max=abcxdef&type=img/test");
		assert!(
			answer.is_err(),
			"a typo'd bound must not answer Ok; got {:?}",
			answer.map(|v| v.0)
		);
	}

	/// A version key that can't be parsed used to take the whole box with
	/// it: `Deserialize` routed through the panicking `From<&str>`, and
	/// records come off the spine and the op log at boot — so one bad key
	/// meant a panic-loop nobody could boot out of (the hardening plan's
	/// R6). Now it loads verbatim, warns once, and the record's other
	/// versions are untouched.
	#[test]
	fn a_malformed_persisted_version_key_loads_with_a_warning_not_a_panic() {
		use crate::db::{Media, VersionInfo};

		let good = VersionString::from("type=image/webp");
		let hostile = VersionString("too=many=equals".into());
		let mut media = Media {
			name: "keepsake.jpg".into(),
			..Default::default()
		};
		media.versions.insert(good.clone(), VersionInfo::default());
		media
			.versions
			.insert(hostile.clone(), VersionInfo::default());

		let json = serde_json::to_string(&media).unwrap();
		let back: Media = serde_json::from_str(&json).unwrap();

		// The record loaded whole — the hostile key rode along as written
		assert_eq!(back.versions.len(), 2);
		assert!(back.versions.contains_key(&hostile), "kept verbatim");
		// ...un-normalized, and still resolving to nothing, which is what
		// makes keeping it safe
		let (key, _) = back.versions.get_key_value(&hostile).unwrap();
		assert_eq!(key.0, "too=many=equals");
		assert!(key.to_version().is_err());
		// The record's other versions still serve
		assert!(back.versions.contains_key(&good));
		assert_eq!(
			back.versions.get_key_value(&good).unwrap().0.0,
			"type=image/webp"
		);
		assert_eq!(
			good.to_version().unwrap()._type.as_deref(),
			Some("image/webp")
		);
	}

	#[test]
	fn version_string_errors() {
		assert!(VersionString::new("key_without_value").is_err());
		assert!(VersionString::new("too=many=equals").is_err());
		assert!(VersionString::new("unknown_key=1").is_err());
		assert!(VersionString::new("").is_ok(), "empty is the original file");
	}

	#[test]
	fn strict_is_a_flag_with_one_spelling() {
		// On has one spelling in a key, whatever the caller typed
		for s in ["strict=1", "strict=true"] {
			assert_eq!(
				VersionString::from(&format!("{s}&type=image/jpeg") as &str).0,
				"strict=1&type=image/jpeg"
			);
		}
		// Off is the same key as never saying it
		for s in ["strict=0", "strict=false"] {
			assert_eq!(
				VersionString::from(&format!("{s}&type=image/jpeg") as &str).0,
				"type=image/jpeg"
			);
		}
		assert!(VersionString::new("strict=maybe").is_err());
		// Alone it asks for nothing: the original
		assert!(
			VersionString::from("strict=1")
				.to_version()
				.unwrap()
				.is_empty()
		);
		assert!(
			!Version {
				strict: true,
				..Default::default()
			}
			.has_transform(),
			"a flag on the format is not a transform"
		);
	}

	#[test]
	fn version_is_empty() {
		assert!(Version::default().is_empty());
		assert!(
			!Version {
				_type: Some("image/webp".into()),
				..Default::default()
			}
			.is_empty()
		);
		assert!(
			!Version {
				c_v: Some("libsvtav1".into()),
				..Default::default()
			}
			.is_empty()
		);
		assert!(
			!Version {
				fps: Some(24),
				..Default::default()
			}
			.is_empty()
		);
		assert!(
			!Version {
				ss: Some(Ss::Ms(1000)),
				..Default::default()
			}
			.is_empty()
		);
		assert!(
			!Version {
				page: Some(2),
				..Default::default()
			}
			.is_empty()
		);
		assert!(
			!Version {
				sprite: Some(160),
				..Default::default()
			}
			.is_empty()
		);
	}

	#[test]
	fn transform_roundtrip() {
		// Every field round-trips through the key, so a key always describes its
		// artifact exactly
		for s in [
			"crop=800x600+10+20",
			"crop=800x600+0+0",
			"cut=1.5-30",
			"cut=-30",
			"cut=10-",
			"fps=24",
			"ss=5",
			"ss=50%",
			"ss=1.25",
			"page=2",
			"sprite=160",
		] {
			assert_eq!(VersionString::from(s).0, s, "round-tripping {s}");
		}
		// A '+' in a query string arrives as a space
		assert_eq!(
			VersionString::from("crop=800x600 10 20").0,
			"crop=800x600+10+20"
		);
		// Keys sort alphabetically, so new fields need no ordering work
		assert_eq!(
			VersionString::from("ss=1&crop=10x10+0+0&type=image/webp").0,
			"crop=10x10+0+0&ss=1&type=image/webp"
		);
	}

	#[test]
	fn transform_parse_errors() {
		for s in [
			"crop=0x600+0+0",
			"crop=800x600+0+0+0",
			"crop=800+600",
			"crop=-8x600+0+0",
			"cut=30",    // needs the range separator
			"cut=30-10", // ends before it starts
			"cut=abc-",
			"fps=0",
			"fps=24.5",
			"ss=101%",
			"ss=-1",
			"page=-1",
			"page=1.5",
			"sprite=0", // a tile has to have a width
		] {
			assert!(VersionString::new(s).is_err(), "'{s}' should not parse");
		}
		// A missing offset means zero
		assert_eq!(VersionString::from("crop=800x600+7").0, "crop=800x600+7+0");
	}

	#[test]
	fn transform_tuple_compares_all_fields() {
		let base = Version::default();
		assert!(!base.has_transform());
		let variants = [
			Version {
				crop: Some(Crop {
					w: 10,
					h: 10,
					x: 0,
					y: 0,
				}),
				..Default::default()
			},
			Version {
				cut: Some(Cut {
					start: 1000,
					end: None,
				}),
				..Default::default()
			},
			Version {
				ss: Some(Ss::Ms(1000)),
				..Default::default()
			},
			Version {
				page: Some(2),
				..Default::default()
			},
			Version {
				sprite: Some(160),
				..Default::default()
			},
		];
		for v in &variants {
			assert!(v.has_transform());
			assert_ne!(v.transform(), base.transform());
		}
		// A bound is not a transform
		let bounded = Version {
			fps: Some(24),
			max: Some(Max::Area(100)),
			..Default::default()
		};
		assert!(!bounded.has_transform());
		assert_eq!(bounded.transform(), base.transform());
	}

	#[test]
	fn max_roundtrip() {
		let cases = [
			("100x100", Max::Absolute(Some(100), Some(100))),
			("x100", Max::Absolute(None, Some(100))),
			("100x", Max::Absolute(Some(100), None)),
			("100_2", Max::Area(10000)),
		];
		for (s, max) in cases {
			let parsed: Max = serde_json::from_value(json!(s)).unwrap();
			assert_eq!(parsed, max, "parsing {s}");
			assert_eq!(
				serde_json::to_value(&max).unwrap(),
				json!(s),
				"serializing {s}"
			);
		}
		// A bare number means a square bound
		let parsed: Max = serde_json::from_value(json!("100")).unwrap();
		assert_eq!(parsed, Max::Absolute(Some(100), Some(100)));
		assert!(serde_json::from_value::<Max>(json!("abc")).is_err());
	}
}
