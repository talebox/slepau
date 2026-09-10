//! What git says about a folder — the facts the walk needs to decide
//! whether a repo travels whole or file by file.
//!
//! The ladder's git rung (`docs/anchor.md` §ingest): a repo with commits
//! that the node can keep goes to progra as a bundle of all refs, and its
//! working tree stays home behind one receipt line; without progra, a
//! clone *with an upstream* is receipted (you can clone it again) and one
//! *without* is ingested like any other folder, because it is the one that
//! dies with the laptop. Either way the dirty files ride the regular
//! ingest — uncommitted work is not in anybody's bundle.
//!
//! Two things live here that used to live elsewhere. [`sh`], the fixture
//! incantation, was written to stop the tests keeping their own copy of it
//! and then got copied anyway — one home now (D15). And the porcelain
//! reader no longer loses files: `git status --porcelain` C-quotes any path
//! with a space, a tab or a byte over 0x7f in it, and the old reader
//! `stat`ed the quoted literal, failed, and moved on — so `my notes.txt`
//! in a preserved repo rode neither the bundle nor the ingest, silently
//! (R22). `-z` asks git not to quote at all, and the paths come back as
//! the bytes the filesystem really holds.

use std::{
	ffi::OsStr,
	os::unix::ffi::OsStrExt,
	path::{Path, PathBuf},
	process::{Command, Stdio},
};

/// One uncommitted file, in both spellings the walk needs.
pub struct DirtyFile {
	/// What the receipt says — porcelain's own words, `old -> new` for a
	/// rename, so the line reads the way it always has
	pub what: String,
	/// Where the bytes are, relative to the repo, exactly as the
	/// filesystem spells them (a rename's *new* name)
	pub at: PathBuf,
}

/// The git rule's facts: the upstream (when there is one), where HEAD
/// sits, and what's uncommitted.
pub struct Facts {
	pub remote: Option<String>,
	pub commit: String,
	pub dirty: Vec<DirtyFile>,
}

/// How much of the story to ask for.
pub enum Depth {
	/// The ladder's question only. A repo with no upstream is ingested
	/// raw, so once `git remote` says "none" there is nothing left worth
	/// asking — one process instead of three, per repo, per pass (P7).
	Ladder,
	/// Everything a bundle needs, because the node keeps repos.
	Whole,
}

/// The git rule's probe. `None` means "walk it like a folder": no `git`
/// binary, no commits, or — at [`Depth::Ladder`] — no upstream either, in
/// which case the answer was reachable in one call.
pub fn probe(dir: &Path, depth: Depth) -> Option<Facts> {
	// Cheapest first: a config read, and for most of a developer's home the
	// answer ends the probe.
	let remote = run(dir, &["remote"]).and_then(|remotes| {
		let name = remotes
			.lines()
			.find(|l| *l == "origin")
			.or_else(|| remotes.lines().next())?
			.to_owned();
		run(dir, &["remote", "get-url", &name])
	});
	if remote.is_none() && matches!(depth, Depth::Ladder) {
		return None;
	}
	let commit = run(dir, &["rev-parse", "HEAD"])?;
	let dirty = dirty_of(&raw(dir, &["status", "--porcelain", "-z"])?);
	Some(Facts {
		remote,
		commit,
		dirty,
	})
}

/// `git status --porcelain -z`, parsed: entries are NUL-terminated
/// `XY <path>`, and a rename or copy is followed by its origin as a
/// field of its own (destination first — verified against git).
fn dirty_of(out: &[u8]) -> Vec<DirtyFile> {
	let mut fields = out.split(|b| *b == 0).filter(|f| !f.is_empty());
	let mut dirty = Vec::new();
	while let Some(entry) = fields.next() {
		// "XY p" is the shortest thing that can be an entry
		if entry.len() < 4 {
			continue;
		}
		let (xy, path) = (&entry[..2], &entry[3..]);
		let moved = xy.iter().any(|c| *c == b'R' || *c == b'C');
		let origin = if moved { fields.next() } else { None };
		let name = String::from_utf8_lossy(path);
		dirty.push(DirtyFile {
			what: match origin {
				Some(from) => format!("{} -> {name}", String::from_utf8_lossy(from)),
				None => name.into_owned(),
			},
			at: PathBuf::from(OsStr::from_bytes(path)),
		});
	}
	dirty
}

/// One git call, never interactive; `None` on any failure. Trims the tail
/// only — porcelain lines carry meaning in column one.
pub fn run(dir: &Path, args: &[&str]) -> Option<String> {
	let out = raw(dir, args)?;
	Some(String::from_utf8_lossy(&out).trim_end().to_owned())
}

/// [`run`], with the bytes as git wrote them — for `-z` output, where a
/// path is not necessarily UTF-8 and a NUL is a delimiter, not whitespace.
pub fn raw(dir: &Path, args: &[&str]) -> Option<Vec<u8>> {
	let out = Command::new("git")
		.arg("--no-pager")
		.arg("-C")
		.arg(dir)
		.args(args)
		.env("GIT_TERMINAL_PROMPT", "0")
		.stdin(Stdio::null())
		.output()
		.ok()?;
	out.status.success().then_some(out.stdout)
}

