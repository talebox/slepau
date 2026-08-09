//! The camping trip, as assertions: what a stage takes, what it still
//! refuses, and the two things it must never do.

use std::{
	fs,
	path::{Path, PathBuf},
	sync::{
		atomic::{AtomicBool, AtomicU32, Ordering},
		Arc,
	},
};

use client::{
	demote::{CanonView, Landing, Replay},
	secret::DeviceKey,
};
use pool::release::RootKey;

use super::*;
use crate::{
	federation::{DatasetEntry, Fed, NodeEntry, CAP_MEMBER},
	fenced::Fence,
	socket::SocketMessage,
};

// ── scaffolding ────────────────────────────────────────────────────────

static N: AtomicU32 = AtomicU32::new(0);

struct TmpDir(PathBuf);
impl std::ops::Deref for TmpDir {
	type Target = Path;
	fn deref(&self) -> &Path { &self.0 }
}
impl Drop for TmpDir {
	fn drop(&mut self) { fs::remove_dir_all(&self.0).ok(); }
}

fn tmp(what: &str) -> TmpDir {
	let n = N.fetch_add(1, Ordering::SeqCst);
	let dir = std::env::temp_dir().join(format!("stage-{what}-{}-{n}", std::process::id()));
	fs::remove_dir_all(&dir).ok();
	fs::create_dir_all(&dir).unwrap();
	TmpDir(dir)
}

fn key(byte: u8) -> [u8; 32] { [byte; 32] }
fn root() -> RootKey { RootKey::from_bytes([7u8; 32]) }

/// The Pi in the glovebox (us) and the house box that owns the notes.
fn campsite() -> (Doc, String, String) {
	let pi = Doc::node_name(&key(1));
	let home = Doc::node_name(&key(2));
	let mut doc = Doc::bootstrap(&pi, key(1), "trip");
	doc.nodes.insert(home.clone(), NodeEntry {
		addrs: vec!["https://home.example:4000".into()],
		node_pk: key(2),
		household: "home".into(),
		caps: [CAP_MEMBER].iter().map(|c| c.to_string()).collect(),
		weight: 1,
		pin: vec![],
	});
	// `tuvok/chunk`, pinned onto the Pi before the trip, owned by home.
	let dataset = format!("{home}/chunk");
	doc.datasets.insert(dataset, DatasetEntry {
		owner: home.clone(),
		policy: None,
	});
	(doc, pi, home)
}

/// Every input [`decide`] has, so a test can vary exactly one.
fn ask<'a>(doc: &'a Doc, dataset: &'a str, me: &'a str) -> Ask<'a> {
	Ask {
		doc: Some(doc),
		dataset,
		me,
		write: true,
		journaled: true,
		owner_reachable: false,
		enabled: true,
	}
}

// ── the decision, exhaustively ─────────────────────────────────────────

/// Who the doc says owns the dataset under test.
#[derive(Clone, Copy, Debug)]
enum Owner {
	Me,
	Elsewhere,
	Nobody,
}

#[test]
fn the_three_valued_verdict_over_its_whole_input_space() {
	let (doc, pi, home) = campsite();
	let mine = format!("{pi}/chunk");
	let theirs = format!("{home}/chunk");

	for owner in [Owner::Me, Owner::Elsewhere, Owner::Nobody] {
		let dataset = match owner {
			Owner::Me => mine.as_str(),
			Owner::Elsewhere => theirs.as_str(),
			// The one deliberately global unprefixed dataset: nobody owns it,
			// so it is writable everywhere and never reaches the stage.
			Owner::Nobody => "auth",
		};
		for write in [false, true] {
			for journaled in [false, true] {
				for owner_reachable in [false, true] {
					for enabled in [false, true] {
						let got = decide(Ask {
							doc: Some(&doc),
							dataset,
							me: &pi,
							write,
							journaled,
							owner_reachable,
							enabled,
						});
						// Written out independently of the implementation, in the
						// order the module docs state the rule.
						let want = if !write {
							Verdict::Write
						} else {
							match owner {
								Owner::Me | Owner::Nobody => Verdict::Write,
								Owner::Elsewhere if owner_reachable || !enabled || !journaled => {
									Verdict::Fenced(Fenced {
										dataset: dataset.into(),
										owner: home.clone(),
										addrs: vec!["https://home.example:4000".into()],
									})
								},
								Owner::Elsewhere => Verdict::Staged {
									owner: home.clone(),
								},
							}
						};
						assert_eq!(
							got, want,
							"owner={owner:?} write={write} journaled={journaled} \
							 reachable={owner_reachable} enabled={enabled}"
						);
					}
				}
			}
		}
	}
}

