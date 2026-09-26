//! Floor A of the matrix — docs/matrix.md: topology × roots × weather ×
//! operations, in-process, paused time, invariants at quiescence.
//!
//! The weather section next door is pairwise and the triangle section is one
//! fixed shape; this is where a cell says *which* topology, *which* roots,
//! *which* weather and *which* operations it is, and checks the invariants
//! at quiescence. A module of its own so the one entry point can name it —
//! `test matrix` runs `fed::tests::matrix::` and nothing else, and `--soak`
//! reaches floor C's lottery at the bottom of this file.
//!
//! The scaffolding here is only what the cells need — a mesh builder that
//! generalizes [`doc_trio`] past three boxes, and one checker that reads the
//! same two invariants off every node. Everything else (peer aging
//! especially — the weather header says why) stays out.

// Per-service engine cells live in their own submodules so two services can
// land one each without sharing a file. `test matrix`'s filter
// (`fed::tests::matrix::`) reaches them all.
mod auth;
mod chunk;
mod discovery;
mod kurji;
mod marks;
mod receiver;

use client::{
	journal::Outcome,
	union::{Cargo, Carried, Held, Landing, Offer, Took, wanted},
};
use common::{
	spine::{
		Fact, Fold, Spine,
		notes::{NoteOp, Notes, NotesData, version},
	},
	utils::MutexRecover,
};

use super::*;

/// One box's place in a mesh, for [`mesh`]: the household it sits in, the
/// address peers dial it at (`None` is a NAT'd box, dialable by nobody), and
/// whether it carries the root cap. The family's *signing* root is a
/// separate thing — the one [`ROOT`] key every fixture doc is signed by —
/// which is why "two root nodes" (cell 1) is about who holds that key, not
/// about this flag.
struct Seat<'a> {
	box_: &'a Box_,
	household: &'a str,
	addr: Option<&'a str>,
	root: bool,
}

/// A mesh builder generalizing [`doc_trio`] to N boxes: each seat's
/// household, dial address and root cap, signed into one [`SignedDoc`] at
/// `epoch` by the family [`ROOT`]. The first seat seeds the bootstrap so
/// [`Doc::check`] always has a first node to name.
fn mesh(seats: &[Seat], epoch: u64) -> SignedDoc {
	let first = &seats[0];
	let mut doc = Doc {
		epoch,
		..Doc::bootstrap(&first.box_.name, first.box_.node_pk, first.household)
	};
	for seat in seats {
		let addrs: Vec<String> = seat.addr.map(|a| vec![a.to_string()]).unwrap_or_default();
		doc.boxes.insert(
			seat.box_.name.clone(),
			entry(seat.box_.node_pk, seat.household, &addrs, seat.root),
		);
	}
	SignedDoc::sign(&RootKey::from_bytes(ROOT), &doc).unwrap()
}

/// The invariants, read at quiescence off every node: **one doc epoch**, and
/// **one high-water per named dataset**. Every failure names the node, the
/// dataset and the seed, so a weathered cell reproduces from the panic and a
/// deterministic one still says which box disagreed.
///
/// It says nothing about doc *bodies* — two nodes can agree on the number 2
/// and hold different epoch-2 docs (cell 1), which is exactly the fork this
/// checker cannot see and that cell pins by hand.
fn converged(nodes: &[&Arc<Node>], datasets: &[&str], seed: u64) {
	let name = |n: &Arc<Node>| n.me().unwrap_or_else(|| Doc::node_name(&n.key.public()));
	let epoch = nodes[0].fed.seen_epoch();
	for n in nodes {
		assert_eq!(
			n.fed.seen_epoch(),
			epoch,
			"{} is on doc epoch {}, not {epoch} (seed {seed})",
			name(n),
			n.fed.seen_epoch()
		);
	}
	for dataset in datasets {
		let seq = nodes[0].heads.high_water(dataset).unwrap().seq;
		for n in nodes {
			assert_eq!(
				n.heads.high_water(dataset).unwrap().seq,
				seq,
				"{}'s high-water for '{dataset}' is {}, not {seq} (seed {seed})",
				name(n),
				n.heads.high_water(dataset).unwrap().seq
			);
		}
	}
}

// ── cell 1: the two-root fork ────────────────────────────────────────────────

