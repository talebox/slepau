//! **vreji's spine** — the box's own record as facts, so a restore has a
//! shape to stand on (`docs/family_services.md`, "vreji — the box's own
//! record").
//!
//! ## The policy is box-local, and this module obeys it
//!
//! The activity log is the box's own: records are observations of this
//! box's traffic, read by this box's safety screen. There is **no
//! `[datasets.vreji]` row** and the union verb never offers it — [`crate::
//! relay`] says why its intake is not registered — exactly as `/var/log` is
//! not family data. What ships here is the vocabulary, the fold
//! ([`spine::VrejiSchema`]) and the materialization, with their tests, so a
//! restore of the box's own log has a shape and a future decision to
//! replicate has something to stand on.
//!
//! The records themselves stay sonnerie's. Sonnerie is the one store in the
//! tree with multi-process shared append (every slepau on the box appends
//! to it, each in its own process), and redb — the spine's home — is
//! single-process (`docs/persistence.md`, "The stores — one winner per
//! law"). So a running box does not move its logging onto this spine; this
//! is where a *restored* set of facts lands.
//!
//! ## Materialize, and why it is not one transaction
//!
//! Every other schema's receiver writes facts, fold and rows in one redb
//! transaction. vreji's state is sonnerie's, a different database: it
//! cannot join that transaction, and the plan says so out loud — "the
//! applied set lives in the spine of facts, because sonnerie is append-only
//! and cannot rewrite a row it holds". [`Relay::absorb_facts`] therefore
//! does the two halves in the only honest order: one redb transaction lands
//! the facts and folds (the fresh set is read out of the *same*
//! transaction), then one `CreateTx` per batch writes that fresh set under
//! each record's key. A crash in between leaves the log ahead of the
//! series, which is the direction that can be repaired — [`materialize`] is
//! the repair entry point and a re-delivery lands nothing because
//! `(author, op_id)` is already in the log.
//!
//! A materialized row is deliberately unreadable to the old readers: one
//! `s` column carrying the fact's canonical JSON, under the record's own
//! key and time. `RecordValues::parse` skips it (VREJI-3's rule: a foreign
//! row is a skip, never a panic), so nothing that reads the typed ip-log
//! mistakes a restored fact for an original observation — the spine is
//! where a fact reader goes.
//!
//! [`Relay::absorb_facts`]: crate::relay::Relay::absorb_facts

use std::path::{Path, PathBuf};

use chrono::{Duration, NaiveDateTime};
use common::spine::{Fact, FactKey, Fold};
use sonnerie::{CreateTx, record};

use self::spine::{Series, Spine, Stamped, VrejiSchema};

pub mod spine;

/// Where vreji's spine lives: beside the sonnerie log `DB_PATH_LOG` names,
/// so one folder holds the pair a human backs up or wipes — chunk's
/// `path` rule, over the one path vreji actually has.
pub fn path() -> Option<PathBuf> {
	common::sonnerie::log_dir().map(|dir| dir.with_file_name("vreji.spine.redb"))
}

/// Installs this box's fact key, when it has one, so every fact committed
/// from here on carries a proof (`docs/replication.md`, "Idempotence"). A `K_NODE`
/// in reach that is unreadable is neither shape — a keyless test spine or a
/// signing box — and is fatal, exactly as chunk's and auth's boot have it.
fn sign_facts(spine: &Spine) { sign_facts_at(spine, Path::new(pool::K_NODE.as_str())); }

/// [`sign_facts`] over one path, so the key-loading half is testable
/// without the process-wide `K_NODE` env var.
fn sign_facts_at(spine: &Spine, path: &Path) {
	match FactKey::load(path) {
		Ok(key) => spine.sign_facts_with(key),
		Err(pool::PoolError::NotFound(_)) => {},
		Err(e) => panic!("Couldn't load the node key at {path:?}: {e}"),
	}
}

