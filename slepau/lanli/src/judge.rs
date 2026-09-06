//! The judgment — one prompt, one tool, per group (`docs/lanli.md`,
//! "Judgment"). The big model sees a group's summary — its provenance, a
//! sampled listing with the evidence gathered per member, the parent's
//! verdict, what people told it and what they answered before — and
//! calls `judge_group` once: what this is, what it wants to do, the one
//! question if any, the parts it splits into, the members that don't
//! fit.
//!
//! The honesty rules, inherited whole: cached by blake3([`JUDGE_VERSION`]
//! ‖ input), never invalidated by time; a reply that isn't the shape is a
//! **named** refusal, never a made-up verdict; `when_guess` is a guess
//! and is never applied; and a judgment is re-asked by [`wants_rejudge`]'s
//! rule, not by every new file. Everything here is pure; the HTTP half
//! lives in [`crate::pass`].

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
	db::{B3, DB, Judgment},
	groups::Group,
	rules::{DateSource, civil_ymd},
};

/// The prompt contract's version — the cache key's first half. Changing a
/// word of [`SYSTEM_PROMPT`], the tool or the input's shape must bump it.
pub const JUDGE_VERSION: &str = "lanli-judge-v2";

/// The most members the input lists — deterministically the first N by
/// name; the counts say how many there really are. (`LANLI_LISTING_CAP`
/// tunes it.)
pub const LISTING_CAP: usize = 200;

/// The cap as configured — [`LISTING_CAP`] unless the household said
/// otherwise.
pub fn listing_cap() -> usize {
	crate::var("LISTING_CAP")
		.and_then(|v| v.parse().ok())
		.unwrap_or(LISTING_CAP)
}

/// The most told texts the input carries, newest first.
pub const TOLD_CAP: usize = 5;

/// Chars of a caption, a told text or a what-line the input keeps.
pub const LINE_CAP: usize = 120;

/// Chars of a transcript the members table keeps — a song's first verse,
/// a hearing's opening line.
pub const HEARD_CAP: usize = 240;

/// A `leave` this close to a machine's root — two or less under `hosts/`:
/// `hosts/<machine>` is 2, `hosts/<machine>/<top>` is 3 — is a question,
/// not a verdict: it would unfile a whole machine in silence.
pub const LEAVE_ASKS_AT_DEPTH: u32 = 3;

/// …and so is a `leave` on a directory with this many subdirectories.
pub const LEAVE_ASKS_SUBDIRS: usize = 3;

/// The re-judgment rule's growth: this many new members, or a fifth.
pub const REJUDGE_GROWTH: u64 = 10;

pub const SYSTEM_PROMPT: &str = "\
You are a household archive's librarian. You will be shown ONE group of \
files that arrived together: a folder from someone's machine, or a drop \
they made by hand. For each member you get its name, type, size, the \
date it was taken when known, and what a look at it saw. Never contents. \
Call judge_group once. Filing is for what a person keeps: photos and \
videos of their life, documents, notes, letters. Say file with a label \
when you can name the place; ask when only the person can (an undated \
pile of scans, papers with no obvious home); leave for what has no place \
in the tree (a project checkout, build output, caches, fixtures, test \
files, an app's own data); tuck for what a person keeps but does not \
want in the way (screenshots, memes, receipts). If the group is several \
unrelated things, say split and give the parts. Name the members that do \
not fit your verdict as flags. Never invent a date: when_guess is a guess. \
Lines marked told and answered are the people's own words about these \
files; one that says where something goes (put it in resumes) is their \
decision - file it there, under home/ unless they named a root. A \
question's answer is yes_no only when yes or no answers it; a choice \
between two things is a name.";