#[test]
fn a_read_is_served_by_every_posture() {
	let (doc, pi, home) = campsite();
	let dataset = format!("{home}/chunk");
	assert_eq!(
		decide(Ask {
			write: false,
			..ask(&doc, &dataset, &pi)
		}),
		Verdict::Write,
		"a stage is still a full verified replica; refusing reads would turn a \
		 campsite into an outage"
	);
}

#[test]
fn a_reachable_owner_is_asked_never_staged_for() {
	let (doc, pi, home) = campsite();
	let dataset = format!("{home}/chunk");
	assert!(decide(ask(&doc, &dataset, &pi)).is_staged());
	let v = decide(Ask {
		owner_reachable: true,
		..ask(&doc, &dataset, &pi)
	});
	assert!(!v.is_staged());
	assert!(
		matches!(v, Verdict::Fenced(_)),
		"staging past a live owner would be inventing a partition, and two \
		 writers on one dataset is the failure this whole design prevents"
	);
}

#[test]
fn stage_mode_off_is_chapter_three_byte_for_byte() {
	let (doc, pi, home) = campsite();
	let dataset = format!("{home}/chunk");
	let v = decide(Ask {
		enabled: false,
		..ask(&doc, &dataset, &pi)
	});
	assert_eq!(v.owner(), Some(home.as_str()));
	assert!(
		matches!(v, Verdict::Fenced(_)),
		"a box does not silently start accepting writes it has no authority for"
	);
}

#[test]
fn a_write_that_cannot_be_replayed_is_not_staged() {
	let (doc, pi, home) = campsite();
	let dataset = format!("{home}/chunk");
	let v = decide(Ask {
		journaled: false,
		..ask(&doc, &dataset, &pi)
	});
	assert!(
		matches!(v, Verdict::Fenced(_)),
		"no op id means the owner's dedupe has nothing to match on, so a \
		 retried reunion would double the write — accepting it would be the \
		 silent loss promise 2 refuses, dressed up as helpfulness"
	);
}

#[test]
fn a_federation_of_zero_stages_nothing_because_it_fences_nothing() {
	let v = decide(Ask {
		doc: None,
		dataset: "chunk",
		me: "",
		write: true,
		journaled: true,
		owner_reachable: false,
		enabled: true,
	});
	assert_eq!(v, Verdict::Write, "chapter 2, byte for byte");
}

// ── the load-bearing refusal, on this side of it ───────────────────────

#[test]
fn a_stage_never_claims_ownership() {
	let dir = tmp("ownership");
	let (doc, pi, home) = campsite();
	let dataset = format!("{home}/chunk");
	let mut journal = StageJournal::open(&*dir).unwrap();

	// A week at the campsite: forty writes taken on home's behalf.
	for i in 0..40 {
		let v = decide(ask(&doc, &dataset, &pi));
		assert_eq!(
			v,
			Verdict::Staged {
				owner: home.clone()
			},
			"write {i} — accepting writes never turns into holding the pen"
		);
		journal
			.accept_write(
				"john",
				&format!("op{i:03}"),
				"chunks/babab-babab/value",
				"hi",
				None,
				None,
				None,
				None,
			)
			.unwrap();
	}

	// The doc is the only thing that says who owns what, and nothing above
	// touched it. There is deliberately no API here that could.
	assert_eq!(doc.owner_of(&dataset), Some(home.as_str()));
	assert!(!doc.writable_by(&dataset, &pi));
	assert_eq!(
		decide(ask(&doc, &dataset, &pi)),
		Verdict::Staged {
			owner: home.clone()
		},
		"forty accepted writes later, this node still holds no pen"
	);

	// And the moment the WAN is back, the answer is "go ask the owner" —
	// not "I have been writing this for a week, so it's mine now".
	assert!(matches!(
		decide(Ask {
			owner_reachable: true,
			..ask(&doc, &dataset, &pi)
		}),
		Verdict::Fenced(_)
	));
}

