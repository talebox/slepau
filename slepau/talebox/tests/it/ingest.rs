//! **M1's gate** (docs/anchor.md, "The ingest"): *ingest a real home dir
//! twice — second run near-zero wire; kill -9 mid-run and resume; the
//! receipt accounts for every skipped byte.*
//!
//! The dacru pipeline runs as a **real process** — [`dacru_child`] re-execs
//! this very test binary with the ingest half of dacru (a library since M1,
//! see `dacru/src/lib.rs`) as its whole life, so kill -9 means what it
//! means in the field and the exit code is the one a human's shell reads.
//! The node side is the harness's one binary: real auth minting the token,
//! real media landing the blobs, and dacru pointed at the **front door**,
//! exactly the URL a `dacru login` would have saved.
//!
//! What the wire proves live here; what each door does alone is pinned in
//! `slepau/kurji/src/ingest.rs`'s own tests (kept-invisible-to-views included —
//! this suite re-asserts it on the savefile, where the tier is written).

use std::{
	collections::{BTreeMap, HashMap},
	ffi::CString,
	fs,
	os::unix::{ffi::OsStrExt, fs::MetadataExt},
	path::{Path, PathBuf},
	process::{Child, Command, Stdio},
	sync::{Arc, Mutex},
	thread::JoinHandle,
	time::Duration,
};

use common::utils::MutexRecover;
use serde_json::Value;

use crate::{
	node::{self, Node, Spawn, drain, poll},
	tmp::TmpDir,
};

/// How long one dacru run may take against a loopback node.
const RUN: Duration = Duration::from_secs(120);

// ── the dacru process ───────────────────────────────────────────────────

/// **Not a test** — the dacru process the suite spawns. [`dacru_at`]
/// re-execs this binary filtered down to exactly this function with the
/// env set; without the env (an ordinary suite run) it passes doing
/// nothing. The exit code is `dacru ingest`'s own, which is under test.
#[test]
fn dacru_child() {
	let (Some(data), Some(dir)) = (
		std::env::var_os("IT_DACRU_DATA"),
		std::env::var_os("IT_DACRU_DIR"),
	) else {
		return;
	};
	std::process::exit(dacru::ingest::run(
		Path::new(&data),
		Path::new(&dir),
		&dacru::ingest::Options::default(),
	));
}

/// One `dacru ingest <dir>` in flight: a real child process, its output
/// drained continuously like a [`Node`]'s. Shared with `lanli`, which
/// ingests a fixture for the box's own loop to derive from.
pub(crate) struct Dacru {
	child: Child,
	out: Arc<Mutex<String>>,
	drains: [Option<JoinHandle<()>>; 2],
}

pub(crate) fn dacru_at(data: &Path, dir: &Path) -> Dacru { dacru_with(data, dir, &[]) }

/// [`dacru_at`] with extra env — the sliced door's test seam rides here
/// (`INGEST_SLICE_BYTES`), set on the child the way a shell would.
pub(crate) fn dacru_with(data: &Path, dir: &Path, extra: &[(&str, String)]) -> Dacru {
	// The re-exec, via the harness (docs/dedup_2026-08-30.md 2.19).
	let mut envs = vec![
		("IT_DACRU_DATA", data.to_string_lossy().into_owned()),
		("IT_DACRU_DIR", dir.to_string_lossy().into_owned()),
	];
	envs.extend(extra.iter().map(|(k, v)| (*k, v.clone())));
	let mut child = node::sidecar("ingest::dacru_child", &envs)
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.expect("dacru to start");
	let out = Arc::new(Mutex::new(String::new()));
	let drains = [
		child.stdout.take().map(|p| drain(p, out.clone())),
		child.stderr.take().map(|p| drain(p, out.clone())),
	];
	Dacru { child, out, drains }
}

impl Dacru {
	/// Blocks until dacru finishes; `(exited zero, everything it said)`.
	pub(crate) fn wait_out(mut self) -> (bool, String) {
		let status = self.child.wait().expect("dacru to be reapable");
		for handle in self.drains.iter_mut().flat_map(Option::take) {
			handle.join().ok();
		}
		(status.success(), self.out.mlock().clone())
	}

