//! Placement, replication and the freshness gate — the load-bearing
//! refusals of a pool with more than one node in it.
//!
//! The fixture in [`rendezvous_placement_is_pinned`] is the chunker-parameters
//! lesson reapplied: the arithmetic that decides *where* a blob lives is as
//! load-bearing as the arithmetic that decides where a blob is *cut*, and
//! neither may change by accident.

use std::{
	collections::{BTreeMap, HashMap, HashSet},
	fs,
	sync::{
		Arc, Mutex,
		atomic::{AtomicUsize, Ordering},
	},
};

use crate::{
	Budget, NoWire, Node, Placer, Policy, Pool, PoolError, PoolResult, SECS_IN_DAY, Width,
	head::{Applied, HEAD_FORMAT, Head, NodeKey},
	scrub::{HealLedger, HealOpts},
	seal::Address,
	store::Store,
	tests::{age_out, dbish, node_key, pool},
};

// ── scaffolding ────────────────────────────────────────────────────────

/// A deterministic address that owes nothing to a key or a machine.
fn address(byte: u8) -> Address { Address::of(&[byte]) }

/// Five nodes across three households. These keys are a fixture: see
/// [`rendezvous_placement_is_pinned`] before touching them.
fn fixture_nodes() -> Vec<Node> {
	vec![
		Node::new([1u8; 32], "north"),
		Node::new([2u8; 32], "north"),
		Node::new([3u8; 32], "south"),
		Node::new([4u8; 32], "south"),
		Node::new([5u8; 32], "cabin"),
	]
}

/// The first byte of the winning node's key, for one address.
fn top(nodes: &[Node], byte: u8) -> u8 {
	crate::rendezvous(&address(byte), nodes)[0].key[0]
}

/// A stand-in for the wire chapter 3's `talebox` bin will provide: it
/// remembers every claim it accepted, so `holds` can answer honestly, and it
/// can be told to refuse everything.
#[derive(Default)]
struct FakeWire {
	held: Mutex<HashSet<(Address, [u8; 32])>>,
	refuse: bool,
	claims: AtomicUsize,
}

impl FakeWire {
	fn accepting() -> Arc<Self> { Arc::new(Self::default()) }
	fn refusing() -> Arc<Self> {
		Arc::new(Self {
			refuse: true,
			..Default::default()
		})
	}
	fn claims(&self) -> usize { self.claims.load(Ordering::SeqCst) }
	/// The claim set's guard, poisoned or not — the pool's own recovery
	/// idiom (`Pool::family`), so a failed assert under this lock fails
	/// one test rather than every later one in the binary.
	fn recover(&self) -> std::sync::MutexGuard<'_, HashSet<(Address, [u8; 32])>> {
		self.held.lock().unwrap_or_else(|e| e.into_inner())
	}
}

impl Placer for FakeWire {
	fn place(&self, address: &Address, node: &Node) -> PoolResult<bool> {
		self.claims.fetch_add(1, Ordering::SeqCst);
		if self.refuse {
			return Ok(false);
		}
		self.recover().insert((*address, node.key));
		Ok(true)
	}
	fn holds(&self, address: &Address, node: &Node) -> PoolResult<bool> {
		Ok(self.recover().contains(&(*address, node.key)))
	}
}

/// **The batch census (TO_FIX #3).** The default is the scalar loop — same
/// answers, same order — so a wire that overrides it for one round trip per
/// node is making a performance decision, never a behaviour one. Pinned
/// here before a real wire calcifies the one-at-a-time shape.
#[test]
fn the_batch_census_is_the_scalar_one() {
	let wire = FakeWire::accepting();
	let node = Node::new([7u8; 32], "north");
	let addresses: Vec<Address> = (0..5).map(address).collect();
	wire.place(&addresses[1], &node).unwrap();
	wire.place(&addresses[3], &node).unwrap();

	let batch = wire.holds_batch(&addresses, &node).unwrap();
	let scalar: Vec<bool> = addresses
		.iter()
		.map(|a| wire.holds(a, &node).unwrap())
		.collect();
	assert_eq!(batch, scalar);
	assert_eq!(batch, vec![false, true, false, true, false]);
	assert!(
		NoWire
			.holds_batch(&addresses, &node)
			.unwrap()
			.iter()
			.all(|held| !held),
		"no wire, no copies — batched or not"
	);
}

