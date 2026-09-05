//! Proposals — the M5 seam (`docs/lanli.md`, "Proposals"): from confident
//! judgments, *proposed moves* into `tree/`. The rules that keep every
//! refusal in that doc true, enforced here:
//!
//! - **lanli never executes.** Accepting answers the op list; the CALLER
//!   runs the `tree/` ops against media with the accepting user's own
//!   token — provenance stays honest: vreji shows the human moved it, on
//!   which device, not "the librarian did something."
//! - **`hosts/` is never touched.** Every op is a `link` (or a `mkdir`
//!   on the way) *into* `tree/` — the provenance tree stays forever what
//!   the machine said.
//! - **Batched by cause.** Three thousand photos filed by date are ONE
//!   group with a count in the inbox, not three thousand rows; the
//!   unsure tail ([`SURE`] not reached) is individually reviewable.
//! - **A dismissal is remembered.** State rides the savefile; the same
//!   derivation on the next sweep never re-opens what a human said no
//!   to. (Regenerability holds for the *open* set: it is re-derived
//!   wholesale every pass; only the human's answers are precious.)
//! - **Accept is only safe because the undo exists** — media's
//!   `POST /tree/undo` inverts the very seqs the accepted ops journal.
//! - **A batch is a question, not a filing.** Undated pictures that came
//!   in together ([`batches`]) are ONE group of `kind: "question"` — "When
//!   was this?" — and the answer's date becomes the `taken` patches the
//!   caller runs against media. lanli never guesses a date onto the
//!   timeline; only a person's answer dates anything.
//!
//! Where rows come from: tier-1 dates (EXIF/name, never mtime), tier-2
//! directory labels and tier-4 per-file labels at or above [`FLOOR`];
//! [`SURE`] and up ride the group accept, below it they are the tail.
//! Only `file` verdicts propose; a `leave` is a cached, named judgment
//! that covers its whole subtree, listed on `GET /left` and never in the
//! inbox. An answer standing on an older prompt version proposes exactly
//! as a fresh one would.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
	db::{B3, DB, DirInfo, confident, is_tree, quint_of, quint_suffixed},
	rules::{DateSource, civil_secs, civil_ymd, year_month},
	tier2::{self, Verdict},
};

/// How many sure rows a group lists whole before it says `more`.
pub const ROWS_CAP: usize = 200;

/// How many listing names the `why` door shows of what tier 2 saw.
pub const LISTING_SAMPLE: usize = 40;

/// At or above: the row rides its group's one-tap accept. The doc's tier-2
/// threshold — one confidence vocabulary across the tiers.
pub const SURE: f64 = tier2::LABEL_CONFIDENCE;

/// Below this a judgment is cached evidence, not a proposal — an inbox row
/// nobody can answer is noise.
pub const FLOOR: f64 = 0.3;

/// A batch's chain: members whose `created` times sit within this many
/// seconds of the next — one drop of scans, one question.
pub const BATCH_GAP_SECS: u64 = 15 * 60;

/// Fewer than this and it's not a batch — a couple of loose photos are the
/// timeline's undated shelf, not a question worth a group.
pub const BATCH_MIN: usize = 3;

/// The batch's one line, at most.
pub const WHY_MAX: usize = 120;

/// The rule behind a batch's rows.
pub const BATCH_RULE: &str = "batch:undated";

/// Is this batch a question (a batch), not a filing?
pub fn is_batch(batch: &str) -> bool { batch.starts_with("batch/") }

/// One batch: one owner's undated pictures that came in together
/// (`docs/lanli.md`, "Batches — the librarian asks"). Derived every sweep,
/// never persisted — the proposal rows are what persist.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Batch {
	/// A quint of blake3(owner ‖ sorted members) — stable across sweeps
	/// while the membership holds.
	pub id: String,
	pub owner: String,
	/// Hash-sorted.
	pub members: Vec<B3>,
}

/// The batch's identity: same owner, same members — same batch.
pub fn batch_id(owner: &str, members: &[B3]) -> String {
	let mut sorted: Vec<&B3> = members.iter().collect();
	sorted.sort();
	sorted.dedup();
	let mut h = blake3::Hasher::new();
	h.update(owner.as_bytes()).update(b"\x00");
	for b3 in sorted {
		h.update(b3.as_bytes()).update(b"\x00");
	}
	quint_of(&h.finalize().to_hex())
}

