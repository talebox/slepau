//! One manifest row, one parser, one policy per caller.
//!
//! The manifest is JSON lines — one row per file the walk kept — and it
//! is the resume story: content addressing makes the wire idempotent, so
//! "resume" is "run again", and the previous manifest is what makes the
//! second run cheap (unchanged `(size, mtime)` reuses its recorded hash).
//!
//! Three parsers of this one file had grown apart (D6): the send lane
//! refused the whole manifest over one bad line, `ingest` and `takeout`
//! silently dropped it — and `watch` used *both* on the same file in one
//! pass, so a corrupt line quietly changed its deletion diff and then
//! hard-failed its send. The fork was never about the file; it was about
//! what a caller can afford. So it is an argument now ([`OnBadLine`]),
//! and the count of skipped lines comes back with the rows instead of
//! being swallowed.
//!
//! [`Row`] is `client::batch::TreeEntry` — the wire's tree line — because
//! the two structs already had the same five fields, and copying one into
//! the other per send was a whole-vec clone for nothing (P13).

use std::{
	collections::HashMap,
	fs,
	io::{self, BufRead},
	path::Path,
};

/// One manifest line: a path relative to the root, its kind (`file` or
/// `symlink`), size, mtime in nanoseconds, and the full blake3 of its
/// contents — `None` for a symlink, which carries no bytes.
///
/// This is the wire's own tree row. Keeping them one type is what lets a
/// manifest be read and sent without a translation pass.
pub type Row = client::batch::TreeEntry;

/// What a line the parser can't read means to the caller.
pub enum OnBadLine {
	/// Refuse the file. The send lane's answer: a manifest with a torn
	/// line names a *different* tree than the one that was hashed, and
	/// filing a different tree is worse than filing none.
	Fail,
	/// Skip the line and count it. Every walker's answer: a row we can't
	/// read is a file we hash again, which costs CPU and risks nothing.
	SkipCounted,
}

/// The rows at `path`, whatever shape they are, and how many lines had to
/// be skipped to get them.
///
/// The takeout lane's rows are not a manifest's ([`Row`]) — they carry an
/// album, a told date and the record id the bytes landed on, and no `kind`
/// — but the *file* is the same file: JSON lines, one row each. What was
/// duplicated was never the shape, it was the policy (D6), so the shape is
/// the caller's and the policy is here.
///
/// A missing file is an error, because a caller reading a manifest back
/// wants to hear that it isn't there. The forgiving form is
/// `read_rows(path, SkipCounted).unwrap_or_default()`, which for [`Row`] is
/// [`last`].
pub fn read_rows<T: serde::de::DeserializeOwned>(
	path: &Path,
	policy: OnBadLine,
) -> io::Result<(Vec<T>, usize)> {
	let file = fs::File::open(path)?;
	let mut rows = Vec::new();
	let mut skipped = 0;
	for line in io::BufReader::new(file).lines() {
		let line = line?;
		match serde_json::from_str::<T>(&line) {
			Ok(row) => rows.push(row),
			Err(err) => match policy {
				OnBadLine::Fail => return Err(io::Error::other(err)),
				OnBadLine::SkipCounted => skipped += 1,
			},
		}
	}
	Ok((rows, skipped))
}

/// [`read_rows`] for a manifest's own rows.
pub fn read(path: &Path, policy: OnBadLine) -> io::Result<(Vec<Row>, usize)> {
	read_rows(path, policy)
}

/// The previous run's rows, forgiving everything: a manifest that isn't
/// there is a first run, an unreadable one is the same answer, and a bad
/// line is counted rather than fatal.
///
/// The count is the caller's to say out loud — a manifest that lost
/// twelve lines re-hashes twelve files, and the receipt says so.
pub fn last(path: &Path) -> (Vec<Row>, usize) {
	read(path, OnBadLine::SkipCounted).unwrap_or_default()
}

/// The rows as JSON lines, atomically and durably ([`crate::atomic`]).
///
/// The two copies of this both did tmp+rename and neither fsynced (D6),
/// so a power cut could land the rename before the bytes and leave an
/// empty manifest where a whole one had been.
pub fn write_rows<T: serde::Serialize>(path: &Path, rows: &[T]) -> io::Result<()> {
	crate::atomic::write_with(path, |out| {
		for row in rows {
			writeln!(out, "{}", serde_json::to_string(row)?)?;
		}
		Ok(())
	})
}

/// [`write_rows`] for a manifest's own rows.
pub fn write(path: &Path, rows: &[Row]) -> io::Result<()> { write_rows(path, rows) }

