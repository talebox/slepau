//! The skip ladder's named rules — the one list, as data — and the
//! [`House`], dacru's own footprint on this machine.
//!
//! The governing principle (`docs/anchor.md` §ingest): skip only what is
//! provably REBUILDABLE. A false keep costs bytes; a false skip can cost
//! someone's memories. So the rules are surgical — Steam's shader caches
//! go, `steamapps/common` (game installs, borderline) and especially
//! `userdata/` (SAVEFILES — precious) stay — and every match becomes a
//! receipt line; nothing is ever silently skipped. When in doubt, keep:
//! `~/Downloads`, browser profiles (bookmarks, history), `lost+found`
//! and VM disks are deliberately NOT here.
//!
//! One category breaks that principle on purpose: [`SECRETS`]. `.ssh`,
//! `.gnupg`, `.env*` and friends are the *opposite* of rebuildable — they
//! stay home because carrying them puts a private key on a (possibly
//! shared) node, into search, and within a model's reach. Same contract
//! as every other rule — a receipt line each, never a silent skip — but
//! their receipt kind is `secret`, not `skip`, so no summary ever calls
//! a key "rebuildable". Directory-shaped secrets ride [`RULES`];
//! file-shaped ones ([`FILE_RULES`]) get their own list because the walk
//! consults them per file, not per directory.
//!
//! Sources, coalesced: borgbackup's recommended excludes (`~/.cache`,
//! `~/.ccache`, the freedesktop trash), restic community exclude lists
//! (`node_modules`, `target`, chromium caches), macOS Time Machine's
//! standard exclusions (`~/Library/Caches`, `.Trash`), Déjà Dup's
//! defaults (`~/.cache`, the trash), the XDG base dir spec (`~/.cache`),
//! and each ecosystem's documented cache location, named per rule below.
//!
//! The [`House`] is the other half, and a different kind of rule: the
//! named ones are about *your* bytes, the house is about ours
//! (`docs/dacru.md` §Shape, "the verbs know the house"). dacru's own
//! footprint is walls, not files — the live mountpoint, and the data dir
//! with the token, the journal and the adoption trash in it. `ingest`,
//! `rehearse` and `watch` walk around all three, so `watch ~` beside a
//! mount at `~/tale` mirrors the home and never the box's own render of
//! it, and a token never rides a manifest.

use std::{
	fs,
	os::unix::fs::MetadataExt,
	path::{Path, PathBuf},
};

/// The one category that is kept home for what it *is*, not for being
/// rebuildable — see the module doc.
pub const SECRETS: &str = "secrets";

/// A named skip: a suffix of relative-path components, optionally gated
/// on a file sitting beside or inside the match. `pattern` is the
/// receipt's rule id; a component ending in `*` matches by prefix
/// (`.env*` takes `.env`, `.env.local`, `.envrc`); `category` groups the
/// rehearsal summary.
pub struct Rule {
	pub pattern: &'static str,
	/// Only when this sits *beside* the match
	pub sibling: Option<&'static str>,
	/// Only when this sits *inside* the directory
	pub within: Option<&'static str>,
	pub category: &'static str,
}

impl Rule {
	/// Kept home because it must not leave, not because it can be rebuilt
	pub fn secret(&self) -> bool { self.category == SECRETS }
}

const fn named(pattern: &'static str, category: &'static str) -> Rule {
	Rule {
		pattern,
		sibling: None,
		within: None,
		category,
	}
}

const fn beside(
	pattern: &'static str,
	sibling: &'static str,
	category: &'static str,
) -> Rule {
	Rule {
		pattern,
		sibling: Some(sibling),
		within: None,
		category,
	}
}

const fn holding(
	pattern: &'static str,
	within: &'static str,
	category: &'static str,
) -> Rule {
	Rule {
		pattern,
		sibling: None,
		within: Some(within),
		category,
	}
}

/// The named, testable skip list. First match that passes its gates wins;
/// the patterns' gates keep overlaps apart.
pub const RULES: &[Rule] = &[
	// npm et al. — the restic community's most-cited exclude
	named("node_modules", "node_modules"),
	// cargo's build dir — only with a Cargo.toml beside it
	beside("target", "Cargo.toml", "build output"),
	// the XDG cache home — borg, restic and Déjà Dup all exclude it
	named(".cache", "caches"),
	// python bytecode
	named("__pycache__", "caches"),
	// python tool caches, each named for its owner
	named(".mypy_cache", "caches"),
	named(".pytest_cache", "caches"),
	named(".ruff_cache", "caches"),
	// virtualenvs — gated on the marker venv itself writes, so a folder
	// someone merely *named* venv stays
	holding("venv", "pyvenv.cfg", "venvs"),
	holding(".venv", "pyvenv.cfg", "venvs"),
	// tox's per-env tree
	named(".tox", "venvs"),
	// package-manager caches: npm, yarn berry, pnpm
	named(".npm", "package caches"),
	named(".yarn/cache", "package caches"),
	named(".pnpm-store", "package caches"),
	// cargo's registry and git checkouts
	named(".cargo/registry", "package caches"),
	named(".cargo/git", "package caches"),
	// rustup's toolchains — entirely tool-managed
	named(".rustup", "toolchains"),
	// go's module cache
	named("go/pkg/mod", "package caches"),
	// gradle and maven
	named(".gradle/caches", "package caches"),
	named(".m2/repository", "package caches"),
	// nuget's global-packages folder
	named(".nuget/packages", "package caches"),
	// conda's package cache — the env trees stay (not provably rebuildable
	// without an environment file), the download cache goes
	named(".conda/pkgs", "package caches"),
	beside("pkgs", "conda-meta", "package caches"),
	// the compiler cache — borg's recommended excludes
	named(".ccache", "caches"),
	// parcel's build cache
	named(".parcel-cache", "caches"),
	// the legacy freedesktop thumbnail cache
	named(".thumbnails", "caches"),
	// macOS per-user caches — Time Machine's standard exclusion
	named("Library/Caches", "caches"),
	// the trash: not rebuildable, but deleted on purpose — every backup
	// tool (borg, Déjà Dup, Time Machine) leaves it behind, receipted here
	named(".local/share/Trash", "trash"),
	named(".Trash", "trash"),
	// chromium-family disk caches that live outside `~/.cache` — the
	// profile itself (bookmarks, history) is personal and stays
	named("GPUCache", "caches"),
	named("Code Cache", "caches"),
	named("Service Worker/CacheStorage", "caches"),
	named("Service Worker/ScriptCache", "caches"),
	named("ShaderCache", "caches"),
	named("GrShaderCache", "caches"),
	named("DawnCache", "caches"),
	named("Cache/Cache_Data", "caches"),
	// Steam, surgically: shader caches, partial downloads and its own
	// app-metadata cache go; `steamapps/common` (installs) and
	// `userdata/` (savefiles) are never named here
	named("steamapps/shadercache", "game caches"),
	named("steamapps/downloading", "game caches"),
	named("steamapps/temp", "game caches"),
	beside("appcache", "steamapps", "game caches"),
	named("Steam/config/htmlcache", "game caches"),
	// ── secrets: kept home for what they are, not for being rebuildable ──
	// ssh keys — the canonical "must never leave this machine"
	named(".ssh", SECRETS),
	// gpg keyrings and trust db
	named(".gnupg", SECRETS),
	// cloud credentials
	named(".aws", SECRETS),
	// kubeconfigs carry cluster tokens
	named(".kube", SECRETS),
	// `pass`'s store — every file in it is a secret by definition
	named(".password-store", SECRETS),
	// the GNOME keyring
	named(".local/share/keyrings", SECRETS),
];

