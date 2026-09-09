//! `dacru ingest <dir>` — the local half: walk + hash, the ladder, receipts.
//!
//! Everything here is deterministic, zero AI (`docs/anchor.md` §ingest):
//!
//! 1. **Walk + hash** — full blake3 per file, streamed, parallel, disk-bound.
//! 2. **The ladder, locally** — named-reproducible directories (`node_modules`,
//!    caches, venvs — [`crate::rules`]) are skipped with a receipt line each; a git
//!    repo with commits takes the native path when the node keeps repos: a
//!    bundle of all refs goes to progra and the receipt's `git` line gains
//!    `preserved=<repo-id>` (the seam grew a field, not a shape). Dirty
//!    files ride the regular ingest — they're not in the bundle. Without
//!    progra (it's optional) today's behavior holds: a clone *with a
//!    remote* is receipted (`remote + commit + dirty`) and its bytes stay
//!    home; a repo with no remote is ingested like anything else.
//! 3. **The own-house rule** — the walk never enters dacru's own footprint
//!    ([`crate::rules::House`]): the live mountpoint, and the data dir with
//!    the token, the journal and the adoption trash in it. Each one gets a
//!    receipt line of its own, because a hole nobody wrote down is the
//!    thing this file exists to prevent.
//! 6. **The receipt** — every byte we decided not to carry, accounted for.
//!
//! The output is a manifest (JSON lines: `path`, `kind`, `size`, `mtime`,
//! `blake3`) the wire half feeds the have-protocol next wave. A re-run is
//! cheap: unchanged `(size, mtime)` reuses the recorded hash, which is also
//! the resume story — content addressing makes the wire idempotent, so
//! resuming is just running again. No HTTP here, on purpose.

use std::{
	collections::HashMap,
	fs,
	io::{self, BufRead, BufWriter, IsTerminal, Write},
	path::{Path, PathBuf},
	process::{Command, Stdio},
	sync::{
		atomic::{AtomicUsize, Ordering},
		mpsc,
	},
	time::UNIX_EPOCH,
};

use client::secret::TokenStore;
use serde::{Deserialize, Serialize};

/// One manifest line — the shape the have-protocol consumes (`send`)
#[derive(Serialize, Deserialize)]
pub(crate) struct Entry {
	/// Relative to the ingest root, `/`-separated
	pub(crate) path: String,
	/// `file` or `symlink` — the tree door's kinds
	pub(crate) kind: String,
	pub(crate) size: u64,
	/// Nanoseconds since the epoch — the re-run key together with `size`
	pub(crate) mtime: u64,
	/// Full blake3 of the contents, 64 hex chars — `None` for symlinks,
	/// which carry no bytes
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub(crate) blake3: Option<String>,
}

/// One line of the receipt. The receipt is a seam — progra consumes the
/// git line now — so it stays line-oriented and tab-separated (see
/// [`write_receipt`] for the exact rendering). The `files` counts never
/// hit the receipt — they feed the rehearsal summary.
pub(crate) enum ReceiptLine {
	/// `skip\t<rule>\t<path>\t<bytes>` — or `secret\t…` when the rule is
	/// secrets-shaped, so no reader ever mistakes a key for something
	/// rebuildable
	Named {
		rule: &'static crate::rules::Rule,
		rel: String,
		bytes: u64,
		files: u64,
	},
	/// `git\t<path>\t<bytes>\t<remote>\t<commit>\tdirty=<n>[\tpreserved=<repo-id>]`,
	/// then one `dirty\t<path>\t<file>` line per dirty file. `preserved`
	/// names the progra repo now holding the bundle — an added field, never
	/// a reshaped line.
	Git {
		rel: String,
		bytes: u64,
		files: u64,
		remote: String,
		commit: String,
		dirty: Vec<String>,
		preserved: Option<String>,
	},
	/// `house\t<mount|data>\t<path>` — one of dacru's own walls, walked
	/// around. No byte count on purpose: the house isn't bytes of yours we
	/// decided not to carry, and weighing it means walking into the very
	/// thing being refused — a `du` of a live mount asks the node for every
	/// listing it has.
	House {
		which: crate::rules::Which,
		rel: String,
	},
	/// `symlink\t<path>\t<target>` — never followed, no bytes carried
	Symlink { rel: String, target: String },
	/// `special\t<path>` — fifos, sockets, devices
	Special { rel: String },
	/// `unreadable\t<path>\t<bytes>\t<why>`
	Unreadable {
		rel: String,
		bytes: u64,
		why: String,
	},
}

