//! `dacru rehearse <dirs…>` — the dry run: the full walk and skip ladder,
//! zero bytes uploaded, zero journal writes. The output is the ingest
//! plan as a summary a human can read before committing — the "biggest"
//! lines exist so a wrong rule is spotted here, not after an overnight
//! run. Takes the same folder list `watch` does, one summary each.
//! `--fast` skips hashing (the slow part) and with it the
//! already-on-your-node line — quick iteration while tuning rules.
//! The first-ingest ceremony (`ingest::run_cmd`) prints the same summary.

use std::{
	collections::HashSet,
	fmt::Write as _,
	io,
	path::{Path, PathBuf},
};

use client::secret::TokenStore;

use crate::ingest::{
	self, ReceiptLine, Walked, fmt_bytes, fmt_count, load_manifest, out_key,
};

/// The `dacru rehearse <dirs…>` entry — watch's dry run, so it takes
/// watch's list. One folder reads exactly as before; several become one
/// merged plan: a line per folder, then the totals `watch <dirs…>` would
/// actually add up to. A folder that can't be read is said and skipped —
/// it doesn't stop the rest.
pub fn run(data: &Path, dirs: &[PathBuf], fast: bool) -> i32 {
	let house = crate::rules::House::here(data);
	if let [dir] = dirs {
		return one(data, dir, fast, &house);
	}
	multi(data, dirs, fast, &house)
}

fn one(data: &Path, dir: &Path, fast: bool, house: &crate::rules::House) -> i32 {
	let root = match dir.canonicalize() {
		Ok(root) => root,
		Err(err) => {
			eprintln!("Couldn't read {}: {err}", dir.display());
			return 1;
		},
	};
	if !root.is_dir() {
		eprintln!(
			"{} isn't a folder — rehearse takes a folder.",
			dir.display()
		);
		return 1;
	}
	if let Some(wall) = house.wall(&root) {
		eprintln!("{}", wall.itself());
		return 1;
	}
	match summary(data, &root, fast, house) {
		Ok(s) => {
			print!("{s}");
			0
		},
		Err(err) => {
			eprintln!("Couldn't finish: {err}");
			1
		},
	}
}

/// Several folders, one answer. Each walk keeps its own manifest (that's
/// the hash-reuse key `watch` uses too), then everything merges into one
/// plan with each path prefixed by the folder it came from, so "biggest"
/// lines still say where a thing lives.
fn multi(data: &Path, dirs: &[PathBuf], fast: bool, house: &crate::rules::House) -> i32 {
	let mut code = 0;
	let mut merged = Walked::default();
	let mut roots: Vec<RootLine> = Vec::new();
	let mut already: Option<(u64, u64)> = None;
	// After the node fails to answer once, stop asking — one warning is
	// enough, and every later folder just counts it all the same way
	let mut ask = !fast;
	for dir in dirs {
		let root = match dir.canonicalize() {
			Ok(root) => root,
			Err(err) => {
				eprintln!("Couldn't read {}: {err}", dir.display());
				code = 1;
				continue;
			},
		};
		if !root.is_dir() {
			eprintln!("{} isn't a folder — rehearse takes folders.", dir.display());
			code = 1;
			continue;
		}
		if let Some(wall) = house.wall(&root) {
			eprintln!("{}", wall.itself());
			code = 1;
			continue;
		}
		if let Err(err) = fs_check(&root) {
			eprintln!("Couldn't read {}: {err}", dir.display());
			code = 1;
			continue;
		}
		let mut walked = Walked::default();
		ingest::visit(&root, &root, &mut walked, None, house);
		let answered = if ask {
			let a = already_there(data, &root, &mut walked);
			ask = a.is_some();
			a
		} else {
			None
		};
		let kept_bytes: u64 = walked.files.iter().map(|f| f.size).sum();
		let (a_files, a_bytes) = answered.unwrap_or((0, 0));
		if answered.is_some() {
			let t = already.get_or_insert((0, 0));
			t.0 += a_files;
			t.1 += a_bytes;
		}
		roots.push(RootLine {
			label: dir.display().to_string(),
			bytes: kept_bytes + walked.skipped_bytes,
			save_bytes: kept_bytes - a_bytes,
		});
		absorb(&mut merged, walked, &roots.last().unwrap().label);
	}
	if roots.is_empty() {
		return code.max(1);
	}
	let mut p = plan(Path::new(""), &merged, already);
	p.roots = roots;
	print!("{}", render(&format!("{} folders", p.roots.len()), &p));
	code
}

