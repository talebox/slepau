//! `dacru ingest <dir>` — the local half: the ladder over the walk, then
//! hash, manifest, receipt.
//!
//! Everything here is deterministic, zero AI (`docs/anchor.md` §ingest):
//!
//! 1. **Walk + hash** — [`crate::walk`] finds the files, [`crate::hashing`]
//!    hashes them: full blake3, streamed, parallel, disk-bound.
//! 2. **The ladder, locally** — named-reproducible directories
//!    (`node_modules`, caches, venvs — [`crate::rules`]) are skipped with a
//!    receipt line each; a git repo with commits takes the native path when
//!    the node keeps repos: a bundle of all refs goes to progra and the
//!    receipt's `git` line gains `preserved=<repo-id>` (the seam grew a
//!    field, not a shape). Dirty files ride the regular ingest — they're not
//!    in the bundle — and they go through the secrets ladder on their way,
//!    which they did not use to (R2). Without progra (it's optional) today's
//!    behavior holds: a clone *with a remote* is receipted (`remote +
//!    commit + dirty`) and its bytes stay home; a repo with no remote is
//!    ingested like anything else.
//! 3. **The own-house rule** — the walk never enters dacru's own footprint
//!    ([`crate::rules::House`]): the live mountpoint, and the data dir with
//!    the token, the journal and the adoption trash in it. Each one gets a
//!    receipt line of its own, because a hole nobody wrote down is the
//!    thing this file exists to prevent — and a folder *inside* one of them
//!    is refused outright, not walked (R6).
//! 4. **The receipt** — every byte we decided not to carry, accounted for,
//!    written whole ([`crate::receipt`]).
//!
//! The output is a manifest ([`crate::manifest`]) the wire half feeds the
//! have-protocol. A re-run is cheap: unchanged `(size, mtime)` reuses the
//! recorded hash, which is also the resume story — content addressing makes
//! the wire idempotent, so resuming is just running again. No HTTP here, on
//! purpose.
//!
//! This file is the verb, not the machinery: the walk, the hashes, the
//! manifest, the receipt and what git says all live beside it now.

use std::{
	fs,
	io::{self, BufRead, IsTerminal, Write},
	path::{Path, PathBuf},
};

use client::secret::TokenStore;

use crate::{
	fmt,
	git::Facts as GitFacts,
	hashing::{self, FileMeta, Prev},
	manifest::{self, Row},
	paths,
	receipt::{Line, Receipt},
	rules, session,
	walk::{self, Found, Ground, Rode, Sight, Sizes, Step},
};

/// A symlink the walk found — the mirror keeps its name (the tree entry),
/// the receipt keeps its target. Never followed, no bytes carried.
pub(crate) struct LinkMeta {
	pub(crate) rel: String,
	pub(crate) mtime: u64,
}

/// What one walk collected. The [`Sight`] that fills it is [`Ladder`].
#[derive(Default)]
pub(crate) struct Walked {
	pub(crate) files: Vec<FileMeta>,
	pub(crate) links: Vec<LinkMeta>,
	pub(crate) receipts: Vec<Line>,
	pub(crate) skipped_bytes: u64,
	/// The secrets' share of `skipped_bytes` — left home for what it is,
	/// so the summaries never call it rebuildable
	pub(crate) secret_bytes: u64,
}

/// What one run did — the numbers the tests and the final lines both read
pub struct Outcome {
	pub files: usize,
	pub bytes: u64,
	pub hashed: usize,
	pub reused: usize,
	pub skipped_bytes: u64,
	/// The secrets' share of `skipped_bytes`
	pub secret_bytes: u64,
	pub manifest: PathBuf,
	pub receipt: PathBuf,
	/// The rows the manifest now holds, so nobody has to read the file back
	/// to find out — `watch` used to parse it four times in one pass (P7).
	pub rows: Vec<Row>,
	/// A name for exactly this manifest — `watch`'s "the node took it up to
	/// here" mark ([`manifest::fingerprint`]).
	pub fingerprint: String,
	/// Paths the previous manifest had and this one doesn't. Empty on a
	/// first run, because there is nothing to have been deleted from.
	pub gone: Vec<String>,
}

/// What handles a repo the walk found — hands it off whole, answering the
/// progra repo id that now holds it, or `None` to leave it to the ladder's
/// old rungs. A closure so the tests can fake a node without a wire.
pub(crate) type Preserve<'a> = &'a dyn Fn(&Path, &GitFacts) -> Option<String>;

/// `dacru ingest`'s two identity flags (`docs/dacru.md`): what to call this
/// machine, and which tree to claim. Both default to "the hostname, and
/// nothing to adopt" — the road that has always existed.
#[derive(Default, Clone)]
pub struct Options {
	/// `--as <name>`: present this nice name instead of the hostname.
	pub as_name: Option<String>,
	/// `--adopt <name>`: claim the tree already filed under that nice name.
	pub adopt: Option<String>,
}

/// The `dacru ingest` subcommand: a root this data dir has never
/// ingested (no receipt yet — the cheapest tell) gets the first-ingest
/// ceremony — the rehearsal summary, then one prompt. `--yes` skips it;
/// repeat runs never see it. The ceremony asks a *human*: piped stdin
/// (scripts, tests) walks straight in, same as `--yes`.
pub fn run_cmd(data: &Path, dir: &Path, yes: bool, opts: &Options) -> i32 {
	let mut ground = Ground::here(data);
	// One preamble, one refusal order — pointed at a wall, or at a file, or
	// at nothing, before the ceremony gets a word in
	let root = match rules::rooted(dir, "ingest", ground.house()) {
		Ok(root) => root,
		Err(why) => {
			eprintln!("{why}");
			return 1;
		},
	};
	if !yes && io::stdin().is_terminal() && first_run(data, &root) {
		match crate::rehearse::summary(data, &root, true, &mut ground) {
			Ok(s) => print!("{s}"),
			Err(err) => {
				eprintln!("Couldn't read {}: {err}", dir.display());
				return 1;
			},
		}
		print!("Type 'yes' to start: ");
		io::stdout().flush().ok();
		let answer = io::stdin().lock().lines().next();
		if !matches!(&answer, Some(Ok(v)) if v.trim() == "yes") {
			println!("Left alone — `dacru rehearse` anytime to see the plan again.");
			return 0;
		}
	}
	run_rooted(data, &root, &mut ground, opts)
}

