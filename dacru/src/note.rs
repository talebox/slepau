//! A note's text: line 1 is the title, the props block is the tail
//! (`docs/notes.md`, format v2 — the design of record).
//!
//! ```text
//! # Trip                    <- line 1: `# ` + one non-empty line. Nothing
//!                              else, ever — `->`, `=` and brackets in it
//!                              are ordinary prose
//!
//! Pack socks                <- the body, byte for byte
//!
//! id: tikat_furim           <- the props block: the trailing run of
//! parents: losab_barub         `key: value` lines, counting only when the
//! album: v1                    line above it is blank
//! ```
//!
//! This is the server's own implementation (`common/src/note.rs`) written a
//! second time, deliberately: dacru does not link `common` (it is a FUSE
//! client; `common` would drag axum, redb and reqwest in for a pattern), and
//! `standardize` below is the same twin for the same reason. The *grammar*
//! can't drift — both crates bake `config/regex.toml` with their own
//! `build.rs` — and the *region logic* is pinned by the corpus both suites
//! assert: `config/note_vectors.json`, curated cases and operation vectors,
//! in exact bytes. When the twins drift it says so by name.
//!
//! Two rules carry the format, and both live in [`layout`]: the block counts
//! only when a blank line sets it off (so a body ending in `deadline: friday`
//! stays prose), and `title`/`ref` are derived from line 1, never from text
//! ([`DERIVED`]). Every writer but [`build`] is a *splice*: what it does not
//! own it copies, so a held FUSE buffer's body is never reflowed and a block
//! line never moves unless an edit owned it.

use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

/// The block's reserved keys — `id`, `parents`, `conflict_of`, and the access
/// line under either spelling. They are ordinary `key: value` lines, and this
/// is what they mean: [`Note`] carries each one typed.
pub const RESERVED: [&str; 5] = ["id", "parents", "conflict_of", "share", "access"];

/// Computed from line 1, never from the block: a typed `title:` or `ref:`
/// line is the human's text, and [`Note::prop`] has no answer for it.
pub const DERIVED: [&str; 2] = ["title", "ref"];

/// The baked patterns, compiled once: `config/regex.toml`'s own rows,
/// through `build.rs` — the same table `common::utils` reads, so what parses
/// here parses there, by construction.
struct Grammar {
	/// `# ` plus one non-empty line, and nothing else
	title: Regex,
	/// One block line: `key: value`, lowercase keys
	prop: Regex,
	/// A whole id and nothing else — the shared pattern is a fragment (chunk
	/// splices it into bigger shapes), so the anchors live here
	proquint: Regex,
	/// The key half of a block line, alone: what a caller may write
	key: Regex,
}

fn grammar() -> &'static Grammar {
	static G: OnceLock<Grammar> = OnceLock::new();
	G.get_or_init(|| Grammar {
		title: Regex::new(env!("REGEX_TITLE")).unwrap(),
		prop: Regex::new(&format!("(?m){}", env!("REGEX_PROPERTY"))).unwrap(),
		proquint: Regex::new(&format!("^(?:{})$", env!("REGEX_PROQUINT"))).unwrap(),
		key: Regex::new("^[a-z0-9_]+$").unwrap(),
	})
}

/// Whether `id` is a whole proquint — the shape a record id has, and the
/// test [`Note::id`] has to pass before anything is believed of it.
pub fn is_proquint(id: &str) -> bool { grammar().proquint.is_match(id) }

/// One note, as its text says it is — the fields the views read, so nobody
/// has to re-parse a value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
	/// Line 1's text, trimmed. The mount's filename is `standardize` of
	/// this, and a value with no title is no note ([`extract`] answers
	/// `None`).
	pub title: String,
	/// Bytes between line 1 and the block: what the human wrote, untouched —
	/// the one blank line after the title belongs to the separator, not here.
	pub body: String,
	/// `id:` — the note's claim to be itself, as written. Never validated
	/// here: believing a claim is the door's business, not a reader's.
	pub id: Option<String>,
	/// `parents:` in text order, the same split the arrow used
	pub parents: Vec<String>,
	/// `conflict_of:`
	pub conflict_of: Option<String>,
	/// The access line's value, one entry per `share:`/`access:` line
	pub access: Vec<String>,
	/// Every other block line, in canonical order — by key and stable, the
	/// same order and shape [`build`] writes. The *value's* own text order is
	/// the editor's business, and the splices here keep it; a note that has
	/// been through a reader does not carry it.
	pub props: Vec<(String, String)>,
}

impl Note {
	/// The first ordinary prop line with this key. A derived key has no
	/// answer: the heading is the title, and a `title:` line is prose that
	/// happens to look like a prop. (It is still in [`Note::props`] — those
	/// are the human's bytes.)
	pub fn prop(&self, key: &str) -> Option<&str> {
		if DERIVED.contains(&key) {
			return None;
		}
		self
			.props
			.iter()
			.find(|(k, _)| k == key)
			.map(|(_, v)| v.as_str())
	}
}

