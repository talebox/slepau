#!/usr/bin/env python3
"""The release's one number lives in two files, and they must agree.

`Cargo.toml`'s `[workspace.package] version` is what `scripts/env.nu` hands
`release publish` (`APP_VERSION`): the channel head, the node binary, the web
bundle and the pacman package. `app/Cargo.toml`'s is another workspace's — the
root deliberately `exclude`s `app` so GTK/webkit deps stay out of every
service build — and it is the number the *shell* knows: `env!("CARGO_PKG_VERSION")`
in `app/src-tauri` (what `web/common/utils/updates.js::check_update` compares
against `/release/latest`, what the weekly reminder reads) and what
`scripts/app.nu` turns into the APK's `versionCode`/`versionName`.

A release published from one bump alone is a release no installed phone can
reach: the head says 0.9.0, the shell still says 0.8.2, so every device is told
forever that 0.9.0 is out and is buzzed about it once a week. Two homes, one
release number. This refuses a tree where they differ, and names both files and
both numbers. Prints `version OK (0.8.5)` and exits 0 when they agree. Run from
the repo root:

	python3 scripts/gates/version_scan.py .
"""
import os, re, sys

# `[workspace.package]` up to the next section header, so a `version` in some
# `[dependencies]` table cannot stand in for the release's.
BLOCK = re.compile(r"^\[workspace\.package\](.*?)(?=^\[|\Z)", re.S | re.M)
VERSION = re.compile(r'^version\s*=\s*"([^"]+)"', re.M)


def version_of(root, path):
	"""`(version, "path:line: version = ...")`, or None with the reason printed."""
	full = os.path.join(root, path)
	if not os.path.exists(full):
		print(f"{path}: missing — the release's version lives here still")
		return None
	src = open(full, encoding="utf-8", errors="replace").read()
	block = BLOCK.search(src)
	if not block:
		print(f"{path}: no `[workspace.package]` section")
		return None
	m = VERSION.search(block.group(1))
	if not m:
		print(f"{path}: `[workspace.package]` carries no `version`")
		return None
	line = src.count("\n", 0, block.start(1) + m.start()) + 1
	return m.group(1), f'{path}:{line}: version = "{m.group(1)}"'


def main():
	root = sys.argv[1] if len(sys.argv) > 1 else "."
	head = version_of(root, "Cargo.toml")
	app = version_of(root, "app/Cargo.toml")
	if head is None or app is None:
		sys.exit(1)
	if head[0] != app[0]:
		print(head[1])
		print(app[1])
		print(
			f"\nCargo.toml says {head[0]} and app/Cargo.toml says {app[0]} — one release, "
			"one number. The head, the node and the web bundle build from Cargo.toml; the "
			"shell's own version and the APK's versionCode come from app/Cargo.toml. Bump "
			"both."
		)
		sys.exit(1)
	print(f"Cargo.toml and app/Cargo.toml both say {head[0]}")


if __name__ == "__main__":
	main()
