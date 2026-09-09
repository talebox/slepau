//! `dacru takeout <dir>` — a Google Takeout, moved in.
//!
//! Promise 9's named migration (`docs/talebox_plan.md`): *"without Google"
//! begins by moving out cleanly*. This is **not** an ingest.
//! [`crate::ingest`] mirrors a machine's folders into the attic — `kept`
//! records the gallery never shows — because a home dir is a backup. A
//! Takeout is somebody's photo library, and it belongs in the gallery,
//! with its albums and its dates. So it is a **folder drop**, shaped
//! exactly like the one the web makes when you drag a folder onto it
//! (`web/common/stores/media.ts`), and nothing is invented on the node:
//!
//! - **the album is `X-Path`** — the folder a photo sat in, which media
//!   keeps as `arrival.path`; one import is one `X-Batch`, which is what
//!   "came in together" means to the librarian (`docs/lanli.md`).
//! - **the date is the sidecar's `photoTakenTime`**, set through the
//!   record patch as the date ladder's hand-set rung. Google's timestamp
//!   is what *your old library believed*, corrected by hand over the
//!   years, and it has to outlive whatever the bytes' EXIF says — `told`
//!   is the one rung nothing below can overwrite (`slepau/kurji/src/db/taken.rs`).
//! - **the re-run is harmless** — media dedups on content (`by_hash`), so
//!   a second run over the same tree makes no second record, and the
//!   have-protocol keeps the bytes home before that even comes up.
//!
//! Every file we decide not to carry is receipted — [`crate::ingest`]'s
//! rule, kept: every byte we decided not to carry, accounted for. A kill
//! -9 mid-run is answered by running it again: the manifest is only an
//! optimization, the content address is the correctness.
//!
//! ## Pairing, which is most of the job
//!
//! Google writes a photo's facts into a JSON file beside it, and has
//! spelled that file five different ways over the years — plus truncation
//! at a byte limit the photo's own name never sees, plus a counter that
//! moves to the far side of the extension for duplicates. [`pair`] is
//! that whole mess, pure and folder-at-a-time, with no wire and no node.

use std::{
	collections::{HashMap, HashSet},
	fs,
	io::{self, BufWriter, Write},
	path::{Path, PathBuf},
	time::{SystemTime, UNIX_EPOCH},
};

use client::{
	batch,
	conn::{self, Config},
	hosts::query_escape,
	secret::TokenStore,
};
use serde::{Deserialize, Serialize};

use crate::ingest::{fmt_bytes, fmt_count, mtime_ns, out_key};

// ── what a Takeout is made of ───────────────────────────────────────────

/// What a Google Photos library actually holds, and what each kind is on
/// the wire. A file with any other extension is somebody else's business:
/// it is receipted and left where it is, because the gallery is for
/// photos and a Takeout also ships HTML, CSV and a browser shim.
const KINDS: &[(&str, &str)] = &[
	("jpg", "image/jpeg"),
	("jpeg", "image/jpeg"),
	("png", "image/png"),
	("gif", "image/gif"),
	("webp", "image/webp"),
	("heic", "image/heic"),
	("heif", "image/heif"),
	("avif", "image/avif"),
	("tif", "image/tiff"),
	("tiff", "image/tiff"),
	("bmp", "image/bmp"),
	("dng", "image/x-adobe-dng"),
	("cr2", "image/x-canon-cr2"),
	("nef", "image/x-nikon-nef"),
	("arw", "image/x-sony-arw"),
	("orf", "image/x-olympus-orf"),
	("rw2", "image/x-panasonic-rw2"),
	("raf", "image/x-fuji-raf"),
	("mp4", "video/mp4"),
	("m4v", "video/x-m4v"),
	("mov", "video/quicktime"),
	("avi", "video/x-msvideo"),
	("mkv", "video/x-matroska"),
	("webm", "video/webm"),
	("3gp", "video/3gpp"),
	("mpg", "video/mpeg"),
	("mpeg", "video/mpeg"),
	("mts", "video/mp2t"),
];

/// Takeout's own paperwork — never a photo, never a photo's sidecar.
const HOUSEKEEPING: &[&str] = &[
	"archive_browser.html",
	"print-subscriptions.json",
	"shared_album_comments.json",
	"user-generated-memory-titles.json",
];

/// The album's own card, not any one photo's. It carries the album title
/// and its description, and today there is nowhere on a media record to
/// put either — so it is receipted by name, never imported.
const ALBUM_CARD: &[&str] = &["metadata.json", "album-metadata.json"];

/// Google's marker for a derivative it made from your edit, in the
/// locales it is known to write. These have no sidecar of their own —
/// see [`pair`]'s third pass for what happens to them.
const EDITED: &[&str] = &[
	"-edited",
	"-bearbeitet",
	"-bewerkt",
	"-modifié",
	"-modificato",
	"-editado",
	"-edytowane",
	"-redigerad",
	"-muokattu",
	"-redigeret",
];

/// The folders Takeout builds around your photos. They are the archive's
/// scaffolding, not anything you named, so they never become an album.
const SCAFFOLD: &[&str] = &["takeout", "google photos", "google fotos"];

/// The header the folder a drop came in rides on — media keeps it as
/// `arrival.path`. `X-Batch` comes from [`batch::X_BATCH`]; this one has
/// no home in the core yet because only the web sends it.
const X_PATH: &str = "X-Path";

/// kurji's record patch, where the told date lands. `POST` has
/// [`conn::MEDIA_POST`]; this door is a PATCH, so it is spelled here.
fn media_patch(id: &str) -> String { format!("/kurji/{id}") }

/// A name's extension, lowercased, without the dot — `""` when it has none
fn ext_of(name: &str) -> String {
	split_ext(name).1.trim_start_matches('.').to_lowercase()
}

/// `("IMG_0001(1)", ".jpg")` — the last dot wins, and a name that is all
/// extension (`.hidden`) has none
fn split_ext(name: &str) -> (&str, &str) {
	match name.rfind('.') {
		Some(i) if i > 0 => name.split_at(i),
		_ => (name, ""),
	}
}

/// Is this a photo or a video we can carry?
fn is_media(name: &str) -> bool { mime_of(name).is_some() }

/// The content type for a name, or `None` when it isn't ours to carry.
/// media sniffs the bytes anyway; this is what a polite client sends.
fn mime_of(name: &str) -> Option<&'static str> {
	let ext = ext_of(name);
	KINDS.iter().find(|(e, _)| *e == ext).map(|(_, m)| *m)
}

fn is_json(name: &str) -> bool { ext_of(name) == "json" }

fn is_housekeeping(name: &str) -> bool {
	let lower = name.to_lowercase();
	HOUSEKEEPING.contains(&lower.as_str())
}

fn is_album_card(name: &str) -> bool {
	let lower = name.to_lowercase();
	ALBUM_CARD.contains(&lower.as_str())
}

/// `Photos from 2019` — Google's own year bucket, which is where every
/// photo lands that you never filed anywhere. It is not an album a person
/// made, so it is not sent as one: filing it would invent a group nobody
/// asked for, and the year is already in the date. Known caveat: Google
/// writes this folder in the export's locale, and only the English
/// spelling is recognized here.
fn is_bucket(name: &str) -> bool {
	let lower = name.to_lowercase();
	let Some(year) = lower.strip_prefix("photos from ") else {
		return false;
	};
	year.len() == 4 && year.chars().all(|c| c.is_ascii_digit())
}

fn is_scaffold(name: &str) -> bool {
	let lower = name.to_lowercase();
	SCAFFOLD.contains(&lower.as_str())
}

/// The album a folder stands for, as `X-Path` spells it: the path
/// relative to the import root, with Takeout's own scaffolding shaved off
/// the front and its year buckets dropped. `""` means "no album" — a
/// plain drop, exactly what dragging loose files onto the gallery does.
pub(crate) fn album_of(rel_dir: &str) -> String {
	let mut parts: Vec<&str> = rel_dir.split('/').filter(|p| !p.is_empty()).collect();
	while parts.first().is_some_and(|p| is_scaffold(p)) {
		parts.remove(0);
	}
	parts.retain(|p| !is_bucket(p));
	parts.join("/")
}

// ── pairing ─────────────────────────────────────────────────────────────

/// What one folder's names pair up to.
#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) struct Paired {
	/// photo name → the sidecar that holds its facts
	pub(crate) sidecar: HashMap<String, String>,
	/// photo name → the photo it took its facts from, for the derivatives
	/// Google never writes a sidecar for
	pub(crate) inherited: HashMap<String, String>,
}

/// The sidecar names Google is known to write for `name`, best first.
fn candidates(name: &str) -> Vec<String> {
	let mut v = vec![
		// Since mid-2024 the long spelling; before that, the short one.
		// One export holds both, because Google changed its mind partway
		// through and never went back to rename anything.
		format!("{name}.supplemental-metadata.json"),
		format!("{name}.json"),
	];
	if let Some((base, n, ext)) = counted(name) {
		// The duplicate dance: two photos of the same name become
		// `IMG_0001.jpg` and `IMG_0001(1).jpg`, but the second one's
		// sidecar keeps the counter on the *far side* of the extension —
		// `IMG_0001.jpg(1).json`. Nobody knows why.
		v.push(format!("{base}{ext}({n}).json"));
		v.push(format!("{base}{ext}({n}).supplemental-metadata.json"));
		v.push(format!("{base}{ext}.supplemental-metadata({n}).json"));
	}
	v
}