/// **Two boxes holding the family root sign different epoch-2 docs, and the
/// family converges on one of them deterministically — no human, no new
/// epoch.**
///
/// "Two root nodes" is mechanical: a doc is signed by the one family
/// [`ROOT`] key, so any box with a copy can sign an epoch. Here both do,
/// concurrently, at the same epoch 2 with different bodies (north's address
/// differs), and then they wire under weather. The beacon carries a digest
/// of the doc in force, so an equal-epoch beacon with a *different* digest
/// is visibly a fork rather than the shape of agreement — and the tiebreak
/// is the same on every box: the lower digest wins.
/// [`fence_by_delivery`] has the winner hand its doc over, and
/// [`Fed::accept`] takes a same-epoch replacement exactly when it wins that
/// tiebreak, so both sides land on one body and the loser's doc dies.
///
/// A newer epoch, signed once, still heals over the resolved fork by
/// ordinary delivery — pinned at the end, as before.
#[tokio::test(start_paused = true)]
async fn two_roots_signing_the_same_epoch_converge_deterministically() {
	let seed = 50001u64;
	let (mut a, mut b) = (Box_::new("fork_a"), Box_::new("fork_b"));
	// Both boxes carry the root cap, to say the topology out loud; what
	// actually forks the family is that both can sign with [`ROOT`].
	let fork_doc = |a_addr: &'static str, epoch: u64| {
		mesh(
			&[
				Seat {
					box_: &a,
					household: "north",
					addr: Some(a_addr),
					root: true,
				},
				Seat {
					box_: &b,
					household: "south",
					addr: None,
					root: true,
				},
			],
			epoch,
		)
	};
	let e1 = fork_doc("http://north.fork.test", 1);
	// Two epoch-2 bodies, both validly root-signed, differing only in the
	// address recorded for north. A takes one, B takes the other.
	let e2a = fork_doc("http://north.fork.test/aaa", 2);
	let e2b = fork_doc("http://north.fork.test/bbb", 2);
	let e3 = fork_doc("http://north.fork.test/aaa", 3);

	let (na, nb) = (a.open(&e1), b.open(&e1));
	na.fed.accept(&e2a).unwrap();
	nb.fed.accept(&e2b).unwrap();
	nb.set_connector(weather_door(
		na.clone(),
		move |dial| Weather::seeded(seed.wrapping_add(dial)),
		Arc::new(AtomicU32::new(0)),
	));
	let _t = (spawn(Some(na.clone()), None), spawn(Some(nb.clone()), None));

	// The tiebreak is computable up front: the lower digest wins, on both
	// sides, whichever box it started on.
	let winner = if e2a.digest() <= e2b.digest() {
		&e2a
	} else {
		&e2b
	};
	let expect = winner.parse().unwrap().node(&a.name).unwrap().at.clone();
	until_seeded(
		seed,
		"both sides to land on the one winning epoch-2 body",
		|| {
			let body =
				|n: &Arc<Node>| n.doc().and_then(|d| d.node(&a.name).map(|e| e.at.clone()));
			body(&na).as_ref() == Some(&expect) && body(&nb).as_ref() == Some(&expect)
		},
	)
	.await;
	assert!(
		na.links.holds(&b.name) && nb.links.holds(&a.name),
		"they did wire (seed {seed})"
	);
	assert_eq!(na.fed.seen_epoch(), 2);
	assert_eq!(nb.fed.seen_epoch(), 2);
	converged(&[&na, &nb], &[], seed);

	// And a later epoch, signed once, still heals over the resolved fork by
	// ordinary delivery. A signs e3; B is behind it now and takes it.
	na.fed.accept(&e3).unwrap();
	until_seeded(seed, "south to heal onto the single epoch 3", || {
		nb.fed.seen_epoch() == 3
	})
	.await;
	converged(&[&na, &nb], &[], seed);
	assert_eq!(
		nb.doc().unwrap().node(&a.name).unwrap().at,
		vec!["http://north.fork.test/aaa".to_string()],
		"and B now holds north's body, not its own dead fork (seed {seed})"
	);
}

// ── cell 2: the poison pill ──────────────────────────────────────────────────

