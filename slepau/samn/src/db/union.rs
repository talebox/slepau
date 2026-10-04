//! **The writer's door, and the carrier's** (`docs/family_services.md`,
//! "samn — the antenna keeps its pen"; `docs/replication.md`, "Facts and union").
//!
//! samn's dataset names one writer, so on the wire the union verb is a
//! mailbox and the carrying is cutover's
//! (`slepau/talebox/src/union.rs::deliver_held`) — there is no second lane
//! here. What this file owns is the standing a box holds facts under:
//! **the writer folds, a carrier does not.**
//!
//! - [`DB::absorb_facts`] on the writer adopts the facts, folds them and
//!   writes the rows — one durable transaction ([`adopt_facts`]) — then
//!   restates the schedule file. On a carrier it is the spine's
//!   [`Spine::apply_facts`](common::spine::Spine::apply_facts): the log
//!   takes the facts, and nothing servable moves.
//! - [`DB::become_writer`] is a writer flip's one call: the whole history
//!   this box already holds is replayed into the state it now serves.

use common::spine::Fact;

use super::{
	DB,
	spine::{Folded, Stamped, adopt_facts, rows_from},
};

impl DB {
	/// **Adopts a cargo of facts, as the box this box is.**
	///
	/// The writer's half is the plan's one transaction: the facts land, the
	/// log folds, and the rows are made to say what the fold says — then
	/// the schedule's file is restated with its own fsynced
	/// tmp-then-rename. A set already held lands nothing and leaves every
	/// answer exactly where it was.
	///
	/// A carrier's half is the hold: the facts land in the log (which is
	/// what a later writer flip replays) and **no served state moves** — a
	/// box that isn't the writer must not answer out of another's pen.
	///
	/// Refuses a box with no spine, because there is nowhere to put them:
	/// the caller keeps the cargo.
	pub fn absorb_facts(&mut self, facts: &[Fact<Stamped>]) -> Result<usize, String> {
		let Some(spine) = self.spine.clone() else {
			return Err(
				"This box has no samn spine, so there is nowhere to hold those facts.".into(),
			);
		};
		if !self.writer {
			return spine.apply_facts(facts);
		}
		let (landed, folded) = adopt_facts(&spine, facts)?;
		if landed > 0 {
			self.adopt_folded(folded);
			self.save_schedule();
		}
		Ok(landed)
	}

	/// **A writer flip**: this box is the writer from here on, and the whole
	/// history its log already holds becomes the state it serves — one fold,
	/// the rows written behind it, and the schedule file restated. Answers
	/// how many facts were replayed.
	pub fn become_writer(&mut self) -> Result<usize, String> {
		self.writer = true;
		let Some(spine) = self.spine.clone() else {
			return Err("This box has no samn spine, so there is no history to replay.".into());
		};
		let folded = spine.fold();
		spine.try_commit(rows_from(&folded), Vec::new(), &self.author, true)?;
		let held = spine.facts().len();
		self.adopt_folded(folded);
		self.save_schedule();
		Ok(held)
	}

	/// Installs the state the fold just answered, leaving every runtime
	/// field where the radio loop left it — runtime state is never
	/// persisted and never replayed.
	pub(crate) fn adopt_folded(&mut self, folded: Folded) {
		self.addresses = folded.addresses;
		self.node_ui_data = folded.node_ui_data;
		self.schedule_raw = folded.schedule_raw;
		self.schedule = self.schedule_raw.as_str().into();
	}
}

#[cfg(test)]
mod tests {
	use std::{fs, sync::Arc};

	use common::{
		spine::{Fact, FactKey, Proof},
		test_env::TmpDir,
	};

	use super::*;
	use crate::db::{
		DB, HQADDRESS,
		spine::{Folded, Op, Radio, Spine},
	};

	/// The name every fixture's facts are authored under — the antenna's
	/// box, in the record's spelling.
	const AUTHOR: &str = "ridif";
	const RAW: &str = "at 9am for hizig_dujig set light on";
	/// The seed behind every test spine's key — fixed, so a fact's proof is
	/// a function of the fact and not of the shell.
	const SEED: [u8; 32] = [7; 32];

	fn key() -> FactKey { FactKey::from_bytes(SEED) }

	/// A box with a spine attached and the test key installed — the shape a
	/// boot builds, with the process home's `node.k` out of the picture.
	fn box_at(test: &str, writer: bool) -> (TmpDir, DB) {
		let dir = TmpDir::new("samn_union", test);
		let spine = Arc::new(Spine::open(&dir.join("samn.spine.redb")).unwrap());
		spine.sign_facts_with(key());
		spine.import(&Folded::default()).unwrap();
		let mut db = DB::default();
		db.attach(spine, writer, AUTHOR);
		(dir, db)
	}

	/// The fact with `key`'s proof attached — what a signing spine mints
	/// and what its admission checks.
	fn signed(fact: Fact<Stamped>) -> Fact<Stamped> {
		let proof = Proof::sign(&key(), &fact.author, &fact.op).unwrap();
		fact.with_proof(proof)
	}

