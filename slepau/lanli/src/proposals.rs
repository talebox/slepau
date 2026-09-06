//! Cards — what a person sees (`docs/lanli.md`, "Cards"): every judgment
//! that wants something becomes one card, and the three kinds share one
//! shape. A **question** asks the one thing only a person can answer (an
//! undated pile: when?; a leave near a machine's root: leave it alone?);
//! an **action** proposes a move a person accepts; a **receipt** says what
//! the librarian did alone, with undo. Beneath a card sit its rows — one
//! per member, the persisted state the human's answers hang off.
//!
//! The rules that keep the doors honest:
//!
//! - **The client acts, not lanli** — except a receipt. Accept flips the
//!   rows and answers the op list; the caller runs it against media with
//!   the accepting user's own token, so vreji shows the human moved it.
//!   A receipt is the one write of lanli's own hand: dated members by
//!   their date, through media's `lanli:file` door, undo in hand.
//! - **Content already named under `tree/` is never proposed**; nor is
//!   anything inside a place the librarian was told to leave.
//! - **Every answer is remembered against the group's identity.** Row ids
//!   hang off the group's id, so a dismissal holds while the group does
//!   and a changed group asks afresh; the text of an answer rides
//!   `told` and the next judgment reads it.
//! - **An answer with no date still closes a question.** "Random files
//!   :/" is an answer.
//!
//! Everything here is pure over the DB's facts, groups, judgments and
//! answers, diffed in by [`DB::upsert_proposals`] after every pass.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
	db::{AnswerState, B3, DB, GroupAnswer, is_tree, quint_of, quint_suffixed},
	groups::Group,
	judge::{self, Question, Verdict},
	rules::{DateSource, civil_secs, civil_ymd, year_month},
	tier2,
};

/// A card lists at most this many rows; past it, `more` says so.
pub const ROWS_CAP: usize = 200;

/// The `why` door's listing sample — the names the model saw.
pub const LISTING_SAMPLE: usize = 40;

/// At or above, a row rides the card's one-tap accept.
pub const SURE: f64 = tier2::LABEL_CONFIDENCE;

/// Below this, a judgment is evidence, never a row.
pub const FLOOR: f64 = 0.3;

/// The deterministic card: dated pictures, filed by the day they were
/// taken — the librarian's own receipt when media lets it.
pub const DATES: &str = "dates";

/// The answers key a receipt's undo hangs off, per owner.
pub fn receipt_key(owner: &str) -> String { format!("{DATES}/{owner}") }

/// What a by-date receipt says for `filed` rows.
pub fn receipt_text(filed: usize) -> String {
	if filed == 1 {
		"Filed 1 by the day it was taken.".to_string()
	} else {
		format!("Filed {filed} by the day they were taken.")
	}
}

/// The rules that make a row a question's (never a move).
pub fn is_question_rule(rule: &str) -> bool { matches!(rule, "ask" | "flag" | "leave?") }

/// A person's answer to a card: `date` as `YYYY`, `YYYY-MM` or
/// `YYYY-MM-DD` (a year is enough), `text` — what they said, kept in
/// their words — `yes` for a yes/no question, and `to`, a place of their
/// own ("resumes", "home/finances/taxes") that files the card there.
#[derive(Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Answer {
	pub date: String,
	pub text: String,
	pub yes: Option<bool>,
	pub to: String,
}

/// The tree's roots a person may name outright; anything else they say
/// lands under `home/` — where the librarian files a person's things.
const ROOTS: [&str; 2] = ["home", "photos"];

/// A place as a person typed it, as a label under the tree: `tree/` and
/// stray slashes off, `home/` on unless they named a root. `None` when
/// nothing is left.
pub fn place_of(raw: &str) -> Option<String> {
	let raw = raw.trim();
	let raw = raw.strip_prefix("tree/").unwrap_or(raw);
	let label = crate::tier2::clean_label(raw);
	if label.is_empty() || label.len() > 160 {
		return None;
	}
	let root = label.split('/').next().unwrap_or_default();
	Some(if ROOTS.contains(&root) {
		label
	} else {
		format!("home/{label}")
	})
}

/// Points every row at the person's place, by its own name — a question
/// row becomes a filing, a filing changes folders.
pub fn retarget(db: &DB, rows: &mut [Proposal], place: &str) {
	let mut taken = BTreeSet::new();
	for row in rows.iter_mut() {
		let name = db
			.get(&row.b3)
			.map(|f| f.name.clone())
			.unwrap_or_else(|| row.from.rsplit('/').next().unwrap_or(&row.from).to_string());
		row.to = self::place(&mut taken, &format!("tree/{place}"), &name, &row.b3);
	}
}

/// `YYYY`, `YYYY-MM` or `YYYY-MM-DD` → seconds since epoch at noon UTC; a
/// month or a year lands on its first day. Nonsense is `None`.
pub fn date_secs(date: &str) -> Option<u64> {
	let mut parts = date.trim().split('-');
	let y = parts.next().filter(|y| y.len() == 4)?.parse::<i64>().ok()?;
	let m = parts.next().map_or(Some(1), |p| p.parse::<i64>().ok())?;
	let d = parts.next().map_or(Some(1), |p| p.parse::<i64>().ok())?;
	if parts.next().is_some() {
		return None;
	}
	let secs = civil_secs(y, m, d)?;
	// A 31st of a short month is nonsense, not the next month's 1st
	if civil_ymd(secs) != (y, m as u32, d as u32) {
		return None;
	}
	Some(secs + 12 * 3600)
}

/// The op list a date answer becomes — one `taken` patch per member
/// (`PATCH {media}/media/{media}` with `body`: the CALLER's job, with the
/// answering user's own token) — and the undo that clears each again.
pub fn taken_ops(rows: &[Proposal], ts: u64) -> (Vec<Value>, Vec<Value>) {
	let mut seen = BTreeSet::new();
	let mut ops = Vec::new();
	let mut undo = Vec::new();
	for row in rows.iter().filter(|r| seen.insert(r.media.clone())) {
		ops.push(json!({
			"door": "taken",
			"media": row.media,
			"body": { "taken": { "ts": ts } },
		}));
		undo.push(json!({
			"door": "taken",
			"media": row.media,
			"body": { "taken": null },
		}));
	}
	(ops, undo)
}

/// The one decision an inbox item is (`docs/anchor.md`: answerable).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Default, Debug)]
#[serde(rename_all = "lowercase")]
pub enum State {
	#[default]
	Open,
	/// Accepted, or a question answered.
	Accepted,
	Dismissed,
	/// Accepted, then put back through media's undo — treated like a
	/// dismissal: the human said "wrong", and re-proposing it is a bug.
	Undone,
	/// The librarian did it alone — a receipt, its undo in `answers`.
	Done,
}

/// One row of a card: this content, and what the card wants for it.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct Proposal {
	/// Stable across derivations: a quint of blake3(b3 ‖ to-or-group) —
	/// the same row never lands twice.
	pub id: String,
	pub b3: B3,
	/// The media record — the route to the bytes.
	pub media: String,
	/// Where it sits now (a `hosts/` path) — evidence, never a write
	/// target.
	pub from: String,
	/// Where it would gain a name: a `tree/` path, filename included.
	/// Empty on a question's row.
	pub to: String,
	/// One human sentence.
	pub why: String,
	/// The rule behind it: `date:exif`, `date:name`, `label:<label>`,
	/// `ask`, `flag`, `leave?`.
	pub rule: String,
	pub confidence: f64,
	pub state: State,
	/// The card it belongs to: `dates`, or a group's id.
	pub batch: String,
	/// Who may see (and answer) this row — the scoping invariant's join.
	pub owners: BTreeSet<String>,
	/// The source machine's mtime, nanoseconds — the link op carries it.
	pub mtime: u64,
	/// Seconds since epoch, when first derived.
	pub when: u64,
}