/// A name for exactly this set of rows: 64 hex chars over a canonical
/// rendering of every field.
///
/// `watch` marks a folder "sent up to here" with one of these, so the
/// mark has to mean the same thing for the same tree no matter how the
/// file was serialized. Fields are NUL-separated, which no path can
/// contain, so two different row sets can never render the same bytes.
pub fn fingerprint(rows: &[Row]) -> String {
	let mut h = blake3::Hasher::new();
	for row in rows {
		for field in [
			row.path.as_str(),
			row.kind.as_str(),
			&row.size.to_string(),
			&row.mtime.to_string(),
			row.blake3.as_deref().unwrap_or(""),
		] {
			h.update(field.as_bytes());
			h.update(b"\0");
		}
		h.update(b"\n");
	}
	h.finalize().to_hex().to_string()
}

/// Where one root's manifest and receipt live under the data dir:
/// `ingest/<name>_<hex8>` — the name for humans, the hash for uniqueness
/// (see [`crate::paths::ingest_dir`]).
///
/// Every verb must spell the root the same way before asking for this, or
/// one folder gets two working dirs and is hashed and filed twice (C2) —
/// [`crate::rules::rooted`] is the one spelling.
pub fn out_key(root: &Path) -> String {
	let hex = blake3::hash(root.to_string_lossy().as_bytes()).to_hex();
	let name = root
		.file_name()
		.map(|n| n.to_string_lossy().into_owned())
		.unwrap_or_else(|| "root".into());
	format!("{name}_{}", &hex.as_str()[..8])
}

/// Every hash in the rows, once each, in the order they first appear —
/// what the have-protocol is asked about. Four copies of this counted the
/// same set (D11); two equal files are one question and one upload.
pub fn unique_hashes(rows: &[Row]) -> Vec<String> {
	let mut seen = std::collections::HashSet::new();
	rows
		.iter()
		.filter_map(|r| r.blake3.as_deref())
		.filter(|h| seen.insert(*h))
		.map(String::from)
		.collect()
}