/// Boots vreji's spine at `path`: opens it, signs with `K_NODE` when the
/// box has one, and writes the initialized marker on a fresh file. Mirrors
/// chunk's and auth's `boot`, with no recovery ladder — there is no
/// savefile to import, because the only state this spine has is its facts.
pub fn boot_at(path: &Path) -> Spine {
	let spine = Spine::open(path)
		.unwrap_or_else(|e| panic!("Couldn't open vreji's spine at {path:?}: {e}"));
	sign_facts(&spine);
	if !spine.initialized() {
		spine
			.import(&Series::default())
			.unwrap_or_else(|e| panic!("Couldn't initialize vreji's spine at {path:?}: {e}"));
	}
	spine
}

/// [`boot_at`] at the box's own path. Panics when `DB_PATH_LOG` is unset,
/// the same moment [`common::sonnerie::init`] would: a box that doesn't
/// know where its log goes cannot place the spine beside it.
pub fn boot() -> Spine {
	let path = path().unwrap_or_else(|| {
		panic!("DB_PATH_LOG isn't set, so vreji's spine has no folder to live beside.")
	});
	boot_at(&path)
}

/// **The fresh facts, into sonnerie, in one transaction** — one
/// `CreateTx` per batch, under each record's key and time.
///
/// The caller passes exactly the facts the log just admitted: the union
/// receiver reads them out of its own write transaction
/// (`Spine::union_facts_with`), so an `(author, op_id)` already in the log
/// never reaches here, and a replay writes nothing. This is also the repair
/// entry point for the crash between the log's commit and this one — pass
/// the facts the fold names that the series lacks.
///
/// Sonnerie wants keys ascending and, per key, times strictly increasing
/// inside one transaction, so the batch is sorted by `(key, at, op_id)` and
/// a same-key tie is nudged one nanosecond — the record's time is a
/// second, so no reader can see the nudge. The row itself is the fact's
/// canonical JSON in a single `s` column: a foreign row to every typed
/// reader, which is the point ([module docs](self)).
pub fn materialize(facts: &[Fact<Stamped>], dir: &Path) -> Result<usize, String> {
	if facts.is_empty() {
		return Ok(0);
	}
	let mut rows: Vec<(&Fact<Stamped>, String)> = facts
		.iter()
		.map(|fact| (fact, VrejiSchema::op_id(&fact.op)))
		.collect();
	rows.sort_by(|(a, a_id), (b, b_id)| {
		a.op
			.record
			.key
			.cmp(&b.op.record.key)
			.then(a.op.record.at.cmp(&b.op.record.at))
			.then(a_id.cmp(b_id))
	});

	let written = rows.len();
	let mut txn =
		CreateTx::new(dir).map_err(|e| format!("Couldn't open the log at {dir:?}: {e}"))?;
	let mut last: Option<(String, NaiveDateTime)> = None;
	for (fact, _) in rows {
		let key = fact.op.record.key.as_str();
		let mut at = at_of(fact.op.record.at)?;
		if let Some((prev_key, prev_at)) = &last
			&& prev_key == key
			&& at <= *prev_at
		{
			at = *prev_at + Duration::nanoseconds(1);
		}
		let body = serde_json::to_string(fact).map_err(|e| e.to_string())?;
		txn
			.add_record(key, at, record(body))
			.map_err(|e| format!("Couldn't add a '{}' record: {e}", fact.op.record.key))?;
		last = Some((key.to_owned(), at));
	}
	txn
		.commit()
		.map_err(|e| format!("Couldn't commit vreji's records: {e}"))?;
	Ok(written)
}