// ── the switch ─────────────────────────────────────────────────────────

#[test]
fn stage_mode_is_off_unless_a_human_says_so() {
	for off in [
		None,
		Some(""),
		Some("0"),
		Some("off"),
		Some("false"),
		Some("no"),
	] {
		assert!(!enabled_in(off), "{off:?} is not a human electing a stage");
	}
	for on in [
		Some("1"),
		Some("on"),
		Some("true"),
		Some("yes"),
		Some("please"),
	] {
		assert!(enabled_in(on), "{on:?} turns it on");
	}
}

#[test]
fn a_stage_with_no_wire_knowledge_stages_nothing() {
	// `Everyone` is the default: every node is up, so every foreign write
	// is fenced to its owner. Safe is the right way for that fact to be
	// missing.
	assert!(Stage::on().reachable("kilim"));
	assert!(Stage::off().reachable("kilim"));
}

/// **The one wiring site, pinned.** A stage is only ever more than a
/// warning because [`crate::node::Plane`] carries the wire's knowledge of
/// who is down into the fence every carried service takes.
///
/// The plane is *built* here and never installed: [`crate::node::Plane::install`]
/// is a process-wide `OnceLock`, so an install in a unit test leaks into
/// every other test in this binary.
#[test]
fn a_plane_hands_its_stage_the_wires_reachability() {
	struct Gone;
	impl Reach for Gone {
		fn reachable(&self, _node: &str) -> bool { false }
	}

	let bare = crate::node::Plane::new(crate::wire::WireHandle::new(), None);
	assert!(
		bare.stage().reachable("kilim"),
		"a plane nobody handed the wire to says everyone is up, which fences"
	);
	let wired = crate::node::Plane::new(crate::wire::WireHandle::new(), None)
		.reaching(Arc::new(Gone));
	assert!(
		!wired.stage().reachable("kilim"),
		"and once it has, a peer the wire counted down reads as down \u{2014} \
		 which is the whole difference between a stage and a fence"
	);
}

#[test]
fn the_wan_coming_back_changes_the_answer_without_a_restart() {
	let dir = tmp("wan");
	let (doc, _pi, home) = campsite();
	let dataset = format!("{home}/chunk");
	let fed = Arc::new(Fed::open(&*dir, root().public()).unwrap().as_node(key(1)));
	fed.sign(&root(), &doc).unwrap();

	let up = Arc::new(AtomicBool::new(false));
	let seen = up.clone();
	let fence = Fence::of(fed, &dataset)
		.with_stage(Stage::on().reaching(move |_node| seen.load(Ordering::SeqCst)));

	let write = SocketMessage {
		resource: "chunks/babab-babab/value".into(),
		value: Some("# Packing list\n".into()),
		op: Some("babab".into()),
		..Default::default()
	};

	assert_eq!(
		fence.verdict_socket(&write),
		Verdict::Staged {
			owner: home.clone()
		},
		"no WAN: the Pi takes it"
	);
	up.store(true, Ordering::SeqCst);
	assert!(
		matches!(fence.verdict_socket(&write), Verdict::Fenced(_)),
		"reachability is asked per call, so the drive home needs no restart"
	);
}

#[test]
fn the_doors_that_cannot_journal_are_unchanged() {
	let dir = tmp("doors");
	let (doc, _, home) = campsite();
	let dataset = format!("{home}/chunk");
	let fed = Arc::new(Fed::open(&*dir, root().public()).unwrap().as_node(key(1)));
	fed.sign(&root(), &doc).unwrap();
	let fence = Fence::of(fed, &dataset).with_stage(Stage::on());

	// `check`/`check_socket` are `verdict` with `journaled: false`, so an
	// HTTP `PUT /chunks` at a stage is refused and told where the pen went.
	assert_eq!(fence.check(true).unwrap_err().owner, home);
	fence.check(false).unwrap();
	fence
		.check_socket(&SocketMessage {
			resource: "chunks/babab-babab/value".into(),
			value: Some("hi".into()),
			..Default::default()
		})
		.unwrap_err();
}

// ── the journal ────────────────────────────────────────────────────────