/// The batches in the current facts: per owner, the undated image/video
/// contents (nothing better than mtime — no EXIF, no name date, nothing a
/// person said) sorted by media's `created`, chained while the gap stays
/// under [`BATCH_GAP_SECS`], kept when [`BATCH_MIN`] or more chain. A
/// content that gains a date leaves; a batch under the minimum dissolves.
pub fn batches(db: &DB) -> Vec<Batch> {
	// Two kinds of "together": the drop a record came in with — media's
	// stamp, exact — and, for records from before the stamp, the clock (a
	// chain of arrivals no more than BATCH_GAP_SECS apart). An ingest is
	// never a batch: a whole folder in a minute says nothing.
	let mut by_drop: BTreeMap<(&str, &str), Vec<&B3>> = BTreeMap::new();
	let mut by_owner: BTreeMap<&str, Vec<(u64, &B3)>> = BTreeMap::new();
	for (b3, f) in db.facts_iter() {
		// A batch is what a person dropped in by hand: pictures of the world
		// — photos and scans, or a picture the look hasn't reached yet — in
		// the gallery. Icons, screenshots, art and documents in the same
		// drop are a pile, not a batch.
		if f.source != DateSource::Mtime
			|| f.created == 0
			|| f.kept
			|| f.arrived == "ingest"
			|| !matches!(f.kind.as_str(), "image" | "video")
			|| !matches!(f.look_kind.as_str(), "" | "photo" | "scan")
		{
			continue;
		}
		for owner in &f.owners {
			if f.drop.is_empty() {
				by_owner.entry(owner).or_default().push((f.created, b3));
			} else {
				by_drop
					.entry((owner, f.drop.as_str()))
					.or_default()
					.push(b3);
			}
		}
	}
	let mut out = Vec::new();
	let mut close = |owner: &str, run: &mut Vec<B3>| {
		if run.len() >= BATCH_MIN {
			run.sort();
			out.push(Batch {
				id: batch_id(owner, run),
				owner: owner.to_string(),
				members: std::mem::take(run),
			});
		}
		run.clear();
	};
	for ((owner, _drop), members) in by_drop {
		let mut run: Vec<B3> = members.into_iter().cloned().collect();
		close(owner, &mut run);
	}
	for (owner, mut rows) in by_owner {
		rows.sort();
		let mut run: Vec<B3> = Vec::new();
		let mut last = 0u64;
		for (created, b3) in rows {
			if !run.is_empty() && created.saturating_sub(last) > BATCH_GAP_SECS {
				close(owner, &mut run);
			}
			run.push(b3.clone());
			last = created;
		}
		close(owner, &mut run);
	}
	out.sort_by(|a, b| a.id.cmp(&b.id));
	out
}

/// The members' most common era guess (`YYYY` or `YYYYs`, from the
/// look), if any looked — a tie goes to the earlier.
pub fn batch_era<'a>(db: &'a DB, members: &[B3]) -> Option<&'a str> {
	let mut eras: BTreeMap<&str, usize> = BTreeMap::new();
	for b3 in members {
		if let Some(f) = db.get(b3)
			&& !f.when_guess.is_empty()
		{
			*eras.entry(f.when_guess.as_str()).or_default() += 1;
		}
	}
	eras
		.into_iter()
		.max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0)))
		.map(|(era, _)| era)
}

/// The batch's one line — "27 scans came in together — lake, goose, sushi;
/// most look like the 1990s." — from the members' top tags and their
/// common era, kept under [`WHY_MAX`].
pub fn batch_why(db: &DB, members: &[B3]) -> String {
	let n = members.len();
	let facts: Vec<&crate::db::Facts> =
		members.iter().filter_map(|b3| db.get(b3)).collect();
	let scans = facts.iter().filter(|f| f.look_kind == "scan").count();
	let noun = if !facts.is_empty() && facts.iter().all(|f| f.kind == "video") {
		"videos"
	} else if scans * 2 > n {
		"scans"
	} else {
		"photos"
	};
	let mut tags: BTreeMap<&str, usize> = BTreeMap::new();
	for f in &facts {
		for t in &f.tags {
			*tags.entry(t.as_str()).or_default() += 1;
		}
	}
	let mut tags: Vec<(&str, usize)> = tags.into_iter().collect();
	tags.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
	let era = batch_era(db, members)
		.map(|e| format!("; most look like the {e}."))
		.unwrap_or_else(|| ".".into());
	// The most tags that fit the line; the era outranks them
	for take in (0..=3.min(tags.len())).rev() {
		let picked: Vec<&str> = tags.iter().take(take).map(|(t, _)| *t).collect();
		let line = if picked.is_empty() {
			format!("{n} {noun} came in together{era}")
		} else {
			format!("{n} {noun} came in together — {}{era}", picked.join(", "))
		};
		if line.chars().count() <= WHY_MAX {
			return line;
		}
	}
	format!("{n} {noun} came in together.")
}

/// A person's answer to a question group: `date` as `YYYY`, `YYYY-MM` or
/// `YYYY-MM-DD` — a year is enough — and, if they said more, `text`.
#[derive(Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Answer {
	pub date: String,
	pub text: String,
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

/// The op list a batch's answer becomes — one `taken` patch per member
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
	Accepted,
	Dismissed,
	/// Accepted, then put back through media's undo — treated like a
	/// dismissal: the human said "wrong", and re-proposing it is a bug.
	Undone,
}

/// One proposed move: this content gains a name under `tree/`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Default, Debug)]
#[serde(default)]
pub struct Proposal {
	/// Stable across derivations: a quint of blake3(b3 ‖ to) — the same
	/// proposal never lands twice.
	pub id: String,
	pub b3: B3,
	/// The media record — the route to the bytes.
	pub media: String,
	/// Where it sits now (a `hosts/` path) — evidence, never a write
	/// target.
	pub from: String,
	/// Where it would gain a name: a `tree/` path, filename included.
	pub to: String,
	/// One human sentence.
	pub why: String,
	/// The rule or label behind it: `date:exif`, `label:home/taxes`,
	/// `tier4`.
	pub rule: String,
	pub confidence: f64,
	pub state: State,
	/// The cause the inbox groups by: `dates`, or `label/<label>`.
	pub batch: String,
	/// Who may see (and answer) this row — the scoping invariant's join.
	pub owners: BTreeSet<String>,
	/// The source machine's mtime, nanoseconds — the link op carries it.
	pub mtime: u64,
	/// Seconds since epoch, when first derived.
	pub when: u64,
}

impl Proposal {
	/// Rides the group's one-tap accept, or waits in the tail.
	pub fn sure(&self) -> bool { self.confidence >= SURE }
}

