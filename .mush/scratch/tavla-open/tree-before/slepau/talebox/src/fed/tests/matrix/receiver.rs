//! Floor A, the live receiver: one fact crosses the real HTTP hop and both
//! boxes fold it the same (`docs/replication.md`, "Facts and union";
//! `docs/replication.md`, "Facts and union", C2).
//!
//! This module is the hop's landing spot. The shared scaffolding is
//! [`super`]'s (`Box_`, `mesh`, `Seat`); a cell here should prove the
//! *transport*, not a service's fold: two in-process boxes with real node
//! keys, a record naming one member-writable dataset, and the offer, the
//! want and the cargo all crossing a real [`crate::web::routes`] door.
//!
//! **The service is a model on purpose.** What stands in for chunk's or
//! auth's adapter is a [`NotesIntake`] over the model spine
//! (`common::spine::notes`), because the five rules, the conflict copies and
//! the row materialization are those services' own suites. What is under
//! test here is the seam the node owns: which lane a dataset takes, what
//! crosses, and whether a refusal keeps every fact on the carrier.
//!
//! Only the receiver carries the intake. [`common::node::Plane`] is one per
//! process, so two boxes in one process share one registry; the writer's
//! half of this cell is therefore a real spine and a real node key, driving
//! the same endpoints a [`crate::union::deliver_facts`] tick would.

use std::sync::Arc;

use axum::http::StatusCode;
use client::{
	journal::Outcome,
	union::{Cargo, Carried, Held, Landings, Offer, Took, Want},
};
use common::{
	blob::BlobKey,
	federation::{DatasetEntry, SignedDoc, Write},
	node::{Intake, Plane as NodePlane},
	spine::{
		Fact, Spine,
		facts::{FactKey, Proof},
		notes::{NoteOp, Notes, NotesData},
	},
};
use serde::Serialize;

use super::*;
use crate::{
	blob::Http,
	union::{cargo_path, offer_path},
	web::Dist,
};

// ── the model service ──────────────────────────────────────────────────

/// A real spine behind the facts face — the shape chunk's and auth's
/// adapters will wear, shrunk to one op type. It parses, verifies the proof,
/// checks the signer against the record in force, adopts and folds exactly
/// as the receiver's one call says, and knows nothing about HTTP.
struct NotesIntake {
	spine: Spine<Notes>,
	/// The record the endpoint fences with — what enrollment is read from,
	/// the way a real adapter reads `Plane::doc()`.
	doc: Arc<Doc>,
}

impl Intake for NotesIntake {
	fn seen(&self, _user: &str, _op: &str) -> bool { false }

	fn take(
		&self,
		_from: &str,
		_user: &str,
		_entry: &client::journal::Entry,
	) -> Result<Took, common::error::Error> {
		Err(common::error::Error::refused(
			"This pen folds facts; it doesn't take entries.",
		))
	}

	fn facts_held(&self) -> Option<Vec<Held>> { Some(self.spine.held()) }

	fn facts_cargo(&self, want: &[Held]) -> Option<Vec<serde_json::Value>> {
		Some(
			self
				.spine
				.cargo(want)
				.into_iter()
				.map(|fact| serde_json::to_value(fact).expect("a fact is JSON"))
				.collect(),
		)
	}

	fn adopt_facts(
		&self,
		facts: &[serde_json::Value],
	) -> Result<usize, common::error::Error> {
		let mut parsed = Vec::with_capacity(facts.len());
		for value in facts {
			let fact: Fact<NoteOp> = serde_json::from_value(value.clone()).map_err(|err| {
				common::error::Error::invalid(format!(
					"A fact for the notes spine didn't parse: {err}"
				))
			})?;
			// Verify before the spine, the order every adapter uses: a forged
			// fact is refused with the receiving face's own words, and so is a
			// perfectly signed fact from a box this record doesn't enroll.
			if let Some(proof) = &fact.proof {
				proof
					.verify(&fact.author, &fact.op)
					.map_err(common::error::Error::invalid)?;
				if self.doc.node_by_key(&proof.node).is_none() {
					return Err(common::error::Error::refused(
						"A fact's proof names a box this record doesn't enroll.",
					));
				}
			}
			parsed.push(fact);
		}
		let (landed, _fold) = self
			.spine
			.union_facts(&parsed)
			.map_err(common::error::Error::invalid)?;
		Ok(landed)
	}
}