pub(crate) struct FileMeta {
	pub(crate) rel: String,
	pub(crate) abs: PathBuf,
	pub(crate) size: u64,
	pub(crate) mtime: u64,
	pub(crate) hash: Option<String>,
}

/// A symlink the walk found — the mirror keeps its name (the tree entry),
/// the receipt keeps its target. Never followed, no bytes carried.
pub(crate) struct LinkMeta {
	pub(crate) rel: String,
	pub(crate) mtime: u64,
}

#[derive(Default)]
pub(crate) struct Walked {
	pub(crate) files: Vec<FileMeta>,
	pub(crate) links: Vec<LinkMeta>,
	pub(crate) receipts: Vec<ReceiptLine>,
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
}

/// What handles a repo the walk found — hands it off whole, answering the
/// progra repo id that now holds it, or `None` to leave it to the ladder's
/// old rungs. A closure so the tests can fake a node without a wire.
pub(crate) type Preserve<'a> = &'a dyn Fn(&Path, &GitFacts) -> Option<String>;

/// The `dacru ingest` subcommand: a root this data dir has never
/// ingested (no receipt yet — the cheapest tell) gets the first-ingest
/// ceremony — the rehearsal summary, then one prompt. `--yes` skips it;
/// repeat runs never see it. The ceremony asks a *human*: piped stdin
/// (scripts, tests) walks straight in, same as `--yes`.
pub fn run_cmd(data: &Path, dir: &Path, yes: bool) -> i32 {
	// Pointed straight at a wall, before the ceremony gets a word in
	let house = crate::rules::House::here(data);
	if let Ok(root) = dir.canonicalize()
		&& let Some(wall) = house.wall(&root)
	{
		eprintln!("{}", wall.itself());
		return 1;
	}
	if !yes
		&& io::stdin().is_terminal()
		&& let Ok(root) = dir.canonicalize()
		&& root.is_dir()
		&& first_run(data, &root)
	{
		match crate::rehearse::summary(data, &root, true, &house) {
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
	run(data, dir)
}

/// Has this data dir ever finished a walk of this root? The receipt is
/// written every run, so its absence is the first-time tell.
pub(crate) fn first_run(data: &Path, root: &Path) -> bool {
	!data
		.join("ingest")
		.join(out_key(root))
		.join("receipt.txt")
		.exists()
}

/// The ingest pipeline entry: the local half, then — signed in —
/// the send (`crate::send`). One line per phase.
pub fn run(data: &Path, dir: &Path) -> i32 {
	let root = match dir.canonicalize() {
		Ok(root) => root,
		Err(err) => {
			eprintln!("Couldn't read {}: {err}", dir.display());
			return 1;
		},
	};
	if !root.is_dir() {
		eprintln!("{} isn't a folder — ingest takes a folder.", dir.display());
		return 1;
	}
	// The house, walked around from here down — and refused outright when
	// it *is* what we were pointed at
	let house = crate::rules::House::here(data);
	if let Some(wall) = house.wall(&root) {
		eprintln!("{}", wall.itself());
		return 1;
	}
	let out_dir = data.join("ingest").join(out_key(&root));
	let token = client::secret::FileToken::new(data.join("token")).get();
	// The git rule's native path: signed in, whole repos go to progra as
	// bundles during the walk. Without a token (or without progra) the
	// ladder's old rungs answer instead — never a failed ingest.
	let shelf = token
		.as_ref()
		.map(|t| crate::send::RepoShelf::new(crate::node_url(data, None), t.clone()));
	let preserve_fn = shelf
		.as_ref()
		.map(|s| move |dir: &Path, facts: &GitFacts| s.preserve(dir, facts));
	let preserve: Option<Preserve> = preserve_fn
		.as_ref()
		.map(|f| f as &dyn Fn(&Path, &GitFacts) -> Option<String>);
	match ingest(&root, &out_dir, true, preserve, &house) {
		Ok(o) => {
			match o.reused {
				0 => println!("Read {} files, {}.", fmt_count(o.files), fmt_bytes(o.bytes)),
				n => println!(
					"Read {} files, {} — {} new, {} unchanged since last time.",
					fmt_count(o.files),
					fmt_bytes(o.bytes),
					fmt_count(o.hashed),
					fmt_count(n)
				),
			}
			if o.skipped_bytes > o.secret_bytes {
				println!(
					"Skipped {} you can rebuild (see {}).",
					fmt_bytes(o.skipped_bytes - o.secret_bytes),
					o.receipt.display()
				);
			}
			if o.secret_bytes > 0 {
				println!("Your secrets stayed home ({}).", fmt_bytes(o.secret_bytes));
			}
			if let Some(shelf) = &shelf
				&& shelf.kept() > 0
			{
				println!("Kept {} repos safe on your node.", fmt_count(shelf.kept()));
			}
			match token {
				Some(token) => crate::send::run(data, &root, &o, &token),
				None => {
					println!("Saved to {}.", o.manifest.display());
					println!(
						"Sign in first: `dacru login <user> --node <url>` — then run this again to send."
					);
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
	let out_dir = data.join("ingest").join(out_key(root));
	let token = client::secret::FileToken::new(data.join("token")).get();
	let shelf = token
		.as_ref()
		.map(|t| crate::send::RepoShelf::new(crate::node_url(data, None), t.clone()));
	let preserve_fn = shelf
		.as_ref()
		.map(|s| move |dir: &Path, facts: &GitFacts| s.preserve(dir, facts));
	let preserve: Option<Preserve> = preserve_fn
		.as_ref()
		.map(|f| f as &dyn Fn(&Path, &GitFacts) -> Option<String>);
	ingest(
		root,
		&out_dir,
		progress,
		preserve,
		&crate::rules::House::here(data),
	)
}

/// The whole local pipeline: walk, ladder, hash, manifest, receipt.
/// `progress` prints the one status line a human wants while it runs;
/// `preserve` is the git rule's native path, when there is one; `house`
/// is dacru's own footprint, which the walk goes around.
pub(crate) fn ingest(
	root: &Path,
	out_dir: &Path,
	progress: bool,
	preserve: Option<Preserve>,
	house: &crate::rules::House,
) -> io::Result<Outcome> {
	// The funnel every verb comes through, so the one refusal that matters
	// most lives here too: a token must never ride a manifest.
	if let Some(wall) = house.wall(root) {
		return Err(io::Error::other(wall.itself()));
	}
	// Fail loudly if the root itself can't be read — everything deeper
	// degrades to receipt lines instead.
	fs::read_dir(root)?;
	let mut walked = Walked::default();
	visit(root, root, &mut walked, preserve, house);
	if progress {
		println!("Reading {} files...", fmt_count(walked.files.len()));
	}
	fs::create_dir_all(out_dir)?;
	let manifest = out_dir.join("manifest.jsonl");
	let receipt = out_dir.join("receipt.txt");
	let prev = load_manifest(&manifest);
	let (hashed, reused) = hash_all(&mut walked, &prev);
	write_manifest(&manifest, &walked.files, &walked.links)?;
	write_receipt(&receipt, root, &walked.receipts, walked.skipped_bytes)?;
	Ok(Outcome {
		files: walked.files.len(),
		bytes: walked.files.iter().map(|f| f.size).sum(),
		hashed,
		reused,
		skipped_bytes: walked.skipped_bytes,
		secret_bytes: walked.secret_bytes,
		manifest,
		receipt,
	})
}

/// One directory: the git rule for the directory itself, then the house
/// and the named rules for each child. Never follows symlinks; sorted so
/// re-runs are byte-identical.
pub(crate) fn visit(
	root: &Path,
	dir: &Path,
	w: &mut Walked,
	preserve: Option<Preserve>,
	house: &crate::rules::House,
) {
	if dir.join(".git").symlink_metadata().is_ok()
		&& let Some(facts) = git_probe(dir)
	{
		// The native path first: a bundle on the node preserves the whole
		// history — remote or not, and the clone with no remote is the one
		// that dies with the laptop. Preserved or receipted-with-a-remote,
		// the tree stays home; otherwise fall through and ingest it raw.
		let preserved = preserve.and_then(|p| p(dir, &facts));
		if preserved.is_some() || facts.remote.is_some() {
			let (mut bytes, mut files) = du_all(dir);
			if preserved.is_some() {
				// Dirty files aren't in the bundle — they ride the regular
				// ingest, so uncommitted work doesn't die with the laptop
				for d in &facts.dirty {
					// A rename's status names both ends; the bytes live at the new one
					let name = d.rsplit(" -> ").next().unwrap_or(d);
					let abs = dir.join(name);
					let Ok(md) = abs.symlink_metadata() else {
						continue;
					};
					if !md.is_file() {
						continue;
					}
					bytes = bytes.saturating_sub(md.len());
					files = files.saturating_sub(1);
					w.files.push(FileMeta {
						rel: rel_str(root, &abs),
						abs,
						size: md.len(),
						mtime: mtime_ns(&md),
						hash: None,
					});
				}
			}
			w.skipped_bytes += bytes;
			w.receipts.push(ReceiptLine::Git {
				rel: rel_str(root, dir),
				bytes,
				files,
				remote: facts.remote.unwrap_or_default(),
				commit: facts.commit,
				dirty: facts.dirty,
				preserved,
			});
			return;
		}
	}
	let entries = match fs::read_dir(dir) {
		Ok(rd) => {
			let mut v: Vec<_> = rd.filter_map(|e| e.ok()).collect();
			v.sort_by_key(|e| e.file_name());
			v
		},
		Err(err) => {
			w.receipts.push(ReceiptLine::Unreadable {
				rel: rel_str(root, dir),
				bytes: 0,
				why: err.to_string(),
			});
			return;
		},
	};
	for entry in entries {
		let abs = entry.path();
		let rel = rel_str(root, &abs);
		let Ok(ft) = entry.file_type() else {
			w.receipts.push(ReceiptLine::Unreadable {
				rel,
				bytes: 0,
				why: "couldn't stat".into(),
			});
			continue;
		};
		if ft.is_symlink() {
			let target = fs::read_link(&abs)
				.map(|t| t.to_string_lossy().into_owned())
				.unwrap_or_default();
			// The mirror is faithful: the link's name rides the manifest as a
			// `symlink` tree entry; its target stays in the receipt.
			let mtime = abs.symlink_metadata().map(|md| mtime_ns(&md)).unwrap_or(0);
			w.links.push(LinkMeta {
				rel: rel.clone(),
				mtime,
			});
			w.receipts.push(ReceiptLine::Symlink { rel, target });
		} else if ft.is_dir() {
			// The house first: a wall named `node_modules` is still a wall,
			// and the mount is the one directory we must not weigh
			if let Some(wall) = house.wall(&abs) {
				w.receipts.push(ReceiptLine::House {
					which: wall.which,
					rel,
				});
			} else if let Some(rule) = crate::rules::matching(root, &abs) {
				let (bytes, files) = du_all(&abs);
				w.skipped_bytes += bytes;
				if rule.secret() {
					w.secret_bytes += bytes;
				}
				w.receipts.push(ReceiptLine::Named {
					rule,
					rel,
					bytes,
					files,
				});
			} else {
				visit(root, &abs, w, preserve, house);
			}
		} else if ft.is_file() {
			// Secret-shaped files never leave this machine — receipted, not
			// carried
			if let Some(rule) = crate::rules::matching_file(root, &abs) {
				let bytes = entry.metadata().map(|md| md.len()).unwrap_or(0);
				w.skipped_bytes += bytes;
				w.secret_bytes += bytes;
				w.receipts.push(ReceiptLine::Named {
					rule,
					rel,
					bytes,
					files: 1,
				});
				continue;
			}
			match entry.metadata() {
				Ok(md) => w.files.push(FileMeta {
					rel,
					abs,
					size: md.len(),
					mtime: mtime_ns(&md),
					hash: None,
				}),
				Err(err) => w.receipts.push(ReceiptLine::Unreadable {
					rel,
					bytes: 0,
					why: err.to_string(),
				}),
			}
		} else {
			w.receipts.push(ReceiptLine::Special { rel });
		}
	}
}

/// The git rule's facts: the upstream (when there is one), where HEAD
/// sits, and what's uncommitted.
pub(crate) struct GitFacts {
	pub(crate) remote: Option<String>,
	pub(crate) commit: String,
	pub(crate) dirty: Vec<String>,
}

/// The git rule's probe. `None` means no commits (or no `git` binary) —
/// nothing a bundle could carry — and the tree is ingested normally.
fn git_probe(dir: &Path) -> Option<GitFacts> {
	let commit = git(dir, &["rev-parse", "HEAD"])?;
	let remote = git(dir, &["remote"]).and_then(|remotes| {
		let name = remotes
			.lines()
			.find(|l| *l == "origin")
			.or_else(|| remotes.lines().next())?
			.to_owned();
		git(dir, &["remote", "get-url", &name])
	});
	// `XY <path>` — two status chars, a space, then the path
	let dirty = git(dir, &["status", "--porcelain"])?
		.lines()
		.map(|l| l.get(3..).unwrap_or(l).to_owned())
		.collect();
	Some(GitFacts {
		remote,
		commit,
		dirty,
	})
}

/// One git call, never interactive; `None` on any failure
pub(crate) fn git(dir: &Path, args: &[&str]) -> Option<String> {
	let out = Command::new("git")
		.arg("--no-pager")
		.arg("-C")
		.arg(dir)
		.args(args)
		.env("GIT_TERMINAL_PROMPT", "0")
		.stdin(Stdio::null())
		.output()
		.ok()?;
	// trim_end only — porcelain status lines carry meaning in column one
	out
		.status
		.success()
		.then(|| String::from_utf8_lossy(&out.stdout).trim_end().to_owned())
}

/// Bytes under a subtree we're not carrying — files only, symlinks not
/// followed, unreadable corners count as zero (they weren't going anywhere
/// either).
pub(crate) fn du(dir: &Path) -> u64 { du_all(dir).0 }

/// [`du`] plus a file count — the rehearsal's "how many" beside the bytes
pub(crate) fn du_all(dir: &Path) -> (u64, u64) {
	let Ok(rd) = fs::read_dir(dir) else {
		return (0, 0);
	};
	rd.filter_map(|e| e.ok()).fold((0, 0), |(b, n), e| {
		let Ok(ft) = e.file_type() else { return (b, n) };
		if ft.is_dir() {
			let (db, dn) = du_all(&e.path());
			(b + db, n + dn)
		} else if ft.is_file() {
			(b + e.metadata().map(|m| m.len()).unwrap_or(0), n + 1)
		} else {
			(b, n)
		}
	})
}

/// Hashes every file that the previous manifest can't vouch for —
/// unchanged `(size, mtime)` reuses the recorded hash. Parallel, streamed,
/// disk-bound. Files that fail to read move to the receipt. Returns
/// `(hashed, reused)`.
pub(crate) fn hash_all(
	walked: &mut Walked,
	prev: &HashMap<String, (u64, u64, Option<String>)>,
) -> (usize, usize) {
	let mut files = std::mem::take(&mut walked.files);
	let mut todo = Vec::new();
	let mut reused = 0;
	for (i, f) in files.iter_mut().enumerate() {
		match prev.get(&f.rel) {
			Some((size, mtime, Some(hash))) if *size == f.size && *mtime == f.mtime => {
				f.hash = Some(hash.clone());
				reused += 1;
			},
			_ => todo.push(i),
		}
	}
	let mut results: Vec<Option<Result<String, String>>> =
		files.iter().map(|_| None).collect();
	if !todo.is_empty() {
		let threads = std::thread::available_parallelism()
			.map(|n| n.get())
			.unwrap_or(4)
			.min(16)
			.min(todo.len());
		let cursor = AtomicUsize::new(0);
		let (tx, rx) = mpsc::channel();
		let (files, todo, cursor) = (&files, &todo, &cursor);
		std::thread::scope(|s| {
			for _ in 0..threads {
				let tx = tx.clone();
				s.spawn(move || {
					loop {
						let k = cursor.fetch_add(1, Ordering::Relaxed);
						let Some(&i) = todo.get(k) else { break };
						tx.send((i, hash_file(&files[i].abs))).ok();
					}
				});
			}
			drop(tx);
			for (i, res) in rx {
				results[i] = Some(res);
			}
		});
	}
	let mut hashed = 0;
	for (i, mut f) in files.into_iter().enumerate() {
		if f.hash.is_none() {
			match results[i].take() {
				Some(Ok(h)) => {
					f.hash = Some(h);
					hashed += 1;
				},
				Some(Err(why)) => {
					walked.skipped_bytes += f.size;
					walked.receipts.push(ReceiptLine::Unreadable {
						rel: f.rel,
						bytes: f.size,
						why,
					});
					continue;
				},
				None => continue,
			}
		}
		walked.files.push(f);
	}
	(hashed, reused)
}

/// Full blake3, streamed — no full-file buffering
fn hash_file(path: &Path) -> Result<String, String> {
	let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
	let mut hasher = blake3::Hasher::new();
	io::copy(&mut file, &mut hasher).map_err(|e| e.to_string())?;
	Ok(hasher.finalize().to_hex().to_string())
}

/// The previous run's manifest, keyed by path — the re-run/resume story
pub(crate) fn load_manifest(path: &Path) -> HashMap<String, (u64, u64, Option<String>)> {
	let Ok(file) = fs::File::open(path) else {
		return HashMap::new();
	};
	io::BufReader::new(file)
		.lines()
		.map_while(Result::ok)
		.filter_map(|l| serde_json::from_str::<Entry>(&l).ok())
		.map(|e| (e.path, (e.size, e.mtime, e.blake3)))
		.collect()
}

/// JSON lines, written whole then renamed into place — a crash mid-write
/// leaves the previous manifest intact for the next resume.
fn write_manifest(path: &Path, files: &[FileMeta], links: &[LinkMeta]) -> io::Result<()> {
	let tmp = path.with_extension("tmp");
	{
		let mut w = BufWriter::new(fs::File::create(&tmp)?);
		for f in files {
			let entry = Entry {
				path: f.rel.clone(),
				kind: "file".into(),
				size: f.size,
				mtime: f.mtime,
				blake3: Some(f.hash.clone().expect("every kept file was hashed")),
			};
			writeln!(w, "{}", serde_json::to_string(&entry)?)?;
		}
		for l in links {
			let entry = Entry {
				path: l.rel.clone(),
				kind: "symlink".into(),
				size: 0,
				mtime: l.mtime,
				blake3: None,
			};
			writeln!(w, "{}", serde_json::to_string(&entry)?)?;
		}
		w.flush()?;
	}
	fs::rename(&tmp, path)
}

/// The receipt: every skipped byte, and why. Line-oriented and
/// tab-separated — progra consumes this later, so the shapes in
/// [`ReceiptLine`] are the contract. Ends with `total\t<bytes>`, after
/// which the send may append `refused` lines (`crate::send`). The run's id
/// never lands here: this file converges to one blob across re-runs.
fn write_receipt(
	path: &Path,
	root: &Path,
	lines: &[ReceiptLine],
	total: u64,
) -> io::Result<()> {
	let mut w = BufWriter::new(fs::File::create(path)?);
	writeln!(w, "# dacru ingest — {}", root.display())?;
	writeln!(
		w,
		"# every byte left behind, and why — fields are tab-separated"
	)?;
	for line in lines {
		match line {
			ReceiptLine::Named {
				rule, rel, bytes, ..
			} => {
				let kind = if rule.secret() { "secret" } else { "skip" };
				writeln!(w, "{kind}\t{}\t{rel}\t{bytes}", rule.pattern)?
			},
			ReceiptLine::Git {
				rel,
				bytes,
				remote,
				commit,
				dirty,
				preserved,
				..
			} => {
				write!(
					w,
					"git\t{rel}\t{bytes}\t{remote}\t{commit}\tdirty={}",
					dirty.len()
				)?;
				if let Some(id) = preserved {
					write!(w, "\tpreserved={id}")?;
				}
				writeln!(w)?;
				for d in dirty {
					writeln!(w, "dirty\t{rel}\t{d}")?;
				}
			},
			ReceiptLine::House { which, rel } => writeln!(w, "house\t{}\t{rel}", which.word())?,
			ReceiptLine::Symlink { rel, target } => writeln!(w, "symlink\t{rel}\t{target}")?,
			ReceiptLine::Special { rel } => writeln!(w, "special\t{rel}")?,
			ReceiptLine::Unreadable { rel, bytes, why } => {
				writeln!(w, "unreadable\t{rel}\t{bytes}\t{why}")?
			},
		}
	}
	writeln!(w, "total\t{total}")?;
	w.flush()
}

fn rel_str(root: &Path, abs: &Path) -> String {
	abs
		.strip_prefix(root)
		.unwrap_or(abs)
		.to_string_lossy()
		.into_owned()
}

pub(crate) fn mtime_ns(md: &fs::Metadata) -> u64 {
	md.modified()
		.ok()
		.and_then(|t| t.duration_since(UNIX_EPOCH).ok())
		.map(|d| d.as_nanos() as u64)
		.unwrap_or(0)
}

/// Where one root's manifest and receipt live under the data dir:
/// `ingest/<name>_<hex8>` — the name for humans, the hash for uniqueness
pub(crate) fn out_key(root: &Path) -> String {
	let hex = blake3::hash(root.to_string_lossy().as_bytes()).to_hex();
	let name = root
		.file_name()
		.map(|n| n.to_string_lossy().into_owned())
		.unwrap_or_else(|| "root".into());
	format!("{name}_{}", &hex.as_str()[..8])
}

pub(crate) fn fmt_count(n: usize) -> String {
	let s = n.to_string();
	let mut out = String::with_capacity(s.len() + s.len() / 3);
	for (i, c) in s.chars().enumerate() {
		if i > 0 && (s.len() - i) % 3 == 0 {
			out.push(',');
		}
		out.push(c);
	}
	out
}

/// A git call the fixtures make — asserts success. Lives out here so
/// `adopt`'s tests can build a working tree too, rather than keeping a
/// second copy of the incantation.
#[cfg(test)]
pub(crate) fn sh_git(dir: &Path, args: &[&str]) -> String {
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

pub(crate) fn fmt_bytes(b: u64) -> String {
	const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
	let mut v = b as f64;
	let mut u = 0;
	while v >= 1000.0 && u < UNITS.len() - 1 {
		v /= 1000.0;
		u += 1;
	}
	if u == 0 {
		format!("{b}B")
	} else {
		format!("{v:.1}{}", UNITS[u])
	}
}

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;

	use super::*;
	use crate::rules::House;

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
		run_housed(root, out, preserve, &House::new(&out.join("nowhere"), &[]))
	}

	fn run_housed(
		root: &Path,
		out: &Path,
		preserve: Option<Preserve>,
		house: &House,
	) -> (Outcome, String, String) {
		let o = ingest(root, out, false, preserve, house).unwrap();
		let manifest = fs::read_to_string(&o.manifest).unwrap();
		let receipt = fs::read_to_string(&o.receipt).unwrap();
		(o, manifest, receipt)
	}

	fn entries(manifest: &str) -> Vec<Entry> {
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
		sh_git(&repo, &["init", "-q"]);
		sh_git(&repo, &["add", "."]);
		sh_git(&repo, &["commit", "-q", "-m", "one"]);
		sh_git(&repo, &[
			"remote",
			"add",
			"origin",
			"https://example.com/repo.git",
		]);
		let head = sh_git(&repo, &["rev-parse", "HEAD"]);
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
		sh_git(&repo, &["init", "-q"]);
		sh_git(&repo, &["add", "."]);
		sh_git(&repo, &["commit", "-q", "-m", "one"]);
		if let Some(remote) = remote {
			sh_git(&repo, &["remote", "add", "origin", remote]);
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
		sh_git(&repo, &["init", "-q"]);
		sh_git(&repo, &["add", "."]);
		sh_git(&repo, &["commit", "-q", "-m", "one"]);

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
	fn housed_home(t: &TmpDir) -> (PathBuf, House) {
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
		(root, House::new(&data, &[mount]))
	}

	#[test]
	fn the_walk_goes_around_the_mount_and_says_so() {
		let t = tmp_dir("house_mount");
		let (root, house) = housed_home(&t);

		let (o, manifest, receipt) = run_housed(&root, &t.path().join("out"), None, &house);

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
		let (root, house) = housed_home(&t);

		let (_, manifest, receipt) = run_housed(&root, &t.path().join("out"), None, &house);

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

	#[test]
	fn pointed_straight_at_a_wall_it_refuses() {
		let t = tmp_dir("house_root");
		let (root, house) = housed_home(&t);
		let out = t.path().join("out");

		let Err(why) = ingest(&root.join("tale"), &out, false, None, &house) else {
			panic!("the mount must refuse to ingest itself")
		};
		assert!(
			why
				.to_string()
				.ends_with("is your mount — I'd be copying your node back into itself."),
			"{why}"
		);
		let Err(why) = ingest(&root.join(".local/share/dacru"), &out, false, None, &house)
		else {
			panic!("the data dir must refuse to ingest itself")
		};
		assert!(
			why
				.to_string()
				.ends_with("is where your token and journal live — none of it is yours to send."),
			"{why}"
		);
	}

	#[test]
	fn an_adopted_window_is_recorded_never_walked_through() {
		let t = tmp_dir("window");
		let (root, house) = housed_home(&t);
		// What `dacru adopt` leaves behind: the folder is now a symlink into
		// the mount's attic
		let adopted = root.join("Albums");
		std::os::unix::fs::symlink(root.join("tale/hosts/anna-laptop/Photos"), &adopted)
			.unwrap();

		let (_, manifest, receipt) = run_housed(&root, &t.path().join("out"), None, &house);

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

		let (second, manifest_2, _) = run(&root, &out);
		assert_eq!(second.hashed, 0, "unchanged (size, mtime) reuses the hash");
		assert_eq!(second.reused, 2);
		assert_eq!(manifest_1, manifest_2, "re-runs are byte-identical");
	}
}