/// The stable identity: same content, same destination — same proposal.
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

/// The whole derivation, pure over the DB's current facts, dirs and
/// judgment cache — run after every semantic pass, diffed in by
/// [`DB::upsert_proposals`]. Content already named under `tree/` is never
/// proposed: the human (or an accepted proposal) placed it already. Nor is
/// anything inside a place the librarian said to leave.
pub fn derive(db: &DB, now: u64) -> Vec<Proposal> {
	let (spot, in_tree) = spots(db);
	let places = db.left_places();
	let left = db.left_files(&places);

	let mut out: Vec<Proposal> = Vec::new();
	let mut proposed: BTreeSet<&B3> = BTreeSet::new();
	let mut taken: BTreeSet<String> = BTreeSet::new();

	// Tier 1 — dates better than mtime file the photo/video bulk. ONE
	// group ("dates"), however many months it spans.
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
		proposed.insert(b3);
		out.push(Proposal {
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
			batch: "dates".into(),
			owners: f.owners.clone(),
			mtime: f.mtime,
			when: now,
		});
	}

	// Tier 2 — a judged dir's label covers its files, at the judgment's
	// own confidence. Grouped per label; below SURE lands in the tail. A
	// dir inside a left place proposes nothing, whatever it was told.
	for (path, dir) in db.dirs() {
		if is_tree(path) || places.beneath(path) {
			continue;
		}
		let Some((j, _)) = db.tier2_judgment(path, dir) else {
			continue;
		};
		let Some((label, confidence)) = j.label() else {
			continue;
		};
		if confidence < FLOOR {
			continue;
		}
		let label = label.to_string();
		let why = j
			.reason()
			.map(String::from)
			.unwrap_or_else(|| format!("Looks like {label}."));
		for b3 in &dir.files {
			if in_tree.contains(b3) || proposed.contains(b3) || left.contains(b3) {
				continue;
			}
			let Some(f) = db.get(b3) else { continue };
			if f.owners.is_empty() {
				continue;
			}
			let to = place(&mut taken, &format!("tree/{label}"), &f.name, b3);
			proposed.insert(b3);
			out.push(Proposal {
				id: proposal_id(b3, &to),
				b3: b3.clone(),
				media: f.media.clone(),
				from: format!("{path}/{}", f.name),
				to,
				why: why.clone(),
				rule: format!("label:{label}"),
				confidence,
				state: State::Open,
				batch: format!("label/{label}"),
				owners: f.owners.clone(),
				mtime: f.mtime,
				when: now,
			});
		}
	}

	// Tier 4 — the residue, judged one file at a time. Same batches as the
	// labels: the place has a name, not a tier number. What sits nowhere
	// (a gallery upload) was never a filing question, whatever an older
	// prompt once answered.
	for (b3, f) in db.facts_iter() {
		if f.owners.is_empty()
			|| in_tree.contains(b3)
			|| proposed.contains(b3)
			|| left.contains(b3)
			|| confident(f)
			|| !spot.contains_key(b3)
		{
			continue;
		}
		let Some((j, _)) = db.tier4_judgment(b3) else {
			continue;
		};
		let Some((label, confidence)) = j.label() else {
			continue;
		};
		if confidence < FLOOR {
			continue;
		}
		let label = label.to_string();
		let why = j
			.reason()
			.map(String::from)
			.unwrap_or_else(|| format!("Looks like {label}."));
		let to = place(&mut taken, &format!("tree/{label}"), &f.name, b3);
		out.push(Proposal {
			id: proposal_id(b3, &to),
			b3: b3.clone(),
			media: f.media.clone(),
			from: from_of(&spot, b3, &f.name),
			to,
			why,
			rule: "tier4".into(),
			confidence,
			state: State::Open,
			batch: format!("label/{label}"),
			owners: f.owners.clone(),
			mtime: f.mtime,
			when: now,
		});
	}

	// Batches — undated pictures that came in together are ONE question,
	// "When was this?", to their owner: one row per member, no `to` (nothing
	// moves — the answer dates them), the batch's one line as the why. Ids
	// hang off the batch's id, so a dismissal holds while the membership
	// does and a changed batch is asked afresh.
	for group in batches(db) {
		let batch = format!("batch/{}", group.id);
		let why = batch_why(db, &group.members);
		for b3 in &group.members {
			let Some(f) = db.get(b3) else { continue };
			out.push(Proposal {
				id: proposal_id(b3, &batch),
				b3: b3.clone(),
				media: f.media.clone(),
				from: from_of(&spot, b3, &f.name),
				to: String::new(),
				why: why.clone(),
				rule: BATCH_RULE.into(),
				confidence: 1.0,
				state: State::Open,
				batch: batch.clone(),
				owners: [group.owner.clone()].into(),
				mtime: f.mtime,
				when: now,
			});
		}
	}

	out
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
	if let Some(f) = f
		&& !f.caption.is_empty()
	{
		row["caption"] = json!(f.caption);
	}
	row
}