/// The one tool — the reply's shape, typed by the box.
pub fn tool() -> Value {
	let verdict = json!({
		"type": "string",
		"enum": ["file", "ask", "leave", "tuck", "split"],
	});
	let question = json!({
		"type": "object",
		"properties": {
			"text": { "type": "string", "description": "The one thing to ask, in plain words." },
			"answer": {
				"type": "string",
				"enum": ["date", "name", "label", "yes_no"],
				"description": "What kind of answer helps: a date, a name for these, a place, or yes/no.",
			},
		},
		"required": ["text", "answer"],
	});
	json!({
		"type": "function",
		"function": {
			"name": "judge_group",
			"description": "Say what this group of files is and what should happen to it.",
			"parameters": {
				"type": "object",
				"properties": {
					"what": { "type": "string", "description": "One plain sentence: what these are." },
					"verdict": verdict,
					"label": {
						"type": "string",
						"description": "Where in the tree, e.g. home/apartment-2021. Required when the verdict is file.",
					},
					"when_guess": {
						"type": ["string", "null"],
						"description": "YYYY or YYYYs when the evidence suggests an era; null otherwise. A guess, never applied.",
					},
					"question": question,
					"parts": {
						"type": "array",
						"description": "When the verdict is split: the parts, each a group of its own.",
						"items": {
							"type": "object",
							"properties": {
								"names": { "type": "array", "items": { "type": "string" }, "description": "Member names in this part." },
								"what": { "type": "string" },
								"verdict": { "type": "string", "enum": ["file", "ask", "leave", "tuck"] },
								"label": { "type": "string" },
								"when_guess": { "type": ["string", "null"] },
								"question": question,
							},
							"required": ["names", "what", "verdict"],
						},
					},
					"flags": {
						"type": "array",
						"description": "Members that do not fit the verdict.",
						"items": {
							"type": "object",
							"properties": {
								"name": { "type": "string" },
								"why": { "type": "string" },
							},
							"required": ["name", "why"],
						},
					},
					"confidence": { "type": "number", "description": "0 to 1." },
					"reason": { "type": "string", "description": "One short sentence a person can read." },
				},
				"required": ["what", "verdict", "confidence", "reason"],
			},
		},
	})
}

/// The exact text the model sees, and the second half of the cache key:
///
/// ```text
/// group: dir hosts/laptop/old/tmp (7 files, 2 dirs)
/// parent: leave — a project checkout
/// told: "random files :/"
/// answered: dismissed
/// dirs: a/ (12 files), b/ (3 files)
/// members: name	type	size	taken	labels	people	kind	caption
/// IMG_8930.CR2	image	22997551	2019-07-04 exif	camera	-	-	-
/// …
/// ```
pub fn canonical_input(db: &DB, g: &Group, parent: Option<&Judgment>) -> String {
	let mut out = format!("group: {}\n", g.label());
	if let Some(p) = parent
		&& let Some(v) = p.verdict()
	{
		let what = p
			.what()
			.unwrap_or_else(|| p.reason().unwrap_or_default().to_string());
		out.push_str(&format!(
			"parent: {} — {}\n",
			verdict_word(v),
			cap(&what, LINE_CAP)
		));
	}
	for text in told_texts(db, &g.members) {
		out.push_str(&format!("told: \"{}\"\n", cap(&text, LINE_CAP)));
	}
	// The people's answers: on the group itself, and on the cards its
	// judgment produced (a part, a flag) — those ride by the group's id,
	// so they still speak once the parts have moved
	for (card, a) in db.answers() {
		if card != &g.id && a.judged != g.id {
			continue;
		}
		let line = match a.text.trim() {
			"" => a.state.word().to_string(),
			t => format!("{} \"{}\"", a.state.word(), cap(t, LINE_CAP)),
		};
		if card == &g.id || a.about.is_empty() {
			out.push_str(&format!("answered: {line}\n"));
		} else {
			out.push_str(&format!("answered ({}): {line}\n", cap(&a.about, 60)));
		}
	}
	if !g.children.is_empty() {
		let dirs: Vec<String> = g
			.children
			.iter()
			.take(40)
			.map(|c| {
				let leaf = c.rsplit('/').next().unwrap_or(c);
				format!("{leaf}/")
			})
			.collect();
		out.push_str(&format!("dirs: {}\n", dirs.join(", ")));
	}
	out.push_str("members: name\ttype\tsize\ttaken\tlabels\tpeople\tkind\tcaption\n");
	let mut rows: Vec<(&str, &B3)> = g
		.members
		.iter()
		.filter_map(|b3| db.get(b3).map(|f| (f.name.as_str(), b3)))
		.collect();
	rows.sort();
	for (_, b3) in rows.into_iter().take(listing_cap()) {
		let Some(f) = db.get(b3) else { continue };
		let taken = match f.source {
			DateSource::Mtime => "-".to_string(),
			src => {
				let (y, m, d) = civil_ymd(f.date);
				format!("{y:04}-{m:02}-{d:02} {}", source_word(src))
			},
		};
		let labels = if f.labels.is_empty() {
			"-".to_string()
		} else {
			f.labels.iter().cloned().collect::<Vec<_>>().join(",")
		};
		let people = f
			.people
			.map(|n| n.to_string())
			.unwrap_or_else(|| "-".into());
		let kind = if f.look_kind.is_empty() {
			"-"
		} else {
			f.look_kind.as_str()
		};
		// The caption column carries everything said about the content:
		// the look's caption, a track's own tags, the words a transcriber
		// heard — the last is the only evidence sound has, so it gets room
		let mut said: Vec<String> = Vec::new();
		if !f.caption.is_empty() {
			said.push(cap(&f.caption, LINE_CAP));
		}
		if !f.tagged.is_empty() {
			said.push(format!("tagged: {}", cap(&f.tagged, LINE_CAP)));
		}
		if !f.heard.is_empty() {
			said.push(format!("heard: {}", cap(&f.heard, HEARD_CAP)));
		}
		let caption = if said.is_empty() {
			"-".to_string()
		} else {
			said.join(" · ")
		};
		out.push_str(&format!(
			"{}\t{}\t{}\t{taken}\t{labels}\t{people}\t{kind}\t{caption}\n",
			f.name.replace(['\t', '\n'], " "),
			f.kind,
			f.size
		));
	}
	out
}