/// `IMG_0001(1).jpg` → `("IMG_0001", "1", ".jpg")`, and `None` for a name
/// with no counter on it.
fn counted(name: &str) -> Option<(String, String, String)> {
	let (stem, ext) = split_ext(name);
	let open = stem.rfind('(')?;
	let inner = stem.get(open + 1..)?.strip_suffix(')')?;
	if inner.is_empty() || !inner.chars().all(|c| c.is_ascii_digit()) {
		return None;
	}
	Some((stem[..open].to_owned(), inner.to_owned(), ext.to_owned()))
}

/// The photo a derivative was made from — `IMG_0005-edited.jpg` →
/// `IMG_0005.jpg` — or `None` when the name carries no edit marker.
fn origin_of(name: &str) -> Option<String> {
	let (stem, ext) = split_ext(name);
	let lower = stem.to_lowercase();
	let marker = EDITED.iter().find(|m| lower.ends_with(*m))?;
	Some(format!("{}{ext}", &stem[..stem.len() - marker.len()]))
}

/// A folder's photos, paired with the sidecars that date them.
///
/// Three passes, and the order is the point:
///
/// 1. **The spellings** — each photo asks for the names Google is known
///    to write ([`candidates`]), first come first served, so no two
///    photos ever share one sidecar.
/// 2. **The truncated ones** — Google cuts the *sidecar's* name at a byte
///    limit while leaving the photo's alone, so what's left is a prefix.
///    A leftover sidecar is given to a photo only when exactly one photo
///    could have produced it; an ambiguous prefix is left unpaired rather
///    than guessed at, and its photo imports undated.
/// 3. **The derivatives** — `-edited` and its translations have no
///    sidecar of their own, ever. They **inherit** the original's rather
///    than being skipped: the edit is usually the picture the person
///    actually keeps, dropping it would lose a photo, and landing it
///    undated would file it wrong on the timeline. Different bytes, so it
///    is its own record — not a duplicate.
pub(crate) fn pair(names: &[String]) -> Paired {
	let mut out = Paired::default();
	let media: Vec<&String> = names.iter().filter(|n| is_media(n)).collect();
	// The album's own card and Takeout's paperwork are never a photo's
	let mut loose: Vec<&String> = names
		.iter()
		.filter(|n| is_json(n) && !is_album_card(n) && !is_housekeeping(n))
		.collect();
	loose.sort();
	let by_name: HashMap<String, &String> =
		loose.iter().map(|n| (n.to_lowercase(), *n)).collect();
	let mut claimed: HashSet<String> = HashSet::new();

	for name in &media {
		for cand in candidates(name) {
			let key = cand.to_lowercase();
			if claimed.contains(&key) {
				continue;
			}
			if let Some(actual) = by_name.get(&key) {
				claimed.insert(key);
				out.sidecar.insert((*name).clone(), (*actual).clone());
				break;
			}
		}
	}

	for json in &loose {
		let key = json.to_lowercase();
		if claimed.contains(&key) {
			continue;
		}
		let stem = key.strip_suffix(".json").unwrap_or(&key);
		// A one-letter prefix would match half the folder; a cut name is
		// long by construction, so nothing short is worth guessing on
		if stem.len() < 8 {
			continue;
		}
		let mut hits = media.iter().filter(|m| {
			if out.sidecar.contains_key(**m) {
				return false;
			}
			let lower = m.to_lowercase();
			let long = format!("{lower}.supplemental-metadata");
			let cut = |full: &str| full.len() > stem.len() && full.starts_with(stem);
			cut(&lower) || cut(&long)
		});
		if let (Some(only), None) = (hits.next(), hits.next()) {
			claimed.insert(key);
			out.sidecar.insert((*only).clone(), (*json).clone());
		}
	}

	for name in &media {
		if out.sidecar.contains_key(*name) {
			continue;
		}
		let Some(origin) = origin_of(name) else {
			continue;
		};
		let lower = origin.to_lowercase();
		if let Some(from) = media
			.iter()
			.find(|m| m.to_lowercase() == lower && out.sidecar.contains_key(**m))
		{
			out.inherited.insert((*name).clone(), (*from).clone());
		}
	}
	out
}

// ── the sidecar's facts ─────────────────────────────────────────────────

/// What a sidecar gave us, and what it carried that we had nowhere to put.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Facts {
	/// `photoTakenTime.timestamp` — seconds, and the only date here worth
	/// keeping. `creationTime` is when Google's servers got the file, not
	/// when the shutter went, so it is never read: a fabricated date is
	/// worse than none (the ladder's own rule, `slepau/kurji/src/db/taken.rs`).
	pub(crate) taken: Option<i64>,
	/// The facts Google keeps that a media record has no room for. Named
	/// in the receipt so nobody has to diff two libraries to find out what
	/// didn't come across.
	pub(crate) dropped: Vec<&'static str>,
}

/// Reads one sidecar. A sidecar that won't parse is not a failure — the
/// photo still imports, undated, and the receipt says so.
pub(crate) fn facts_of(json: &str) -> Facts {
	let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else {
		return Facts::default();
	};
	let taken = v
		.get("photoTakenTime")
		.and_then(|t| t.get("timestamp"))
		.and_then(|t| match t {
			serde_json::Value::String(s) => s.parse::<i64>().ok(),
			other => other.as_i64(),
		})
		.filter(|ts| *ts > 0);
	let mut dropped = Vec::new();
	let said = |key: &str| -> bool {
		match v.get(key) {
			Some(serde_json::Value::String(s)) => !s.is_empty(),
			Some(serde_json::Value::Array(a)) => !a.is_empty(),
			Some(serde_json::Value::Bool(b)) => *b,
			Some(serde_json::Value::Object(o)) => !o.is_empty(),
			_ => false,
		}
	};
	for key in ["description", "people", "favorited"] {
		if said(key) {
			dropped.push(match key {
				"description" => "description",
				"people" => "people",
				_ => "favorited",
			});
		}
	}
	// `geoData` is always present and usually all zeroes — only a real
	// fix is a fact somebody would miss
	if v
		.get("geoData")
		.and_then(|g| g.get("latitude"))
		.and_then(|l| l.as_f64())
		.is_some_and(|l| l != 0.0)
	{
		dropped.push("place");
	}
	Facts { taken, dropped }
}

/// An album card's title, for the receipt — the one thing on it worth
/// naming to a human who wonders where their album names went.
fn card_title(json: &str) -> String {
	serde_json::from_str::<serde_json::Value>(json)
		.ok()
		.and_then(|v| v.get("title").and_then(|t| t.as_str()).map(str::to_owned))
		.unwrap_or_default()
}

// ── the plan ────────────────────────────────────────────────────────────

/// One photo the run will carry.
pub(crate) struct Photo {
	/// Relative to the import root, `/`-separated
	pub(crate) rel: String,
	pub(crate) abs: PathBuf,
	/// What media stores as the record's name
	pub(crate) name: String,
	/// The `X-Path` this photo rides with — [`album_of`]
	pub(crate) album: String,
	pub(crate) size: u64,
	pub(crate) mtime: u64,
	/// The sidecar's capture date, when it had one
	pub(crate) taken: Option<i64>,
	pub(crate) hash: Option<String>,
}

/// One line of the receipt: tab-separated, one kind per first field, the
/// way [`crate::ingest`]'s is — a human reads it, and so will the
/// librarian one day.
pub(crate) enum Line {
	/// `sidecar\t<path>\t<bytes>` — read for its facts, never imported
	Sidecar { rel: String, bytes: u64 },
	/// `album\t<path>\t<bytes>\t<title>` — the album's own card
	Album {
		rel: String,
		bytes: u64,
		title: String,
	},
	/// `house\t<path>\t<bytes>` — Takeout's own paperwork
	House { rel: String, bytes: u64 },
	/// `other\t<path>\t<bytes>` — not a photo, so not the gallery's
	Other { rel: String, bytes: u64 },
	/// `undated\t<path>` — imported, but Google lost its JSON
	Undated { rel: String },
	/// `inherited\t<path>\t<from>` — a derivative dated off its original
	Inherited { rel: String, from: String },
	/// `dup\t<path>\t<of>` — the same bytes, filed twice by Google; one
	/// record, and the album's copy is the one that names it
	Dup { rel: String, of: String },
	/// `dropped\t<path>\t<facts>` — what the sidecar knew and we couldn't
	/// carry
	Dropped { rel: String, facts: String },
	/// `symlink\t<path>\t<target>` — never followed
	Symlink { rel: String, target: String },
	/// `special\t<path>` — fifos, sockets, devices
	Special { rel: String },
	/// `unreadable\t<path>\t<bytes>\t<why>`
	Unreadable {
		rel: String,
		bytes: u64,
		why: String,
	},
	/// `refused\t<path>\t<why>` — the node said no to this one
	Refused { rel: String, why: String },
}

