//! The receipt: written and parsed in one place, with one escaping rule.
//!
//! A receipt is the promise that nothing was skipped silently — every
//! byte dacru decided not to carry, and why. That makes it a *seam*, not
//! a log: progra reads the `git` lines, `dacru adopt` reads the
//! left-behind ones back to name what a window won't show, and `dacru
//! status` counts refusals out of them. So it stays line-oriented and
//! tab-separated, and this module owns both ends of it — a writer and its
//! parser belong in the same file (D7).
//!
//! Two things were wrong with the old arrangement:
//!
//! - **it was written by truncating in place** (R8). A kill mid-write left
//!   a torn file that suppressed the first-ingest ceremony forever (its
//!   existence *is* the "have we walked this before" tell), fed the adopt
//!   parser garbage, and handed progra half a line. Every full write goes
//!   through [`crate::atomic`] now, which fsyncs before it renames.
//! - **paths rode in raw** (R23). A file named `"a\nrefused\tx\ty"` wrote
//!   lines that every parser downstream believed. [`escape`] on the way
//!   out, [`unescape`] on the way in: a tab in a filename stops inventing
//!   a column, and a newline stops inventing a line.

use std::{borrow::Cow, fs, io, path::Path};

// ── the one escaping rule ──────────────────────────────────────────────

/// A field, safe to put between tabs: `\` becomes `\\`, a tab becomes
/// `\t`, a newline becomes `\n`. Nothing else is touched — the point is
/// to keep the framing honest, not to make the file unreadable.
pub fn escape(field: &str) -> Cow<'_, str> {
	if !field.contains(['\\', '\t', '\n']) {
		return Cow::Borrowed(field);
	}
	let mut out = String::with_capacity(field.len() + 8);
	for c in field.chars() {
		match c {
			'\\' => out.push_str("\\\\"),
			'\t' => out.push_str("\\t"),
			'\n' => out.push_str("\\n"),
			c => out.push(c),
		}
	}
	Cow::Owned(out)
}

/// [`escape`], undone. An escape this rule doesn't know (`\x`) survives
/// verbatim, both characters of it — a receipt written before the rule
/// existed still reads as close to itself as it can.
pub fn unescape(field: &str) -> Cow<'_, str> {
	if !field.contains('\\') {
		return Cow::Borrowed(field);
	}
	let mut out = String::with_capacity(field.len());
	let mut chars = field.chars();
	while let Some(c) = chars.next() {
		if c != '\\' {
			out.push(c);
			continue;
		}
		match chars.next() {
			Some('\\') => out.push('\\'),
			Some('t') => out.push('\t'),
			Some('n') => out.push('\n'),
			Some(other) => {
				out.push('\\');
				out.push(other);
			},
			None => out.push('\\'),
		}
	}
	Cow::Owned(out)
}

/// One tab-separated line: the kind, then its fields, every one of them
/// escaped. Nothing writes a receipt line by hand.
pub fn line(kind: &str, fields: &[&str]) -> String {
	let mut s = String::from(kind);
	for field in fields {
		s.push('\t');
		s.push_str(&escape(field));
	}
	s
}

// ── the refusal lines: three arities, one place ────────────────────────

/// `refused\t<path>\t<hash>\t<why>` — the send lane's, appended to the
/// folder's own receipt after the local half's lines.
pub fn refused_blob(rel: &str, hash: &str, why: &str) -> String {
	line("refused", &[rel, hash, why])
}

/// `refused\t<path>\t<why>` — a takeout's, where the hash is the record's
/// business and the person's question is which photo stayed home.
pub fn refused_photo(rel: &str, why: &str) -> String { line("refused", &[rel, why]) }

/// `refused\t<stamp>\t<root>\t<path>\t<why>` — the watcher's rolling
/// receipt, where a line has to say *when* and *which folder* as well.
pub fn refused_pass(stamp: &str, root: &Path, rel: &str, why: &str) -> String {
	line("refused", &[stamp, &root.to_string_lossy(), rel, why])
}

/// `deleted\t<stamp>\t<root>\t<path>` — gone from this machine, kept on
/// your node. The attic keeps; a deletion is never propagated.
pub fn deleted_pass(stamp: &str, root: &Path, rel: &str) -> String {
	line("deleted", &[stamp, &root.to_string_lossy(), rel])
}