/// Reads a value: line 1 for the title, the tail for the block.
///
/// `None` when line 1 is not `# ` plus a non-empty line. That is the birth
/// gate (`docs/dacru.md`: no parsed title, no note) — a draft stays a draft
/// however many prop-shaped lines it ends in.
pub fn extract(value: &str) -> Option<Note> {
	let layout = layout(value)?;
	let mut id = None;
	let mut parents = None;
	let mut conflict_of = None;
	let mut access = Vec::new();
	let mut props = Vec::new();
	for prop in layout.block.iter().flat_map(|block| &block.lines) {
		match prop.key.as_str() {
			// A repeated reserved key: the first line is the one that
			// counts; the later ones are text this reader does not believe.
			"id" if id.is_none() => id = Some(prop.value.clone()),
			"parents" if parents.is_none() => parents = Some(list(&prop.value)),
			"conflict_of" if conflict_of.is_none() => conflict_of = Some(prop.value.clone()),
			"share" | "access" => access.push(prop.value.clone()),
			"id" | "parents" | "conflict_of" => {},
			_ => props.push((prop.key.clone(), prop.value.clone())),
		}
	}
	// Canonical order, stable, so duplicates keep their text order: this is
	// the shape `build` writes, which is what makes the round trip total.
	props.sort_by(|a, b| a.0.cmp(&b.0));
	Some(Note {
		title: layout.title,
		body: value[layout.body].to_string(),
		id,
		parents: parents.unwrap_or_default(),
		conflict_of,
		access,
		props,
	})
}

/// Canonical bytes: `# Title\n\n<body>\n\n<block lines>\n`, one blank line
/// before the block and one trailing newline. The body is written as it
/// stands, and a note with no props ends at it.
///
/// When a block follows, one blank line always separates it from the body —
/// even from a body that ends in blank lines of its own. A reader takes
/// exactly one blank line as the separator, so a writer owes it exactly one,
/// and that is what makes the round trip total. A body whose last line has no
/// terminator gets one: a block that does not re-parse is not a block.
///
/// The one place the title's blank line is *not* written is a body that opens
/// with a prop-shaped line: there, the blank line is exactly what would make
/// a reader take the human's first line for metadata.
pub fn build(note: &Note) -> String {
	let mut out = String::with_capacity(note.body.len() + 64);
	out.push_str("# ");
	out.push_str(title_line(&note.title));
	out.push('\n');
	let block = block_text(note);
	if note.body.is_empty() && block.is_empty() {
		return out; // no body, no props: the note is line 1
	}
	if !opens_like_a_block(&note.body) {
		out.push('\n');
	}
	out.push_str(&note.body);
	if !block.is_empty() {
		if !note.body.is_empty() {
			if !out.ends_with('\n') {
				out.push('\n'); // the last body line, terminated
			}
			out.push('\n'); // …and the blank line that sets the block off
		}
		out.push_str(&block);
	}
	out
}

/// A rename: line 1 becomes `# <title>`, trimmed and cut at its first line
/// feed. Everything after it — body, block — is copied byte for byte.
///
/// `None` when the value is no note, or when the title is empty once
/// trimmed: there is no `# ` with nothing after it in this format.
pub fn set_title(value: &str, title: &str) -> Option<String> {
	let layout = layout(value)?;
	let title = title_line(title);
	if title.is_empty() {
		return None;
	}
	Some(splice(value, 0..layout.line1_end, &format!("# {title}\n")))
}

/// Writes the body — everything between line 1 and the block — and copies
/// the rest byte for byte: line 1, and every block line, in the order and
/// spacing it stands in. A body edit never comes near [`build`], so a header
/// no editor touched never moves under the human.
///
/// What the body's writer owns is the frame [`build`] puts around a body: the
/// blank line after the title (never written for a body that opens with a
/// block line — there, that blank line is exactly what would turn the human's
/// first line into metadata), the body as it stands, and, when a block
/// follows, its last line terminated and one blank line setting the block
/// off. So an empty body leaves the block its one blank line, and a body
/// handed over without a terminator gets one: a block that does not re-parse
/// is not a block.
///
/// `None` when the value is no note: there is no body region to replace.
pub fn set_body(value: &str, body: &str) -> Option<String> {
	let layout = layout(value)?;
	Some(write_body(value, &layout, body))
}

/// Sets the `parents:` line exactly: the list, in the order given, comma and
/// space apart. An empty list drops the line — a note is parentless until
/// one says otherwise — and the block goes with it when it was the last one.
///
/// No id is checked here: this is the door for a caller that already has a
/// list. [`add_parent`] takes one id, and does check it.
pub fn set_parents(value: &str, parents: &[String]) -> Option<String> {
	let layout = layout(value)?;
	if parents.is_empty() {
		return Some(remove_key(value, &layout, "parents"));
	}
	Some(write_key(value, &layout, "parents", &parents.join(", ")))
}

