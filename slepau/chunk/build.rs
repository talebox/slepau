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

	// An explicit override still wins over both: `build node` points a
	// cross-compile at a dist it built elsewhere, the same way talebox's
	// `WEB_DIST_EMBED` does.
	println!("cargo:rerun-if-env-changed=CHUNK_PAGE_PATH");
	let bundled = env::var("CHUNK_PAGE_PATH")
		.map(PathBuf::from)
		.ok()
		.or_else(|| repo_file(BUNDLED));
	let placeholder = manifest_dir().join(PLACEHOLDER);

	// Both are watched, not just the one taken: a `build web` that lands
	// the bundle has to flip this build from placeholder to real, and
	// cargo only knows to look if it was told about the absent path.
	println!("cargo:rerun-if-changed={}", placeholder.display());
	if let Some(bundled) = &bundled {
		println!("cargo:rerun-if-changed={}", bundled.display());
	}

	let source = match bundled {
		Some(path) => path,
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

/// `rel` under the repo root, found by walking up from this crate — `None`
/// when nothing above it has the file, which for the web bundle is the
/// ordinary state of a clone that has never run Parcel.
///
/// The manifest dir is read at run time, never `env!`-ed: cargo keeps a
/// build script's binary across a moved checkout.
fn repo_file(rel: &str) -> Option<PathBuf> {
	manifest_dir()
		.ancestors()
		.map(|dir| dir.join(rel))
		.find(|path| path.is_file())
}