#[derive(Default)]
pub(crate) struct Plan {
	pub(crate) photos: Vec<Photo>,
	pub(crate) lines: Vec<Line>,
	/// Every byte we decided not to carry
	pub(crate) skipped: u64,
}

impl Plan {
	/// How many albums this import will file under — the year buckets and
	/// loose photos are not one of them
	fn albums(&self) -> usize {
		self
			.photos
			.iter()
			.filter(|p| !p.album.is_empty())
			.map(|p| p.album.as_str())
			.collect::<HashSet<_>>()
			.len()
	}
}

/// Walks the export: what to carry, what to leave, and why. No hashing,
/// no wire — [`crate::rehearse`]'s discipline, so the plan can be read
/// before a byte moves.
pub(crate) fn plan(root: &Path) -> io::Result<Plan> {
	fs::read_dir(root)?;
	let mut plan = Plan::default();
	walk(root, "", &mut plan);
	Ok(plan)
}

fn walk(dir: &Path, rel_dir: &str, plan: &mut Plan) {
	let rd = match fs::read_dir(dir) {
		Ok(rd) => rd,
		Err(err) => {
			plan.lines.push(Line::Unreadable {
				rel: rel_dir.to_owned(),
				bytes: 0,
				why: err.to_string(),
			});
			return;
		},
	};
	let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
	// Sorted, so two runs of the same tree write the same receipt
	entries.sort_by_key(|e| e.file_name());
	let mut names = Vec::new();
	let mut files = Vec::new();
	let mut subdirs = Vec::new();
	for entry in entries {
		let name = entry.file_name().to_string_lossy().into_owned();
		let rel = under(rel_dir, &name);
		let Ok(kind) = entry.file_type() else {
			plan.lines.push(Line::Unreadable {
				rel,
				bytes: 0,
				why: "couldn't stat".into(),
			});
			continue;
		};
		if kind.is_symlink() {
			// Google's export has none; one here is somebody's own
			// arrangement, and following it would carry the bytes twice
			let target = fs::read_link(entry.path())
				.map(|t| t.to_string_lossy().into_owned())
				.unwrap_or_default();
			plan.lines.push(Line::Symlink { rel, target });
		} else if kind.is_dir() {
			subdirs.push((name, entry.path()));
		} else if kind.is_file() {
			match entry.metadata() {
				Ok(md) => {
					names.push(name.clone());
					files.push((name, entry.path(), md));
				},
				Err(err) => plan.lines.push(Line::Unreadable {
					rel,
					bytes: 0,
					why: err.to_string(),
				}),
			}
		} else {
			plan.lines.push(Line::Special { rel });
		}
	}

	let paired = pair(&names);
	let album = album_of(rel_dir);
	for (name, abs, md) in files {
		let rel = under(rel_dir, &name);
		let bytes = md.len();
		if is_album_card(&name) {
			let title = fs::read_to_string(&abs)
				.map(|j| card_title(&j))
				.unwrap_or_default();
			plan.skipped += bytes;
			plan.lines.push(Line::Album { rel, bytes, title });
			continue;
		}
		if is_housekeeping(&name) {
			plan.skipped += bytes;
			plan.lines.push(Line::House { rel, bytes });
			continue;
		}
		if is_json(&name) {
			// Its facts ride on the photo it belongs to; its bytes stay
			plan.skipped += bytes;
			plan.lines.push(Line::Sidecar { rel, bytes });
			continue;
		}
		if !is_media(&name) {
			plan.skipped += bytes;
			plan.lines.push(Line::Other { rel, bytes });
			continue;
		}
		let (side, from) = match paired.sidecar.get(&name) {
			Some(s) => (Some(s), None),
			None => match paired.inherited.get(&name) {
				Some(origin) => (paired.sidecar.get(origin), Some(origin.clone())),
				None => (None, None),
			},
		};
		let facts = side
			.and_then(|s| fs::read_to_string(dir.join(s)).ok())
			.map(|j| facts_of(&j))
			.unwrap_or_default();
		if let Some(origin) = from {
			plan.lines.push(Line::Inherited {
				rel: rel.clone(),
				from: origin,
			});
		}
		if facts.taken.is_none() {
			// Never dropped for it — the door's own ladder still has EXIF
			// and the filename to try
			plan.lines.push(Line::Undated { rel: rel.clone() });
		}
		if !facts.dropped.is_empty() {
			plan.lines.push(Line::Dropped {
				rel: rel.clone(),
				facts: facts.dropped.join(","),
			});
		}
		plan.photos.push(Photo {
			rel,
			abs,
			name,
			album: album.clone(),
			size: bytes,
			mtime: mtime_ns(&md),
			taken: facts.taken,
			hash: None,
		});
	}

	for (name, path) in subdirs {
		walk(&path, &under(rel_dir, &name), plan);
	}
}

fn under(rel_dir: &str, name: &str) -> String {
	if rel_dir.is_empty() {
		name.to_owned()
	} else {
		format!("{rel_dir}/{name}")
	}
}

// ── the manifest ────────────────────────────────────────────────────────

/// One manifest line: what a path was, and what became of it. Read back
/// next run so unchanged `(size, mtime)` skips the rehash and a photo
/// already on record skips the wire entirely.
#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct Kept {
	pub(crate) path: String,
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub(crate) album: String,
	pub(crate) size: u64,
	pub(crate) mtime: u64,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub(crate) blake3: Option<String>,
	/// The capture date the *record* carries — not what the sidecar
	/// wanted. The two differ exactly until the patch lands.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub(crate) taken: Option<i64>,
	/// The record these bytes landed on
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub(crate) id: Option<String>,
}

fn read_manifest(path: &Path) -> Vec<Kept> {
	let Ok(text) = fs::read_to_string(path) else {
		return Vec::new();
	};
	text
		.lines()
		.filter_map(|l| serde_json::from_str::<Kept>(l).ok())
		.collect()
}

/// Written whole then renamed, so a crash mid-write leaves the previous
/// manifest intact for the next run to resume from.
fn write_manifest(path: &Path, kept: &[Kept]) -> io::Result<()> {
	let tmp = path.with_extension("tmp");
	{
		let mut w = BufWriter::new(fs::File::create(&tmp)?);
		for k in kept {
			writeln!(w, "{}", serde_json::to_string(k)?)?;
		}
		w.flush()?;
	}
	fs::rename(&tmp, path)
}

fn write_receipt(path: &Path, root: &Path, lines: &[Line], total: u64) -> io::Result<()> {
	let mut w = BufWriter::new(fs::File::create(path)?);
	writeln!(w, "# dacru takeout — {}", root.display())?;
	writeln!(
		w,
		"# what came across, what didn't, and why — fields are tab-separated"
	)?;
	for line in lines {
		match line {
			Line::Sidecar { rel, bytes } => writeln!(w, "sidecar\t{rel}\t{bytes}")?,
			Line::Album { rel, bytes, title } => writeln!(w, "album\t{rel}\t{bytes}\t{title}")?,
			Line::House { rel, bytes } => writeln!(w, "house\t{rel}\t{bytes}")?,
			Line::Other { rel, bytes } => writeln!(w, "other\t{rel}\t{bytes}")?,
			Line::Undated { rel } => writeln!(w, "undated\t{rel}")?,
			Line::Inherited { rel, from } => writeln!(w, "inherited\t{rel}\t{from}")?,
			Line::Dup { rel, of } => writeln!(w, "dup\t{rel}\t{of}")?,
			Line::Dropped { rel, facts } => writeln!(w, "dropped\t{rel}\t{facts}")?,
			Line::Symlink { rel, target } => writeln!(w, "symlink\t{rel}\t{target}")?,
			Line::Special { rel } => writeln!(w, "special\t{rel}")?,
			Line::Unreadable { rel, bytes, why } => {
				writeln!(w, "unreadable\t{rel}\t{bytes}\t{why}")?
			},
			Line::Refused { rel, why } => writeln!(w, "refused\t{rel}\t{why}")?,
		}
	}
	writeln!(w, "total\t{total}")?;
	w.flush()
}

// ── the wire ────────────────────────────────────────────────────────────

/// This import's id: `takeout_<seconds, base 36>_<a tail>`. One run is one
/// drop — it rides `X-Batch` on every photo of it and media keeps it as
/// `arrival.batch`, which is what "came in together" means to the
/// librarian. Shaped like the web's `drop_…` and `client::batch`'s
/// `ingest_…`, named for its own door. Only `[0-9a-z_]`: header-clean, and
/// exactly what media keeps.
pub(crate) fn run_id() -> String {
	let now = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.unwrap_or_default();
	let tail = u64::from(std::process::id()) ^ u64::from(now.subsec_nanos());
	format!("takeout_{}_{}", base36(now.as_secs()), base36(tail))
}

fn base36(mut n: u64) -> String {
	const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
	if n == 0 {
		return "0".into();
	}
	let mut out = Vec::new();
	while n > 0 {
		out.push(DIGITS[(n % 36) as usize]);
		n /= 36;
	}
	out.reverse();
	String::from_utf8(out).expect("base-36 digits are ascii")
}