/// Adds one parent edge, keeping the ones already named and their order. An
/// `id` that is not a proquint is refused (`None`): the format says parents
/// are ids, and this is the door a *name* could arrive at.
///
/// A parent that is already there is a byte no-op.
pub fn add_parent(value: &str, id: &str) -> Option<String> {
	let note = extract(value)?;
	if !is_proquint(id) {
		return None;
	}
	if note.parents.iter().any(|parent| parent == id) {
		return Some(value.to_string());
	}
	let mut parents = note.parents;
	parents.push(id.to_string());
	set_parents(value, &parents)
}

/// Drops one parent edge; the others keep their text order. Dropping the
/// absent is a byte no-op, and dropping the last one takes the line with it.
pub fn drop_parent(value: &str, id: &str) -> Option<String> {
	let note = extract(value)?;
	if !is_proquint(id) {
		return None;
	}
	if !note.parents.iter().any(|parent| parent == id) {
		return Some(value.to_string());
	}
	let parents = note
		.parents
		.into_iter()
		.filter(|parent| parent != id)
		.collect::<Vec<_>>();
	set_parents(value, &parents)
}

/// Writes one block line. A line with that key is rewritten where it stands;
/// a new key lands at the end of the block, or makes a block of its own —
/// never in the middle of somebody's prose, and never reordered around an
/// edit (`build` is where canonical order happens).
///
/// The reserved keys go through this door as themselves: `set_prop(v, "id",
/// …)` writes the claim, `"share"` the access line, `"parents"` the comma
/// list [`set_parents`] builds. So nobody hand-splices structure into text.
///
/// `None` when the value is no note, when the key is not one a block line
/// can hold (lowercase, digits, underscores), when it is derived (`title`,
/// `ref`: text never shadows line 1), or when the value carries a line feed
/// — a prop value is a line.
pub fn set_prop(value: &str, key: &str, val: &str) -> Option<String> {
	let layout = layout(value)?;
	if !writable(key) || val.contains('\n') {
		return None;
	}
	Some(write_key(value, &layout, key, val))
}

/// Drops every block line with this key — `remove_prop(v, "share")` for the
/// access line, `remove_prop(v, "id")` for the claim. Absent is a byte no-op,
/// and the last line out takes the block and its blank line with it.
pub fn remove_prop(value: &str, key: &str) -> Option<String> {
	let layout = layout(value)?;
	if !writable(key) {
		return None;
	}
	Some(remove_key(value, &layout, key))
}

/// A filename → title inference, at birth only: underscores → spaces, runs
/// collapsed, sentence case. `hello_4` → `Hello 4`.
pub fn seed(stem: &str) -> String {
	let words: Vec<&str> = stem
		.split(['_', ' ', '-'])
		.filter(|w| !w.is_empty())
		.collect();
	let joined = words.join(" ");
	let mut chars = joined.chars();
	match chars.next() {
		Some(first) => first.to_uppercase().chain(chars).collect(),
		None => String::new(),
	}
}

/// The seeded birth value for a `touch`ed file: line 1 from the name, plus
/// the parent the directory implies in the block. Empty when the name seeds
/// no title the format takes (then the file simply stays a draft).
pub fn seed_value(stem: &str, parent: Option<&str>) -> String {
	let title = seed(stem);
	if title.is_empty() {
		return String::new();
	}
	let value = format!("# {title}\n");
	// Only an id the format can name rides: an unnameable parent leaves the
	// draft parentless, exactly as a birth under one does
	let value = parent
		.and_then(|id| add_parent(&value, id))
		.unwrap_or(value);
	// Only a seed that chunk will actually accept is worth writing
	if extract(&value).is_none() {
		return String::new();
	}
	value
}

/// `common::utils::standardize`'s twin — pinned to it by a test below,
/// because the filename *is* the ref and two vocabularies would be a bug.
pub fn standardize(v: &str) -> String {
	use unicode_normalization::UnicodeNormalization;
	let mut out = String::with_capacity(v.len());
	for c in v.trim().nfc().flat_map(char::to_lowercase) {
		match c {
			'-' | ' ' | '_' => {
				if !out.ends_with('_') {
					out.push('_');
				}
			},
			c if c.is_alphanumeric() => out.push(c),
			_ => {},
		}
	}
	out
}

/// One line of the value, by byte range: `text` is `value[start..next]` with a
/// trailing `\r` taken off (so a CRLF value reads like an LF one), and `next`
/// is where the following line begins — past its `\n`, or the line's own end
/// for a last line with no terminator. A value ending in a newline has no
/// empty last line.
struct Line {
	start: usize,
	next: usize,
	text: String,
}

