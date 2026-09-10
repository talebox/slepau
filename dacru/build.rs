//! Bakes `config/regex.toml` in, the way `common/build.rs` does.
//!
//! A deliberate twin, not an oversight: dacru doesn't link `common` — it
//! is a FUSE client, and `common` would drag axum, redb, sonnerie and
//! reqwest into it for one pattern — so it reads the one table itself
//! (`src/title.rs` says the same thing about `standardize`). What must not
//! drift is the *grammar*, and that can't: both scripts read the same
//! file, so a pattern edited there is a rebuild on both sides.
//!
//! Why at all: `src/title.rs`'s `env!("REGEX_TITLE")` used to need
//! `scripts/env.nu` to have run before cargo, which made bare `cargo
//! check` fail and rust-analyzer red on a fresh clone (docs/ram.md, T2).

use std::{env, fs, path::PathBuf};

fn main() {
	let path = repo_file("config/regex.toml");
	println!("cargo:rerun-if-changed={}", path.display());
	let text = fs::read_to_string(&path)
		.unwrap_or_else(|err| panic!("the shared regexes {path:?} are missing: {err}"));
	let table: toml::Table = text
		.parse()
		.unwrap_or_else(|err| panic!("{path:?} is not valid TOML: {err}"));

	for (name, value) in &table {
		let value = value
			.as_str()
			.unwrap_or_else(|| panic!("config/regex.toml: {name} must be a string"));
		// One variable per line — an embedded newline would truncate the
		// pattern into a different one that still compiles.
		assert!(
			!value.contains('\n'),
			"config/regex.toml: {name} spans lines; cargo:rustc-env can't carry that"
		);
		println!("cargo:rustc-env=REGEX_{name}={value}");
	}
}

/// `rel` under the repo root, found by walking up from this crate rather
/// than by counting `..`s. The manifest dir is read at run time, never
/// `env!`-ed: cargo keeps a build script's binary across a moved checkout.
fn repo_file(rel: &str) -> PathBuf {
	let here =
		PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"));
	here
		.ancestors()
		.map(|dir| dir.join(rel))
		.find(|path| path.is_file())
		.unwrap_or_else(|| panic!("no {rel} in any directory above {here:?}"))
}
