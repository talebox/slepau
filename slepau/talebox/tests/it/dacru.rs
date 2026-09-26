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
/// is named, not counted. Built on demand when a bare `cargo test -p talebox`
/// never produced one, into that same dir by spelling out the target dir
/// rather than trusting the env to match.
pub fn dacru_bin() -> PathBuf {
	let exe = std::env::current_exe().expect("this test binary knows itself");
	let profile = exe
		.ancestors()
		.find(|a| a.ends_with("build"))
		.and_then(Path::parent)
		.unwrap_or_else(|| panic!("no cargo artifact dir (`build`) above {exe:?}"));
	let bin = profile.join("dacru");
	if !bin.is_file() {
		let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
		let ok = Command::new("cargo")
			.args(["build", "-p", "dacru"])
			.env(
				"CARGO_TARGET_DIR",
				profile.parent().expect("a profile dir has a parent"),
			)
			.current_dir(&workspace)
			.status()
			.map(|s| s.success())
			.unwrap_or(false);
		assert!(
			ok && bin.is_file(),
			"no dacru binary at {bin:?} and `cargo build -p dacru` did not produce one"
		);
	}
	bin
}
