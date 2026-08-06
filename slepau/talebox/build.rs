//! Bakes `web/dist` into the binary, when asked to.
//!
//! Generates `dist.rs`: a sorted `&[(path, bytes)]` of everything under
//! the dist folder, `include_bytes!`-ed. With the `embed-web` feature off
//! the table is empty and `src/web.rs` serves the same files off disk —
//! which is why a dev build doesn't need `web/dist` to exist at all, and
//! why the release artifact is one file.
//!
//! It is deliberately not `rust-embed`/`include_dir`: both want the
//! folder to exist at compile time no matter what, and "a dev build must
//! not need the web bundles" is the requirement.

use std::{
	env, fs,
	path::{Path, PathBuf},
};

fn main() {
	println!("cargo:rerun-if-env-changed=WEB_DIST_EMBED");
	let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("dist.rs");

	if env::var("CARGO_FEATURE_EMBED_WEB").is_err() {
		fs::write(&out, "pub static FILES: &[(&str, &[u8])] = &[];\n").unwrap();
		return;
	}

	let root = env::var("WEB_DIST_EMBED")
		.map(PathBuf::from)
		.unwrap_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/dist"));
	let root = root.canonicalize().unwrap_or_else(|err| {
		panic!(
			"feature `embed-web` needs the web bundles: {root:?} ({err}). \
			Run `yarn build` in web/, or set WEB_DIST_EMBED."
		)
	});
	println!("cargo:rerun-if-changed={}", root.display());

	let mut files = Vec::new();
	walk(&root, &root, &mut files);
	files.sort();
	assert!(
		!files.is_empty(),
		"feature `embed-web` and {root:?} is empty; nothing would be served."
	);

	let mut src = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
	for (rel, abs) in &files {
		src.push_str(&format!(
			"\t({rel:?}, include_bytes!({:?})),\n",
			abs.display().to_string()
		));
	}
	src.push_str("];\n");
	fs::write(&out, src).unwrap();
	println!("cargo:warning=talebox embedded {} web files", files.len());
}

/// Every file under `dir`, as (slash-separated path relative to `root`,
/// absolute path).
fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
	let Ok(entries) = fs::read_dir(dir) else {
		return;
	};
	for entry in entries.filter_map(Result::ok) {
		let path = entry.path();
		if path.is_dir() {
			walk(root, &path, out);
		} else if let Ok(rel) = path.strip_prefix(root) {
			out.push((
				rel
					.components()
					.map(|c| c.as_os_str().to_string_lossy())
					.collect::<Vec<_>>()
					.join("/"),
				path.clone(),
			));
		}
	}
}