impl Proposal {
	/// Rides the card's one-tap accept, or waits in the tail.
	pub fn sure(&self) -> bool { self.confidence >= SURE }

	pub fn is_question(&self) -> bool { is_question_rule(&self.rule) }
}

/// The stable identity: same content, same destination (or the same
/// question) — same row.
pub fn proposal_id(b3: &str, to: &str) -> String {
	let hex = blake3::Hasher::new()
		.update(b3.as_bytes())
		.update(b"\x00")
		.update(to.as_bytes())
		.finalize()
		.to_hex()
		.to_string();
	quint_of(&hex)
}

/// A part's identity: the parent and its members — the same split names
/// the same parts on any machine.
pub fn part_id(parent: &str, members: &[B3]) -> String {
	let mut sorted: Vec<&B3> = members.iter().collect();
	sorted.sort();
	let mut h = blake3::Hasher::new();
	h.update(parent.as_bytes()).update(b"\x00");
	for b3 in sorted {
		h.update(b3.as_bytes()).update(b"\x00");
	}
	format!("part/{}", quint_of(&h.finalize().to_hex()))
}

/// What a card says beyond its rows — derived with them, never persisted.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct CardMeta {
	/// `question` or `action`.
	pub kind: &'static str,
	/// The judgment's one sentence about what these are.
	pub what: String,
	/// The line under the title.
	pub why: String,
	pub question: Option<Question>,
	pub when_guess: Option<String>,
	/// The group whose judgment backs this card (a part's parent).
	pub judged: String,
	/// The names the model saw, a sample.
	pub listing: Vec<String>,
	/// Where these came from, for a person ([`Group::from_line`]).
	pub from: String,
}

/// The field a question's answer wants — as a hint for the page. A
/// yes/no belongs to the folder guard alone: the model's yes_no on an
/// either/or question would meet two buttons that answer neither.
fn asked(q: Question) -> Question {
	if q.answer == "yes_no" {
		Question {
			answer: "name".into(),
			..q
		}
	} else {
		q
	}
}

/// One derivation: the rows, and each card's meta by group id.
#[derive(Default, Debug)]
pub struct Derived {
	pub rows: Vec<Proposal>,
	pub cards: BTreeMap<String, CardMeta>,
}

/// A destination that hasn't been handed out this derivation; a clash
/// takes the `_<quint>` suffix off its content hash (dacru's convention).
fn place(taken: &mut BTreeSet<String>, dir: &str, name: &str, b3: &str) -> String {
	let to = format!("{dir}/{name}");
	let to = if taken.contains(&to) {
		format!("{dir}/{}", quint_suffixed(name, b3))
	} else {
		to
	};
	taken.insert(to.clone());
	to
}

/// Where each hash sits outside `tree/`, for the evidence line — smallest
/// path wins, deterministically (BTreeMap order) — and what already has a
/// name under `tree/`.
fn spots(db: &DB) -> (BTreeMap<&B3, &str>, BTreeSet<&B3>) {
	let mut in_tree: BTreeSet<&B3> = BTreeSet::new();
	let mut spot: BTreeMap<&B3, &str> = BTreeMap::new();
	for (path, dir) in db.dirs() {
		for b3 in &dir.files {
			if is_tree(path) {
				in_tree.insert(b3);
			} else {
				spot.entry(b3).or_insert(path.as_str());
			}
		}
	}
	(spot, in_tree)
}

fn from_of(spot: &BTreeMap<&B3, &str>, b3: &B3, name: &str) -> String {
	match spot.get(b3) {
		Some(path) if !path.is_empty() => format!("{path}/{name}"),
		_ => name.to_string(),
	}
}

/// The whole derivation, pure over the DB's current facts, groups,
/// judgments and answers — run after every pass, diffed in by
/// [`DB::upsert_proposals`].
pub fn derive(db: &DB, now: u64) -> Derived {
	let (spot, in_tree) = spots(db);
	let places = db.left_places();
	let mut left = db.left_files(&places);
	// What a person said by hand outlives any card — a card's identity
	// changes when the judgment re-splits, a file's doesn't. A dismissed
	// filing leaves the file where it is for good; a dismissed question is
	// never asked again, though a filing may still be proposed; and a file
	// they said a word about is never flagged as a stranger
	let mut asked_off: BTreeSet<B3> = BTreeSet::new();
	let mut spoken: BTreeSet<B3> = db
		.told()
		.values()
		.flat_map(|t| t.b3s.iter().cloned())
		.collect();
	for p in db.proposals().values() {
		if p.state != State::Dismissed {
			continue;
		}
		spoken.insert(p.b3.clone());
		if p.is_question() {
			asked_off.insert(p.b3.clone());
		} else {
			left.insert(p.b3.clone());
		}
	}

	let mut out = Derived::default();
	let mut proposed: BTreeSet<B3> = BTreeSet::new();
	let mut taken: BTreeSet<String> = BTreeSet::new();

	// The dates — deterministic: a picture dated by EXIF, a name or a
	// person's word files by the day it was taken. ONE card, however many
	// months it spans; the receipt pass does it alone when media lets it.
	for (b3, f) in db.facts_iter() {
		if f.owners.is_empty()
			|| in_tree.contains(b3)
			|| left.contains(b3)
			|| f.source == DateSource::Mtime
		{
			continue;
		}
		let room = match f.kind.as_str() {
			"image" => "photos",
			"video" => "videos",
			_ => continue,
		};
		let (y, m) = year_month(f.date);
		let to = place(&mut taken, &format!("tree/{room}/{y}/{m:02}"), &f.name, b3);
		proposed.insert(b3.clone());
		out.rows.push(Proposal {
			id: proposal_id(b3, &to),
			b3: b3.clone(),
			media: f.media.clone(),
			from: from_of(&spot, b3, &f.name),
			to,
			why: format!("Taken {y}-{m:02}."),
			rule: match f.source {
				DateSource::Exif => "date:exif".into(),
				_ => "date:name".into(),
			},
			confidence: 1.0,
			state: State::Open,
			batch: DATES.into(),
			owners: f.owners.clone(),
			mtime: f.mtime,
			when: now,
		});
	}
	out.cards.insert(DATES.into(), CardMeta {
		kind: "action",
		what: "Pictures with a date of their own.".into(),
		why: "Filed by the day they were taken.".into(),
		..Default::default()
	});

	// The groups — each judgment that wants something is a card
	let mut ctx = Ctx {
		db,
		spot: &spot,
		in_tree: &in_tree,
		left: &left,
		spoken: &spoken,
		asked_off: &asked_off,
		proposed: &mut proposed,
		taken: &mut taken,
		now,
		out: &mut out,
		from: String::new(),
	};
	for (id, g) in db.groups() {
		if places.beneath(id) {
			continue;
		}
		let Some((j, _)) = db.group_judgment(g) else {
			continue;
		};
		ctx.from = g.from_line();
		let what = j.what().unwrap_or_default();
		let why = j
			.reason()
			.map(String::from)
			.filter(|r| !r.is_empty())
			.unwrap_or_else(|| what.clone());
		let listing: Vec<String> = g
			.members
			.iter()
			.filter_map(|b3| db.get(b3).map(|f| f.name.clone()))
			.take(LISTING_SAMPLE)
			.collect();
		let confidence = j.confidence().unwrap_or(1.0);
		match j.verdict() {
			Some(Verdict::File) => {
				if let Some((label, _)) = j.label()
					&& confidence >= FLOOR
				{
					let label = label.to_string();
					ctx.file_rows(g, &g.members, &label, id, &why, confidence);
					ctx.card(id, "action", &what, &why, None, None, id, &listing);
				}
			},
			Some(Verdict::Ask) => {
				let q = asked(j.question().unwrap_or_else(|| Question {
					text: "What are these, and when?".into(),
					answer: "date".into(),
				}));
				ctx.question_rows(g, &g.members, "ask", id, &why);
				ctx.card(
					id,
					"question",
					&what,
					&why,
					Some(q),
					j.when_guess().map(String::from),
					id,
					&listing,
				);
			},
			Some(Verdict::Leave)
				if judge::leave_needs_a_person(g) && !db.answers().contains_key(id) =>
			{
				// Near a machine's root the leave is a question; answered
				// either way, it is no card
				let members: Vec<B3> = if g.members.is_empty() {
					files_beneath(db, g).into_iter().take(ROWS_CAP).collect()
				} else {
					g.members.clone()
				};
				let text = format!(
					"Leave {id} alone? It looks like {}.",
					lowercase_first(&what)
				);
				ctx.question_rows(g, &members, "leave?", id, &why);
				ctx.card(
					id,
					"question",
					&what,
					&why,
					Some(Question {
						text,
						answer: "yes_no".into(),
					}),
					None,
					id,
					&listing,
				);
			},
			Some(Verdict::Split) => {
				let by_name = crate::pass::names_of(db, g);
				for part in j.parts() {
					let members: Vec<B3> = part
						.names
						.iter()
						.filter_map(|n| by_name.get(n))
						.flatten()
						.cloned()
						.collect();
					if members.is_empty() {
						continue;
					}
					let pid = part_id(id, &members);
					let pwhat = if part.what.is_empty() {
						what.clone()
					} else {
						part.what.clone()
					};
					let plisting: Vec<String> =
						part.names.iter().take(LISTING_SAMPLE).cloned().collect();
					match part.verdict {
						Verdict::File if !part.label.is_empty() => {
							ctx.file_rows(g, &members, &part.label, &pid, &pwhat, confidence);
							ctx.card(&pid, "action", &pwhat, &pwhat, None, None, id, &plisting);
						},
						Verdict::Ask => {
							let q = asked(part.question.clone().unwrap_or_else(|| Question {
								text: "What are these, and when?".into(),
								answer: "date".into(),
							}));
							ctx.question_rows(g, &members, "ask", &pid, &pwhat);
							ctx.card(
								&pid,
								"question",
								&pwhat,
								&pwhat,
								Some(q),
								part.when_guess.clone(),
								id,
								&plisting,
							);
						},
						_ => {},
					}
				}
			},
			_ => {},
		}
		// The flags — members that don't fit, one question for the lot. A
		// leave a person confirmed covers its strangers too
		let flags = j.flags();
		let confirmed = db
			.answers()
			.get(id)
			.is_some_and(|a| a.state == AnswerState::Confirmed);
		if !flags.is_empty() && j.verdict() != Some(Verdict::Ask) && !confirmed {
			let by_name = crate::pass::names_of(db, g);
			let members: Vec<B3> = flags
				.iter()
				.filter_map(|f| by_name.get(&f.name))
				.flatten()
				.cloned()
				.collect();
			if !members.is_empty() {
				let fid = format!("flag/{id}");
				let whys: Vec<&str> = flags
					.iter()
					.map(|f| f.why.as_str())
					.filter(|w| !w.is_empty())
					.collect();
				let fwhy = if whys.is_empty() {
					"These don't look like the rest.".to_string()
				} else {
					whys.join("; ")
				};
				let n = members.len();
				let text = if n == 1 {
					"This one doesn't look like the rest. What is it, and when?".to_string()
				} else {
					format!("{n} here don't look like the rest. What are they, and when?")
				};
				ctx.question_rows(g, &members, "flag", &fid, &fwhy);
				ctx.card(
					&fid,
					"question",
					&what,
					&fwhy,
					Some(Question {
						text,
						answer: "date".into(),
					}),
					None,
					id,
					&flags.iter().map(|f| f.name.clone()).collect::<Vec<_>>(),
				);
			}
		}
	}
	out
}

