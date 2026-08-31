//! The skip ladder's named rules — the one list, as data.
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

use std::path::Path;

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

#[cfg(test)]
mod tests {
	use std::{fs, path::PathBuf};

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
}