fn wrote(journal: &mut StageJournal, user: &str, op: &str, id: &str, value: &str) {
	journal
		.accept_write(
			user,
			op,
			&format!("chunks/{id}/value"),
			value,
			None,
			None,
			None,
			None,
		)
		.unwrap();
}

#[test]
fn a_staged_write_survives_a_reboot_at_the_campsite() {
	let dir = tmp("reboot");
	{
		let mut journal = StageJournal::open(&*dir).unwrap();
		wrote(
			&mut journal,
			"john",
			"babab",
			"babab-babab",
			"# Packing list\n",
		);
		wrote(&mut journal, "nina", "dabab", "dabab-dabab", "# Firewood\n");
	}
	// The power bank dies. Nobody calls a recovery path, because opening
	// the directory *is* the recovery path.
	let journal = StageJournal::open(&*dir).unwrap();
	assert_eq!(journal.users(), vec!["john", "nina"]);
	assert_eq!(journal.pending_count(), 2);
	assert!(journal.is_pending("john", "chunks/babab-babab/value"));
	assert!(!journal.is_pending("john", "chunks/dabab-dabab/value"));
	assert_eq!(journal.tail("john")[0].value, "# Packing list\n");
}

#[test]
fn one_journal_per_camper() {
	let dir = tmp("campers");
	let mut journal = StageJournal::open(&*dir).unwrap();
	wrote(&mut journal, "john", "babab", "babab-babab", "hi");
	wrote(&mut journal, "nina", "dabab", "dabab-dabab", "hi");
	assert!(dir.join("john.journal").is_file());
	assert!(dir.join("nina.journal").is_file());
	assert_eq!(
		journal.pending("john"),
		vec!["chunks/babab-babab/value".to_string()],
		"a camper's tail is theirs; a replay under someone else's name would \
		 be one camper's notes landing as another's"
	);
}

#[test]
fn a_name_that_cannot_be_a_file_is_an_error_not_a_normalization() {
	let dir = tmp("names");
	let mut journal = StageJournal::open(&*dir).unwrap();
	for bad in ["../root", "a/b", "John", ""] {
		assert!(
			journal
				.accept_write(bad, "babab", "chunks/x/value", "hi", None, None, None, None)
				.is_err(),
			"'{bad}' silently becoming another user's journal is one camper's \
			 notes replaying as another's"
		);
	}
}

#[test]
fn forty_edits_to_one_note_are_one_write_home() {
	let dir = tmp("coalesce");
	let mut journal = StageJournal::open(&*dir).unwrap();
	for i in 0..40 {
		wrote(
			&mut journal,
			"john",
			&format!("op{i:03}"),
			"babab-babab",
			&format!("v{i}"),
		);
	}
	let plan = journal.plan("john", &CanonView::new());
	assert_eq!(
		plan.len(),
		1,
		"at most one conflict copy per resource per reunion"
	);
	let Replay::FastForward(run) = &plan[0] else {
		panic!("canon never moved, so it fast-forwards: {plan:?}");
	};
	assert_eq!(run.op.value, "v39", "the net effect rides home");
	assert_eq!(run.op.op, "op000", "under the id a retry will dedupe on");
	assert_eq!(
		run.covers.len(),
		40,
		"and it accounts for every one of them"
	);
}

#[test]
fn a_note_home_moved_lands_beside_it_never_on_it() {
	let dir = tmp("conflict");
	let mut journal = StageJournal::open(&*dir).unwrap();
	journal
		.accept_write(
			"john",
			"babab",
			"chunks/babab-babab/value",
			"ours",
			Some("v0"),
			None,
			None,
			None,
		)
		.unwrap();
	let canon = CanonView::new().holds("chunks/babab-babab/value", "v1", Some("kilim"));
	let plan = journal.plan("john", &canon);
	let Replay::ConflictCopy {
		landing, because, ..
	} = &plan[0]
	else {
		panic!("home moved: {plan:?}");
	};
	assert_eq!(*landing, Landing::Fork);
	assert_eq!(because.writer.as_deref(), Some("kilim"));
	assert!(
		because.to_string().contains("v1"),
		"a conflict copy a human can't account for is a mystery file: {because}"
	);
}