/// hash → the **first** path that carries it.
///
/// Duplicated content is one blob with several names, and the receipts,
/// the audit's "missing" list and the refusal lines all have to name
/// *one* of them. Three call sites named the first and two the last
/// (C5) — first wins everywhere now, because it is the one the send
/// itself uploads ([`unique_hashes`] keeps the first sighting too), so a
/// refusal names the file whose bytes were actually offered.
pub fn path_of(rows: &[Row]) -> HashMap<&str, &str> {
	let mut out: HashMap<&str, &str> = HashMap::new();
	for row in rows {
		if let Some(hash) = row.blake3.as_deref() {
			out.entry(hash).or_insert(row.path.as_str());
		}
	}
	out
}

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;

	use super::*;

	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("dacru_manifest", test) }

	fn row(path: &str, hash: Option<&str>) -> Row {
		Row {
			path: path.into(),
			kind: if hash.is_some() { "file" } else { "symlink" }.into(),
			size: 7,
			mtime: 11,
			blake3: hash.map(String::from),
		}
	}

	#[test]
	fn rows_survive_a_write_and_a_read() {
		let t = tmp_dir("round_trip");
		let at = t.path().join("manifest.jsonl");
		let rows = vec![row("a.txt", Some("aa")), row("link", None)];
		write(&at, &rows).unwrap();

		let (back, skipped) = read(&at, OnBadLine::Fail).unwrap();
		assert_eq!(skipped, 0);
		assert_eq!(back.len(), 2);
		assert_eq!(back[0].path, "a.txt");
		assert_eq!(back[0].blake3.as_deref(), Some("aa"));
		assert_eq!(back[1].kind, "symlink");
		assert_eq!(back[1].blake3, None, "a link carries no bytes");
		// One row per line, and nothing left beside the file
		assert_eq!(fs::read_to_string(&at).unwrap().lines().count(), 2);
		assert!(!t.path().join("manifest.jsonl.tmp").exists());
	}

	/// D6: the fork was never about the file, it was about what the caller
	/// can afford. The send refuses a manifest it can't read whole; a
	/// walker counts the line and hashes that file again.
	#[test]
	fn a_bad_line_fails_for_one_caller_and_counts_for_the_other() {
		let t = tmp_dir("policy");
		let at = t.path().join("manifest.jsonl");
		fs::write(
			&at,
			"{\"path\":\"a.txt\",\"kind\":\"file\",\"size\":1,\"mtime\":2}\n\
			 not json at all\n\
			 {\"path\":\"b.txt\",\"kind\":\"file\",\"size\":3,\"mtime\":4}\n",
		)
		.unwrap();

		assert!(
			read(&at, OnBadLine::Fail).is_err(),
			"a torn line names a different tree — the send must not file it"
		);

		let (rows, skipped) = read(&at, OnBadLine::SkipCounted).unwrap();
		assert_eq!(skipped, 1, "counted, never swallowed");
		let paths: Vec<&str> = rows.iter().map(|r| r.path.as_str()).collect();
		assert_eq!(paths, ["a.txt", "b.txt"]);
	}

	#[test]
	fn a_manifest_that_isnt_there_is_a_first_run_not_a_failure() {
		let t = tmp_dir("missing");
		let at = t.path().join("never-written.jsonl");
		assert!(read(&at, OnBadLine::SkipCounted).is_err(), "read says so");
		assert_eq!(last(&at).0.len(), 0, "…and `last` reads it as no rows");
		assert_eq!(last(&at).1, 0);
	}

	/// The policy is this module's; the shape is the caller's. The takeout
	/// lane's rows are a different five fields in the same kind of file, and
	/// they used to come with a second reader and a second writer (D6).
	#[test]
	fn any_row_shape_rides_the_same_reader_and_writer() {
		#[derive(serde::Serialize, serde::Deserialize, PartialEq, Debug)]
		struct Kept {
			path: String,
			album: String,
			#[serde(default, skip_serializing_if = "Option::is_none")]
			taken: Option<i64>,
		}
		let t = tmp_dir("shapes");
		let at = t.path().join("manifest.jsonl");
		let kept = vec![
			Kept {
				path: "IMG_1.jpg".into(),
				album: "Lake 2019".into(),
				taken: Some(1_562_198_400),
			},
			Kept {
				path: "IMG_2.jpg".into(),
				album: String::new(),
				taken: None,
			},
		];
		write_rows(&at, &kept).unwrap();

		let (back, skipped) = read_rows::<Kept>(&at, OnBadLine::Fail).unwrap();
		assert_eq!((back, skipped), (kept, 0));
		// One bad line, one policy each way — the same rules as a manifest's
		fs::write(&at, "not json\n{\"path\":\"a\",\"album\":\"\"}\n").unwrap();
		assert!(read_rows::<Kept>(&at, OnBadLine::Fail).is_err());
		let (back, skipped) = read_rows::<Kept>(&at, OnBadLine::SkipCounted).unwrap();
		assert_eq!((back.len(), skipped), (1, 1));
	}

	/// The mark `watch` keeps has to mean "this exact tree". Two rows that
	/// differ in any field are two fingerprints — including the case a
	/// naive `path + hash` join would alias.
	#[test]
	fn a_fingerprint_names_exactly_one_set_of_rows() {
		let rows = vec![row("a.txt", Some("aa")), row("b/c.txt", Some("bb"))];
		let name = fingerprint(&rows);
		assert_eq!(name.len(), 64);
		assert_eq!(fingerprint(&rows), name, "stable across calls");

		// Order is content: a reordered manifest is a different manifest
		let mut swapped = rows.clone();
		swapped.swap(0, 1);
		assert_ne!(fingerprint(&swapped), name);

		// Every field counts
		for changed in [
			{
				let mut r = rows.clone();
				r[0].size = 8;
				r
			},
			{
				let mut r = rows.clone();
				r[0].mtime = 12;
				r
			},
			{
				let mut r = rows.clone();
				r[0].kind = "symlink".into();
				r
			},
			{
				let mut r = rows.clone();
				r[0].blake3 = None;
				r
			},
			{
				let mut r = rows.clone();
				r.pop();
				r
			},
		] {
			assert_ne!(fingerprint(&changed), name);
		}

		// And no pair of paths can fake another pair's rendering
		let tricky = vec![row("a", Some("x")), row("b", Some("y"))];
		let joined = vec![row("a\0b", Some("x\0y"))];
		assert_ne!(fingerprint(&tricky), fingerprint(&joined));
		assert_eq!(fingerprint(&[]), fingerprint(&[]));
	}

	#[test]
	fn the_out_key_is_a_name_and_a_hash() {
		let key = out_key(Path::new("/home/anna/Photos"));
		let (name, hex) = key.split_once('_').unwrap();
		assert_eq!(name, "Photos");
		assert_eq!(hex.len(), 8);
		assert_ne!(
			out_key(Path::new("/srv/Photos")),
			key,
			"same name, elsewhere"
		);
		// This is a hash of the path as written, right down to a trailing
		// slash — which is exactly why every verb canonicalizes before it
		// asks (C2, `rules::rooted`). Two spellings here really would make
		// two working dirs, so no caller is allowed to spell it themselves.
		assert_ne!(out_key(Path::new("/home/anna/Photos/")), key);
		assert!(out_key(Path::new("/")).starts_with("root_"));
	}

	/// C5: one hash, several names — the first one wins, because it is the
	/// name whose bytes the send actually offered.
	#[test]
	fn duplicate_content_is_named_by_its_first_path() {
		let rows = vec![
			row("b/second.txt", Some("dup")),
			row("a/first.txt", Some("dup")),
			row("link", None),
			row("c/only.txt", Some("solo")),
		];
		assert_eq!(unique_hashes(&rows), ["dup", "solo"], "asked once each");
		let by_hash = path_of(&rows);
		assert_eq!(by_hash["dup"], "b/second.txt", "first sighting, not last");
		assert_eq!(by_hash["solo"], "c/only.txt");
		assert_eq!(by_hash.len(), 2, "a link has no hash to name");
	}
}