fn source_word(src: DateSource) -> &'static str {
	match src {
		DateSource::Exif => "exif",
		DateSource::Name => "name",
		DateSource::Mtime => "mtime",
	}
}

fn verdict_word(v: Verdict) -> &'static str {
	match v {
		Verdict::File => "file",
		Verdict::Ask => "ask",
		Verdict::Leave => "leave",
		Verdict::Tuck => "tuck",
		Verdict::Split => "split",
	}
}

/// What people said about any member — distinct texts, newest first, at
/// most [`TOLD_CAP`].
pub fn told_texts(db: &DB, members: &[B3]) -> Vec<String> {
	let set: std::collections::BTreeSet<&B3> = members.iter().collect();
	let mut rows: Vec<(u64, &str)> = db
		.told()
		.values()
		.filter(|t| t.b3s.iter().any(|b3| set.contains(b3)))
		.map(|t| (t.when, t.text.as_str()))
		.collect();
	rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
	let mut out: Vec<String> = Vec::new();
	for (_, text) in rows {
		if !out.iter().any(|t| t == text) {
			out.push(text.to_string());
		}
		if out.len() >= TOLD_CAP {
			break;
		}
	}
	out
}

/// How many members a look or a read has reached — the evidence count
/// the re-judgment rule watches.
pub fn evidence_count(db: &DB, members: &[B3]) -> u64 {
	members
		.iter()
		.filter(|b3| {
			db.get(b3).is_some_and(|f| {
				!f.caption.is_empty() || !f.tagged.is_empty() || !f.heard.is_empty()
			})
		})
		.count() as u64
}

fn cap(s: &str, max: usize) -> String {
	let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
	if s.chars().count() <= max {
		s
	} else {
		let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
		t.push('…');
		t
	}
}

/// The judgment cache's key: blake3(version ‖ NUL ‖ input), hex.
pub fn input_hash(input: &str) -> String {
	blake3::Hasher::new()
		.update(JUDGE_VERSION.as_bytes())
		.update(b"\x00")
		.update(input.as_bytes())
		.finalize()
		.to_hex()
		.to_string()
}

