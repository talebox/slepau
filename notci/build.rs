//! Bakes the rows of `config/regex.toml` the note's text reads — `TITLE`,
//! `PROPERTY`, `PROQUINT` — into the crate.
//!
//! One table, one baker: `common/build.rs` and `dacru/build.rs` used to read
//! the same file for two hand-written twins that had to agree byte for byte
//! (`docs/notes.md`, "One grammar, Rust twice, and nothing in JS" — the
//! twice is once). `common` still bakes the whole table, because its `utils`
//! compiles `USERNAME`, `PASSWORD` and the rest; Parcel inlines the same rows
//! for the web. This crate bakes the three its own code reaches, so the
//! *grammar* stays one artifact however many crates read it.
//!
//! Why at all: `env!("REGEX_TITLE")` used to need `scripts/env.nu` to have
//! run before cargo, which made bare `cargo check` fail and rust-analyzer red
//! on a fresh clone (docs/ram.md, T2). Reading the table here means cargo
//! owns the bake, and `rerun-if-changed` makes a table edit a rebuild.

use std::{env, fs, path::PathBuf};

/// The rows this crate's code reads. `ACCESS` is deliberately not one of
/// them: a block line is read as `key: value` (`PROPERTY`), and the access
/// line's *value* is carried as the text it was written as (`Note::access`)
/// — nothing here parses its shape.
const ROWS: [&str; 3] = ["TITLE", "PROPERTY", "PROQUINT"];

fn main() {
	let path = repo_file("config/regex.toml");
	println!("cargo:rerun-if-changed={}", path.display());
	let text = fs::read_to_string(&path)
		.unwrap_or_else(|err| panic!("the shared regexes {path:?} are missing: {err}"));
	let table: toml::Table = text
		.parse()
		.unwrap_or_else(|err| panic!("{path:?} is not valid TOML: {err}"));

	for name in ROWS {
		let value = table
			.get(name)
			.unwrap_or_else(|| panic!("config/regex.toml has no `{name}` row"))
			.as_str()
			.unwrap_or_else(|| panic!("config/regex.toml: {name} must be a string"));
		// `cargo:rustc-env` carries one variable per line, so an embedded
		// newline would truncate the pattern silently — and a truncated regex
		// still compiles, into a different one. The table writes `\n` as two
		// characters (single quotes are TOML's literal strings), so this only
		// fires on a genuine mistake.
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
