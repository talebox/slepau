//! The one walk: read_dir → sort → stat → receipt, symlinks recorded and
//! never followed, the House a wall by name *and* by ancestry.
//!
//! Two copies of this skeleton had grown apart (D8) — the ingest's and the
//! takeout's — and the differences were bugs, not choices: the takeout
//! never checked the House, so a mount inside an export folder would have
//! been walked; and the ingest let a preserved repo's dirty files into the
//! manifest **without asking the secrets ladder**, so an untracked `.env`
//! rode out of a git repo and uploaded (R2).
//!
//! So the skeleton is here, once, and the policy is a [`Sight`]. The rules
//! it will not delegate:
//!
//! - **every file enters through [`Sight::file`]**, and the walk runs
//!   [`crate::rules::matching_file`] first. Even the files a caller
//!   explicitly asks to carry ([`Step::OverExcept`]) come through that
//!   door, so no future caller can push a secret past it.
//! - **the House is a wall at a folder and above it** ([`Sight::wall`] and
//!   `wall_or_within`, R6). `dacru ingest ~/tale/anything` used to be
//!   accepted and walk the live mount, filing the node's own render back
//!   into itself.
//! - **symlinks are recorded, never followed** — the name rides, the target
//!   goes in the receipt.
//! - **recursion is bounded by a `(dev, ino)` set**. A bind mount pointing
//!   back up used to loop forever.

use std::{
	collections::{HashMap, HashSet},
	fs, io,
	os::unix::fs::MetadataExt,
	path::{Path, PathBuf},
};

use crate::rules::{House, Rule, Which};

/// Where the walk is, in both spellings a caller needs.
pub struct Found<'a> {
	/// The absolute path
	pub abs: &'a Path,
	/// Relative to the walk's root, `/`-separated. `""` is the root itself.
	pub rel: &'a str,
}

/// What to do with a directory the walk is standing in front of.
pub enum Step {
	/// Walk into it.
	In,
	/// Leave it alone. The caller has already said why.
	Over,
	/// Leave it alone, except for these — named relative to the directory.
	/// A preserved git repo's uncommitted work is the case this exists for:
	/// the bundle has the history, and the dirty files ride the regular
	/// ingest so today's work doesn't die with the laptop.
	///
	/// They go through the secrets ladder like anything else (R2); what
	/// actually rode comes back in [`Sight::rode`].
	OverExcept(Vec<PathBuf>),
}

/// What rode out of a folder the walk otherwise went around.
#[derive(Default)]
pub struct Rode {
	pub bytes: u64,
	pub files: u64,
}

/// The policy half of a walk. Every method is a receipt waiting to be
/// written; the skeleton decides nothing a caller might want differently.
pub trait Sight {
	/// The directory itself, before anything in it is looked at. `sizes`
	/// is the walk's weigher, for a caller that has to know what a folder
	/// holds before it decides to go around it (the git rung does).
	fn about(&mut self, at: &Found, sizes: &mut Sizes) -> Step {
		let _ = (at, sizes);
		Step::In
	}

	/// Every *file* name in this directory, handed over before any of them
	/// is dealt with — a takeout pairs `.json` sidecars to photos by name,
	/// and can only do it once it has seen the whole listing.
	fn listing(&mut self, at: &Found, names: &[&str]) { let _ = (at, names); }

	/// One file, past the secrets ladder.
	fn file(&mut self, at: &Found, md: &fs::Metadata);

	/// A symlink: its name rides, its target is the receipt's.
	fn link(&mut self, at: &Found, target: &str, mtime: u64);

	/// A fifo, a socket, a device.
	fn special(&mut self, at: &Found);

	/// Something the walk gave up on, with the reason to write down.
	fn unreadable(&mut self, at: &Found, why: &str);