/// **The named test.** The stage's journal drains as `duplicate` on
/// re-drain, and the queue converges instead of replaying forever.
#[test]
fn the_journal_drains_as_duplicate_on_re_drain() {
	let dir = tmp("redrain");
	let mut journal = StageJournal::open(&*dir).unwrap();
	wrote(
		&mut journal,
		"john",
		"babab",
		"babab-babab",
		"# Packing list\n",
	);
	wrote(&mut journal, "john", "dabab", "dabab-dabab", "# Firewood\n");

	// The drive home: two writes, neither of which home has seen.
	let first = journal.drain("john", &CanonView::new()).unwrap();
	assert_eq!(first.fast_forwards, 2);
	assert_eq!(first.duplicates, 0);
	assert_eq!(
		journal.pending_count(),
		2,
		"still queued until home answers"
	);

	// The reunion is interrupted — a dropped WAN, a reboot, a retry — and
	// runs again. Home's op-id dedupe has both ops now.
	let canon = CanonView::new().took("babab").took("dabab");
	let again = journal.drain("john", &canon).unwrap();
	assert_eq!(
		again.duplicates, 2,
		"doing anything at all here is how an interrupted reunion turns into \
		 two copies of one note"
	);
	assert_eq!(again.fast_forwards, 0);
	assert_eq!(again.conflict_copies, 0);
	assert!(
		journal.is_empty(),
		"an entry the drain keeps re-planning as a duplicate is a queue that \
		 never empties"
	);

	// And the emptiness is on disk, not just in this process.
	let reopened = StageJournal::open(&*dir).unwrap();
	assert!(reopened.is_empty());
}

#[test]
fn a_drained_write_leaves_when_home_acks_it() {
	let dir = tmp("ack");
	let mut journal = StageJournal::open(&*dir).unwrap();
	wrote(&mut journal, "john", "babab", "babab-babab", "hi");
	journal.drain("john", &CanonView::new()).unwrap();
	journal
		.ack("john", "babab", Outcome::Applied, None)
		.unwrap();
	assert!(journal.is_empty());
	assert!(!journal.is_pending("john", "chunks/babab-babab/value"));
}

/// A stage holds the camper's proof verbatim and signs nothing as itself.
#[test]
fn a_staged_write_keeps_the_phones_proof_across_a_reboot() {
	let dir = tmp("proof");
	let phone = DeviceKey::mint();
	let mut entry = Op {
		op: "lusab_babad".into(),
		resource: "chunks/babab-babab/value".into(),
		value: "# Packing list\n".into(),
		base: None,
		queued_at: 1_700_000_000,
		..Default::default()
	};
	entry.sign(&phone);
	{
		let mut journal = StageJournal::open(&*dir).unwrap();
		journal.accept("john", &entry).unwrap();
	}

	// The power bank dies, and what comes back off the disk is still john's
	// phone's word — not the Pi's. A stage that re-signed what it relayed
	// would be inventing provenance for a write it never made, and the owner
	// would have no way to tell the two apart.
	let journal = StageJournal::open(&*dir).unwrap();
	let held = &journal.tail("john")[0];
	assert_eq!(held.signed_by(), Some(phone.public()));
	assert_eq!(
		held.queued_at, 1_700_000_000,
		"the signature covers the author's clock, so stamping ours here would \
		 make the proof stop verifying"
	);
}

// ── the union verb ──────────────────────────────────────────────────
//
// `client::union` pins the verb's arithmetic; these pin *this journal's*
// end of it — the half that reads and writes a disk, and the half that
// decides what a camper still owns after the owner has spoken.

// `Landed`, because `client::demote::Landing` is already `Landing` up
// there. Two different answers to "what happened to this write" — one is
// what a plan forecasts, one is what the owner said — and the day they
// share a name in one file is the day a test asserts the wrong one.
use client::union::{duplicates, wanted, Landing as Landed, Offer, Took};

#[test]
fn the_offer_is_every_campers_queue_in_the_order_it_will_ship() {
	let dir = tmp("offer");
	let mut journal = StageJournal::open(&*dir).unwrap();
	wrote(
		&mut journal,
		"john",
		"babab",
		"babab-babab",
		"# Packing list\n",
	);
	wrote(&mut journal, "john", "dabab", "dabab-dabab", "# Firewood\n");
	wrote(&mut journal, "nina", "gutuk", "gutuk-gutuk", "# Tides\n");

	assert_eq!(journal.held(), vec![
		Held::new("john", "babab"),
		Held::new("john", "dabab"),
		Held::new("nina", "gutuk"),
	]);
}