/// A wire that **actually moves the bytes**, between two pools in two
/// folders.
///
/// [`FakeWire`] remembers who was told what, which is enough to test the
/// arithmetic and nothing at all about the copy. This one honours a claim the
/// way `talebox`'s HTTP plane does: read the ciphertext out of the source's
/// store, hand it to the holder's [`Store::put`], which re-derives the
/// address before it writes. So "south holds it" is a file in a different
/// directory rather than an entry in a set, and a blob that never crossed
/// fails the assertion instead of passing it.
///
/// A second [`Store`] over each root rather than the [`Pool`]s themselves:
/// a store is a path and no state, and it keeps this from being a reference
/// cycle between two pools that place at each other.
struct Sneakernet {
	source: Store,
	holders: BTreeMap<[u8; 32], Store>,
}

impl Placer for Sneakernet {
	fn place(&self, address: &Address, node: &Node) -> PoolResult<bool> {
		let Some(holder) = self.holders.get(&node.key) else {
			return Ok(false);
		};
		if holder.has(address) {
			return Ok(true);
		}
		// The source doesn't hold it either: a shortfall, not an error — the
		// same answer the real plane gives when no named source answers.
		let Ok(bytes) = self.source.get(address) else {
			return Ok(false);
		};
		holder.put(&bytes)?;
		Ok(true)
	}
	fn holds(&self, address: &Address, node: &Node) -> PoolResult<bool> {
		Ok(
			self
				.holders
				.get(&node.key)
				.is_some_and(|holder| holder.has(address)),
		)
	}
}

/// A pool that can reach `wire`, plus a snapshot to have something to place.
fn wired(test: &str, wire: Arc<FakeWire>) -> (Pool, crate::tests::TmpDir, Vec<Address>) {
	let (pool, dir) = pool(test);
	pool.set_placer(wire);
	let (head, _) = pool
		.snapshot("chunk", &dbish(20_000, 61), &Budget::unlimited())
		.unwrap();
	let blobs = pool.blobs_of(&head).unwrap();
	(pool, dir, blobs)
}

// ── rendezvous ─────────────────────────────────────────────────────────

#[test]
fn rendezvous_placement_is_pinned() {
	let nodes = fixture_nodes();

	// ── FIXTURE ──────────────────────────────────────────────────────────
	// The winning node for each of the first sixteen addresses, by the first
	// byte of its key. These numbers are `blake3("talebox-place-v1" ‖ address
	// ‖ key)` fed through the weighted-HRW draw, and they are pinned for the
	// same reason the chunker's parameters are: changing them re-places every
	// blob in every family's pool. A doc edit is *supposed* to move ~1/N of
	// the addresses; a code edit that moves them all is a silent, unbounded
	// re-replication of everything anyone owns. If this assertion fails and
	// the change was intentional, it is a migration, not a patch.
	let winners: Vec<u8> = (0..16u8).map(|b| top(&nodes, b)).collect();
	assert_eq!(winners, vec![
		2, 4, 5, 1, 4, 3, 2, 2, 4, 2, 2, 2, 2, 2, 1, 1
	]);

	// …and the whole order for one address, because the second holder is as
	// load-bearing as the first the moment `blobs` is 2.
	let order: Vec<u8> = crate::rendezvous(&address(0), &nodes)
		.iter()
		.map(|n| n.key[0])
		.collect();
	assert_eq!(order, vec![2, 5, 4, 3, 1]);
	// ── /FIXTURE ─────────────────────────────────────────────────────────

	// Every node appears exactly once, and the order is total
	assert_eq!(crate::rendezvous(&address(0), &nodes).len(), nodes.len());

	// A drained node holds nothing new without leaving the doc
	let mut drained = nodes.clone();
	drained[2].share = 0;
	for byte in 0..64u8 {
		assert!(
			!crate::rendezvous(&address(byte), &drained)
				.iter()
				.any(|n| n.key[0] == 3),
			"weight 0 is out of the draw entirely"
		);
	}
}

#[test]
fn a_doc_edit_moves_about_one_nth_of_the_addresses() {
	// The property that makes this rendezvous and not "sort by hash of the
	// node": adding or losing a node must renegotiate ~1/N of the address
	// space and leave the rest exactly where it is.
	let five = fixture_nodes();
	let mut six = five.clone();
	six.push(Node::new([6u8; 32], "attic"));
	let four: Vec<Node> = five.iter().skip(1).cloned().collect();

	let moved = |a: &[Node], b: &[Node]| {
		(0..=255u8)
			.filter(|byte| top(a, *byte) != top(b, *byte))
			.count()
	};

	// FIXTURE, same rules as above: pinned counts, then the band that says
	// what they are supposed to mean.
	let (added, removed) = (moved(&five, &six), moved(&five, &four));
	assert_eq!((added, removed), (51, 46));
	assert!(
		(20..=70).contains(&added),
		"a sixth node should take ~1/6 of 256 addresses, took {added}"
	);
	assert!(
		(30..=80).contains(&removed),
		"losing 1 of 5 should re-home ~1/5 of 256 addresses, moved {removed}"
	);
}