/// The request body — OpenAI-compatible, non-streaming, temperature 0.
pub fn request_body(model: &str, input: &str) -> Value {
	json!({
		"model": model,
		"messages": [
			{ "role": "system", "content": SYSTEM_PROMPT },
			{ "role": "user", "content": input },
		],
		"tools": [tool()],
		"tool_choice": "required",
		"temperature": 0,
		"stream": false,
	})
}

/// The librarian's verdicts — one vocabulary for every judgment, the old
/// directory and file ones included (they only ever said the first and
/// the third).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
	#[default]
	File,
	Ask,
	Leave,
	Tuck,
	Split,
}

impl Verdict {
	pub fn parse(s: &str) -> Option<Self> {
		Some(match s.trim() {
			"file" => Self::File,
			"ask" => Self::Ask,
			"leave" => Self::Leave,
			"tuck" => Self::Tuck,
			"split" => Self::Split,
			_ => return None,
		})
	}
}

/// The one thing to ask, and a hint for the field that takes the answer
/// (`date`, `name`, `label`, `yes_no`) — a hint: the reader turns any
/// sentence into a date and a note.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Question {
	pub text: String,
	pub answer: String,
}

/// One part of a split — a group of its own, named by its members.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Part {
	pub names: Vec<String>,
	pub what: String,
	pub verdict: Verdict,
	pub label: String,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub when_guess: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub question: Option<Question>,
}

/// A member that doesn't fit the verdict, by name.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
pub struct Flag {
	pub name: String,
	pub why: String,
}

/// What a well-behaved reply parses into.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct JudgeOut {
	pub what: String,
	pub verdict: Verdict,
	pub label: String,
	pub when_guess: Option<String>,
	pub question: Option<Question>,
	pub parts: Vec<Part>,
	pub flags: Vec<Flag>,
	pub confidence: f64,
	pub reason: String,
}

const ANSWERS: [&str; 4] = ["date", "name", "label", "yes_no"];

fn question_of(v: &Value) -> Option<Question> {
	let text = v["text"]
		.as_str()
		.map(str::trim)
		.filter(|t| !t.is_empty())?;
	let answer = v["answer"]
		.as_str()
		.map(|a| a.trim().to_lowercase())
		.filter(|a| ANSWERS.contains(&a.as_str()))
		.unwrap_or_else(|| "name".into());
	Some(Question {
		text: cap(text, 200),
		answer,
	})
}

fn when_guess_of(v: &Value) -> Option<String> {
	v.as_str()
		.map(str::trim)
		.filter(|w| {
			let digits = w.strip_suffix('s').unwrap_or(w);
			digits.len() == 4 && digits.bytes().all(|b| b.is_ascii_digit())
		})
		.map(String::from)
}