/// Where each region of a value lives, in bytes.
struct Layout {
	title: String,
	/// One past line 1 — its `\n` when it has one, else the end of the value
	line1_end: usize,
	/// The body's bytes: between the title's blank line and the block's
	body: std::ops::Range<usize>,
	block: Option<Block>,
}

/// The props block: its lines, and the blank line that sets it off.
struct Block {
	/// Where that blank line starts — what a splice takes out when the last
	/// block line goes, since a note with no props ends at its body
	sep: usize,
	lines: Vec<Prop>,
}

/// One block line, as text and as bytes.
struct Prop {
	key: String,
	value: String,
	/// The whole line, terminator included: what a splice replaces or drops
	line: std::ops::Range<usize>,
}

/// Reads a value's regions. `None` when line 1 does not parse.
fn layout(value: &str) -> Option<Layout> {
	let caps = grammar().title.captures(value)?;
	let title = caps.get(1)?.as_str().trim();
	if title.is_empty() {
		return None; // `#   ` is a heading, not a title
	}
	let line1_end = caps.get(0).map_or(0, |m| m.end());
	let lines = lines(value);

	// The block scan, from the end: back over prop lines…
	let mut first = lines.len();
	while first > 1 && prop(&lines[first - 1].text).is_some() {
		first -= 1;
	}
	// …then the blank line above them, which is what makes them a block and
	// not the tail of somebody's prose. Line 1 is never blank, so a value
	// that is nothing but prop lines has no block either.
	let block = (first < lines.len() && lines[first - 1].text.is_empty()).then(|| Block {
		sep: lines[first - 1].start,
		lines: lines[first..]
			.iter()
			.map(|line| {
				let (key, value) = prop(&line.text).expect("scanned as a prop line");
				Prop {
					key: key.to_string(),
					value: value.to_string(),
					line: line.start..line.next,
				}
			})
			.collect(),
	});

	// The blank line after the title is the separator, so the body starts
	// past it; a body with no block runs to the end of the value.
	let body_start = match lines.get(1) {
		Some(line) if line.text.is_empty() => line.next,
		_ => line1_end,
	};
	let body_end = match &block {
		Some(block) => block.sep.max(body_start),
		None => value.len(),
	};
	Some(Layout {
		title: title.to_string(),
		line1_end,
		body: body_start..body_end,
		block,
	})
}

fn lines(value: &str) -> Vec<Line> {
	let bytes = value.as_bytes();
	let mut out = Vec::new();
	let mut start = 0;
	for at in 0..bytes.len() {
		if bytes[at] == b'\n' {
			out.push(line(value, start, at, at + 1));
			start = at + 1;
		}
	}
	if start < bytes.len() {
		out.push(line(value, start, bytes.len(), bytes.len()));
	}
	out
}

fn line(value: &str, start: usize, end: usize, next: usize) -> Line {
	Line {
		start,
		next,
		text: value[start..end].trim_end_matches('\r').to_string(),
	}
}

/// The `key: value` shape of a block line.
fn prop(text: &str) -> Option<(&str, &str)> {
	let caps = grammar().prop.captures(text)?;
	Some((caps.get(1)?.as_str(), caps.get(2)?.as_str()))
}

/// `a, b` → `["a", "b"]`: the same split the arrow used — commas, trimmed,
/// empties dropped. Entries are taken as written; this is a reader.
fn list(value: &str) -> Vec<String> {
	value
		.split(',')
		.map(str::trim)
		.filter(|entry| !entry.is_empty())
		.map(String::from)
		.collect()
}

/// Whether a body opens with a block line — the one shape that must not have
/// the title's blank line above it, or a reader would take it for props.
fn opens_like_a_block(body: &str) -> bool {
	let first = body.split('\n').next().unwrap_or_default();
	prop(first.trim_end_matches('\r')).is_some()
}

/// A title, from whatever a caller handed over: cut at the first line feed,
/// then trimmed. Only the line feed ends a line here — a bare `\r` is a byte
/// like any other, and `build` and `set_title` have to agree about that or a
/// title could carry a newline into the header.
fn title_line(title: &str) -> &str {
	let cut = title.find('\n').map_or(title, |at| &title[..at]);
	cut.trim()
}

/// Whether a caller may write this key: a block line's shape, and not a
/// derived one. The reserved keys are writable — each lands in its own field.
fn writable(key: &str) -> bool { !DERIVED.contains(&key) && grammar().key.is_match(key) }

/// Replaces `value[range]` with `text`. The one byte edit every writer here
/// makes: what a splice does not own, it copies.
fn splice(value: &str, range: std::ops::Range<usize>, text: &str) -> String {
	let mut out = String::with_capacity(value.len() + text.len());
	out.push_str(&value[..range.start]);
	out.push_str(text);
	out.push_str(&value[range.end..]);
	out
}