/// **A head for another node's dataset is refused, however enrolled the
/// signer.** A dataset's history may only be written by the key(s) its
/// `write` names — nobody, for the member default; the box a `write`
/// names, where there is one — never by "any enrolled key".
///
/// South is enrolled, not the writer. It signs a head for north's dataset
/// at a high seq and pushes it to north. North refuses it by ownership,
/// its high-water never moves, and the owner keeps sealing its own dataset
/// exactly as before. (A box's *own* snapshot of somebody else's dataset
/// into its own store stays legal — chapter-2 replication — which closes
/// nothing back up: a signature is not a thing a peer can borrow, so the
/// forgery is refused on every box that didn't make it.)
#[tokio::test]
async fn a_head_for_anothers_dataset_is_refused_however_enrolled_the_signer() {
	let (mut a, mut b) = (Box_::new("poison_forge_a"), Box_::new("poison_forge_b"));
	let signed = doc_owning(&a, &b, 1, None, "chunk", &a.name);
	let na = a.open(&signed);
	b.open(&signed);
	// North's dataset, by the doc's `write`: owned by north, and only north
	// may sign a head for it.
	let norths = "chunk".to_string();
	// South is enrolled, but is not the owner and not root. It signs a head
	// for north's dataset at a high seq and pushes it to north.
	let forged = b.head(&norths, 1000);
	inbound(&na, &b.name, &Wire::Head(forged.clone()).encode().unwrap());
	assert_eq!(
		na.heads.high_water(&norths).unwrap().seq,
		0,
		"south's forged head for north's own dataset moved north's high-water"
	);
	// The refusal names ownership, not enrollment — south *is* enrolled.
	assert!(matches!(
		na.heads.accept(&forged),
		Err(PoolError::Refused(_))
	));
	// And the owner still seals its own dataset, no floor set by a peer.
	na.heads.accept(&a.head(&norths, 5)).unwrap();
	assert_eq!(na.heads.high_water(&norths).unwrap().seq, 5);
}