/// Secret-shaped *files* the walk leaves home — same shapes as [`RULES`],
/// consulted per file by [`matching_file`].
pub const FILE_RULES: &[Rule] = &[
	// dotenv and family — `.env`, `.env.local`, `.envrc` — secrets by
	// convention, wherever they sit
	named(".env*", SECRETS),
	// passwords in plain text since 1985
	named(".netrc", SECRETS),
	// browser cookie jars — session tokens; the profile itself (bookmarks,
	// history) still rides. Gated so a person's own file named `Cookies`
	// stays: chromium's current layout, its older one, then firefox.
	named("Network/Cookies", SECRETS),
	beside("Cookies", "Preferences", SECRETS),
	beside("cookies.sqlite", "prefs.js", SECRETS),
];

/// Does this directory match a rule? Suffix components must match, then
/// both gates — the answer names the rule for the receipt and the
/// category for the rehearsal.
pub fn matching(root: &Path, dir: &Path) -> Option<&'static Rule> {
	matching_in(RULES, root, dir)
}

/// [`matching`], for a file against [`FILE_RULES`] — the walk asks this
/// once per file, so the checks stay name-first and cheap.
pub fn matching_file(root: &Path, file: &Path) -> Option<&'static Rule> {
	matching_in(FILE_RULES, root, file)
}

fn matching_in(
	rules: &'static [Rule],
	root: &Path,
	path: &Path,
) -> Option<&'static Rule> {
	let rel = path.strip_prefix(root).ok()?;
	let comps: Vec<&str> = rel.iter().filter_map(|c| c.to_str()).collect();
	rules.iter().find(|r| {
		ends_with(&comps, r.pattern)
			&& r
				.sibling
				.is_none_or(|s| path.parent().is_some_and(|p| p.join(s).exists()))
			&& r.within.is_none_or(|m| path.join(m).exists())
	})
}

/// Do `comps` end with the pattern's components? A pattern component
/// ending in `*` matches by prefix — `.env*` takes `.env.local`.
///
/// Walked from the tail in, both sides, so nothing is allocated: this runs
/// once per rule per directory *and* once per rule per file, and it used to
/// build a `Vec` for the pattern every single time — some forty of them per
/// directory, for a list that is `const` (P13).
fn ends_with(comps: &[&str], pattern: &str) -> bool {
	let mut got = comps.iter().rev();
	for want in pattern.rsplit('/') {
		let Some(c) = got.next() else { return false };
		let ok = match want.strip_suffix('*') {
			Some(prefix) => c.starts_with(prefix),
			None => *c == want,
		};
		if !ok {
			return false;
		}
	}
	true
}

// ── photos and videos, by name ─────────────────────────────────────────

/// Every extension dacru calls a photo or a video, and the content type a
/// polite client sends with it.
///
/// There were two of these tables and they disagreed (P13): the rehearsal
/// counted `raw`, `cr3` and `m2ts` and the takeout lane didn't, so the
/// same folder was "12 photos" in the plan and 9 in the import. One table,
/// the union of both, with the mime beside the extension so the caller
/// that needs one doesn't need a second list.
pub const MEDIA: &[(&str, &str)] = &[
	// photos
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
	// camera raw, each named for the camera that writes it
	("dng", "image/x-adobe-dng"),
	("cr2", "image/x-canon-cr2"),
	("cr3", "image/x-canon-cr3"),
	("nef", "image/x-nikon-nef"),
	("arw", "image/x-sony-arw"),
	("orf", "image/x-olympus-orf"),
	("rw2", "image/x-panasonic-rw2"),
	("raw", "image/x-panasonic-raw"),
	("raf", "image/x-fuji-raf"),
	// videos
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
	("m2ts", "video/mp2t"),
];

/// The content type for a name (or a whole relative path), or `None` when
/// it isn't a photo or a video. Case-insensitive, and the *last* dot of
/// the last component wins — a name that is all extension (`.hidden`) has
/// none.
pub fn media_mime(name: &str) -> Option<&'static str> {
	let last = name.rsplit('/').next().unwrap_or(name);
	let ext = last.rfind('.').filter(|i| *i > 0).map(|i| &last[i + 1..])?;
	let ext = ext.to_ascii_lowercase();
	MEDIA.iter().find(|(e, _)| *e == ext).map(|(_, m)| *m)
}

/// Is this a photo or a video?
pub fn is_media(name: &str) -> bool { media_mime(name).is_some() }

// ── the house ──────────────────────────────────────────────────────────

/// Which wall — the receipt's word for it, and the voice's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which {
	/// A live mount: the box's own render of what it already holds
	Mount,
	/// The data dir: token, journal, outbox, the adoption trash
	Data,
}

impl Which {
	/// What the receipt calls it.
	pub fn word(self) -> &'static str {
		match self {
			Which::Mount => "mount",
			Which::Data => "data",
		}
	}

	/// The line the rehearsal says: it walked around this, on purpose.
	/// Here rather than on [`Wall`] because the rehearsal reads its walls
	/// back off the receipt, where only the kind and the path survive.
	pub fn passing(self, at: &Path) -> String {
		match self {
			Which::Mount => format!("Walking around your mount at {}.", at.display()),
			Which::Data => format!("Walking around dacru's own folder at {}.", at.display()),
		}
	}
}