/// Strict parse of the model's reply. One markdown fence layer is
/// tolerated; everything else non-conforming is a **named** refusal.
pub fn parse_reply(text: &str) -> Result<JudgeOut, String> {
	let text = crate::tier2::strip_fence(text.trim());
	let v: Value =
		serde_json::from_str(text).map_err(|_| "the reply wasn't JSON".to_string())?;
	let verdict = v["verdict"]
		.as_str()
		.and_then(Verdict::parse)
		.ok_or("the verdict wasn't one of file, ask, leave, tuck, split")?;
	let what = v["what"]
		.as_str()
		.map(|w| cap(w, 200))
		.filter(|w| !w.is_empty())
		.ok_or("the reply said nothing about what these are")?;
	let label = match verdict {
		Verdict::File => v["label"]
			.as_str()
			.map(crate::tier2::clean_label)
			.filter(|l| !l.is_empty() && l.len() <= 120)
			.ok_or("the reply files them nowhere")?,
		_ => v["label"]
			.as_str()
			.map(crate::tier2::clean_label)
			.unwrap_or_default(),
	};
	let confidence = v["confidence"]
		.as_f64()
		.filter(|c| (0.0..=1.0).contains(c))
		.ok_or("confidence wasn't a number in 0..1")?;
	let reason = v["reason"]
		.as_str()
		.map(|r| cap(r, 300))
		.unwrap_or_default();
	let question = question_of(&v["question"]);
	let parts: Vec<Part> = v["parts"]
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(|p| {
			let names: Vec<String> = p["names"]
				.as_array()?
				.iter()
				.filter_map(Value::as_str)
				.map(String::from)
				.collect();
			let verdict = p["verdict"]
				.as_str()
				.and_then(Verdict::parse)
				.filter(|v| *v != Verdict::Split)?;
			if names.is_empty() {
				return None;
			}
			Some(Part {
				names,
				what: cap(p["what"].as_str().unwrap_or_default(), 200),
				verdict,
				label: p["label"]
					.as_str()
					.map(crate::tier2::clean_label)
					.unwrap_or_default(),
				when_guess: when_guess_of(&p["when_guess"]),
				question: question_of(&p["question"]),
			})
		})
		.collect();
	if verdict == Verdict::Split && parts.is_empty() {
		return Err("a split with no parts".into());
	}
	let flags: Vec<Flag> = v["flags"]
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(|f| {
			Some(Flag {
				name: f["name"].as_str()?.trim().to_string(),
				why: cap(f["why"].as_str().unwrap_or_default(), 200),
			})
		})
		.filter(|f| !f.name.is_empty())
		.collect();
	Ok(JudgeOut {
		what,
		verdict,
		label,
		when_guess: when_guess_of(&v["when_guess"]),
		question,
		parts,
		flags,
		confidence,
		reason,
	})
}

/// A good judgment as a cache row.
pub fn judgment_of(model: &str, out: &JudgeOut, tokens: u64, when: u64) -> Judgment {
	let mut output = json!({
		"what": out.what,
		"verdict": out.verdict,
		"confidence": out.confidence,
		"reason": out.reason,
	});
	if !out.label.is_empty() {
		output["label"] = json!(out.label);
	}
	if let Some(w) = &out.when_guess {
		output["when_guess"] = json!(w);
	}
	if let Some(q) = &out.question {
		output["question"] = json!(q);
	}
	if !out.parts.is_empty() {
		output["parts"] = json!(out.parts);
	}
	if !out.flags.is_empty() {
		output["flags"] = json!(out.flags);
	}
	Judgment {
		model: model.into(),
		output,
		tokens,
		when,
	}
}

impl Judgment {
	/// The one sentence about what these are, when the judgment gave one.
	pub fn what(&self) -> Option<String> {
		self
			.output
			.get("what")
			.and_then(Value::as_str)
			.filter(|w| !w.is_empty())
			.map(String::from)
	}

	pub fn when_guess(&self) -> Option<&str> {
		self.output.get("when_guess").and_then(Value::as_str)
	}

	pub fn question(&self) -> Option<Question> {
		self
			.output
			.get("question")
			.and_then(|q| serde_json::from_value(q.clone()).ok())
	}

	pub fn parts(&self) -> Vec<Part> {
		self
			.output
			.get("parts")
			.and_then(|p| serde_json::from_value(p.clone()).ok())
			.unwrap_or_default()
	}

	pub fn flags(&self) -> Vec<Flag> {
		self
			.output
			.get("flags")
			.and_then(|p| serde_json::from_value(p.clone()).ok())
			.unwrap_or_default()
	}
}

/// What a group was judged on, last time — the re-judgment rule's memory.
/// Rides the savefile: small, and the rule is only as good as its memory.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug, Default)]
#[serde(default)]
pub struct Judged {
	/// The judgment cache's key it was answered under.
	pub key: String,
	pub members: u64,
	pub evidence: u64,
	pub told: u64,
	/// The mark of the person's answer on the group at the time
	/// ([`answer_mark`]) — a dismissal is a word too.
	pub answer: u64,
	/// The members' names at the time ([`names_mark`]): a rename is new
	/// evidence. 0 on rows from before the mark existed — unknown, not
	/// changed.
	pub names: u64,
	pub when: u64,
}