/// One signed POST at the receiver's door, as the writer box.
async fn post(
	key: &BlobKey,
	addr: &str,
	path: &str,
	body: &impl Serialize,
) -> (StatusCode, Vec<u8>) {
	let auth = key.authorize("POST", path, pool::now_secs()).header();
	Http::fetch(
		addr,
		"POST",
		path,
		Some(auth),
		serde_json::to_vec(body).unwrap(),
	)
	.await
	.unwrap()
}

// ── the cell ───────────────────────────────────────────────────────────

/// **The live receiver.** Two boxes, one member-writable dataset named
/// `auth`, a note fact sealed by the writer's node key, and the offer, the
/// want and the cargo all crossing a real front door.
///
/// The assertions are C2's whole receiver story:
///
/// - the offer names the fact, and the receiver asks for exactly it;
/// - the cargo is adopted through `Intake::adopt_facts` — one call, one
///   landing per fact, all `Some`;
/// - both boxes fold the same state, fact for fact;
/// - a replayed cargo lands nothing new: `Duplicate` landings, an unmoved
///   log, an unmoved fold;
/// - a fact whose signer the record doesn't enroll refuses the whole
///   cargo, and the receiver's log does not move by one entry.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_live_receiver_adopts_a_fact_and_both_folds_agree() {
	// The receiver's door first: its address has to be in the record both
	// boxes accept before either opens one.
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let b_addr = format!("http://{}", listener.local_addr().unwrap());

	let (mut a, mut b) = (Box_::new("live_a"), Box_::new("live_b"));
	// One member-writable dataset, named after the service the endpoint
	// resolves it by. The default *is* member; the record says so out loud
	// so the lane under test is pinned rather than inherited.
	let signed = {
		let seats = vec![
			Seat {
				box_: &a,
				household: "north",
				addr: None,
				root: true,
			},
			Seat {
				box_: &b,
				household: "south",
				addr: Some(b_addr.as_str()),
				root: false,
			},
		];
		let mut doc: Doc = mesh(&seats, 1).parse().unwrap();
		doc.datasets.insert("auth".into(), DatasetEntry {
			write: Some(Write::Member),
			..Default::default()
		});
		SignedDoc::sign(&RootKey::from_bytes(ROOT), &doc).unwrap()
	};
	b.open(&signed);
	a.open(&signed);

	// The writer's log: one real fact, signed by the very node key the
	// record enrolls, exactly as a client write committed here would be.
	let sa: Spine<Notes> = Spine::open(&a.dir.join("notes.spine.redb")).unwrap();
	sa.import(&NotesData::default()).unwrap();
	let writer = FactKey::load(&a.node_key()).unwrap();
	let op = NoteOp {
		op: "babab_babab".into(),
		id: "n".into(),
		value: "the lake, at dusk".into(),
		base: None,
	};
	let fact =
		Fact::new("anna", op.clone()).with_proof(Proof::sign(&writer, "anna", &op).unwrap());
	assert_eq!(sa.apply_facts(&[fact]).unwrap(), 1);
	assert_eq!(sa.fold().words("n"), Some("the lake, at dusk"));

	// The receiver's log, and the door that reaches it.
	let sr: Spine<Notes> = Spine::open(&b.dir.join("notes.spine.redb")).unwrap();
	sr.import(&NotesData::default()).unwrap();
	let b_doc = b.node.as_ref().unwrap().doc().expect("the record B took");
	crate::fed::tests::plane();
	let intake = Arc::new(NotesIntake {
		spine: sr,
		doc: b_doc,
	});
	NodePlane::current()
		.expect("the one plane")
		.register_intake("auth", intake.clone());
	let door = Arc::new(crate::blob::Plane::new(
		b.node.as_ref().unwrap().fed.clone(),
		BlobKey::load(&b.node_key()).unwrap(),
		b.custody(false),
	));
	let router = crate::web::routes(Dist::Dir("web/dist".into()), None, Some(door));
	tokio::spawn(async move {
		axum::serve(
			listener,
			router.into_make_service_with_connect_info::<SocketAddr>(),
		)
		.await
		.ok();
	});
	let writer_key = BlobKey::load(&a.node_key()).unwrap();

	// ── the offer: what does the receiver lack? ──
	let offer = Offer {
		dataset: "auth".into(),
		held: sa.held(),
	};
	let (status, body) = post(&writer_key, &b_addr, &offer_path(), &offer).await;
	assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
	let want: Want = serde_json::from_slice(&body).unwrap();
	assert_eq!(
		want.want,
		vec![Held::new("anna", "babab_babab")],
		"the receiver asks for the fact it lacks"
	);
	assert!(want.known.is_empty(), "and it held nothing yet");

	// ── the cargo: one fact, JSON, adopted in one call ──
	let cargo: Cargo<serde_json::Value> = Cargo {
		dataset: "auth".into(),
		entries: sa
			.cargo(&want.want)
			.into_iter()
			.map(|fact| Carried {
				user: fact.author.clone(),
				entry: serde_json::to_value(&fact).unwrap(),
			})
			.collect(),
	};
	let (status, body) = post(&writer_key, &b_addr, &cargo_path(), &cargo).await;
	assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
	let landings: Landings = serde_json::from_slice(&body).unwrap();
	assert_eq!(landings.landings.len(), 1);
	assert!(
		landings.landings[0].outcome.is_some(),
		"the fact landed: {landings:?}"
	);
	assert_eq!(
		intake.spine.held(),
		sa.held(),
		"the receiver's log is the writer's log"
	);
	assert_eq!(
		intake.spine.fold(),
		sa.fold(),
		"one fact, one fold, two boxes"
	);

	// ── the replay: an ack and a fold that did not move ──
	let before = intake.spine.oplog_end();
	let (status, body) = post(&writer_key, &b_addr, &cargo_path(), &cargo).await;
	assert_eq!(status, StatusCode::OK);
	let landings: Landings = serde_json::from_slice(&body).unwrap();
	assert!(
		landings
			.landings
			.iter()
			.all(|l| l.outcome == Some(Outcome::Duplicate)),
		"a replay lands nothing new: {landings:?}"
	);
	assert_eq!(intake.spine.oplog_end(), before, "and appends nothing");
	assert_eq!(intake.spine.fold(), sa.fold(), "and the fold did not move");

	// ── the forged fact: the whole cargo refuses, nothing lands ──
	let stranger = FactKey::from_bytes([99u8; 32]);
	let forged_op = NoteOp {
		op: "lusab_babad".into(),
		id: "n".into(),
		value: "not anna's".into(),
		base: None,
	};
	let forged = Fact::new("anna", forged_op.clone())
		.with_proof(Proof::sign(&stranger, "anna", &forged_op).unwrap());
	let cargo = Cargo {
		dataset: "auth".into(),
		entries: vec![Carried {
			user: "anna".into(),
			entry: serde_json::to_value(&forged).unwrap(),
		}],
	};
	let (status, body) = post(&writer_key, &b_addr, &cargo_path(), &cargo).await;
	assert_eq!(status, StatusCode::OK);
	let landings: Landings = serde_json::from_slice(&body).unwrap();
	assert!(
		landings.landings.iter().all(|l| l.outcome.is_none()),
		"a forged fact refuses the whole cargo: {landings:?}"
	);
	assert_eq!(intake.spine.oplog_end(), before, "nothing landed");
	assert_eq!(intake.spine.fold(), sa.fold(), "and the fold did not move");
}
