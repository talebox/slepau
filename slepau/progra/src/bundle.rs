//! The git bundle header — a stable, documented text prefix
//! (`gitformat-bundle(5)`), parsed here so recording refs never needs a
//! `git` subprocess:
//!
//! ```text
//! # v2 git bundle
//! -<oid> <a commit the bundle assumes you have>   (prerequisites)
//! <oid> <refname>                                 (references)
//!                                                 (blank line)
//! <pack bytes…>
//! ```
//!
//! v3 adds `@capability` lines (e.g. `@object-format=sha256`) between the
//! signature and the prerequisites. Only the header is read; the pack is
//! the pack's business.

use std::collections::BTreeMap;

/// What a bundle's header says: its heads, and how much history it
/// assumes you already have.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Header {
	/// ref name → commit, in header order (sorted — the order is git's,
	/// not meaning)
	pub refs: BTreeMap<String, String>,
	/// Prerequisite count. Anything above zero is a partial bundle — it
	/// can't be cloned on its own.
	pub prerequisites: usize,
}

/// A 40- (sha1) or 64-char (sha256) lowercase hex object id.
fn is_oid(v: &str) -> bool {
	(v.len() == 40 || v.len() == 64) && v.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Reads the header off the front of a bundle's bytes.
///
/// `Err` carries a human sentence — these travel to whoever pushed.
pub fn parse(bytes: &[u8]) -> Result<Header, String> {
	let not_a_bundle =
		"That doesn't look like a git bundle — `git bundle create <file> --all` makes one."
			.to_string();
	let mut lines = bytes.split(|&b| b == b'\n');
	let signature = lines.next().ok_or_else(|| not_a_bundle.clone())?;
	if signature != b"# v2 git bundle" && signature != b"# v3 git bundle" {
		return Err(not_a_bundle);
	}
	let mut header = Header::default();
	for line in lines {
		// The blank line: header over, pack begins
		if line.is_empty() {
			if header.refs.is_empty() {
				return Err("That bundle carries no refs — nothing to keep.".into());
			}
			return Ok(header);
		}
		let Ok(line) = std::str::from_utf8(line) else {
			return Err(not_a_bundle);
		};
		match line.as_bytes()[0] {
			// v3 capabilities — object-format only changes the oid width,
			// which `is_oid` already takes either of
			b'@' => {},
			b'-' => header.prerequisites += 1,
			_ => {
				let (oid, name) = line.split_once(' ').ok_or_else(|| not_a_bundle.clone())?;
				if !is_oid(oid) || name.is_empty() {
					return Err(not_a_bundle);
				}
				header.refs.insert(name.to_string(), oid.to_string());
			},
		}
	}
	// Ran out of bytes before the blank line — a truncated header
	Err(not_a_bundle)
}

#[cfg(test)]
mod tests {
	use std::process::{Command, Stdio};

	use super::*;

	const OID_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
	const OID_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

	#[test]
	fn a_v2_header_yields_its_refs() {
		let bytes = format!(
			"# v2 git bundle\n{OID_A} refs/heads/main\n{OID_B} refs/tags/v1\n\nPACKjunk"
		);
		let h = parse(bytes.as_bytes()).unwrap();
		assert_eq!(h.prerequisites, 0);
		assert_eq!(
			h.refs,
			[
				("refs/heads/main".to_string(), OID_A.to_string()),
				("refs/tags/v1".to_string(), OID_B.to_string()),
			]
			.into()
		);
	}

	#[test]
	fn v3_capabilities_and_sha256_oids_parse() {
		let oid = "c".repeat(64);
		let bytes =
			format!("# v3 git bundle\n@object-format=sha256\n{oid} refs/heads/main\n\nPACK");
		let h = parse(bytes.as_bytes()).unwrap();
		assert_eq!(h.refs["refs/heads/main"], oid);
	}

	#[test]
	fn prerequisites_are_counted_not_refs() {
		let bytes = format!(
			"# v2 git bundle\n-{OID_A} a commit you need\n{OID_B} refs/heads/main\n\nPACK"
		);
		let h = parse(bytes.as_bytes()).unwrap();
		assert_eq!(h.prerequisites, 1);
		assert_eq!(h.refs.len(), 1);
	}

	#[test]
	fn junk_and_truncation_are_refused() {
		assert!(parse(b"PK\x03\x04 not a bundle").is_err());
		assert!(parse(b"").is_err());
		// A real signature but the header never closes
		assert!(parse(format!("# v2 git bundle\n{OID_A} refs/heads/x").as_bytes()).is_err());
		// No refs at all
		assert!(parse(b"# v2 git bundle\n\nPACK").is_err());
		// Binary where a line should be
		assert!(parse(b"# v2 git bundle\n\xff\xfe\n\n").is_err());
	}

	/// A git call that asserts success — the fixtures' hands
	fn sh_git(dir: &std::path::Path, args: &[&str]) -> String {
		let out = Command::new("git")
			.arg("-C")
			.arg(dir)
			.args([
				"-c",
				"user.name=progra",
				"-c",
				"user.email=progra@test",
				"-c",
				"commit.gpgsign=false",
				"-c",
				"init.defaultBranch=main",
			])
			.args(args)
			.stdin(Stdio::null())
			.output()
			.unwrap();
		assert!(
			out.status.success(),
			"git {args:?} failed: {}",
			String::from_utf8_lossy(&out.stderr)
		);
		String::from_utf8_lossy(&out.stdout).trim().to_owned()
	}

	#[test]
	fn a_real_bundle_parses_to_what_list_heads_says() {
		let dir = std::env::temp_dir().join(format!("progra_bundle_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		std::fs::create_dir_all(&dir).unwrap();
		std::fs::write(dir.join("a.txt"), "hello").unwrap();
		sh_git(&dir, &["init", "-q"]);
		sh_git(&dir, &["add", "."]);
		sh_git(&dir, &["commit", "-q", "-m", "one"]);
		sh_git(&dir, &["tag", "v1"]);
		let bundle = dir.join("all.bundle");
		let bundle_str = bundle.to_str().unwrap().to_owned();
		sh_git(&dir, &["bundle", "create", &bundle_str, "--all", "HEAD"]);

		let parsed = parse(&std::fs::read(&bundle).unwrap()).unwrap();
		assert_eq!(parsed.prerequisites, 0);

		// `git bundle list-heads` on the same file is the reference answer
		let listed: BTreeMap<String, String> =
			sh_git(&dir, &["bundle", "list-heads", &bundle_str])
				.lines()
				.map(|l| {
					let (oid, name) = l.split_once(' ').unwrap();
					(name.to_string(), oid.to_string())
				})
				.collect();
		assert_eq!(parsed.refs, listed);
		assert!(parsed.refs.contains_key("refs/heads/main"));
		assert!(parsed.refs.contains_key("refs/tags/v1"));

		// The round-trip's other half: a bundle that parses here is one git
		// can clone whole — the bytes media hands back are these, verbatim
		// (content-addressed, verified on land)
		let clone = dir.join("clone");
		sh_git(&dir, &["clone", "-q", &bundle_str, clone.to_str().unwrap()]);
		assert_eq!(
			std::fs::read_to_string(clone.join("a.txt")).unwrap(),
			"hello"
		);

		std::fs::remove_dir_all(&dir).ok();
	}
}
