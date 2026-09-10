//! Bakes `config/regex.toml` — the shared grammar — into the crate.
//!
//! `common::utils`'s regexes are `env!`s, and until this script existed
//! the *shell* had to have run `scripts/env.nu` before cargo could see
//! them: bare `cargo check` failed, rust-analyzer was red on a fresh
//! clone, and nothing at all tracked the toml → shell step, so an edited
//! pattern could sit in a binary that was never rebuilt (docs/ram.md, T2).
//! Reading the table here answers all three — cargo owns the bake, and
//! `rerun-if-changed` makes a table edit a rebuild.
//!
//! `slepau/talebox/build.rs` does the same for `config/routes.toml`; the
//! web side keeps its own baking (Parcel inlines `process.env.REGEX_*`
//! from this very file). The share is the *table*, not the shell's env.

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
		// `cargo:rustc-env` carries one variable per line, so an embedded
		// newline would truncate the pattern silently — and a truncated
		// regex still compiles, into a different one. The table writes `\n`
		// as two characters (single quotes are TOML's literal strings), so
		// this only fires on a genuine mistake.
		assert!(
			!value.contains('\n'),
			"config/regex.toml: {name} spans lines; cargo:rustc-env can't carry that"
		);
		println!("cargo:rustc-env=REGEX_{name}={value}");
	}
}

/// `rel` under the repo root, found by walking up from this crate rather
/// than by counting `..`s: a crate that moves keeps building, and the
/// panic names the file it wanted instead of a wrong path.
///
/// The manifest dir is read at run time, never `env!`-ed: cargo keeps a
/// build script's binary across a moved checkout, and a baked path would
/// point at where the repo used to live.
fn repo_file(rel: &str) -> PathBuf {
	let here =
		PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"));
	here
		.ancestors()
		.map(|dir| dir.join(rel))
		.find(|path| path.is_file())
		.unwrap_or_else(|| panic!("no {rel} in any directory above {here:?}"))
}