/// Writes `key: value` into the block: in place when the key is already
/// there, at the end of the block when it is not. Nothing else moves — which
/// is why this is a splice and not a rebuild.
fn write_key(value: &str, layout: &Layout, key: &str, val: &str) -> String {
	let line = format!("{key}: {val}\n");
	let seen = layout
		.block
		.as_ref()
		.and_then(|block| block.lines.iter().find(|prop| prop.key == key));
	if let Some(seen) = seen {
		return splice(value, seen.line.clone(), &line);
	}
	let mut add = String::new();
	if !value.ends_with('\n') {
		add.push('\n');
	}
	// A block already ends at the value's end, so the line goes straight
	// after it: a blank line *inside* a block would end the block, turning
	// every line before it into prose.
	if layout.block.is_none() && !value.ends_with("\n\n") {
		add.push('\n');
	}
	add.push_str(&line);
	splice(value, value.len()..value.len(), &add)
}

/// Replaces the body region — the bytes from the end of line 1 to the block's
/// first line, or to the end of the value when there is no block — with the
/// frame and body [`build`] would write there. That is what makes a body
/// splice total: the body lands as the caller wrote it, a block is never left
/// without its blank line, and the bytes outside the region are copied.
fn write_body(value: &str, layout: &Layout, body: &str) -> String {
	let end = match &layout.block {
		Some(block) => block.lines[0].line.start,
		None => value.len(),
	};
	let mut text = String::with_capacity(body.len() + 2);
	// Line 1 cut off by EOF still gets its terminator, and this is the byte
	// right after it
	if !value[..layout.line1_end].ends_with('\n') {
		text.push('\n');
	}
	if !body.is_empty() || layout.block.is_some() {
		if !opens_like_a_block(body) {
			text.push('\n'); // the blank line between line 1 and the body
		}
		text.push_str(body);
		if layout.block.is_some() && !body.is_empty() {
			if !text.ends_with('\n') {
				text.push('\n'); // the last body line, terminated
			}
			text.push('\n'); // …and the blank line that sets the block off
		}
	}
	splice(value, layout.line1_end..end, &text)
}

/// Drops every line with this key, by copying what is left. The last one out
/// takes the block with it — and the blank line that set it off, since a note
/// with no props ends at its body.
fn remove_key(value: &str, layout: &Layout, key: &str) -> String {
	let Some(block) = &layout.block else {
		return value.to_string(); // no block, nothing to remove
	};
	let gone = block
		.lines
		.iter()
		.filter(|prop| prop.key == key)
		.collect::<Vec<_>>();
	if gone.is_empty() {
		return value.to_string();
	}
	if gone.len() == block.lines.len() {
		return splice(value, block.sep..value.len(), "");
	}
	let mut out = String::with_capacity(value.len());
	let mut at = 0;
	for prop in gone {
		out.push_str(&value[at..prop.line.start]);
		at = prop.line.end;
	}
	out.push_str(&value[at..]);
	out
}

/// The block's lines, in canonical order: `id`, `parents`, `conflict_of`,
/// then the ordinary props by key, then the access line — the shape
/// `docs/notes.md` writes out. The sort is stable, so two `x:` lines keep
/// their text order, and it is by *key* only: a value is never re-sorted.
fn block_text(note: &Note) -> String {
	let mut lines = Vec::new();
	if let Some(id) = &note.id {
		lines.push(("id".to_string(), id.clone()));
	}
	if !note.parents.is_empty() {
		lines.push(("parents".to_string(), note.parents.join(", ")));
	}
	if let Some(of) = &note.conflict_of {
		lines.push(("conflict_of".to_string(), of.clone()));
	}
	let mut props = note.props.iter().collect::<Vec<_>>();
	props.sort_by(|a, b| a.0.cmp(&b.0));
	lines.extend(props.into_iter().cloned());
	lines.extend(
		note
			.access
			.iter()
			.map(|value| ("share".to_string(), value.clone())),
	);

	let mut out = String::new();
	for (key, value) in lines {
		out.push_str(&key);
		out.push_str(": ");
		out.push_str(&value);
		out.push('\n');
	}
	out
}

#[cfg(test)]
mod tests {
	use std::collections::HashSet;

	use super::*;

	/// The corpus, baked in at compile time: a vector edited is a rebuild, and
	/// no run can pass against a file that is not in the tree. `common::note`
	/// asserts this same file — that is the whole contract between the twins.
	const CORPUS: &str = include_str!("../../config/note_vectors.json");

	#[derive(Deserialize)]
	struct Corpus {
		format: String,
		cases: Vec<Case>,
		ops: Vec<Op>,
	}

	/// A curated value and what it extracts to — `note` is `null` for a value
	/// that is no note, and `canonical` says whether `build` gives the value
	/// back byte for byte. (`why` in the corpus is for a human; the struct
	/// ignores it, so the twins may keep adding to it.)
	#[derive(Deserialize)]
	struct Case {
		name: String,
		value: String,
		canonical: bool,
		note: Option<Note>,
	}

