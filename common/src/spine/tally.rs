//! A one-map [`Schema`] for the spine's *base* tests: a running tally per
//! key, whose fold is a pure sum — so a fold over a base is exactly the
//! base plus the tail, and the engine's checkpoint/trim/restore seams can
//! be exercised without a slepau.
//!
//! [`Toy`](super::toy) is the same size and *cannot* fold over a base
//! ([`Fold::fold_over`]'s default), which is one half of the engine's
//! tests; this is the other half. It is a model, not a service: no deletes,
//! no history, no sharing.

use std::collections::BTreeMap;

use redb::{ReadTransaction, ReadableTableMetadata, TableDefinition, WriteTransaction};
use serde::{Deserialize, Serialize};

use super::{Fact, Fold, Schema, json};

const COUNTS: TableDefinition<&str, &[u8]> = TableDefinition::new("counts");

pub struct Tally;

/// The fold's whole state: one signed count per key. Zero entries are kept
/// (an add and its negative land as `0`, not as an absence), so the map is
/// a function of the fact multiset and nothing else.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct TallyData {
	pub counts: BTreeMap<String, i64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TallyOp {
	/// Adds `by` — which may be negative — to `key`.
	Add { key: String, by: i64 },
}

#[derive(Default)]
pub struct TallyRows {
	pub put: Vec<(String, i64)>,
	pub del: Vec<String>,
}

impl TallyData {
	/// One op onto the tally — the shared half of [`Fold::fold`] and
	/// [`Fold::fold_over`].
	fn apply(&mut self, op: &TallyOp) {
		match op {
			TallyOp::Add { key, by } => {
				*self.counts.entry(key.clone()).or_default() += by;
			},
		}
	}
}

impl Fold for Tally {
	fn op_id(op: &TallyOp) -> String {
		serde_json::to_string(op).expect("a tally op serializes")
	}

	fn fold(facts: &[Fact<TallyOp>]) -> TallyData {
		let mut data = TallyData::default();
		for fact in facts {
			data.apply(&fact.op);
		}
		data
	}

	/// The base plus the tail, exactly: addition is associative, so the
	/// whole log's tally is the base's tally with every tail fact on top.
	fn fold_over(base: &TallyData, tail: &[Fact<TallyOp>]) -> Option<TallyData> {
		let mut data = base.clone();
		for fact in tail {
			data.apply(&fact.op);
		}
		Some(data)
	}
}

impl Schema for Tally {
	const SERVICE: &'static str = "tally";
	type Data = TallyData;
	type Op = TallyOp;
	type Rows = TallyRows;

	fn rows_empty(rows: &TallyRows) -> bool { rows.put.is_empty() && rows.del.is_empty() }

	fn apply_rows(txn: &WriteTransaction, rows: &TallyRows) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut counts = txn.open_table(COUNTS).map_err(|e| err(&e))?;
		for key in &rows.del {
			counts.remove(key.as_str()).map_err(|e| err(&e))?;
		}
		for (key, value) in &rows.put {
			counts
				.insert(key.as_str(), json(value)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		Ok(())
	}

	fn import(txn: &WriteTransaction, data: &TallyData) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut counts = txn.open_table(COUNTS).map_err(|e| err(&e))?;
		for (key, value) in &data.counts {
			counts
				.insert(key.as_str(), json(value)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		let got = counts.len().map_err(|e| err(&e))?;
		if got != data.counts.len() as u64 {
			return Err(format!(
				"The import lost rows: counts holds {got}, the savefile said {}.",
				data.counts.len()
			));
		}
		Ok(())
	}

	fn export(txn: &ReadTransaction) -> Result<TallyData, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let counts = txn.open_table(COUNTS).map_err(|e| err(&e))?;
		let mut data = TallyData::default();
		for row in counts.range::<&str>(..).map_err(|e| err(&e))? {
			let (k, v) = row.map_err(|e| err(&e))?;
			data.counts.insert(
				k.value().to_owned(),
				serde_json::from_slice(v.value()).map_err(|e| err(&e))?,
			);
		}
		Ok(data)
	}

	fn tables() -> &'static [&'static str] { &["counts"] }

	fn table_len(txn: &ReadTransaction, name: &str) -> Result<u64, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		match name {
			"counts" => txn
				.open_table(COUNTS)
				.map_err(|e| err(&e))?
				.len()
				.map_err(|e| err(&e)),
			_ => Err(format!("tally has no table named '{name}'")),
		}
	}

	fn cat(txn: &ReadTransaction, id: &str) -> Result<Option<serde_json::Value>, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let counts = txn.open_table(COUNTS).map_err(|e| err(&e))?;
		match counts.get(id).map_err(|e| err(&e))? {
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

	fn add(author: &str, key: &str, by: i64) -> Fact<TallyOp> {
		Fact::new(author, TallyOp::Add {
			key: key.into(),
			by,
		})
	}

	/// The property the engine's base path rests on, in miniature: a split
	/// of the fact universe folds the same either way.
	#[test]
	fn fold_over_is_the_fold_of_prefix_and_tail() {
		let prefix = vec![add("anna", "a", 2), add("john", "b", 1)];
		let tail = vec![add("anna", "a", -1), add("john", "a", 5)];
		let all: Vec<Fact<TallyOp>> = prefix.iter().chain(&tail).cloned().collect();

		let base = Tally::fold(&prefix);
		let expected = Tally::fold(&all);
		assert_eq!(Tally::fold_over(&base, &tail), Some(expected.clone()));
		// …and the reverse split answers the other way around
		let tail_over = Tally::fold(&tail);
		assert_eq!(
			Tally::fold_over(&tail_over, &prefix),
			Some(expected),
			"a fold-over is a function of base and tail, not of which is newer"
		);
	}
}