/// What the librarian would leave where it is, for one asker: the left
/// places as units (the topmost left dir, its descendants folded into
/// `count`) and the files tier 4 left on their own — newest judgment
/// first. Nothing here is a proposal.
pub fn left_view(db: &DB, user: &str) -> Value {
	let places = db.left_places();
	let mut rows: Vec<(u64, String, Value)> = Vec::new();
	for top in places.tops() {
		let Some(dir) = db.dirs().get(top) else {
			continue;
		};
		let Some((j, _)) = db.tier2_judgment(top, dir) else {
			continue;
		};
		let prefix = format!("{top}/");
		let beneath: BTreeSet<&B3> = db
			.dirs()
			.iter()
			.filter(|(path, _)| *path == top || path.starts_with(&prefix))
			.flat_map(|(_, d)| d.files.iter())
			.collect();
		let count = beneath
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
				"what": "dir",
				"path": top,
				"name": top.rsplit('/').next().unwrap_or(top),
				"reason": j.reason().unwrap_or_default(),
				"confidence": j.confidence().unwrap_or_default(),
				"count": count,
				"when": j.when,
			}),
		));
	}
	let (spot, _) = spots(db);
	let left = db.left_files(&places);
	for (b3, f) in db.facts_iter() {
		if !f.owners.contains(user) || left.contains(b3) {
			continue;
		}
		let Some((j, _)) = db.tier4_judgment(b3) else {
			continue;
		};
		if j.verdict() != Some(Verdict::Leave) {
			continue;
		}
		let path = from_of(&spot, b3, &f.name);
		rows.push((
			j.when,
			path.clone(),
			json!({
				"what": "file",
				"path": path,
				"name": f.name,
				"media": f.media,
				"reason": j.reason().unwrap_or_default(),
				"confidence": j.confidence().unwrap_or_default(),
				"when": j.when,
			}),
		));
	}
	rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
	Value::Array(rows.into_iter().map(|(_, _, v)| v).collect())
}

/// The judgment behind one row, when a model gave it: a tier-2 row's is
/// its dir's, a tier-4 row's its content's — with, for tier 2, the names
/// the model saw (≤ [`LISTING_SAMPLE`]).
fn evidence_of<'a>(
	db: &'a DB,
	p: &Proposal,
) -> Option<(&'a crate::db::Judgment, bool, Option<Vec<&'a str>>)> {
	if p.rule.starts_with("label:") {
		let (path, _) = p.from.rsplit_once('/')?;
		let dir: &DirInfo = db.dirs().get(path)?;
		let (j, standing) = db.tier2_judgment(path, dir)?;
		let names = dir
			.entries
			.iter()
			.take(LISTING_SAMPLE)
			.map(|e| e.name.as_str())
			.collect();
		Some((j, standing, Some(names)))
	} else if p.rule == "tier4" {
		let (j, standing) = db.tier4_judgment(&p.b3)?;
		Some((j, standing, None))
	} else {
		None
	}
}

/// The group's one sentence.
fn group_why(batch: &str, sure: &[&Proposal], unsure: &[&Proposal]) -> String {
	if batch == "dates" {
		return "Filed by the day they were taken.".into();
	}
	sure
		.first()
		.or(unsure.first())
		.map(|p| p.why.clone())
		.unwrap_or_default()
}

impl DB {
	/// Diffs one derivation in: fresh rows are inserted, open rows the
	/// derivation no longer states are dropped (the content moved, or got
	/// organized some other way), and every *answered* row — accepted,
	/// dismissed, undone — is left exactly as the human left it. Answers
	/// (rows emitted, whether the open set changed).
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

	/// The inbox's list: open rows the asker owns, grouped by cause. Sure
	/// rows ride the group as a count, a small sample and the rows
	/// themselves (up to [`ROWS_CAP`], `more` past it); the unsure tail is
	/// listed whole, each row answerable on its own.
	pub fn proposal_groups(&self, user: &str) -> Value {
		let mut groups: BTreeMap<&str, (Vec<&Proposal>, Vec<&Proposal>)> = BTreeMap::new();
		for p in self.proposals().values() {
			if p.state != State::Open || !p.owners.contains(user) {
				continue;
			}
			let (sure, unsure) = groups.entry(p.batch.as_str()).or_default();
			if p.sure() {
				sure.push(p)
			} else {
				unsure.push(p)
			}
		}
		let arr: Vec<Value> = groups
			.into_iter()
			.map(|(batch, (sure, unsure))| {
				let row = |p: &&Proposal| row_json(self, p);
				let mut g = json!({
					"batch": batch,
					"kind": if is_batch(batch) { "question" } else { "filing" },
					"why": group_why(batch, &sure, &unsure),
					"count": sure.len(),
					"sample": sure.iter().take(5).map(row).collect::<Vec<_>>(),
					"rows": sure.iter().take(ROWS_CAP).map(row).collect::<Vec<_>>(),
					"more": sure.len() > ROWS_CAP,
					"unsure": unsure.iter().map(row).collect::<Vec<_>>(),
				});
				if is_batch(batch) {
					// The question, and what an answer looks like
					g["question"] = json!("When was this?");
					g["answer"] = json!({ "type": "date" });
					let members: Vec<B3> = sure.iter().map(|p| p.b3.clone()).collect();
					if let Some(era) = batch_era(self, &members) {
						g["when_guess"] = json!(era);
					}
				}
				g
			})
			.collect();
		Value::Array(arr)
	}

	/// The `why` detail of one row — the evidence, one tap away: the row,
	/// its rule and state, and the judgment behind it (verdict, reason,
	/// confidence, whether it stands on an older prompt — and for a tier-2
	/// row the names the model saw).
	pub fn proposal_why(&self, user: &str, id: &str) -> Option<Value> {
		self
			.proposals()
			.get(id)
			.filter(|p| p.owners.contains(user))
			.map(|p| {
				let mut v = row_json(self, p);
				v["rule"] = json!(p.rule);
				v["batch"] = json!(p.batch);
				v["state"] = json!(p.state);
				v["media"] = json!(p.media);
				if let Some((j, standing, listing)) = evidence_of(self, p) {
					v["verdict"] = json!(j.verdict().unwrap_or_default());
					v["reason"] = json!(j.reason().unwrap_or_default());
					v["confidence"] = json!(j.confidence().unwrap_or(p.confidence));
					v["model"] = json!(j.model);
					v["standing"] = json!(standing);
					if let Some(names) = listing {
						v["listing"] = json!(names);
					}
				}
				v
			})
	}