	/// The kill a power cut is: SIGKILL, no goodbyes.
	fn kill9(mut self) -> String {
		self.child.kill().ok();
		self.child.wait().ok();
		for handle in self.drains.iter_mut().flat_map(Option::take) {
			handle.join().ok();
		}
		self.out.mlock().clone()
	}

	/// Is it still running? Panics with its output if it exited — a dacru
	/// that died before the suite could kill it is a different failure.
	fn assert_alive(&mut self) {
		if let Ok(Some(status)) = self.child.try_wait() {
			panic!(
				"dacru exited ({status}) before the suite got to it:\n{}",
				self.out.mlock()
			);
		}
	}
}

/// What `dacru login` leaves behind, written directly: the node (the front
/// door, the URL an invite carries) and the token auth just minted.
/// Shared with `mount_hosts`, which mounts what this suite ingests.
pub(crate) fn sign_in(data: &Path, box_: &Node, cookie: &str) {
	fs::create_dir_all(data).unwrap();
	fs::write(data.join("node"), box_.door()).unwrap();
	fs::write(data.join("token"), node::token_of(cookie)).unwrap();
}

/// This machine's name, the way `dacru/src/send.rs` reads it — the
/// `hosts/<host>` key the tree assertions resolve.
pub(crate) fn hostname() -> String {
	let mut buf = [0u8; 256];
	let ok = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) } == 0;
	let end = buf.iter().position(|&b| b == 0).unwrap_or(0);
	assert!(ok && end > 0, "a hostname to journal under");
	String::from_utf8_lossy(&buf[..end]).into_owned()
}

// ── fixtures ────────────────────────────────────────────────────────────

pub(crate) fn put(root: &Path, rel: &str, contents: &[u8]) {
	let path = root.join(rel);
	fs::create_dir_all(path.parent().unwrap()).unwrap();
	fs::write(path, contents).unwrap();
}