/// One of dacru's walls, and where it stands. Matched by device and
/// inode, never by name: a relative path, a symlinked route or a second
/// name for the same directory all have to hit the same wall.
pub struct Wall {
	pub which: Which,
	pub at: PathBuf,
	dev: u64,
	ino: u64,
}

impl Wall {
	fn of(which: Which, at: &Path) -> Option<Wall> {
		let at = at.canonicalize().ok()?;
		let md = fs::metadata(&at).ok()?;
		md.is_dir().then_some(Wall {
			which,
			dev: md.dev(),
			ino: md.ino(),
			at,
		})
	}

	/// The line a verb says when it was pointed straight at this wall.
	/// Names the path, so it reads alone or in a list of folders.
	pub fn itself(&self) -> String {
		match self.which {
			Which::Mount => format!(
				"{} is your mount — I'd be copying your node back into itself.",
				self.at.display()
			),
			Which::Data => format!(
				"{} is where your token and journal live — none of it is yours to send.",
				self.at.display()
			),
		}
	}

	/// The line `adopt` says when this wall stands *inside* the folder it
	/// was asked to swap — the inverse of the inside-the-mount refusal.
	pub fn holding(&self) -> String {
		match self.which {
			Which::Mount => format!(
				"Your mount ({}) is inside there — the window would point at itself.",
				self.at.display()
			),
			Which::Data => format!(
				"Your trash and token ({}) are inside there — I'd be moving them into your \
				 own trash.",
				self.at.display()
			),
		}
	}
}

/// dacru's footprint on this machine, resolved once per run.
pub struct House {
	walls: Vec<Wall>,
}

impl House {
	/// The walls a verb run from this data dir has to walk around: every
	/// live mount, and the data dir itself.
	pub fn here(data: &Path) -> House { House::new(data, &live_mounts(data)) }

	/// The same, with the mounts handed in — what `adopt` uses (it has
	/// already found the mount it is about to point a window into) and what
	/// the tests use (a mount is an ordinary folder to them).
	pub fn new(data: &Path, mounts: &[PathBuf]) -> House {
		let mut walls: Vec<Wall> = mounts
			.iter()
			.filter_map(|at| Wall::of(Which::Mount, at))
			.collect();
		walls.extend(Wall::of(Which::Data, data));
		House { walls }
	}

	/// Is this directory a wall? One `stat`, and only when there is
	/// something to compare against — a walk with no house pays nothing.
	pub fn wall(&self, dir: &Path) -> Option<&Wall> {
		if self.walls.is_empty() {
			return None;
		}
		let md = fs::metadata(dir).ok()?;
		self
			.walls
			.iter()
			.find(|w| w.dev == md.dev() && w.ino == md.ino())
	}

	/// Is this directory a wall, **or does one stand above it**?
	///
	/// The exact-match answer was the only one every verb had, and only
	/// `adopt` guarded the ancestors — so `dacru ingest ~/tale/anything`
	/// was accepted, walked the live mount, and filed a duplicate of the
	/// node's own render back into the node (R6). The exact check stays
	/// first because it is the honest one — device and inode, so a second
	/// name for the same directory can't slip past — and the ancestry
	/// check is by canonical path, which is what `Wall::at` already holds.
	pub fn wall_or_within(&self, dir: &Path) -> Option<&Wall> {
		if let Some(wall) = self.wall(dir) {
			return Some(wall);
		}
		if self.walls.is_empty() {
			return None;
		}
		let at = dir.canonicalize().ok()?;
		self.walls.iter().find(|w| at.starts_with(&w.at))
	}

	/// The walls standing inside `root` — the reason adopting `~` would
	/// rename the trash into itself.
	pub fn inside(&self, root: &Path) -> Vec<&Wall> {
		let root = root.canonicalize().unwrap_or_else(|_| root.to_owned());
		self
			.walls
			.iter()
			.filter(|w| w.at != root && w.at.starts_with(&root))
			.collect()
	}
}

// ── the preamble every folder-taking verb runs ─────────────────────────

/// The folder a verb was pointed at, or the line to say instead.
///
/// Four copies of this preamble had drifted (D9): two of them checked
/// readability before the wall and two after, one skipped the wall check
/// entirely when the canonicalize failed, and — worst — three different
/// verbs used `std::path::absolute` where `ingest` canonicalized, so a
/// symlinked route to one folder produced a *second* `out_key` and the
/// same tree was hashed and filed twice (C2).
///
/// One refusal order, for all of them:
///
/// 1. **canonicalize** — everything after it needs a real path, and it is
///    what makes two spellings of one folder one folder;
/// 2. **is it a folder** — this is about what the person typed, and "that
///    isn't a folder" beats any answer about walls;
/// 3. **the house, at it or above it** ([`House::wall_or_within`]) —
///    before readability, because a mount the kernel has half torn down
///    answers `ENOTCONN` to every stat, and "couldn't read your mount" is
///    the wrong thing to say about a folder that was never ours to send;
/// 4. **can it be read** — loud here, so the walk's own degrading to
///    receipt lines never hides a root nobody can open.
///
/// `verb` names the caller in the one line a person is most likely to see:
/// `"ingest"`, `"rehearse"`, `"adopt"`.
pub fn rooted(dir: &Path, verb: &str, house: &House) -> Result<PathBuf, String> {
	let root = dir
		.canonicalize()
		.map_err(|err| format!("Couldn't read {}: {err}", dir.display()))?;
	if !root.is_dir() {
		return Err(format!(
			"{} isn't a folder — {verb} takes a folder.",
			dir.display()
		));
	}
	if let Some(wall) = house.wall_or_within(&root) {
		return Err(wall.itself());
	}
	fs::read_dir(&root).map_err(|err| format!("Couldn't read {}: {err}", dir.display()))?;
	Ok(root)
}

