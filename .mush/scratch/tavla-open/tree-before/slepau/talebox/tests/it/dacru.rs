//! The `dacru` binary, as a black box — where *this run's* build put it.
//!
//! `dacru` is a dev-dependency *library* of this crate (re-exec'd by the
//! `ingest` suite), so `cargo test -p talebox` never builds its binary; a
//! suite that drives it calls [`dacru_bin`], which builds it on demand.
//!
//! One helper, both suites (`anchor_blind_ingest`, `anchor_blind_progra`):
//! the question is where cargo put *this run's* artifacts, so a second copy
//! of the answer is a second chance to get it wrong.

use std::{
	path::{Path, PathBuf},
	process::Command,
};

/// Where the dacru binary lives, for the suites that drive it: this test
/// binary's own profile dir, `<target>/<profile>/dacru` — the target dir
/// cargo was told to build into, a scratch `CARGO_TARGET_DIR` included. Not
/// `<workspace>/target/debug/dacru`: that reads as "green" off a stale
/// default-dir binary while the run built somewhere else.
///
/// The profile dir is the ancestor above this binary's `build/`: this cargo
/// nightly has no `deps/` and parks each fingerprint's artifacts under
/// `<target>/<profile>/build/<pkg>/<hash>/` (AGENTS.md, Gotchas), so the dir
/// is named, not counted.
///
/// **Cargo answers freshness on every call.** A binary that merely *exists*
/// is not this run's binary: it can be the build of a tree that has since
/// moved, and a suite that drives it tests an old client while reading
/// green — a sibling crate's binary is not a dependency of this one, so
/// nothing else in the run rebuilds it. Reported 2026-09-26: after #66's
/// sources landed, `target/debug/dacru` was still the pre-slice build, and
/// `dacru_machines_rename_relabels_without_moving_entries` failed on a tree
/// that was green the moment the binary was rebuilt — the path was right,
/// the bytes were old. A warm `cargo build` over this run's own target dir
/// is a fingerprint check (measured: ~135 ms), so the helper asks on every
/// call rather than guessing at freshness from a file's presence; the target
/// dir is spelled out rather than trusting the env to match. Routine
/// chatter is dropped, a failing build is not.
pub fn dacru_bin() -> PathBuf {
	let exe = std::env::current_exe().expect("this test binary knows itself");
	let profile = exe
		.ancestors()
		.find(|a| a.ends_with("build"))
		.and_then(Path::parent)
		.unwrap_or_else(|| panic!("no cargo artifact dir (`build`) above {exe:?}"));
	let bin = profile.join("dacru");
	// The sources are this checkout's (`CARGO_MANIFEST_DIR` is
	// `slepau/talebox`): build from the tree this test binary came from, in
	// the dir it came from.
	let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
	let built = Command::new("cargo")
		.args(["build", "-p", "dacru"])
		.env(
			"CARGO_TARGET_DIR",
			profile.parent().expect("a profile dir has a parent"),
		)
		.current_dir(&workspace)
		.output()
		.unwrap_or_else(|e| panic!("`cargo build -p dacru` could not start: {e}"));
	assert!(
		built.status.success(),
		"`cargo build -p dacru` failed ({}):\n{}{}",
		built.status,
		String::from_utf8_lossy(&built.stdout),
		String::from_utf8_lossy(&built.stderr),
	);
	assert!(
		bin.is_file(),
		"`cargo build -p dacru` succeeded, but no binary landed at {bin:?}"
	);
	bin
}