	/// The one state machine, scoped to the asker: rows named by `ids`
	/// (exactly those), else the whole `batch` — sure rows only when
	/// `sure_only` (an accept's group tap must not drag the tail along).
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
				batch.is_some_and(|b| b == p.batch) && (!sure_only || p.sure())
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
		tier4,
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

	fn dir_of(files: &[(&str, &Facts)]) -> DirInfo {
		DirInfo {
			entries: files
				.iter()
				.map(|(_, f)| DirEntry {
					name: f.name.clone(),
					size: f.size,
					mtime_secs: 0,
					dir: false,
				})
				.collect(),
			subdirs: 0,
			total_files: files.len() as u64,
			files: files.iter().map(|(b3, _)| b3.to_string()).collect(),
		}
	}

	fn judged(label: &str, confidence: f64, reason: &str) -> Judgment {
		Judgment {
			model: "fake".into(),
			output: serde_json::json!({
				"label": label, "confidence": confidence, "reason": reason,
			}),
			tokens: 1,
			when: 1,
		}
	}

	/// Two dated photos + a judged dir of two docs (one over the line, by
	/// the dir's own confidence) + one tier-4 judged straggler.
	fn seeded() -> DB {
		let mut db = DB::default();
		let b_photo1 = "a1".repeat(32);
		let b_photo2 = "a2".repeat(32);
		let b_doc1 = "b1".repeat(32);
		let b_doc2 = "b2".repeat(32);
		let b_stray = "c1".repeat(32);
		let p1 = photo("lake.jpg", "id_1");
		let p2 = photo("lake.jpg", "id_2"); // same name: the clash test
		let d1 = doc("lease.pdf.txt");
		let d2 = doc("utility.txt");
		let stray = doc("notes.txt");

		let mut dirs = std::collections::BTreeMap::new();
		dirs.insert(
			"hosts/laptop/pics".to_string(),
			dir_of(&[(&b_photo1, &p1), (&b_photo2, &p2)]),
		);
		let docs_dir = dir_of(&[(&b_doc1, &d1), (&b_doc2, &d2)]);
		let key =
			tier2::input_hash(&tier2::canonical_listing("hosts/laptop/docs", &docs_dir));
		dirs.insert("hosts/laptop/docs".to_string(), docs_dir);
		dirs.insert(
			"hosts/laptop/misc".to_string(),
			dir_of(&[(&b_stray, &stray)]),
		);

		let mut facts = std::collections::BTreeMap::new();
		facts.insert(b_photo1.clone(), p1);
		facts.insert(b_photo2.clone(), p2);
		facts.insert(b_doc1.clone(), d1);
		facts.insert(b_doc2.clone(), d2);
		facts.insert(b_stray.clone(), stray);
		db.replace_facts(facts);
		db.set_dirs(dirs);
		db.remember(
			key,
			judged("home/apartment-2021", 0.9, "Lease and utility scans."),
		);
		// The straggler: a tier-4 judgment under the line — the tail
		db.remember(
			tier4::input_hash(&b_stray),
			judged("home/apartment-2021", 0.45, "Mentions the same street."),
		);
		db
	}

	#[test]
	fn derivation_groups_the_sure_and_tails_the_unsure() {
		let mut db = seeded();
		let derived = derive(&db, 9);
		let (emitted, changed) = db.upsert_proposals(derived);
		assert_eq!(emitted, 5);
		assert!(changed);

		let groups = db.proposal_groups("anna");
		let arr = groups.as_array().unwrap();
		assert_eq!(arr.len(), 2, "one group per cause: {groups}");

		let dates = arr.iter().find(|g| g["batch"] == "dates").unwrap();
		assert_eq!(dates["count"], 2, "two photos, ONE group");
		assert_eq!(dates["why"], "Filed by the day they were taken.");
		// The clash: same name, second one wears the quint suffix
		let tos: Vec<&str> = dates["sample"]
			.as_array()
			.unwrap()
			.iter()
			.map(|r| r["to"].as_str().unwrap())
			.collect();
		assert!(tos.contains(&"tree/photos/2019/07/lake.jpg"));
		assert!(
			tos.iter().any(|t| t != &"tree/photos/2019/07/lake.jpg"
				&& t.starts_with("tree/photos/2019/07/lake_")),
			"{tos:?}"
		);

		let label = arr
			.iter()
			.find(|g| g["batch"] == "label/home/apartment-2021")
			.unwrap();
		assert_eq!(label["count"], 2, "the dir's two files ride the label");
		assert_eq!(label["why"], "Lease and utility scans.");
		// The tier-4 straggler is the tail: individually reviewable
		let unsure = label["unsure"].as_array().unwrap();
		assert_eq!(unsure.len(), 1);
		assert_eq!(unsure[0]["from"], "hosts/laptop/misc/notes.txt");

		// Somebody else's inbox holds none of it
		assert_eq!(db.proposal_groups("bob"), serde_json::json!([]));

		// The same derivation again emits nothing — stable ids
		let derived = derive(&db, 10);
		let (emitted, changed) = db.upsert_proposals(derived);
		assert_eq!((emitted, changed), (0, false));
	}

