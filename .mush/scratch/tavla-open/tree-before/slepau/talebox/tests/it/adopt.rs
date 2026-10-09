//! **M6's gate, against the real node** (docs/anchor.md, "dacru adopt"):
//! a fully ingested folder through the whole cutover ceremony — verify
//! (the real have-protocol, asked fresh at the real box), consent
//! (scripted, the way a human types it), the three-step swap — then
//! `--undo` puts every byte back exactly where it stood.
//!
//! The ceremony runs as a **real process**, the `dacru_child` re-exec
//! trick with one difference: stdin is a pipe the test writes the
//! consent into, because the ceremony's questions are the surface under
//! test too. The mount window's *target* is a directory the test lays out
//! the way a running mount would show it — the FUSE session itself stays
//! out of the loop, like every mount suite here (the swap is symlink +
//! rename mechanics; what the link points *into* is the mount suites'
//! subject).

use std::{
	collections::BTreeMap,
	fs,
	io::Write,
	path::{Path, PathBuf},
	process::Stdio,
};

use crate::{
	ingest::{dacru_at, hostname, put, sign_in},
	node::{self, Spawn},
	tmp::TmpDir,
};

// ── the adopt process ───────────────────────────────────────────────────

/// **Not a test** — the ceremony the suite spawns; without the env (an
/// ordinary suite run) it passes doing nothing. The exit code is
/// `dacru adopt`'s own, which is under test.
#[test]
fn adopt_child() {
	let (Some(data), Some(dir)) = (
		std::env::var_os("IT_ADOPT_DATA"),
		std::env::var_os("IT_ADOPT_DIR"),
	) else {
		return;
	};
	let undo = std::env::var_os("IT_ADOPT_UNDO").is_some();
	// The mount goes in by hand, the way `House::new` takes its mounts: a
	// real run asks the kernel (`rules::mount_here`), and the attic below
	// is a directory this suite laid out itself.
	let mount = fs::read_to_string(Path::new(&data).join("mountpoint"))
		.ok()
		.map(|at| PathBuf::from(at.trim()));
	std::process::exit(dacru::adopt::run_with(
		Path::new(&data),
		Path::new(&dir),
		undo,
		mount,
	));
}

/// One ceremony in flight: consent goes in as `answers`, one line per
/// question. Blocks until it finishes; `(exited zero, everything said)`.
fn adopt(data: &Path, dir: &Path, undo: bool, answers: &str) -> (bool, String) {
	// The re-exec, via the harness (docs/dedup_2026-08-30.md 2.19); the
	// piped stdin stays here — the ceremony's questions are under test.
	let mut cmd = node::sidecar("adopt::adopt_child", &[
		("IT_ADOPT_DATA", data.to_string_lossy().into_owned()),
		("IT_ADOPT_DIR", dir.to_string_lossy().into_owned()),
	]);
	cmd
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped());
	if undo {
		cmd.env("IT_ADOPT_UNDO", "1");
	}
	let mut child = cmd.spawn().expect("the ceremony to start");
	child
		.stdin
		.take()
		.expect("a piped stdin")
		.write_all(answers.as_bytes())
		.expect("the consent to land");
	// stdin drops closed here: no more answers, which is itself an answer
	let out = child.wait_with_output().expect("the ceremony to finish");
	(
		out.status.success(),
		format!(
			"{}{}",
			String::from_utf8_lossy(&out.stdout),
			String::from_utf8_lossy(&out.stderr)
		),
	)
}

/// Every file under `dir`, relative path → bytes — the byte-for-byte half
/// of "reversible", on the harness's walker (docs/dedup_2026-08-30.md 3.1).
fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
	let mut out = BTreeMap::new();
	node::visit(dir, &mut |path| {
		out.insert(
			path
				.strip_prefix(dir)
				.unwrap()
				.to_string_lossy()
				.into_owned(),
			fs::read(path).unwrap(),
		);
	});
	out
}

// ── the gate ────────────────────────────────────────────────────────────

#[test]
fn the_cutover_swaps_trashes_and_undoes_byte_for_byte() {
	let mut box_ = Spawn::new("adopt", "cutover").start();
	let cookie = node::super_cookie(&box_);
	let scratch = TmpDir::new("adopt", "cutover_home");

	// The folder to adopt, fully ingested first
	let root = scratch.join("home");
	put(&root, "docs/lease.txt", b"the lease clause\n");
	put(&root, "docs/deep/note.md", b"# a note, deeper down\n");
	put(&root, "top.bin", &[0u8, 255, 13, 10, 7, 0, 42]);
	let root = root.canonicalize().unwrap();
	let originals = snapshot(&root);
	let data = scratch.join("dacru");
	sign_in(&data, &box_, &cookie);
	let (ok, out) = dacru_at(&data, &root).wait_out();
	assert!(ok, "the ingest lands first:\n{out}");

	// Where the window will point: the mount's hosts/ view of this very
	// folder, laid out as a running `dacru mount` would show it
	let mnt = scratch.join("mnt");
	let rel: PathBuf = root.components().skip(1).collect();
	let target = mnt.join("hosts").join(hostname()).join(rel);
	fs::create_dir_all(&target).unwrap();
	fs::write(data.join("mountpoint"), mnt.to_string_lossy().as_bytes()).unwrap();

	// The ceremony: verify against the real node, then two questions —
	// [hosts] (the empty line) and the one that must not be skimmed
	let (ok, out) = adopt(&data, &root, false, "\nyes\n");
	assert!(ok, "the cutover finishes clean:\n{out}");
	assert!(
		out.contains("Verified — all 3 files"),
		"every byte answered for by the have-protocol, asked fresh:\n{out}"
	);
	assert!(
		out.contains("The originals stay in your trash until YOU empty it."),
		"the consent line says what moves:\n{out}"
	);

	// The swap: the folder is now a window into the mount…
	let md = fs::symlink_metadata(&root).unwrap();
	assert!(md.file_type().is_symlink(), "the folder became a window");
	assert_eq!(
		fs::read_link(&root).unwrap(),
		target,
		"…pointing at this machine's own attic"
	);

	// …and the originals sit whole in the trash, on record
	let records = dacru::adopt::records(&data);
	assert_eq!(records.len(), 1, "one adoption on record: {records:?}");
	assert_eq!(records[0].dir, root.to_string_lossy());
	let kept = dacru::adopt::trash_dir(&data).join(&records[0].trash);
	assert_eq!(
		snapshot(&kept),
		originals,
		"the trash holds every original, byte for byte"
	);

	// A second adopt of the same window steps back politely, moves nothing
	let (ok, out) = adopt(&data, &root, false, "");
	assert!(ok && out.contains("already a window"), "{out}");

	// The undo: the window comes down, the originals move back — restored
	// byte for byte, the record and the trash entry both gone
	let (ok, out) = adopt(&data, &root, true, "");
	assert!(ok, "the undo finishes clean:\n{out}");
	assert!(out.contains("Put back"), "{out}");
	let md = fs::symlink_metadata(&root).unwrap();
	assert!(
		md.is_dir() && !md.file_type().is_symlink(),
		"the folder is a folder again"
	);
	assert_eq!(snapshot(&root), originals, "every byte back where it stood");
	assert!(
		dacru::adopt::records(&data).is_empty(),
		"the adoption is off the books"
	);
	assert!(!kept.exists(), "the trash entry moved home, not a copy");
	box_.stop();
}