/// A git call the fixtures make — asserts success. Lives here so no test
/// module keeps its own copy of the incantation (which is exactly what
/// happened the last time it lived in `ingest`).
#[cfg(test)]
pub(crate) fn sh(dir: &Path, args: &[&str]) -> String {
	let out = Command::new("git")
		.arg("-C")
		.arg(dir)
		.args([
			"-c",
			"user.name=dacru",
			"-c",
			"user.email=dacru@test",
			"-c",
			"commit.gpgsign=false",
			"-c",
			"init.defaultBranch=main",
		])
		.args(args)
		.stdin(Stdio::null())
		.output()
		.unwrap();
	assert!(
		out.status.success(),
		"git {args:?} failed: {}",
		String::from_utf8_lossy(&out.stderr)
	);
	String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

#[cfg(test)]
mod tests {
	use std::fs;

	use common::test_env::TmpDir;

	use super::*;

	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("dacru_git", test) }

	/// The parse, without a git in the loop: the shapes git really writes
	/// (verified against `git status --porcelain -z`).
	#[test]
	fn the_porcelain_reader_keeps_every_path_whole() {
		let out =
			b"R  new.txt\0old.txt\0?? spa ce.txt\0 M tab\there.txt\0?? caf\xc3\xa9.txt\0";
		let dirty = dirty_of(out);
		let said: Vec<&str> = dirty.iter().map(|d| d.what.as_str()).collect();
		assert_eq!(said, [
			"old.txt -> new.txt",
			"spa ce.txt",
			"tab\there.txt",
			"café.txt"
		]);
		// The stat target is the *new* name of a rename — where the bytes are
		assert_eq!(dirty[0].at, Path::new("new.txt"));
		assert_eq!(dirty[1].at, Path::new("spa ce.txt"));
		assert_eq!(dirty[3].at, Path::new("café.txt"));
		// Nothing at all is nothing, and a short field is not an entry
		assert!(dirty_of(b"").is_empty());
		assert!(dirty_of(b"\0\0").is_empty());
		assert!(dirty_of(b"?? \0").is_empty());
	}

	/// R22, end to end against a real git: a dirty file whose name
	/// porcelain would quote comes back as a path that `stat` finds.
	#[test]
	fn a_quoted_name_still_names_a_file_that_exists() {
		let t = tmp_dir("quoted");
		let repo = t.path().join("repo");
		fs::create_dir_all(&repo).unwrap();
		sh(&repo, &["init", "-q"]);
		fs::write(repo.join("kept.txt"), b"one").unwrap();
		sh(&repo, &["add", "."]);
		sh(&repo, &["commit", "-q", "-m", "one"]);
		// Every shape the old reader lost: a space, a tab, and non-ASCII
		for name in ["my notes.txt", "tab\there.txt", "café.txt", "plain.txt"] {
			fs::write(repo.join(name), b"new work").unwrap();
		}
		sh(&repo, &[
			"remote",
			"add",
			"origin",
			"https://example.com/r.git",
		]);

		let facts = probe(&repo, Depth::Whole).expect("a repo with a commit");
		assert_eq!(facts.remote.as_deref(), Some("https://example.com/r.git"));
		assert_eq!(facts.dirty.len(), 4, "every dirty file, quoted or not");
		for d in &facts.dirty {
			let md = repo.join(&d.at).symlink_metadata();
			assert!(md.is_ok(), "{:?} doesn't stat: {md:?}", d.at);
			assert_eq!(md.unwrap().len(), 8, "{:?}", d.at);
		}
	}

	/// P7's intent: a local clone with no upstream is walked raw, and that
	/// answer costs one process, not three. Behavior is unchanged — the
	/// early-out only skips questions nobody was going to read.
	#[test]
	fn a_clone_with_no_upstream_answers_at_the_first_rung() {
		let t = tmp_dir("ladder");
		let repo = t.path().join("local");
		fs::create_dir_all(&repo).unwrap();
		sh(&repo, &["init", "-q"]);
		fs::write(repo.join("notes.txt"), b"only here").unwrap();
		sh(&repo, &["add", "."]);
		sh(&repo, &["commit", "-q", "-m", "one"]);

		assert!(
			probe(&repo, Depth::Ladder).is_none(),
			"no upstream, no receipt line — the ladder walks it"
		);
		// The same repo, asked the whole story because the node keeps repos
		let facts = probe(&repo, Depth::Whole).expect("commits are there");
		assert_eq!(facts.remote, None);
		assert_eq!(facts.commit.len(), 40);
		assert!(facts.dirty.is_empty());

		// A folder that isn't a repo has nothing to say either way
		let plain = t.path().join("plain");
		fs::create_dir_all(&plain).unwrap();
		assert!(probe(&plain, Depth::Whole).is_none());
		assert!(run(&plain, &["rev-parse", "HEAD"]).is_none());
	}

	/// A fresh `git init` with an upstream but no commits is not a repo a
	/// bundle could carry — it is ingested like a folder.
	#[test]
	fn a_repo_with_no_commits_is_just_a_folder() {
		let t = tmp_dir("empty");
		let repo = t.path().join("fresh");
		fs::create_dir_all(&repo).unwrap();
		sh(&repo, &["init", "-q"]);
		sh(&repo, &[
			"remote",
			"add",
			"origin",
			"https://example.com/r.git",
		]);
		fs::write(repo.join("draft.md"), b"nothing committed").unwrap();
		assert!(probe(&repo, Depth::Whole).is_none());
		assert!(probe(&repo, Depth::Ladder).is_none());
	}
}
