//! A one-table [`Schema`] for the spine's own tests: notes under u64
//! keys, a two-verb op vocabulary, and a fold — the smallest thing that
//! exercises every seam a real service will.

use redb::{ReadTransaction, ReadableTableMetadata, TableDefinition, WriteTransaction};
use serde::{Deserialize, Serialize};

use super::{Fact, Fold, Schema, json};

const NOTES: TableDefinition<u64, &[u8]> = TableDefinition::new("notes");

pub struct Toy;

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ToyData {
	/// Sorted by id — the shape one range scan exports.
	pub notes: Vec<(u64, String)>,
}

impl ToyData {
	/// The fold: ops onto data — the boot half of a delta head.
	pub fn apply(&mut self, op: &ToyOp) {
		match op {
			ToyOp::Put { id, text } => {
				self.notes.retain(|(k, _)| k != id);
				self.notes.push((*id, text.clone()));
				self.notes.sort_by_key(|(k, _)| *k);
			},
			ToyOp::Del { id } => self.notes.retain(|(k, _)| k != id),
		}
	}
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ToyOp {
	Put { id: u64, text: String },
	Del { id: u64 },
}

#[derive(Default)]
pub struct ToyRows {
	pub put: Vec<(u64, String)>,
	pub del: Vec<u64>,
}

impl Fold for Toy {
	/// Toy's ops carry no author-minted id, so the op's own JSON is its name
	/// — injective within one build, which is all a test schema needs. A real
	/// schema mints an id (or names the op by its canonical bytes) the way
	/// `docs/replication.md` says: per author, stable across replicas.
	fn op_id(op: &ToyOp) -> String {
		serde_json::to_string(op).expect("a toy op serializes")
	}

	/// Facts onto data, in the canonical `(author, op id)` order the spine
	/// hands over. Used by the spine's own tests; the model fold a matrix
	/// cell proves convergence against lives in [`super::notes`].
	fn fold(facts: &[Fact<ToyOp>]) -> ToyData {
		let mut data = ToyData::default();
		for fact in facts {
			data.apply(&fact.op);
		}
		data
	}
}

impl Schema for Toy {
	const SERVICE: &'static str = "toy";
	type Data = ToyData;
	type Op = ToyOp;
	type Rows = ToyRows;

	fn rows_empty(rows: &ToyRows) -> bool { rows.put.is_empty() && rows.del.is_empty() }

	fn apply_rows(txn: &WriteTransaction, rows: &ToyRows) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut notes = txn.open_table(NOTES).map_err(|e| err(&e))?;
		for id in &rows.del {
			notes.remove(*id).map_err(|e| err(&e))?;
		}
		for (id, text) in &rows.put {
			notes
				.insert(*id, json(text)?.as_slice())
				.map_err(|e| err(&e))?;
		}
		Ok(())
	}

	fn import(txn: &WriteTransaction, data: &ToyData) -> Result<(), String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let mut notes = txn.open_table(NOTES).map_err(|e| err(&e))?;
		for (id, text) in &data.notes {
			notes
				.insert(*id, json(text)?.as_slice())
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

	fn export(txn: &ReadTransaction) -> Result<ToyData, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let notes = txn.open_table(NOTES).map_err(|e| err(&e))?;
		let mut data = ToyData::default();
		for row in notes.range::<u64>(..).map_err(|e| err(&e))? {
			let (k, v) = row.map_err(|e| err(&e))?;
			data.notes.push((
				k.value(),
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
			_ => Err(format!("toy has no table named '{name}'")),
		}
	}

	fn cat(txn: &ReadTransaction, id: &str) -> Result<Option<serde_json::Value>, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let Ok(id) = id.parse::<u64>() else {
			return Err(format!("'{id}' isn't an id I recognize."));
		};
		let notes = txn.open_table(NOTES).map_err(|e| err(&e))?;
		match notes.get(id).map_err(|e| err(&e))? {
			Some(row) => serde_json::from_slice(row.value())
				.map(Some)
				.map_err(|e| err(&e)),
			None => Ok(None),
		}
	}
}
