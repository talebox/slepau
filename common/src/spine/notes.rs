//! **The engine spike's model fold** — notes with base versions and
//! conflict copies, chunk's rule from `docs/replication.md`'s table in
//! miniature.
//!
//! Wave 2 has to prove that a log of facts can fold to the same state on
//! every replica, with a concurrent edit landing as exactly one conflict
//! copy whose id derives from the losing op. Proving that against chunk's
//! real `DB` would drag a service, a savefile and a socket into the cell;
//! proving it against a fold that doesn't have the property would prove
//! nothing. So this is the smallest schema that *is* the rule:
//!
//! | | |
//! |---|---|
//! | a fact | [`NoteOp`] — `op` (the author's name for the write), `id` (the resource), `value`, `base` |
//! | the version | [`version`] — blake3 of the words, what a later `base` names |
//! | the fold | [fold_notes] — base-matching applies to the main line; everything else becomes a copy under `id~op` |
//!
//! It is a *model*, not chunk: no deletes, no history steps, no sharing.
//! Wave 3's real folds follow the same shape — canonical order over the
//! set, copies named by the loser's op — with chunk's own row types.

use std::collections::BTreeMap;

use redb::{
	ReadTransaction, ReadableTable, ReadableTableMetadata, TableDefinition,
	WriteTransaction,
};
use serde::{Deserialize, Serialize};

use super::{Fact, Fold, Schema, json};

const NOTES: TableDefinition<&str, &[u8]> = TableDefinition::new("notes");

/// The state the fold leaves: notes and their words, sorted by id.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct NotesData {
	/// `(id, words)`, sorted by id — one range scan's shape. A conflict
	/// copy is simply a note with a derived id.
	pub notes: Vec<(String, String)>,
}

impl NotesData {
	/// The words at `id`, if the fold left any.
	pub fn words(&self, id: &str) -> Option<&str> {
		self
			.notes
			.iter()
			.find(|(held, _)| held == id)
			.map(|(_, words)| words.as_str())
	}
}

/// One write: words for a note, against the version they were written on.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct NoteOp {
	/// The author's own name for this write — what idempotence keys on.
	pub op: String,
	/// The resource: the note's id.
	pub id: String,
	/// The words this write puts there.
	pub value: String,
	/// The version this write was made against; `None` = a create.
	pub base: Option<String>,
}

/// The row half of one commit: deletes then puts, as everywhere.
#[derive(Default)]
pub struct NoteRows {
	pub put: Vec<(String, String)>,
	pub del: Vec<String>,
}

/// The model schema — see the module docs.
pub struct Notes;

/// The version of a note's words: what a later write's `base` names.
///
/// Content-addressed — blake3 of the words — so "the words this was written
/// on" is a fact about the words and not about who held them. The same idea
/// as chunk's `value_hash`, which is `fnv1a` of the raw value
/// (`slepau/chunk/src/db/view.rs`): a version only has to be a function of
/// the words, not the same function.
pub fn version(words: &str) -> String {
	blake3::hash(words.as_bytes()).to_hex().to_string()
}

/// **The fold.** The set of facts, no clock, no arrival order: group by
/// note, order each note's writes by `(base, op, author)` — the doc's
/// `(base, op)` with the author-name tiebreak — and walk: a write whose
/// base matches the words standing applies to the main line, and every
/// other write becomes a conflict copy named `id~op` (the loser's op, so
/// every replica computes the same copy).
pub fn fold_notes(facts: &[Fact<NoteOp>]) -> NotesData {
	let mut groups: BTreeMap<&str, Vec<&Fact<NoteOp>>> = BTreeMap::new();
	for fact in facts {
		groups.entry(fact.op.id.as_str()).or_default().push(fact);
	}
	let mut notes: Vec<(String, String)> = Vec::new();
	for (id, mut writes) in groups {
		writes.sort_by(|a, b| {
			(a.op.base.as_deref(), a.op.op.as_str(), a.author.as_str()).cmp(&(
				b.op.base.as_deref(),
				b.op.op.as_str(),
				b.author.as_str(),
			))
		});
		let mut current: Option<String> = None;
		for fact in writes {
			let applies = match (&fact.op.base, &current) {
				// A create on nothing: the main line starts here.
				(None, None) => true,
				// An edit of the words standing: the main line moves on.
				(Some(base), Some(words)) => base == &version(words),
				// A create over a note that exists, or an edit of words
				// that were replaced: a copy, under the loser's own op.
				_ => false,
			};
			if applies {
				current = Some(fact.op.value.clone());
			} else {
				notes.push((format!("{}~{}", id, fact.op.op), fact.op.value.clone()));
			}
		}
		if let Some(words) = current {
			notes.push((id.to_owned(), words));
		}
	}
	notes.sort();
	NotesData { notes }
}

impl Fold for Notes {
	fn op_id(op: &NoteOp) -> String { op.op.clone() }