#[test]
fn a_cargo_ships_in_the_queues_order_and_never_in_the_askers() {
	let dir = tmp("cargo");
	let mut journal = StageJournal::open(&*dir).unwrap();
	wrote(&mut journal, "john", "babab", "babab-babab", "first");
	wrote(&mut journal, "john", "dabab", "babab-babab", "second");

	// The owner asks for them backwards. Queue order *is* the run — the
	// second write is based on the value the first produced — so a cargo
	// assembled in the order somebody asked would arrive inside out.
	let cargo = journal.cargo(&[Held::new("john", "dabab"), Held::new("john", "babab")]);
	assert_eq!(
		cargo
			.iter()
			.map(|c| c.entry.op.as_str())
			.collect::<Vec<_>>(),
		vec!["babab", "dabab"]
	);
	assert!(cargo.iter().all(|c| c.user == "john"));

	// And an op nobody asked for stays home.
	assert!(
		journal.cargo(&[Held::new("nina", "babab")]).is_empty(),
		"one camper's op id is not another's"
	);
}

/// **The round trip, end to end.** What the owner already had clears with
/// nothing crossing; what it lacked rides over and lands.
#[test]
fn a_union_empties_the_queue_and_the_free_half_costs_no_entries() {
	let dir = tmp("union");
	let mut journal = StageJournal::open(&*dir).unwrap();
	wrote(
		&mut journal,
		"john",
		"babab",
		"babab-babab",
		"# Packing list\n",
	);
	wrote(&mut journal, "nina", "gutuk", "gutuk-gutuk", "# Tides\n");

	// John came home through another door last week, so the owner's dedupe
	// ring already holds his op.
	let offer = Offer {
		dataset: "home/chunk".into(),
		held: journal.held(),
	};
	let want = wanted(&offer, |held| held.op == "babab");
	assert_eq!(want.known, vec![Held::new("john", "babab")]);
	assert_eq!(want.want, vec![Held::new("nina", "gutuk")]);

	// The free half: one proquint crossed, and a camper's queue is shorter.
	assert_eq!(journal.land(&duplicates(&want.known)).unwrap(), 1);
	assert!(!journal.is_pending("john", "chunks/babab-babab/value"));

	// The other half: the entry itself rides, and the owner's answer clears
	// it — without the author's socket, which is the whole point.
	let cargo = journal.cargo(&want.want);
	assert_eq!(cargo.len(), 1);
	let landed = Landed::landed(
		&Held::new("nina", "gutuk"),
		Took::new(Outcome::Applied, None),
	);
	assert_eq!(journal.land(&[landed]).unwrap(), 1);
	assert!(journal.is_empty());

	// On disk, not just in this process: the power bank may die next.
	assert!(StageJournal::open(&*dir).unwrap().is_empty());
}

#[test]
fn a_write_the_owner_refused_is_still_the_campers_write() {
	let dir = tmp("refused");
	let mut journal = StageJournal::open(&*dir).unwrap();
	wrote(
		&mut journal,
		"john",
		"babab",
		"babab-babab",
		"# Packing list\n",
	);

	let refused = Landed::refused(&Held::new("john", "babab"), "not a chunk id");
	assert_eq!(journal.land(&[refused]).unwrap(), 0);
	assert_eq!(
		journal.pending_count(),
		1,
		"dropping somebody's note on the strength of one error string is the \
		 silent loss promise 2 refuses \u{2014} and on disk it would look exactly \
		 like having delivered it"
	);
	assert!(journal.is_pending("john", "chunks/babab-babab/value"));
}

#[test]
fn a_write_acked_under_a_sequence_waits_for_the_seal_that_covers_it() {
	let dir = tmp("sealed");
	let mut journal = StageJournal::open(&*dir).unwrap();
	wrote(&mut journal, "john", "babab", "babab-babab", "hi");

	// The owner's sequence rides the landing unchanged, so a relayed write
	// keeps the same durable-ack story a write off a socket has.
	let landed = Landed::landed(
		&Held::new("john", "babab"),
		Took::new(Outcome::Created, Some(9)),
	);
	assert_eq!(journal.land(&[landed]).unwrap(), 1);
	assert!(journal.is_empty(), "the queue is what a grey check reads");
}