	#[test]
	fn accept_answers_ops_and_never_executes() {
		let mut db = seeded();
		let derived = derive(&db, 9);
		db.upsert_proposals(derived);

		let rows = db.proposal_flip(
			"anna",
			Some("dates"),
			&[],
			State::Open,
			State::Accepted,
			true,
		);
		assert_eq!(rows.len(), 2);
		let ops = ops_for(&rows);
		// mkdirs first, parents before children, then the links
		let doors: Vec<&str> = ops.iter().map(|o| o["door"].as_str().unwrap()).collect();
		assert_eq!(doors, ["mkdir", "mkdir", "mkdir", "link", "link"]);
		assert_eq!(
			ops[0]["body"],
			serde_json::json!({"parent": "", "name": "photos"})
		);
		assert_eq!(
			ops[1]["body"],
			serde_json::json!({"parent": "photos", "name": "2019"})
		);
		assert_eq!(ops[3]["body"]["parent"], "photos/2019/07");
		assert_eq!(ops[3]["body"]["name"], "lake.jpg");
		assert_eq!(ops[3]["body"]["mtime"], 7);
		// lanli changed exactly one thing: the rows' state
		assert_eq!(
			db.proposal_groups("anna").as_array().unwrap().len(),
			1,
			"the dates group left the inbox"
		);
		// A second accept finds nothing — no double ops
		let again = db.proposal_flip(
			"anna",
			Some("dates"),
			&[],
			State::Open,
			State::Accepted,
			true,
		);
		assert!(again.is_empty());
	}

	#[test]
	fn a_group_accept_leaves_the_tail_and_ids_reach_it() {
		let mut db = seeded();
		let derived = derive(&db, 9);
		db.upsert_proposals(derived);
		let batch = "label/home/apartment-2021";

		let rows =
			db.proposal_flip("anna", Some(batch), &[], State::Open, State::Accepted, true);
		assert_eq!(rows.len(), 2, "sure rows only");
		let groups = db.proposal_groups("anna");
		let g = groups
			.as_array()
			.unwrap()
			.iter()
			.find(|g| g["batch"] == batch)
			.cloned()
			.unwrap();
		assert_eq!(g["count"], 0);
		let tail_id = g["unsure"][0]["id"].as_str().unwrap().to_string();

		// The tail row answers one at a time, by id — sureness no bar
		let rows = db.proposal_flip(
			"anna",
			None,
			&[tail_id.clone()],
			State::Open,
			State::Accepted,
			false,
		);
		assert_eq!(rows.len(), 1);
		// …and flips to undone after media's undo put it back
		let rows = db.proposal_flip(
			"anna",
			None,
			&[tail_id],
			State::Accepted,
			State::Undone,
			false,
		);
		assert_eq!(rows.len(), 1);
		assert_eq!(rows[0].state, State::Undone);
	}

	#[test]
	fn a_dismissal_is_remembered_across_derivations() {
		let mut db = seeded();
		let derived = derive(&db, 9);
		db.upsert_proposals(derived);

		let rows = db.proposal_flip(
			"anna",
			Some("dates"),
			&[],
			State::Open,
			State::Dismissed,
			false,
		);
		assert_eq!(rows.len(), 2);

		// The next sweep derives the same rows; the dismissal stands
		let derived = derive(&db, 10);
		let (emitted, changed) = db.upsert_proposals(derived);
		assert_eq!((emitted, changed), (0, false));
		assert!(
			db.proposal_groups("anna")
				.as_array()
				.unwrap()
				.iter()
				.all(|g| g["batch"] != "dates"),
			"re-proposing the same thing is a bug, not persistence"
		);
	}

	#[test]
	fn content_named_in_tree_is_never_proposed_and_stale_rows_drop() {
		let mut db = seeded();
		let derived = derive(&db, 9);
		db.upsert_proposals(derived);
		let before = db.proposals_len();

		// The photos land under tree/ (an accept ran, or a human did it):
		// the next derivation stops proposing them, and the open rows go
		let mut dirs = db.dirs().clone();
		let mut placed = DirInfo::default();
		placed.files.insert("a1".repeat(32));
		placed.files.insert("a2".repeat(32));
		dirs.insert("tree/photos/2019/07".to_string(), placed);
		db.set_dirs(dirs);

		let derived = derive(&db, 10);
		assert!(derived.iter().all(|p| p.batch != "dates"));
		let (_, changed) = db.upsert_proposals(derived);
		assert!(changed, "the stale open rows dropped");
		assert!(db.proposals_len() < before);
	}

	// ── batches ─────────────────────────────────────────────────────

	/// An undated picture (mtime only) that media took in at `created`.
	fn scan(name: &str, owner: &str, created: u64) -> Facts {
		Facts {
			kind: "image".into(),
			date: created,
			source: DateSource::Mtime,
			name: name.into(),
			media: format!("id_{name}"),
			owners: [owner.to_string()].into(),
			created,
			mtime: 3,
			..Default::default()
		}
	}

	fn with_facts(rows: Vec<(&str, Facts)>) -> DB {
		let mut db = DB::default();
		let facts = rows.into_iter().map(|(b3, f)| (b3.repeat(32), f)).collect();
		db.replace_facts(facts);
		db
	}

