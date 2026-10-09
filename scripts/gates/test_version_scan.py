#!/usr/bin/env python3
"""Pins `scripts/gates/version_scan.py` — the lane the 0.8.2 copy wanted.

The release's one number lives in two files (`Cargo.toml` and
`app/Cargo.toml`, the app's workspace being deliberately separate), and a
root-only bump publishes a head no installed phone can catch up to. What the
lane must do is exact, so its edges are what need pinning:

  * the two agree → exit 0, and the number is said out loud;
  * they disagree → exit 1, naming **both** files, each with its own line and
    number, and the count of what to bump;
  * a `version` in some other table is not the release's — only
    `[workspace.package]`'s counts;
  * a missing manifest is a failure with its name, not a crash.

Fixtures are throwaway trees under the system temp dir. Nothing imports the
gate: it is exercised through the same interface `agent guards` uses — argv,
stdout, exit code.

	python3 scripts/gates/test_version_scan.py
"""
import os, shutil, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
GATE = os.path.join(HERE, "version_scan.py")

ROOTS, CASES = [], []


def fixture(files):
	root = tempfile.mkdtemp(prefix="version_scan_")
	ROOTS.append(root)
	for rel, text in files.items():
		full = os.path.join(root, rel)
		os.makedirs(os.path.dirname(full) or root, exist_ok=True)
		with open(full, "w", encoding="utf-8") as f:
			f.write(text)
	return root


def case(name, files, code, *needles):
	run = subprocess.run(
		[sys.executable, GATE, fixture(files)], capture_output=True, text=True
	)
	bad = run.returncode != code or any(n not in run.stdout for n in needles)
	print(f"{'FAIL' if bad else 'ok  '} {name}")
	if bad:
		print(f"     wanted exit {code} and {needles!r}; got exit {run.returncode}")
		for line in run.stdout.splitlines():
			print(f"     | {line}")
	CASES.append(not bad)


def main():
	root = "[workspace]\n\n[workspace.package]\nversion = \"0.8.3\"\n"
	app = "[workspace.package]\nversion = \"0.8.3\"\n"
	case(
		"the two homes agree: exit 0 and the number is said",
		{"Cargo.toml": root, "app/Cargo.toml": app},
		0,
		"both say 0.8.3",
	)
	case(
		"a root-only bump names both files and both numbers",
		{
			"Cargo.toml": root.replace("0.8.3", "0.9.0"),
			"app/Cargo.toml": app,
		},
		1,
		'Cargo.toml:4: version = "0.9.0"',
		'app/Cargo.toml:2: version = "0.8.3"',
		"says 0.9.0 and app/Cargo.toml says 0.8.3",
	)
	case(
		"an app-only bump is refused too, the other way round",
		{
			"Cargo.toml": root,
			"app/Cargo.toml": app.replace("0.8.3", "0.8.2"),
		},
		1,
		'says 0.8.3 and app/Cargo.toml says 0.8.2',
	)
	case(
		"a version in another table is not the release's",
		{
			"Cargo.toml": "[workspace.package]\nedition = \"2024\"\n\n"
			"[dependencies]\ncommon = { version = \"0.8.3\" }\n",
			"app/Cargo.toml": app,
		},
		1,
		"Cargo.toml: `[workspace.package]` carries no `version`",
	)
	case(
		"a missing app manifest fails with its name, not a traceback",
		{"Cargo.toml": root},
		1,
		"app/Cargo.toml: missing",
	)

	failed = CASES.count(False)
	for root_dir in ROOTS:
		shutil.rmtree(root_dir, ignore_errors=True)
	if failed:
		print(f"\n{failed}/{len(CASES)} version_scan case(s) failed.")
		sys.exit(1)
	print(f"\nversion_scan tests OK ({len(CASES)} cases)")


if __name__ == "__main__":
	main()