/// Has this data dir ever finished a walk of this root? The receipt is
/// written every run, so its absence is the first-time tell — which is
/// also why it has to land whole or not at all (R8).
pub(crate) fn first_run(data: &Path, root: &Path) -> bool {
	!paths::ingest_receipt(data, &manifest::out_key(root)).exists()
}

/// The ingest pipeline entry: the local half, then — signed in —
/// the send (`crate::send`). One line per phase.
pub fn run(data: &Path, dir: &Path, opts: &Options) -> i32 {
	let mut ground = Ground::here(data);
	match rules::rooted(dir, "ingest", ground.house()) {
		Ok(root) => run_rooted(data, &root, &mut ground, opts),
		Err(why) => {
			eprintln!("{why}");
			1
		},
	}
}

/// [`run`], past the preamble — the root is canonical and is not a wall.
fn run_rooted(data: &Path, root: &Path, ground: &mut Ground, opts: &Options) -> i32 {
	let out_dir = paths::ingest_dir(data, &manifest::out_key(root));
	let token = client::secret::FileToken::new(session::token_path(data)).get();
	// This install's identity, minted once in the data dir (`crate::machine`):
	// the tree is keyed by it, and the hostname only names it. `--as` names
	// it differently; `--adopt` claims a tree this box already holds.
	let machine = match crate::machine::identity(
		data,
		opts.as_name.as_deref(),
		opts.adopt.as_deref(),
	) {
		Ok(machine) => machine,
		Err(why) => {
			eprintln!("{why}");
			return 1;
		},
	};
	// The git rule's native path: signed in, whole repos go to progra as
	// bundles during the walk. Without a token (or without progra) the
	// ladder's old rungs answer instead — never a failed ingest.
	let shelf = token
		.as_ref()
		.map(|t| crate::send::RepoShelf::new(crate::door_url(data), t.clone()));
	let preserve_fn = shelf
		.as_ref()
		.map(|s| move |dir: &Path, facts: &GitFacts| s.preserve(dir, facts));
	let preserve: Option<Preserve> = preserve_fn
		.as_ref()
		.map(|f| f as &dyn Fn(&Path, &GitFacts) -> Option<String>);
	match ingest(root, &out_dir, true, preserve, ground) {
		Ok(o) => {
			match o.reused {
				0 => println!(
					"Read {} files, {}.",
					fmt::count(o.files),
					fmt::bytes(o.bytes)
				),
				n => println!(
					"Read {} files, {} — {} new, {} unchanged since last time.",
					fmt::count(o.files),
					fmt::bytes(o.bytes),
					fmt::count(o.hashed),
					fmt::count(n)
				),
			}
			if o.skipped_bytes > o.secret_bytes {
				println!(
					"Skipped {} you can rebuild (see {}).",
					fmt::bytes(o.skipped_bytes - o.secret_bytes),
					o.receipt.display()
				);
			}
			if o.secret_bytes > 0 {
				println!("Your secrets stayed home ({}).", fmt::bytes(o.secret_bytes));
			}
			if let Some(shelf) = &shelf
				&& shelf.kept() > 0
			{
				println!("Kept {} repos safe on your node.", fmt::count(shelf.kept()));
			}
			match token {
				Some(token) => crate::send::run(data, root, &o, &token, &machine),
				None => {
					println!("Saved to {}.", o.manifest.display());
					println!("{}", fmt::sign_in_line());
					println!("Run this again once you are, and it'll send.");
					0
				},
			}
		},
		Err(err) => {
			eprintln!("Couldn't finish: {err}");
			1
		},
	}
}

/// The local pipeline with the git rule's native path wired in when
/// signed in — what [`run`], adopt's verify and the watcher's rescan all
/// share. Quiet when `progress` is off.
pub(crate) fn run_local(data: &Path, root: &Path, progress: bool) -> io::Result<Outcome> {
	let out_dir = paths::ingest_dir(data, &manifest::out_key(root));
	let token = client::secret::FileToken::new(session::token_path(data)).get();
	let shelf = token
		.as_ref()
		.map(|t| crate::send::RepoShelf::new(crate::door_url(data), t.clone()));
	let preserve_fn = shelf
		.as_ref()
		.map(|s| move |dir: &Path, facts: &GitFacts| s.preserve(dir, facts));
	let preserve: Option<Preserve> = preserve_fn
		.as_ref()
		.map(|f| f as &dyn Fn(&Path, &GitFacts) -> Option<String>);
	ingest(root, &out_dir, progress, preserve, &mut Ground::here(data))
}