	/// Media's stamp beats the clock: two drops in the same minute are two
	/// batches, a stamped ingest never joins one, and the unstamped still
	/// chain by the clock.
	#[test]
	fn a_drop_is_a_batch_and_the_clock_only_stands_in() {
		const T: u64 = 1_700_000_000;
		let stamped = |name: &str, drop: &str, t: u64| {
			let mut f = scan(name, "anna", t);
			f.arrived = "drop".into();
			f.drop = drop.into();
			f
		};
		let db = with_facts(vec![
			("d1a", stamped("a.jpg", "drop_one", T)),
			("d1b", stamped("b.jpg", "drop_one", T + 1)),
			("d1c", stamped("c.jpg", "drop_one", T + 2)),
			("d2a", stamped("x.jpg", "drop_two", T + 3)),
			("d2b", stamped("y.jpg", "drop_two", T + 4)),
			("d2c", stamped("z.jpg", "drop_two", T + 5)),
			("in1", {
				let mut f = scan("scan.jpg", "anna", T + 6);
				f.arrived = "ingest".into();
				f
			}),
			("u1", scan("old1.jpg", "anna", T + 7)),
			("u2", scan("old2.jpg", "anna", T + 8)),
			("u3", scan("old3.jpg", "anna", T + 9)),
		]);
		let got = batches(&db);
		let mut sizes: Vec<usize> = got.iter().map(|b| b.members.len()).collect();
		sizes.sort();
		assert_eq!(sizes, [3, 3, 3], "two drops and one clock chain: {got:?}");
		assert!(
			got.iter().all(|b| !b.members.iter().any(|m| m == "in1")),
			"an ingest never joins a batch"
		);
	}

	#[test]
	fn batches_chain_by_created_within_the_gap_and_need_three() {
		const T: u64 = 1_700_000_000;
		let gap = BATCH_GAP_SECS;
		let mut db = with_facts(vec![
			// anna's drop: three within the gap, exactly at it on the last hop
			("a1", scan("r1.jpg", "anna", T)),
			("a2", scan("r2.jpg", "anna", T + 60)),
			("a3", scan("r3.jpg", "anna", T + 60 + gap)),
			// …one hop too far: a loner, not a member
			("a4", scan("r4.jpg", "anna", T + 60 + gap + gap + 1)),
			// a dated one in the middle of the drop is not undated
			("a5", {
				let mut f = scan("r5.jpg", "anna", T + 30);
				f.source = DateSource::Exif;
				f
			}),
			// an ingested scan is the attic's, not a drop — even in the minute
			("a8", {
				let mut f = scan("scan_0008.jpg", "anna", T + 50);
				f.kept = true;
				f
			}),
			// an icon the look named is a pile, not a batch — even in the minute
			("a7", {
				let mut f = scan("ic_zoom.png", "anna", T + 45);
				f.look_kind = "screenshot".into();
				f
			}),
			// a text in the same minute is not a picture
			("a6", {
				let mut f = scan("notes.txt", "anna", T + 40);
				f.kind = "text".into();
				f
			}),
			// bob's two are under the minimum
			("b1", scan("s1.jpg", "bob", T)),
			("b2", scan("s2.jpg", "bob", T + 1)),
		]);
		let found = batches(&db);
		assert_eq!(found.len(), 1, "{found:?}");
		let batch = &found[0];
		assert_eq!(batch.owner, "anna");
		assert_eq!(batch.members, [
			"a1".repeat(32),
			"a2".repeat(32),
			"a3".repeat(32)
		]);
		assert!(batch.id.contains('_'), "a quint: {}", batch.id);
		// Deterministic: the same members in any order name the same batch;
		// a different membership names another
		assert_eq!(
			batch.id,
			batch_id("anna", &["a3".repeat(32), "a1".repeat(32), "a2".repeat(32)])
		);
		assert_ne!(batch.id, batch_id("bob", &batch.members));
		assert_ne!(
			batch.id,
			batch_id("anna", &["a1".repeat(32), "a2".repeat(32)])
		);

		// A member that gains a date leaves, and the batch dissolves under
		// three — the person's word, a header, either
		let mut facts: BTreeMap<String, Facts> = db
			.facts_iter()
			.map(|(b, f)| (b.clone(), f.clone()))
			.collect();
		facts.get_mut(&"a2".repeat(32)).unwrap().source = DateSource::Exif;
		db.replace_facts(facts);
		assert!(batches(&db).is_empty(), "two undated left: no batch");
	}