/// Where your mount is standing, if one is — the one answer to that
/// question, for everybody who needs it. `adopt` points a window here,
/// `status` says it out loud, and `daemon` asks before it starts a second
/// one. Whatever it answers is one of [`live_mounts`]' walls, so no two
/// verbs can disagree about whether a mount is up.
///
/// The kernel's table alone can't say *whose* mount is whose: every dacru
/// mount wears the same source, so "the first fuse mount of ours" is
/// somebody's mount — and answering it for whichever data dir asked is
/// how `adopt` used to point a window at a stranger's. What attributes a
/// mount is the marker the mount itself leaves at
/// [`crate::paths::mountpoint`], written once the kernel has it and
/// cleared at teardown (`main.rs`), so the question is asked the other
/// way round: the marker names the spot, and the kernel's table has to
/// agree a dacru mount really stands there.
///
/// A room has to be open, not just a name in a table: `hosts/` under it
/// is the cheap tell, and it is also what makes a mount the kernel forgot
/// to tear down (`ENOTCONN` on every stat) answer honestly — no.
pub fn mount_here(data: &Path) -> Option<PathBuf> {
	let table = fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
	own_mount(&table, data)
}

/// The one mount a data dir owns, if one is up: the spot its own marker
/// names, confirmed by the kernel's table. `None` when the marker names
/// nothing — a crash left it behind, or the mount never managed to write
/// one — or when no dacru mount stands where it points.
///
/// Two mounts of one data dir can't both be answered: the marker is one
/// line, written by whichever of them started last, so the answer is the
/// newest — never a stale sibling. And when the marker names no mount the
/// kernel can confirm, the answer is `None` rather than another live dacru
/// mount: guessing between ours is exactly the global scan this rule
/// exists to refuse.
///
/// Separated from [`mount_here`] so the rule is testable against a table
/// handed in: no suite here puts a real FUSE session in the loop, and a
/// mount is an ordinary folder to a test.
fn own_mount(table: &str, data: &Path) -> Option<PathBuf> {
	let marker = fs::read_to_string(crate::paths::mountpoint(data)).ok()?;
	let named = PathBuf::from(marker.trim());
	if named.as_os_str().is_empty() {
		return None;
	}
	// Device and inode, never the spelling: the marker holds the mount's
	// own canonical path, the table holds the path the mount was given,
	// and a symlinked route to one mountpoint must not read as two — the
	// test [`Wall`] matches by. A mount that is really gone answers
	// neither stat, and that `ENOTCONN` is an answer too.
	let md = fs::metadata(&named).ok()?;
	let at = ours(table).into_iter().find(|at| {
		fs::metadata(at)
			.is_ok_and(|kernel| kernel.dev() == md.dev() && kernel.ino() == md.ino())
	})?;
	// And the window needs a room behind it: the root holds `hosts/`.
	at.join(crate::hosts::HOSTS_NAME).is_dir().then_some(at)
}

/// The teardown end of [`own_mount`]: clear the marker a data dir's own
/// mount left behind — but only while it still names that very mount.
///
/// The marker is one line, so two mounts of one data dir share it and
/// whichever started last holds the claim. An exit that removed it anyway
/// erased the newer mount's claim, and `mount_here` then answered `None`
/// with the live mount standing right there — the one failure the marker
/// exists to prevent. Same compare [`own_mount`] matches a marker with:
/// device and inode, never the spelling, so the route a person mounted and
/// the canonical path the marker wrote are one mountpoint.
pub fn forget_mount(data: &Path, at: &Path) {
	let marker = crate::paths::mountpoint(data);
	let Ok(named) = fs::read_to_string(&marker) else {
		return;
	};
	let named = PathBuf::from(named.trim());
	// Device and inode, never the spelling — a marker that names no mount,
	// or a mount that is not ours, is somebody else's claim to keep.
	let Ok(md) = fs::metadata(&named) else {
		return;
	};
	let names_us =
		fs::metadata(at).is_ok_and(|here| md.dev() == here.dev() && md.ino() == here.ino());
	if names_us {
		fs::remove_file(marker).ok();
	}
}

/// Every dacru mount standing right now, whosever data dir started it —
/// what the walls are made of. The kernel's own table first: it forgets an
/// unmount by itself, and it sees mounts this data dir never wrote down.
/// Then the marker a running mount leaves, honored only while that spot
/// really is a mount, so a marker left behind by a crash can never turn
/// somebody's folder into a wall.
///
/// The walls want them all — R6 is about any live render of the node, and
/// walking somebody else's dacru mount files the node back into itself
/// just the same. [`mount_here`] is the narrower question, *this* data
/// dir's own mount, and the marker is what answers that one.
fn live_mounts(data: &Path) -> Vec<PathBuf> {
	let table = fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
	let marker = fs::read_to_string(crate::paths::mountpoint(data))
		.ok()
		.map(|v| PathBuf::from(v.trim()))
		.filter(|p| !p.as_os_str().is_empty() && mounted(p));
	let mut all = ours(&table);
	if let Some(marker) = marker
		&& !all.contains(&marker)
	{
		all.push(marker);
	}
	all
}

/// dacru's own mounts out of a `mountinfo` table. Pure, so the parsing is
/// testable: the fields before the ` - ` vary in number, the ones after
/// are fixed — filesystem type, then the source, which is the `FSName`
/// the mount asked for.
fn ours(table: &str) -> Vec<PathBuf> {
	table
		.lines()
		.filter_map(|line| {
			let (before, after) = line.split_once(" - ")?;
			let point = before.split(' ').nth(4)?;
			let mut tail = after.split(' ');
			let kind = tail.next()?;
			let source = tail.next()?;
			(kind.starts_with("fuse") && source == "dacru")
				.then(|| PathBuf::from(unescape(point)))
		})
		.collect()
}

/// `mountinfo` writes the four characters that would break its own
/// columns as octal escapes.
fn unescape(field: &str) -> String {
	let mut out = String::with_capacity(field.len());
	let mut rest = field;
	while let Some(i) = rest.find('\\') {
		out.push_str(&rest[..i]);
		match rest.get(i + 1..i + 4) {
			Some("040") => out.push(' '),
			Some("011") => out.push('\t'),
			Some("012") => out.push('\n'),
			Some("134") => out.push('\\'),
			_ => {
				out.push('\\');
				rest = &rest[i + 1..];
				continue;
			},
		}
		rest = &rest[i + 4..];
	}
	out.push_str(rest);
	out
}

