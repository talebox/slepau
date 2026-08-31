//! `dacru ingest <dir>` — the local half: walk + hash, the ladder, receipts.
//!
//! Everything here is deterministic, zero AI (`docs/anchor.md` §ingest):
//!
//! 1. **Walk + hash** — full blake3 per file, streamed, parallel, disk-bound.
//! 2. **The ladder, locally** — named-reproducible directories (`node_modules`,
//!    caches, venvs — [`RULES`]) are skipped with a receipt line each; a git
//!    repo with commits takes the native path when the node keeps repos: a
//!    bundle of all refs goes to progra and the receipt's `git` line gains
//!    `preserved=<repo-id>` (the seam grew a field, not a shape). Dirty
//!    files ride the regular ingest — they're not in the bundle. Without
//!    progra (it's optional) today's behavior holds: a clone *with a
//!    remote* is receipted (`remote + commit + dirty`) and its bytes stay
//!    home; a repo with no remote is ingested like anything else.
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
	io::{self, BufRead, BufWriter, Write},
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

/// A named-reproducible directory: a suffix of relative-path components,
/// optionally gated on a file sitting *beside* the directory.
struct Rule {
	pattern: &'static str,
	sibling: Option<&'static str>,
}

/// The named, testable skip list. Order doesn't matter — first match wins
/// and the patterns don't overlap.
const RULES: &[Rule] = &[
	Rule {
		pattern: "node_modules",
		sibling: None,
	},
	// `target` only counts as cargo's when a Cargo.toml sits beside it
	Rule {
		pattern: "target",
		sibling: Some("Cargo.toml"),
	},
	Rule {
		pattern: ".cache",
		sibling: None,
	},
	Rule {
		pattern: "__pycache__",
		sibling: None,
	},
	Rule {
		pattern: "venv",
		sibling: None,
	},
	Rule {
		pattern: ".venv",
		sibling: None,
	},
	Rule {
		pattern: ".npm",
		sibling: None,
	},
	Rule {
		pattern: ".cargo/registry",
		sibling: None,
	},
	Rule {
		pattern: ".cargo/git",
		sibling: None,
	},
	Rule {
		pattern: ".rustup",
		sibling: None,
	},
	Rule {
		pattern: "go/pkg/mod",
		sibling: None,
	},
	Rule {
		pattern: ".gradle/caches",
		sibling: None,
	},
	Rule {
		pattern: ".m2/repository",
		sibling: None,
	},
	Rule {
		pattern: ".yarn/cache",
		sibling: None,
	},
	Rule {
		pattern: ".pnpm-store",
		sibling: None,
	},
	Rule {
		pattern: ".parcel-cache",
		sibling: None,
	},
	Rule {
		pattern: ".thumbnails",
		sibling: None,
	},
	// chromium-family disk caches that live outside `~/.cache`
	Rule {
		pattern: "GPUCache",
		sibling: None,
	},
	Rule {
		pattern: "Code Cache",
		sibling: None,
	},
	Rule {
		pattern: "Service Worker/CacheStorage",
		sibling: None,
	},
];