/// A no from the node about one photo, or a wire that never answered. The
/// first costs a receipt line; the second ends the run, because a node
/// that stopped talking will not have taken the next photo either.
enum Nope {
	Refused(String),
	Wire(String),
}

/// The record media answered with. Everything else on it is the
/// gallery's business, not ours.
#[derive(Deserialize)]
struct Landed {
	id: String,
	#[serde(default)]
	taken: Option<Dated>,
}

#[derive(Deserialize)]
struct Dated {
	ts: i64,
}

/// Attempts per request, and the first wait — [`client::batch`]'s shape,
/// plus 429: kurji's own door has no per-ip limit today, but a bulk
/// import is exactly the traffic that earns one, and waiting is the right
/// answer to being asked to slow down. A 4xx that isn't 429 is an answer,
/// not weather.
const TRIES: u32 = 4;
const RETRY_START: std::time::Duration = std::time::Duration::from_secs(1);

async fn call(
	cfg: &Config,
	method: &str,
	endpoint: &str,
	token: &str,
	content_type: &str,
	headers: &[(&str, &str)],
	body: Vec<u8>,
) -> Result<String, Nope> {
	let patience = conn::upload_timeout(body.len());
	let mut wait = RETRY_START;
	let mut last = String::new();
	for attempt in 0..TRIES {
		if attempt > 0 {
			tokio::time::sleep(wait).await;
			wait *= 2;
		}
		let sent = tokio::time::timeout(
			patience,
			conn::send_raw(
				cfg,
				method,
				endpoint,
				Some(token),
				content_type,
				headers,
				&body,
			),
		)
		.await;
		match sent {
			Ok(Ok((status, text))) if (200..300).contains(&status) => return Ok(text),
			Ok(Ok((429, _))) => last = "your node asked us to slow down".into(),
			Ok(Ok((status, text))) if status < 500 => {
				let why = text.trim();
				return Err(Nope::Refused(if why.is_empty() {
					format!("your node answered {status}")
				} else {
					format!("{status}: {why}")
				}));
			},
			Ok(Ok((status, _))) => last = format!("your node answered {status}"),
			Ok(Err(why)) => last = why,
			Err(_) => last = "the request took too long".into(),
		}
	}
	Err(Nope::Wire(last))
}

/// One photo through the same door the web's drag-and-drop uses: the
/// filename in the disposition, the run in `X-Batch`, the album in
/// `X-Path`. media answers with the record — which, when it already had
/// these bytes, is the record it already had.
async fn post(
	cfg: &Config,
	token: &str,
	run: &str,
	photo: &Photo,
) -> Result<Landed, Nope> {
	let bytes = fs::read(&photo.abs)
		.map_err(|err| Nope::Refused(format!("couldn't read it here: {err}")))?;
	let disposition = format!("attachment; filename*=UTF-8''{}", query_escape(&photo.name));
	let album = query_escape(&photo.album);
	let mut headers = vec![
		(batch::X_BATCH, run),
		("content-disposition", disposition.as_str()),
	];
	if !photo.album.is_empty() {
		headers.push((X_PATH, album.as_str()));
	}
	let mime = mime_of(&photo.name).unwrap_or("application/octet-stream");
	let text = call(cfg, "POST", conn::MEDIA_POST, token, mime, &headers, bytes).await?;
	serde_json::from_str(&text)
		.map_err(|_| Nope::Wire("your node's answer didn't make sense".into()))
}

/// The date ladder's hand-set rung. Google's `photoTakenTime` is a
/// person's word about their own library, so it goes on as one — and a
/// told date is the only rung a later probe can't quietly correct.
async fn set_date(cfg: &Config, token: &str, id: &str, ts: i64) -> Result<i64, Nope> {
	let body = format!("{{\"taken\":{{\"ts\":{ts}}}}}");
	let text = call(
		cfg,
		"PATCH",
		&media_patch(id),
		token,
		"application/json",
		&[],
		body.into_bytes(),
	)
	.await?;
	let landed: Landed = serde_json::from_str(&text)
		.map_err(|_| Nope::Wire("your node's answer didn't make sense".into()))?;
	Ok(landed.taken.map(|t| t.ts).unwrap_or(ts))
}

/// Does the record still need the date the sidecar carries? A photo whose
/// EXIF already put it on the same second is left alone — in a real
/// library that is most of them, and each one saved is one request the
/// import doesn't make.
pub(crate) fn date_needed(want: Option<i64>, on_record: Option<i64>) -> bool {
	want.is_some() && want != on_record
}

/// The album's copy of a photo goes first. Google files the same bytes in
/// an album *and* in a year bucket, and kurji's dedup keeps whichever
/// record got there first — including its `arrival.path`. So the copy
/// that knows its album leads, and a dated copy leads an undated one.
fn priority(photo: &Photo) -> (bool, bool, &str) {
	(photo.album.is_empty(), photo.taken.is_none(), &photo.rel)
}

#[derive(Default)]
pub(crate) struct Carried {
	/// Photos whose bytes crossed the wire
	pub(crate) sent: usize,
	pub(crate) sent_bytes: u64,
	/// Posted, and the node answered with a record it already had —
	/// `by_hash`, which is what makes a re-run harmless
	pub(crate) rejoined: usize,
	/// Skipped without a request: we knew the record and the node has it
	pub(crate) already: usize,
	pub(crate) dated: usize,
	pub(crate) refused: usize,
	pub(crate) lines: Vec<Line>,
	pub(crate) manifest: Vec<Kept>,
}

/// The wire half: one have-check, then one post per photo the node
/// doesn't already hold for us, then the dates. Serial on purpose — a
/// bulk import is the one client that could bury a node, and nothing here
/// is in a hurry.
pub(crate) async fn carry(
	cfg: &Config,
	token: &str,
	run: &str,
	photos: &[Photo],
	known: &[Kept],
	progress: bool,
) -> Result<Carried, String> {
	let mut out = Carried::default();
	// One record per unique blob: the second path with the same bytes is
	// receipted, not uploaded
	let mut order: Vec<usize> = (0..photos.len()).collect();
	order.sort_by(|a, b| priority(&photos[*a]).cmp(&priority(&photos[*b])));
	let mut carrier: HashMap<&str, usize> = HashMap::new();
	let mut carriers: Vec<usize> = Vec::new();
	let mut want: HashMap<usize, Option<i64>> = HashMap::new();
	for i in order {
		let Some(hash) = photos[i].hash.as_deref() else {
			continue;
		};
		match carrier.get(hash) {
			Some(&first) => {
				// The album's copy leads, but if it is the bucket's copy
				// that knows the date, the date still comes across
				if want[&first].is_none() {
					want.insert(first, photos[i].taken);
				}
				out.lines.push(Line::Dup {
					rel: photos[i].rel.clone(),
					of: photos[first].rel.clone(),
				});
			},
			None => {
				carrier.insert(hash, i);
				want.insert(i, photos[i].taken);
				carriers.push(i);
			},
		}
	}

	let unique: Vec<String> = carriers
		.iter()
		.filter_map(|i| photos[*i].hash.clone())
		.collect();
	if unique.is_empty() {
		return Ok(out);
	}
	if progress {
		println!("Checking what your node already has...");
	}
	let missing: HashSet<String> = batch::have(cfg, Some(token), Some(run), &unique)
		.await?
		.into_iter()
		.collect();
	let remembered: HashMap<&str, &Kept> = known
		.iter()
		.filter(|k| k.id.is_some())
		.filter_map(|k| k.blake3.as_deref().map(|h| (h, k)))
		.collect();
	if progress {
		let fresh = missing.len();
		match unique.len() - fresh {
			0 => println!("Sending {} photos...", fmt_count(fresh)),
			_ if fresh == 0 => println!("Your node already has every photo."),
			n => println!(
				"Sending {} photos — {} already there...",
				fmt_count(fresh),
				fmt_count(n)
			),
		}
	}

	// hash → (record id, the date the record carries)
	let mut landed: HashMap<String, (String, Option<i64>)> = HashMap::new();
	for i in carriers {
		let photo = &photos[i];
		let hash = photo.hash.clone().expect("a carrier is a hashed photo");
		let wanted = want[&i];
		let held = remembered.get(hash.as_str());
		let (id, mut on_record) = match held {
			// We know the record and the node still has the bytes: this
			// path is done unless its date moved
			Some(k) if !missing.contains(&hash) => {
				out.already += 1;
				(
					k.id.clone().expect("a remembered line names its record"),
					k.taken,
				)
			},
			_ => match post(cfg, token, run, photo).await {
				Ok(reply) => {
					if missing.contains(&hash) {
						out.sent += 1;
						out.sent_bytes += photo.size;
					} else {
						// The node had these bytes and answered with the
						// record they already belong to — `by_hash`
						out.rejoined += 1;
					}
					(reply.id, reply.taken.map(|t| t.ts))
				},
				Err(Nope::Refused(why)) => {
					out.refused += 1;
					out.lines.push(Line::Refused {
						rel: photo.rel.clone(),
						why,
					});
					continue;
				},
				Err(Nope::Wire(why)) => return Err(why),
			},
		};
		if date_needed(wanted, on_record) {
			let ts = wanted.expect("a date that's needed is a date we have");
			match set_date(cfg, token, &id, ts).await {
				Ok(landed_ts) => {
					out.dated += 1;
					on_record = Some(landed_ts);
				},
				Err(Nope::Refused(why)) => {
					out.refused += 1;
					out.lines.push(Line::Refused {
						rel: photo.rel.clone(),
						why: format!("its date wouldn't take: {why}"),
					});
				},
				Err(Nope::Wire(why)) => return Err(why),
			}
		}
		landed.insert(hash, (id, on_record));
	}

	// Every path gets a manifest line — the duplicates too, so the next
	// run reuses their hashes instead of reading them again
	out.manifest = photos
		.iter()
		.map(|p| {
			let seen = p.hash.as_deref().and_then(|h| landed.get(h));
			Kept {
				path: p.rel.clone(),
				album: p.album.clone(),
				size: p.size,
				mtime: p.mtime,
				blake3: p.hash.clone(),
				taken: seen.and_then(|(_, ts)| *ts),
				id: seen.map(|(id, _)| id.clone()),
			}
		})
		.collect();
	Ok(out)
}