#[test]
fn share_draws_its_share() {
	// A node with twice the disk carries twice the blobs. Statistical, so
	// the band is generous: what must never happen is share being ignored.
	let nodes = vec![
		Node {
			key: [1u8; 32],
			household: "north".into(),
			share: 2,
		},
		Node {
			key: [2u8; 32],
			household: "south".into(),
			share: 1,
		},
	];
	let mut wins: HashMap<u8, usize> = HashMap::new();
	for byte in 0..=255u8 {
		*wins.entry(top(&nodes, byte)).or_default() += 1;
	}
	let (heavy, light) = (wins[&1], wins[&2]);
	assert_eq!(heavy + light, 256);
	let share = heavy as f64 / 256.0;
	assert!(
		(0.55..0.78).contains(&share),
		"share 2 of 3 should draw ~2/3 of the addresses, drew {heavy}/{light}"
	);
}

// ── households and the placer seam ─────────────────────────────────────

#[test]
fn a_count_puts_one_copy_in_each_household() {
	let wire = FakeWire::accepting();
	let (pool, _dir, _) = wired("households", wire.clone());
	let nodes = vec![
		pool.self_node(),
		Node::new([21u8; 32], crate::POOL_HOUSEHOLD.as_str()),
		Node::new([22u8; 32], "cousins"),
	];

	for byte in 0..32u8 {
		let address = pool.put_sealed(&[byte]).unwrap();
		let durable = pool
			.ensure_durable(&address, &Policy::default(), &nodes)
			.unwrap();
		assert_eq!(durable.copies, 2);
		assert_eq!(
			durable.households, 2,
			"two copies in one house are one fire"
		);
		assert_eq!(durable.shortfall, None);
	}

	// A count means households, always: three machines under two roofs are
	// still two places, and a policy of three is honestly short.
	let address = pool.put_sealed(b"same roof, please").unwrap();
	let durable = pool
		.ensure_durable(
			&address,
			&Policy {
				blobs: Width::Count(3),
				..Default::default()
			},
			&nodes,
		)
		.unwrap();
	assert_eq!((durable.copies, durable.households), (2, 2));
	assert_eq!(durable.shortfall.map(|s| (s.wanted, s.have)), Some((3, 2)));
}

/// **`Everywhere` asks for every household, not every box.** Three
/// candidates and two roofs is a width of two — the same rule a fixed count
/// obeys, one copy per fire.
#[test]
fn everywhere_counts_households_not_machines() {
	let wire = FakeWire::accepting();
	let (pool, _dir, blobs) = wired("everywhere", wire.clone());
	let nodes = vec![
		Node::new([81u8; 32], "north"),
		Node::new([82u8; 32], "north"),
		Node::new([83u8; 32], "south"),
	];

	let durable = pool
		.ensure_durable(
			&blobs[0],
			&Policy {
				blobs: Width::Everywhere,
				..Default::default()
			},
			&nodes,
		)
		.unwrap();
	assert_eq!(durable.wanted, 2, "three boxes, two fires");
	assert_eq!((durable.copies, durable.households), (2, 2));
	assert_eq!(durable.shortfall, None);
	let homes: HashSet<&str> = durable
		.placed
		.iter()
		.map(|key| {
			nodes
				.iter()
				.find(|n| hex::encode(n.key) == *key)
				.unwrap()
				.household
				.as_str()
		})
		.collect();
	assert_eq!(
		homes,
		HashSet::from(["north", "south"]),
		"both roofs are represented, and never twice the same"
	);
}