/// One line of the receipt. The receipt is a seam — progra consumes the
/// git line now — so it stays line-oriented and tab-separated (see
/// [`write_receipt`] for the exact rendering).
enum ReceiptLine {
	/// `skip\t<rule>\t<path>\t<bytes>`
	Named {
		rule: &'static str,
		rel: String,
		bytes: u64,
	},
	/// `git\t<path>\t<bytes>\t<remote>\t<commit>\tdirty=<n>[\tpreserved=<repo-id>]`,
	/// then one `dirty\t<path>\t<file>` line per dirty file. `preserved`
	/// names the progra repo now holding the bundle — an added field, never
	/// a reshaped line.
	Git {
		rel: String,
		bytes: u64,
		remote: String,
		commit: String,
		dirty: Vec<String>,
		preserved: Option<String>,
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

struct FileMeta {
	rel: String,
	abs: PathBuf,
	size: u64,
	mtime: u64,
	hash: Option<String>,
}

/// A symlink the walk found — the mirror keeps its name (the tree entry),
/// the receipt keeps its target. Never followed, no bytes carried.
struct LinkMeta {
	rel: String,
	mtime: u64,
}

#[derive(Default)]
struct Walked {
	files: Vec<FileMeta>,
	links: Vec<LinkMeta>,
	receipts: Vec<ReceiptLine>,
	skipped_bytes: u64,
}

/// What one run did — the numbers the tests and the final lines both read
pub struct Outcome {
	pub files: usize,
	pub bytes: u64,
	pub hashed: usize,
	pub reused: usize,
	pub skipped_bytes: u64,
	pub manifest: PathBuf,
	pub receipt: PathBuf,
}

/// What handles a repo the walk found — hands it off whole, answering the
/// progra repo id that now holds it, or `None` to leave it to the ladder's
/// old rungs. A closure so the tests can fake a node without a wire.
pub(crate) type Preserve<'a> = &'a dyn Fn(&Path, &GitFacts) -> Option<String>;

/// The `dacru ingest <dir>` entry: the local pipeline, then — signed in —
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
	match ingest(&root, &out_dir, true, preserve) {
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
			if o.skipped_bytes > 0 {
				println!(
					"Skipped {} you can rebuild (see {}).",
					fmt_bytes(o.skipped_bytes),
					o.receipt.display()
				);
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
	ingest(root, &out_dir, progress, preserve)
}

/// The whole local pipeline: walk, ladder, hash, manifest, receipt.
/// `progress` prints the one status line a human wants while it runs;
/// `preserve` is the git rule's native path, when there is one.
pub(crate) fn ingest(
	root: &Path,
	out_dir: &Path,
	progress: bool,
	preserve: Option<Preserve>,
) -> io::Result<Outcome> {
	// Fail loudly if the root itself can't be read — everything deeper
	// degrades to receipt lines instead.
	fs::read_dir(root)?;
	let mut walked = Walked::default();
	visit(root, root, &mut walked, preserve);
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
		manifest,
		receipt,
	})
}

/// One directory: the git rule for the directory itself, then the named
/// rules for each child. Never follows symlinks; sorted so re-runs are
/// byte-identical.
fn visit(root: &Path, dir: &Path, w: &mut Walked, preserve: Option<Preserve>) {
	if dir.join(".git").symlink_metadata().is_ok()
		&& let Some(facts) = git_probe(dir)
	{
		// The native path first: a bundle on the node preserves the whole
		// history — remote or not, and the clone with no remote is the one
		// that dies with the laptop. Preserved or receipted-with-a-remote,
		// the tree stays home; otherwise fall through and ingest it raw.
		let preserved = preserve.and_then(|p| p(dir, &facts));
		if preserved.is_some() || facts.remote.is_some() {
			let mut bytes = du(dir);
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
			if let Some(rule) = skip_rule(root, &abs) {
				let bytes = du(&abs);
				w.skipped_bytes += bytes;
				w.receipts.push(ReceiptLine::Named { rule, rel, bytes });
			} else {
				visit(root, &abs, w, preserve);
			}
		} else if ft.is_file() {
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

/// Does this directory match a named-reproducible rule?
fn skip_rule(root: &Path, dir: &Path) -> Option<&'static str> {
	let rel = dir.strip_prefix(root).ok()?;
	let comps: Vec<&str> = rel.iter().filter_map(|c| c.to_str()).collect();
	RULES.iter().find_map(|r| {
		let pat: Vec<&str> = r.pattern.split('/').collect();
		(comps.len() >= pat.len()
			&& comps[comps.len() - pat.len()..] == pat[..]
			&& r
				.sibling
				.is_none_or(|s| dir.parent().is_some_and(|p| p.join(s).exists())))
		.then_some(r.pattern)
	})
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
pub(crate) fn du(dir: &Path) -> u64 {
	let Ok(rd) = fs::read_dir(dir) else { return 0 };
	rd.filter_map(|e| e.ok())
		.map(|e| {
			let Ok(ft) = e.file_type() else { return 0 };
			if ft.is_dir() {
				du(&e.path())
			} else if ft.is_file() {
				e.metadata().map(|m| m.len()).unwrap_or(0)
			} else {
				0
			}
		})
		.sum()
}

/// Hashes every file that the previous manifest can't vouch for —
/// unchanged `(size, mtime)` reuses the recorded hash. Parallel, streamed,
/// disk-bound. Files that fail to read move to the receipt. Returns
/// `(hashed, reused)`.
fn hash_all(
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
/// which the send may append `refused` lines (`crate::send`).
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
			ReceiptLine::Named { rule, rel, bytes } => {
				writeln!(w, "skip\t{rule}\t{rel}\t{bytes}")?
			},
			ReceiptLine::Git {
				rel,
				bytes,
				remote,
				commit,
				dirty,
				preserved,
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
	use std::sync::atomic::AtomicU32;

	use super::*;

	/// A scratch folder that takes itself away — kept on panic for the
	/// post-mortem, like `client::test_env::TmpDir`.
	struct TmpDir(PathBuf);

	impl TmpDir {
		fn new(test: &str) -> Self {
			static NTH: AtomicU32 = AtomicU32::new(0);
			let dir = std::env::temp_dir().join(format!(
				"dacru_ingest_{}_{test}_{}",
				std::process::id(),
				NTH.fetch_add(1, Ordering::Relaxed)
			));
			fs::remove_dir_all(&dir).ok();
			fs::create_dir_all(&dir).unwrap();
			Self(dir)
		}

		fn path(&self) -> &Path { &self.0 }
	}

	impl Drop for TmpDir {
		fn drop(&mut self) {
			if std::thread::panicking() {
				eprintln!(
					"test failed, keeping {} for the post-mortem",
					self.0.display()
				);
				return;
			}
			fs::remove_dir_all(&self.0).ok();
		}
	}

	fn put(root: &Path, rel: &str, contents: &[u8]) {
		let path = root.join(rel);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(path, contents).unwrap();
	}

	/// A git call the fixtures use — asserts success
	fn sh_git(dir: &Path, args: &[&str]) -> String {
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

	fn run(root: &Path, out: &Path) -> (Outcome, String, String) {
		run_preserving(root, out, None)
	}

	fn run_preserving(
		root: &Path,
		out: &Path,
		preserve: Option<Preserve>,
	) -> (Outcome, String, String) {
		let o = ingest(root, out, false, preserve).unwrap();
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
		let t = TmpDir::new("named");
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
	fn git_with_remote_is_receipted_and_skipped() {
		let t = TmpDir::new("git_remote");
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
		let t = TmpDir::new("preserved");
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
		let t = TmpDir::new("preserved_remote");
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
		let t = TmpDir::new("fallback");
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
		let t = TmpDir::new("git_no_remote");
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
		let t = TmpDir::new("hashes");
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
		let t = TmpDir::new("symlink");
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

	#[test]
	fn second_run_reuses_hashes_for_unchanged_files() {
		let t = TmpDir::new("rerun");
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