	/// The writer's own three words: a name, an address, a schedule.
	fn facts() -> Vec<Fact<Stamped>> {
		vec![
			signed(Fact::new(
				AUTHOR,
				Stamped::new(1, Op::NodeNamed {
					id: 16,
					name: "Kitchen".into(),
				}),
			)),
			signed(Fact::new(
				AUTHOR,
				Stamped::new(2, Op::AddressIssued {
					id: 16,
					address: HQADDRESS + 1,
					radio: Radio::Nrf24,
				}),
			)),
			signed(Fact::new(
				AUTHOR,
				Stamped::new(3, Op::ScheduleSet { raw: RAW.into() }),
			)),
		]
	}

	fn address_of(db: &DB, id: impl Into<u32>) -> Option<u16> {
		db.addresses.get_by_left(&id.into()).copied()
	}

	/// **A carrier adopts facts and folds nothing.** The log takes them —
	/// they are what a writer flip would replay — and the box serves none
	/// of them: no address, no name, no schedule file.
	#[test]
	fn a_carrier_holds_facts_and_folds_none_of_them() {
		let (dir, mut db) = box_at("carrier", false);
		assert_eq!(db.absorb_facts(&facts()).unwrap(), 3);
		assert_eq!(
			db.spine().unwrap().facts().len(),
			3,
			"the log took them all"
		);
		assert!(db.addresses.is_empty(), "and the served state did not");
		assert!(db.node_ui_data.is_empty());
		assert_eq!(db.schedule_raw, "");
		assert!(
			!dir.join("schedule.txt").exists(),
			"nor did a schedule file appear"
		);
	}

	/// **The writer folds the same facts**: the address and the name the
	/// facts carried are the served state, the register parses, and the
	/// file says what the register says.
	#[test]
	fn the_writer_folds_the_facts_it_adopts() {
		let (dir, mut db) = box_at("writer", true);
		db.restate_schedule(dir.join("schedule.txt"));

		assert_eq!(db.absorb_facts(&facts()).unwrap(), 3);
		assert_eq!(address_of(&db, 16u32), Some(HQADDRESS + 1));
		assert_eq!(db.node_ui_data.get(&16).unwrap().name, "Kitchen");
		assert_eq!(db.schedule.events.len(), 1, "the register parses");
		assert_eq!(fs::read_to_string(dir.join("schedule.txt")).unwrap(), RAW);
	}

	/// **A writer flip replays one history.** The box that held the facts
	/// as a carrier is the writer now; its first fold lands the same
	/// address and the same schedule the old writer served.
	#[test]
	fn a_writer_flip_replays_the_same_addresses_and_schedule() {
		let (_old_dir, mut old) = box_at("flip_old", true);
		let (dir, mut next) = box_at("flip_new", false);
		let facts = facts();
		assert_eq!(old.absorb_facts(&facts).unwrap(), 3);
		assert_eq!(next.absorb_facts(&facts).unwrap(), 3);

		next.restate_schedule(dir.join("schedule.txt"));
		assert!(next.addresses.is_empty(), "a carrier serves none of it");
		assert_eq!(next.become_writer().unwrap(), 3, "every fact replayed");

		assert_eq!(next.addresses, old.addresses, "one history, the addresses");
		assert_eq!(
			next.node_ui_data.get(&16).unwrap().name,
			old.node_ui_data.get(&16).unwrap().name
		);
		assert_eq!(next.schedule_raw, old.schedule_raw);
		assert_eq!(
			fs::read_to_string(dir.join("schedule.txt")).unwrap(),
			old.schedule_raw,
			"the file is restated on the new writer"
		);
	}

	/// **A re-delivery is a no-op**: the same cargo lands nothing, the log
	/// does not move, and the served state is byte for byte what it was.
	#[test]
	fn a_re_delivery_is_a_no_op() {
		let (dir, mut db) = box_at("redelivery", true);
		db.restate_schedule(dir.join("schedule.txt"));
		let facts = facts();
		assert_eq!(db.absorb_facts(&facts).unwrap(), 3);

		let before = fs::read_to_string(dir.join("schedule.txt")).unwrap();
		let name = db.node_ui_data.get(&16).unwrap().name.clone();
		assert_eq!(db.absorb_facts(&facts).unwrap(), 0, "nothing was new");
		assert_eq!(db.spine().unwrap().facts().len(), 3, "the log did not move");
		assert_eq!(address_of(&db, 16u32), Some(HQADDRESS + 1));
		assert_eq!(db.node_ui_data.get(&16).unwrap().name, name);
		assert_eq!(
			fs::read_to_string(dir.join("schedule.txt")).unwrap(),
			before
		);
	}

	/// A box with no spine cannot hold: the refusal is a sentence, not a
	/// silent no-op.
	#[test]
	fn a_box_with_no_spine_holds_nothing() {
		let mut db = DB::default();
		assert!(
			db.absorb_facts(&facts()).is_err(),
			"no spine, so nowhere to put the facts"
		);
	}
}