/// **A drained box takes nothing new and is never counted — yet stays
/// enrolled.** `share = 0` is a drain, not an eviction: rendezvous drops it
/// from placement, so neither the seal's claim nor the heal pass asks it for
/// a copy or counts one — while the heads it signed as a member still read,
/// restore, and keep their blobs off the sweep.
#[test]
fn a_drained_box_takes_nothing_new_and_its_history_stands() {
	let wire = FakeWire::accepting();
	let (pool, _dir, blobs) = wired("drained", wire.clone());

	// Enrolled like any peer in the record, with history of its own: a head
	// over a manifest sealed elsewhere. The record names it the writer of
	// `tank` — this box only holds that history, it never holds the pen.
	let drained = NodeKey::mint();
	pool.enroll([drained.public()]);
	let dataset = "tank";
	pool.bind_owners(
		BTreeMap::from([("tuvok".to_string(), drained.public())]),
		BTreeMap::from([(dataset.to_string(), "tuvok".to_string())]),
	);
	let theirs = dbish(1_000, 157);
	let (scratch, _) = pool
		.snapshot("scratch", &theirs, &Budget::unlimited())
		.unwrap();
	fs::remove_dir_all(pool.root().join("heads/scratch")).unwrap();
	let head = drained.sign(Head {
		format: HEAD_FORMAT,
		dataset: dataset.into(),
		manifest: scratch.head.manifest,
		seq: 1,
		secs: crate::now_secs(),
		key_epoch: 0,
		applied: Applied::default(),
	});
	pool.heads().accept(&head).unwrap();

	let nodes = vec![pool.self_node(), Node {
		key: drained.public(),
		household: "campsite".into(),
		share: 0,
	}];

	let ranked = crate::rendezvous(&blobs[0], &nodes);
	assert!(!ranked.iter().any(|n| n.key == drained.public()));
	assert!(!ranked.is_empty(), "this box is still a candidate");

	// Nothing is asked of it, and it counts in neither copy nor household —
	// wanted is still two, so the amber is honest rather than green.
	let durable = pool
		.ensure_durable(&blobs[0], &Policy::default(), &nodes)
		.unwrap();
	assert_eq!((durable.copies, durable.households), (1, 1));
	assert!(!durable.placed.contains(&hex::encode(drained.public())));
	assert_eq!(durable.shortfall.map(|s| (s.wanted, s.have)), Some((2, 1)));
	assert_eq!(wire.claims(), 0, "the drained box was never asked");

	let healed = pool
		.heal(&Policy::default(), &nodes, &HealOpts {
			missing_for_secs: 0,
			budget: Budget::unlimited(),
		})
		.unwrap();
	assert_eq!((healed.repaired, wire.claims()), (0, 0));
	assert_eq!(
		healed.short, healed.checked,
		"every reachable blob is short"
	);
	assert_eq!(healed.worst_copies, 1);

	// But its history still stands: read, restored, and never swept.
	assert_eq!(pool.latest_head(dataset).unwrap().as_ref(), Some(&head));
	assert_eq!(
		pool.restore_head_by(&head, &drained.public()).unwrap(),
		theirs
	);
	let gc = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	assert_eq!(gc.skipped, None);
	assert_eq!(gc.unbelievable, 0);
	for address in pool.blobs_of(&head).unwrap() {
		assert!(pool.store().has(&address), "{address} stays");
	}
}

/// **Heal counts households, and a second box under a roof already counted
/// is not one.** Three candidates, two roofs: the pass must top up to the
/// second household rather than spend a claim on the second machine of the
/// first — the rule [`Pool::ensure_durable`] applies at seal time.
#[test]
fn heal_tops_up_households_not_machines() {
	let wire = FakeWire::accepting();
	let (pool, _dir, blobs) = wired("heal_roofs", wire.clone());
	let nodes = vec![
		pool.self_node(),
		Node::new([71u8; 32], crate::POOL_HOUSEHOLD.as_str()),
		Node::new([72u8; 32], "cousins"),
	];

	let healed = pool
		.heal(&Policy::default(), &nodes, &HealOpts {
			missing_for_secs: 0,
			budget: Budget::unlimited(),
		})
		.unwrap();
	assert_eq!(healed.checked, blobs.len());
	assert_eq!(healed.short, blobs.len());
	assert_eq!(
		healed.repaired,
		blobs.len(),
		"one copy per blob, into the second household"
	);
	assert_eq!(healed.worst_copies, 2, "two households, one roof each");
	assert_eq!(
		wire.claims(),
		blobs.len(),
		"the same-roof box was never asked"
	);

	// A third household's worth of policy is not invented: two roofs are all
	// the doc has, and the shortfall stands instead of being spent twice.
	let healed = pool
		.heal(
			&Policy {
				blobs: Width::Count(3),
				..Default::default()
			},
			&nodes,
			&HealOpts {
				missing_for_secs: 0,
				budget: Budget::unlimited(),
			},
		)
		.unwrap();
	assert_eq!((healed.short, healed.repaired), (blobs.len(), 0));
}

#[test]
fn no_wire_is_a_pool_of_one() {
	// Chapter 2's behaviour, written down rather than implied: the default
	// placer answers no to every foreign node, so installing it changes not
	// one number a solo node reports.
	let (pool, _dir) = pool("no_wire");
	let address = pool.put_sealed(b"the family album").unwrap();
	let nodes = vec![pool.self_node(), Node::new([61u8; 32], "cousins")];
	let before = pool
		.ensure_durable(&address, &Policy::default(), &nodes)
		.unwrap();

	pool.set_placer(Arc::new(NoWire));
	let after = pool
		.ensure_durable(&address, &Policy::default(), &nodes)
		.unwrap();
	assert_eq!(before, after);
	assert_eq!((after.copies, after.households), (1, 1));
	assert!(after.shortfall.is_some());
}