// ── the verb ────────────────────────────────────────────────────────────

/// `dacru takeout <dir>`: read the export, send the photos, keep the
/// receipt. Run it again any time — the second run moves nothing.
pub fn run(data: &Path, dir: &Path) -> i32 {
	let root = match dir.canonicalize() {
		Ok(root) => root,
		Err(err) => {
			eprintln!("Couldn't read {}: {err}", dir.display());
			return 1;
		},
	};
	if !root.is_dir() {
		eprintln!("{} isn't a folder — takeout takes a folder.", dir.display());
		return 1;
	}
	let mut plan = match plan(&root) {
		Ok(plan) => plan,
		Err(err) => {
			eprintln!("Couldn't read {}: {err}", dir.display());
			return 1;
		},
	};
	if plan.photos.is_empty() {
		println!(
			"No photos in {} — is that the folder Google gave you?",
			dir.display()
		);
		return 1;
	}
	let out_dir = data.join("takeout").join(out_key(&root));
	if let Err(err) = fs::create_dir_all(&out_dir) {
		eprintln!("Couldn't write to {}: {err}", out_dir.display());
		return 1;
	}
	let manifest = out_dir.join("manifest.jsonl");
	let receipt = out_dir.join("receipt.txt");
	let known = read_manifest(&manifest);

	let prev: HashMap<String, (u64, u64, Option<String>)> = known
		.iter()
		.map(|k| (k.path.clone(), (k.size, k.mtime, k.blake3.clone())))
		.collect();
	match plan.albums() {
		0 => println!("Reading {} photos...", fmt_count(plan.photos.len())),
		n => println!(
			"Reading {} photos from {} albums...",
			fmt_count(plan.photos.len()),
			fmt_count(n)
		),
	}
	let (_, reused) = hash_photos(&mut plan, &prev);
	if reused > 0 {
		println!("{} unchanged since last time.", fmt_count(reused));
	}

	let Some(token) = client::secret::FileToken::new(data.join("token")).get() else {
		write_manifest(&manifest, &hashes_only(&plan.photos)).ok();
		write_receipt(&receipt, &root, &plan.lines, plan.skipped).ok();
		println!("Saved the plan to {}.", receipt.display());
		println!(
			"Sign in first: `dacru login <user> --node <url>` — then run this again to send."
		);
		return 0;
	};

	let cfg = crate::send::config(crate::node_url(data, None));
	let run = run_id();
	let rt = tokio::runtime::Runtime::new().expect("a tokio runtime");
	let carried = rt.block_on(carry(&cfg, &token, &run, &plan.photos, &known, true));
	match carried {
		Ok(mut carried) => {
			plan.lines.append(&mut carried.lines);
			write_manifest(&manifest, &carried.manifest).ok();
			if let Err(err) = write_receipt(&receipt, &root, &plan.lines, plan.skipped) {
				eprintln!("Couldn't write the receipt: {err}");
			}
			if carried.sent > 0 {
				println!(
					"Sent {} photos, {}.",
					fmt_count(carried.sent),
					fmt_bytes(carried.sent_bytes)
				);
			}
			match carried.already + carried.rejoined {
				0 => {},
				n => println!("{} were already there.", fmt_count(n)),
			}
			if carried.dated > 0 {
				println!(
					"Dated {} of them the way Google had them.",
					fmt_count(carried.dated)
				);
			}
			if carried.refused == 0 {
				println!(
					"All done — your photos are on your node. Receipt: {} (run {run})",
					receipt.display()
				);
				0
			} else {
				eprintln!(
					"Done, but your node refused {} — see the receipt: {} (run {run})",
					fmt_count(carried.refused),
					receipt.display()
				);
				1
			}
		},
		Err(why) => {
			// The hashes are still worth keeping: the next run reads them
			// back instead of re-reading every photo. What landed before the
			// wire went quiet it will find again through the have-check.
			write_manifest(&manifest, &hashes_only(&plan.photos)).ok();
			write_receipt(&receipt, &root, &plan.lines, plan.skipped).ok();
			eprintln!("Couldn't send: {why}");
			eprintln!("Run it again when you're ready — it picks up where it left off.");
			1
		},
	}
}

/// What the walk knows on its own: every path, its hash, and no record
/// yet. Written when there is nobody to send to — the next run picks the
/// hashes back up instead of reading every photo again.
fn hashes_only(photos: &[Photo]) -> Vec<Kept> {
	photos
		.iter()
		.map(|p| Kept {
			path: p.rel.clone(),
			album: p.album.clone(),
			size: p.size,
			mtime: p.mtime,
			blake3: p.hash.clone(),
			taken: None,
			id: None,
		})
		.collect()
}

/// The blake3 pass, borrowed whole from [`crate::ingest`] — one parallel
/// hasher in this crate, not two. Unchanged `(size, mtime)` reuses the
/// recorded hash; a photo that turned unreadable since the walk becomes a
/// receipt line instead of a panic. Returns `(hashed, reused)`.
fn hash_photos(
	plan: &mut Plan,
	prev: &HashMap<String, (u64, u64, Option<String>)>,
) -> (usize, usize) {
	let mut walked = crate::ingest::Walked {
		files: plan
			.photos
			.iter()
			.map(|p| crate::ingest::FileMeta {
				rel: p.rel.clone(),
				abs: p.abs.clone(),
				size: p.size,
				mtime: p.mtime,
				hash: None,
			})
			.collect(),
		..Default::default()
	};
	let counts = crate::ingest::hash_all(&mut walked, prev);
	plan.skipped += walked.skipped_bytes;
	for line in walked.receipts {
		if let crate::ingest::ReceiptLine::Unreadable { rel, bytes, why } = line {
			plan.lines.push(Line::Unreadable { rel, bytes, why });
		}
	}
	let hashes: HashMap<String, String> = walked
		.files
		.into_iter()
		.filter_map(|f| f.hash.map(|h| (f.rel, h)))
		.collect();
	// A photo that couldn't be read is already receipted; it doesn't ride
	plan.photos.retain(|p| hashes.contains_key(&p.rel));
	for photo in plan.photos.iter_mut() {
		photo.hash = hashes.get(&photo.rel).cloned();
	}
	counts
}

#[cfg(test)]
mod tests {
	use std::{
		collections::BTreeMap,
		io::Read,
		net::{TcpListener, TcpStream},
		sync::{Arc, Mutex},
	};

	use common::test_env::TmpDir;

	use super::*;

	/// The albums + JSON-sidecar fixture promise 9 asks for, checked in at
	/// `dacru/tests/fixtures/takeout` (the crate had no fixture convention
	/// before this). Two albums a person made, one `Photos from <year>`
	/// bucket, both sidecar spellings, a truncated one, the `(1)` duplicate
	/// dance, a shouting extension, a non-ASCII name, an `-edited`
	/// derivative, a photo with no sidecar at all, the same photo filed in
	/// an album *and* the bucket, and Takeout's own paperwork.
	fn fixture() -> PathBuf {
		Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/takeout")
	}

