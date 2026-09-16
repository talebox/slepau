//! Resolves the page template chunk bakes in, and copies it to `OUT_DIR`.
//!
//! `ends.rs` used to `include_str!(env!("CHUNK_PAGE_PATH"))`, which meant a
//! *type-check* of chunk needed a Parcel build and a shell that had run
//! `scripts/env.nu` — the two things docs/ram.md T2 is about. Now the
//! script picks the file and cargo owns the path.
//!
//! The order is deliberate. The real bundle wins wherever it exists, so a
//! release keeps shipping the hashed-asset page it always did; the
//! checked-in placeholder is the fallback that makes a fresh clone
//! compile, and taking it is a `cargo:warning`, never silent — a release
//! that shipped it would serve pages with none of the stylesheets.

use std::{env, fs, path::PathBuf};

/// The Parcel bundle, relative to the repo root — the same file
/// `build web` writes and `scripts/nginx.nu` serves.
const BUNDLED: &str = "web/dist/chunk/page.html";
/// The fallback, next to this script.
const PLACEHOLDER: &str = "page.placeholder.html";

fn main() {
	let out =
		PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("page.html");

	// An explicit override wins over both: `build node` can point a
	// cross-compile at a dist it built elsewhere, the way talebox's
	// `WEB_DIST_EMBED` does. Nothing in the repo sets it any more —
	// `scripts/env.nu` used to, and that is what made a clone with no
	// bundle fail to compile.
	println!("cargo:rerun-if-env-changed=CHUNK_PAGE_PATH");
	let override_path = env::var("CHUNK_PAGE_PATH")
		.ok()
		.filter(|path| !path.is_empty())
		.map(PathBuf::from);
	let bundled = repo_root().join(BUNDLED);
	let placeholder = manifest_dir().join(PLACEHOLDER);

	// The placeholder is watched always — it is there. The bundle is watched
	// only when it *is* there: `rerun-if-changed` on a path that does not
	// exist is "always dirty" to cargo, so this script would re-run on every
	// single invocation, and a re-run script recompiles chunk and relinks
	// every dependent. Measured 2026-09-16: 21 s per cargo command (twice over
	// in a `test` lane, which builds and then lets nextest build) on a dev
	// checkout that serves `web/dist_watch` and has never run `build web`.
	//
	// A later `build web` flips this build instead by touching the
	// placeholder, which is a path this script is already watching — so the
	// bundle still cannot appear and be ignored, as long as it lands through
	// `build web` (or `build node`, which runs it).
	println!("cargo:rerun-if-changed={}", placeholder.display());
	if bundled.is_file() {
		println!("cargo:rerun-if-changed={}", bundled.display());
	}
	if let Some(path) = &override_path {
		println!("cargo:rerun-if-changed={}", path.display());
	}

	let source = match override_path {
		Some(path) => {
			// An override naming nothing is worth stopping on: falling back
			// would quietly ignore what someone explicitly asked for.
			assert!(
				path.is_file(),
				"CHUNK_PAGE_PATH names {path:?}, which isn't a file"
			);
			path
		},
		None if bundled.is_file() => bundled,
		None => {
			println!(
				"cargo:warning=chunk: no {BUNDLED} — baking {PLACEHOLDER}. \
				Pages will render without the bundle's stylesheets; run \
				`build web` (or `build node`, which does) for the real one."
			);
			placeholder
		},
	};
	fs::copy(&source, &out)
		.unwrap_or_else(|err| panic!("chunk's page template {source:?}: {err}"));
}

fn manifest_dir() -> PathBuf {
	PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"))
}

/// The workspace root, as the nearest ancestor holding `Cargo.lock` —
/// which is where `web/dist` lives whether or not Parcel has ever run, and
/// the only way to register a `rerun-if-changed` on a bundle that isn't
/// there yet.
///
/// The manifest dir is read at run time, never `env!`-ed: cargo keeps a
/// build script's binary across a moved checkout, and a baked path would
/// point at where the repo used to live.
fn repo_root() -> PathBuf {
	let here = manifest_dir();
	here
		.ancestors()
		.find(|dir| dir.join("Cargo.lock").is_file())
		.unwrap_or_else(|| panic!("no Cargo.lock in any directory above {here:?}"))
		.to_path_buf()
}