/// **The ceiling is a reserved band, and a wedged high-water heals itself.**
/// The other direction of the pill, and the one that needs no forgery:
/// north signs a head for its *own* dataset at `u64::MAX`. Two promises now
/// stand where the wedge used to be:
///
/// - **The band refuses.** Any head past [`pool::head::SEQ_CEILING`]
///   (`u64::MAX / 2`) is refused at accept, owner-signed or not — no honest
///   dataset gets within light-years of it, so nothing legitimate is lost
///   and no accept can ever write a high-water in the band again.
/// - **Corruption heals, deterministically, with no human.** A `high.json`
///   already sitting in the band (the disk's doing — nothing writes one
///   anymore) reads as the highest believable head on disk, and the next
///   accepted head persists that repair. The dataset resumes sealing.
///
/// The blast radius promise is unchanged: one dataset, and the doc plane
/// never notices.
#[tokio::test]
async fn a_poison_head_at_the_ceiling_is_refused_and_a_wedged_high_water_heals() {
	let (mut a, mut b) = (Box_::new("poison_wedge_a"), Box_::new("poison_wedge_b"));
	let signed = doc_owning(&a, &b, 1, None, "chunk", &a.name);
	let na = a.open(&signed);
	b.open(&signed);
	let wedged = "chunk".to_string();
	let other = "media".to_string();

	// The reserved band refuses even the owner's own signature.
	assert!(matches!(
		na.heads.accept(&a.head(&wedged, u64::MAX)),
		Err(PoolError::Refused(_))
	));
	assert!(matches!(
		na.heads
			.accept(&a.head(&wedged, pool::head::SEQ_CEILING + 1)),
		Err(PoolError::Refused(_))
	));
	// …and honest sealing is untouched by the refusals.
	na.heads.accept(&a.head(&wedged, 1)).unwrap();
	na.heads.accept(&a.head(&wedged, 2)).unwrap();

	// Pre-existing corruption: a high.json already in the band. It heals
	// deterministically — rebuilt from the highest believable head on disk.
	let high = a.pool_root().join("heads").join(&wedged).join("high.json");
	std::fs::write(&high, r#"{"seq":18446744073709551615,"epoch":0}"#).unwrap();
	assert_eq!(
		na.heads.high_water(&wedged).unwrap().seq,
		2,
		"a corrupt high-water reads as the highest believable head, not a wedge"
	);
	// …and the dataset seals again, no human in the loop.
	na.heads.accept(&a.head(&wedged, 3)).unwrap();
	assert_eq!(na.heads.high_water(&wedged).unwrap().seq, 3);

	// A sibling dataset still seals …
	na.heads.accept(&a.head(&other, 1)).unwrap();
	assert_eq!(na.heads.high_water(&other).unwrap().seq, 1);
	// … and the doc plane is untouched.
	na.fed.accept(&doc_of(&a, &b, 2, None)).unwrap();
	assert_eq!(na.fed.seen_epoch(), 2);
}

// ── cell 3: the epoch chasm ──────────────────────────────────────────────────

/// **A box gone fifty epochs lands in one fence, not a replay.** North
/// walks e1→e50 alone while south sees none of it; then they wire, and
/// south beacons e1. [`fence_by_delivery`] hands over the doc *in force* —
/// north's e50, whole — so south adopts e50 in a single delivery, with no
/// replay of e2..e49. The chain is history, not a thing that has to be
/// re-walked.
#[tokio::test]
async fn a_box_gone_fifty_epochs_lands_in_one_fence_not_a_replay() {
	let (mut a, mut b) = (Box_::new("chasm_a"), Box_::new("chasm_b"));
	let addr = Some("http://north.chasm.test".to_string());
	let e1 = doc_of(&a, &b, 1, addr.clone());
	let (na, nb) = (a.open(&e1), b.open(&e1));
	// North signs every epoch from 2 to 50, locally, with the family root.
	for epoch in 2..=50u64 {
		na.fed.accept(&doc_of(&a, &b, epoch, addr.clone())).unwrap();
	}
	assert_eq!(na.fed.seen_epoch(), 50);
	assert_eq!(nb.fed.seen_epoch(), 1, "south has seen none of it");

	let node_addr = serve(na.clone()).await;
	wire_to(nb.clone(), node_addr).await;
	until("south to land on epoch 50", || nb.fed.seen_epoch() == 50).await;
	assert_eq!(
		nb.doc().unwrap().epoch,
		50,
		"and it is the doc in force, delivered whole, not a re-walked chain"
	);
	converged(&[&na, &nb], &[], 0);
}

/// **A doc older than the one in force is refused, out of order.** The other
/// end of the chasm: a node handed e3 and *then* e2 keeps e3. [`Fed::accept`]
/// refuses anything below `seen_epoch` ([`PoolError::StaleSeq`]), so late
/// arrival is a rollback and the epoch never moves back.
#[tokio::test]
async fn a_doc_older_than_the_one_in_force_is_refused_out_of_order() {
	let (mut a, mut b) = (Box_::new("chasm_oo_a"), Box_::new("chasm_oo_b"));
	let addr = Some("http://north.chasm.test".to_string());
	let e2 = doc_of(&a, &b, 2, addr.clone());
	let e3 = doc_of(&a, &b, 3, addr.clone());
	let na = a.open(&doc_of(&a, &b, 1, addr));
	b.open(&doc_of(&a, &b, 1, None));

	// e3 arrives first and is taken.
	inbound(&na, &b.name, &Wire::Doc(e3).encode().unwrap());
	assert_eq!(na.fed.seen_epoch(), 3);
	// e2 arrives after, and is a rollback the fence refuses.
	inbound(&na, &b.name, &Wire::Doc(e2).encode().unwrap());
	assert_eq!(
		na.fed.seen_epoch(),
		3,
		"e2 after e3 never moved the epoch backward"
	);
	assert_eq!(na.doc().unwrap().epoch, 3);
}

// ── cell 4: the firehose ─────────────────────────────────────────────────────

/// The cell's engine, parametrized so floor C can roll its coordinates:
/// `datasets` per writer, `rounds` seals per dataset, every road under
/// [`Profile::STORM`]. Writers sit at the edges — north (dialable) and east
/// (NAT'd, dials out) — each sealing datasets the doc's `write` leaves it,
/// while south owns none of it and carries all of it (the triangle section
/// pinned that relay). Convergence is *exact*: every box lands every dataset
/// at precisely the final seq — none below it (a lost seal) and none above
/// it (an invented one).
async fn firehose(seed: u64, datasets: usize, rounds: u64) {
	let (mut a, mut b, mut c) = (
		Box_::new("matrix_fh_a"),
		Box_::new("matrix_fh_b"),
		Box_::new("matrix_fh_c"),
	);
	// One bare name per dataset per writer — `north_fh0` and `east_fh0` are
	// two datasets, which is what the old prefix made of the same thing.
	let norths: Vec<String> = (0..datasets).map(|i| format!("north_fh{i}")).collect();
	let easts: Vec<String> = (0..datasets).map(|i| format!("east_fh{i}")).collect();
	// The doc's `write` is what makes each writer the pen of its own
	// datasets; nothing about a name routes.
	let mut doc = doc_trio(&a, &b, &c, 1).parse().unwrap();
	for dataset in &norths {
		doc.datasets.insert(dataset.clone(), DatasetEntry {
			write: Some(Write::Boxes(vec![a.name.clone()])),
			..Default::default()
		});
	}
	for dataset in &easts {
		doc.datasets.insert(dataset.clone(), DatasetEntry {
			write: Some(Write::Boxes(vec![c.name.clone()])),
			..Default::default()
		});
	}
	let e1 = SignedDoc::sign(&RootKey::from_bytes(ROOT), &doc).unwrap();
	let (na, nb, nc) = (a.open(&e1), b.open(&e1), c.open(&e1));
	// Three roads, three salts: one storm each, not one storm mirrored.
	let _t = wire_trio(
		&na,
		&nb,
		&nc,
		storm_road(seed ^ 0x1),
		storm_road(seed ^ 0x2),
		storm_road(seed ^ 0x3),
	);

	for seq in 1..=rounds {
		for dataset in &norths {
			na.heads.accept(&a.head(dataset, seq)).unwrap();
		}
		for dataset in &easts {
			nc.heads.accept(&c.head(dataset, seq)).unwrap();
		}
		// A beat of virtual time every few rounds, so seals interleave with
		// beacon comparisons instead of arriving as one final diff — every
		// few rather than every one, because each beat's mid-hose pushes are
		// wire events under storm, and the instrument charges real
		// milliseconds for them (docs/matrix.md's honest-limits section).
		if seq % 3 == 0 {
			time::sleep(Duration::from_secs(7)).await;
		}
	}

	let all: Vec<&str> = norths
		.iter()
		.chain(easts.iter())
		.map(|s| s.as_str())
		.collect();
	until_seeded(
		seed,
		"every dataset to land everywhere at its final seq",
		|| {
			[&na, &nb, &nc].iter().all(|n| {
				all
					.iter()
					.all(|d| n.heads.high_water(d).unwrap().seq == rounds)
			})
		},
	)
	.await;
	converged(&[&na, &nb, &nc], &all, seed);
}

/// **A small hose from two writers converges everywhere, exactly.** The
/// named coordinates: 2 datasets per writer × 4 rounds = 16 seals through a
/// three-road storm, and every box — the two writers *and* the middleman —
/// ends at exactly the final seq on all 4 datasets. Deliberately small: at
/// ≈80 ms of real time per seal that rides the wire (and three boxes to
/// boot), a few dozen is what a suite run can afford — exactness under the
/// storm is what the cell is for, and `--soak` rolls up to 8 × 25 for the
/// scale claim (docs/matrix.md's honest-limits section).
#[tokio::test(start_paused = true)]
async fn a_firehose_from_two_writers_converges_exactly_everywhere() {
	firehose(60001, 2, 4).await
}

// ── cell 5: the watcher lag ─────────────────────────────────────────────────────────────────────────

/// **A session that falls behind the wire queue loses pings and nothing
/// else.** The fast-writer/slow-subscriber split, pinned at the transport:
/// a node's outbound queue is a `broadcast(WIRE_QUEUE)` — deliberately, so
/// one wedged peer can't block every other — and a session that lags it
/// skips the oldest messages (`RecvError::Lagged` in the session loop)
/// with a warning, never a disconnect. What that costs, by class:
///
/// - **Heads (and docs) are repaired.** The skipped message is gone, but
///   the next beacon comparison notices the receiver is behind and
///   [`Node::heard`] re-pushes the body — the same no-replay-protocol heal
///   every weather cell leans on.
/// - **Pings are lost, silently and finally.** Nothing re-pushes a ping;
///   a client that missed one stays stale until the resource moves again.
///   That is the design's price, and this cell is where it is written down.
///
/// The burst is synchronous — the paused runtime is single-threaded, so
/// the session can't drain mid-loop and the overflow is deterministic:
/// 273 messages into a 256-queue, the head and the first ping sent first
/// so both are provably among the skipped. The filler is beacons rather
/// than more pings on purpose: pings fan out onto the process-shared
/// chunk channel, and a 256-ping flood there could lag a *neighbouring*
/// test's subscriber — the exact failure this cell pins, minted where it
/// isn't being asserted on.
#[tokio::test(start_paused = true)]
async fn a_peer_that_lags_the_wire_queue_loses_pings_but_never_heads() {
	let seed = 70001u64;
	let (mut a, mut b) = (Box_::new("matrix_lag_a"), Box_::new("matrix_lag_b"));
	let signed = doc_owning(
		&a,
		&b,
		1,
		Some("http://north.matrix.test".into()),
		"chunk",
		&a.name,
	);
	let (na, nb) = (a.open(&signed), b.open(&signed));
	let dials = Arc::new(AtomicU32::new(0));
	nb.set_connector(weather_door(
		na.clone(),
		move |dial| Weather::seeded(seed.wrapping_add(dial)),
		dials.clone(),
	));
	let _t = (spawn(Some(na.clone()), None), spawn(Some(nb.clone()), None));

	// Every ping that crosses to south lands on the plane's chunk fanout;
	// collect them by name. Lagging *here* is tolerated (the channel is
	// shared with every concurrently running test in this binary) — the
	// positive assertion below is what keeps that honest.
	let seen: Arc<std::sync::Mutex<Vec<String>>> = Default::default();
	{
		let mut rx = plane().chunk.subscribe();
		let seen = seen.clone();
		tokio::spawn(async move {
			loop {
				match rx.recv().await {
					Ok(m) => seen.mlock().push(m.message.resource.clone()),
					Err(broadcast::error::RecvError::Lagged(_)) => continue,
					Err(broadcast::error::RecvError::Closed) => return,
				}
			}
		});
	}

	let dataset = "chunk".to_string();
	na.heads.accept(&a.head(&dataset, 1)).unwrap();
	until_seeded(seed, "a clear sky to converge first", || {
		nb.heads.high_water(&dataset).unwrap().seq == 1
	})
	.await;

	// The burst, all of it without an await: the head and the doomed ping
	// first — oldest, so the queue provably drops them — then 270 beacons
	// of filler, then one last ping. The session wakes to `Lagged(17)` and
	// drains the newest 256.
	na.heads.accept(&a.head(&dataset, 2)).unwrap();
	na.wire.announce_head(a.head(&dataset, 2));
	na.wire
		.broadcast_ping_from("chunk", &ResourceMessage::from("matrix_lag_doomed"));
	for _ in 0..270u32 {
		na.wire.beacon(na.beacon());
	}
	na.wire
		.broadcast_ping_from("chunk", &ResourceMessage::from("matrix_lag_survivor"));

	// The head the queue dropped lands anyway: south's next beacon says the
	// dataset is behind, and north re-pushes the body.
	until_seeded(
		seed,
		"the beacon comparison to repair the lost head",
		|| nb.heads.high_water(&dataset).unwrap().seq == 2,
	)
	.await;

	// The overflow was a warning, not an outage: same wire, no redial.
	assert_eq!(
		dials.load(Ordering::SeqCst),
		1,
		"a lagged queue must not cost the session (seed {seed})"
	);
	assert!(
		na.links.holds(&b.name) && nb.links.holds(&a.name),
		"and both sides still hold it (seed {seed})"
	);

	// The pings: the newest survived the skip …
	let seen = seen.mlock();
	assert!(
		seen.iter().any(|r| r == "matrix_lag_survivor"),
		"the newest ping rides the drained queue to south's fanout (seed {seed})"
	);
	// … and the oldest is gone for good — no replay, no repair. (If the
	// collector itself lagged this could pass vacuously; the positive
	// assertion above is the guard against a dead collector.)
	assert!(
		!seen.iter().any(|r| r == "matrix_lag_doomed"),
		"a skipped ping is lost by design, not re-pushed (seed {seed})"
	);
}

// ── cell 6: the engine — facts, union, fold ─────────────────────────────────

/// One union exchange, in-process: the four messages of
/// [`client::union`], no socket. `from` offers the `(author, op)` names it
/// holds, `to` asks for what it lacks, the ops ride a
/// [`Cargo`](client::union::Cargo) whose payload is a fact's op, and the
/// landings come back. Returns how many facts were new to `to`.
///
/// This is the verb the wire hop in `talebox::union` carries; what the
/// cell is about is the engine behind it, so the transport stays out.
fn union<S: Fold>(from: &Spine<S>, to: &Spine<S>, dataset: &str) -> usize {
	let offer = Offer {
		dataset: dataset.into(),
		held: from.held(),
	};
	let want = wanted(&offer, |held| to.has_fact(&held.user, &held.op));
	let cargo: Cargo<S::Op> = Cargo {
		dataset: dataset.into(),
		entries: from
			.cargo(&want.want)
			.into_iter()
			.map(|fact| Carried {
				user: fact.author,
				entry: fact.op,
			})
			.collect(),
	};
	let mut fresh = Vec::new();
	let mut landings = Vec::new();
	for carried in &cargo.entries {
		let held = Held::new(&carried.user, S::op_id(&carried.entry));
		if to.has_fact(&held.user, &held.op) {
			landings.push(Landing::landed(&held, Took::new(Outcome::Duplicate, None)));
		} else {
			landings.push(Landing::landed(&held, Took::new(Outcome::Applied, None)));
			fresh.push(Fact::new(carried.user.clone(), carried.entry.clone()));
		}
	}
	let landed = to.apply_facts(&fresh).expect("a model log takes facts");
	assert_eq!(landed, fresh.len(), "every landing landed");
	assert_eq!(landings.len(), cargo.entries.len());
	landed
}

/// One run of the cell: two boxes, one dataset, a common base, a partition
/// with one concurrent edit each, then the two deliveries in the order the
/// flag picks. Answers both folds — the caller compares them across orders.
async fn engine_converge(first_is_a: bool) -> (NotesData, NotesData) {
	let (mut a, mut b) = (Box_::new("engine_a"), Box_::new("engine_b"));
	let signed = doc_owning(&a, &b, 1, None, "notes", &a.name);
	let nb = b.open(&signed);
	a.open(&signed);
	let dataset = "notes".to_string();
	let sa: Spine<Notes> = Spine::open(&a.dir.join("notes.spine.redb")).unwrap();
	let sb: Spine<Notes> = Spine::open(&b.dir.join("notes.spine.redb")).unwrap();
	sa.import(&NotesData::default()).unwrap();
	sb.import(&NotesData::default()).unwrap();

	// The common base, unioned before the partition.
	let seed = NoteOp {
		op: "babab_babab".into(),
		id: "n".into(),
		value: "seed".into(),
		base: None,
	};
	sa.apply_facts(&[Fact::new("anna", seed)]).unwrap();
	assert_eq!(union(&sa, &sb, &dataset), 1, "the base crosses");
	assert_eq!(sa.facts(), sb.facts(), "and the logs already agree");

	// The partition: one edit each, against the same words.
	let base = version("seed");
	let anna = NoteOp {
		op: "kajad_babab".into(),
		id: "n".into(),
		value: "anna's".into(),
		base: Some(base.clone()),
	};
	let john = NoteOp {
		op: "lusab_babad".into(),
		id: "n".into(),
		value: "john's".into(),
		base: Some(base),
	};
	sa.apply_facts(&[Fact::new("anna", anna)]).unwrap();
	sb.apply_facts(&[Fact::new("john", john)]).unwrap();

	// The two deliveries, in this run's order. Neither side is told what
	// the other holds beyond the names the verb exchanges.
	if first_is_a {
		union(&sa, &sb, &dataset);
		union(&sb, &sa, &dataset);
	} else {
		union(&sb, &sa, &dataset);
		union(&sa, &sb, &dataset);
	}

	let mut held_a = sa.held();
	let mut held_b = sb.held();
	held_a.sort();
	held_b.sort();
	assert_eq!(held_a, held_b, "the logs agree as sets");
	let (fa, fb) = (sa.fold(), sb.fold());
	assert_eq!(fa, fb, "and the folds agree, fact for fact");

	// **The seal half**: the marks the fold leaves behind ride a head, and
	// the receiver's high-water is exactly that — a lower mark for an
	// author already seen is refused. (The pool's own tests pin the rules;
	// here the point is that `spine.marks()` is what a seal puts on.)
	let marks = sa.marks();
	assert_eq!(marks, sb.marks());
	assert_eq!(marks.get("anna"), 2);
	assert_eq!(marks.get("john"), 1);
	let head = a.head_saying(&dataset, 1, Applied::default().with_marks(marks.clone()));
	nb.heads.accept(&head).expect("the marks ride a seal");
	assert_eq!(nb.heads.high_water(&dataset).unwrap().marks, marks);
	let mut lower = pool::head::Marks::default();
	lower.raise("anna", 1);
	let refused = a.head_saying(&dataset, 2, Applied::default().with_marks(lower));
	assert!(matches!(
		nb.heads.accept(&refused),
		Err(PoolError::Refused(_))
	));

	(fa, fb)
}

/// **Cell 6 — the engine spike.** One dataset, two in-process boxes. A
/// common base unions first; then a partition, one concurrent edit on each
/// side; then the pair exchanges in one order, and the whole cell runs
/// again in the other.
///
/// The assertions are `docs/replication.md`'s engine, verbatim:
///
/// - both logs hold the same facts after the union, whichever side moved
///   first;
/// - both folds produce identical state — the fold is a function of the
///   fact *set*, not of arrival order;
/// - the concurrent edit lands as **exactly one conflict copy**, under an
///   id derived from the losing op, the same copy computed on both boxes
///   and in both delivery orders.
#[tokio::test(start_paused = true)]
async fn a_partitioned_pair_converges_to_identical_state_and_one_conflict_copy() {
	let (a_to_b, b_to_a) = engine_converge(true).await;
	assert_eq!(a_to_b, b_to_a, "the two boxes in one run agree");

	// The same coordinates, the deliveries swapped: twice as much engine,
	// and order provably not part of the answer.
	let (b_then_a, a_then_b) = engine_converge(false).await;
	assert_eq!(b_then_a, a_then_b, "the two boxes in the other run agree");
	assert_eq!(a_to_b, b_then_a, "the delivery order never chose the state");

	// And the state itself: the main line plus exactly one copy, named by
	// the loser — `kajad_babab` (anna's) sorts before `lusab_babad`
	// (john's), so anna's edit holds the main line and john's is the copy.
	assert_eq!(a_to_b.words("n"), Some("anna's"));
	assert_eq!(
		a_to_b.notes,
		vec![
			("n".to_owned(), "anna's".to_owned()),
			("n~lusab_babad".to_owned(), "john's".to_owned()),
		],
		"exactly one conflict copy, derived from the losing op"
	);
}

// ── floor C: the soak ────────────────────────────────────────────────────────

/// Floor C — docs/matrix.md's lottery: floor A's parametrized cells rolled
/// in bulk with random coordinates. `#[ignore]`d because it buys its
/// confidence by the minute; run it by hand, or through the one entry point:
///
/// ```text
/// test matrix --soak 200            # scripts/test.nu
/// MATRIX_SOAK=200 cargo test -p talebox --lib \
///     fed::tests::matrix::the_matrix_soak -- --ignored --nocapture
/// ```
///
/// The base seed comes from the clock unless `MATRIX_SEED` pins it, and is
/// printed up front, so any run reproduces after the fact; the coordinates
/// derive from each roll's seed and the seed is in every panic. A losing
/// ticket becomes a named cell by docs/testing.md's promotion convention.
///
/// **Price a run before asking for it**: a roll averages ~150 wire-riding
/// seals at the ~80 ms budget — call it 12 s — so the default 24 is ~5
/// minutes and 200 is a ~40-minute sitting. Every roll prints its
/// coordinates before it runs, so a silent minute is a wedge and a ticking
/// list is just the bill.
#[tokio::test(start_paused = true)]
#[ignore = "floor C: the soak — random coordinates in bulk, run by hand"]
async fn the_matrix_soak() {
	let var = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
	let rolls = var("MATRIX_SOAK").unwrap_or(24);
	let base = var("MATRIX_SEED").unwrap_or_else(|| {
		std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.unwrap()
			.as_nanos() as u64
	});
	eprintln!(
		"the matrix soak: {rolls} rolls from seed {base} (MATRIX_SEED={base} replays)"
	);
	let started = std::time::Instant::now();
	for i in 0..rolls {
		let seed = base.wrapping_add(i);
		// The coordinates, rolled from the seed: how wide each writer
		// writes, and how long the hose stays on.
		let datasets = 2 + (seed % 7) as usize; // 2..=8 per writer
		let rounds = 5 + (seed >> 3) % 21; // 5..=25 seals per dataset
		// Real elapsed, not virtual: the whole point is telling a wedge
		// from the bill while a human watches.
		eprintln!(
			"roll {}/{rolls} at {}s: seed {seed}, {datasets} dataset(s) x {rounds} \
			 round(s) per writer",
			i + 1,
			started.elapsed().as_secs()
		);
		firehose(seed, datasets, rounds).await;
	}
}