/// The derivation's working set, so the row builders read as one thing.
struct Ctx<'a> {
	db: &'a DB,
	spot: &'a BTreeMap<&'a B3, &'a str>,
	in_tree: &'a BTreeSet<&'a B3>,
	left: &'a BTreeSet<B3>,
	/// Files a person spoke about — a word, or a dismissal.
	spoken: &'a BTreeSet<B3>,
	/// Files a person declined a question about — never asked again.
	asked_off: &'a BTreeSet<B3>,
	proposed: &'a mut BTreeSet<B3>,
	taken: &'a mut BTreeSet<String>,
	now: u64,
	out: &'a mut Derived,
	/// The group at hand's from line — every card it yields wears it.
	from: String,
}

impl Ctx<'_> {
	fn skip(&self, b3: &B3) -> bool {
		self.in_tree.contains(b3) || self.proposed.contains(b3) || self.left.contains(b3)
	}

	#[allow(clippy::too_many_arguments)]
	fn file_rows(
		&mut self,
		g: &Group,
		members: &[B3],
		label: &str,
		batch: &str,
		why: &str,
		confidence: f64,
	) {
		for b3 in members {
			if self.skip(b3) {
				continue;
			}
			let Some(f) = self.db.get(b3) else { continue };
			if f.owners.is_empty() {
				continue;
			}
			let to = place(self.taken, &format!("tree/{label}"), &f.name, b3);
			self.proposed.insert(b3.clone());
			self.out.rows.push(Proposal {
				id: proposal_id(b3, &to),
				b3: b3.clone(),
				media: f.media.clone(),
				from: from_of(self.spot, b3, &f.name),
				to,
				why: why.to_string(),
				rule: format!("label:{label}"),
				confidence,
				state: State::Open,
				batch: batch.to_string(),
				owners: owners_of(g, f),
				mtime: f.mtime,
				when: self.now,
			});
		}
	}

	fn question_rows(
		&mut self,
		g: &Group,
		members: &[B3],
		rule: &str,
		batch: &str,
		why: &str,
	) {
		for b3 in members {
			// A flag is the escape hatch: it names what a leave would
			// otherwise cover, so the leave is no reason to skip it — a
			// person's own word about the file is
			let skip = if rule == "flag" {
				self.in_tree.contains(b3)
					|| self.proposed.contains(b3)
					|| self.spoken.contains(b3)
			} else {
				self.skip(b3) || self.asked_off.contains(b3)
			};
			if skip {
				continue;
			}
			let Some(f) = self.db.get(b3) else { continue };
			if f.owners.is_empty() {
				continue;
			}
			self.proposed.insert(b3.clone());
			self.out.rows.push(Proposal {
				id: proposal_id(b3, batch),
				b3: b3.clone(),
				media: f.media.clone(),
				from: from_of(self.spot, b3, &f.name),
				to: String::new(),
				why: why.to_string(),
				rule: rule.into(),
				confidence: 1.0,
				state: State::Open,
				batch: batch.to_string(),
				owners: owners_of(g, f),
				mtime: f.mtime,
				when: self.now,
			});
		}
	}

	#[allow(clippy::too_many_arguments)]
	fn card(
		&mut self,
		id: &str,
		kind: &'static str,
		what: &str,
		why: &str,
		question: Option<Question>,
		when_guess: Option<String>,
		judged: &str,
		listing: &[String],
	) {
		self.out.cards.insert(id.to_string(), CardMeta {
			kind,
			what: what.to_string(),
			why: why.to_string(),
			question,
			when_guess,
			judged: judged.to_string(),
			listing: listing.to_vec(),
			from: self.from.clone(),
		});
	}
}

/// A row is the group's people's — every owner may answer — and, when
/// the group has none of its own (a part), the file's.
fn owners_of(g: &Group, f: &crate::db::Facts) -> BTreeSet<String> {
	if g.owners.is_empty() {
		f.owners.clone()
	} else {
		g.owners.clone()
	}
}

/// Every content here and beneath, hash-sorted.
fn files_beneath(db: &DB, g: &Group) -> Vec<B3> {
	let prefix = format!("{}/", g.id);
	let mut out: BTreeSet<B3> = g.members.iter().cloned().collect();
	for (id, child) in db.groups() {
		if id.starts_with(&prefix) {
			out.extend(child.members.iter().cloned());
		}
	}
	out.into_iter().collect()
}