/// `sync\t<stamp>\t<root>\tchanged=…\tsent=…\tdeleted=…[\trefused=…]\trun=…`
/// — one dated line per batch. `refused=` appears only when there is
/// something to confess, so a clean pass keeps the line it always had.
pub fn synced(
	stamp: &str,
	root: &Path,
	changed: usize,
	sent: usize,
	deleted: usize,
	refused: usize,
	run: &str,
) -> String {
	let held = match refused {
		0 => String::new(),
		n => format!("\trefused={n}"),
	};
	format!(
		"{}\tchanged={changed}\tsent={sent}\tdeleted={deleted}{held}\trun={run}",
		line("sync", &[stamp, &root.to_string_lossy()])
	)
}

// ── the walk's vocabulary ──────────────────────────────────────────────

/// One line of an ingest receipt — the shapes are the contract with
/// progra and with [`parse_unwindowed`], so they are written down here
/// once and rendered nowhere else. The `files` counts never reach the
/// file; they feed the rehearsal's summary.
pub enum Line {
	/// `skip\t<rule>\t<path>\t<bytes>` — or `secret\t…` when the rule is
	/// secrets-shaped, so no reader ever mistakes a key for something
	/// rebuildable
	Named {
		rule: &'static crate::rules::Rule,
		rel: String,
		bytes: u64,
		files: u64,
	},
	/// `git\t<path>\t<bytes>\t<remote>\t<commit>\tdirty=<n>[\tpreserved=<repo-id>]`,
	/// then one `dirty\t<path>\t<file>` line per dirty file. `preserved`
	/// names the progra repo now holding the bundle — an added field, never
	/// a reshaped line.
	Git {
		rel: String,
		bytes: u64,
		files: u64,
		remote: String,
		commit: String,
		dirty: Vec<String>,
		preserved: Option<String>,
	},
	/// `house\t<mount|data>\t<path>` — one of dacru's own walls, walked
	/// around. No byte count on purpose: the house isn't bytes of yours we
	/// decided not to carry, and weighing it means walking into the very
	/// thing being refused — a `du` of a live mount asks the node for every
	/// listing it has.
	House {
		which: crate::rules::Which,
		rel: String,
	},
	/// `symlink\t<path>\t<target>` — never followed, no bytes carried
	Symlink { rel: String, target: String },
	/// `special\t<path>` — fifos, sockets, devices
	Special { rel: String },
	/// `unreadable\t<path>\t<bytes>\t<why>`
	Unreadable {
		rel: String,
		bytes: u64,
		why: String,
	},
	/// `garbled\t<n>` — lines of the *previous* manifest that wouldn't
	/// parse, so that many files were hashed again. Counted rather than
	/// swallowed (D6); absent on every healthy run.
	Garbled { lines: usize },
}

impl Line {
	/// The rel path this line is about — what the rehearsal re-prefixes
	/// when it merges several folders into one plan.
	pub fn rel_mut(&mut self) -> Option<&mut String> {
		match self {
			Line::Named { rel, .. }
			| Line::Git { rel, .. }
			| Line::House { rel, .. }
			| Line::Symlink { rel, .. }
			| Line::Special { rel }
			| Line::Unreadable { rel, .. } => Some(rel),
			Line::Garbled { .. } => None,
		}
	}

	/// The line (or lines — a git repo names its dirty files) as the
	/// receipt spells them, newline-terminated.
	pub fn render(&self) -> String {
		match self {
			Line::Named {
				rule, rel, bytes, ..
			} => {
				let kind = if rule.secret() { "secret" } else { "skip" };
				format!("{}\n", line(kind, &[rule.pattern, rel, &bytes.to_string()]))
			},
			Line::Git {
				rel,
				bytes,
				remote,
				commit,
				dirty,
				preserved,
				..
			} => {
				let mut s = line("git", &[rel, &bytes.to_string(), remote, commit]);
				s.push_str(&format!("\tdirty={}", dirty.len()));
				if let Some(id) = preserved {
					s.push_str(&format!("\tpreserved={}", escape(id)));
				}
				s.push('\n');
				for d in dirty {
					s.push_str(&line("dirty", &[rel, d]));
					s.push('\n');
				}
				s
			},
			Line::House { which, rel } => format!("{}\n", line("house", &[which.word(), rel])),
			Line::Symlink { rel, target } => format!("{}\n", line("symlink", &[rel, target])),
			Line::Special { rel } => format!("{}\n", line("special", &[rel])),
			Line::Unreadable { rel, bytes, why } => {
				format!("{}\n", line("unreadable", &[rel, &bytes.to_string(), why]))
			},
			Line::Garbled { lines } => format!("garbled\t{lines}\n"),
		}
	}
}