/// Folds one folder's walk into the merged one, prefixing every relative
/// path with the folder as the person named it.
fn absorb(merged: &mut Walked, walked: Walked, label: &str) {
	let pre = |rel: &str| {
		if rel.is_empty() {
			label.to_string()
		} else {
			format!("{label}/{rel}")
		}
	};
	for mut f in walked.files {
		f.rel = pre(&f.rel);
		merged.files.push(f);
	}
	for mut l in walked.links {
		l.rel = pre(&l.rel);
		merged.links.push(l);
	}
	for mut line in walked.receipts {
		match &mut line {
			ReceiptLine::Named { rel, .. }
			| ReceiptLine::Git { rel, .. }
			| ReceiptLine::House { rel, .. }
			| ReceiptLine::Symlink { rel, .. }
			| ReceiptLine::Special { rel }
			| ReceiptLine::Unreadable { rel, .. } => *rel = pre(rel),
		}
		merged.receipts.push(line);
	}
	merged.skipped_bytes += walked.skipped_bytes;
	merged.secret_bytes += walked.secret_bytes;
}

/// The whole rehearsal as one string: walk + ladder (+ hash and the
/// have-check unless `fast`), rendered. Reads a previous manifest for
/// hash reuse but writes nothing at all.
pub(crate) fn summary(
	data: &Path,
	root: &Path,
	fast: bool,
	house: &crate::rules::House,
) -> io::Result<String> {
	// Fail loudly if the root itself can't be read — like the ingest
	fs_check(root)?;
	// The dry run tells the same truth the real run would, house included
	if let Some(wall) = house.wall(root) {
		return Err(io::Error::other(wall.itself()));
	}
	let mut walked = Walked::default();
	ingest::visit(root, root, &mut walked, None, house);
	let already = if fast {
		None
	} else {
		already_there(data, root, &mut walked)
	};
	Ok(render(
		&root.display().to_string(),
		&plan(root, &walked, already),
	))
}

fn fs_check(root: &Path) -> io::Result<()> { std::fs::read_dir(root).map(|_| ()) }

/// The dedup rung, dry: hash (reusing the previous manifest's records),
/// ask the node what it has, upload nothing. `None` when there's nobody
/// to ask — not signed in, or the node never answered.
fn already_there(data: &Path, root: &Path, walked: &mut Walked) -> Option<(u64, u64)> {
	let Some(token) = client::secret::FileToken::new(data.join("token")).get() else {
		eprintln!("Sign in to see what's already on your node — counting it all.");
		return None;
	};
	let prev = load_manifest(
		&data
			.join("ingest")
			.join(out_key(root))
			.join("manifest.jsonl"),
	);
	println!("Reading {} files...", fmt_count(walked.files.len()));
	ingest::hash_all(walked, &prev);
	let mut seen = HashSet::new();
	let unique: Vec<String> = walked
		.files
		.iter()
		.filter_map(|f| f.hash.as_deref())
		.filter(|h| seen.insert(*h))
		.map(String::from)
		.collect();
	let cfg = crate::send::config(crate::node_url(data, None));
	let rt = tokio::runtime::Runtime::new().expect("a tokio runtime");
	let missing: HashSet<String> =
		match rt.block_on(client::batch::have(&cfg, Some(&token), None, &unique)) {
			Ok(v) => v.into_iter().collect(),
			Err(why) => {
				eprintln!("Couldn't ask your node what it has ({why}) — counting it all.");
				return None;
			},
		};
	let (mut files, mut bytes) = (0, 0);
	for f in &walked.files {
		if f.hash.as_deref().is_some_and(|h| !missing.contains(h)) {
			files += 1;
			bytes += f.size;
		}
	}
	Some((files, bytes))
}

