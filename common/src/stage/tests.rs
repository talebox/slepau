//! The camping trip, as assertions: what a stage takes, what it still
//! refuses, and the two things it must never do.

use std::{
	fs,
	path::{Path, PathBuf},
	sync::{
		Arc,
		atomic::{AtomicBool, AtomicU32, Ordering},
	},
};

use client::journal::Journal;
use pool::release::RootKey;

use super::*;
use crate::{
	federation::{CAP_MEMBER, DatasetEntry, Fed, NodeEntry},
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
	let mut journal = Journal::open(&*dir).unwrap();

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
