//! What a Takeout is made of, and what the run will do with it — the half
//! that needs no node.
//!
//! Kinds, the album, the pairing, the sidecar's facts, and the walk that
//! turns a folder into a plan. The only thing here that touches the world
//! is reading the tree it is planning ([`plan`]) — no wire, no token, no
//! manifest, no receipt written. [`crate::rehearse`]'s discipline: the
//! plan can be read before a byte moves.
//!
//! ## Pairing, which is most of the job
//!
//! Google writes a photo's facts into a JSON file beside it, and has
//! spelled that file five different ways over the years — plus truncation
//! at a byte limit the photo's own name never sees, plus a counter that
//! moves to the far side of the extension for duplicates. [`pair`] is
//! that whole mess, pure and folder-at-a-time.

use std::{
	collections::{HashMap, HashSet},
	fs, io,
	path::{Path, PathBuf},
};

use crate::{hashing::mtime_ns, receipt, rules, walk};

// ── what a Takeout is made of ───────────────────────────────────────────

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
pub(crate) fn is_media(name: &str) -> bool { mime_of(name).is_some() }

/// The content type for a name, or `None` when it isn't ours to carry —
/// a Takeout also ships HTML, CSV and a browser shim, and those are
/// receipted and left where they are.
///
/// The table is [`rules::MEDIA`], the crate's one list of what counts as a
/// photo or a video. This module had a second copy of it, three
/// extensions short: a `.cr3` off a recent Canon, a `.raw`, and the
/// `.m2ts` a camcorder writes were carried by `dacru send` and skipped by
/// `dacru takeout` — the same file, the same box, two answers. kurji
/// sniffs the bytes either way; the mime is what a polite client sends.
pub(crate) fn mime_of(name: &str) -> Option<&'static str> { rules::media_mime(name) }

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