	/// One splice in exact bytes: `expect` is what `op(value, args)` answers,
	/// and `null` is a refusal.
	#[derive(Deserialize)]
	struct Op {
		name: String,
		value: String,
		op: String,
		#[serde(default)]
		args: Vec<String>,
		expect: Option<String>,
	}

	fn corpus() -> Corpus {
		let corpus: Corpus =
			serde_json::from_str(CORPUS).expect("the corpus is the schema it says");
		assert_eq!(corpus.format, "note/v2", "corpus format");
		corpus
	}

	fn arg<'a>(op: &'a Op, at: usize) -> &'a str {
		op.args
			.get(at)
			.unwrap_or_else(|| panic!("{}: no argument {at}", op.name))
	}

	/// The corpus's own operation, run against **this** implementation: one
	/// arm per name. A name with no arm fails here — a vector the twins would
	/// otherwise silently skip.
	fn apply(op: &Op) -> Option<String> {
		match op.op.as_str() {
			// Canonical bytes for the note the value carries
			"build" => extract(&op.value).map(|note| build(&note)),
			"set_title" => set_title(&op.value, arg(op, 0)),
			"set_body" => set_body(&op.value, arg(op, 0)),
			"set_parents" => set_parents(&op.value, &op.args),
			"add_parent" => add_parent(&op.value, arg(op, 0)),
			"drop_parent" => drop_parent(&op.value, arg(op, 0)),
			"set_prop" => set_prop(&op.value, arg(op, 0), arg(op, 1)),
			"remove_prop" => remove_prop(&op.value, arg(op, 0)),
			other => panic!("{}: no such op `{other}`", op.name),
		}
	}

	/// The same operation through the server's implementation — the twin
	/// this module exists to match.
	fn server(op: &Op) -> Option<String> {
		use common::note as server;
		match op.op.as_str() {
			"build" => server::extract(&op.value).map(|note| server::build(&note)),
			"set_title" => server::set_title(&op.value, arg(op, 0)),
			"set_body" => server::set_body(&op.value, arg(op, 0)),
			"set_parents" => server::set_parents(&op.value, &op.args),
			"add_parent" => server::add_parent(&op.value, arg(op, 0)),
			"drop_parent" => server::drop_parent(&op.value, arg(op, 0)),
			"set_prop" => server::set_prop(&op.value, arg(op, 0), arg(op, 1)),
			"remove_prop" => server::remove_prop(&op.value, arg(op, 0)),
			other => panic!("{}: no such op `{other}`", op.name),
		}
	}

	/// Whether the two readers found the same note. The structs are twins
	/// field for field, so their JSON is the honest comparison — a field
	/// added on one side and not the other is a diff here.
	fn same(ours: Option<&Note>, theirs: Option<&common::note::Note>) -> bool {
		match (ours, theirs) {
			(None, None) => true,
			(Some(ours), Some(theirs)) => {
				serde_json::to_value(ours).ok() == serde_json::to_value(theirs).ok()
			},
			_ => false,
		}
	}

	fn named(names: impl Iterator<Item = String>, what: &str) {
		let mut seen = HashSet::new();
		for name in names {
			assert!(seen.insert(name.clone()), "two {what} named {name}");
		}
	}

	#[test]
	fn the_corpus_extracts_exactly() {
		let corpus = corpus();
		assert!(
			corpus.cases.len() >= 30,
			"only {} cases",
			corpus.cases.len()
		);
		named(corpus.cases.iter().map(|case| case.name.clone()), "cases");
		for case in &corpus.cases {
			let ours = extract(&case.value);
			assert_eq!(ours, case.note, "case {}", case.name);
			assert!(
				same(ours.as_ref(), common::note::extract(&case.value).as_ref()),
				"case {}: the twins drifted",
				case.name
			);
		}
	}

	#[test]
	fn build_emits_canonical_bytes() {
		for case in corpus().cases {
			let Some(note) = extract(&case.value) else {
				assert!(
					!case.canonical,
					"{}: a draft has no canonical bytes",
					case.name
				);
				continue;
			};
			let built = build(&note);
			assert_eq!(
				built == case.value,
				case.canonical,
				"case {}:\n  value {:?}\n  built {:?}",
				case.name,
				case.value,
				built
			);
		}
	}

	#[test]
	fn the_corpus_ops_land() {
		let corpus = corpus();
		assert!(corpus.ops.len() >= 35, "only {} ops", corpus.ops.len());
		named(corpus.ops.iter().map(|op| op.name.clone()), "ops");
		for op in &corpus.ops {
			assert_eq!(apply(op), op.expect, "op {}", op.name);
			assert_eq!(apply(op), server(op), "op {}: the twins drifted", op.name);
		}
	}

	/// The two properties the spec states, over every vector:
	/// `extract(build(n)) == n`, and `build` idempotent on what it emits.
	#[test]
	fn every_vector_round_trips() {
		for case in corpus().cases {
			let Some(note) = extract(&case.value) else {
				continue; // a draft: nothing to round-trip
			};
			let built = build(&note);
			assert_eq!(
				extract(&built),
				Some(note),
				"case {}: build → extract",
				case.name
			);
			assert_eq!(
				build(&extract(&built).unwrap()),
				built,
				"case {}: idempotent",
				case.name
			);
		}
	}

	/// A splice keeps what it did not come for: the body is byte-identical
	/// after every op (`build` excepted — canonicalizing is its whole job — and
	/// `set_body`, whose one thing is the body).
	#[test]
	fn a_splice_keeps_the_body() {
		for op in corpus().ops {
			if matches!(op.op.as_str(), "build" | "set_body") {
				continue;
			}
			let Some(before) = extract(&op.value) else {
				continue;
			};
			let Some(after) = apply(&op).as_deref().and_then(extract) else {
				continue;
			};
			assert_eq!(after.body, before.body, "op {}", op.name);
		}
	}

	/// A body handed to [`set_body`] as a reader gets it back: the text as it
	/// stands, with its last line terminated when a block follows. A body in a
	/// note with a block is a run of terminated lines — the blank line after it
	/// *is* that terminator — and a block that does not re-parse is not a block.
	fn read_back(body: &str, block: bool) -> String {
		if !block || body.is_empty() || body.ends_with('\n') {
			return body.to_string();
		}
		format!("{body}\n")
	}

	/// The body's own writer: what it comes for is the body, and nothing else
	/// moves — every field a reader gets back is the field the value carried,
	/// with the body the caller asked for. (`build` cannot promise that: it is
	/// free to re-order the block, which is the whole reason this door exists.)
	#[test]
	fn set_body_writes_the_body_and_leaves_the_rest() {
		for op in corpus().ops.iter().filter(|op| op.op == "set_body") {
			let Some(before) = extract(&op.value) else {
				assert_eq!(
					apply(op),
					None,
					"op {}: a draft has no body region",
					op.name
				);
				continue;
			};
			let after = apply(op)
				.and_then(|value| extract(&value))
				.unwrap_or_else(|| panic!("{}: no note came back", op.name));
			let block = layout(&op.value).is_some_and(|layout| layout.block.is_some());
			let mut want = before;
			want.body = read_back(arg(op, 0), block);
			assert_eq!(after, want, "op {}", op.name);
		}
	}

	#[test]
	fn extract_reads_what_chunk_reads() {
		let value =
			"# Trip\n\nPack socks\n\nid: tikat_furim\nparents: losab_barub, fasib_gonad\n";
		let note = extract(value).unwrap();
		assert_eq!(note.title, "Trip");
		assert_eq!(note.body, "Pack socks\n");
		assert_eq!(note.id.as_deref(), Some("tikat_furim"));
		assert_eq!(note.parents, ["losab_barub", "fasib_gonad"]);
		// No title, no note — the materialize gate
		assert_eq!(extract("no heading\n"), None);
		assert_eq!(extract(""), None);
		assert_eq!(extract("#\n"), None);
		// v2: an arrow in line 1 is ordinary prose
		assert_eq!(
			extract("# Trip -> losab_barub\n").unwrap().title,
			"Trip -> losab_barub"
		);
		// …and an id is a whole proquint, not a fragment of one
		assert!(is_proquint("tikat_furim"));
		assert!(is_proquint("losab_barub"), "a bare one is an id too");
		assert!(!is_proquint("hello"), "`e` is not a proquint letter");
		assert!(!is_proquint("tikat_x"));
		assert!(!is_proquint("not a proquint!"));
		assert!(!is_proquint(""));
	}

	#[test]
	fn splices_keep_the_body_byte_for_byte() {
		let v = "# Trip\n\nPack socks\n\nid: tikat_furim\nparents: losab_barub\n";
		assert_eq!(
			set_title(v, "Cabin trip").as_deref(),
			Some("# Cabin trip\n\nPack socks\n\nid: tikat_furim\nparents: losab_barub\n")
		);
		assert_eq!(
			add_parent(v, "fasib_gonad").as_deref(),
			Some(
				"# Trip\n\nPack socks\n\nid: tikat_furim\nparents: losab_barub, fasib_gonad\n"
			)
		);
		assert_eq!(
			drop_parent(v, "losab_barub").as_deref(),
			Some("# Trip\n\nPack socks\n\nid: tikat_furim\n")
		);
		// Dropping the absent and adding the present are no-ops
		assert_eq!(drop_parent(v, "fasib_gonad").as_deref(), Some(v));
		assert_eq!(add_parent(v, "losab_barub").as_deref(), Some(v));
		// A name is not an id, and an empty title is no title
		assert_eq!(add_parent(v, "trip"), None);
		assert_eq!(drop_parent(v, "trip"), None);
		assert_eq!(set_title(v, "   "), None);
		// The claim is written through the same door as any other line
		assert_eq!(
			set_prop("# Trip\n", "id", "tikat_furim").as_deref(),
			Some("# Trip\n\nid: tikat_furim\n")
		);
		// …and so is the body: line 1 and the block keep every byte
		assert_eq!(
			set_body(v, "Bring socks\n").as_deref(),
			Some("# Trip\n\nBring socks\n\nid: tikat_furim\nparents: losab_barub\n")
		);
		assert_eq!(set_body("no heading\n", "Body\n"), None);
		assert_eq!(
			remove_prop(v, "id").as_deref(),
			Some("# Trip\n\nPack socks\n\nparents: losab_barub\n")
		);
		assert_eq!(set_prop(v, "title", "X"), None, "derived");
	}

	#[test]
	fn seeding_infers_a_title_exactly_once_shapes() {
		assert_eq!(seed("hello_4"), "Hello 4");
		assert_eq!(seed("trip__notes"), "Trip notes");
		assert_eq!(seed("trip"), "Trip");
		assert_eq!(seed(""), "");
		assert_eq!(
			seed_value("hello_4", Some("losab_barub")),
			"# Hello 4\n\nparents: losab_barub\n"
		);
		assert_eq!(seed_value("trip", None), "# Trip\n");
		// A name that seeds nothing chunk would take stays a draft
		assert_eq!(seed_value("_ - _", None), "");
		// …and an id the format can't name never rides the block
		assert_eq!(seed_value("trip", Some("hello")), "# Trip\n");
	}

	/// The vectors that name a class of their own: each one is a rule the
	/// two implementations have to agree about, not just a string that
	/// happens to work.
	const VOCABULARY: &[&str] = &[
		"Groceries",
		"E-mail drafts",
		"2024-08 log",
		"Café résumé",
		"日記",
		"  Trip  Notes ",
		"A - B",
		"",
		"---",
		// The same text, composed and decomposed: NFC is the whole reason
		// this pair has to land on one answer
		"Cafe\u{301} re\u{301}sume\u{301}",
		"\u{FB01}sh",            // a ligature NFC leaves alone (NFKC wouldn't)
		"a\u{308}\u{323}",       // two combining marks, canonical-ordered
		"\u{1E0A}\u{323}",       // a composed char that still takes a mark
		"E\u{301}",              // a mark on an uppercase letter, then lowered
		"\u{130}",               // İ — one char, two after lowercasing
		"straße",                // ß stays one char lowercased
		"ǅungla",                // a titlecase char
		"ΣΣΣ",                   // final-sigma country
		"👩‍👩‍👧",                    // emoji joined by ZWJ
		"🇦🇷",                    // regional indicators
		"a\u{200B}b",            // a zero-width space: not alphanumeric
		"\t Trip \n Notes \r\n", // whitespace runs that aren't spaces
		"___",
		"_ - _",
		"-a-",
		"a__b",
		"Ⅷ",   // a numeric letter
		"١٢٣", // Arabic-Indic digits
		"\u{0}NUL\u{0}",
		"emoji 🎉 in the middle",
		"a\u{301}",
		"\u{301}", // a bare combining mark
	];

	/// D12: `standardize` is a twin of `common::utils::standardize` on
	/// purpose — the filename *is* the ref, and two vocabularies would be a
	/// bug you only notice when a name stops resolving. The pin used to be
	/// nine strings; it is now the classes that can actually pull the two
	/// apart (composition, case folding that changes length, combining
	/// marks, CJK, emoji and ZWJ, whitespace runs, separators, the empty
	/// string) plus a few thousand seeded shuffles of them.
	#[test]
	fn standardize_matches_the_servers_vocabulary() {
		let mut checked = 0;
		let mut check = |v: &str| {
			assert_eq!(
				standardize(v),
				common::utils::standardize(v),
				"the twins drifted on {v:?}"
			);
			checked += 1;
		};
		for v in VOCABULARY {
			check(v);
		}
		// Every pair of them, so a mark meets a letter it never met
		for a in VOCABULARY {
			for b in VOCABULARY {
				check(&format!("{a}{b}"));
			}
		}
		// …and longer strings drawn from the same classes, seeded so a
		// failure reproduces exactly
		let mut seed: u64 = 0xd12_5eed_1234_5678;
		let mut next = || {
			seed ^= seed << 13;
			seed ^= seed >> 7;
			seed ^= seed << 17;
			seed
		};
		for _ in 0..2000 {
			let parts = 1 + next() % 6;
			let mut v = String::new();
			for _ in 0..parts {
				v.push_str(VOCABULARY[(next() % VOCABULARY.len() as u64) as usize]);
			}
			check(&v);
		}
		// One very long one: the caps and the allocations agree too
		check(&"Trip notes ✨ ".repeat(500));
		assert!(checked > 3000, "only {checked} vectors");
	}
}
