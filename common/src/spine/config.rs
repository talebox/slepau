//! The config table's other half — what the CLI's `config` verb and a
//! schema's row batches need beyond `config_get`/`config_put`: a
//! listing, a delete inside a caller's transaction, and the core's
//! reserved keys.
//!
//! A child of the core on purpose: the table definition and the handle
//! stay private to `spine`, and this is the one other place that touches
//! them.

use redb::{ReadableDatabase, ReadableTable, WriteTransaction};
use serde_json::Value;

use super::{CONFIG, K_CHECKPOINTS, K_INITIALIZED, K_NEXT_SEQ, Schema, Spine};

/// The core's own keys — bookkeeping, never a knob. The CLI lists them
/// and refuses to set or unset them; a schema never names them.
pub const RESERVED: [&str; 3] = [K_INITIALIZED, K_NEXT_SEQ, K_CHECKPOINTS];

/// Is `key` one of the core's own?
pub fn is_reserved(key: &str) -> bool { RESERVED.contains(&key) }

impl<S: Schema> Spine<S> {
	/// Every config row in key order, parsed — the CLI's `config`
	/// listing. A row that isn't JSON (nothing writes one) shows as the
	/// string of its bytes rather than hiding.
	pub fn config_ls(&self) -> Result<Vec<(String, Value)>, String> {
		let err = |e: &dyn std::fmt::Display| e.to_string();
		let txn = self.db.begin_read().map_err(|e| err(&e))?;
		let table = match txn.open_table(CONFIG) {
			Ok(v) => v,
			Err(redb::TableError::TableDoesNotExist(_)) => return Ok(Vec::new()),
			Err(e) => return Err(err(&e)),
		};
		let mut out = Vec::new();
		for row in table.range::<&str>(..).map_err(|e| err(&e))? {
			let (k, v) = row.map_err(|e| err(&e))?;
			let value = serde_json::from_slice(v.value()).unwrap_or_else(|_| {
				Value::String(String::from_utf8_lossy(v.value()).into_owned())
			});
			out.push((k.value().to_owned(), value));
		}
		Ok(out)
	}
}

/// Drops one config row inside a caller's write transaction — a schema's
/// `apply_rows` taking a knob back to the code default in the same commit
/// as the op that says so. Answers whether the row was there.
pub fn config_del_txn(txn: &WriteTransaction, key: &str) -> Result<bool, String> {
	let err = |e: &dyn std::fmt::Display| e.to_string();
	let mut table = txn.open_table(CONFIG).map_err(|e| err(&e))?;
	Ok(table.remove(key).map_err(|e| err(&e))?.is_some())
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;
	use crate::{
		spine::toy::{Toy, ToyData},
		test_env::TmpDir,
	};

	/// The listing shows every row — the core's and the service's — and a
	/// delete inside a caller's transaction takes exactly the one it's
	/// told to, leaving the core's marker where it was.
	#[test]
	fn the_listing_shows_every_row_and_a_txn_delete_takes_one() {
		let dir = TmpDir::new("common_spine", "config_ls");
		let spine = Spine::<Toy>::open(&dir.join("spine.redb")).unwrap();
		spine.import(&ToyData::default()).unwrap();
		spine.config_put("allow_things", &true).unwrap();

		let rows = spine.config_ls().unwrap();
		assert_eq!(rows, vec![
			("allow_things".to_string(), json!(true)),
			("initialized".to_string(), json!(true)),
		]);
		assert!(is_reserved("initialized") && is_reserved("checkpoints"));
		assert!(!is_reserved("allow_things"));

		let txn = spine.db.begin_write().unwrap();
		assert!(config_del_txn(&txn, "allow_things").unwrap());
		assert!(!config_del_txn(&txn, "never_was").unwrap());
		txn.commit().unwrap();
		assert_eq!(spine.config_get::<bool>("allow_things"), None);
		assert!(spine.initialized(), "the marker never went anywhere");
	}
}