/// One skip line of the summary: a category, its bytes, and a count with
/// its unit — `1,204 dirs`, `61 repos`, `96k files`.
struct SkipLine {
	category: &'static str,
	bytes: u64,
	count: u64,
	unit: &'static str,
	note: &'static str,
}

/// One folder's line in a multi-folder rehearsal — the folder as the
/// person named it, what it weighs, and what it would send.
struct RootLine {
	label: String,
	bytes: u64,
	save_bytes: u64,
}

/// The numbers the summary renders — all derived, nothing re-walked
struct Plan {
	total_files: u64,
	total_bytes: u64,
	save_files: u64,
	save_bytes: u64,
	skips: Vec<SkipLine>,
	/// Top kept files by size — `(rel, bytes)`
	biggest_kept: Vec<(String, u64)>,
	/// Top skipped dirs/repos by size — `(rel, bytes)`
	biggest_skipped: Vec<(String, u64)>,
	/// dacru's own walls the walk went around, in its own words — no bytes
	/// to report, because none of it was ever yours to carry
	house: Vec<String>,
	media_files: u64,
	media_bytes: u64,
	/// One line per folder when several were rehearsed together; empty for
	/// a single folder
	roots: Vec<RootLine>,
}

/// How many "biggest" entries each tuning line shows
const TOP: usize = 5;

fn plan(root: &Path, walked: &Walked, already: Option<(u64, u64)>) -> Plan {
	let kept_files = walked.files.len() as u64;
	let kept_bytes: u64 = walked.files.iter().map(|f| f.size).sum();
	// The ladder's lines, grouped: named rules by category, repos as one
	let mut cats: Vec<SkipLine> = Vec::new();
	let mut add = |category, bytes, count, unit, note| match cats
		.iter_mut()
		.find(|c| c.category == category)
	{
		Some(c) => {
			c.bytes += bytes;
			c.count += count;
		},
		None => cats.push(SkipLine {
			category,
			bytes,
			count,
			unit,
			note,
		}),
	};
	let mut skipped_files = 0;
	let mut biggest_skipped = Vec::new();
	let mut house = Vec::new();
	for line in &walked.receipts {
		match line {
			ReceiptLine::House { which, rel } => house.push(which.passing(&root.join(rel))),
			ReceiptLine::Named {
				rule,
				rel,
				bytes,
				files,
			} => {
				// Secrets mix dirs and files under one line, and the note says
				// the true reason — they are the one skip nobody can rebuild
				let (unit, note) = if rule.secret() {
					("items", " (never sent)")
				} else {
					("dirs", "")
				};
				add(rule.category, *bytes, 1, unit, note);
				skipped_files += files;
				biggest_skipped.push((rel.clone(), *bytes));
			},
			ReceiptLine::Git {
				rel, bytes, files, ..
			} => {
				add(
					"git clones",
					*bytes,
					1,
					"repos",
					" (remote + commit written down)",
				);
				skipped_files += files;
				biggest_skipped.push((rel.clone(), *bytes));
			},
			ReceiptLine::Unreadable { bytes, .. } if *bytes > 0 => {
				add("unreadable", *bytes, 1, "files", "");
				skipped_files += 1;
			},
			_ => {},
		}
	}
	let (already_files, already_bytes) = already.unwrap_or((0, 0));
	if already.is_some() {
		add(
			"already on your node",
			already_bytes,
			already_files,
			"files",
			"",
		);
	}
	cats.sort_by_key(|c| std::cmp::Reverse(c.bytes));
	biggest_skipped.sort_by_key(|(_, b)| std::cmp::Reverse(*b));
	biggest_skipped.truncate(TOP);

	let mut biggest_kept: Vec<(String, u64)> = walked
		.files
		.iter()
		.map(|f| (f.rel.clone(), f.size))
		.collect();
	biggest_kept.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
	biggest_kept.truncate(TOP);

	let (mut media_files, mut media_bytes) = (0, 0);
	for f in &walked.files {
		if is_media(&f.rel) {
			media_files += 1;
			media_bytes += f.size;
		}
	}
	Plan {
		total_files: kept_files + skipped_files + walked.links.len() as u64,
		total_bytes: kept_bytes + walked.skipped_bytes,
		save_files: kept_files - already_files,
		save_bytes: kept_bytes - already_bytes,
		skips: cats,
		biggest_kept,
		biggest_skipped,
		house,
		media_files,
		media_bytes,
		roots: Vec::new(),
	}
}