/// The members' names as one number: a file uploaded bare and named a
/// second later must be read again with its name.
pub fn names_mark(db: &DB, members: &[B3]) -> u64 {
	let mut names: Vec<&str> = members
		.iter()
		.filter_map(|b3| db.get(b3).map(|f| f.name.as_str()))
		.collect();
	names.sort_unstable();
	let mut h = blake3::Hasher::new();
	for n in names {
		h.update(n.as_bytes()).update(b"\x00");
	}
	let hex = h.finalize();
	u64::from_le_bytes(hex.as_bytes()[..8].try_into().expect("8 of 32")).max(1)
}

/// A person's answers on a group — its own, and its cards' — as one
/// number the rule can compare: 0 when nobody answered, else a hash of
/// each state, the words and when.
pub fn answer_mark(db: &DB, group: &str) -> u64 {
	let mut h = blake3::Hasher::new();
	let mut any = false;
	for (card, a) in db.answers() {
		if card.as_str() != group && a.judged != group {
			continue;
		}
		any = true;
		h.update(card.as_bytes())
			.update(b"\x00")
			.update(a.state.word().as_bytes())
			.update(b"\x00")
			.update(a.text.as_bytes())
			.update(b"\x00")
			.update(&a.when.to_le_bytes())
			.update(b"\x01");
	}
	if !any {
		return 0;
	}
	let hex = h.finalize();
	u64::from_le_bytes(hex.as_bytes()[..8].try_into().expect("8 of 32")).max(1)
}

/// The rule: a standing judgment covers new members until the group's
/// membership has grown by [`REJUDGE_GROWTH`] or a fifth, a person told
/// or answered something about it (a dismissal included), evidence
/// landed on its members that the judgment never saw, or a member was
/// renamed (a bare upload named a second later). A new file alone
/// re-asks nothing. A nudge steps around the rule and re-reads the group
/// as it stands — the cache is by input, so the same input still answers
/// for free; only a changed one costs a call.
pub fn wants_rejudge(
	then: &Judged,
	members: u64,
	evidence: u64,
	told: u64,
	answer: u64,
	names: u64,
) -> bool {
	if told != then.told || answer != then.answer || evidence > then.evidence {
		return true;
	}
	// The same members under different names: a rename, not growth (the
	// growth rule owns that; a new file would change the mark too)
	if then.names != 0 && members == then.members && names != then.names {
		return true;
	}
	let grown = members.saturating_sub(then.members);
	grown >= REJUDGE_GROWTH || grown * 5 >= then.members.max(1)
}

/// Does this member want a judgment at all? A picture dated by EXIF, a
/// name or a person's word files by date with no call; everything else —
/// undated, or a document, a note, a text that needs a place — does.
pub fn wants_judgment(f: &crate::db::Facts) -> bool {
	f.source == DateSource::Mtime || !matches!(f.kind.as_str(), "image" | "video")
}

