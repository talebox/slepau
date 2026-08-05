fn main() {
	// Tauri embeds `frontendDist` (../dist) at compile time — a missing one
	// is a hard panic in the codegen macro, and a changed one is invisible
	// unless the crate rebuilds. So: assemble our half of it here, and ask
	// cargo to rebuild us whenever the assembled bundle moves.
	//
	// `app/dist` is generated (the repo gitignores `**/dist/**`), so this is
	// what makes a bare `cargo check` work in a fresh clone; `build_app` only
	// adds the Parcel bundles under `dist/web`.
	println!("cargo:rerun-if-changed=../src");
	println!("cargo:rerun-if-changed=../dist");
	copy_shell();
	tauri_build::build();
}

/// `app/src/*` → `app/dist/*`, flat. The shell's first-run screen is plain
/// HTML/JS with no build step, so copying *is* the build.
fn copy_shell() {
	let src = std::path::Path::new("../src");
	let dist = std::path::Path::new("../dist");
	if let Err(err) = std::fs::create_dir_all(dist) {
		println!("cargo:warning=couldn't create app/dist: {err}");
		return;
	}
	let entries = match std::fs::read_dir(src) {
		Ok(v) => v,
		Err(err) => {
			println!("cargo:warning=couldn't read app/src: {err}");
			return;
		},
	};
	for entry in entries.flatten() {
		let from = entry.path();
		if !from.is_file() {
			continue;
		}
		let to = dist.join(entry.file_name());
		// Only when it actually changed: we're inside a `rerun-if-changed`
		// path, so touching files we didn't need to touch would make every
		// cargo invocation rebuild the crate.
		if same_contents(&from, &to) {
			continue;
		}
		if let Err(err) = std::fs::copy(&from, &to) {
			println!(
				"cargo:warning=couldn't copy {} into app/dist: {err}",
				from.display()
			);
		}
	}
}

fn same_contents(a: &std::path::Path, b: &std::path::Path) -> bool {
	match (std::fs::read(a), std::fs::read(b)) {
		(Ok(a), Ok(b)) => a == b,
		_ => false,
	}
}