/// A record's seconds as a sonnerie timestamp. Out of range is a refusal,
/// not a panic: the fact came off a wire and a human may have written it,
/// and a `u64` cast straight to `i64` would wrap a hostile time into a
/// plausible one decades off.
fn at_of(at: u64) -> Result<NaiveDateTime, String> {
	let secs = i64::try_from(at)
		.map_err(|_| format!("A record's time ({at}) isn't a time a log can hold."))?;
	chrono::DateTime::from_timestamp(secs, 0)
		.map(|t| t.naive_utc())
		.ok_or_else(|| format!("A record's time ({at}) isn't a time a log can hold."))
}

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;

	use super::{spine::LogRecord, *};

	fn tmp(test: &str) -> TmpDir { TmpDir::new("vreji_db", test) }

	fn record(key: &str, at: u64) -> LogRecord {
		LogRecord {
			key: key.into(),
			at,
			ip: "10.0.0.1".into(),
			user: None,
			id: None,
			bytes: None,
			subject: None,
		}
	}

	fn fact(author: &str, counter: u64, key: &str, at: u64) -> Fact<Stamped> {
		Fact::new(author, Stamped::new(counter, record(key, at)))
	}

	/// Boot opens, initializes and signs (or stays keyless where the test
	/// process has no `K_NODE`), and the fresh spine folds to nothing.
	#[test]
	fn boot_opens_and_initializes_a_spine() {
		let dir = tmp("boot");
		let spine = boot_at(&dir.join("vreji.spine.redb"));
		assert!(spine.initialized());
		assert!(spine.fold().is_empty());
	}

	/// **The box key rides boot** (`docs/replication.md`, "Idempotence"): with a
	/// `K_NODE` in reach the spine signs what it commits and refuses an
	/// unsigned fact, which is the production shape the keyless tests
	/// deliberately do not cover.
	#[test]
	fn boot_signs_with_the_node_key_when_one_is_there() {
		let dir = tmp("signed");
		let key = dir.join("node.k");
		std::fs::write(&key, [7_u8; 32]).unwrap();
		let spine = Spine::open(&dir.join("vreji.spine.redb")).unwrap();
		sign_facts_at(&spine, &key);

		spine
			.try_commit(
				(),
				vec![Stamped::new(1, record("auth_login", 100))],
				"north",
				true,
			)
			.unwrap();
		assert!(
			spine.facts()[0].proof.is_some(),
			"a fact this spine commits carries the box's proof"
		);
		let err = spine
			.apply_facts(&[fact("south", 1, "auth_login", 200)])
			.expect_err("a signing spine refuses an unsigned fact");
		assert!(err.contains("carries no proof"), "{err}");
	}

	/// **One transaction, two rows at the same key and second** — sonnerie
	/// refuses a same-key time that doesn't strictly increase, so the tie is
	/// nudged a nanosecond and both records land; each still reads back at
	/// the second it was recorded at, and neither is a typed row.
	#[test]
	fn a_same_key_tie_still_lands() {
		let dir = tmp("tie");
		std::fs::write(dir.join("main"), "").unwrap();
		let facts = vec![
			fact("north", 1, "auth_login", 100),
			fact("north", 2, "auth_login", 100),
		];
		assert_eq!(materialize(&facts, &dir).unwrap(), 2);

		let reader = sonnerie::DatabaseReader::new(&dir).unwrap();
		let rows: Vec<sonnerie::Record> = reader.get("auth_login").into_iter().collect();
		assert_eq!(rows.len(), 2, "both facts are in the series");
		let mut counters: Vec<u64> = rows
			.iter()
			.map(|row| {
				assert!(
					common::vreji::RecordValues::parse(row).is_none(),
					"VREJI-3: a fact is not a typed observation"
				);
				let fact: Fact<Stamped> = serde_json::from_str(&row.get::<String>(0)).unwrap();
				fact.op.counter
			})
			.collect();
		counters.sort();
		assert_eq!(counters, vec![1, 2]);
		let seconds: Vec<u64> = rows
			.iter()
			.map(|row| row.timestamp_nanos() as u64 / 1_000_000_000)
			.collect();
		assert_eq!(seconds, vec![100, 100], "the nudge is a nanosecond");
	}
}