	/// The workspace's one guard (docs/dedup_2026-08-30.md 2.16) — kept on
	/// panic with its path announced, gone otherwise.
	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("dacru_takeout", test) }

	fn names(v: &[&str]) -> Vec<String> { v.iter().map(|s| (*s).to_owned()).collect() }

	// ── pairing, pure ─────────────────────────────────────────────────────

	#[test]
	fn both_sidecar_spellings_find_their_photo() {
		let short = pair(&names(&["IMG_0001.jpg", "IMG_0001.jpg.json"]));
		assert_eq!(
			short.sidecar.get("IMG_0001.jpg").map(String::as_str),
			Some("IMG_0001.jpg.json"),
			"the spelling Google wrote before mid-2024"
		);
		let long = pair(&names(&[
			"IMG_0001.jpg",
			"IMG_0001.jpg.supplemental-metadata.json",
		]));
		assert_eq!(
			long.sidecar.get("IMG_0001.jpg").map(String::as_str),
			Some("IMG_0001.jpg.supplemental-metadata.json"),
			"…and the one it writes now"
		);
	}

	#[test]
	fn the_duplicate_dance_pairs_the_counter_outside_the_extension() {
		let p = pair(&names(&[
			"IMG_0001.jpg",
			"IMG_0001.jpg.json",
			"IMG_0001(1).jpg",
			"IMG_0001.jpg(1).json",
		]));
		assert_eq!(
			p.sidecar.get("IMG_0001.jpg").map(String::as_str),
			Some("IMG_0001.jpg.json")
		);
		assert_eq!(
			p.sidecar.get("IMG_0001(1).jpg").map(String::as_str),
			Some("IMG_0001.jpg(1).json"),
			"the copy's counter moves to the far side of the extension"
		);
	}

	#[test]
	fn a_sidecar_belongs_to_one_photo_only() {
		let p = pair(&names(&[
			"IMG_0001.jpg",
			"IMG_0001(1).jpg",
			"IMG_0001.jpg.json",
		]));
		assert_eq!(
			p.sidecar.get("IMG_0001.jpg").map(String::as_str),
			Some("IMG_0001.jpg.json")
		);
		assert_eq!(
			p.sidecar.get("IMG_0001(1).jpg"),
			None,
			"the copy doesn't get to borrow the original's facts"
		);
	}

	#[test]
	fn a_truncated_sidecar_still_finds_its_photo() {
		let long = "a_really_long_photo_name_from_the_old_phone_2019.jpg";
		// Google cuts the *sidecar's* name at a byte limit and leaves the
		// photo's alone, so what's left is a prefix — of the short spelling…
		let short = pair(&names(&[
			long,
			"a_really_long_photo_name_from_the_old_phone_20.json",
		]));
		assert_eq!(
			short.sidecar.get(long).map(String::as_str),
			Some("a_really_long_photo_name_from_the_old_phone_20.json")
		);
		// …or of the long one, cut mid-word
		let cut = pair(&names(&[
			long,
			"a_really_long_photo_name_from_the_old_phone_2019.jpg.supplemental-me.json",
		]));
		assert_eq!(
			cut.sidecar.get(long).map(String::as_str),
			Some("a_really_long_photo_name_from_the_old_phone_2019.jpg.supplemental-me.json")
		);
	}

	#[test]
	fn an_ambiguous_prefix_is_left_alone_rather_than_guessed_at() {
		let p = pair(&names(&[
			"holiday_photo_number_one.jpg",
			"holiday_photo_number_two.jpg",
			"holiday_photo_number_.json",
		]));
		assert!(
			p.sidecar.is_empty(),
			"two photos could have made that name — better undated than wrong: {p:?}"
		);
	}

	#[test]
	fn an_edited_derivative_inherits_the_originals_facts() {
		let p = pair(&names(&[
			"IMG_0005.jpg",
			"IMG_0005.jpg.json",
			"IMG_0005-edited.jpg",
		]));
		assert_eq!(
			p.sidecar.get("IMG_0005-edited.jpg"),
			None,
			"Google never writes one for a derivative"
		);
		assert_eq!(
			p.inherited.get("IMG_0005-edited.jpg").map(String::as_str),
			Some("IMG_0005.jpg"),
			"so it takes the original's — the edit is usually the keeper"
		);
		// The same, in a locale that isn't English
		let de = pair(&names(&[
			"IMG_0005.jpg",
			"IMG_0005.jpg.json",
			"IMG_0005-bearbeitet.jpg",
		]));
		assert_eq!(
			de.inherited
				.get("IMG_0005-bearbeitet.jpg")
				.map(String::as_str),
			Some("IMG_0005.jpg")
		);
	}

	#[test]
	fn extension_case_and_non_ascii_names_still_pair() {
		let p = pair(&names(&[
			"IMG_0002.JPG",
			"IMG_0002.jpg.json",
			"café_niño.jpg",
			"café_niño.jpg.json",
		]));
		assert_eq!(
			p.sidecar.get("IMG_0002.JPG").map(String::as_str),
			Some("IMG_0002.jpg.json"),
			"the photo shouts its extension, the sidecar doesn't"
		);
		assert_eq!(
			p.sidecar.get("café_niño.jpg").map(String::as_str),
			Some("café_niño.jpg.json")
		);
	}

	#[test]
	fn the_albums_own_card_is_never_a_photos_sidecar() {
		let p = pair(&names(&[
			"IMG_0001.jpg",
			"metadata.json",
			"print-subscriptions.json",
		]));
		assert!(
			p.sidecar.is_empty(),
			"the album's card and Takeout's paperwork are nobody's facts: {p:?}"
		);
	}

	#[test]
	fn a_photo_with_no_sidecar_is_still_a_photo() {
		let p = pair(&names(&["IMG_0004.png"]));
		assert!(p.sidecar.is_empty() && p.inherited.is_empty());
		assert!(
			is_media("IMG_0004.png"),
			"it imports undated — a lost JSON never costs a photo"
		);
	}

	#[test]
	fn only_the_gallerys_kinds_are_carried() {
		for name in ["a.jpg", "b.JPEG", "c.heic", "d.mp4", "e.dng"] {
			assert!(is_media(name), "{name}");
		}
		for name in ["archive_browser.html", "notes.txt", "x.json", "y.csv"] {
			assert!(!is_media(name), "{name}");
		}
	}

	// ── the album, pure ───────────────────────────────────────────────────

	#[test]
	fn takeouts_scaffolding_never_becomes_an_album() {
		assert_eq!(album_of("Takeout/Google Photos/Beach 2019"), "Beach 2019");
		assert_eq!(album_of("Google Photos/Cumpleaños"), "Cumpleaños");
		assert_eq!(album_of("Takeout/Google Photos"), "");
		assert_eq!(album_of(""), "", "a photo at the root is a plain drop");
	}

	#[test]
	fn photos_from_a_year_is_googles_bucket_not_an_album() {
		assert_eq!(
			album_of("Takeout/Google Photos/Photos from 2019"),
			"",
			"nobody made that folder — filing it would invent a group"
		);
		assert_eq!(
			album_of("Takeout/Google Photos/Photos from Ana"),
			"Photos from Ana",
			"…but a folder that only looks like one is an album"
		);
	}

	// ── the sidecar's facts, pure ─────────────────────────────────────────

	#[test]
	fn the_date_comes_off_photo_taken_time_and_never_off_the_upload() {
		let facts = facts_of(
			r#"{"photoTakenTime":{"timestamp":"1562952600"},
			    "creationTime":{"timestamp":"1700000000"}}"#,
		);
		assert_eq!(
			facts.taken,
			Some(1562952600),
			"when the shutter went, not when Google's servers got it"
		);
		assert_eq!(
			facts_of(r#"{"creationTime":{"timestamp":"1700000000"}}"#).taken,
			None
		);
		assert_eq!(facts_of("not json at all").taken, None);
	}

	#[test]
	fn the_facts_with_nowhere_to_go_are_named() {
		let facts = facts_of(
			r#"{"description":"Sunset","people":[{"name":"Ana"}],"favorited":true,
			    "geoData":{"latitude":37.8,"longitude":-122.4}}"#,
		);
		assert_eq!(facts.dropped, vec![
			"description",
			"people",
			"favorited",
			"place"
		]);
		let bare = facts_of(
			r#"{"description":"","people":[],"favorited":false,
			    "geoData":{"latitude":0.0,"longitude":0.0}}"#,
		);
		assert!(
			bare.dropped.is_empty(),
			"an empty field is not a loss: {:?}",
			bare.dropped
		);
	}

	#[test]
	fn a_date_already_on_the_record_is_not_set_twice() {
		assert!(date_needed(Some(1562952600), None));
		assert!(date_needed(Some(1562952600), Some(1562950000)));
		assert!(
			!date_needed(Some(1562952600), Some(1562952600)),
			"the door's own ladder got there first — that's a request saved"
		);
		assert!(!date_needed(None, None), "no sidecar, nothing to say");
		assert!(
			!date_needed(None, Some(1562952600)),
			"a date we don't have never clears one the record does"
		);
	}

	// ── the plan, against the fixture ─────────────────────────────────────

	#[test]
	fn the_export_plans_every_photo_and_receipts_everything_else() {
		let plan = plan(&fixture()).expect("the fixture reads");
		let mut carried: Vec<&str> = plan.photos.iter().map(|p| p.rel.as_str()).collect();
		carried.sort_unstable();
		assert_eq!(carried, vec![
			"Takeout/Google Photos/Beach 2019/IMG_0001(1).jpg",
			"Takeout/Google Photos/Beach 2019/IMG_0001.jpg",
			"Takeout/Google Photos/Beach 2019/IMG_0002.JPG",
			"Takeout/Google Photos/Beach 2019/a_really_long_photo_name_from_the_old_phone_2019.jpg",
			"Takeout/Google Photos/Beach 2019/café_niño.jpg",
			"Takeout/Google Photos/Cumpleaños/IMG_0004.png",
			"Takeout/Google Photos/Cumpleaños/IMG_0005-edited.jpg",
			"Takeout/Google Photos/Cumpleaños/IMG_0005.jpg",
			"Takeout/Google Photos/Cumpleaños/VID_0003.mp4",
			"Takeout/Google Photos/Photos from 2019/IMG_0001.jpg",
			"Takeout/Google Photos/Photos from 2019/IMG_0006.jpg",
		]);
		let by_rel: HashMap<&str, &Photo> =
			plan.photos.iter().map(|p| (p.rel.as_str(), p)).collect();
		let of = |rel: &str| by_rel[rel];
		assert_eq!(
			of("Takeout/Google Photos/Beach 2019/IMG_0001.jpg").album,
			"Beach 2019"
		);
		assert_eq!(
			of("Takeout/Google Photos/Cumpleaños/VID_0003.mp4").album,
			"Cumpleaños"
		);
		assert_eq!(
			of("Takeout/Google Photos/Photos from 2019/IMG_0006.jpg").album,
			"",
			"the year bucket is not an album"
		);
		assert_eq!(
			of("Takeout/Google Photos/Beach 2019/IMG_0001.jpg").taken,
			Some(1562952600)
		);
		assert_eq!(
			of("Takeout/Google Photos/Beach 2019/IMG_0001(1).jpg").taken,
			Some(1562952601),
			"the duplicate's own sidecar, not the original's"
		);
		assert_eq!(
			of("Takeout/Google Photos/Beach 2019/IMG_0002.JPG").taken,
			Some(1562953000)
		);
		assert_eq!(
			of("Takeout/Google Photos/Beach 2019/café_niño.jpg").taken,
			Some(1562953100)
		);
		assert_eq!(
			of("Takeout/Google Photos/Beach 2019/a_really_long_photo_name_from_the_old_phone_2019.jpg")
				.taken,
			Some(1562953200),
			"the truncated sidecar found it"
		);
		assert_eq!(
			of("Takeout/Google Photos/Cumpleaños/IMG_0005-edited.jpg").taken,
			Some(1565001000),
			"inherited from the photo it was made from"
		);
		assert_eq!(
			of("Takeout/Google Photos/Cumpleaños/IMG_0004.png").taken,
			None,
			"Google lost its JSON — it still imports"
		);

		// Every byte we left behind, and why
		let receipt = receipt_of(&plan);
		assert!(
			receipt.contains("house\tTakeout/archive_browser.html\t"),
			"{receipt}"
		);
		assert!(
			receipt.contains("album\tTakeout/Google Photos/Beach 2019/metadata.json\t")
				&& receipt.contains("\tBeach 2019\n"),
			"the album's card names the album it was: {receipt}"
		);
		assert!(
			receipt.contains("other\tTakeout/Google Photos/Photos from 2019/notes.txt\t"),
			"{receipt}"
		);
		assert!(
			receipt.contains("undated\tTakeout/Google Photos/Cumpleaños/IMG_0004.png\n"),
			"{receipt}"
		);
		assert!(
			receipt.contains(
				"inherited\tTakeout/Google Photos/Cumpleaños/IMG_0005-edited.jpg\tIMG_0005.jpg\n"
			),
			"{receipt}"
		);
		assert!(
			receipt.contains(
				"dropped\tTakeout/Google Photos/Beach 2019/IMG_0001.jpg\tpeople,favorited,place\n"
			),
			"what Google knew and a record has no room for: {receipt}"
		);
		assert_eq!(
			receipt.matches("sidecar\t").count(),
			9,
			"every sidecar read and left where it is: {receipt}"
		);
		assert_eq!(
			plan.skipped,
			left_behind(&fixture()),
			"the total is every byte that isn't a photo, exactly"
		);
	}

	/// The receipt as the run would write it, without a run.
	fn receipt_of(plan: &Plan) -> String {
		let tmp = tmp_dir("receipt");
		let path = tmp.join("receipt.txt");
		write_receipt(&path, Path::new("/fixture"), &plan.lines, plan.skipped).unwrap();
		fs::read_to_string(&path).unwrap()
	}

	/// Every byte under `root` that isn't a photo or a video — computed
	/// here, from the file names, so the receipt's total is checked against
	/// something other than itself.
	fn left_behind(root: &Path) -> u64 {
		let Ok(rd) = fs::read_dir(root) else { return 0 };
		rd.filter_map(|e| e.ok())
			.map(|e| {
				let name = e.file_name().to_string_lossy().into_owned();
				match e.file_type() {
					Ok(t) if t.is_dir() => left_behind(&e.path()),
					Ok(t) if t.is_file() && !is_media(&name) => {
						e.metadata().map(|m| m.len()).unwrap_or(0)
					},
					_ => 0,
				}
			})
			.sum()
	}

	// ── a node, faked ─────────────────────────────────────────────────────

	/// Close enough to kurji's doors where it matters: `have` answers off
	/// the record index, the upload door dedups on the blake3 of the bytes
	/// and answers with the record it *already had* (`by_hash`), and the
	/// record patch sets the told date. Every request is kept, so a test
	/// can say exactly what crossed the wire.
	struct FakeNode {
		port: u16,
		state: Arc<Mutex<NodeState>>,
	}

	#[derive(Default)]
	struct NodeState {
		by_hash: HashMap<String, Record>,
		by_id: HashMap<String, String>,
		asks: Vec<(String, String)>,
		batches: HashSet<String>,
	}

	#[derive(Clone)]
	struct Record {
		id: String,
		name: String,
		path: String,
		taken: Option<i64>,
	}

	impl Record {
		fn json(&self) -> String {
			let taken = match self.taken {
				Some(ts) => format!(r#","taken":{{"ts":{ts},"confidence":"told"}}"#),
				None => String::new(),
			};
			format!(
				r#"{{"id":"{}","name":"{}","tier":"curated"{taken}}}"#,
				self.id, self.name
			)
		}
	}

	/// A proquint, the way every id in this house is spelled.
	fn quint(n: u16) -> String {
		const C: &[u8] = b"bdfghjklmnprstvz";
		const V: &[u8] = b"aiou";
		let n = n as usize;
		let s = [
			C[(n >> 12) & 0xF],
			V[(n >> 10) & 0x3],
			C[(n >> 6) & 0xF],
			V[(n >> 4) & 0x3],
			C[n & 0xF],
		];
		String::from_utf8(s.to_vec()).unwrap()
	}

	impl NodeState {
		fn answer(
			&mut self,
			method: &str,
			path: &str,
			headers: &BTreeMap<String, String>,
			body: &[u8],
		) -> (u16, String) {
			self.asks.push((method.to_owned(), path.to_owned()));
			if let Some(batch) = headers.get("x-batch") {
				self.batches.insert(batch.clone());
			}
			match (method, path) {
				("POST", "/kurji/ingest/have") => {
					let v: serde_json::Value = serde_json::from_slice(body).unwrap();
					let missing: Vec<&str> = v["hashes"]
						.as_array()
						.unwrap()
						.iter()
						.filter_map(|h| h.as_str())
						.filter(|h| !self.by_hash.contains_key(*h))
						.collect();
					(200, serde_json::json!({ "missing": missing }).to_string())
				},
				("POST", "/kurji/kurji") => {
					let hash = blake3::hash(body).to_hex().to_string();
					if let Some(had) = self.by_hash.get(&hash) {
						return (200, had.json());
					}
					let n = self.by_hash.len() as u16 + 1;
					let record = Record {
						id: format!("{}_{}", quint(0xBABA), quint(n)),
						name: disposition_name(
							headers
								.get("content-disposition")
								.map_or("", String::as_str),
						),
						path: pct_decode(headers.get("x-path").map_or("", String::as_str)),
						taken: None,
					};
					let json = record.json();
					self.by_id.insert(record.id.clone(), hash.clone());
					self.by_hash.insert(hash, record);
					(200, json)
				},
				("PATCH", p) if p.starts_with("/kurji/") => {
					let v: serde_json::Value = serde_json::from_slice(body).unwrap();
					let Some(hash) = self.by_id.get(&p["/kurji/".len()..]).cloned() else {
						return (404, "no such record".into());
					};
					let record = self.by_hash.get_mut(&hash).unwrap();
					record.taken = v["taken"]["ts"].as_i64();
					(200, record.json())
				},
				_ => (404, "no such door".into()),
			}
		}
	}

	/// `attachment; filename*=UTF-8''<pct-encoded>` — what the web sends,
	/// and what media reads back out.
	fn disposition_name(value: &str) -> String {
		value
			.split_once("filename*=UTF-8''")
			.map(|(_, v)| pct_decode(v.trim()))
			.unwrap_or_default()
	}

	fn pct_decode(v: &str) -> String {
		let bytes = v.as_bytes();
		let mut out = Vec::with_capacity(bytes.len());
		let mut i = 0;
		while i < bytes.len() {
			if bytes[i] == b'%' && i + 2 < bytes.len() {
				if let Ok(b) = u8::from_str_radix(&v[i + 1..i + 3], 16) {
					out.push(b);
					i += 3;
					continue;
				}
			}
			out.push(bytes[i]);
			i += 1;
		}
		String::from_utf8_lossy(&out).into_owned()
	}

	impl FakeNode {
		fn open() -> Self {
			let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
			let port = listener.local_addr().unwrap().port();
			let state = Arc::new(Mutex::new(NodeState::default()));
			let theirs = state.clone();
			// One connection per ask, the way `connection: close` means it.
			// No shutdown: the thread dies with the test process, like
			// `crate::door`'s.
			std::thread::spawn(move || {
				for stream in listener.incoming().flatten() {
					serve(stream, &theirs);
				}
			});
			Self { port, state }
		}

		fn url(&self) -> String { format!("http://127.0.0.1:{}", self.port) }

		/// Every ask so far, `"<METHOD> <path>"`
		fn asks(&self) -> Vec<String> {
			self
				.state
				.lock()
				.unwrap()
				.asks
				.iter()
				.map(|(m, p)| format!("{m} {p}"))
				.collect()
		}

		/// The records it holds, by the name they were uploaded under
		fn records(&self) -> HashMap<String, Record> {
			self
				.state
				.lock()
				.unwrap()
				.by_hash
				.values()
				.map(|r| (r.name.clone(), r.clone()))
				.collect()
		}

		fn batches(&self) -> Vec<String> {
			let mut v: Vec<String> =
				self.state.lock().unwrap().batches.iter().cloned().collect();
			v.sort();
			v
		}
	}

	fn serve(mut stream: TcpStream, state: &Arc<Mutex<NodeState>>) {
		let mut raw = Vec::new();
		let mut chunk = [0u8; 8192];
		let end = loop {
			let Ok(n) = stream.read(&mut chunk) else {
				return;
			};
			if n == 0 {
				return;
			}
			raw.extend_from_slice(&chunk[..n]);
			if let Some(end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
				break end;
			}
		};
		let head = String::from_utf8_lossy(&raw[..end]).into_owned();
		let mut lines = head.lines();
		let first = lines.next().unwrap_or_default().to_owned();
		let mut headers = BTreeMap::new();
		for line in lines {
			if let Some((k, v)) = line.split_once(':') {
				headers.insert(k.trim().to_lowercase(), v.trim().to_owned());
			}
		}
		let want: usize = headers
			.get("content-length")
			.and_then(|v| v.parse().ok())
			.unwrap_or(0);
		let mut body = raw[end + 4..].to_vec();
		while body.len() < want {
			let Ok(n) = stream.read(&mut chunk) else {
				break;
			};
			if n == 0 {
				break;
			}
			body.extend_from_slice(&chunk[..n]);
		}
		body.truncate(want);
		let mut parts = first.split_whitespace();
		let method = parts.next().unwrap_or("?").to_owned();
		let path = parts.next().unwrap_or("?").to_owned();
		let (status, reply) = state
			.lock()
			.unwrap()
			.answer(&method, &path, &headers, &body);
		let out = format!(
			"HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
			reply.len()
		);
		stream.write_all(out.as_bytes()).ok();
		stream.flush().ok();
	}

	/// What `dacru login` leaves behind, written straight in.
	fn sign_in(data: &Path, node: &FakeNode) {
		fs::create_dir_all(data).unwrap();
		fs::write(data.join("node"), node.url()).unwrap();
		fs::write(data.join("token"), "a-token").unwrap();
	}

	// ── the gate: promise 9's two asks ────────────────────────────────────

	#[test]
	fn a_takeout_lands_every_photo_with_its_album_and_its_date() {
		let node = FakeNode::open();
		let tmp = tmp_dir("first_run");
		let data = tmp.join("dacru");
		sign_in(&data, &node);

		assert_eq!(run(&data, &fixture()), 0, "the import finishes clean");

		let records = node.records();
		let mut landed: Vec<&str> = records.keys().map(String::as_str).collect();
		landed.sort_unstable();
		assert_eq!(
			landed,
			vec![
				"IMG_0001(1).jpg",
				"IMG_0001.jpg",
				"IMG_0002.JPG",
				"IMG_0004.png",
				"IMG_0005-edited.jpg",
				"IMG_0005.jpg",
				"IMG_0006.jpg",
				"VID_0003.mp4",
				"a_really_long_photo_name_from_the_old_phone_2019.jpg",
				"café_niño.jpg",
			],
			"every photo in the export, and the twice-filed one exactly once"
		);

		// The album is `X-Path`, the year bucket is nothing
		assert_eq!(records["IMG_0001.jpg"].path, "Beach 2019");
		assert_eq!(records["café_niño.jpg"].path, "Beach 2019");
		assert_eq!(records["VID_0003.mp4"].path, "Cumpleaños");
		assert_eq!(records["IMG_0005-edited.jpg"].path, "Cumpleaños");
		assert_eq!(
			records["IMG_0006.jpg"].path, "",
			"Google's year bucket is not an album a person made"
		);

		// The dates came off the sidecars, the derivative off its original,
		// and the photo Google lost the JSON for is honestly undated
		assert_eq!(records["IMG_0001.jpg"].taken, Some(1562952600));
		assert_eq!(records["IMG_0001(1).jpg"].taken, Some(1562952601));
		assert_eq!(records["IMG_0002.JPG"].taken, Some(1562953000));
		assert_eq!(records["café_niño.jpg"].taken, Some(1562953100));
		assert_eq!(
			records["a_really_long_photo_name_from_the_old_phone_2019.jpg"].taken,
			Some(1562953200)
		);
		assert_eq!(records["VID_0003.mp4"].taken, Some(1565000000));
		assert_eq!(records["IMG_0005.jpg"].taken, Some(1565001000));
		assert_eq!(records["IMG_0005-edited.jpg"].taken, Some(1565001000));
		assert_eq!(records["IMG_0006.jpg"].taken, Some(1562960000));
		assert_eq!(
			records["IMG_0004.png"].taken, None,
			"no sidecar, no invented date — the door's own ladder still has EXIF"
		);

		// One import is one drop: one batch id on every photo of it
		let batches = node.batches();
		assert_eq!(batches.len(), 1, "one run, one batch: {batches:?}");
		assert!(
			batches[0].starts_with("takeout_"),
			"named for the door it came through: {batches:?}"
		);

		// The receipt says what happened to the copy Google filed twice
		let receipt = fs::read_to_string(
			data
				.join("takeout")
				.join(out_key(&fixture().canonicalize().unwrap()))
				.join("receipt.txt"),
		)
		.unwrap();
		assert!(
			receipt.contains(
				"dup\tTakeout/Google Photos/Photos from 2019/IMG_0001.jpg\t\
				 Takeout/Google Photos/Beach 2019/IMG_0001.jpg\n"
			),
			"one record, and the album's copy is the one that named it: {receipt}"
		);
	}

	#[test]
	fn a_second_run_over_the_same_tree_is_one_have_and_nothing_more() {
		let node = FakeNode::open();
		let tmp = tmp_dir("second_run");
		let data = tmp.join("dacru");
		sign_in(&data, &node);

		assert_eq!(run(&data, &fixture()), 0);
		let first = node.asks().len();
		let landed = node.records();

		assert_eq!(run(&data, &fixture()), 0, "the second run finishes clean");
		assert_eq!(
			node.asks()[first..],
			["POST /kurji/ingest/have"],
			"the have-check, and not one byte after it"
		);
		assert_eq!(
			node.records().len(),
			landed.len(),
			"no second record — `by_hash` never had to be asked"
		);
		for (name, before) in &landed {
			assert_eq!(
				node.records()[name].taken,
				before.taken,
				"{name}'s date didn't move either"
			);
		}
	}

	#[test]
	fn a_re_run_that_forgot_everything_makes_no_second_record() {
		let node = FakeNode::open();
		let tmp = tmp_dir("forgetful");
		let data = tmp.join("dacru");
		sign_in(&data, &node);
		assert_eq!(run(&data, &fixture()), 0);
		let landed = node.records();
		let first = node.asks().len();

		// A new laptop, a restored backup, a wiped data dir: nothing
		// remembered, so every photo is offered again. `by_hash` is what
		// makes that harmless.
		let fresh = tmp.join("dacru_again");
		sign_in(&fresh, &node);
		assert_eq!(run(&fresh, &fixture()), 0, "the re-run finishes clean");

		let asks = node.asks();
		let after = &asks[first..];
		assert_eq!(
			after.iter().filter(|a| a.starts_with("PATCH")).count(),
			0,
			"the records already carry their dates — nothing to say: {after:?}"
		);
		let records = node.records();
		assert_eq!(
			records.len(),
			landed.len(),
			"the same bytes made the same records: {}",
			records.len()
		);
		for (name, before) in &landed {
			assert_eq!(records[name].id, before.id, "{name} is the same record");
			assert_eq!(records[name].taken, before.taken, "{name} kept its date");
			assert_eq!(records[name].path, before.path, "{name} kept its album");
		}
	}
}