/// The suffix a sidecar's name carries when Google wrote the long
/// spelling — the half of it that isn't the photo's own name.
const LONG: &str = ".supplemental-metadata";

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
///
/// Every name is lowercased once, here, and the second pass reads a
/// sorted table rather than asking every photo about every leftover
/// sidecar: a folder of 5,000 photos used to cost 5,000 × the leftovers
/// in comparisons, each with two fresh `String`s to show for it (P6).
pub(crate) fn pair(names: &[&str]) -> Paired {
	let mut out = Paired::default();
	let media: Vec<&str> = names.iter().copied().filter(|n| is_media(n)).collect();
	// The album's own card and Takeout's paperwork are never a photo's
	let mut loose: Vec<&str> = names
		.iter()
		.copied()
		.filter(|n| is_json(n) && !is_album_card(n) && !is_housekeeping(n))
		.collect();
	loose.sort();
	let by_name: HashMap<String, &str> =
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
				out.sidecar.insert((*name).to_owned(), (*actual).to_owned());
				break;
			}
		}
	}

	// Every photo under both spellings a cut name could be a prefix of,
	// sorted — so a leftover sidecar finds its own by binary search
	let lower: Vec<String> = media.iter().map(|n| n.to_lowercase()).collect();
	let long: Vec<String> = lower.iter().map(|l| format!("{l}{LONG}")).collect();
	let mut table: Vec<(&str, usize)> = Vec::with_capacity(media.len() * 2);
	for i in 0..media.len() {
		table.push((lower[i].as_str(), i));
		table.push((long[i].as_str(), i));
	}
	table.sort_unstable();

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
		let from = table.partition_point(|(k, _)| *k < stem);
		// Exactly one photo, or nobody: a prefix two of them could have
		// made is left alone rather than guessed at
		let mut only: Option<usize> = None;
		let mut ambiguous = false;
		for (k, i) in table[from..]
			.iter()
			.take_while(|(k, _)| k.starts_with(stem))
		{
			// A cut name is a *strict* prefix — the whole name is the
			// spelling pass's business — and a photo that already has its
			// facts isn't asking
			if k.len() == stem.len() || out.sidecar.contains_key(media[*i]) {
				continue;
			}
			match only {
				None => only = Some(*i),
				Some(had) if had == *i => {},
				Some(_) => {
					ambiguous = true;
					break;
				},
			}
		}
		if let (Some(i), false) = (only, ambiguous) {
			claimed.insert(key);
			out.sidecar.insert(media[i].to_owned(), (*json).to_owned());
		}
	}

	for name in &media {
		if out.sidecar.contains_key(*name) {
			continue;
		}
		let Some(origin) = origin_of(name) else {
			continue;
		};
		let want = origin.to_lowercase();
		if let Some(from) =
			(0..media.len()).find(|j| lower[*j] == want && out.sidecar.contains_key(media[*j]))
		{
			out
				.inherited
				.insert((*name).to_owned(), media[from].to_owned());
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
/// librarian one day. Rendered by [`super::write_receipt`].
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
	/// `wall\t<mount|data>\t<path>` — one of dacru's own walls, standing
	/// inside the export and walked around. No byte count, for
	/// [`crate::ingest`]'s reason: weighing a live mount means asking the
	/// node for every listing it has, which is the very thing being
	/// refused.
	Wall { which: rules::Which, rel: String },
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
	/// `skip\t<rule>\t<path>\t<bytes>` — or `secret\t…`. The skip ladder is
	/// the same ladder here, so the line is [`crate::receipt`]'s own: a
	/// reader shouldn't have to learn two names for it.
	Ruled {
		rule: &'static rules::Rule,
		rel: String,
		bytes: u64,
	},
}

impl Line {
	/// The line as the receipt spells it, newline-terminated. Every field
	/// goes through [`receipt::line`], so a tab or a newline in a filename
	/// stops inventing a column or a line in a file `dacru status` and the
	/// librarian both read (R23).
	pub(crate) fn render(&self) -> String {
		let one = |kind: &str, fields: &[&str]| format!("{}\n", receipt::line(kind, fields));
		match self {
			Line::Sidecar { rel, bytes } => one("sidecar", &[rel, &bytes.to_string()]),
			Line::Album { rel, bytes, title } => {
				one("album", &[rel, &bytes.to_string(), title])
			},
			Line::House { rel, bytes } => one("house", &[rel, &bytes.to_string()]),
			Line::Wall { which, rel } => one("wall", &[which.word(), rel]),
			Line::Other { rel, bytes } => one("other", &[rel, &bytes.to_string()]),
			Line::Undated { rel } => one("undated", &[rel]),
			Line::Inherited { rel, from } => one("inherited", &[rel, from]),
			Line::Dup { rel, of } => one("dup", &[rel, of]),
			Line::Dropped { rel, facts } => one("dropped", &[rel, facts]),
			Line::Symlink { rel, target } => one("symlink", &[rel, target]),
			Line::Special { rel } => one("special", &[rel]),
			Line::Unreadable { rel, bytes, why } => {
				one("unreadable", &[rel, &bytes.to_string(), why])
			},
			// The photo lane's three-field refusal: the hash is the record's
			// business, and the person's question is which photo stayed home
			Line::Refused { rel, why } => format!("{}\n", receipt::refused_photo(rel, why)),
			Line::Ruled { rule, rel, bytes } => receipt::Line::Named {
				rule,
				rel: rel.clone(),
				bytes: *bytes,
				files: 0,
			}
			.render(),
		}
	}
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
	pub(crate) fn albums(&self) -> usize {
		self
			.photos
			.iter()
			.filter(|p| !p.album.is_empty())
			.map(|p| p.album.as_str())
			.collect::<HashSet<_>>()
			.len()
	}
}

/// Reads the export: what to carry, what to leave, and why. No hashing,
/// no wire — [`crate::rehearse`]'s discipline, so the plan can be read
/// before a byte moves.
///
/// The skeleton is [`crate::walk`]'s, which is what closes the two holes
/// this walk had of its own (D8): **dacru's own walls are walked around**
/// — a mount inside an export is your node's render of what it already
/// holds, and carrying it back in would be a circle — and a folder that
/// loops back to one already walked is written down instead of followed
/// forever. It also inherits the skip ladder, so a secret-shaped file in
/// an export stays home like anywhere else; a Google Takeout has no
/// `.ssh` in it, and a person's hand-arranged one might.
pub(crate) fn plan(root: &Path, ground: &mut walk::Ground) -> io::Result<Plan> {
	let mut reading = Reading::default();
	walk::walk(root, ground, &mut reading)?;
	Ok(reading.plan)
}

/// The plan, as the walk fills it in.
#[derive(Default)]
struct Reading {
	plan: Plan,
	/// What a folder's pairing said about each of its photos, keyed by the
	/// photo's own rel path.
	///
	/// Keyed rather than kept as "the folder we're in": the walk deals with
	/// a directory's entries in one sorted pass, so a folder's own photos
	/// can arrive *after* a subfolder's. Each entry is taken out again by
	/// the photo it belongs to, so this holds only the folders the walk is
	/// standing in.
	told: HashMap<String, Told>,
}

/// What the pairing knew about one photo before the walk reached it.
#[derive(Default)]
struct Told {
	/// The `X-Path` its folder stands for — [`album_of`]
	album: String,
	facts: Facts,
	/// The photo it took its facts from, when it is a derivative
	from: Option<String>,
}

impl walk::Sight for Reading {
	/// A folder's whole listing, which is the only way to pair a sidecar
	/// to its photo: both names have to be in hand at once.
	fn listing(&mut self, at: &walk::Found, names: &[&str]) {
		let paired = pair(names);
		let album = album_of(at.rel);
		for name in names.iter().filter(|n| is_media(n)) {
			let (side, from) = match paired.sidecar.get(*name) {
				Some(s) => (Some(s), None),
				None => match paired.inherited.get(*name) {
					Some(origin) => (paired.sidecar.get(origin), Some(origin.clone())),
					None => (None, None),
				},
			};
			let facts = side
				.and_then(|s| fs::read_to_string(at.abs.join(s)).ok())
				.map(|j| facts_of(&j))
				.unwrap_or_default();
			self.told.insert(under(at.rel, name), Told {
				album: album.clone(),
				facts,
				from,
			});
		}
	}

	fn file(&mut self, at: &walk::Found, md: &fs::Metadata) {
		let name = at
			.abs
			.file_name()
			.map(|n| n.to_string_lossy().into_owned())
			.unwrap_or_default();
		let rel = at.rel.to_owned();
		let bytes = md.len();
		let told = self.told.remove(&rel);
		if is_album_card(&name) {
			let title = fs::read_to_string(at.abs)
				.map(|j| card_title(&j))
				.unwrap_or_default();
			self.plan.skipped += bytes;
			self.plan.lines.push(Line::Album { rel, bytes, title });
			return;
		}
		if is_housekeeping(&name) {
			self.plan.skipped += bytes;
			self.plan.lines.push(Line::House { rel, bytes });
			return;
		}
		if is_json(&name) {
			// Its facts ride on the photo it belongs to; its bytes stay
			self.plan.skipped += bytes;
			self.plan.lines.push(Line::Sidecar { rel, bytes });
			return;
		}
		if !is_media(&name) {
			self.plan.skipped += bytes;
			self.plan.lines.push(Line::Other { rel, bytes });
			return;
		}
		let told = told.unwrap_or_default();
		if let Some(origin) = told.from {
			self.plan.lines.push(Line::Inherited {
				rel: rel.clone(),
				from: origin,
			});
		}
		if told.facts.taken.is_none() {
			// Never dropped for it — the door's own ladder still has EXIF
			// and the filename to try
			self.plan.lines.push(Line::Undated { rel: rel.clone() });
		}
		if !told.facts.dropped.is_empty() {
			self.plan.lines.push(Line::Dropped {
				rel: rel.clone(),
				facts: told.facts.dropped.join(","),
			});
		}
		self.plan.photos.push(Photo {
			rel,
			abs: at.abs.to_path_buf(),
			name,
			album: told.album,
			size: bytes,
			mtime: mtime_ns(md),
			taken: told.facts.taken,
			hash: None,
		});
	}

	/// Google's export has no symlinks; one here is somebody's own
	/// arrangement, and following it would carry the bytes twice.
	fn link(&mut self, at: &walk::Found, target: &str, _mtime: u64) {
		self.plan.lines.push(Line::Symlink {
			rel: at.rel.to_owned(),
			target: target.to_owned(),
		});
	}

	fn special(&mut self, at: &walk::Found) {
		self.plan.lines.push(Line::Special {
			rel: at.rel.to_owned(),
		});
	}

	fn unreadable(&mut self, at: &walk::Found, why: &str) {
		self.plan.lines.push(Line::Unreadable {
			rel: at.rel.to_owned(),
			bytes: 0,
			why: why.to_owned(),
		});
	}

	fn ruled(
		&mut self,
		at: &walk::Found,
		rule: &'static rules::Rule,
		bytes: u64,
		_files: u64,
	) {
		self.plan.skipped += bytes;
		self.plan.lines.push(Line::Ruled {
			rule,
			rel: at.rel.to_owned(),
			bytes,
		});
	}

	/// Nothing here asks for a folder's contents to ride out of a folder it
	/// walked around, so this is the ladder's answer to a caller that
	/// doesn't exist yet — a line, and no double-counted bytes.
	fn held_back(&mut self, at: &walk::Found, rule: &'static rules::Rule, bytes: u64) {
		self.plan.lines.push(Line::Ruled {
			rule,
			rel: at.rel.to_owned(),
			bytes,
		});
	}

	fn wall(&mut self, at: &walk::Found, which: rules::Which) {
		self.plan.lines.push(Line::Wall {
			which,
			rel: at.rel.to_owned(),
		});
	}
}

fn under(rel_dir: &str, name: &str) -> String {
	if rel_dir.is_empty() {
		name.to_owned()
	} else {
		format!("{rel_dir}/{name}")
	}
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
pub(crate) fn priority(photo: &Photo) -> (bool, bool, &str) {
	(photo.album.is_empty(), photo.taken.is_none(), &photo.rel)
}

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;

	use super::{
		super::tests::{fixture, no_walls},
		*,
	};

	/// The workspace's one guard (docs/dedup_2026-08-30.md 2.16) — kept on
	/// panic with its path announced, gone otherwise.
	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("dacru_takeout", test) }

	fn names<'a>(v: &[&'a str]) -> Vec<&'a str> { v.to_vec() }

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

	/// Pass 2 reads a sorted table of both spellings now (P6), so one
	/// photo can answer a cut name *twice* — as `img_00012345.jpg` and as
	/// `img_00012345.jpg.supplemental-metadata`. Two hits, one photo: not
	/// an ambiguity, and the sidecar still lands.
	#[test]
	fn a_cut_name_matching_one_photo_twice_is_still_one_photo() {
		let p = pair(&names(&["img_00012345.jpg", "img_00012345.j.json"]));
		assert_eq!(
			p.sidecar.get("img_00012345.jpg").map(String::as_str),
			Some("img_00012345.j.json"),
			"one photo under two spellings is not two candidates: {p:?}"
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

	/// One table for the whole crate ([`rules::MEDIA`]).
	///
	/// This module used to hold a second copy of it, three extensions
	/// short — so a `.cr3` off a recent Canon, a `.raw` and a camcorder's
	/// `.m2ts` were carried by `dacru send` and skipped by `dacru takeout`.
	/// Same file, same box, two answers.
	#[test]
	fn only_the_gallerys_kinds_are_carried() {
		for name in ["a.jpg", "b.JPEG", "c.heic", "d.mp4", "e.dng"] {
			assert!(is_media(name), "{name}");
		}
		for name in ["archive_browser.html", "notes.txt", "x.json", "y.csv"] {
			assert!(!is_media(name), "{name}");
		}
		// The three the second copy was missing
		for name in ["IMG_0001.CR3", "shot.raw", "clip.m2ts"] {
			assert!(
				is_media(name),
				"{name} is what `send` has always called a photo"
			);
			assert_eq!(mime_of(name), rules::media_mime(name));
		}
		// …and every one of them agrees with the crate's table, always
		for (ext, mime) in rules::MEDIA {
			assert_eq!(mime_of(&format!("IMG_0001.{ext}")), Some(*mime));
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
		let plan = plan(&fixture(), &mut no_walls()).expect("the fixture reads");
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

	/// D8: a mount inside the export is your node's own render of what it
	/// already holds — walking into it would carry the library back into
	/// itself. It is a wall by device and inode, so the receipt names it
	/// and nothing under it is planned.
	#[test]
	fn a_wall_inside_the_export_is_walked_around() {
		let tmp = tmp_dir("wall_inside");
		let root = tmp.join("Takeout");
		let mount = root.join("Google Photos");
		fs::create_dir_all(&mount).unwrap();
		fs::write(root.join("IMG_0009.jpg"), "jj").unwrap();
		fs::write(mount.join("IMG_0010.jpg"), "kk").unwrap();
		let mut ground = walk::Ground::of(rules::House::new(
			Path::new("/nonexistent/dacru"),
			std::slice::from_ref(&mount),
		));

		let plan = plan(&root, &mut ground).expect("the export reads");
		assert_eq!(
			plan
				.photos
				.iter()
				.map(|p| p.rel.as_str())
				.collect::<Vec<_>>(),
			vec!["IMG_0009.jpg"],
			"the photo beside the mount came, the one inside it didn't"
		);
		let receipt = receipt_of(&plan);
		assert!(
			receipt.contains("wall\tmount\tGoogle Photos\n"),
			"and the receipt says which wall it walked around: {receipt}"
		);
	}

	/// The receipt as the run would write it, without a run.
	fn receipt_of(plan: &Plan) -> String {
		let tmp = tmp_dir("receipt");
		let path = tmp.join("receipt.txt");
		super::super::write_receipt(&path, Path::new("/fixture"), &plan.lines, plan.skipped)
			.unwrap();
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
}
