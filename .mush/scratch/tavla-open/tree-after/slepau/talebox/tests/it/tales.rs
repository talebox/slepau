//! The tales' copies, pinned to the note shape they are.
//!
//! Every `.md` in `docs/tales/` is a copy of a note on the mount, and the
//! writers' guide says what that means (`docs/tales/README.md`, §The arc):
//! line 1 is the tale's title and the whole of what a reader reads, and the
//! block at the end is the note's machine header — its own id, and its parent,
//! tale zero — not part of the tale. A copy that is not the canonical note is
//! a copy that reads differently here than it does on the mount, so this is
//! the freshness check behind that sentence: the directory is read, and every
//! note in it is held to `docs/notes.md`'s shape — `build(extract(v))` is the
//! file's own bytes, the parent is tale zero (and tale zero is parentless),
//! and every `id:` is unique and the one the guide's table gives.
//!
//! None of this touches the writers' prose. `build` writes line 1 and the
//! block and copies the body byte for byte, which is exactly why a rewrite is
//! safe and why a red test here is a machine line to fix, not a story.

use std::{collections::BTreeMap, fs};

use common::note::{build, extract};

use crate::audit::{read, repo};

/// The files in `docs/tales/` that are not notes: the guide's own pages, kept
/// beside the corpus.
const NOT_NOTES: [&str; 3] = ["README.md", "CHANGELOG.md", "OPEN.md"];

/// The draft the guide names and does not table (§The arc: "a draft with no
/// door in the arc yet"). It is a note nobody has given an id — and no test
/// invents one.
const THE_DRAFT: &str = "the_librarian.md";

/// Every `docs/tales/*.md` note: file name → its bytes, in file order.
fn tales() -> BTreeMap<String, String> {
	let mut out = BTreeMap::new();
	let dir = repo("docs/tales");
	for entry in fs::read_dir(&dir)
		.unwrap_or_else(|err| panic!("docs/tales should be readable: {err}"))
		.flatten()
	{
		let name = entry.file_name().to_string_lossy().into_owned();
		if !name.ends_with(".md") || NOT_NOTES.contains(&name.as_str()) {
			continue;
		}
		let text = fs::read_to_string(entry.path())
			.unwrap_or_else(|err| panic!("docs/tales/{name} should be readable: {err}"));
		out.insert(name, text);
	}
	out
}

/// The guide's table, as `(tale number, file, id)` — the rows under §The arc,
/// `| 9 🚪 | [The spine](chunk/hagas_parum) | \`the_spine.md\` | … |`. This is
/// where a note's id comes from: an id written anywhere else is a note no door
/// in the arc reaches.
fn the_guide() -> Vec<(u32, String, String)> {
	let mut rows = Vec::new();
	for line in read("docs/tales/README.md").lines() {
		let cells = line.split('|').map(str::trim).collect::<Vec<_>>();
		if cells.len() < 5 {
			continue;
		}
		let Some(number) = cells[1]
			.split_whitespace()
			.next()
			.and_then(|n| n.parse::<u32>().ok())
		else {
			continue;
		};
		let Some((_, rest)) = cells[2].split_once("](chunk/") else {
			continue;
		};
		let Some(id) = rest.strip_suffix(')') else {
			continue;
		};
		let file = cells[3].trim_matches('`');
		if id.is_empty() || !file.ends_with(".md") {
			continue;
		}
		rows.push((number, file.to_string(), id.to_string()));
	}
	rows
}

/// Tale zero, from the guide's own first row: the file, and the id every other
/// tale names as its parent.
fn tale_zero() -> (String, String) {
	the_guide()
		.into_iter()
		.find(|(number, _, _)| *number == 0)
		.map(|(_, file, id)| (file, id))
		.expect("the guide's table numbers tale zero")
}

/// The first line the file and its canonical bytes disagree on — a line number
/// and both texts, so the machine half can be fixed without re-reading a tale.
fn first_difference(on_disk: &str, canonical: &str) -> String {
	for (at, (got, want)) in on_disk.lines().zip(canonical.lines()).enumerate() {
		if got != want {
			return format!("line {}: `{got}` should be `{want}`", at + 1);
		}
	}
	format!(
		"the file has {} lines, canonical has {}",
		on_disk.lines().count(),
		canonical.lines().count()
	)
}

/// **Every tale parses, and the bytes on disk are canonical.**
#[test]
fn every_tale_is_a_canonical_note() {
	for (file, text) in tales() {
		let Some(note) = extract(&text) else {
			panic!("docs/tales/{file}: line 1 should be `# ` and a title");
		};
		let canonical = build(&note);
		if canonical != text {
			panic!(
				"docs/tales/{file} is not canonical — `build(extract(v))` differs: {}",
				first_difference(&text, &canonical)
			);
		}
	}
}

/// **No tale's title still names its parent** — line 1 is the whole of what a
/// reader reads, and the arrow grammar is retired (`docs/notes.md`).
#[test]
fn no_title_still_ends_in_the_arrow() {
	let (_, zero_id) = tale_zero();
	let arrow = format!(" -> {zero_id}");
	for (file, text) in tales() {
		let title = extract(&text).expect("every tale parses (see above)").title;
		assert!(
			!title.ends_with(&arrow),
			"docs/tales/{file}: line 1 still says `{title}` — the parent belongs in the block"
		);
	}
}

/// **Every tale is tale zero's child**, and tale zero itself is parentless.
#[test]
fn every_tale_is_a_child_of_tale_zero() {
	let (zero_file, zero_id) = tale_zero();
	for (file, text) in tales() {
		let note = extract(&text).expect("every tale parses (see above)");
		if file == zero_file {
			assert!(
				note.parents.is_empty(),
				"tale zero (`{file}`) is parentless — it is the parent of every other tale"
			);
		} else {
			assert_eq!(
				note.parents,
				vec![zero_id.clone()],
				"docs/tales/{file} should name tale zero (`{zero_id}`) as its only parent"
			);
		}
	}
}

/// **Every id is the guide's, and no two notes claim the same one.**
#[test]
fn every_id_is_the_guides_and_no_two_agree() {
	let tales = tales();
	let guide = the_guide();
	let mut claimed: BTreeMap<String, String> = BTreeMap::new();
	for (number, file, id) in &guide {
		let Some(text) = tales.get(file) else {
			panic!(
				"the guide's table rows tale {number} at `docs/tales/{file}`, which is not there"
			);
		};
		let note = extract(text).expect("every tale parses (see above)");
		assert_eq!(
			note.id.as_deref(),
			Some(id.as_str()),
			"docs/tales/{file} should claim the id its table row gives it"
		);
		if let Some(other) = claimed.insert(id.clone(), file.clone()) {
			panic!("`{id}` names two notes: {other} and {file}");
		}
	}
	// Everything in the directory the table doesn't row: the draft, and nothing
	// else. An id no row gives is a note no door in the arc reaches.
	for file in tales.keys() {
		if guide.iter().any(|(_, rowed, _)| rowed == file) {
			continue;
		}
		assert_eq!(
			file, THE_DRAFT,
			"`docs/tales/{file}` is neither a table row nor the draft"
		);
		assert_eq!(
			extract(&tales[file]).expect("every tale parses").id,
			None,
			"the draft carries no id: nobody has given it one, and this test invents none"
		);
	}
}