#[test]
fn a_placer_that_refuses_leaves_the_shortfall_honest() {
	// The failure this prevents: a wire that is up but unwilling (disk full,
	// tier says no, peer mid-upgrade) being counted as a copy. A pool that
	// reports green and then loses the album is worse than one that reports
	// amber for a week.
	let wire = FakeWire::refusing();
	let (pool, _dir, blobs) = wired("refused", wire.clone());
	let nodes = vec![pool.self_node(), Node::new([51u8; 32], "cousins")];

	let durable = pool
		.ensure_durable(&blobs[0], &Policy::default(), &nodes)
		.unwrap();
	assert!(wire.claims() > 0, "the cousin was genuinely asked");
	assert_eq!((durable.copies, durable.households), (1, 1));
	let shortfall = durable.shortfall.expect("a refusal is a shortfall");
	assert_eq!((shortfall.wanted, shortfall.have), (2, 1));
	assert_eq!(durable.placed, vec![hex::encode(pool.node_public())]);

	// …and heal doesn't talk itself into a different answer: it counts the
	// blobs as short, tries, fails, and says so.
	let healed = pool
		.heal(&Policy::default(), &nodes, &HealOpts {
			missing_for_secs: 0,
			budget: Budget::unlimited(),
		})
		.unwrap();
	assert_eq!(healed.checked, blobs.len());
	assert_eq!(healed.short, blobs.len());
	assert_eq!((healed.repaired, healed.bytes_copied), (0, 0));
	assert_eq!(
		healed.worst_copies, 1,
		"the column the safety screen wakes somebody up over: one copy left"
	);
	assert!(!healed.budget_exhausted);
	assert_eq!(
		HealLedger::read(&pool.heal_ledger_path()).since.len(),
		blobs.len(),
		"still short, so the sightings stand"
	);
}

// ── heal ───────────────────────────────────────────────────────────────

#[test]
fn heal_waits_out_the_hysteresis_window_then_repairs() {
	let wire = FakeWire::accepting();
	let (pool, _dir, blobs) = wired("hysteresis", wire.clone());
	let nodes = vec![pool.self_node(), Node::new([31u8; 32], "cousins")];
	let opts = HealOpts::default();
	let ledger = pool.heal_ledger_path();

	// A first sighting records a timestamp and repairs nothing. This is the
	// reboot case: peers unreachable for ninety seconds must not cost a
	// full re-replication of the pool.
	let first = pool.heal(&Policy::default(), &nodes, &opts).unwrap();
	assert_eq!(first.checked, blobs.len());
	assert_eq!(first.short, blobs.len());
	assert_eq!(first.deferred, blobs.len());
	assert_eq!(
		first.worst_copies, 1,
		"deferred is not the same as fine, and the census says so either way"
	);
	assert_eq!((first.repaired, first.bytes_copied), (0, 0));
	assert_eq!(wire.claims(), 0, "nothing was even asked");
	assert!(ledger.is_file(), "the sighting outlives the process");

	// The window passes (backdating the ledger is the passage of time, the
	// same trick `age_out` plays on a blob's mtime).
	let mut seen = HealLedger::read(&ledger);
	assert_eq!(seen.since.len(), blobs.len());
	for secs in seen.since.values_mut() {
		*secs -= opts.missing_for_secs + 1;
	}
	seen.write(&ledger).unwrap();

	let second = pool.heal(&Policy::default(), &nodes, &opts).unwrap();
	assert_eq!(second.short, blobs.len());
	assert_eq!(second.deferred, 0);
	assert_eq!(second.repaired, blobs.len());
	assert_eq!(
		second.worst_copies, 2,
		"measured after the repairs, so it is where the pool stands, not where it was"
	);
	assert!(second.bytes_copied > 0);
	assert!(!second.budget_exhausted);

	// Now the policy is met, so a third pass finds nothing and forgets it
	// ever worried — the ledger is a record of the present, not a log.
	let third = pool.heal(&Policy::default(), &nodes, &opts).unwrap();
	assert_eq!(third.checked, blobs.len());
	assert_eq!((third.short, third.repaired, third.deferred), (0, 0, 0));
	assert!(HealLedger::read(&ledger).since.is_empty());
	for address in &blobs {
		assert!(
			pool
				.ensure_durable(address, &Policy::default(), &nodes)
				.unwrap()
				.shortfall
				.is_none()
		);
	}
}