	fn fold(facts: &[Fact<NoteOp>]) -> NotesData { fold_notes(facts) }
}

impl Schema for Notes {
	const SERVICE: &'static str = "notes";
	type Data = NotesData;
	type Op = NoteOp;
	type Rows = NoteRows;

	fn rows_empty(rows: &NoteRows) -> bool { rows.put.is_empty() && rows.del.is_empty() }

	fn apply_rows(txn: &WriteTransaction, rows: &NoteRows) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut notes = txn.open_table(NOTES).map_err(|e| err(&e))?;
		for id in &rows.del {
			notes.remove(id.as_str()).map_err(|e| err(&e))?;
		}
		for (id, words) in &rows.put {
			notes
				.insert(id.as_str(), json(words)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		Ok(())
	}

	fn import(txn: &WriteTransaction, data: &NotesData) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut notes = txn.open_table(NOTES).map_err(|e| err(&e))?;
		// Replace, not merge: an import is a whole world, and a stale row
		// left behind would be a note nobody folded.
		let old: Vec<String> = notes
			.range::<&str>(..)
			.map_err(|e| err(&e))?
			.map(|row| row.map(|(k, _)| k.value().to_owned()).map_err(|e| err(&e)))
			.collect::<Result<_, _>>()?;
		for id in old {
			notes.remove(id.as_str()).map_err(|e| err(&e))?;
		}
		for (id, words) in &data.notes {
			notes
				.insert(id.as_str(), json(words)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let got = notes.len().map_err(|e| err(&e))?;
		if got != data.notes.len() as u64 {
			return Err(format!(
				"The import lost rows: notes holds {got}, the savefile said {}.",
				data.notes.len()
			));
		}
		Ok(())
	}

	fn export(txn: &ReadTransaction) -> Result<NotesData, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let notes = txn.open_table(NOTES).map_err(|e| err(&e))?;
		let mut data = NotesData::default();
		for row in notes.range::<&str>(..).map_err(|e| err(&e))? {
			let (k, v) = row.map_err(|e| err(&e))?;
			data.notes.push((
				k.value().to_owned(),
				serde_json::from_slice(v.value()).map_err(|e| err(&e))?,
			));
		}
		Ok(data)
	}

	fn tables() -> &'static [&'static str] { &["notes"] }

	fn table_len(txn: &ReadTransaction, name: &str) -> Result<u64, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		match name {
			"notes" => txn
				.open_table(NOTES)
				.map_err(|e| err(&e))?
				.len()
				.map_err(|e| err(&e)),
			_ => Err(format!("notes has no table named '{name}'")),
		}
	}

	fn cat(txn: &ReadTransaction, id: &str) -> Result<Option<serde_json::Value>, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let notes = txn.open_table(NOTES).map_err(|e| err(&e))?;
		match notes.get(id).map_err(|e| err(&e))? {
			Some(row) => serde_json::from_slice(row.value())
				.map(Some)
				.map_err(|e| err(&e)),
			None => Ok(None),
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn op(
		author: &str,
		op: &str,
		id: &str,
		value: &str,
		base: Option<&str>,
	) -> Fact<NoteOp> {
		Fact::new(author, NoteOp {
			op: op.into(),
			id: id.into(),
			value: value.into(),
			base: base.map(Into::into),
		})
	}

	#[test]
	fn a_base_matching_edit_applies_and_a_concurrent_one_becomes_a_copy() {
		let seed = "seed";
		let base = version(seed);
		let data = fold_notes(&[
			op("anna", "lusab_babad", "n", seed, None),
			op("anna", "babab_dabab", "n", "anna's", Some(&base)),
			op("john", "kajad_babab", "n", "john's", Some(&base)),
		]);
		assert_eq!(
			data.words("n"),
			Some("anna's"),
			"`babab` sorts before `kajad`"
		);
		assert_eq!(
			data.notes,
			vec![
				("n".to_owned(), "anna's".to_owned()),
				("n~kajad_babab".to_owned(), "john's".to_owned()),
			],
			"exactly one copy, named by the losing op"
		);
	}

	#[test]
	fn the_fold_is_a_function_of_the_set_not_the_slice() {
		let base = version("seed");
		let expected = fold_notes(&[
			op("anna", "lusab_babad", "n", "seed", None),
			op("anna", "babab_dabab", "n", "anna's", Some(&base)),
			op("john", "kajad_babab", "n", "john's", Some(&base)),
		]);
		for facts in [
			vec![
				op("john", "kajad_babab", "n", "john's", Some(&base)),
				op("anna", "babab_dabab", "n", "anna's", Some(&base)),
				op("anna", "lusab_babad", "n", "seed", None),
			],
			vec![
				op("anna", "babab_dabab", "n", "anna's", Some(&base)),
				op("john", "kajad_babab", "n", "john's", Some(&base)),
				op("anna", "lusab_babad", "n", "seed", None),
			],
		] {
			assert_eq!(fold_notes(&facts), expected);
		}
	}
}