	/// A named rule matched something the walk found on its own. `bytes`
	/// and `files` are the whole weight of it, and they are the caller's
	/// to add to the "left behind" total.
	fn ruled(&mut self, at: &Found, rule: &'static Rule, bytes: u64, files: u64);

	/// The secrets ladder kept back a file the caller had asked to carry
	/// ([`Step::OverExcept`]). Worth a receipt line and worth counting as a
	/// secret — but **not** as newly left-behind bytes: they are already
	/// inside the weight of the folder they sit in.
	fn held_back(&mut self, at: &Found, rule: &'static Rule, bytes: u64);

	/// What rode out of an [`Step::OverExcept`] folder, once.
	fn rode(&mut self, at: &Found, rode: &Rode) { let _ = (at, rode); }

	/// One of dacru's own walls, walked around.
	fn wall(&mut self, at: &Found, which: Which);
}

/// What the walk knows about the weight of the folders it goes around,
/// remembered by `(dev, ino, mtime)`.
///
/// `du_all` on every named skip is what made a `watch` pass expensive: a
/// 100k-file `node_modules` was stat-walked in full every sixty seconds,
/// forever, to put a number in a receipt (P7). Kept across passes, it is
/// walked once.
#[derive(Default)]
pub struct Sizes {
	seen: HashMap<(u64, u64, u64), (u64, u64)>,
}

impl Sizes {
	/// `(bytes, files)` under `dir`.
	///
	/// A folder whose *contents* changed without its own mtime moving keeps
	/// the number we already had. That is a byte count in a receipt, not a
	/// decision about what to carry — and re-walking a cache directory
	/// every minute to keep it perfect is the cost this exists to refuse.
	pub fn of(&mut self, dir: &Path) -> (u64, u64) {
		let Some(key) = fs::metadata(dir)
			.ok()
			.map(|md| (md.dev(), md.ino(), crate::hashing::mtime_ns(&md)))
		else {
			return du_all(dir);
		};
		if let Some(known) = self.seen.get(&key) {
			return *known;
		}
		let weight = du_all(dir);
		self.seen.insert(key, weight);
		weight
	}
}

/// The walk's standing ground: dacru's own walls, and [`Sizes`].
///
/// One object because both halves are per-*pass* state, not per-process:
/// `watch` re-resolves the walls at the top of every pass — a mount that
/// came up an hour into a run has to become a wall (R5) — while keeping
/// the folder sizes.
pub struct Ground {
	house: House,
	pub sizes: Sizes,
}

impl Ground {
	/// The walls a verb run from this data dir has to walk around.
	pub fn here(data: &Path) -> Ground { Ground::of(House::here(data)) }

	/// The same, with the walls handed in — what `adopt` uses (it has
	/// already found the mount) and what the tests use.
	pub fn of(house: House) -> Ground {
		Ground {
			house,
			sizes: Sizes::default(),
		}
	}

	/// Resolve the walls again, keeping what we know about folder sizes.
	/// A mount started — or a folder adopted — after a `watch` began is a
	/// wall from the next pass on (R5).
	pub fn reground(&mut self, data: &Path) { self.house = House::here(data); }

	pub fn house(&self) -> &House { &self.house }
}

/// One walk, from `root` down.
///
/// `Err` only when the root itself is refused: a wall (at it or above it),
/// or a folder that can't be read at all. Everything deeper degrades to a
/// receipt line, because a walk that stops at the first unreadable corner
/// of a home is a walk that never finishes one.
pub fn walk(root: &Path, ground: &mut Ground, sight: &mut dyn Sight) -> io::Result<()> {
	if let Some(wall) = ground.house.wall_or_within(root) {
		return Err(io::Error::other(wall.itself()));
	}
	// Loud if the root itself can't be read
	fs::read_dir(root)?;
	let mut seen = HashSet::new();
	mark(&mut seen, root);
	visit(root, root, "", ground, sight, &mut seen);
	Ok(())
}

/// One directory: the caller's policy for the directory itself, then the
/// house and the rules for each child. Sorted, so re-runs are
/// byte-identical.
fn visit(
	root: &Path,
	dir: &Path,
	rel_dir: &str,
	ground: &mut Ground,
	sight: &mut dyn Sight,
	seen: &mut HashSet<(u64, u64)>,
) {
	match sight.about(
		&Found {
			abs: dir,
			rel: rel_dir,
		},
		&mut ground.sizes,
	) {
		Step::In => {},
		Step::Over => return,
		Step::OverExcept(names) => {
			let mut rode = Rode::default();
			for name in names {
				let abs = dir.join(&name);
				let rel = rel(root, &abs);
				let at = Found {
					abs: &abs,
					rel: &rel,
				};
				// Gone, or never a plain file: the folder's own line covers it
				let Ok(md) = abs.symlink_metadata() else {
					continue;
				};
				if !md.is_file() {
					continue;
				}
				// R2: the ladder is on this side of the door, always
				if let Some(rule) = crate::rules::matching_file(root, &abs) {
					sight.held_back(&at, rule, md.len());
					continue;
				}
				rode.bytes += md.len();
				rode.files += 1;
				sight.file(&at, &md);
			}
			sight.rode(
				&Found {
					abs: dir,
					rel: rel_dir,
				},
				&rode,
			);
			return;
		},
	}
	let entries = match fs::read_dir(dir) {
		Ok(rd) => {
			let mut v: Vec<_> = rd.filter_map(|e| e.ok()).collect();
			v.sort_by_key(|e| e.file_name());
			v
		},
		Err(err) => {
			sight.unreadable(
				&Found {
					abs: dir,
					rel: rel_dir,
				},
				&err.to_string(),
			);
			return;
		},
	};
	// The whole listing before any of it is dealt with — a sidecar can only
	// be paired to its photo by somebody who has seen both names
	let names: Vec<String> = entries
		.iter()
		.filter(|e| e.file_type().is_ok_and(|ft| ft.is_file()))
		.map(|e| e.file_name().to_string_lossy().into_owned())
		.collect();
	let borrowed: Vec<&str> = names.iter().map(String::as_str).collect();
	sight.listing(
		&Found {
			abs: dir,
			rel: rel_dir,
		},
		&borrowed,
	);
	for entry in entries {
		let abs = entry.path();
		let rel = rel(root, &abs);
		let at = Found {
			abs: &abs,
			rel: &rel,
		};
		let Ok(ft) = entry.file_type() else {
			sight.unreadable(&at, "couldn't stat");
			continue;
		};
		if ft.is_symlink() {
			let target = fs::read_link(&abs)
				.map(|t| t.to_string_lossy().into_owned())
				.unwrap_or_default();
			let mtime = abs
				.symlink_metadata()
				.map(|md| crate::hashing::mtime_ns(&md))
				.unwrap_or(0);
			sight.link(&at, &target, mtime);
		} else if ft.is_dir() {
			// The house first: a wall named `node_modules` is still a wall,
			// and the mount is the one directory we must not weigh
			if let Some(wall) = ground.house.wall(&abs) {
				sight.wall(&at, wall.which);
			} else if let Some(rule) = crate::rules::matching(root, &abs) {
				let (bytes, files) = ground.sizes.of(&abs);
				sight.ruled(&at, rule, bytes, files);
			} else if !mark(seen, &abs) {
				// A bind mount (or anything else) pointing back at a folder
				// this walk already went through. Written down, never followed.
				sight.unreadable(&at, "already walked — this folder loops back");
			} else {
				visit(root, &abs, &rel, ground, sight, seen);
			}
		} else if ft.is_file() {
			// Secret-shaped files never leave this machine — receipted, not
			// carried
			if let Some(rule) = crate::rules::matching_file(root, &abs) {
				let bytes = entry.metadata().map(|md| md.len()).unwrap_or(0);
				sight.ruled(&at, rule, bytes, 1);
				continue;
			}
			match entry.metadata() {
				Ok(md) => sight.file(&at, &md),
				Err(err) => sight.unreadable(&at, &err.to_string()),
			}
		} else {
			sight.special(&at);
		}
	}
}

/// Remembers a directory by `(dev, ino)`. `false` means we have been here
/// before on this walk.
fn mark(seen: &mut HashSet<(u64, u64)>, dir: &Path) -> bool {
	match fs::metadata(dir) {
		Ok(md) => seen.insert((md.dev(), md.ino())),
		// A folder we can't stat can't loop either — the walk's own
		// read_dir will say what's wrong with it
		Err(_) => true,
	}
}

/// A path relative to the walk's root, `/`-separated.
pub fn rel(root: &Path, abs: &Path) -> String {
	abs
		.strip_prefix(root)
		.unwrap_or(abs)
		.to_string_lossy()
		.into_owned()
}

/// Bytes under a subtree we're not carrying — files only, symlinks not
/// followed, unreadable corners count as zero (they weren't going anywhere
/// either).
pub fn du(dir: &Path) -> u64 { du_all(dir).0 }

/// [`du`] plus a file count — the rehearsal's "how many" beside the bytes.
pub fn du_all(dir: &Path) -> (u64, u64) {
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

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;

	use super::*;

	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("dacru_walk", test) }

	fn put(root: &Path, rel: &str, contents: &[u8]) {
		let path = root.join(rel);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(path, contents).unwrap();
	}

	/// A sight that writes down everything it is told, in one flat list —
	/// enough to assert what the skeleton did and in what order.
	#[derive(Default)]
	struct Notes {
		said: Vec<String>,
		/// What `about` should answer for these rel paths
		over: HashMap<String, Step>,
	}

	impl Sight for Notes {
		fn about(&mut self, at: &Found, _sizes: &mut Sizes) -> Step {
			match self.over.remove(at.rel) {
				Some(step) => {
					self.said.push(format!("about {} -> policy", at.rel));
					step
				},
				None => Step::In,
			}
		}

		fn listing(&mut self, at: &Found, names: &[&str]) {
			self.said.push(format!("listing {} {names:?}", at.rel));
		}

		fn file(&mut self, at: &Found, md: &fs::Metadata) {
			self.said.push(format!("file {} {}", at.rel, md.len()));
		}

		fn link(&mut self, at: &Found, target: &str, mtime: u64) {
			let dated = if mtime > 0 { "dated" } else { "undated" };
			self
				.said
				.push(format!("link {} -> {target} {dated}", at.rel));
		}

		fn special(&mut self, at: &Found) { self.said.push(format!("special {}", at.rel)); }

		fn unreadable(&mut self, at: &Found, why: &str) {
			self.said.push(format!("unreadable {} ({why})", at.rel));
		}

		fn ruled(&mut self, at: &Found, rule: &'static Rule, bytes: u64, files: u64) {
			self
				.said
				.push(format!("ruled {} {} {bytes} {files}", at.rel, rule.pattern));
		}

		fn held_back(&mut self, at: &Found, rule: &'static Rule, bytes: u64) {
			self
				.said
				.push(format!("held {} {} {bytes}", at.rel, rule.pattern));
		}

		fn rode(&mut self, at: &Found, rode: &Rode) {
			self
				.said
				.push(format!("rode {} {} {}", at.rel, rode.bytes, rode.files));
		}

		fn wall(&mut self, at: &Found, which: Which) {
			self.said.push(format!("wall {} {}", at.rel, which.word()));
		}
	}

	fn nowhere() -> Ground { Ground::of(House::new(Path::new("/nonexistent/dacru"), &[])) }

	#[test]
	fn the_skeleton_sorts_stats_and_never_follows_a_link() {
		let t = tmp_dir("shape");
		let root = t.path().join("home");
		put(&root, "b.txt", b"two");
		put(&root, "a.txt", b"one");
		put(&root, "deep/inside.txt", b"deeper");
		std::os::unix::fs::symlink(root.join("deep"), root.join("window")).unwrap();

		let mut notes = Notes::default();
		walk(&root, &mut nowhere(), &mut notes).unwrap();

		assert_eq!(notes.said, [
			"listing  [\"a.txt\", \"b.txt\"]".to_string(),
			"file a.txt 3".into(),
			"file b.txt 3".into(),
			"listing deep [\"inside.txt\"]".into(),
			"file deep/inside.txt 6".into(),
			// The link's own name, and nothing behind it
			"link window -> ".to_string() + &root.join("deep").display().to_string() + " dated",
		]);
	}

	/// R2, at the seam: a file a caller explicitly asks to carry still has
	/// to get past the secrets ladder.
	#[test]
	fn a_file_the_caller_asks_for_still_meets_the_secrets_ladder() {
		let t = tmp_dir("except");
		let root = t.path().join("home");
		put(&root, "repo/clean.txt", b"committed");
		put(&root, "repo/work.txt", b"uncommitted");
		put(&root, "repo/.env", b"SECRET=1");

		let mut notes = Notes::default();
		notes.over.insert(
			"repo".into(),
			Step::OverExcept(vec![
				PathBuf::from("work.txt"),
				PathBuf::from(".env"),
				PathBuf::from("vanished.txt"),
			]),
		);
		walk(&root, &mut nowhere(), &mut notes).unwrap();

		assert_eq!(notes.said, [
			"listing  []",
			"about repo -> policy",
			"file repo/work.txt 11",
			"held repo/.env .env* 8",
			// What rode: the one file, never the secret, never the missing one
			"rode repo 11 1",
		]);
	}

	/// R6: the house is a wall at a folder *and* above it. Pointed inside
	/// the mount, the walk refuses rather than filing the node's own render
	/// back into itself.
	#[test]
	fn a_wall_stops_the_walk_at_it_and_under_it() {
		let t = tmp_dir("house");
		let root = t.path().join("home");
		put(&root, "Photos/lake.jpg", b"water");
		let mount = root.join("tale");
		put(&mount, "hosts/anna/Photos/lake.jpg", b"water");
		let data = root.join(".local/share/dacru");
		put(&data, "token", b"v4.local.TOKEN");
		let house = || House::new(&data, std::slice::from_ref(&mount));

		// Beside it: walked around, and said out loud
		let mut notes = Notes::default();
		walk(&root, &mut Ground::of(house()), &mut notes).unwrap();
		assert!(
			notes.said.contains(&"wall tale mount".to_string()),
			"{:?}",
			notes.said
		);
		assert!(
			notes
				.said
				.contains(&"wall .local/share/dacru data".to_string()),
			"{:?}",
			notes.said
		);
		assert!(
			!notes.said.iter().any(|s| s.contains("token")),
			"{:?}",
			notes.said
		);

		// At it: refused
		let why = walk(&mount, &mut Ground::of(house()), &mut Notes::default())
			.expect_err("the mount refuses to be walked");
		assert!(why.to_string().contains("is your mount"), "{why}");

		// *Inside* it: refused too — this is the one that used to be accepted
		let inside = mount.join("hosts/anna/Photos");
		let why = walk(&inside, &mut Ground::of(house()), &mut Notes::default())
			.expect_err("a folder inside the mount refuses too");
		assert!(why.to_string().contains("is your mount"), "{why}");
		// And the data dir's insides, the same way
		let why = walk(&data, &mut Ground::of(house()), &mut Notes::default())
			.expect_err("the data dir refuses");
		assert!(why.to_string().contains("none of it is yours"), "{why}");
	}

	/// A folder that loops back into itself is written down and left alone,
	/// instead of walked forever.
	#[test]
	fn a_loop_is_receipted_not_followed() {
		let t = tmp_dir("loop");
		let root = t.path().join("home");
		put(&root, "keep.txt", b"here");
		// A hardlinked directory is not something a user can make; a bind
		// mount is. `Ground`'s seen-set is keyed on (dev, ino), so a second
		// name for the same directory is the same case.
		let mut seen = HashSet::new();
		assert!(mark(&mut seen, &root), "first sighting");
		assert!(!mark(&mut seen, &root), "and the second is a loop");
		// A path that isn't there can't loop — the read_dir says what's wrong
		assert!(mark(&mut seen, &root.join("nope")));
	}

	/// The weight of a folder we go around is asked once per `(dev, ino,
	/// mtime)`, not once per pass (P7).
	#[test]
	fn a_skipped_folders_weight_is_remembered() {
		let t = tmp_dir("weigh");
		let root = t.path().join("home");
		put(&root, "site/node_modules/a.js", &[7u8; 30]);
		put(&root, "site/node_modules/deep/kept.js", &[7u8; 0]);
		let mut sizes = Sizes::default();
		let modules = root.join("site/node_modules");

		assert_eq!(sizes.of(&modules), (30, 2));
		// A file added deeper down, without the folder's own mtime moving, is
		// invisible to the cache — deliberately: this is a receipt's byte
		// count, and re-walking a cache every minute is the cost being refused
		put(&root, "site/node_modules/deep/b.js", &[7u8; 20]);
		let md = fs::metadata(&modules).unwrap();
		let same = (md.dev(), md.ino(), crate::hashing::mtime_ns(&md));
		assert!(
			sizes.seen.contains_key(&same),
			"the folder's own mtime held"
		);
		assert_eq!(sizes.of(&modules), (30, 2), "the number we already had");
		// A fresh weigher sees the truth
		assert_eq!(Sizes::default().of(&modules), (50, 3));
		assert_eq!(du(&modules), 50);
		// Nothing to weigh is nothing, not a failure
		assert_eq!(sizes.of(&root.join("nope")), (0, 0));
	}

	#[test]
	fn an_unreadable_corner_is_a_line_not_the_end_of_the_walk() {
		let t = tmp_dir("unreadable");
		let root = t.path().join("home");
		put(&root, "a.txt", b"one");
		let locked = root.join("locked");
		fs::create_dir_all(&locked).unwrap();
		put(&root, "locked/hidden.txt", b"nope");
		put(&root, "z.txt", b"three");
		#[cfg(unix)]
		{
			use std::os::unix::fs::PermissionsExt;
			fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
		}

		let mut notes = Notes::default();
		let out = walk(&root, &mut nowhere(), &mut notes);

		#[cfg(unix)]
		{
			use std::os::unix::fs::PermissionsExt;
			fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
		}
		out.unwrap();
		assert!(
			notes
				.said
				.iter()
				.any(|s| s.starts_with("unreadable locked")),
			"{:?}",
			notes.said
		);
		assert!(
			notes.said.contains(&"file z.txt 5".to_string()),
			"the walk carried on: {:?}",
			notes.said
		);

		// A root that can't be read at all *is* the end of it
		assert!(walk(&root.join("nope"), &mut nowhere(), &mut Notes::default()).is_err());
	}
}