// ── writing one ────────────────────────────────────────────────────────

/// A receipt being built: two header comments, the lines, then
/// `total\t<bytes>`. Held whole in memory on purpose — it lands in one
/// atomic write or not at all.
pub struct Receipt {
	text: String,
}

impl Receipt {
	/// `# dacru <verb> — <root>`, then `note` under it. Both are comments,
	/// so a parser skips them and a person reads them.
	pub fn new(verb: &str, root: &Path, note: &str) -> Receipt {
		Receipt {
			text: format!("# dacru {verb} — {}\n# {note}\n", root.display()),
		}
	}

	/// One already-rendered line, from [`line`] or a `render`.
	pub fn say(&mut self, rendered: &str) {
		self.text.push_str(rendered);
		if !rendered.ends_with('\n') {
			self.text.push('\n');
		}
	}

	/// Every [`Line`] the walk produced, in order.
	pub fn walked(&mut self, lines: &[Line]) {
		for l in lines {
			self.text.push_str(&l.render());
		}
	}

	/// The whole file's text, `total\t<bytes>` and all.
	pub fn finish(mut self, total: u64) -> String {
		self.text.push_str(&format!("total\t{total}\n"));
		self.text
	}

	/// [`finish`](Self::finish), landed atomically and fsynced (R8) — after
	/// which the send may append `refused` lines.
	///
	/// A file that already says exactly this is left alone, mtime and all.
	/// `watch` rewrites a folder's receipt every pass, so on a quiet folder
	/// "the same bytes" has to mean "don't touch it" (P7) — and a receipt
	/// that grew appended refusal lines is *not* the same bytes, so it is
	/// replaced and the re-refusal re-earns them.
	pub fn write_full(self, path: &Path, total: u64) -> io::Result<()> {
		let text = self.finish(total);
		if fs::read_to_string(path).ok().as_deref() == Some(text.as_str()) {
			return Ok(());
		}
		crate::atomic::write(path, text.as_bytes())
	}

	/// What it would say — for the rehearsal, which renders a plan and
	/// writes nothing at all.
	pub fn text(&self) -> &str { &self.text }
}

/// Lines appended to a receipt that already exists — the send lane's
/// refusals, after the local half's total.
///
/// Creates the file if the local half never got to write one, and hands
/// back its error instead of leaving the caller to `.ok()` it: a refusal
/// nobody could write down is exactly the thing a receipt exists to
/// prevent.
pub fn append(path: &Path, lines: &[String]) -> io::Result<()> {
	use std::io::Write as _;
	if lines.is_empty() {
		return Ok(());
	}
	if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
		fs::create_dir_all(dir)?;
	}
	let mut w = fs::OpenOptions::new()
		.create(true)
		.append(true)
		.open(path)?;
	for l in lines {
		writeln!(w, "{l}")?;
	}
	w.flush()
}

// ── reading one back ───────────────────────────────────────────────────

/// Something the receipt left behind — and therefore something a window
/// won't show, because the window shows what your node holds.
pub struct Unwindowed {
	pub rel: String,
	/// Why it stayed home, in the words the shout uses
	pub why: String,
	pub bytes: u64,
	/// Working trees go first: a clone is the one thing people assume is
	/// still sitting there
	git: bool,
}