/// Photos & videos, by extension — a count and its bytes, nothing fancier
const MEDIA_EXTS: &[&str] = &[
	// photos
	"jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "avif", "tif", "tiff", "bmp",
	// camera raw
	"raw", "cr2", "cr3", "nef", "arw", "orf", "rw2", "dng", "raf", // videos
	"mp4", "mov", "avi", "mkv", "webm", "m4v", "mpg", "mpeg", "mts", "m2ts", "3gp",
];

fn is_media(rel: &str) -> bool {
	rel
		.rsplit_once('.')
		.is_some_and(|(_, ext)| MEDIA_EXTS.contains(&ext.to_ascii_lowercase().as_str()))
}

fn render(name: &str, p: &Plan) -> String {
	let mut s = String::new();
	let _ = writeln!(
		s,
		"Walked {name} — {} files, {}",
		fmt_count(p.total_files as usize),
		fmt_bytes(p.total_bytes)
	);
	if !p.roots.is_empty() {
		let width = p.roots.iter().map(|r| r.label.len()).max().unwrap_or(0);
		for r in &p.roots {
			let _ = writeln!(
				s,
				"  {:<width$}  {:>8}  would save {}",
				r.label,
				fmt_bytes(r.bytes),
				fmt_bytes(r.save_bytes)
			);
		}
	}
	let _ = writeln!(
		s,
		"Would save {} ({} files)",
		fmt_bytes(p.save_bytes),
		fmt_count(p.save_files as usize)
	);
	if !p.skips.is_empty() {
		let total: u64 = p.skips.iter().map(|c| c.bytes).sum();
		let _ = writeln!(s, "Would skip {}:", fmt_bytes(total));
		let width = p.skips.iter().map(|c| c.category.len()).max().unwrap_or(0);
		for c in &p.skips {
			let _ = writeln!(
				s,
				"  {:<width$}  {:>8}  {:>7} {}{}",
				c.category,
				fmt_bytes(c.bytes),
				fmt_count(c.count as usize),
				c.unit,
				c.note
			);
		}
	}
	let side = |items: &[(String, u64)]| {
		items
			.iter()
			.map(|(rel, b)| format!("{rel} {}", fmt_bytes(*b)))
			.collect::<Vec<_>>()
			.join(" · ")
	};
	if !p.biggest_kept.is_empty() {
		let _ = writeln!(s, "Biggest coming along: {}", side(&p.biggest_kept));
	}
	if !p.biggest_skipped.is_empty() {
		let _ = writeln!(s, "Biggest left behind:  {}", side(&p.biggest_skipped));
	}
	for line in &p.house {
		let _ = writeln!(s, "{line}");
	}
	if p.media_files > 0 {
		let _ = writeln!(
			s,
			"Photos & videos found: {} ({})",
			fmt_count(p.media_files as usize),
			fmt_bytes(p.media_bytes)
		);
	}
	s
}

#[cfg(test)]
mod tests {
	use std::{
		fs,
		path::PathBuf,
		process::{Command, Stdio},
	};

	use common::test_env::TmpDir;