	#[test]
	fn a_batch_is_one_question_and_its_answer_is_taken_ops() {
		const T: u64 = 1_700_000_000;
		let mut db = with_facts(vec![
			("a1", {
				let mut f = scan("r1.jpg", "anna", T);
				f.tags = vec!["lake".into(), "goose".into()];
				f.when_guess = "1990s".into();
				f.look_kind = "scan".into();
				f
			}),
			("a2", {
				let mut f = scan("r2.jpg", "anna", T + 10);
				f.tags = vec!["lake".into(), "sushi".into()];
				f.when_guess = "1990s".into();
				f.look_kind = "scan".into();
				f
			}),
			("a3", {
				let mut f = scan("r3.jpg", "anna", T + 20);
				f.when_guess = "2001".into();
				f
			}),
		]);
		let derived = derive(&db, 9);
		let (emitted, _) = db.upsert_proposals(derived);
		assert_eq!(emitted, 3, "one row per member, nothing else derives");

		let groups = db.proposal_groups("anna");
		let arr = groups.as_array().unwrap();
		assert_eq!(arr.len(), 1, "{groups}");
		let g = &arr[0];
		let batch = g["batch"].as_str().unwrap().to_string();
		assert!(is_batch(&batch), "{batch}");
		assert_eq!(g["kind"], "question");
		assert_eq!(g["question"], "When was this?");
		assert_eq!(g["answer"], json!({ "type": "date" }));
		assert_eq!(g["count"], 3);
		assert_eq!(g["when_guess"], "1990s", "the members' common era");
		assert_eq!(
			g["why"],
			"3 scans came in together — lake, goose, sushi; most look like the 1990s."
		);
		assert_eq!(g["rows"].as_array().unwrap().len(), 3);
		assert_eq!(g["rows"][0]["kind"], "image");
		assert!(g["rows"][0]["name"].as_str().unwrap().ends_with(".jpg"));
		assert_eq!(g["rows"][0]["to"], "", "nothing moves: it's a question");
		// Nobody else is asked
		assert_eq!(db.proposal_groups("bob"), json!([]));

		// The answer: the rows flip, and the ops are one taken patch per
		// member — with the undo that clears it again
		let rows = db.proposal_flip(
			"anna",
			Some(&batch),
			&[],
			State::Open,
			State::Accepted,
			true,
		);
		assert_eq!(rows.len(), 3);
		let ts = date_secs("1999-07").unwrap();
		let (ops, undo) = taken_ops(&rows, ts);
		assert_eq!(ops.len(), 3);
		assert_eq!(undo.len(), 3);
		assert!(ops.iter().all(|op| op["door"] == "taken"));
		// Row order hangs off ids hashed over the group key — the set is
		// the promise, not the first one
		let mut dated: Vec<&str> =
			ops.iter().map(|op| op["media"].as_str().unwrap()).collect();
		dated.sort();
		assert_eq!(dated, ["id_r1.jpg", "id_r2.jpg", "id_r3.jpg"]);
		assert!(
			ops
				.iter()
				.all(|op| op["body"] == json!({ "taken": { "ts": ts } }))
		);
		assert!(undo.iter().all(|op| op["body"] == json!({ "taken": null })));
		assert_eq!(db.proposal_groups("anna"), json!([]), "asked and answered");

		// Once they're dated (the caller ran the ops, media pinged, the sweep
		// saw `told`), the batch is gone and the rows stay answered
		let mut facts: BTreeMap<String, Facts> = db
			.facts_iter()
			.map(|(b, f)| (b.clone(), f.clone()))
			.collect();
		for f in facts.values_mut() {
			f.source = DateSource::Exif;
			f.date = ts;
		}
		db.replace_facts(facts);
		let derived = derive(&db, 10);
		assert!(derived.iter().all(|p| !is_batch(&p.batch)), "no batch left");
		assert_eq!(
			derived.iter().filter(|p| p.batch == "dates").count(),
			3,
			"…and the dates group files them now"
		);
	}

	#[test]
	fn a_dismissed_batch_stays_dismissed_while_its_membership_holds() {
		const T: u64 = 1_700_000_000;
		let mut db = with_facts(vec![
			("a1", scan("r1.jpg", "anna", T)),
			("a2", scan("r2.jpg", "anna", T + 1)),
			("a3", scan("r3.jpg", "anna", T + 2)),
		]);
		db.upsert_proposals(derive(&db, 9));
		let batch = db.proposal_groups("anna")[0]["batch"]
			.as_str()
			.unwrap()
			.to_string();
		let rows = db.proposal_flip(
			"anna",
			Some(&batch),
			&[],
			State::Open,
			State::Dismissed,
			false,
		);
		assert_eq!(rows.len(), 3);
		// The same batch on the next sweep: same ids, the no stands
		let (emitted, changed) = db.upsert_proposals(derive(&db, 10));
		assert_eq!((emitted, changed), (0, false));
		assert_eq!(db.proposal_groups("anna"), json!([]));

		// A fourth scan joins the drop: a different batch, asked afresh
		let mut facts: BTreeMap<String, Facts> = db
			.facts_iter()
			.map(|(b, f)| (b.clone(), f.clone()))
			.collect();
		facts.insert("a4".repeat(32), scan("r4.jpg", "anna", T + 3));
		db.replace_facts(facts);
		let (emitted, _) = db.upsert_proposals(derive(&db, 11));
		assert_eq!(emitted, 4);
		let groups = db.proposal_groups("anna");
		assert_ne!(groups[0]["batch"], json!(batch));
		assert_eq!(groups[0]["count"], 4);
	}

	#[test]
	fn a_date_answer_lands_at_noon_utc_on_the_first() {
		assert_eq!(date_secs("1970"), Some(12 * 3600));
		assert_eq!(date_secs("1970-01"), Some(12 * 3600));
		assert_eq!(date_secs("1970-01-01"), Some(12 * 3600));
		assert_eq!(date_secs("1970-02"), Some(31 * 86400 + 12 * 3600));
		assert_eq!(date_secs(" 1999-07 "), Some(930_787_200 + 12 * 3600));
		assert_eq!(date_secs("2004-02-29"), Some(1_078_056_000));
		assert_eq!(date_secs("2003-02-29"), None, "no such day");
		assert_eq!(date_secs("2003-13"), None);
		assert_eq!(date_secs("2003-01-01-01"), None);
		assert_eq!(
			date_secs("99"),
			None,
			"four digits, no guessing the century"
		);
		assert_eq!(date_secs("1969"), None, "before the epoch");
		assert_eq!(date_secs("soon"), None);
		assert_eq!(date_secs(""), None);
	}
}