fn lowercase_first(s: &str) -> String {
	let mut c = s.chars();
	match c.next() {
		Some(f) => f.to_lowercase().collect::<String>() + c.as_str(),
		None => String::new(),
	}
}

/// The op list an accept answers — what the CALLER runs against media's
/// `tree/` doors, in order, with the accepting user's own token. `mkdir`s
/// first (parents before children), then one `link` per row; a `mkdir`
/// that answers 409 ("already there") is fine to skip — the folder
/// existing is the goal, not the act.
pub fn ops_for(rows: &[Proposal]) -> Vec<Value> {
	let mut dirs: BTreeSet<String> = BTreeSet::new();
	let mut links = Vec::new();
	for row in rows {
		let rel = row.to.strip_prefix("tree/").unwrap_or(&row.to);
		let (dir, name) = rel.rsplit_once('/').unwrap_or(("", rel));
		let mut prefix = String::new();
		for seg in dir.split('/').filter(|s| !s.is_empty()) {
			prefix = if prefix.is_empty() {
				seg.to_string()
			} else {
				format!("{prefix}/{seg}")
			};
			dirs.insert(prefix.clone());
		}
		links.push(json!({
			"door": "link",
			"body": { "parent": dir, "name": name, "blake3": row.b3, "mtime": row.mtime },
		}));
	}
	let mut ops: Vec<Value> = dirs
		.into_iter()
		.map(|dir| {
			let (parent, name) = dir.rsplit_once('/').unwrap_or(("", dir.as_str()));
			json!({ "door": "mkdir", "body": { "parent": parent, "name": name } })
		})
		.collect();
	ops.append(&mut links);
	ops
}

/// One row as the doors show it — with what a person needs to decide:
/// the name, the kind, the size, the caption when the look gave one.
fn row_json(db: &DB, p: &Proposal) -> Value {
	let f = db.get(&p.b3);
	let mut row = json!({
		"id": p.id,
		// The record and the content: the route to a thumbnail, the
		// lightbox and the bytes (`/media/{media}`), and what `told` takes
		"media": p.media,
		"b3": p.b3,
		"from": p.from,
		"to": p.to,
		"why": p.why,
		"confidence": p.confidence,
		"name": f.map(|f| f.name.as_str()).unwrap_or_else(|| {
			p.from.rsplit('/').next().unwrap_or(&p.from)
		}),
		"kind": f.map(|f| f.kind.as_str()).unwrap_or_default(),
		"size": f.map(|f| f.size).unwrap_or_default(),
	});
	if let Some(f) = f {
		for (key, text) in [
			("caption", &f.caption),
			("tagged", &f.tagged),
			("heard", &f.heard),
		] {
			if !text.is_empty() {
				row[key] = json!(text);
			}
		}
	}
	row
}

/// What the librarian would leave where it is, for one asker: the left
/// places as units (the topmost left group, its descendants folded into
/// `count`) — newest judgment first. Nothing here is a card.
pub fn left_view(db: &DB, user: &str) -> Value {
	let places = db.left_places();
	let mut rows: Vec<(u64, String, Value)> = Vec::new();
	for top in places.tops() {
		let Some(g) = db.groups().get(top) else {
			continue;
		};
		let Some((j, _)) = db.group_judgment(g) else {
			continue;
		};
		let count = files_beneath(db, g)
			.iter()
			.filter(|b3| db.get(b3).is_some_and(|f| f.owners.contains(user)))
			.count();
		if count == 0 {
			continue; // nothing of theirs in it
		}
		rows.push((
			j.when,
			top.to_string(),
			json!({
				"what": if g.is_dir() { "dir" } else { "group" },
				"path": top,
				"name": top.rsplit('/').next().unwrap_or(top),
				"reason": j.reason().unwrap_or_default(),
				"confidence": j.confidence().unwrap_or_default(),
				"count": count,
				"when": j.when,
			}),
		));
	}
	rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
	Value::Array(rows.into_iter().map(|(_, _, v)| v).collect())
}

/// The judgment behind one card, when a model gave it — with the names
/// the model saw.
fn evidence_of<'a>(
	db: &'a DB,
	p: &Proposal,
) -> Option<(&'a crate::db::Judgment, bool, Vec<String>)> {
	let meta = db.cards().get(&p.batch)?;
	let g = db.groups().get(&meta.judged)?;
	let (j, standing) = db.group_judgment(g)?;
	Some((j, standing, meta.listing.clone()))
}

impl DB {
	/// Diffs one derivation in: fresh rows are inserted, open rows the
	/// derivation no longer states are dropped (the content moved, or got
	/// organized some other way), and every *answered* row — accepted,
	/// dismissed, undone, done — is left exactly as the human (or the
	/// receipt) left it. Answers (rows emitted, whether the open set
	/// changed).
	pub fn upsert_proposals(&mut self, derived: Vec<Proposal>) -> (u64, bool) {
		let fresh: BTreeSet<&str> = derived.iter().map(|p| p.id.as_str()).collect();
		let stale: Vec<String> = self
			.proposals()
			.iter()
			.filter(|(id, p)| p.state == State::Open && !fresh.contains(id.as_str()))
			.map(|(id, _)| id.clone())
			.collect();
		let mut changed = !stale.is_empty();
		for id in stale {
			self.proposals_mut().remove(&id);
		}
		let mut emitted = 0;
		for p in derived {
			if !self.proposals().contains_key(&p.id) {
				emitted += 1;
				changed = true;
				self.proposals_mut().insert(p.id.clone(), p);
			}
		}
		(emitted, changed)
	}

	/// The librarian filed `ids` (open dates rows of `owner`) by their date:
	/// the rows flip to done and the owner's receipt says so — one receipt
	/// per person, growing while it goes unread, so a second pass adds to
	/// the sentence and to the undo instead of losing the first. A receipt
	/// already seen, or put back, starts a fresh one. Answers the rows
	/// flipped.
	pub fn receipt_filed(
		&mut self,
		owner: &str,
		ids: &[String],
		seqs: Vec<u64>,
		by: &str,
		now: u64,
	) -> usize {
		let key = receipt_key(owner);
		let mut a = match self.answers().get(&key) {
			Some(a) if a.state == AnswerState::Done => a.clone(),
			_ => GroupAnswer::default(),
		};
		// A receipt from before rows were named covers every done row of
		// the batch: name them now, so the new ones join rather than replace
		if a.state == AnswerState::Done && a.ids.is_empty() {
			a.ids = self
				.proposals()
				.values()
				.filter(|p| {
					p.state == State::Done && p.batch == DATES && p.owners.contains(owner)
				})
				.map(|p| p.id.clone())
				.collect();
		}
		let flipped = self.proposal_flip(owner, None, ids, State::Open, State::Done, false);
		for p in &flipped {
			if !a.ids.contains(&p.id) {
				a.ids.push(p.id.clone());
			}
		}
		a.seqs.extend(seqs);
		a.state = AnswerState::Done;
		a.by = by.into();
		a.when = now;
		a.receipt = receipt_text(a.ids.len());
		self.answers_mut().insert(key, a);
		flipped.len()
	}