/// The whole local pipeline: walk, ladder, hash, manifest, receipt.
/// `progress` prints the one status line a human wants while it runs;
/// `preserve` is the git rule's native path, when there is one; `ground`
/// is dacru's own footprint (which the walk goes around) plus what it
/// already knows about the folders it skips.
pub(crate) fn ingest(
	root: &Path,
	out_dir: &Path,
	progress: bool,
	preserve: Option<Preserve>,
	ground: &mut Ground,
) -> io::Result<Outcome> {
	let mut walked = ladder(root, ground, preserve)?;
	if progress {
		println!("Reading {} files...", fmt::count(walked.files.len()));
	}
	fs::create_dir_all(out_dir)?;
	let manifest_at = out_dir.join("manifest.jsonl");
	let receipt_at = out_dir.join("receipt.txt");
	// One read of the previous manifest, and one policy: a line we can't
	// parse is a file we hash again, counted (D6)
	let (was, garbled) = manifest::last(&manifest_at);
	if garbled > 0 {
		log::warn!(
			"{} lines of {} wouldn't parse — those files were hashed again",
			garbled,
			manifest_at.display()
		);
		walked.receipts.push(Line::Garbled { lines: garbled });
	}
	let (hashed, reused) = hash_all(&mut walked, &hashing::prev_of(&was));
	let rows = rows_of(&walked);
	// A pass over a quiet folder writes the same bytes it wrote last time,
	// and `watch` makes one of those every minute forever — so "identical"
	// means "leave the file alone", mtime and all (P7). The fingerprint is
	// the comparison, because comparing rows *is* the fingerprint.
	let mark = manifest::fingerprint(&rows);
	if garbled > 0 || !manifest_at.exists() || mark != manifest::fingerprint(&was) {
		manifest::write(&manifest_at, &rows)?;
	}
	let mut paper = Receipt::new(
		"ingest",
		root,
		"every byte left behind, and why — fields are tab-separated",
	);
	paper.walked(&walked.receipts);
	paper.write_full(&receipt_at, walked.skipped_bytes)?;
	Ok(Outcome {
		files: walked.files.len(),
		bytes: walked.files.iter().map(|f| f.size).sum(),
		hashed,
		reused,
		skipped_bytes: walked.skipped_bytes,
		secret_bytes: walked.secret_bytes,
		manifest: manifest_at,
		receipt: receipt_at,
		gone: gone(&was, &rows),
		fingerprint: mark,
		rows,
	})
}

/// The walk with the ingest's ladder on it — what the pipeline, the
/// rehearsal and every watch pass share.
pub(crate) fn ladder(
	root: &Path,
	ground: &mut Ground,
	preserve: Option<Preserve>,
) -> io::Result<Walked> {
	let mut eye = Ladder {
		preserve,
		out: Walked::default(),
		repo_line: None,
	};
	walk::walk(root, ground, &mut eye)?;
	Ok(eye.out)
}

/// What the walk kept, as the manifest's rows: the files, then the links.
pub(crate) fn rows_of(walked: &Walked) -> Vec<Row> {
	let mut rows: Vec<Row> = walked
		.files
		.iter()
		.map(|f| Row {
			path: f.rel.clone(),
			kind: "file".into(),
			size: f.size,
			mtime: f.mtime,
			blake3: Some(f.hash.clone().expect("every kept file was hashed")),
		})
		.collect();
	rows.extend(walked.links.iter().map(|l| Row {
		path: l.rel.clone(),
		kind: "symlink".into(),
		size: 0,
		mtime: l.mtime,
		blake3: None,
	}));
	rows
}

/// Paths the last manifest had and this one doesn't. A first manifest has
/// nothing to have been deleted from, so it reports nothing.
fn gone(was: &[Row], now: &[Row]) -> Vec<String> {
	if was.is_empty() {
		return Vec::new();
	}
	let here: std::collections::HashSet<&str> =
		now.iter().map(|r| r.path.as_str()).collect();
	let mut left: Vec<String> = was
		.iter()
		.map(|r| r.path.as_str())
		.filter(|p| !here.contains(p))
		.map(String::from)
		.collect();
	left.sort();
	left.dedup();
	left
}

/// The hash pass, with what it lost folded into the receipts. The counts
/// are `(hashed, reused)`.
pub(crate) fn hash_all(walked: &mut Walked, prev: &Prev) -> (usize, usize) {
	let tally = hashing::hash_all(&mut walked.files, prev);
	for lost in tally.lost {
		walked.skipped_bytes += lost.bytes;
		walked.receipts.push(Line::Unreadable {
			rel: lost.rel,
			bytes: lost.bytes,
			why: lost.why,
		});
	}
	(tally.hashed, tally.reused)
}

/// The ingest's eye: the skip ladder's policy over a [`Walked`].
struct Ladder<'a> {
	preserve: Option<Preserve<'a>>,
	out: Walked,
	/// Where the [`Line::Git`] of the repo the walk is currently going
	/// around sits, so [`Sight::rode`] can take the riders' bytes back out
	/// of it. Not "the last line": the secrets ladder can put a line of its
	/// own in between.
	repo_line: Option<usize>,
}