#[test]
fn heal_respects_the_budget_and_calls_it_a_pause() {
	let wire = FakeWire::accepting();
	let (pool, _dir, blobs) = wired("heal_budget", wire.clone());
	let nodes = vec![pool.self_node(), Node::new([41u8; 32], "cousins")];
	assert!(blobs.len() > 4, "need more blobs than the budget allows");

	// Onboarding a node is a drain across somebody's uplink; three copies
	// and stop.
	let paced = HealOpts {
		missing_for_secs: 0,
		budget: Budget {
			max_new_blobs: Some(3),
			..Budget::unlimited()
		},
	};
	let first = pool.heal(&Policy::default(), &nodes, &paced).unwrap();
	assert_eq!(first.repaired, 3);
	assert!(
		first.budget_exhausted,
		"a spent budget is reported, not raised"
	);
	assert!(first.checked < blobs.len(), "it stopped early on purpose");

	let rest = pool
		.heal(&Policy::default(), &nodes, &HealOpts {
			missing_for_secs: 0,
			budget: Budget::unlimited(),
		})
		.unwrap();
	assert!(!rest.budget_exhausted);
	assert_eq!(rest.checked, blobs.len());
	assert_eq!(first.repaired + rest.repaired, blobs.len());
	assert_eq!(
		pool.heal(&Policy::default(), &nodes, &paced).unwrap().short,
		0,
		"the drain finished, in its own time"
	);
}

/// **The loudest number.** `worst_copies` is only meaningful when
/// `checked > 0` — and then a `0` means a reachable blob is at zero copies,
/// which is the one census line nobody may mistake for "nothing to say".
#[test]
fn heal_reports_a_blob_at_zero_copies_as_zero() {
	let (pool, _dir) = pool("heal_zero");
	let (head, _) = pool
		.snapshot("chunk", &dbish(5_000, 83), &Budget::unlimited())
		.unwrap();
	let blobs = pool.blobs_of(&head).unwrap();
	// A chunk, not the manifest — the walk still has to reach it by name
	let victim = blobs[1];
	pool.store().delete(&victim).unwrap();

	// No wire: heal can count and report, but cannot conjure a local copy
	// of content this node no longer holds.
	let one = Policy {
		blobs: Width::Count(1),
		..Default::default()
	};
	let healed = pool
		.heal(&one, &[pool.self_node()], &HealOpts {
			missing_for_secs: 0,
			budget: Budget::unlimited(),
		})
		.unwrap();
	assert_eq!(healed.checked, blobs.len());
	assert_eq!((healed.short, healed.repaired), (1, 0));
	assert_eq!(
		healed.worst_copies, 0,
		"zero from a pass that looked is a blob at zero copies"
	);
	assert_eq!(healed.unreadable_heads, 0);
}

/// One dataset's manifest is gone; heal still tends the others and counts
/// the head it had to skip. GC, whose mark set authorizes deletion, is the
/// strict twin: the same pool refuses to sweep at all.
#[test]
fn heal_survives_an_unreadable_manifest_and_gc_refuses_to() {
	let (pool, _dir) = pool("heal_unreadable");
	let (broken, _) = pool
		.snapshot("chunk", &dbish(2_000, 89), &Budget::unlimited())
		.unwrap();
	let (fine, _) = pool
		.snapshot("tank", &dbish(2_000, 97), &Budget::unlimited())
		.unwrap();
	pool.store().delete(&broken.head.manifest).unwrap();

	let one = Policy {
		blobs: Width::Count(1),
		..Default::default()
	};
	let healed = pool
		.heal(&one, &[pool.self_node()], &HealOpts {
			missing_for_secs: 0,
			budget: Budget::unlimited(),
		})
		.unwrap();
	assert_eq!(
		healed.unreadable_heads, 1,
		"the skip is counted, not hidden"
	);
	assert_eq!(
		healed.checked,
		pool.blobs_of(&fine).unwrap().len(),
		"the readable dataset was still tended, blob for blob"
	);
	assert_eq!(healed.worst_copies, 1);

	assert!(
		matches!(
			pool.gc(&Policy::default(), SECS_IN_DAY),
			Err(PoolError::NotFound(_))
		),
		"an incomplete mark set never authorizes a sweep"
	);
}

// ── a blob sealed here, held there ─────────────────────────────────────