	/// The cards, for one asker: open rows grouped by their card, sure
	/// rows as a count, a small sample and the rows themselves (up to
	/// [`ROWS_CAP`], `more` past it), the unsure tail whole — and the
	/// receipt: what the librarian did alone, with undo, until it is seen
	/// or a week goes by unread.
	pub fn proposal_groups(&self, user: &str) -> Value {
		let mut groups: BTreeMap<&str, (Vec<&Proposal>, Vec<&Proposal>)> = BTreeMap::new();
		let mut done: BTreeMap<&str, Vec<&Proposal>> = BTreeMap::new();
		let now = common::utils::get_secs();
		for p in self.proposals().values() {
			if !p.owners.contains(user) {
				continue;
			}
			match p.state {
				State::Open => {
					let (sure, unsure) = groups.entry(p.batch.as_str()).or_default();
					if p.sure() || p.is_question() {
						sure.push(p)
					} else {
						unsure.push(p)
					}
				},
				State::Done => done.entry(p.batch.as_str()).or_default().push(p),
				_ => {},
			}
		}
		let mut arr: Vec<Value> = groups
			.into_iter()
			.map(|(batch, (sure, unsure))| {
				let row = |p: &&Proposal| row_json(self, p);
				let meta = self.cards().get(batch).cloned().unwrap_or_default();
				let kind = if sure
					.first()
					.or(unsure.first())
					.is_some_and(|p| p.is_question())
				{
					"question"
				} else {
					"action"
				};
				let why = if meta.why.is_empty() {
					sure
						.first()
						.or(unsure.first())
						.map(|p| p.why.clone())
						.unwrap_or_default()
				} else {
					meta.why.clone()
				};
				let mut g = json!({
					"group": batch,
					"batch": batch,
					"kind": kind,
					"what": meta.what,
					"why": why,
					"from": meta.from,
					"count": sure.len(),
					"sample": sure.iter().take(5).map(row).collect::<Vec<_>>(),
					"rows": sure.iter().take(ROWS_CAP).map(row).collect::<Vec<_>>(),
					"more": sure.len() > ROWS_CAP,
					"unsure": unsure.iter().map(row).collect::<Vec<_>>(),
				});
				// What the person last said back on this card — it came back
				// anyway, so they see the librarian heard them
				if let Some(a) = self.answers().get(batch)
					&& a.state == AnswerState::Answered
					&& !a.text.is_empty()
				{
					g["said"] = json!(a.text);
				}
				if kind == "question" {
					let q = meta.question.clone().unwrap_or_else(|| Question {
						text: "What are these, and when?".into(),
						answer: "date".into(),
					});
					g["question"] = json!(q.text);
					g["answer"] = json!({ "type": q.answer });
					if let Some(era) = &meta.when_guess {
						g["when_guess"] = json!(era);
					}
				} else if let Some(to) = sure
					.first()
					.and_then(|p| p.to.rsplit_once('/'))
					.map(|(d, _)| d)
				{
					g["to"] = json!(to);
				}
				g
			})
			.collect();
		// The receipts: what the librarian did alone, unread and still fresh
		for (batch, rows) in done {
			let key = if batch == DATES {
				receipt_key(user)
			} else {
				batch.to_string()
			};
			let Some(a) = self.answers().get(&key) else {
				continue;
			};
			if a.state != AnswerState::Done
				|| now.saturating_sub(a.when) > crate::pass::RECEIPT_SHOWN_SECS
			{
				continue;
			}
			// The rows the receipt names — or, on a receipt from before rows
			// were named, every done row of its batch
			let named: BTreeSet<&str> = a.ids.iter().map(String::as_str).collect();
			let rows: Vec<&Proposal> = if named.is_empty() {
				rows
			} else {
				rows
					.into_iter()
					.filter(|p| named.contains(p.id.as_str()))
					.collect()
			};
			if rows.is_empty() {
				continue;
			}
			let row = |p: &&Proposal| row_json(self, p);
			let mut g = json!({
				"group": batch,
				"batch": batch,
				"kind": "receipt",
				"what": a.receipt,
				"why": a.receipt,
				"count": rows.len(),
				"sample": rows.iter().take(5).map(row).collect::<Vec<_>>(),
				"rows": rows.iter().take(ROWS_CAP).map(row).collect::<Vec<_>>(),
				"more": rows.len() > ROWS_CAP,
				"unsure": [],
				"receipt": { "text": a.receipt, "when": a.when, "undo": !a.seqs.is_empty() },
			});
			// Where it put them: the first row's folder, as an action card says
			if let Some(to) = rows
				.first()
				.and_then(|p| p.to.rsplit_once('/'))
				.map(|(d, _)| d)
			{
				g["to"] = json!(to);
			}
			arr.push(g);
		}
		Value::Array(arr)
	}

	/// The `why` detail of one row — the evidence, one tap away: the row,
	/// its rule and state, and the judgment behind it (verdict, reason,
	/// confidence, whether it stands on an older prompt — and the names
	/// the model saw).
	pub fn proposal_why(&self, user: &str, id: &str) -> Option<Value> {
		self
			.proposals()
			.get(id)
			.filter(|p| p.owners.contains(user))
			.map(|p| {
				let mut v = row_json(self, p);
				v["rule"] = json!(p.rule);
				v["group"] = json!(p.batch);
				v["batch"] = json!(p.batch);
				v["state"] = json!(p.state);
				v["media"] = json!(p.media);
				if let Some((j, standing, listing)) = evidence_of(self, p) {
					v["verdict"] = json!(j.verdict().unwrap_or_default());
					v["what"] = json!(j.what().unwrap_or_default());
					v["reason"] = json!(j.reason().unwrap_or_default());
					v["confidence"] = json!(j.confidence().unwrap_or(p.confidence));
					v["model"] = json!(j.model);
					v["standing"] = json!(standing);
					v["listing"] = json!(listing);
				}
				v
			})
	}