/// Does something stand mounted here? A directory on a different
/// filesystem than its parent is the cheap, kernel-honest tell.
fn mounted(dir: &Path) -> bool {
	let Ok(here) = fs::metadata(dir) else {
		return false;
	};
	let Some(up) = dir.parent().filter(|p| !p.as_os_str().is_empty()) else {
		return true;
	};
	fs::metadata(up).is_ok_and(|p| p.dev() != here.dev())
}

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;

	use super::*;

	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("dacru_rules", test) }

	fn mk(root: &Path, rel: &str) -> PathBuf {
		let p = root.join(rel);
		fs::create_dir_all(&p).unwrap();
		p
	}

	fn touch(root: &Path, rel: &str) {
		let p = root.join(rel);
		fs::create_dir_all(p.parent().unwrap()).unwrap();
		fs::write(p, b"").unwrap();
	}

	fn cat(root: &Path, rel: &str) -> Option<&'static str> {
		matching(root, &root.join(rel)).map(|r| r.category)
	}

	#[test]
	fn steam_saves_stay_while_its_caches_go() {
		let t = tmp_dir("steam");
		let root = t.path().join("home");
		mk(&root, "Steam/steamapps/shadercache/570");
		mk(&root, "Steam/steamapps/downloading/123");
		mk(&root, "Steam/steamapps/temp");
		mk(&root, "Steam/steamapps/common/Portal 2");
		mk(&root, "Steam/userdata/1234/570/remote");
		mk(&root, "Steam/appcache");
		mk(&root, "Steam/config/htmlcache");
		assert_eq!(
			cat(&root, "Steam/steamapps/shadercache"),
			Some("game caches")
		);
		assert_eq!(
			cat(&root, "Steam/steamapps/downloading"),
			Some("game caches")
		);
		assert_eq!(cat(&root, "Steam/steamapps/temp"), Some("game caches"));
		assert_eq!(cat(&root, "Steam/config/htmlcache"), Some("game caches"));
		assert_eq!(
			cat(&root, "Steam/appcache"),
			Some("game caches"),
			"beside steamapps, it's Steam's"
		);
		assert_eq!(
			cat(&root, "Steam/steamapps/common"),
			None,
			"game installs stay"
		);
		assert_eq!(cat(&root, "Steam/steamapps/common/Portal 2"), None);
		assert_eq!(
			cat(&root, "Steam/userdata"),
			None,
			"savefiles — precious, kept"
		);
		assert_eq!(cat(&root, "Steam/userdata/1234/570/remote"), None);
	}

	#[test]
	fn an_appcache_with_no_steam_beside_it_stays() {
		let t = tmp_dir("appcache");
		let root = t.path().join("home");
		mk(&root, "web/appcache");
		assert_eq!(cat(&root, "web/appcache"), None);
	}

	#[test]
	fn venvs_need_the_marker_venv_itself_writes() {
		let t = tmp_dir("venv");
		let root = t.path().join("home");
		mk(&root, "proj/venv");
		mk(&root, "proj/.venv");
		assert_eq!(cat(&root, "proj/venv"), None, "just a folder named venv");
		assert_eq!(cat(&root, "proj/.venv"), None);
		touch(&root, "proj/venv/pyvenv.cfg");
		touch(&root, "proj/.venv/pyvenv.cfg");
		assert_eq!(cat(&root, "proj/venv"), Some("venvs"));
		assert_eq!(cat(&root, "proj/.venv"), Some("venvs"));
	}

	#[test]
	fn a_target_is_cargos_only_beside_a_manifest() {
		let t = tmp_dir("target");
		let root = t.path().join("home");
		mk(&root, "proj/target");
		mk(&root, "shots/target");
		touch(&root, "proj/Cargo.toml");
		assert_eq!(cat(&root, "proj/target"), Some("build output"));
		assert_eq!(
			cat(&root, "shots/target"),
			None,
			"just a folder named target"
		);
	}

	#[test]
	fn conda_pkgs_needs_conda_meta_beside_it() {
		let t = tmp_dir("conda");
		let root = t.path().join("home");
		mk(&root, "miniconda3/pkgs");
		mk(&root, "art/pkgs");
		assert_eq!(cat(&root, "miniconda3/pkgs"), None, "no conda-meta yet");
		mk(&root, "miniconda3/conda-meta");
		assert_eq!(cat(&root, "miniconda3/pkgs"), Some("package caches"));
		assert_eq!(cat(&root, "art/pkgs"), None);
		mk(&root, ".conda/pkgs");
		assert_eq!(cat(&root, ".conda/pkgs"), Some("package caches"));
		assert_eq!(cat(&root, "miniconda3/envs"), None, "env trees stay");
	}

	#[test]
	fn trash_caches_and_toolchains_are_named() {
		let t = tmp_dir("named");
		let root = t.path().join("home");
		for rel in [
			".local/share/Trash/files",
			".Trash",
			".cache/pip",
			"Library/Caches",
			".ccache",
			"proj/.mypy_cache",
			"proj/.pytest_cache",
			"proj/.tox",
			".rustup/toolchains",
			"go/pkg/mod",
			".nuget/packages",
			"Config/GPUCache",
			"Config/Code Cache",
			"Config/Service Worker/CacheStorage",
			"Config/Cache/Cache_Data",
		] {
			mk(&root, rel);
		}
		assert_eq!(cat(&root, ".local/share/Trash"), Some("trash"));
		assert_eq!(cat(&root, ".Trash"), Some("trash"));
		assert_eq!(cat(&root, ".cache"), Some("caches"));
		assert_eq!(cat(&root, "Library/Caches"), Some("caches"));
		assert_eq!(cat(&root, ".ccache"), Some("caches"));
		assert_eq!(cat(&root, "proj/.mypy_cache"), Some("caches"));
		assert_eq!(cat(&root, "proj/.pytest_cache"), Some("caches"));
		assert_eq!(cat(&root, "proj/.tox"), Some("venvs"));
		assert_eq!(cat(&root, ".rustup"), Some("toolchains"));
		assert_eq!(cat(&root, "go/pkg/mod"), Some("package caches"));
		assert_eq!(cat(&root, ".nuget/packages"), Some("package caches"));
		assert_eq!(cat(&root, "Config/GPUCache"), Some("caches"));
		assert_eq!(cat(&root, "Config/Code Cache"), Some("caches"));
		assert_eq!(
			cat(&root, "Config/Service Worker/CacheStorage"),
			Some("caches")
		);
		assert_eq!(cat(&root, "Config/Cache/Cache_Data"), Some("caches"));
	}

	#[test]
	fn the_precious_lookalikes_are_kept() {
		let t = tmp_dir("kept");
		let root = t.path().join("home");
		for rel in [
			"Downloads",
			"photos/cache-of-memories",
			"lost+found",
			".mozilla/firefox/x.default",
			"go/pkg",
			"Library/Mail",
		] {
			mk(&root, rel);
		}
		for rel in [
			"Downloads",
			"photos/cache-of-memories",
			"lost+found",
			".mozilla/firefox/x.default",
			"go/pkg",
			"Library/Mail",
		] {
			assert_eq!(cat(&root, rel), None, "{rel} must be kept");
		}
	}

	#[test]
	fn secrets_stay_home_wherever_they_sit() {
		let t = tmp_dir("secrets");
		let root = t.path().join("home");
		for rel in [
			".ssh",
			".gnupg",
			".aws",
			".kube",
			".password-store",
			".local/share/keyrings",
			"backups/old-laptop/.ssh",
		] {
			mk(&root, rel);
			assert_eq!(cat(&root, rel), Some(SECRETS), "{rel} is a secret");
		}
		// A person's own folder merely *named* like one stays
		mk(&root, "notes/ssh");
		assert_eq!(cat(&root, "notes/ssh"), None, "ssh without the dot — kept");
	}

	#[test]
	fn env_files_and_cookie_jars_are_secrets_and_lookalikes_ride() {
		let t = tmp_dir("secret_files");
		let root = t.path().join("home");
		let file = |rel: &str| matching_file(&root, &root.join(rel)).map(|r| r.category);
		for rel in ["proj/.env", "proj/.env.local", "proj/.envrc", ".netrc"] {
			touch(&root, rel);
			assert_eq!(file(rel), Some(SECRETS), "{rel} is a secret");
		}
		for rel in ["proj/env", "proj/environment.md", "proj/my.env"] {
			touch(&root, rel);
			assert_eq!(file(rel), None, "{rel} is not the dotenv family");
		}
		// Cookie jars are gated on the profile file beside them, so a
		// person's own `Cookies` stays
		touch(&root, "chrome/Default/Preferences");
		touch(&root, "chrome/Default/Cookies");
		touch(&root, "chrome/Default/Network/Cookies");
		touch(&root, "ff/x.default/prefs.js");
		touch(&root, "ff/x.default/cookies.sqlite");
		touch(&root, "recipes/Cookies");
		touch(&root, "data/cookies.sqlite");
		assert_eq!(file("chrome/Default/Cookies"), Some(SECRETS));
		assert_eq!(file("chrome/Default/Network/Cookies"), Some(SECRETS));
		assert_eq!(file("ff/x.default/cookies.sqlite"), Some(SECRETS));
		assert_eq!(file("recipes/Cookies"), None, "grandma's recipes — kept");
		assert_eq!(file("data/cookies.sqlite"), None, "no prefs.js beside it");
	}

	#[test]
	fn patterns_are_unique_and_categories_known() {
		let mut seen = std::collections::HashSet::new();
		let known = [
			"node_modules",
			"build output",
			"caches",
			"package caches",
			"venvs",
			"toolchains",
			"trash",
			"game caches",
			SECRETS,
		];
		for r in RULES.iter().chain(FILE_RULES) {
			assert!(seen.insert(r.pattern), "duplicate pattern {}", r.pattern);
			assert!(
				known.contains(&r.category),
				"unknown category {} on {}",
				r.category,
				r.pattern
			);
		}
	}

	// ── the house ────────────────────────────────────────────────────────

	#[test]
	fn a_wall_is_the_same_wall_by_any_route() {
		let t = tmp_dir("walls");
		let data = t.path().join("data");
		let mount = t.path().join("tale");
		fs::create_dir_all(&data).unwrap();
		fs::create_dir_all(mount.join("hosts")).unwrap();
		let house = House::new(&data, std::slice::from_ref(&mount));

		assert_eq!(house.wall(&mount).unwrap().which, Which::Mount);
		assert_eq!(house.wall(&data).unwrap().which, Which::Data);
		// Named the long way round, it is still the same directory
		assert_eq!(
			house.wall(&t.path().join("tale/hosts/..")).unwrap().which,
			Which::Mount
		);
		// A symlink pointing at the mount lands on the wall too — the walk
		// never follows one, but a human typing a path might
		let link = t.path().join("shortcut");
		std::os::unix::fs::symlink(&mount, &link).unwrap();
		assert_eq!(house.wall(&link).unwrap().which, Which::Mount);
		// Anything else is just a folder
		mk(t.path(), "Photos");
		assert!(house.wall(&t.path().join("Photos")).is_none());
		// A folder merely *named* like the mount is not the mount
		mk(t.path(), "elsewhere/tale");
		assert!(house.wall(&t.path().join("elsewhere/tale")).is_none());
	}

	#[test]
	fn the_walls_inside_a_root_are_what_adopting_it_would_swallow() {
		let t = tmp_dir("inside");
		let home = t.path().join("home");
		let data = home.join(".local/share/dacru");
		let mount = home.join("tale");
		fs::create_dir_all(data.join("trash")).unwrap();
		fs::create_dir_all(&mount).unwrap();
		let house = House::new(&data, &[mount]);

		let mut which: Vec<Which> = house.inside(&home).iter().map(|w| w.which).collect();
		which.sort_by_key(|w| w.word());
		assert_eq!(which, vec![Which::Data, Which::Mount]);
		// A sibling holds neither
		mk(t.path(), "Photos");
		assert!(house.inside(&t.path().join("Photos")).is_empty());
		// And a root that *is* a wall isn't "inside" itself — that's the
		// other refusal's job
		assert!(house.inside(&data).is_empty());
	}

	#[test]
	fn the_kernels_table_names_our_mounts_and_nobody_elses() {
		// Real `mountinfo` shapes: ours, somebody else's fuse, and a plain
		// disk. The fields before the ` - ` vary in number by design.
		let table = "\
25 30 0:23 / /proc rw,nosuid - proc proc rw
36 25 8:2 / /home rw,relatime - ext4 /dev/sda2 rw
41 36 0:44 / /home/anna/my\\040tale rw,nosuid,nodev,relatime shared:1 - fuse dacru rw,user_id=1000
42 36 0:45 / /home/anna/remote rw,nosuid - fuse.sshfs anna@box: rw
43 36 0:46 / /mnt/second rw,relatime - fuse.dacru dacru rw
";
		assert_eq!(ours(table), vec![
			PathBuf::from("/home/anna/my tale"),
			PathBuf::from("/mnt/second"),
		]);
		assert!(ours("").is_empty(), "no table, no mounts");
	}

	#[test]
	fn a_marker_left_by_a_crash_never_turns_a_folder_into_a_wall() {
		let t = tmp_dir("marker");
		let data = t.path().join("data");
		let stale = t.path().join("tale");
		fs::create_dir_all(&data).unwrap();
		fs::create_dir_all(&stale).unwrap();
		leave_marker(&data, &stale);

		// Nothing is mounted there anymore: the folder is a folder, and its
		// files are somebody's to carry
		assert!(!mounted(&stale));
		let house = House::here(&data);
		assert!(
			house.wall(&stale).is_none(),
			"a stale marker must not fake a mount"
		);
		// The data dir stands on its own, marker or no marker
		assert_eq!(house.wall(&data).unwrap().which, Which::Data);
	}

	/// One `mountinfo` line for a dacru mount standing at `at`, the way the
	/// kernel writes one: spaces escaped, filesystem type, then the source
	/// every dacru mount wears.
	fn mount_line(at: &Path) -> String {
		format!(
			"41 36 0:44 / {} rw,nosuid,nodev,relatime shared:1 - fuse dacru rw,user_id=1000",
			at.to_string_lossy().replace(' ', "\\040")
		)
	}

	/// The marker a mount leaves in the data dir it was started from —
	/// [`crate::paths::mountpoint`]'s one line, written once the kernel has
	/// the mount.
	fn leave_marker(data: &Path, at: &Path) {
		fs::write(
			crate::paths::mountpoint(data),
			at.to_string_lossy().as_bytes(),
		)
		.unwrap();
	}

	/// The kernel's table can't say whose mount is whose — two dacru data
	/// dirs on one box write the same source into it, and the rule that
	/// scanned for the first of them answered somebody else's mount for
	/// whichever data dir asked. The marker the mount leaves in *its own*
	/// data dir is what attributes one, and only that data dir is asked.
	#[test]
	fn a_mount_is_ours_only_when_our_own_marker_names_it() {
		let t = tmp_dir("attribution");
		let data = t.path().join("data");
		let mine = t.path().join("my tale");
		let theirs = t.path().join("their tale");
		fs::create_dir_all(&data).unwrap();
		for at in [&mine, &theirs] {
			fs::create_dir_all(at.join("hosts")).unwrap();
		}
		// Two dacru mounts live on the box, and the marker names ours: the
		// table's order decides nothing.
		let table = format!("{}\n{}", mount_line(&theirs), mount_line(&mine));
		leave_marker(&data, &mine);
		assert_eq!(own_mount(&table, &data).as_deref(), Some(mine.as_path()));
		// The marker is one line: a second mount of this data dir rewrites
		// it, and the newest claim — not the table's order, and never the
		// older mount still listed — is the answer.
		leave_marker(&data, &theirs);
		assert_eq!(own_mount(&table, &data).as_deref(), Some(theirs.as_path()));
	}

	/// The teardown end of that rule. The marker is one line, so two mounts
	/// of one data dir share it — the newer mount's write is the claim — and
	/// the older mount's exit must not erase it: `mount_here` would answer
	/// `None` while the newer mount stands right there.
	///
	/// The real lines this stands for: the `forget_mount` calls are
	/// `main.rs`'s teardown after `session.run()` (the unconditional
	/// `std::fs::remove_file(paths::mountpoint(data))` before this fix), the
	/// two `mount_line`s are `/proc/self/mountinfo` entries of a live pair of
	/// dacru mounts, and `leave_marker` is the write a mount makes once the
	/// kernel has it. No suite here puts a real FUSE session in the loop, so
	/// a teardown is the call, not a process.
	#[test]
	fn an_older_mounts_teardown_cannot_erase_the_newer_mounts_claim() {
		let t = tmp_dir("teardown");
		let data = t.path().join("data");
		let older = t.path().join("older tale");
		let newer = t.path().join("newer tale");
		fs::create_dir_all(&data).unwrap();
		for at in [&older, &newer] {
			fs::create_dir_all(at.join("hosts")).unwrap();
		}
		let table = format!("{}\n{}", mount_line(&older), mount_line(&newer));
		// The newer mount started last, so its path is what the marker says.
		leave_marker(&data, &newer);

		// The older mount tears down; the newer mount's claim must outlive it
		forget_mount(&data, &older);
		assert_eq!(
			own_mount(&table, &data).as_deref(),
			Some(newer.as_path()),
			"the live newer mount is still what this data dir answers"
		);

		// …and the newer mount's own exit clears the way, because the marker
		// is its own.
		forget_mount(&data, &newer);
		assert_eq!(own_mount(&table, &data), None);
		assert!(
			!crate::paths::mountpoint(&data).exists(),
			"the marker goes when the mount it names is the one leaving"
		);

		// Device and inode, never the spelling: the marker holds the
		// canonical path a mount wrote, `main.rs` hands the route a person
		// typed, and the two are one mountpoint.
		let route = t.path().join("route");
		std::os::unix::fs::symlink(&newer, &route).unwrap();
		leave_marker(&data, &route);
		forget_mount(&data, &newer);
		assert!(
			!crate::paths::mountpoint(&data).exists(),
			"a symlinked route to the one mountpoint is still that mount's own marker"
		);
	}

	/// Asking a data dir with no mount answers none — never the first dacru
	/// mount the kernel happens to list. That is the live lane beside this
	/// suite: its mount is not this data dir's mount, and a window must not
	/// point at it.
	#[test]
	fn a_foreign_mount_is_never_this_data_dirs_answer() {
		let t = tmp_dir("foreign");
		let data = t.path().join("data");
		let foreign = t.path().join("tale");
		fs::create_dir_all(&data).unwrap();
		fs::create_dir_all(foreign.join("hosts")).unwrap();
		let table = mount_line(&foreign);

		// No marker at all: this data dir has no mount to point a window at.
		assert_eq!(own_mount(&table, &data), None);
		// A marker left by a crash names a plain folder: the live foreign
		// mount must not fill in for it.
		let stale = t.path().join("stale");
		fs::create_dir_all(stale.join("hosts")).unwrap();
		leave_marker(&data, &stale);
		assert_eq!(own_mount(&table, &data), None);
		// A marker naming a dacru mount with no room behind it is no window
		// either — the half-torn mount answers `ENOTCONN` where `hosts/`
		// should be.
		let torn = t.path().join("torn");
		fs::create_dir_all(&torn).unwrap();
		leave_marker(&data, &torn);
		assert_eq!(own_mount(&mount_line(&torn), &data), None);
	}

	#[test]
	fn a_crashed_mount_is_nowhere_to_point_a_window() {
		let t = tmp_dir("here");
		let data = t.path().join("data");
		let stale = t.path().join("tale");
		fs::create_dir_all(&data).unwrap();
		// Everything the old check looked at: the marker, and a `hosts/`
		// under it. Nothing is mounted there, and that is the whole point —
		// a window pointed here would point at somebody's plain folder.
		// This one reads the box's real table, so it is also what fails
		// when a live dacru mount somewhere else on the machine is allowed
		// to answer for a data dir it was never started from.
		fs::create_dir_all(stale.join("hosts")).unwrap();
		leave_marker(&data, &stale);
		assert_eq!(mount_here(&data), None, "the marker alone proves nothing");
	}

	#[test]
	fn mountinfo_octal_escapes_come_back_as_characters() {
		assert_eq!(unescape("/home/a\\040b"), "/home/a b");
		assert_eq!(unescape("/x\\011y\\012z\\134w"), "/x\ty\nz\\w");
		assert_eq!(unescape("/plain/path"), "/plain/path");
		// A lone backslash is left exactly as it stood
		assert_eq!(unescape("/odd\\x"), "/odd\\x");
	}

	/// R6: the wall used to be the exact folder and nothing else, so every
	/// verb but `adopt` accepted a folder *inside* the mount.
	#[test]
	fn a_wall_stands_over_everything_under_it() {
		let t = tmp_dir("within");
		let home = t.path().join("home");
		let data = home.join(".local/share/dacru");
		let mount = home.join("tale");
		fs::create_dir_all(data.join("trash/Photos_1")).unwrap();
		fs::create_dir_all(mount.join("hosts/anna/Photos")).unwrap();
		fs::create_dir_all(home.join("Photos")).unwrap();
		let house = House::new(&data, std::slice::from_ref(&mount));

		// At the wall, as before
		assert_eq!(house.wall_or_within(&mount).unwrap().which, Which::Mount);
		assert_eq!(house.wall_or_within(&data).unwrap().which, Which::Data);
		// Under it — the case that used to be accepted
		assert_eq!(
			house
				.wall_or_within(&mount.join("hosts/anna/Photos"))
				.unwrap()
				.which,
			Which::Mount
		);
		assert_eq!(
			house
				.wall_or_within(&data.join("trash/Photos_1"))
				.unwrap()
				.which,
			Which::Data
		);
		// Beside it, and above it, are still nobody's business but yours
		assert!(house.wall_or_within(&home.join("Photos")).is_none());
		assert!(
			house.wall_or_within(&home).is_none(),
			"a home that *holds* the house still adopts and ingests"
		);
		// A house with no walls costs nothing and refuses nothing
		let empty = House::new(Path::new("/nonexistent/dacru"), &[]);
		assert!(empty.wall_or_within(&mount).is_none());
	}

	/// D9/C2: one preamble, one refusal order — and the root it answers is
	/// canonical, so a symlinked route to a folder is the same folder.
	#[test]
	fn the_preamble_refuses_in_one_order_and_answers_one_spelling() {
		let t = tmp_dir("rooted");
		let home = t.path().join("home");
		let data = home.join(".local/share/dacru");
		let mount = home.join("tale");
		fs::create_dir_all(mount.join("hosts")).unwrap();
		fs::create_dir_all(&data).unwrap();
		fs::create_dir_all(home.join("Photos")).unwrap();
		fs::write(home.join("notes.txt"), b"a file, not a folder").unwrap();
		std::os::unix::fs::symlink(home.join("Photos"), home.join("Pics")).unwrap();
		let house = House::new(&data, std::slice::from_ref(&mount));

		// C2: two spellings, one answer — this is what kept one folder from
		// growing two manifests
		let straight = rooted(&home.join("Photos"), "ingest", &house).unwrap();
		let round_about = rooted(&home.join("Pics"), "ingest", &house).unwrap();
		assert_eq!(straight, round_about);
		assert_eq!(straight, home.join("Photos").canonicalize().unwrap());

		// A path that isn't there names itself in the line
		let why = rooted(&home.join("nope"), "ingest", &house).unwrap_err();
		assert!(
			why.starts_with("Couldn't read ") && why.contains("nope"),
			"{why}"
		);
		// A file is not a folder, and the verb says which verb it is
		let why = rooted(&home.join("notes.txt"), "rehearse", &house).unwrap_err();
		assert!(
			why.ends_with("isn't a folder — rehearse takes a folder."),
			"{why}"
		);
		// The house, at it and under it
		assert!(
			rooted(&mount, "ingest", &house)
				.unwrap_err()
				.contains("is your mount")
		);
		assert!(
			rooted(&mount.join("hosts"), "ingest", &house)
				.unwrap_err()
				.contains("is your mount"),
			"a folder inside the mount is refused as the mount"
		);
	}

	/// P13: one table, and it knows every extension both of the old two did.
	#[test]
	fn one_media_table_answers_for_photos_and_videos() {
		assert_eq!(media_mime("photo.JPG"), Some("image/jpeg"));
		assert_eq!(media_mime("clip.MkV"), Some("video/x-matroska"));
		// The three the takeout lane didn't know, and the mimes they gained
		assert_eq!(media_mime("a.cr3"), Some("image/x-canon-cr3"));
		assert_eq!(media_mime("a.raw"), Some("image/x-panasonic-raw"));
		assert_eq!(media_mime("a.m2ts"), Some("video/mp2t"));
		// Not ours to carry
		assert_eq!(media_mime("notes.txt"), None);
		assert_eq!(media_mime("Makefile"), None);
		assert_eq!(media_mime(".hidden"), None, "all extension is no extension");
		// A whole relative path answers by its last component's extension —
		// the old rehearsal split on the first dot of the path and called
		// `holiday.2019/list` a video
		assert_eq!(media_mime("Photos/2019/lake.jpeg"), Some("image/jpeg"));
		assert_eq!(media_mime("holiday.mp4/README"), None);
		assert!(is_media("a.png") && !is_media("a.pngx"));
		// Every row is lowercase and unique, or the lookup lies
		let mut exts: Vec<&str> = MEDIA.iter().map(|(e, _)| *e).collect();
		let count = exts.len();
		exts.sort_unstable();
		exts.dedup();
		assert_eq!(exts.len(), count, "a duplicated extension");
		assert!(MEDIA.iter().all(|(e, _)| *e == e.to_ascii_lowercase()));
	}
}