/// **M2's sentence, with two real pools under it.** A snapshot sealed
/// against north's pool ends up, byte for byte, in south's — the seal places
/// the manifest and the heal pass carries the rest, and every copy is a file
/// in the other folder.
///
/// The doc is not here (it lives in `common`, which depends on this crate and
/// not the other way round), so the placement set is spelled out; the same
/// walk with a signed doc naming both boxes, over real sockets, is
/// `talebox::blob::tests::a_snapshot_sealed_at_north_appears_at_south`.
#[test]
fn a_snapshot_sealed_here_ends_up_in_the_other_pool() {
	let (north, _north_dir) = pool("crossing_north");
	let (south, _south_dir) = pool("crossing_south");
	// Two boxes, two households. Not `self_node()` for either: that reads the
	// one `POOL_HOUSEHOLD` this process has, and two boxes under one roof are
	// one household, which a count would count as one copy.
	let north_node = Node::new(north.node_public(), "north");
	let south_node = Node::new(south.node_public(), "south");
	assert_ne!(
		north_node.key, south_node.key,
		"two pools, two minted node keys"
	);
	let nodes = vec![north_node, south_node.clone()];

	north.set_placer(Arc::new(Sneakernet {
		source: Store::new(north.root()).unwrap(),
		holders: BTreeMap::from([(south_node.key, Store::new(south.root()).unwrap())]),
	}));

	let data = dbish(20_000, 79);
	let (head, _) = north
		.snapshot("chunk", &data, &Budget::unlimited())
		.unwrap();
	let blobs = north.blobs_of(&head).unwrap();
	assert!(blobs.len() > 4, "a manifest and several chunks");
	assert!(
		!blobs.iter().any(|a| south.store().has(a)),
		"south starts empty"
	);

	// The seal's own claim, which is the call `common::init::backup` makes on
	// every snapshot: the manifest, ranked over both boxes.
	let durable = north
		.ensure_durable(&head.head.manifest, &Policy::default(), &nodes)
		.unwrap();
	assert_eq!((durable.copies, durable.households), (2, 2));
	assert_eq!(
		durable.shortfall, None,
		"two households is what the default policy asks for"
	);
	assert!(south.store().has(&head.head.manifest));

	// …and the heal pass carries the chunks the manifest names.
	let healed = north
		.heal(&Policy::default(), &nodes, &HealOpts {
			missing_for_secs: 0,
			budget: Budget::unlimited(),
		})
		.unwrap();
	assert_eq!(healed.checked, blobs.len());
	assert_eq!(
		healed.repaired,
		blobs.len() - 1,
		"everything except the manifest the seal had already placed"
	);
	assert_eq!(healed.worst_copies, 2, "nothing is left below policy");
	assert!(healed.bytes_copied > 0);

	for address in &blobs {
		assert!(south.store().has(address), "{address} never crossed");
		assert_eq!(
			south.store().get(address).unwrap(),
			north.store().get(address).unwrap(),
			"and `Store::get` re-hashes, so this is the address's own word"
		);
	}
	// A pass over a pool that is already at policy is quiet, and forgets it
	// ever worried — no ledger, nothing to say, nothing copied twice.
	let again = north
		.heal(&Policy::default(), &nodes, &HealOpts::default())
		.unwrap();
	assert_eq!((again.short, again.repaired, again.deferred), (0, 0, 0));
	assert_eq!(again.worst_copies, 2);
	assert!(HealLedger::read(&north.heal_ledger_path()).since.is_empty());
}

// ── the freshness gate ─────────────────────────────────────────────────

#[test]
fn a_partition_blocks_the_sweep_but_not_the_marking() {
	let (pool, dir) = pool("partition");
	let node = node_key(&dir);
	let data = dbish(1_000, 71);

	// Ours is current; the other owner's dataset was last heard from ten
	// days ago, which from here is exactly what a partition looks like.
	let (mine, _) = pool.snapshot("chunk", &data, &Budget::unlimited()).unwrap();
	let (theirs, _) = pool
		.snapshot("tank", &dbish(1_000, 73), &Budget::unlimited())
		.unwrap();
	pool
		.heads()
		.accept(&node.sign(Head {
			seq: 2,
			secs: crate::now_secs() - 10 * SECS_IN_DAY,
			..theirs.head.clone()
		}))
		.unwrap();

	let orphan = pool.put_sealed(b"referenced by nobody").unwrap();
	age_out(&pool, &orphan, 2 * SECS_IN_DAY);
	let before = pool.store().addresses().unwrap().len();

	let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	let skipped = result.skipped.expect("the gate should have tripped");
	let crate::scrub::GcSkipped::StaleHead {
		dataset,
		head_age_secs,
		..
	} = &skipped
	else {
		panic!("the freshness gate, not another one: {skipped:?}");
	};
	assert_eq!(dataset, "tank");
	assert!(head_age_secs.unwrap() > SECS_IN_DAY);

	// Nothing was deleted: not the orphan, not a head retention would have
	// dropped. GC starvation during a long partition is the accepted cost.
	assert_eq!((result.swept, result.bytes_freed), (0, 0));
	assert_eq!(result.heads_dropped, 0);
	assert!(pool.store().has(&orphan));
	assert_eq!(pool.store().addresses().unwrap().len(), before);

	// …but the marking still happened, and reported. A pass that says
	// nothing is indistinguishable from a pass that never ran.
	let reachable: HashSet<Address> = pool
		.blobs_of(&mine)
		.unwrap()
		.into_iter()
		.chain(pool.blobs_of(&theirs).unwrap())
		.collect();
	assert_eq!(result.marked, reachable.len());
	assert!(result.marked > 0);
	assert_eq!(result.heads_kept, 3);

	// The other owner comes back; the same pass now sweeps.
	pool
		.heads()
		.accept(&node.sign(Head {
			seq: 3,
			secs: crate::now_secs(),
			..theirs.head
		}))
		.unwrap();
	let result = pool.gc(&Policy::default(), SECS_IN_DAY).unwrap();
	assert_eq!(result.skipped, None);
	assert_eq!(result.swept, 1);
	assert!(!pool.store().has(&orphan));
	assert_eq!(pool.restore("chunk").unwrap(), data);
}