	/// The one state machine, scoped to the asker: rows named by `ids`
	/// (exactly those), else the whole card — sure rows only when
	/// `sure_only` (an accept's one tap must not drag the tail along).
	/// Answers the rows flipped, for the caller to build ops or count.
	pub fn proposal_flip(
		&mut self,
		user: &str,
		batch: Option<&str>,
		ids: &[String],
		from: State,
		to: State,
		sure_only: bool,
	) -> Vec<Proposal> {
		let mut flipped = Vec::new();
		for p in self.proposals_mut().values_mut() {
			if p.state != from || !p.owners.contains(user) {
				continue;
			}
			let named = if !ids.is_empty() {
				ids.contains(&p.id)
			} else {
				batch.is_some_and(|b| b == p.batch) && (!sure_only || p.sure() || p.is_question())
			};
			if named {
				p.state = to;
				flipped.push(p.clone());
			}
		}
		flipped
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{
		db::{DirEntry, DirInfo, Facts, Judgment},
		judge::Judged,
	};

	const JULY4: u64 = 1_562_198_400; // 2019-07-04

	fn photo(name: &str, media: &str) -> Facts {
		Facts {
			kind: "image".into(),
			date: JULY4,
			source: DateSource::Exif,
			name: name.into(),
			media: media.into(),
			owners: ["anna".to_string()].into(),
			mtime: 7,
			..Default::default()
		}
	}

	fn doc(name: &str) -> Facts {
		Facts {
			kind: "text".into(),
			source: DateSource::Mtime,
			name: name.into(),
			media: "id_x".into(),
			owners: ["anna".to_string()].into(),
			..Default::default()
		}
	}

	fn scan(name: &str, owner: &str, drop: &str, created: u64) -> Facts {
		Facts {
			kind: "image".into(),
			source: DateSource::Mtime,
			name: name.into(),
			media: format!("id_{name}"),
			owners: [owner.to_string()].into(),
			created,
			arrived: "drop".into(),
			drop: drop.into(),
			..Default::default()
		}
	}

	fn dir_of(files: &[(&str, &Facts)]) -> DirInfo {
		let mut info = DirInfo {
			total_files: files.len() as u64,
			..Default::default()
		};
		for (b3, f) in files {
			info.files.insert(b3.to_string());
			info.entries.push(DirEntry {
				name: f.name.clone(),
				size: 1,
				mtime_secs: 0,
				dir: false,
			});
		}
		info
	}

	/// A judgment on a group, as the pass would leave it: the row in the
	/// cache, and `judged` pointing at it.
	fn judge(db: &mut DB, group: &str, output: Value) {
		let key = format!("k:{group}");
		db.remember(key.clone(), Judgment {
			model: "big".into(),
			output,
			tokens: 1,
			when: 5,
		});
		let members = db.groups().get(group).map(|g| g.members.len()).unwrap_or(0) as u64;
		db.judged_mut().insert(group.into(), Judged {
			key,
			members,
			..Default::default()
		});
	}

	fn filed(label: &str, confidence: f64, reason: &str) -> Value {
		json!({ "what": reason, "verdict": "file", "label": label, "confidence": confidence, "reason": reason })
	}

	#[test]
	fn a_place_of_your_own_lands_under_home_unless_you_named_a_root() {
		assert_eq!(place_of("resumes").as_deref(), Some("home/resumes"));
		assert_eq!(place_of(" tree/home/x/ ").as_deref(), Some("home/x"));
		assert_eq!(place_of("photos/2019").as_deref(), Some("photos/2019"));
		assert_eq!(
			place_of("finances/../taxes").as_deref(),
			Some("home/finances/taxes"),
			"no climbing"
		);
		assert_eq!(place_of(""), None);
		assert_eq!(place_of("/"), None);
		assert_eq!(place_of("tree/"), None);
	}

	#[test]
	fn retarget_points_every_row_at_the_place_by_its_own_name() {
		let db = DB::default();
		let row = |id: &str, from: &str| Proposal {
			id: id.into(),
			b3: format!("b3_{id}"),
			from: from.into(),
			to: "tree/home/taxes/a.pdf".into(),
			..Default::default()
		};
		let mut rows = vec![
			row("1", "hosts/x/a.pdf"),
			row("2", "hosts/y/a.pdf"),
			row("3", "b.pdf"),
		];
		retarget(&db, &mut rows, "home/letters/2019");
		assert_eq!(rows[0].to, "tree/home/letters/2019/a.pdf");
		assert!(
			rows[1].to.starts_with("tree/home/letters/2019/a") && rows[1].to != rows[0].to,
			"a clash takes the suffix: {}",
			rows[1].to
		);
		assert_eq!(rows[2].to, "tree/home/letters/2019/b.pdf");
	}

	#[test]
	fn a_yes_no_from_the_model_is_shown_as_a_name() {
		let q = asked(Question {
			text: "A paper to keep, or one you read once?".into(),
			answer: "yes_no".into(),
		});
		assert_eq!(q.answer, "name", "two buttons answer neither");
		let q = asked(Question {
			text: "When?".into(),
			answer: "date".into(),
		});
		assert_eq!(q.answer, "date");
	}

	/// Two dated photos, a judged dir of two texts (sure), one unsure text
	/// in another dir, and a text already named under tree/.
	fn seeded() -> DB {
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		let (p1, p2) = (photo("IMG_1.jpg", "id_1"), photo("IMG_2.jpg", "id_2"));
		let (d1, d2, d3, d4) = (
			doc("tax1.txt"),
			doc("tax2.txt"),
			doc("hmm.txt"),
			doc("filed.txt"),
		);
		facts.insert("a1".repeat(32), p1.clone());
		facts.insert("a2".repeat(32), p2.clone());
		facts.insert("b1".repeat(32), d1.clone());
		facts.insert("b2".repeat(32), d2.clone());
		facts.insert("c1".repeat(32), d3.clone());
		facts.insert("d1".repeat(32), d4.clone());
		db.replace_facts(facts);
		db.set_dirs(
			[
				(
					"hosts/x/pics".to_string(),
					dir_of(&[(&"a1".repeat(32), &p1), (&"a2".repeat(32), &p2)]),
				),
				(
					"hosts/x/taxes".to_string(),
					dir_of(&[(&"b1".repeat(32), &d1), (&"b2".repeat(32), &d2)]),
				),
				(
					"hosts/x/misc".to_string(),
					dir_of(&[(&"c1".repeat(32), &d3)]),
				),
				(
					"hosts/x/old".to_string(),
					dir_of(&[(&"d1".repeat(32), &d4)]),
				),
				("tree/notes".to_string(), dir_of(&[(&"d1".repeat(32), &d4)])),
			]
			.into(),
		);
		judge(
			&mut db,
			"hosts/x/taxes",
			filed("home/taxes", 0.9, "Scans of tax letters."),
		);
		judge(
			&mut db,
			"hosts/x/misc",
			filed("home/misc", 0.4, "Maybe misc."),
		);
		judge(&mut db, "hosts/x/old", filed("home/old", 0.9, "Old notes."));
		db
	}

	#[test]
	fn derivation_groups_the_sure_and_tails_the_unsure() {
		let mut db = seeded();
		let d = derive(&db, 1);
		db.set_cards(d.cards);
		db.upsert_proposals(d.rows);
		let cards = db.proposal_groups("anna");
		let arr = cards.as_array().unwrap();
		let by: BTreeMap<&str, &Value> = arr
			.iter()
			.map(|g| (g["group"].as_str().unwrap(), g))
			.collect();
		let dates = by["dates"];
		assert_eq!(dates["kind"], "action");
		assert_eq!(dates["count"], 2, "{dates}");
		assert!(
			dates["rows"][0]["to"]
				.as_str()
				.unwrap()
				.starts_with("tree/photos/2019/07/")
		);
		assert_eq!(dates["to"], "tree/photos/2019/07");
		let taxes = by["hosts/x/taxes"];
		assert_eq!(taxes["kind"], "action");
		assert_eq!(taxes["count"], 2);
		assert_eq!(taxes["what"], "Scans of tax letters.");
		assert_eq!(taxes["to"], "tree/home/taxes");
		let misc = by["hosts/x/misc"];
		assert_eq!(misc["count"], 0, "unsure rides the tail: {misc}");
		assert_eq!(misc["unsure"].as_array().unwrap().len(), 1);
		assert!(
			!by.contains_key("hosts/x/old"),
			"already in the tree: {cards}"
		);
		assert_eq!(db.proposal_groups("bob"), json!([]), "scoped");
	}

	/// The ids of one batch's rows, in a stable order.
	fn ids_of(db: &DB, batch: &str) -> Vec<String> {
		let mut ids: Vec<String> = db
			.proposals()
			.values()
			.filter(|p| p.batch == batch)
			.map(|p| p.id.clone())
			.collect();
		ids.sort();
		ids
	}

	/// The one card of `kind` named `group` in a listing, if any.
	fn card<'a>(cards: &'a Value, group: &str, kind: &str) -> Option<&'a Value> {
		cards
			.as_array()
			.unwrap()
			.iter()
			.find(|g| g["group"] == group && g["kind"] == kind)
	}

	#[test]
	fn a_receipt_names_what_it_filed_grows_unread_and_leaves_once_seen() {
		let mut db = seeded();
		let d = derive(&db, 1);
		db.set_cards(d.cards);
		db.upsert_proposals(d.rows);
		let ids = ids_of(&db, DATES);
		assert_eq!(ids.len(), 2);
		let now = common::utils::get_secs();

		// The first pass files one: the receipt names it, and where it went
		assert_eq!(
			db.receipt_filed("anna", &ids[..1], vec![7], "lanli", now - 10),
			1
		);
		let cards = db.proposal_groups("anna");
		let receipt = card(&cards, DATES, "receipt").expect("a receipt");
		assert_eq!(receipt["count"], 1, "{receipt}");
		assert_eq!(receipt["rows"][0]["id"], json!(ids[0]));
		assert_eq!(receipt["what"], "Filed 1 by the day it was taken.");
		assert_eq!(receipt["to"], "tree/photos/2019/07");
		assert_eq!(receipt["receipt"]["undo"], true);
		let open = card(&cards, DATES, "action").expect("the other still waits");
		assert_eq!(open["count"], 1);

		// The second pass files the other: one receipt, grown — the sentence,
		// the rows and the undo all cover both
		assert_eq!(
			db.receipt_filed("anna", &ids[1..], vec![8], "lanli", now),
			1
		);
		let cards = db.proposal_groups("anna");
		let receipt = card(&cards, DATES, "receipt").unwrap();
		assert_eq!(receipt["count"], 2, "{receipt}");
		assert_eq!(receipt["what"], "Filed 2 by the day they were taken.");
		assert!(
			card(&cards, DATES, "action").is_none(),
			"nothing left to file"
		);
		let a = db.answers().get(&receipt_key("anna")).unwrap();
		assert_eq!(a.seqs, vec![7, 8]);
		assert_eq!(a.when, now, "fresh news again");
		assert_eq!(a.ids, ids);
		assert!(
			card(&db.proposal_groups("bob"), DATES, "receipt").is_none(),
			"scoped"
		);

		// Got it: off the list; a receipt put away never comes back
		db.answers_mut()
			.get_mut(&receipt_key("anna"))
			.unwrap()
			.state = AnswerState::Seen;
		let cards = db.proposal_groups("anna");
		assert!(card(&cards, DATES, "receipt").is_none(), "seen: {cards}");
		assert!(
			card(&cards, DATES, "action").is_none(),
			"and nothing re-opens"
		);
	}

	#[test]
	fn an_unread_receipt_folds_away_after_a_week_and_an_old_one_lists_its_batch() {
		let mut db = seeded();
		let d = derive(&db, 1);
		db.set_cards(d.cards);
		db.upsert_proposals(d.rows);
		let ids = ids_of(&db, DATES);
		let now = common::utils::get_secs();
		let stale = now - crate::pass::RECEIPT_SHOWN_SECS - 1;
		db.receipt_filed("anna", &ids, vec![1], "lanli", stale);
		assert!(
			card(&db.proposal_groups("anna"), DATES, "receipt").is_none(),
			"a week unread"
		);

		// A receipt from before rows were named lists every done row of its
		// batch — and a filing on top of it joins them instead of replacing
		{
			let a = db.answers_mut().get_mut(&receipt_key("anna")).unwrap();
			a.when = now;
			a.ids.clear();
		}
		let cards = db.proposal_groups("anna");
		let receipt = card(&cards, DATES, "receipt").expect("the old shape still shows");
		assert_eq!(receipt["count"], 2, "{receipt}");
		db.receipt_filed("anna", &[], vec![2], "lanli", now);
		let a = db.answers().get(&receipt_key("anna")).unwrap();
		assert_eq!(a.ids, ids, "named after the fact");
		assert_eq!(a.receipt, "Filed 2 by the day they were taken.");
	}

	#[test]
	fn accept_answers_ops_and_never_executes() {
		let mut db = seeded();
		let d = derive(&db, 1);
		db.set_cards(d.cards);
		db.upsert_proposals(d.rows);
		let rows = db.proposal_flip(
			"anna",
			Some("hosts/x/taxes"),
			&[],
			State::Open,
			State::Accepted,
			true,
		);
		assert_eq!(rows.len(), 2);
		let ops = ops_for(&rows);
		assert_eq!(ops[0]["door"], "mkdir");
		assert_eq!(ops[0]["body"], json!({ "parent": "", "name": "home" }));
		assert_eq!(ops[1]["body"], json!({ "parent": "home", "name": "taxes" }));
		assert_eq!(ops[2]["door"], "link");
		assert_eq!(ops[2]["body"]["parent"], "home/taxes");
		assert_eq!(ops.len(), 4);
		// Nothing flips twice, and the tail is untouched
		assert!(
			db.proposal_flip(
				"anna",
				Some("hosts/x/taxes"),
				&[],
				State::Open,
				State::Accepted,
				true
			)
			.is_empty()
		);
		assert_eq!(
			db.proposal_groups("anna")
				.as_array()
				.unwrap()
				.iter()
				.filter(|g| g["group"] == "hosts/x/misc")
				.count(),
			1
		);
	}

	#[test]
	fn a_dismissal_is_remembered_across_derivations() {
		let mut db = seeded();
		let d = derive(&db, 1);
		db.set_cards(d.cards);
		db.upsert_proposals(d.rows);
		let n = db
			.proposal_flip(
				"anna",
				Some("hosts/x/taxes"),
				&[],
				State::Open,
				State::Dismissed,
				false,
			)
			.len();
		assert_eq!(n, 2);
		let d = derive(&db, 2);
		let (emitted, changed) = db.upsert_proposals(d.rows);
		assert_eq!((emitted, changed), (0, false), "the dismissal stands");
		assert!(
			db.proposal_groups("anna")
				.as_array()
				.unwrap()
				.iter()
				.all(|g| g["group"] != "hosts/x/taxes")
		);
	}

	#[test]
	fn content_named_in_tree_is_never_proposed_and_stale_rows_drop() {
		let mut db = seeded();
		let d = derive(&db, 1);
		db.upsert_proposals(d.rows);
		let before = db.proposals_len();
		// The taxes get filed by hand: a tree/ spot appears
		let mut dirs = db.dirs().clone();
		dirs.insert(
			"tree/home/taxes".into(),
			dir_of(&[
				(&"b1".repeat(32), &doc("tax1.txt")),
				(&"b2".repeat(32), &doc("tax2.txt")),
			]),
		);
		db.set_dirs(dirs);
		let d = derive(&db, 2);
		let (_, changed) = db.upsert_proposals(d.rows);
		assert!(changed, "the stale open rows dropped");
		assert_eq!(db.proposals_len(), before - 2);
	}

	#[test]
	fn a_question_card_carries_the_ask_and_its_answer_is_taken_ops() {
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		for (i, name) in ["Scan-026.jpg", "Scan-027.jpg", "Scan-028.jpg"]
			.iter()
			.enumerate()
		{
			facts.insert(
				format!("{i}a").repeat(32),
				scan(name, "anna", "drop_one", 100 + i as u64),
			);
		}
		db.replace_facts(facts);
		judge(
			&mut db,
			"drop/drop_one",
			json!({
				"what": "polaroid scans of one trip", "verdict": "ask", "when_guess": "1990s",
				"question": { "text": "When was this trip?", "answer": "date" },
				"confidence": 0.8, "reason": "No date anywhere.",
			}),
		);
		let d = derive(&db, 1);
		db.set_cards(d.cards);
		db.upsert_proposals(d.rows);
		let cards = db.proposal_groups("anna");
		let g = &cards.as_array().unwrap()[0];
		assert_eq!(g["group"], "drop/drop_one", "{cards}");
		assert_eq!(g["kind"], "question");
		assert_eq!(g["question"], "When was this trip?");
		assert_eq!(g["answer"], json!({ "type": "date" }));
		assert_eq!(g["when_guess"], "1990s");
		assert_eq!(g["what"], "polaroid scans of one trip");
		assert_eq!(g["count"], 3);
		assert!(
			g["rows"].as_array().unwrap().iter().all(|r| r["to"] == ""),
			"a question moves nothing"
		);
		// The answer: rows flip, the ops date every member at noon UTC
		let rows = db.proposal_flip(
			"anna",
			Some("drop/drop_one"),
			&[],
			State::Open,
			State::Accepted,
			true,
		);
		let ts = date_secs("1999-07").unwrap();
		let (ops, undo) = taken_ops(&rows, ts);
		assert_eq!(ops.len(), 3);
		assert_eq!(ops[0]["door"], "taken");
		assert_eq!(ops[0]["body"], json!({ "taken": { "ts": ts } }));
		assert_eq!(undo[0]["body"], json!({ "taken": null }));
		assert_eq!(db.proposal_groups("anna"), json!([]), "asked and answered");
		// Re-derived, the same ids: nothing re-asks
		let d = derive(&db, 2);
		assert_eq!(db.upsert_proposals(d.rows).0, 0);
	}

	#[test]
	fn a_guarded_leave_is_a_yes_no_card_until_answered() {
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		let d1 = doc("go.mod");
		facts.insert("e1".repeat(32), d1.clone());
		db.replace_facts(facts);
		db.set_dirs(
			[(
				"hosts/laptop".to_string(),
				dir_of(&[(&"e1".repeat(32), &d1)]),
			)]
			.into(),
		);
		judge(
			&mut db,
			"hosts/laptop",
			json!({ "what": "A project checkout", "verdict": "leave", "confidence": 0.9, "reason": "A Go project." }),
		);
		let d = derive(&db, 1);
		db.set_cards(d.cards);
		db.upsert_proposals(d.rows);
		let cards = db.proposal_groups("anna");
		let g = &cards.as_array().unwrap()[0];
		assert_eq!(g["kind"], "question", "{cards}");
		assert_eq!(g["answer"], json!({ "type": "yes_no" }));
		assert_eq!(
			g["question"],
			"Leave hosts/laptop alone? It looks like a project checkout."
		);
		assert!(
			db.left_places().is_empty(),
			"covers nothing until a person says yes"
		);
		db.answers_mut()
			.insert("hosts/laptop".into(), crate::db::GroupAnswer {
				state: AnswerState::Confirmed,
				by: "anna".into(),
				when: 2,
				..Default::default()
			});
		db.proposal_flip(
			"anna",
			Some("hosts/laptop"),
			&[],
			State::Open,
			State::Accepted,
			false,
		);
		assert!(db.left_places().covers("hosts/laptop"));
		let d = derive(&db, 3);
		assert!(d.rows.is_empty(), "answered, no card: {:?}", d.rows);
		assert_eq!(left_view(&db, "anna")[0]["path"], "hosts/laptop");
	}

	#[test]
	fn flags_are_one_question_beside_the_verdict() {
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert("f1".repeat(32), scan("icon.png", "anna", "drop_x", 10));
		facts.insert("f2".repeat(32), scan("wedding.jpg", "anna", "drop_x", 11));
		db.replace_facts(facts);
		judge(
			&mut db,
			"drop/drop_x",
			json!({
				"what": "a format test corpus", "verdict": "leave", "confidence": 0.9, "reason": "sample files",
				"flags": [{ "name": "wedding.jpg", "why": "a wedding photo" }],
			}),
		);
		let d = derive(&db, 1);
		db.set_cards(d.cards);
		db.upsert_proposals(d.rows);
		let cards = db.proposal_groups("anna");
		let arr = cards.as_array().unwrap();
		assert_eq!(arr.len(), 1, "the leave is no card, the flag is: {cards}");
		assert_eq!(arr[0]["group"], "flag/drop/drop_x");
		assert_eq!(arr[0]["kind"], "question");
		assert_eq!(arr[0]["why"], "a wedding photo");
		assert_eq!(arr[0]["rows"][0]["name"], "wedding.jpg");
		assert!(
			db.left_places().covers("drop/drop_x"),
			"a drop's leave needs no person"
		);
	}

	/// Two files in a drop, the second the stranger every flag names.
	fn corpus() -> DB {
		let mut db = DB::default();
		let mut facts = BTreeMap::new();
		facts.insert("f1".repeat(32), scan("icon.png", "anna", "drop_x", 10));
		facts.insert("f2".repeat(32), scan("wedding.jpg", "anna", "drop_x", 11));
		db.replace_facts(facts);
		db
	}

	fn flag_the_wedding(db: &mut DB) {
		judge(
			db,
			"drop/drop_x",
			json!({
				"what": "a format test corpus", "verdict": "leave", "confidence": 0.9, "reason": "sample files",
				"flags": [{ "name": "wedding.jpg", "why": "a wedding photo" }],
			}),
		);
	}

	fn groups_of(db: &DB) -> Vec<String> {
		db.proposal_groups("anna")
			.as_array()
			.unwrap()
			.iter()
			.map(|g| g["group"].as_str().unwrap().to_string())
			.collect()
	}

	#[test]
	fn a_file_a_person_left_is_never_flagged_by_another_card() {
		let mut db = corpus();
		// First the librarian wants to file the drop; anna leaves it
		judge(
			&mut db,
			"drop/drop_x",
			json!({ "what": "wedding pictures", "verdict": "file", "label": "wedding", "confidence": 0.9, "reason": "a wedding" }),
		);
		let d = derive(&db, 1);
		db.set_cards(d.cards);
		db.upsert_proposals(d.rows);
		assert_eq!(groups_of(&db), ["drop/drop_x"]);
		let n = db
			.proposal_flip(
				"anna",
				Some("drop/drop_x"),
				&[],
				State::Open,
				State::Dismissed,
				false,
			)
			.len();
		assert_eq!(n, 2);
		// Then it thinks again and flags the wedding photo as a stranger:
		// a new card, the same file — anna already said to leave it
		flag_the_wedding(&mut db);
		let d = derive(&db, 2);
		db.set_cards(d.cards);
		db.upsert_proposals(d.rows);
		assert!(groups_of(&db).is_empty(), "{:?}", groups_of(&db));
	}

	#[test]
	fn a_dismissed_question_is_not_asked_again_but_a_filing_still_comes() {
		let mut db = corpus();
		flag_the_wedding(&mut db);
		let d = derive(&db, 1);
		db.set_cards(d.cards);
		db.upsert_proposals(d.rows);
		assert_eq!(groups_of(&db), ["flag/drop/drop_x"]);
		db.proposal_flip(
			"anna",
			Some("flag/drop/drop_x"),
			&[],
			State::Open,
			State::Dismissed,
			false,
		);
		// The librarian thinks again and wants to file the drop: the
		// declined question stays declined, the filing is new
		judge(
			&mut db,
			"drop/drop_x",
			json!({ "what": "wedding pictures", "verdict": "file", "label": "wedding", "confidence": 0.9, "reason": "a wedding" }),
		);
		let d = derive(&db, 2);
		db.set_cards(d.cards);
		db.upsert_proposals(d.rows);
		assert_eq!(groups_of(&db), ["drop/drop_x"]);
		let cards = db.proposal_groups("anna");
		let names: Vec<&str> = cards[0]["rows"]
			.as_array()
			.unwrap()
			.iter()
			.map(|r| r["name"].as_str().unwrap())
			.collect();
		assert!(names.contains(&"wedding.jpg"), "{names:?}");
		// …and asked once more, the answer is still no
		flag_the_wedding(&mut db);
		let d = derive(&db, 3);
		db.set_cards(d.cards);
		db.upsert_proposals(d.rows);
		assert!(groups_of(&db).is_empty(), "{:?}", groups_of(&db));
	}

	#[test]
	fn a_file_a_person_spoke_about_is_not_flagged() {
		let mut db = corpus();
		db.tell("anna", &["f2".repeat(32)], "our wedding, 2019", 1)
			.unwrap();
		flag_the_wedding(&mut db);
		let d = derive(&db, 2);
		db.set_cards(d.cards);
		db.upsert_proposals(d.rows);
		assert!(groups_of(&db).is_empty(), "{:?}", groups_of(&db));
	}

	#[test]
	fn a_leave_a_person_confirmed_covers_its_flags() {
		let mut db = corpus();
		flag_the_wedding(&mut db);
		db.answers_mut()
			.insert("drop/drop_x".into(), crate::db::GroupAnswer {
				state: AnswerState::Confirmed,
				by: "anna".into(),
				when: 1,
				..Default::default()
			});
		let d = derive(&db, 2);
		db.set_cards(d.cards);
		db.upsert_proposals(d.rows);
		assert!(groups_of(&db).is_empty(), "{:?}", groups_of(&db));
	}

	#[test]
	fn a_date_answer_lands_at_noon_utc_on_the_first() {
		assert_eq!(date_secs("1999"), Some(915_148_800 + 12 * 3600));
		assert_eq!(date_secs("1999-07"), Some(930_787_200 + 12 * 3600));
		assert_eq!(date_secs("1999-07-04"), Some(931_046_400 + 12 * 3600));
		assert_eq!(date_secs("1999-02-30"), None);
		assert_eq!(date_secs("soon"), None);
		assert_eq!(date_secs("99"), None);
	}
}