/// The receipt, read back for the one question the adopt ceremony can't
/// answer on its own: what did we decide not to carry, that this folder
/// is about to stop holding? The parse is [`Line`]'s own contract —
/// tab-separated, kind first, every field unescaped.
///
/// A line it doesn't recognise is skipped, which is what lets the shapes
/// grow a field (`preserved=`) without a flag day. A torn last line — a
/// receipt killed mid-write, back when that was possible — costs that one
/// line and nothing more.
pub fn parse_unwindowed(text: &str) -> Vec<Unwindowed> {
	let mut out: Vec<Unwindowed> = text
		.lines()
		.filter_map(|l| {
			let f: Vec<&str> = l.split('\t').collect();
			let field = |n: usize| f.get(n).map(|v| unescape(v).into_owned());
			match *f.first()? {
				// `skip\t<rule>\t<path>\t<bytes>`
				"skip" => Some(Unwindowed {
					rel: field(2)?,
					why: format!("rebuildable — {}", field(1)?),
					bytes: field(3)?.parse().unwrap_or(0),
					git: false,
				}),
				// `secret\t<rule>\t<path>\t<bytes>`
				"secret" => Some(Unwindowed {
					rel: field(2)?,
					why: format!("a secret — {} stays on this machine", field(1)?),
					bytes: field(3)?.parse().unwrap_or(0),
					git: false,
				}),
				// `git\t<path>\t<bytes>\t<remote>\t<commit>\tdirty=<n>[…]`
				"git" => Some(Unwindowed {
					rel: field(1)?,
					why: match (field(3), f.iter().any(|v| v.starts_with("preserved="))) {
						(_, true) => "a git clone — kept whole on your node".into(),
						(Some(r), false) if !r.is_empty() => format!("a git clone — {r}"),
						_ => "a git clone".into(),
					},
					bytes: field(2)?.parse().unwrap_or(0),
					git: true,
				}),
				// `unreadable\t<path>\t<bytes>\t<why>`
				"unreadable" => Some(Unwindowed {
					rel: field(1)?,
					why: format!("couldn't read it — {}", field(3)?),
					bytes: field(2)?.parse().unwrap_or(0),
					git: false,
				}),
				_ => None,
			}
		})
		.collect();
	out.sort_by(|a, b| b.git.cmp(&a.git).then(b.bytes.cmp(&a.bytes)));
	out
}

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;

	use super::*;

	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("dacru_receipt", test) }

	/// R23: a filename can hold everything the receipt uses as punctuation.
	/// Escaped on the way out, unescaped on the way back, and the framing
	/// survives — a forged `refused` line stays one field of one line.
	#[test]
	fn a_hostile_filename_cannot_forge_a_line() {
		let nasty = "a\\b\tc\nrefused\tforged\tline\td";
		let out = escape(nasty);
		assert!(!out.contains('\t'), "{out}");
		assert!(!out.contains('\n'), "{out}");
		assert_eq!(unescape(&out), nasty, "round trip");

		// One line, four fields — the forged ones are inside field one
		let rendered = refused_blob(nasty, "abc123", "too big");
		assert_eq!(rendered.lines().count(), 1);
		let f: Vec<&str> = rendered.split('\t').collect();
		assert_eq!(f.len(), 4);
		assert_eq!(unescape(f[1]), nasty);
		assert_eq!((f[2], f[3]), ("abc123", "too big"));

		// A leading `refused` in a *name* is a name, not a kind
		let rendered = refused_photo("refused\tnope.jpg", "the node said no");
		let f: Vec<&str> = rendered.split('\t').collect();
		assert_eq!(f.len(), 3, "{rendered}");
		assert_eq!(unescape(f[1]), "refused\tnope.jpg");

		// Nothing is touched when nothing needs to be
		assert!(matches!(escape("plain/name.txt"), Cow::Borrowed(_)));
		assert!(matches!(unescape("plain/name.txt"), Cow::Borrowed(_)));
		// An escape we don't know keeps both of its characters
		assert_eq!(unescape("a\\xb"), "a\\xb");
		assert_eq!(unescape("trailing\\"), "trailing\\");
	}

	/// The parser has to survive what the writer can produce, including a
	/// path with a tab in it — which used to become an extra column and a
	/// wrong byte count.
	#[test]
	fn the_parser_reads_back_what_the_writer_wrote() {
		let mut r = Receipt::new("ingest", Path::new("/home/anna"), "why not");
		r.walked(&[
			Line::Unreadable {
				rel: "weird\tname.bin".into(),
				bytes: 42,
				why: "permission denied".into(),
			},
			Line::Git {
				rel: "code/repo".into(),
				bytes: 900,
				files: 9,
				remote: "https://example.com/r.git".into(),
				commit: "abc".into(),
				dirty: vec!["one.txt".into(), "two -> three.txt".into()],
				preserved: None,
			},
		]);
		let text = r.text().to_owned();

		let left = parse_unwindowed(&text);
		assert_eq!(left.len(), 2);
		// git first, then by size
		assert_eq!(left[0].rel, "code/repo");
		assert_eq!(left[0].why, "a git clone — https://example.com/r.git");
		assert_eq!(left[1].rel, "weird\tname.bin", "the tab came back whole");
		assert_eq!(left[1].bytes, 42, "…so the byte count is still right");
		// The dirty files are their own lines, under the repo's name
		assert!(
			text.contains("dirty\tcode/repo\ttwo -> three.txt\n"),
			"{text}"
		);
		assert!(text.contains("\tdirty=2\n"), "{text}");
	}

	/// R8: the whole point of the atomic write — and the reason a receipt
	/// that *was* torn (by the old writer) still has to be readable.
	#[test]
	fn a_full_write_lands_whole_and_a_torn_one_still_parses() {
		let t = tmp_dir("write_full");
		let at = t.path().join("receipt.txt");
		let mut r = Receipt::new("ingest", Path::new("/home/anna"), "the note");
		r.say(&line("special", &["dev/null"]));
		r.write_full(&at, 1234).unwrap();

		let text = fs::read_to_string(&at).unwrap();
		assert!(text.starts_with("# dacru ingest — /home/anna\n# the note\n"));
		assert!(text.contains("special\tdev/null\n"));
		assert!(text.ends_with("total\t1234\n"));
		assert!(!t.path().join("receipt.txt.tmp").exists(), "no temp left");

		// What the old truncate-in-place writer could leave: a half line.
		// The parser keeps every whole line and loses only the torn one.
		let torn = "# dacru ingest — /home/anna\n\
		            skip\tnode_modules\tsite/node_modules\t30\n\
		            unreadable\tbroken.bin\t7";
		let left = parse_unwindowed(torn);
		assert_eq!(left.len(), 1, "the whole line survived");
		assert_eq!(left[0].rel, "site/node_modules");
	}

	/// The refusals go on after the total, and the file is created when the
	/// local half never wrote one — the old opener was append-without-create
	/// and every caller swallowed the error.
	#[test]
	fn refusals_append_and_a_missing_receipt_is_made_not_swallowed() {
		let t = tmp_dir("append");
		let at = t.path().join("deeper").join("receipt.txt");
		append(&at, &[refused_blob("big.mkv", "aa", "too big")]).unwrap();
		assert_eq!(
			fs::read_to_string(&at).unwrap(),
			"refused\tbig.mkv\taa\ttoo big\n"
		);
		append(&at, &[refused_blob("other.mkv", "bb", "too big")]).unwrap();
		assert_eq!(fs::read_to_string(&at).unwrap().lines().count(), 2);
		// Nothing to say, nothing written
		append(&at, &[]).unwrap();
		assert_eq!(fs::read_to_string(&at).unwrap().lines().count(), 2);
	}

	/// The watcher's rolling lines: `refused=` only when there is something
	/// to confess, and a folder whose name holds a tab can't forge a line.
	#[test]
	fn the_rolling_lines_keep_their_shape() {
		let root = Path::new("/home/anna/Inbox");
		let clean = synced("2026-09-09 11:42:33", root, 2, 2, 0, 0, "ingest_x");
		assert_eq!(
			clean,
			"sync\t2026-09-09 11:42:33\t/home/anna/Inbox\tchanged=2\tsent=2\tdeleted=0\trun=ingest_x"
		);
		let held = synced("2026-09-09 11:42:33", root, 2, 1, 0, 1, "ingest_x");
		assert!(
			held.contains("\tdeleted=0\trefused=1\trun=ingest_x"),
			"{held}"
		);
		assert_eq!(
			deleted_pass("s", root, "gone.txt"),
			"deleted\ts\t/home/anna/Inbox\tgone.txt"
		);
		assert_eq!(
			refused_pass("s", root, "big.mkv", "too big"),
			"refused\ts\t/home/anna/Inbox\tbig.mkv\ttoo big"
		);
		let forged = refused_pass("s", Path::new("/tmp/a\tb"), "x", "y");
		assert_eq!(forged.split('\t').count(), 5, "{forged}");
	}
}