	use super::*;

	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("dacru_rehearse", test) }

	/// A house with no walls — most of these fixtures are about the ladder
	fn nowhere() -> crate::rules::House {
		crate::rules::House::new(Path::new("/nonexistent/dacru"), &[])
	}

	fn put(root: &Path, rel: &str, contents: &[u8]) {
		let path = root.join(rel);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(path, contents).unwrap();
	}

	fn sh_git(dir: &Path, args: &[&str]) {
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
	}

	/// A little home: docs, a photo, a movie, node_modules, a cargo
	/// target, and a clone with a remote
	fn fixture(t: &TmpDir) -> PathBuf {
		let root = t.path().join("home");
		put(&root, "docs/a.txt", b"hello");
		put(&root, "pics/photo.JPG", &[1u8; 40]);
		put(&root, "movie.mp4", &[2u8; 900]);
		put(&root, "site/node_modules/x.js", &[7u8; 30]);
		put(&root, "proj/Cargo.toml", b"[package]");
		put(&root, "proj/target/debug/bin", &[1u8; 70]);
		let repo = root.join("code/repo");
		put(&root, "code/repo/tracked.txt", &[3u8; 50]);
		sh_git(&repo, &["init", "-q"]);
		sh_git(&repo, &["add", "."]);
		sh_git(&repo, &["commit", "-q", "-m", "one"]);
		sh_git(&repo, &[
			"remote",
			"add",
			"origin",
			"https://example.com/r.git",
		]);
		root
	}

	#[test]
	fn the_plan_reads_right_and_writes_nothing() {
		let t = tmp_dir("plan");
		let root = fixture(&t);
		let data = t.path().join("data");

		let s = summary(&data, &root, true, &nowhere()).unwrap();

		// 5 kept files (a.txt, photo, movie, Cargo.toml, .git of the repo is
		// skipped whole) — the walked line counts skipped ones too
		assert!(s.starts_with(&format!("Walked {}", root.display())), "{s}");
		// a.txt 5 + photo 40 + movie 900 + Cargo.toml 9 — the repo stays home
		assert!(s.contains("Would save 954B (4 files)"), "{s}");
		assert!(s.contains("Would skip"), "{s}");
		assert!(s.contains("node_modules"), "{s}");
		assert!(s.contains("30B"), "{s}");
		assert!(s.contains("1 dirs"), "{s}");
		assert!(s.contains("build output"), "{s}");
		assert!(
			s.contains("git clones") && s.contains("(remote + commit written down)"),
			"{s}"
		);
		assert!(s.contains("1 repos"), "{s}");
		// The tuning lines: the movie is the biggest keep, the repo or the
		// target the biggest skip
		assert!(s.contains("Biggest coming along: movie.mp4 900B"), "{s}");
		assert!(s.contains("Biggest left behind:  "), "{s}");
		assert!(s.contains("proj/target 70B"), "{s}");
		// Media by extension, case-insensitive
		assert!(s.contains("Photos & videos found: 2 (940B)"), "{s}");
		// The dry run's whole point: nothing written anywhere
		assert!(!data.exists(), "a rehearsal writes nothing");
	}

	#[test]
	fn fast_skips_hashing_and_the_dedup_line_never_appears_offline() {
		let t = tmp_dir("fast");
		let root = t.path().join("home");
		put(&root, "a.txt", b"hello");
		let data = t.path().join("data");

		// Not signed in: the slow path hashes but has nobody to ask —
		// both modes agree, and neither shows the dedup line
		let fast = summary(&data, &root, true, &nowhere()).unwrap();
		let slow = summary(&data, &root, false, &nowhere()).unwrap();
		assert!(!fast.contains("already on your node"));
		assert!(!slow.contains("already on your node"));
		assert!(fast.contains("Would save 5B (1 files)"), "{fast}");
		assert!(slow.contains("Would save 5B (1 files)"), "{slow}");
		assert!(!data.exists(), "a rehearsal writes nothing");
	}

	#[test]
	fn several_folders_become_one_plan_and_names_say_where_things_live() {
		let t = tmp_dir("multi");
		let a = t.path().join("a");
		let b = t.path().join("b");
		put(&a, "keep.txt", &[1u8; 10]);
		put(&a, "site/node_modules/x.js", &[2u8; 20]);
		put(&b, "movie.mp4", &[3u8; 40]);

		let house = nowhere();
		let mut merged = Walked::default();
		for (root, label) in [(&a, "a"), (&b, "b")] {
			let mut w = Walked::default();
			ingest::visit(root, root, &mut w, None, &house);
			absorb(&mut merged, w, label);
		}
		let mut p = plan(Path::new(""), &merged, None);
		p.roots = vec![
			RootLine {
				label: "a".into(),
				bytes: 30,
				save_bytes: 10,
			},
			RootLine {
				label: "b".into(),
				bytes: 40,
				save_bytes: 40,
			},
		];
		let s = render("2 folders", &p);

		// One header, the folders' own lines, then merged totals
		assert!(s.starts_with("Walked 2 folders — 3 files, 70B"), "{s}");
		assert!(s.contains("would save 10B"), "{s}");
		assert!(s.contains("Would save 50B (2 files)"), "{s}");
		// The skip table merged across folders…
		assert!(s.contains("node_modules"), "{s}");
		// …and the biggest lines say which folder a thing lives in
		assert!(s.contains("b/movie.mp4"), "{s}");
		assert!(s.contains("a/site/node_modules"), "{s}");
	}

	#[test]
	fn the_walked_line_counts_the_skipped_files_too() {
		let t = tmp_dir("totals");
		let root = t.path().join("home");
		put(&root, "keep.txt", &[1u8; 10]);
		put(&root, "site/node_modules/a.js", &[2u8; 20]);
		put(&root, "site/node_modules/deep/b.js", &[2u8; 30]);
		let data = t.path().join("data");

		let s = summary(&data, &root, true, &nowhere()).unwrap();

		assert!(s.contains("Walked") && s.contains("3 files, 60B"), "{s}");
		assert!(s.contains("Would save 10B (1 files)"), "{s}");
		assert!(s.contains("2 files") || s.contains("1 dirs"), "{s}");
	}

	/// The dry run has to tell the same truth the real run would: the same
	/// walls, walked around, and said out loud in the plan.
	#[test]
	fn the_dry_run_walks_around_the_house_too() {
		let t = tmp_dir("house");
		let root = t.path().join("home");
		put(&root, "Photos/lake.jpg", &[1u8; 40]);
		let mount = root.join("tale");
		put(&mount, "chunks/groceries.md", b"# Groceries\n");
		let data = root.join(".local/share/dacru");
		put(&data, "token", b"v4.local.THE-TOKEN-ITSELF");
		let house = crate::rules::House::new(&data, &[mount]);

		let s = summary(&data, &root, true, &house).unwrap();

		assert!(
			s.contains(&format!(
				"Walking around your mount at {}.",
				root.join("tale").display()
			)),
			"{s}"
		);
		assert!(
			s.contains(&format!(
				"Walking around dacru's own folder at {}.",
				data.display()
			)),
			"{s}"
		);
		// Only the person's own file counts — the token and the mount's
		// render of it are nobody's to send
		assert!(s.contains("Would save 40B (1 files)"), "{s}");
		assert!(s.contains("Walked") && s.contains("1 files, 40B"), "{s}");

		// And pointed straight at a wall, the rehearsal says so instead
		let why = summary(&data, &data, true, &house).unwrap_err();
		assert!(
			why.to_string().contains("none of it is yours to send"),
			"{why}"
		);
	}

	#[test]
	fn first_run_flips_once_the_receipt_exists() {
		let t = tmp_dir("first");
		let root = t.path().join("home");
		put(&root, "a.txt", b"hello");
		let data = t.path().join("data");

		assert!(ingest::first_run(&data, &root), "never ingested");
		ingest::run_local(&data, &root, false).unwrap();
		assert!(!ingest::first_run(&data, &root), "the receipt is the tell");
	}
}