// ── what a head says (D3) ─────────────────────────────────────────

/// **The ack with no round trip in it.** John drove home and drained his
/// own write there; the campsite's copy of it clears off the owner's next
/// head, with the two boxes never speaking about it.
#[test]
fn a_head_clears_what_the_owner_already_applied() {
	let dir = tmp("landed");
	let mut journal = StageJournal::open(&*dir).unwrap();
	wrote(
		&mut journal,
		"john",
		"babab",
		"babab-babab",
		"# Packing list\n",
	);
	wrote(&mut journal, "nina", "gutuk", "gutuk-gutuk", "# Tides\n");

	// What the owner's head names: john's op, and a stranger's the pen also
	// applied for somebody who never staged anything here.
	let applied = [Held::new("john", "babab"), Held::new("anna", "lusab")];
	assert_eq!(journal.landed(&applied).unwrap(), 1);
	assert!(!journal.is_pending("john", "chunks/babab-babab/value"));
	assert_eq!(
		journal.pending_count(),
		1,
		"nina's write is not news yet, and a head that didn't mention it says \
		 nothing about it"
	);
	assert_eq!(
		journal.users(),
		vec!["john", "nina"],
		"a head names what the pen applied for the whole family; opening a \
		 journal file for every one of them is how a stage grows a queue \
		 nobody ever wrote to"
	);

	// On disk, not just in this process: the power bank may die next.
	assert_eq!(StageJournal::open(&*dir).unwrap().pending_count(), 1);
}

/// **A head is also the seal.** An entry acked under a sequence leaves the
/// queue and waits; until D3 the only thing that could ever say "sealed"
/// was the author's own socket to the owner, which a stage does not have.
#[test]
fn a_head_retires_the_tail_the_stage_had_no_other_way_to_empty() {
	let dir = tmp("head_sealed");
	let mut journal = StageJournal::open(&*dir).unwrap();
	wrote(&mut journal, "john", "babab", "babab-babab", "hi");
	wrote(&mut journal, "nina", "gutuk", "gutuk-gutuk", "tides");
	for (user, op, seq) in [("john", "babab", 9), ("nina", "gutuk", 11)] {
		journal
			.land(&[Landed::landed(
				&Held::new(user, op),
				Took::new(Outcome::Applied, Some(seq)),
			)])
			.unwrap();
	}
	assert!(journal.is_empty(), "the queue is what a grey check reads");

	// The owner's heads, arriving as they do — the one before it covers
	// nothing, the one that covers it retires it, and saying so twice is free.
	// Every camper's tail, not the first one's: a seal is a fact about the
	// dataset, and the journals under this directory are all one dataset's.
	assert_eq!(journal.sealed(8).unwrap(), 0);
	assert_eq!(journal.sealed(9).unwrap(), 1);
	assert_eq!(journal.sealed(9).unwrap(), 0);
	assert_eq!(journal.sealed(12).unwrap(), 1);
}

/// The cargo is the author's entry, byte for byte — a proof that arrived
/// at the owner covering anything else is a proof the owner refuses.
#[test]
fn what_rides_home_is_what_the_phone_signed() {
	let dir = tmp("cargo_proof");
	let phone = DeviceKey::mint();
	let mut entry = Op {
		op: "lusab_babad".into(),
		resource: "chunks/babab-babab/value".into(),
		value: "# Packing list\n".into(),
		base: None,
		queued_at: 1_700_000_000,
		..Default::default()
	};
	entry.sign(&phone);
	let mut journal = StageJournal::open(&*dir).unwrap();
	journal.accept("john", &entry).unwrap();

	let cargo = journal.cargo(&journal.held());
	assert_eq!(cargo[0].entry, entry);
	assert_eq!(cargo[0].entry.signed_by(), Some(phone.public()));
	assert_eq!(
		cargo[0].user, "john",
		"whose write it is rides beside the entry, because that is where the \
		 file name already kept it"
	);
}