/// A git call the fixture uses — asserts success. Shared with `progra`,
/// whose fixture repo and clone-back both speak git.
pub(crate) fn sh_git(dir: &Path, args: &[&str]) -> String {
	let out = Command::new("git")
		.arg("-C")
		.arg(dir)
		.args([
			"-c",
			"user.name=ingest",
			"-c",
			"user.email=ingest@test",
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

/// Bytes under a subtree, with the receipt's own semantics: files only,
/// symlinks not followed — the sum a `skip`/`git` line must account for.
/// Stays hand-rolled beside `node::visit` on purpose (docs/dedup_2026-08-30.md
/// 3.1): the `file_type` distinctions *are* the semantics under test.
fn du(dir: &Path) -> u64 {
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

fn hex_of(bytes: &[u8]) -> String { blake3::hash(bytes).to_hex().to_string() }

/// The synthetic home dir M1's gate names, and the numbers the run must
/// answer to — every one computed here, none read back from dacru.
struct Home {
	/// Every file the ingest should carry: rel path → bytes.
	files: BTreeMap<String, Vec<u8>>,
	/// The unique content: blake3 hex → bytes (the dup collapses here).
	blobs: HashMap<String, Vec<u8>>,
	/// Every byte the receipt must account for, exactly.
	skipped: u64,
	remote: String,
	commit: String,
}

fn home_fixture(root: &Path) -> Home {
	let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
	let mut keep = |rel: &str, bytes: Vec<u8>| {
		put(root, rel, &bytes);
		files.insert(rel.into(), bytes);
	};

	// A few dozen files with known content, nested a few levels deep: the
	// shape is what the numbers pin, and every file is a durable write to
	// the node, so the count is the test's own cost.
	for d in 0..5 {
		for f in 0..10 {
			keep(
				&format!("docs/d{d}/note_{f:02}.txt"),
				format!("dir {d}, note {f} — its own bytes\n")
					.repeat(f + 1)
					.into_bytes(),
			);
		}
	}
	// Duplicate content at two paths: one blob on the wire, two tree entries
	let dup = b"the very same bytes, twice in the tree\n".to_vec();
	keep("dup_a.bin", dup.clone());
	keep("photos/dup_b.bin", dup);
	// A symlink: receipted, never followed
	std::os::unix::fs::symlink("dup_a.bin", root.join("link_to_dup")).unwrap();
	// node_modules with real bytes beside a file that IS carried
	keep("web/app.js", b"console.log('mine, keep it')\n".to_vec());
	put(
		root,
		"web/node_modules/leftpad/index.js",
		"module.exports = (s, n) => s.padStart(n)\n"
			.repeat(64)
			.as_bytes(),
	);
	put(
		root,
		"web/node_modules/leftpad/package.json",
		br#"{"name":"leftpad","main":"index.js"}"#,
	);
	// A git clone with a remote and one dirty file: remote + commit + dirty
	// ride the receipt, the bytes stay home
	let proj = root.join("proj");
	put(root, "proj/readme.md", b"# proj\n");
	put(root, "proj/main.rs", b"fn main() {}\n");
	sh_git(&proj, &["init"]);
	sh_git(&proj, &["add", "-A"]);
	sh_git(&proj, &["commit", "-m", "one commit"]);
	let remote = "https://example.com/proj.git".to_string();
	sh_git(&proj, &["remote", "add", "origin", &remote]);
	let commit = sh_git(&proj, &["rev-parse", "HEAD"]);
	fs::write(proj.join("main.rs"), b"fn main() { /* dirty */ }\n").unwrap();
	// Refresh git's stat cache now, so dacru's own `git status` won't move
	// a byte of `.git` between this `du` and its own
	sh_git(&proj, &["status", "--porcelain"]);

	let skipped = du(&root.join("web/node_modules")) + du(&proj);
	let blobs = files
		.values()
		.map(|bytes| (hex_of(bytes), bytes.clone()))
		.collect();
	Home {
		files,
		blobs,
		skipped,
		remote,
		commit,
	}
}

/// The kill fixture: `n` unique files, a few KB each, so landing them all
/// takes long enough (an fsync per blob) that a kill lands mid-send.
fn bulk_fixture(root: &Path, n: usize) -> BTreeMap<String, Vec<u8>> {
	let mut files = BTreeMap::new();
	for i in 0..n {
		let rel = format!("bulk/d{:02}/f_{i:04}.bin", i / 100);
		let bytes = format!("bulk file {i}, its own bytes\n")
			.repeat(200)
			.into_bytes();
		put(root, &rel, &bytes);
		files.insert(rel, bytes);
	}
	files
}

// ── what landed, read back ──────────────────────────────────────────────

/// The fanout home of one hash inside the box's store.
fn blob_path(box_: &Node, hex: &str) -> PathBuf {
	box_.file(&format!("kurji/blobs/{}/{}/{hex}", &hex[..2], &hex[2..4]))
}

/// Every file under the box's blob store, `(hex name, path)` — the
/// harness's walker (docs/dedup_2026-08-30.md 3.1).
fn store_blobs(box_: &Node) -> Vec<(String, PathBuf)> {
	let mut out = Vec::new();
	node::visit(&box_.dir.join("kurji/blobs"), &mut |path| {
		out.push((
			path.file_name().unwrap().to_string_lossy().into_owned(),
			path.to_path_buf(),
		))
	});
	out
}

/// Any `.part`-style temp anywhere under kurji's originals — the
/// half-landed garbage the gate says must not survive.
fn stray_parts(box_: &Node) -> Vec<PathBuf> {
	let mut out = Vec::new();
	node::visit(&box_.dir.join("kurji"), &mut |path| {
		if path.to_string_lossy().ends_with(".part") {
			out.push(path.to_path_buf());
		}
	});
	out
}

/// The one `ingest/<root-key>/` dir dacru kept under its data dir —
/// where the manifest and the receipt live.
fn run_dir(data: &Path) -> PathBuf {
	let mut dirs: Vec<_> = fs::read_dir(data.join("ingest"))
		.expect("dacru kept a manifest")
		.flatten()
		.map(|e| e.path())
		.collect();
	assert_eq!(dirs.len(), 1, "one root, one run dir: {dirs:?}");
	dirs.pop().unwrap()
}

// ── the spine, read back ────────────────────────────────────────────────

/// kurji's DB, after [`Node::shut_down`] — the tiers, the owners and the
/// tree, exactly as the box will boot them next time. Since M0b that is
/// the spine (`<home>/kurji.spine.redb`), not a savefile: every mutation
/// was committed as it happened, so a stopped box's truth is already on
/// disk. Shared with `progra`, which reads the bundle's record and claim
/// off it.
pub(crate) fn media_db(box_: &Node) -> Value {
	kurji::db::spine::export_json(&box_.file("kurji.spine.redb"))
		.expect("kurji's spine reads back")
}

/// The savefile's tree, resolvable: `(parent id, name) → child id`.
struct TreeView {
	entries: HashMap<String, Value>,
	children: HashMap<(String, String), String>,
}

impl TreeView {
	fn of(db: &Value) -> Self {
		let entries = db["tree"]["entries"]
			.as_array()
			.expect("the tree rode the savefile")
			.iter()
			.map(|e| (e["id"].as_str().unwrap().to_owned(), e.clone()))
			.collect();
		let children = db["tree"]["children"]
			.as_array()
			.unwrap()
			.iter()
			.map(|row| {
				let parent = row[0].as_str().unwrap().to_owned();
				let name = row[1].as_str().unwrap().to_owned();
				let id = row[2].as_str().unwrap().to_owned();
				((parent, name), id)
			})
			.collect();
		Self { entries, children }
	}

	fn lookup(&self, parent: &str, name: &str) -> Option<&str> {
		self
			.children
			.get(&(parent.to_owned(), name.to_owned()))
			.map(String::as_str)
	}

	/// Walks `hosts/<machine>/<the root's own components>` — the base every
	/// ingested path hangs under. The machine is keyed by its device id and
	/// *labelled* with the hostname (`docs/anchor.md`, "The machine is a
	/// key"): one ingest, one machine, and its label is the hostname this
	/// dacru presented.
	fn base(&self, root: &Path) -> String {
		// `hosts` sits on the root inode, which this finds without knowing
		// the root's id: there is exactly one slot by that name
		let (_, hosts) = self
			.children
			.iter()
			.find(|((_, name), _)| name == "hosts")
			.map(|(k, v)| (k.clone(), v.clone()))
			.expect("a hosts/ dir in the tree");
		let mut machines = self
			.children
			.iter()
			.filter(|((parent, _), _)| *parent == hosts)
			.map(|(_, id)| id);
		let machine = machines
			.next()
			.expect("a machine under hosts/ after an ingest")
			.clone();
		assert!(machines.next().is_none(), "one ingest, one machine");
		assert_eq!(
			self.entries[&machine]["label"].as_str(),
			Some(hostname().as_str()),
			"the hostname is the nice name (the label), never the path"
		);
		let mut cur = machine;
		for comp in root.components().filter_map(|c| match c {
			std::path::Component::Normal(v) => v.to_str(),
			_ => None,
		}) {
			cur = self
				.lookup(&cur, comp)
				.unwrap_or_else(|| panic!("'{comp}' missing on the way to the base"))
				.to_owned();
		}
		cur
	}

	/// The file entry at `base/rel`, with every dir on the way asserted.
	fn file(&self, base: &str, rel: &str) -> &Value {
		let mut cur = base.to_owned();
		for comp in rel.split('/') {
			cur = self
				.lookup(&cur, comp)
				.unwrap_or_else(|| panic!("'{comp}' of '{rel}' isn't in the tree"))
				.to_owned();
		}
		&self.entries[&cur]
	}

	/// How many *files* hang under `id`, recursively.
	fn files_under(&self, id: &str) -> usize {
		self
			.children
			.iter()
			.filter(|((parent, _), _)| parent == id)
			.map(|(_, child)| match self.entries[child]["kind"].as_str() {
				Some("dir") => self.files_under(child),
				_ => 1,
			})
			.sum()
	}
}

/// Every ingest-born record is off the counter (`docs/kurji.md`'s
/// `DB::on_the_counter`) — invisible to the counter's own views, the pages
/// and the quota by construction (`DB::get_all` filters on it; kurji's own
/// suites pin the views). The provenance fact says so on its own — an ingest
/// stamps `arrival {how: ingest}` and never puts a hand on the counter —
/// so that fact, not a retired tier field, is what this checks. One
/// record per unique hash, all owned by `owner`.
fn assert_kept(db: &Value, blobs: &HashMap<String, Vec<u8>>, owner: &str) {
	let media = db["media"]
		.as_array()
		.expect("media records in the savefile");
	assert_eq!(
		media.len(),
		blobs.len(),
		"one record per unique blob, and nothing else on this box"
	);
	let mut owned: Vec<&str> = db["by_owner"][owner]
		.as_array()
		.expect("the ingesting user owns records")
		.iter()
		.map(|v| v.as_str().unwrap())
		.collect();
	owned.sort_unstable();
	for record in media {
		let hex = record["meta"]["b3"]
			.as_str()
			.expect("a record knows its blob");
		assert!(
			blobs.contains_key(hex),
			"{hex} is a record with no fixture file"
		);
		assert_eq!(
			record["counted"], false,
			"no hand put an ingested blob on the counter: {record}"
		);
		assert_eq!(
			record["shared"], false,
			"nothing ingested is shared by default: {record}"
		);
		// Stamped with its run (docs/lanli.md, Groups): dacru's
		// `ingest_<ts36>_<rand>` rides `X-Batch` and media keeps it as
		// `arrival {how: ingest, batch}` — the provenance fact
		// `DB::on_the_counter` reads instead of a stored tier
		assert_eq!(
			record["arrival"]["how"], "ingest",
			"an ingested record knows how it came: {record}"
		);
		assert!(
			record["arrival"]["batch"]
				.as_str()
				.is_some_and(|b| b.starts_with("ingest_")),
			"an ingested record carries its run id: {record}"
		);
		let id = record["id"].as_str().unwrap();
		assert!(
			owned.binary_search(&id).is_ok(),
			"{owner} owns the record for {hex}"
		);
	}
	// One per hash: the map above proved membership; the count proves no dupes
	let distinct: std::collections::HashSet<&str> = media
		.iter()
		.map(|r| r["meta"]["b3"].as_str().unwrap())
		.collect();
	assert_eq!(distinct.len(), media.len(), "no duplicate records");
}

// ── the gate ────────────────────────────────────────────────────────────

/// Gate lines 1 and 2: the first ingest lands everything and accounts for
/// everything; the second moves nothing — no rehash, no blobs, no new tree
/// entries.
#[test]
fn a_home_dir_lands_whole_and_a_second_run_moves_nothing() {
	let mut box_ = Spawn::new("ingest", "twice").start();
	let cookie = node::super_cookie(&box_);

	let scratch = TmpDir::new("ingest", "twice_home");
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	let home = home_fixture(&root);
	let root = root.canonicalize().unwrap();
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);

	// First ingest: walk, ladder, have, blobs, tree, receipt — exit 0
	let (ok, out) = dacru_at(&data, &root).wait_out();
	assert!(ok, "the first ingest finishes clean:\n{out}");
	assert!(out.contains("All done"), "…and says so:\n{out}");

	// Every unique non-skipped blob is in the fanout store, byte for byte
	for (hex, bytes) in &home.blobs {
		let landed = fs::read(blob_path(&box_, hex))
			.unwrap_or_else(|e| panic!("{hex} should be in the store: {e}"));
		assert_eq!(&landed, bytes, "{hex} landed verbatim");
	}
	// …and nothing else: the dup rode once, the skipped bytes stayed home.
	// The one extra blob is the receipt — it converges too (anchor §seam
	// census), one immutable blob under `hosts/<host>/.receipts/`.
	assert_eq!(
		store_blobs(&box_).len(),
		home.blobs.len() + 1,
		"exactly the unique content plus the receipt, nothing more"
	);

	// The manifest carries every kept file — the resume story's substrate —
	// plus the symlink's name (the mirror is faithful; its bytes stay home)
	let run = run_dir(&data);
	let manifest = fs::read_to_string(run.join("manifest.jsonl")).unwrap();
	assert_eq!(manifest.lines().count(), home.files.len() + 1);

	// The receipt accounts for every skipped byte, exactly
	let receipt = fs::read_to_string(run.join("receipt.txt")).unwrap();
	let nm = du(&root.join("web/node_modules"));
	let proj = du(&root.join("proj"));
	assert!(
		receipt.contains(&format!("skip\tnode_modules\tweb/node_modules\t{nm}")),
		"the named rule, with its byte count:\n{receipt}"
	);
	assert!(
		receipt.contains(&format!(
			"git\tproj\t{proj}\t{}\t{}\tdirty=1",
			home.remote, home.commit
		)),
		"the git line carries remote + commit + dirty:\n{receipt}"
	);
	assert!(
		receipt.contains("dirty\tproj\tmain.rs"),
		"…and names the dirty file:\n{receipt}"
	);
	assert!(
		receipt.contains("symlink\tlink_to_dup\tdup_a.bin"),
		"the symlink is receipted, never followed:\n{receipt}"
	);
	assert!(
		receipt.contains(&format!("total\t{}", home.skipped)),
		"every skipped byte, summed exactly: wanted total\t{}\n{receipt}",
		home.skipped
	);

	// Second run, near-zero wire: hashes reused, have filters everything,
	// the tree upsert creates nothing
	let (ok, out) = dacru_at(&data, &root).wait_out();
	assert!(ok, "the second run finishes clean:\n{out}");
	assert!(
		out.contains("0 new") && out.contains("unchanged since last time"),
		"unchanged (size, mtime) reuses the manifest's hashes — no rehash:\n{out}"
	);
	assert!(
		out.contains("Your node already has every file."),
		"the have-protocol filtered every blob — zero sent:\n{out}"
	);
	assert!(
		out.contains("all already there"),
		"the tree re-upsert is idempotent — created: 0:\n{out}"
	);
	assert_eq!(
		store_blobs(&box_).len(),
		home.blobs.len() + 1,
		"the store didn't move either — the identical receipt converged to itself"
	);

	// The savefile: kept records, invisible tiers, and the tree's shape.
	// The receipt is a kept record like any other — that's the promise.
	let receipt_bytes = fs::read(run.join("receipt.txt")).unwrap();
	let mut expected = home.blobs.clone();
	expected.insert(hex_of(&receipt_bytes), receipt_bytes);
	box_.shut_down();
	let db = media_db(&box_);
	assert_kept(&db, &expected, node::SUPER.0);

	let tree = TreeView::of(&db);
	let base = tree.base(&root);
	for (rel, bytes) in &home.files {
		let entry = tree.file(&base, rel);
		assert_eq!(entry["kind"], "file", "{rel}");
		assert_eq!(entry["size"].as_u64().unwrap(), bytes.len() as u64, "{rel}");
		assert_eq!(
			entry["blob"].as_str().unwrap(),
			hex_of(bytes),
			"{rel} names its content"
		);
	}
	assert_eq!(
		tree.files_under(&base),
		home.files.len() + 1,
		"the tree holds the fixture's shape — files plus the symlink's name — and nothing else"
	);
	// …and the link rides as its own kind: a name in the mirror, no bytes
	let link = tree.file(&base, "link_to_dup");
	assert_eq!(
		link["kind"], "symlink",
		"the mirror keeps the link it found"
	);
	// The ladder's leavings never became entries
	let web = tree
		.lookup(&base, "web")
		.expect("web/ is a dir in the tree");
	assert!(
		tree.lookup(web, "node_modules").is_none(),
		"skipped by rule"
	);
	assert!(
		tree.lookup(&base, "proj").is_none(),
		"skipped by the git rule"
	);
}

/// Gate line 3: kill -9 partway through the blob phase, run again, and the
/// second run completes the job — every blob accounted for exactly once,
/// nothing half-landed, the store verifying end to end.
#[test]
fn a_kill_9_mid_send_resumes_to_a_whole_store() {
	let mut box_ = Spawn::new("ingest", "kill").start();
	let cookie = node::super_cookie(&box_);

	let scratch = TmpDir::new("ingest", "kill_home");
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	// 100 files, not thousands: the property under test — a kill leaves no
	// half-landed blob and a resume lands the rest exactly once — does not
	// sharpen with N, and every blob is a durable write to the node. At
	// 1200 this single test was 95 s of the suite's wall, and 300 was still
	// ~40 s on a busy box.
	let files = bulk_fixture(&root, 100);
	let root = root.canonicalize().unwrap();
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);

	// Let some of the first batch land (each blob costs the node an fsync,
	// which is what makes "partway" a wide-open window), then pull the plug
	let mut dacru = dacru_at(&data, &root);
	poll(RUN, Duration::from_millis(5), || {
		dacru.assert_alive();
		(store_blobs(&box_).len() >= 25).then_some(())
	})
	.expect("blobs should start landing");
	let out = dacru.kill9();
	let landed = store_blobs(&box_).len();
	assert!(
		landed < files.len(),
		"the kill landed mid-send ({landed} of {}), or this fixture is too small:\n{out}",
		files.len()
	);

	// Resume is just running again: the manifest vouches for the hashes,
	// the have-protocol for what already landed
	let (ok, out) = dacru_at(&data, &root).wait_out();
	assert!(ok, "the resume finishes clean:\n{out}");
	assert!(
		out.contains("unchanged since last time"),
		"nothing was rehashed on resume:\n{out}"
	);
	assert!(
		out.contains("already there"),
		"the have-protocol skipped what the first run landed:\n{out}"
	);

	// Every blob accounted for, once, and the store verifies end to end —
	// plus the receipt, which converges as a blob of its own
	let blobs = store_blobs(&box_);
	assert_eq!(
		blobs.len(),
		files.len() + 1,
		"every blob, no dupes by construction"
	);
	for (name, path) in &blobs {
		assert_eq!(
			&hex_of(&fs::read(path).unwrap()),
			name,
			"{name} holds what its address says"
		);
	}
	assert!(
		stray_parts(&box_).is_empty(),
		"no half-landed garbage: {:?}",
		stray_parts(&box_)
	);

	// And the records: one kept record per file, the tree complete
	box_.shut_down();
	let db = media_db(&box_);
	let mut expected: HashMap<String, Vec<u8>> = files
		.values()
		.map(|bytes| (hex_of(bytes), bytes.clone()))
		.collect();
	let receipt_bytes = fs::read(run_dir(&data).join("receipt.txt")).unwrap();
	expected.insert(hex_of(&receipt_bytes), receipt_bytes);
	assert_kept(&db, &expected, node::SUPER.0);
	let tree = TreeView::of(&db);
	assert_eq!(tree.files_under(&tree.base(&root)), files.len());
}

/// The sliced door's gate (docs/anchor.md §ingest, rung 4): a file bigger
/// than one request's worth crosses in bounded slices, and a kill -9
/// mid-file is answered by running again — the second run picks up at the
/// node's acked offset instead of starting the file over.
#[test]
fn a_kill_9_mid_big_file_picks_up_where_it_left_off() {
	let mut box_ = Spawn::new("ingest", "sliced").start();
	let cookie = node::super_cookie(&box_);

	let scratch = TmpDir::new("ingest", "sliced_home");
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	// One "big" file (per the shrunk slice below) beside a small one: the
	// batch lands first, the bulk fills in behind
	let small = b"a note beside the movie\n".to_vec();
	put(&root, "note.txt", &small);
	let big: Vec<u8> = (0..4u32 * 1024 * 1024)
		.map(|i| (i * 31 % 251) as u8)
		.collect();
	put(&root, "movie.bin", &big);
	let big_hex = hex_of(&big);
	let root = root.canonicalize().unwrap();
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);

	// 64 KiB slices: the 4 MiB file is 64 requests, each fsynced on the
	// node — a wide-open window to die in, and to resume from
	let slice = [("INGEST_SLICE_BYTES", "65536".to_string())];
	let off_file = box_.file(&format!("kurji/ingest_{big_hex}.off"));
	let part_file = box_.file(&format!("kurji/ingest_{big_hex}.part"));
	let mut dacru = dacru_with(&data, &root, &slice);
	let acked = poll(RUN, Duration::from_millis(5), || {
		dacru.assert_alive();
		let acked: u64 = fs::read_to_string(&off_file)
			.ok()?
			.split_whitespace()
			.next()?
			.parse()
			.ok()?;
		(acked > 0).then_some(acked)
	})
	.expect("slices should start landing");
	let out = dacru.kill9();

	// The evidence the rerun resumes rather than restarts: the part is on
	// disk with a nonzero acked offset vouched for, and the blob is not in
	// the store yet
	assert!(acked > 0, "something was acked before the kill:\n{out}");
	assert!(part_file.exists(), "the part stays for the resume:\n{out}");
	assert!(
		store_blobs(&box_).iter().all(|(name, _)| name != &big_hex),
		"the kill landed mid-file, or this window is too small:\n{out}"
	);

	// Resume is just running again — and it says it picked up
	let (ok, out) = dacru_with(&data, &root, &slice).wait_out();
	assert!(ok, "the resume finishes clean:\n{out}");
	assert!(
		out.contains("picking up at"),
		"the second run resumed the big file, not restarted it:\n{out}"
	);

	// Whole and verified in the store, no half-anything left behind
	let blobs = store_blobs(&box_);
	assert!(
		blobs.iter().any(|(name, _)| name == &big_hex),
		"the movie landed whole:\n{out}"
	);
	for (name, path) in &blobs {
		assert_eq!(
			&hex_of(&fs::read(path).unwrap()),
			name,
			"{name} holds what its address says"
		);
	}
	assert!(
		stray_parts(&box_).is_empty(),
		"no half-landed garbage: {:?}",
		stray_parts(&box_)
	);
	assert!(
		!part_file.exists() && !off_file.exists(),
		"the resume key cleaned up after itself"
	);

	// And the records: kept, run-stamped, the tree naming both files
	box_.shut_down();
	let db = media_db(&box_);
	let receipt_bytes = fs::read(run_dir(&data).join("receipt.txt")).unwrap();
	let mut expected: HashMap<String, Vec<u8>> = HashMap::new();
	expected.insert(hex_of(&small), small);
	expected.insert(big_hex, big);
	expected.insert(hex_of(&receipt_bytes), receipt_bytes);
	assert_kept(&db, &expected, node::SUPER.0);
	let tree = TreeView::of(&db);
	assert_eq!(tree.files_under(&tree.base(&root)), 2, "both files filed");
}

/// Gate line 4: a blob whose bytes stopped matching their recorded hash —
/// a disk lying, or a file racing the manifest — is refused by the node,
/// and the refusal surfaces in the receipt and the exit code instead of
/// landing under a name it doesn't answer to.
#[test]
fn a_lying_blob_is_refused_into_the_receipt_and_the_exit_code() {
	let mut box_ = Spawn::new("ingest", "liar").start();
	let cookie = node::super_cookie(&box_);

	let scratch = TmpDir::new("ingest", "liar_home");
	let root = scratch.join("home");
	fs::create_dir_all(&root).unwrap();
	put(&root, "a.txt", b"an honest file\n");
	put(&root, "b.txt", b"the file that will lie\n");
	put(&root, "c.txt", b"another honest file\n");
	let lying_hex = hex_of(b"the file that will lie\n");
	let root = root.canonicalize().unwrap();
	let data = scratch.join("dacru");

	// Signed out: the local half runs (hashes into the manifest), the send
	// waits for a login — which is the window the corruption slips into
	fs::create_dir_all(&data).unwrap();
	fs::write(data.join("node"), box_.door()).unwrap();
	let (ok, out) = dacru_at(&data, &root).wait_out();
	assert!(
		ok && out.contains("Sign in first"),
		"the signed-out half:\n{out}"
	);

	// Same size, same mtime, different bytes: the manifest's hash now lies
	let b = root.join("b.txt");
	let md = fs::metadata(&b).unwrap();
	fs::write(&b, b"the file that HAS lied\n").unwrap();
	set_mtime(&b, md.mtime(), md.mtime_nsec());

	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root).wait_out();
	assert!(!ok, "a refused blob is a nonzero exit:\n{out}");
	assert!(
		out.contains("your node refused 1"),
		"…and says which count was refused:\n{out}"
	);

	// The receipt names the path, the hash and the node's reason
	let receipt = fs::read_to_string(run_dir(&data).join("receipt.txt")).unwrap();
	assert!(
		receipt.contains(&format!("refused\tb.txt\t{lying_hex}\t")),
		"the refusal joined the receipt:\n{receipt}"
	);

	// Nothing landed under the lying name; the honest files are in
	assert!(
		!blob_path(&box_, &lying_hex).exists(),
		"no blob under a lying name"
	);
	assert!(blob_path(&box_, &hex_of(b"an honest file\n")).exists());
	assert!(blob_path(&box_, &hex_of(b"another honest file\n")).exists());
	box_.stop();
}

/// Winds a file's mtime back to the nanosecond — the exact `(size, mtime)`
/// key the manifest reuses hashes on (and the librarian's date of last
/// resort, which is why `lanli` pins one too).
pub(crate) fn set_mtime(path: &Path, secs: i64, nanos: i64) {
	let c = CString::new(path.as_os_str().as_bytes()).unwrap();
	let times = [
		libc::timespec {
			tv_sec: secs,
			tv_nsec: nanos,
		},
		libc::timespec {
			tv_sec: secs,
			tv_nsec: nanos,
		},
	];
	let r = unsafe { libc::utimensat(libc::AT_FDCWD, c.as_ptr(), times.as_ptr(), 0) };
	assert_eq!(r, 0, "utimensat should rewind the mtime");
}