/// A wire that answers "held" for everything but `short`, and holds every
/// pass at `gate` on its first question — so two passes are provably
/// mid-flight together, both past the point where they read the ledger.
/// A `before_place` gate delays this pass's one repair until the other
/// pass has finished and written.
struct Rendezvous {
	short: Address,
	gate: Arc<std::sync::Barrier>,
	asked: std::sync::atomic::AtomicBool,
	before_place: Option<Arc<std::sync::Barrier>>,
}

impl Placer for Rendezvous {
	fn place(&self, _address: &Address, _node: &Node) -> PoolResult<bool> {
		if let Some(gate) = &self.before_place {
			gate.wait();
		}
		Ok(true)
	}
	fn holds(&self, address: &Address, _node: &Node) -> PoolResult<bool> {
		if !self.asked.swap(true, Ordering::SeqCst) {
			self.gate.wait();
		}
		Ok(*address != self.short)
	}
}

/// **Two passes finishing together lose no sighting.** The ledger was a
/// whole-file read at the start of a pass and a whole-file write at the
/// end: the CLI's heal beside the daemon's — or a budgeted pass beside a
/// full one — wrote its older view over the other's sighting, and the
/// hysteresis window restarted for a blob that had been short all along
/// (POOL-7). The write folds in what landed since the read, under the
/// pool's lock.
#[test]
fn two_heal_passes_finishing_together_lose_no_sighting() {
	let dir = crate::tests::TmpDir::new("pool", "heal_race");
	let (family, node_path) = (dir.join("keys/family.k"), dir.join("keys/node.k"));
	let open = || Pool::open_at(dir.join("pool"), &family, &node_path).unwrap();
	let pool = open();
	let (head, _) = pool
		.snapshot("chunk", &dbish(20_000, 139), &Budget::unlimited())
		.unwrap();
	let mut blobs = pool.blobs_of(&head).unwrap();
	blobs.sort();
	let (first, last) = (blobs[0], *blobs.last().unwrap());
	assert_ne!(first, last);
	let remote = Node::new([9u8; 32], "north");
	let nodes = [pool.self_node(), remote];
	let policy = Policy {
		blobs: Width::Count(2),
		..Default::default()
	};

	let started = Arc::new(std::sync::Barrier::new(2));
	let a_done = Arc::new(std::sync::Barrier::new(2));
	// A: a full pass that finds the last blob short and writes it down
	let a = pool.with_placer(Arc::new(Rendezvous {
		short: last,
		gate: started.clone(),
		asked: Default::default(),
		before_place: None,
	}));
	// B: a budgeted pass that repairs the first blob and stops, writing its
	// ledger — read before A wrote — after A is done
	let b = open().with_placer(Arc::new(Rendezvous {
		short: first,
		gate: started.clone(),
		asked: Default::default(),
		before_place: Some(a_done.clone()),
	}));

	let (ra, rb) = std::thread::scope(|s| {
		let ra = s.spawn(|| {
			let r = a
				.heal(&policy, &nodes, &HealOpts {
					missing_for_secs: 60 * 60,
					budget: Budget::unlimited(),
				})
				.unwrap();
			a_done.wait();
			r
		});
		let rb = s.spawn(|| {
			b.heal(&policy, &nodes, &HealOpts {
				missing_for_secs: 0,
				budget: Budget {
					max_new_blobs: Some(1),
					..Default::default()
				},
			})
			.unwrap()
		});
		(ra.join().unwrap(), rb.join().unwrap())
	});
	assert_eq!((ra.short, ra.deferred), (1, 1), "A saw the last blob short");
	assert!(
		rb.budget_exhausted && rb.repaired == 1,
		"B repaired one and stopped"
	);

	let ledger = HealLedger::read(&a.heal_ledger_path());
	assert!(
		ledger.since.contains_key(&last),
		"A's sighting survives B's write: {:?}",
		ledger.since.keys().collect::<Vec<_>>()
	);
	assert!(!ledger.since.contains_key(&first), "B's repair stands");
}