/// A `leave` this close to a machine's root, or on a directory this
/// branched, is a yes/no card, not a verdict — it covers nothing until a
/// person says yes.
pub fn leave_needs_a_person(g: &Group) -> bool {
	g.is_dir() && (g.depth <= LEAVE_ASKS_AT_DEPTH || g.children.len() >= LEAVE_ASKS_SUBDIRS)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_reply_is_read_strictly_and_a_split_needs_parts() {
		let out = parse_reply(
			r#"{"what": "a format test corpus", "verdict": "leave", "confidence": 0.9, "reason": "sample files of every format", "when_guess": null, "flags": [{"name": "jpg_1_400.jpg", "why": "a wedding photo"}]}"#,
		)
		.unwrap();
		assert_eq!(out.verdict, Verdict::Leave);
		assert_eq!(out.flags.len(), 1);
		assert!(out.label.is_empty());
		let split = parse_reply(
			r#"{"what": "two things", "verdict": "split", "confidence": 0.7, "reason": "", "parts": [{"names": ["a.jpg"], "what": "scans", "verdict": "ask", "question": {"text": "When?", "answer": "date"}}, {"names": ["x.txt"], "what": "notes", "verdict": "file", "label": "notes/2021"}]}"#,
		)
		.unwrap();
		assert_eq!(split.parts.len(), 2);
		assert_eq!(split.parts[0].question.as_ref().unwrap().answer, "date");
		assert!(
			parse_reply(
				r#"{"what": "x", "verdict": "split", "confidence": 0.5, "reason": ""}"#
			)
			.is_err()
		);
		assert!(
			parse_reply(r#"{"what": "x", "verdict": "file", "confidence": 0.5, "reason": ""}"#)
				.is_err(),
			"file needs a label"
		);
		assert!(
			parse_reply(r#"{"verdict": "burn", "what": "x", "confidence": 0.5, "reason": ""}"#)
				.is_err()
		);
		let j = judgment_of("big", &split, 10, 1);
		assert_eq!(j.verdict(), Some(Verdict::Split));
		assert_eq!(j.parts().len(), 2);
		assert_eq!(j.what().as_deref(), Some("two things"));
	}

	#[test]
	fn a_parts_answer_speaks_in_its_parents_prompt_and_marks_it() {
		use crate::{
			db::{AnswerState, DB, GroupAnswer},
			groups::{Group, Provenance},
		};
		let mut db = DB::default();
		let g = Group {
			id: "drop/b".into(),
			kind: Provenance::Drop {
				batch: "b".into(),
				path: String::new(),
			},
			owners: Default::default(),
			members: vec![],
			parent: None,
			children: vec![],
			total_files: 0,
			depth: 0,
			created: 0,
		};
		assert_eq!(answer_mark(&db, "drop/b"), 0, "nobody answered");
		db.answers_mut().insert("part/x".into(), GroupAnswer {
			state: AnswerState::Answered,
			text: "put it in resumes".into(),
			by: "anna".into(),
			when: 9,
			judged: "drop/b".into(),
			about: "A resume for Anna".into(),
			..Default::default()
		});
		assert_ne!(
			answer_mark(&db, "drop/b"),
			0,
			"a part's answer marks its parent"
		);
		assert_eq!(answer_mark(&db, "drop/other"), 0, "and nobody else");
		let input = canonical_input(&db, &g, None);
		assert!(
			input.contains("answered (A resume for Anna): answered \"put it in resumes\""),
			"{input}"
		);
	}

	#[test]
	fn the_rule_re_asks_on_growth_told_or_evidence_never_on_one_file() {
		let then = Judged {
			key: "k".into(),
			members: 30,
			evidence: 20,
			told: 0,
			answer: 0,
			names: 5,
			when: 1,
		};
		assert!(!wants_rejudge(&then, 31, 20, 0, 0, 5), "one new file");
		assert!(!wants_rejudge(&then, 35, 20, 0, 0, 5), "five of thirty");
		assert!(wants_rejudge(&then, 36, 20, 0, 0, 5), "a fifth");
		assert!(wants_rejudge(&then, 40, 20, 0, 0, 5), "ten");
		assert!(wants_rejudge(&then, 30, 21, 0, 0, 5), "a look landed");
		assert!(
			wants_rejudge(&then, 30, 20, 1, 0, 5),
			"someone said something"
		);
		assert!(
			wants_rejudge(&then, 30, 20, 0, 7, 5),
			"someone answered — a no is a word too"
		);
		assert!(
			wants_rejudge(&then, 30, 20, 0, 0, 6),
			"a member was renamed"
		);
		assert!(
			!wants_rejudge(&then, 31, 20, 0, 0, 6),
			"one new file changes the names too — still nothing"
		);
		assert!(
			!wants_rejudge(&then, 29, 20, 0, 0, 5),
			"shrinking is nothing"
		);
		let old = Judged {
			names: 0,
			..then.clone()
		};
		assert!(
			!wants_rejudge(&old, 30, 20, 0, 0, 6),
			"a row from before the mark knows no names: unknown, not changed"
		);
	}
}