impl Sight for Ladder<'_> {
	/// The git rung. A bundle needs the whole story; without one, the
	/// question is only "is there an upstream", and that answer costs one
	/// process instead of three for every local clone in a home (P7).
	fn about(&mut self, at: &Found, sizes: &mut Sizes) -> Step {
		if at.abs.join(".git").symlink_metadata().is_err() {
			return Step::In;
		}
		let depth = match self.preserve {
			Some(_) => crate::git::Depth::Whole,
			None => crate::git::Depth::Ladder,
		};
		let Some(facts) = crate::git::probe(at.abs, depth) else {
			return Step::In;
		};
		// The native path first: a bundle on the node preserves the whole
		// history — remote or not, and the clone with no remote is the one
		// that dies with the laptop. Preserved or receipted-with-a-remote,
		// the tree stays home; otherwise walk it and ingest it raw.
		let preserved = self.preserve.and_then(|p| p(at.abs, &facts));
		if preserved.is_none() && facts.remote.is_none() {
			return Step::In;
		}
		let (bytes, files) = sizes.of(at.abs);
		// Dirty files aren't in the bundle — they ride the regular ingest,
		// so uncommitted work doesn't die with the laptop. A rename's status
		// names both ends; the bytes live at the new one.
		let riders: Vec<PathBuf> = match preserved.is_some() {
			true => facts.dirty.iter().map(|d| d.at.clone()).collect(),
			false => Vec::new(),
		};
		self.out.skipped_bytes += bytes;
		self.repo_line = Some(self.out.receipts.len());
		self.out.receipts.push(Line::Git {
			rel: at.rel.to_owned(),
			bytes,
			files,
			remote: facts.remote.unwrap_or_default(),
			commit: facts.commit,
			dirty: facts.dirty.iter().map(|d| d.what.clone()).collect(),
			preserved,
		});
		match riders.is_empty() {
			true => Step::Over,
			false => Step::OverExcept(riders),
		}
	}

	/// What rode out of a preserved repo is not left behind — the repo's
	/// own line and the skipped total both come down by exactly that much.
	fn rode(&mut self, _at: &Found, rode: &Rode) {
		self.out.skipped_bytes = self.out.skipped_bytes.saturating_sub(rode.bytes);
		let Some(at) = self.repo_line.take() else {
			return;
		};
		if let Some(Line::Git { bytes, files, .. }) = self.out.receipts.get_mut(at) {
			*bytes = bytes.saturating_sub(rode.bytes);
			*files = files.saturating_sub(rode.files);
		}
	}

	fn file(&mut self, at: &Found, md: &fs::Metadata) {
		self.out.files.push(FileMeta {
			rel: at.rel.to_owned(),
			abs: at.abs.to_owned(),
			size: md.len(),
			mtime: hashing::mtime_ns(md),
			hash: None,
		});
	}

	/// The mirror is faithful: the link's name rides the manifest as a
	/// `symlink` tree entry; its target stays in the receipt.
	fn link(&mut self, at: &Found, target: &str, mtime: u64) {
		self.out.links.push(LinkMeta {
			rel: at.rel.to_owned(),
			mtime,
		});
		self.out.receipts.push(Line::Symlink {
			rel: at.rel.to_owned(),
			target: target.to_owned(),
		});
	}

	fn special(&mut self, at: &Found) {
		self.out.receipts.push(Line::Special {
			rel: at.rel.to_owned(),
		});
	}

	fn unreadable(&mut self, at: &Found, why: &str) {
		self.out.receipts.push(Line::Unreadable {
			rel: at.rel.to_owned(),
			bytes: 0,
			why: why.to_owned(),
		});
	}

	fn ruled(&mut self, at: &Found, rule: &'static rules::Rule, bytes: u64, files: u64) {
		self.out.skipped_bytes += bytes;
		if rule.secret() {
			self.out.secret_bytes += bytes;
		}
		self.out.receipts.push(Line::Named {
			rule,
			rel: at.rel.to_owned(),
			bytes,
			files,
		});
	}

	/// A secret among a preserved repo's dirty files (R2). Its bytes are
	/// already inside the repo's own line, so they count as a secret and as
	/// nothing else — but the line is written, because a key that stayed
	/// home silently is exactly what a receipt is for.
	fn held_back(&mut self, at: &Found, rule: &'static rules::Rule, bytes: u64) {
		self.out.secret_bytes += bytes;
		self.out.receipts.push(Line::Named {
			rule,
			rel: at.rel.to_owned(),
			bytes,
			files: 1,
		});
	}

	fn wall(&mut self, at: &Found, which: rules::Which) {
		self.out.receipts.push(Line::House {
			which,
			rel: at.rel.to_owned(),
		});
	}
}

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;

	use super::*;
	use crate::{git::sh, rules::House};

	/// The workspace's one guard (docs/dedup_2026-08-30.md 2.16) — kept on
	/// panic with its path announced, gone otherwise.
	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("dacru_ingest", test) }

	fn put(root: &Path, rel: &str, contents: &[u8]) {
		let path = root.join(rel);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(path, contents).unwrap();
	}

	fn run(root: &Path, out: &Path) -> (Outcome, String, String) {
		run_preserving(root, out, None)
	}

	fn run_preserving(
		root: &Path,
		out: &Path,
		preserve: Option<Preserve>,
	) -> (Outcome, String, String) {
		// A data dir nobody made yet is no wall at all — these fixtures are
		// about the ladder, not the house
		run_housed(root, out, preserve, House::new(&out.join("nowhere"), &[]))
	}

	fn run_housed(
		root: &Path,
		out: &Path,
		preserve: Option<Preserve>,
		house: House,
	) -> (Outcome, String, String) {
		let o = ingest(root, out, false, preserve, &mut Ground::of(house)).unwrap();
		let manifest = fs::read_to_string(&o.manifest).unwrap();
		let receipt = fs::read_to_string(&o.receipt).unwrap();
		(o, manifest, receipt)
	}

	fn entries(manifest: &str) -> Vec<Row> {
		manifest
			.lines()
			.map(|l| serde_json::from_str(l).unwrap())
			.collect()
	}

	#[test]
	fn named_skips_are_receipted_with_byte_counts() {
		let t = tmp_dir("named");
		let root = t.path().join("home");
		put(&root, "docs/a.txt", b"hello");
		put(&root, "site/node_modules/x.js", &[7u8; 10]);
		put(&root, "site/node_modules/deep/y.js", &[7u8; 20]);
		// cargo's target: only with a Cargo.toml beside it
		put(&root, "proj/Cargo.toml", b"[package]");
		put(&root, "proj/target/debug/bin", &[1u8; 7]);
		// a target with no Cargo.toml is just a folder named target
		put(&root, "other/target/keep.txt", b"keep me");

		let (o, manifest, receipt) = run(&root, &t.path().join("out"));

		assert!(receipt.contains("skip\tnode_modules\tsite/node_modules\t30"));
		assert!(receipt.contains("skip\ttarget\tproj/target\t7"));
		assert!(receipt.contains("total\t37"));
		assert_eq!(o.skipped_bytes, 37);
		let all = entries(&manifest);
		let paths: Vec<&str> = all.iter().map(|e| e.path.as_str()).collect();
		assert!(paths.contains(&"other/target/keep.txt"));
		assert!(!paths.iter().any(|p| p.starts_with("site/node_modules")));
		assert!(!paths.iter().any(|p| p.starts_with("proj/target")));
	}

	#[test]
	fn secrets_never_ride_the_manifest_and_the_receipt_says_secret() {
		let t = tmp_dir("secrets");
		let root = t.path().join("home");
		put(&root, "docs/a.txt", b"hello");
		put(&root, ".ssh/id_ed25519", &[9u8; 40]);
		put(&root, ".ssh/known_hosts", &[9u8; 10]);
		put(&root, "proj/.env", &[1u8; 12]);
		put(&root, "proj/.env.local", &[1u8; 8]);
		// A rebuildable skip beside them, so the shares are told apart
		put(&root, "proj/node_modules/x.js", &[7u8; 30]);

		let (o, manifest, receipt) = run(&root, &t.path().join("out"));

		// The receipt's kind is `secret`, never `skip` — a key is not
		// something you can rebuild
		assert!(receipt.contains("secret\t.ssh\t.ssh\t50"), "{receipt}");
		assert!(
			receipt.contains("secret\t.env*\tproj/.env\t12"),
			"{receipt}"
		);
		assert!(
			receipt.contains("secret\t.env*\tproj/.env.local\t8"),
			"{receipt}"
		);
		assert!(receipt.contains("skip\tnode_modules\tproj/node_modules\t30"));
		assert!(receipt.contains("total\t100"));
		assert_eq!(o.skipped_bytes, 100, "secrets count as left behind");
		assert_eq!(o.secret_bytes, 70, "…and their share is told apart");
		let paths: Vec<String> = entries(&manifest).into_iter().map(|e| e.path).collect();
		assert_eq!(paths, ["docs/a.txt"], "nothing secret-shaped rides");
	}

	#[test]
	fn git_with_remote_is_receipted_and_skipped() {
		let t = tmp_dir("git_remote");
		let root = t.path().join("home");
		put(&root, "code/repo/tracked.txt", b"v1");
		let repo = root.join("code/repo");
		sh(&repo, &["init", "-q"]);
		sh(&repo, &["add", "."]);
		sh(&repo, &["commit", "-q", "-m", "one"]);
		sh(&repo, &[
			"remote",
			"add",
			"origin",
			"https://example.com/repo.git",
		]);
		let head = sh(&repo, &["rev-parse", "HEAD"]);
		// dirty it: one modified tracked file, one untracked
		put(&root, "code/repo/tracked.txt", b"v2 changed");
		put(&root, "code/repo/untracked.txt", b"new");
		put(&root, "outside.txt", b"stays");

		let (o, manifest, receipt) = run(&root, &t.path().join("out"));

		let git_line = receipt
			.lines()
			.find(|l| l.starts_with("git\t"))
			.expect("a git receipt line");
		let fields: Vec<&str> = git_line.split('\t').collect();
		assert_eq!(fields[1], "code/repo");
		assert!(
			fields[2].parse::<u64>().unwrap() > 0,
			"skipped bytes recorded"
		);
		assert_eq!(fields[3], "https://example.com/repo.git");
		assert_eq!(fields[4], head);
		assert_eq!(fields[5], "dirty=2");
		assert!(receipt.contains("dirty\tcode/repo\ttracked.txt"));
		assert!(receipt.contains("dirty\tcode/repo\tuntracked.txt"));
		let paths: Vec<String> = entries(&manifest).into_iter().map(|e| e.path).collect();
		assert!(!paths.iter().any(|p| p.starts_with("code/repo")));
		assert!(paths.contains(&"outside.txt".to_owned()));
		assert!(o.skipped_bytes > 0);
	}

	/// A repo fixture: one committed file, one dirty tracked file, one
	/// untracked — at `code/<name>` under a fresh root.
	fn repo_fixture(root: &Path, name: &str, remote: Option<&str>) -> PathBuf {
		let repo = root.join("code").join(name);
		put(root, &format!("code/{name}/clean.txt"), b"committed");
		put(root, &format!("code/{name}/tracked.txt"), b"v1");
		sh(&repo, &["init", "-q"]);
		sh(&repo, &["add", "."]);
		sh(&repo, &["commit", "-q", "-m", "one"]);
		if let Some(remote) = remote {
			sh(&repo, &["remote", "add", "origin", remote]);
		}
		put(root, &format!("code/{name}/tracked.txt"), b"v2 changed");
		put(root, &format!("code/{name}/untracked.txt"), b"new work");
		repo
	}

	#[test]
	fn a_preserved_repo_bundles_natively_and_dirty_files_ride_along() {
		let t = tmp_dir("preserved");
		let root = t.path().join("home");
		// No remote — the clone that used to die with the laptop
		let repo = repo_fixture(&root, "local", None);
		let seen = std::cell::RefCell::new(Vec::new());
		let preserve = |dir: &Path, facts: &GitFacts| {
			seen
				.borrow_mut()
				.push((dir.to_owned(), facts.remote.clone()));
			Some("babab_dabab".to_string())
		};

		let (_, manifest, receipt) =
			run_preserving(&root, &t.path().join("out"), Some(&preserve));

		assert_eq!(seen.borrow().as_slice(), &[(repo, None)]);
		let git_line = receipt
			.lines()
			.find(|l| l.starts_with("git\t"))
			.expect("a git receipt line");
		let fields: Vec<&str> = git_line.split('\t').collect();
		assert_eq!(fields[1], "code/local");
		assert_eq!(
			fields[3], "",
			"no remote, an empty field — the line keeps its shape"
		);
		assert_eq!(fields[5], "dirty=2");
		assert_eq!(fields[6], "preserved=babab_dabab", "the seam's new field");
		// The bundle carries the history; the dirty files ride the ingest
		let paths: Vec<String> = entries(&manifest).into_iter().map(|e| e.path).collect();
		assert!(paths.contains(&"code/local/tracked.txt".to_owned()));
		assert!(paths.contains(&"code/local/untracked.txt".to_owned()));
		assert!(
			!paths.contains(&"code/local/clean.txt".to_owned()),
			"committed content stays home — the bundle has it"
		);
	}

	/// **R2**: a preserved repo's dirty files rode straight into `w.files`
	/// with nobody asking the secrets ladder, so an untracked `.env`
	/// uploaded. Every push goes through the ladder at the walk seam now.
	#[test]
	fn a_secret_in_a_preserved_repo_stays_home() {
		let t = tmp_dir("preserved_secret");
		let root = t.path().join("home");
		repo_fixture(&root, "app", None);
		// Untracked, un-ignored, and exactly what nobody wants uploaded
		const KEY: &[u8] = b"STRIPE_KEY=sk_live_dontsendme";
		put(&root, "code/app/.env", KEY);
		let preserve = |_: &Path, _: &GitFacts| Some("babab_dabab".to_string());

		let (o, manifest, receipt) =
			run_preserving(&root, &t.path().join("out"), Some(&preserve));

		let paths: Vec<String> = entries(&manifest).into_iter().map(|e| e.path).collect();
		assert!(
			!paths.iter().any(|p| p.ends_with(".env")),
			"a secret rode the manifest out of a preserved repo: {paths:?}"
		);
		// Its own bytes, by hash — the thing that must never leave
		let key = blake3::hash(KEY).to_hex().to_string();
		assert!(
			!entries(&manifest)
				.iter()
				.any(|e| e.blake3.as_deref() == Some(&key)),
			"the key's bytes are in the manifest"
		);
		// The uncommitted work that isn't a secret still rides
		assert!(
			paths.contains(&"code/app/tracked.txt".to_owned()),
			"{paths:?}"
		);
		// Receipted as a secret, never as a silent hole
		let n = KEY.len() as u64;
		assert!(
			receipt.contains(&format!("secret\t.env*\tcode/app/.env\t{n}")),
			"{receipt}"
		);
		assert_eq!(o.secret_bytes, n, "counted as a secret…");
		// …and counted once: the repo's own line already weighs it
		let git_line = receipt.lines().find(|l| l.starts_with("git\t")).unwrap();
		let repo_bytes: u64 = git_line.split('\t').nth(2).unwrap().parse().unwrap();
		assert_eq!(o.skipped_bytes, repo_bytes, "no byte counted twice");
	}

	#[test]
	fn a_preserved_remote_repo_keeps_its_line_shape_plus_the_field() {
		let t = tmp_dir("preserved_remote");
		let root = t.path().join("home");
		repo_fixture(&root, "repo", Some("https://example.com/repo.git"));
		let preserve = |_: &Path, _: &GitFacts| Some("dabab_babab".to_string());

		let (_, _, receipt) = run_preserving(&root, &t.path().join("out"), Some(&preserve));

		let git_line = receipt.lines().find(|l| l.starts_with("git\t")).unwrap();
		let fields: Vec<&str> = git_line.split('\t').collect();
		assert_eq!(fields[3], "https://example.com/repo.git");
		assert_eq!(fields[5], "dirty=2");
		assert_eq!(fields[6], "preserved=dabab_babab");
	}

	#[test]
	fn an_absent_progra_falls_back_to_todays_behavior() {
		let t = tmp_dir("fallback");
		let root = t.path().join("home");
		repo_fixture(&root, "local", None);
		repo_fixture(&root, "repo", Some("https://example.com/repo.git"));
		// The shelf answers for nobody — progra down, or not on this box
		let preserve = |_: &Path, _: &GitFacts| None;

		let (_, manifest, receipt) =
			run_preserving(&root, &t.path().join("out"), Some(&preserve));

		// The remote-less repo rides raw, like it always did
		let paths: Vec<String> = entries(&manifest).into_iter().map(|e| e.path).collect();
		assert!(paths.contains(&"code/local/clean.txt".to_owned()));
		// The remote repo keeps its old receipt line — no seventh field
		let git_line = receipt.lines().find(|l| l.starts_with("git\t")).unwrap();
		assert_eq!(git_line.split('\t').count(), 6);
		assert!(!receipt.contains("preserved="));
	}

	#[test]
	fn git_without_remote_is_ingested_normally() {
		let t = tmp_dir("git_no_remote");
		let root = t.path().join("home");
		put(&root, "code/local/notes.txt", b"only here");
		let repo = root.join("code/local");
		sh(&repo, &["init", "-q"]);
		sh(&repo, &["add", "."]);
		sh(&repo, &["commit", "-q", "-m", "one"]);

		let (_, manifest, receipt) = run(&root, &t.path().join("out"));

		let paths: Vec<String> = entries(&manifest).into_iter().map(|e| e.path).collect();
		assert!(paths.contains(&"code/local/notes.txt".to_owned()));
		assert!(!receipt.contains("git\t"), "no remote, no git receipt");
	}

	#[test]
	fn manifest_hashes_are_blake3_and_duplicates_both_appear() {
		let t = tmp_dir("hashes");
		let root = t.path().join("home");
		put(&root, "a.txt", b"hello");
		put(&root, "b/dup.txt", b"hello");

		let (_, manifest, _) = run(&root, &t.path().join("out"));

		let want = blake3::hash(b"hello").to_hex().to_string();
		let all = entries(&manifest);
		assert_eq!(all.len(), 2);
		for e in &all {
			assert_eq!(e.blake3.as_deref(), Some(want.as_str()));
			assert_eq!(e.size, 5);
			assert_eq!(e.kind, "file");
		}
	}

	#[test]
	fn symlinks_are_receipted_never_followed() {
		let t = tmp_dir("symlink");
		let root = t.path().join("home");
		put(&root, "a.txt", b"hello");
		std::os::unix::fs::symlink(root.join("a.txt"), root.join("link.txt")).unwrap();

		let (_, manifest, receipt) = run(&root, &t.path().join("out"));

		assert!(receipt.contains("symlink\tlink.txt\t"));
		let all = entries(&manifest);
		assert_eq!(
			all.len(),
			2,
			"the file, and the link's name — the mirror is faithful"
		);
		let link = all
			.iter()
			.find(|e| e.path == "link.txt")
			.expect("the link rides");
		assert_eq!(link.kind, "symlink");
		assert_eq!(
			link.blake3, None,
			"no bytes carried — the target lives in the receipt"
		);
	}

	/// A home the way a laptop actually has it: the mount at `~/tale`, the
	/// data dir under `~/.local/share/dacru`, and the person's own things
	/// beside them. Answers `(root, house)`.
	fn housed_home(t: &TmpDir) -> (PathBuf, PathBuf, PathBuf) {
		let root = t.path().join("home");
		put(&root, "Photos/lake.jpg", b"water");
		// The mount: the box's own render of what the node already holds
		let mount = root.join("tale");
		put(&mount, "chunks/groceries.md", b"# Groceries\n");
		put(&mount, "hosts/anna-laptop/Photos/lake.jpg", b"water");
		// The data dir: the token, the journal, the adoption trash
		let data = root.join(".local/share/dacru");
		put(&data, "token", b"v4.local.THE-TOKEN-ITSELF");
		put(&data, "journal/000001", b"a pending edit");
		put(&data, "trash/Photos_20260907-120000/lake.jpg", b"water");
		(root, mount, data)
	}

	fn housed(mount: &Path, data: &Path) -> House {
		House::new(data, &[mount.to_path_buf()])
	}

	#[test]
	fn the_walk_goes_around_the_mount_and_says_so() {
		let t = tmp_dir("house_mount");
		let (root, mount, data) = housed_home(&t);

		let (o, manifest, receipt) =
			run_housed(&root, &t.path().join("out"), None, housed(&mount, &data));

		let paths: Vec<String> = entries(&manifest).into_iter().map(|e| e.path).collect();
		assert!(
			!paths.iter().any(|p| p.starts_with("tale/")),
			"not one entry from inside the mount: {paths:?}"
		);
		assert!(
			paths.contains(&"Photos/lake.jpg".to_owned()),
			"…and everything beside it still rides: {paths:?}"
		);
		// Receipted, not a silent hole
		assert!(receipt.contains("house\tmount\ttale\n"), "{receipt}");
		// The mount is not weighed — walking in to count it is the very
		// thing being refused
		assert_eq!(o.skipped_bytes, 0);
	}

	#[test]
	fn a_token_never_rides_a_manifest() {
		let t = tmp_dir("house_data");
		let (root, mount, data) = housed_home(&t);

		let (_, manifest, receipt) =
			run_housed(&root, &t.path().join("out"), None, housed(&mount, &data));

		// The token's own bytes, by hash — the thing that must never leave
		let token = blake3::hash(b"v4.local.THE-TOKEN-ITSELF")
			.to_hex()
			.to_string();
		let all = entries(&manifest);
		assert!(
			!all.iter().any(|e| e.blake3.as_deref() == Some(&token)),
			"the token's bytes are in the manifest"
		);
		assert!(
			!all.iter().any(|e| e.path.contains("dacru")),
			"nothing from the data dir at all: {:?}",
			all.iter().map(|e| &e.path).collect::<Vec<_>>()
		);
		assert!(
			receipt.contains("house\tdata\t.local/share/dacru\n"),
			"{receipt}"
		);
	}

	/// R6: pointed at a wall, and — the case that used to be *accepted* —
	/// pointed at a folder inside one.
	#[test]
	fn pointed_straight_at_a_wall_it_refuses() {
		let t = tmp_dir("house_root");
		let (root, mount, data) = housed_home(&t);
		let out = t.path().join("out");
		let ground = || Ground::of(housed(&mount, &data));

		let Err(why) = ingest(&mount, &out, false, None, &mut ground()) else {
			panic!("the mount must refuse to ingest itself")
		};
		assert!(
			why
				.to_string()
				.ends_with("is your mount — I'd be copying your node back into itself."),
			"{why}"
		);
		let Err(why) = ingest(&data, &out, false, None, &mut ground()) else {
			panic!("the data dir must refuse to ingest itself")
		};
		assert!(
			why
				.to_string()
				.ends_with("is where your token and journal live — none of it is yours to send."),
			"{why}"
		);
		// Inside the mount: `dacru ingest ~/tale/anything` used to be
		// accepted and file a duplicate of the node's own render
		let inside = mount.join("hosts/anna-laptop/Photos");
		let Err(why) = ingest(&inside, &out, false, None, &mut ground()) else {
			panic!("a folder inside the mount must refuse too")
		};
		assert!(why.to_string().contains("is your mount"), "{why}");
		// And the preamble every verb runs first says it before a walk starts
		let house = housed(&mount, &data);
		assert!(rules::rooted(&inside, "ingest", &house).is_err());
		assert!(rules::rooted(&data.join("trash"), "ingest", &house).is_err());
		assert!(root.is_dir(), "and nothing was written anywhere");
	}

	#[test]
	fn an_adopted_window_is_recorded_never_walked_through() {
		let t = tmp_dir("window");
		let (root, mount, data) = housed_home(&t);
		// What `dacru adopt` leaves behind: the folder is now a symlink into
		// the mount's attic
		let adopted = root.join("Albums");
		std::os::unix::fs::symlink(mount.join("hosts/anna-laptop/Photos"), &adopted).unwrap();

		let (_, manifest, receipt) =
			run_housed(&root, &t.path().join("out"), None, housed(&mount, &data));

		let window = entries(&manifest)
			.into_iter()
			.find(|e| e.path == "Albums")
			.expect("the window's own name rides");
		assert_eq!(window.kind, "symlink");
		assert_eq!(window.blake3, None, "a link carries no bytes");
		assert!(receipt.contains("symlink\tAlbums\t"), "{receipt}");
		// And nothing behind it — the walk stopped at the link
		assert!(
			!manifest.contains("Albums/"),
			"a symlink is recorded, never followed: {manifest}"
		);
	}

	#[test]
	fn second_run_reuses_hashes_for_unchanged_files() {
		let t = tmp_dir("rerun");
		let root = t.path().join("home");
		put(&root, "a.txt", b"hello");
		put(&root, "b/c.txt", b"more bytes here");
		let out = t.path().join("out");

		let (first, manifest_1, _) = run(&root, &out);
		assert_eq!(first.hashed, 2);
		assert_eq!(first.reused, 0);
		assert!(first.gone.is_empty(), "a first manifest deletes nothing");

		let (second, manifest_2, _) = run(&root, &out);
		assert_eq!(second.hashed, 0, "unchanged (size, mtime) reuses the hash");
		assert_eq!(second.reused, 2);
		assert_eq!(manifest_1, manifest_2, "re-runs are byte-identical");
		assert_eq!(second.fingerprint, first.fingerprint);

		// A file that left is named, once, and only against a manifest that
		// existed — this is what `watch` reads its deletions off
		fs::remove_file(root.join("b/c.txt")).unwrap();
		let (third, _, _) = run(&root, &out);
		assert_eq!(third.gone, ["b/c.txt"]);
		assert_ne!(third.fingerprint, first.fingerprint);
	}

	/// R8: a receipt killed mid-write used to suppress the first-ingest
	/// ceremony forever (its existence *is* the tell) and feed `adopt`'s
	/// parser half a line. It lands whole now — and a torn one still reads:
	/// the parser recovers the whole lines it finds.
	#[test]
	fn a_torn_receipt_still_lets_the_ceremony_and_the_parser_recover() {
		let t = tmp_dir("torn");
		let root = t.path().join("home");
		put(&root, "site/node_modules/x.js", &[7u8; 30]);
		put(&root, "keep.txt", b"mine");
		let data = t.path().join("data");

		assert!(first_run(&data, &root), "never walked");
		let o = run_local(&data, &root, false).unwrap();
		assert!(!first_run(&data, &root), "the receipt is the tell");
		// The whole file, always: no `.tmp` beside it, and it ends in a total
		assert!(!o.receipt.with_extension("txt.tmp").exists());
		let whole = fs::read_to_string(&o.receipt).unwrap();
		assert!(whole.ends_with("total\t30\n"), "{whole}");

		// Now tear it the way the old truncating writer could, mid-line
		let torn = &whole[..whole.find("total").unwrap() + 3];
		fs::write(&o.receipt, torn).unwrap();
		assert!(
			!first_run(&data, &root),
			"a torn receipt is still a receipt — the ceremony stays quiet"
		);
		let left = crate::receipt::parse_unwindowed(torn);
		assert_eq!(left.len(), 1, "the whole lines still parse");
		assert_eq!(left[0].rel, "site/node_modules");
		// And the next run replaces it whole
		let o = run_local(&data, &root, false).unwrap();
		assert!(
			fs::read_to_string(&o.receipt)
				.unwrap()
				.ends_with("total\t30\n")
		);
	}

	/// D6: a manifest line that won't parse re-hashes that file — safe —
	/// but it is *counted*, and the count lands in the receipt rather than
	/// being swallowed.
	#[test]
	fn a_garbled_manifest_line_is_rehashed_and_confessed() {
		let t = tmp_dir("garbled");
		let root = t.path().join("home");
		put(&root, "a.txt", b"hello");
		put(&root, "b.txt", b"there");
		let out = t.path().join("out");

		let (first, _, _) = run(&root, &out);
		assert_eq!(first.hashed, 2);
		// Tear one row in half, the way a power cut on an old writer could
		let text = fs::read_to_string(&first.manifest).unwrap();
		let (good, bad) = text.split_once('\n').unwrap();
		fs::write(
			&first.manifest,
			format!("{good}\n{}\n", &bad[..bad.len() / 2]),
		)
		.unwrap();

		let (second, _, receipt) = run(&root, &out);
		assert_eq!(
			(second.hashed, second.reused),
			(1, 1),
			"the unreadable row's file is hashed again"
		);
		assert!(receipt.contains("garbled\t1\n"), "{receipt}");
		// A healthy manifest says nothing about it at all. (The kind, with its
		// tab — the receipt's first line names the folder, and this test's
		// folder is called `garbled`.)
		let (_, _, receipt) = run(&root, &out);
		assert!(!receipt.contains("garbled\t"), "{receipt}");
	}
}
