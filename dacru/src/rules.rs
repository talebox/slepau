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

/// A named-reproducible directory: a suffix of relative-path components,
/// optionally gated on a file sitting beside or inside the directory.
/// `pattern` is the receipt's rule id; `category` groups the rehearsal
/// summary.
pub(crate) struct Rule {
	pub(crate) pattern: &'static str,
	/// Only when this sits *beside* the directory
	pub(crate) sibling: Option<&'static str>,
	/// Only when this sits *inside* the directory
	pub(crate) within: Option<&'static str>,
	pub(crate) category: &'static str,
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
pub(crate) const RULES: &[Rule] = &[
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
];

/// Does this directory match a rule? Suffix components must match, then
/// both gates — the answer names the rule for the receipt and the
/// category for the rehearsal.
pub(crate) fn matching(root: &Path, dir: &Path) -> Option<&'static Rule> {
	let rel = dir.strip_prefix(root).ok()?;
	let comps: Vec<&str> = rel.iter().filter_map(|c| c.to_str()).collect();
	RULES.iter().find(|r| {
		let pat: Vec<&str> = r.pattern.split('/').collect();
		comps.len() >= pat.len()
			&& comps[comps.len() - pat.len()..] == pat[..]
			&& r
				.sibling
				.is_none_or(|s| dir.parent().is_some_and(|p| p.join(s).exists()))
			&& r.within.is_none_or(|m| dir.join(m).exists())
	})
}

// ── the house ──────────────────────────────────────────────────────────

/// Which wall — the receipt's word for it, and the voice's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Which {
	/// A live mount: the box's own render of what it already holds
	Mount,
	/// The data dir: token, journal, outbox, the adoption trash
	Data,
}

impl Which {
	/// What the receipt calls it.
	pub(crate) fn word(self) -> &'static str {
		match self {
			Which::Mount => "mount",
			Which::Data => "data",
		}
	}

	/// The line the rehearsal says: it walked around this, on purpose.
	/// Here rather than on [`Wall`] because the rehearsal reads its walls
	/// back off the receipt, where only the kind and the path survive.
	pub(crate) fn passing(self, at: &Path) -> String {
		match self {
			Which::Mount => format!("Walking around your mount at {}.", at.display()),
			Which::Data => format!("Walking around dacru's own folder at {}.", at.display()),
		}
	}
}

/// One of dacru's walls, and where it stands. Matched by device and
/// inode, never by name: a relative path, a symlinked route or a second
/// name for the same directory all have to hit the same wall.
pub(crate) struct Wall {
	pub(crate) which: Which,
	pub(crate) at: PathBuf,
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
	pub(crate) fn itself(&self) -> String {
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
	pub(crate) fn holding(&self) -> String {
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
pub(crate) struct House {
	walls: Vec<Wall>,
}

impl House {
	/// The walls a verb run from this data dir has to walk around: every
	/// live mount, and the data dir itself.
	pub(crate) fn here(data: &Path) -> House { House::new(data, &live_mounts(data)) }

	/// The same, with the mounts handed in — what `adopt` uses (it has
	/// already found the mount it is about to point a window into) and what
	/// the tests use (a mount is an ordinary folder to them).
	pub(crate) fn new(data: &Path, mounts: &[PathBuf]) -> House {
		let mut walls: Vec<Wall> = mounts
			.iter()
			.filter_map(|at| Wall::of(Which::Mount, at))
			.collect();
		walls.extend(Wall::of(Which::Data, data));
		House { walls }
	}

	/// Is this directory a wall? One `stat`, and only when there is
	/// something to compare against — a walk with no house pays nothing.
	pub(crate) fn wall(&self, dir: &Path) -> Option<&Wall> {
		if self.walls.is_empty() {
			return None;
		}
		let md = fs::metadata(dir).ok()?;
		self
			.walls
			.iter()
			.find(|w| w.dev == md.dev() && w.ino == md.ino())
	}

	/// The walls standing inside `root` — the reason adopting `~` would
	/// rename the trash into itself.
	pub(crate) fn inside(&self, root: &Path) -> Vec<&Wall> {
		let root = root.canonicalize().unwrap_or_else(|_| root.to_owned());
		self
			.walls
			.iter()
			.filter(|w| w.at != root && w.at.starts_with(&root))
			.collect()
	}
}

/// Where your mount is standing, if one is — the one answer to that
/// question, for everybody who needs it. `adopt` points a window here,
/// `status` says it out loud, and the walls above are built from the same
/// [`live_mounts`], so no two verbs can disagree about whether a mount is
/// up.
///
/// A room has to be open, not just a name in a table: `hosts/` under it
/// is the cheap tell, and it is also what makes a mount the kernel forgot
/// to tear down (`ENOTCONN` on every stat) answer honestly — no.
pub fn mount_here(data: &Path) -> Option<PathBuf> {
	live_mounts(data)
		.into_iter()
		.find(|at| at.join(crate::hosts::HOSTS_NAME).is_dir())
}

/// Where dacru is mounted right now. The kernel's own table first — it
/// forgets an unmount by itself, and it sees mounts this data dir never
/// wrote down — then the marker a running mount leaves, honored only
/// while that spot really is a mount, so a marker left behind by a crash
/// can never turn somebody's folder into a wall.
fn live_mounts(data: &Path) -> Vec<PathBuf> {
	let table = fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
	let marker = fs::read_to_string(data.join("mountpoint"))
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
			".local/share/keyrings",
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
			".local/share/keyrings",
		] {
			assert_eq!(cat(&root, rel), None, "{rel} must be kept");
		}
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
		];
		for r in RULES {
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
		let house = House::new(&data, &[mount.clone()]);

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
		fs::write(data.join("mountpoint"), stale.to_string_lossy().as_bytes()).unwrap();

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

	#[test]
	fn a_crashed_mount_is_nowhere_to_point_a_window() {
		let t = tmp_dir("here");
		let data = t.path().join("data");
		let stale = t.path().join("tale");
		fs::create_dir_all(&data).unwrap();
		// Everything the old check looked at: the marker, and a `hosts/`
		// under it. Nothing is mounted there, and that is the whole point —
		// a window pointed here would point at somebody's plain folder.
		fs::create_dir_all(stale.join("hosts")).unwrap();
		fs::write(data.join("mountpoint"), stale.to_string_lossy().as_bytes()).unwrap();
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
}
