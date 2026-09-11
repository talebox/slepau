//! Two nodes, one blob, and the round trip that makes M2 true.
//!
//! These run the real thing: two pools in two temp folders, two front doors
//! ([`crate::web::routes`], so the blob rows are reached through the very
//! decision table a browser hits), one placement doc naming both, and a
//! [`pool::Placer`] going out over HTTP between them. What is *not* faked
//! here is the part that matters — a claim really does make the receiving
//! node fetch the bytes, re-derive the address and refuse them if it
//! doesn't match.

// `fs` and `PathBuf` ride along for the submodules' `use super::*`.
use std::{
	fs,
	net::SocketAddr,
	path::{Path, PathBuf},
};

use common::{
	federation::{BoxEntry, SignedDoc, Tier},
	utils::MutexRecover,
};
use pool::{Policy, Width, release::RootKey, scrub::HealOpts, seal::write_key32};

use super::*;
use crate::web::Dist;

/// The root that signs this fixture's docs. Never on disk anywhere.
fn root() -> RootKey { RootKey::from_bytes([7u8; 32]) }

/// A scratch folder that takes itself away again, unless the test failed —
/// the pool on disk at the moment of the assertion is the post-mortem.
/// The guard is the workspace's one (`common::test_env::TmpDir`,
/// docs/dedup_2026-08-30.md 2.16); this shim only keeps the module's
/// one-argument call shape and the `.0` its submodules reach.
struct TmpDir(common::test_env::TmpDir);

impl TmpDir {
	fn new(test: &str) -> Self { Self(common::test_env::TmpDir::new("talebox_blob", test)) }
}

impl std::ops::Deref for TmpDir {
	type Target = Path;
	fn deref(&self) -> &Path { &self.0 }
}

/// One node: its pool, its plane, its door, and where the others reach it.
struct Box_ {
	_dir: TmpDir,
	name: String,
	/// The Ed25519 *public* half. Derived, never the raw secret byte — the
	/// doc enrolls verifying keys, and a fixture that put the secret in the
	/// doc would refuse every signature it then made.
	pk: [u8; 32],
	household: &'static str,
	addr: String,
	pool: &'static Pool,
	plane: Arc<Plane>,
}

impl Box_ {
	/// Binds a port and opens a pool, but does not serve yet — the doc has
	/// to name both nodes' real ports, and a port is only real once bound.
	async fn open(
		test: &str,
		secret: u8,
		household: &'static str,
	) -> (Self, tokio::net::TcpListener, Arc<Fed>) {
		let dir = TmpDir::new(test);
		let node_key = dir.0.join("keys/node.k");
		// Pinned rather than minted, so the doc can name this box before its
		// pool has ever been opened.
		write_key32(&node_key, &[secret; 32]).unwrap();
		let pool =
			Pool::open_at(dir.0.join("pool"), &dir.0.join("keys/family.k"), &node_key).unwrap();
		let pool: &'static Pool = std::boxed::Box::leak(std::boxed::Box::new(pool));
		let fed = Arc::new(
			Fed::open(pool.root(), root().public())
				.unwrap()
				.as_node(pool.node_public()),
		);
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let port = listener.local_addr().unwrap().port();
		let plane = Arc::new(Plane::new(
			fed.clone(),
			BlobKey::from_bytes([secret; 32]),
			pool,
		));
		let pk = pool.node_public();
		(
			Self {
				_dir: dir,
				name: Doc::node_name(&pk),
				pk,
				household,
				addr: format!("http://127.0.0.1:{port}"),
				pool,
				plane,
			},
			listener,
			fed,
		)
	}

	/// The placement candidate the other box's [`Placer`] is handed. Built
	/// here rather than through `Pool::self_node`, which reads the one
	/// `POOL_HOUSEHOLD` this process has — two boxes under one roof would be
	/// one household, and a count would count one copy.
	fn as_node(&self) -> Node { Node::new(self.pk, self.household.to_owned()) }

	fn entry(&self, tier: Tier) -> BoxEntry {
		BoxEntry {
			key: self.pk,
			household: self.household.into(),
			share: 1,
			at: vec![self.addr.clone()],
			root: tier == Tier::Root,
			blind: tier == Tier::Blind,
			mobile: false,
			pin: vec![],
		}
	}
}

/// Two boxes, both serving, both holding the same signed record.
async fn pair(test: &str) -> (Box_, Box_) { tiered(test, Tier::Member).await }

/// Something the chunker cuts into more than one piece, so a snapshot is a
/// manifest *and* chunks and "the blob crossed" is not one file's luck.
/// `pool`'s own `dbish` is `#[cfg(test)]`-private to that crate.
fn dbish(records: usize, seed: u64) -> Vec<u8> {
	let mut x = seed | 1;
	let mut out = String::from("[\n");
	for i in 0..records {
		x ^= x << 13;
		x ^= x >> 7;
		x ^= x << 17;
		out.push_str(&format!(
			"\t{{\"id\":{i},\"v\":\"{x:016x}{:016x}\"}},\n",
			x.rotate_left(19)
		));
	}
	out.push_str("]\n");
	out.into_bytes()
}

/// …with south's tier as an argument, because "a blind holder" is a record
/// entry and nothing else.
async fn tiered(test: &str, south_tier: Tier) -> (Box_, Box_) {
	tiered_with(test, south_tier, false).await
}

/// [`tiered`], plus whether south drives away — a flag that lives on the
/// entry, not the tier.
async fn tiered_with(test: &str, south_tier: Tier, south_mobile: bool) -> (Box_, Box_) {
	let (north, north_listener, north_fed) = Box_::open(test, 1, "north").await;
	let (south, south_listener, south_fed) = Box_::open(test, 2, "south").await;

	// North is the root: `check` refuses a record with no box that can sign
	// the next one.
	let mut doc =
		Doc::bootstrap_at(&north.name, north.pk, "north", vec![north.addr.clone()]);
	doc
		.boxes
		.insert(north.name.clone(), north.entry(Tier::Root));
	let mut south_entry = south.entry(south_tier);
	south_entry.mobile = south_mobile;
	doc.boxes.insert(south.name.clone(), south_entry);
	doc.dataset_defaults.blobs = Width::Count(2);
	let signed = SignedDoc::sign(&root(), &doc).unwrap();
	north_fed.accept(&signed).unwrap();
	south_fed.accept(&signed).unwrap();

	for (listener, plane) in [
		(north_listener, north.plane.clone()),
		(south_listener, south.plane.clone()),
	] {
		let router = crate::web::routes(Dist::Dir("web/dist".into()), None, Some(plane));
		tokio::spawn(async move {
			axum::serve(
				listener,
				router.into_make_service_with_connect_info::<SocketAddr>(),
			)
			.await
			.ok();
		});
	}
	// The doors are listening the moment `bind` returned; `serve` only has to
	// win the race to `accept`, which the first connect attempt will wait for.
	(north, south)
}

// Blind cells — authored from the contract only (AGENTS.md's blind rule):
// docs + promises.toml + this file's harness above, with every
// implementation body fenced off from the author. Failures there are
// findings, not mistakes.
mod blind;

// ── the round trip ───────────────────────────────────────────────────────

/// **M2's missing piece, end to end.** North seals a blob; north's placer
/// posts a claim to south; south pulls the bytes back off north, re-derives
/// the address and stores them. `place` answers `true` only once south
/// actually holds it, which is what [`pool::Placer`]'s contract says.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_claim_makes_the_holder_pull_the_bytes_and_verify_them() {
	let (north, south) = pair("round_trip").await;
	let address = north.pool.put_sealed(b"the family album, sealed").unwrap();
	assert!(!south.pool.store().has(&address), "south starts empty");

	assert!(
		!Placer::holds(&*north.plane, &address, &south.as_node()).unwrap(),
		"…and says so when asked"
	);
	assert!(
		north.plane.place(&address, &south.as_node()).unwrap(),
		"the claim should come back true only once south holds it"
	);
	assert!(
		south.pool.store().has(&address),
		"and it does: the bytes went over HTTP, not over the wire"
	);
	// The bytes are the bytes, byte for byte — south verified them against
	// the address before it wrote them, and so does this.
	assert_eq!(
		south.pool.store().get(&address).unwrap(),
		north.pool.store().get(&address).unwrap()
	);
	assert!(
		Placer::holds(&*north.plane, &address, &south.as_node()).unwrap(),
		"the census endpoint now says yes"
	);
	// A re-claim is free and still true: `ensure_durable` runs on every
	// snapshot, and a federation that has settled re-claims everything.
	assert!(north.plane.place(&address, &south.as_node()).unwrap());
}

/// The whole pool, through the pool's own API — the seam this was written
/// for. `ensure_durable` asks for two copies in two households and gets
/// them, with no shortfall, which is the first time that sentence has been
/// true across two boxes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ensure_durable_reaches_two_households() {
	let (north, south) = pair("durable").await;
	north.pool.set_placer(north.plane.clone());
	let address = north.pool.put_sealed(b"a photo of the campsite").unwrap();
	let nodes = vec![north.as_node(), south.as_node()];

	let durable = north
		.pool
		.ensure_durable(&address, &Policy::default(), &nodes)
		.unwrap();
	assert_eq!(durable.copies, 2);
	assert_eq!(durable.households, 2);
	assert!(durable.shortfall.is_none(), "{durable:?}");
	assert!(south.pool.store().has(&address));
}

/// **M2's acceptance sentence, in one process.** *A blob sealed at north
/// appears at south per policy without a human.*
///
/// The real seal — [`pool::Pool::snapshot`], chunked and deduped, the very
/// call `common::init::backup` makes every two hours — and then the two lines
/// that used to be hardcoded: the placement set and the policy come off the
/// **doc**, exactly as `common::init::backup::placement` now reads them. The
/// seal's own `ensure_durable` places the manifest; the heal pass carries the
/// chunks it names. Every byte crosses the node-key-authenticated HTTP plane
/// and is re-derived against its address before south writes it.
///
/// Nothing in here is a human, a hardcoded node list, or a `[self_node()]`.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_snapshot_sealed_at_north_appears_at_south() {
	let (north, south) = pair("sealed_at_north").await;
	north.pool.set_placer(north.plane.clone());
	let doc = north.plane.doc().expect("both boxes hold the signed doc");

	// The two values `durability()` reads off the record, and nothing else.
	let dataset = "chunk";
	let nodes = doc.placement_nodes();
	let policy = doc.policy_for(dataset).pool();
	assert_eq!(
		nodes.len(),
		2,
		"the record names both boxes as placement nodes"
	);
	assert_eq!(policy.blobs, Width::Count(2));

	let (head, stats) = north
		.pool
		.snapshot(dataset, &dbish(20_000, 83), &Budget::unlimited())
		.unwrap();
	assert!(stats.chunks > 1, "a manifest and several chunks");
	let blobs = north.pool.blobs_of(&head).unwrap();
	assert!(
		!blobs.iter().any(|a| south.pool.store().has(a)),
		"south starts empty"
	);

	// The seal's claim on the new head's manifest.
	let durable = north
		.pool
		.ensure_durable(&head.head.manifest, &policy, &nodes)
		.unwrap();
	assert_eq!((durable.copies, durable.households), (2, 2));
	assert_eq!(
		durable.shortfall, None,
		"two households is what the record's policy asks for, and both answered"
	);
	assert!(south.pool.store().has(&head.head.manifest));

	// …and the pass that closes the rest. `missing_for_secs: 0` because this
	// is a test: a scheduled pass is never given it (`talebox::heal`).
	let pool = north.pool;
	let (policy_, nodes_) = (policy.clone(), nodes.clone());
	let healed = tokio::task::spawn_blocking(move || {
		pool.heal(&policy_, &nodes_, &HealOpts {
			missing_for_secs: 0,
			budget: Budget::unlimited(),
		})
	})
	.await
	.unwrap()
	.unwrap();
	assert_eq!(healed.checked, blobs.len());
	assert_eq!(
		healed.repaired,
		blobs.len() - 1,
		"everything except the manifest the seal had already placed"
	);
	assert_eq!(healed.worst_copies, 2, "nothing is left below policy");

	for address in &blobs {
		assert!(
			south.pool.store().has(address),
			"{address} never crossed the plane"
		);
		assert_eq!(
			south.pool.store().get(address).unwrap(),
			north.pool.store().get(address).unwrap(),
			"and `Store::get` re-hashes, so this is the address's own word"
		);
	}
}

/// **Pins hold, never count.** A mobile box is not in the record's
/// placement set, so the seal never ranks over it and the pool reports the
/// shortfall instead of counting a copy that is about to drive away.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_mobile_box_is_not_a_copy() {
	let (north, south) = tiered_with("mobile", Tier::Member, true).await;
	north.pool.set_placer(north.plane.clone());
	let doc = north.plane.doc().unwrap();

	let nodes = doc.placement_nodes();
	assert_eq!(nodes.len(), 1, "only north is eligible to be counted");

	let address = north.pool.put_sealed(b"the family album, sealed").unwrap();
	let durable = north
		.pool
		.ensure_durable(&address, &doc.policy_for("chunk").pool(), &nodes)
		.unwrap();
	assert_eq!((durable.copies, durable.households), (1, 1));
	assert!(
		durable.shortfall.is_some(),
		"a pool that believes a blob is safe and then watches it leave in a \
		 rucksack is worse than one that admits a shortfall"
	);
	assert!(
		!south.pool.store().has(&address),
		"and nothing was even offered to it by placement"
	);
}

/// A claim for something no named source actually has is refused rather
/// than remembered: `place` comes back `false`, the shortfall stays honest,
/// and nothing lands on the receiving disk.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_claim_for_bytes_nobody_has_is_refused() {
	let (north, south) = pair("missing").await;
	// A perfectly well-formed address that was never sealed anywhere.
	let address = Address::of(b"a photo nobody ever took");
	assert!(!north.plane.place(&address, &south.as_node()).unwrap());
	assert!(!south.pool.store().has(&address));
}

/// **The address is the trust.** A source that answers a pull with bytes
/// that hash to something else is not believed, whoever it is: the claim
/// fails and the disk stays clean. Without this a compromised peer could
/// hand a blind holder anything it liked under a name the family trusts.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bytes_that_dont_hash_to_the_address_never_reach_the_disk() {
	let (north, south) = pair("wrong_bytes").await;
	let real = north.pool.put_sealed(b"the family album, sealed").unwrap();
	let lie = Address::of(b"what the claim will say it is");
	assert_ne!(real, lie);

	// North really is serving *something*, so this isn't a 404 in disguise:
	// the claim names `lie`, north's blob endpoint has no such address.
	let claim = Claim {
		address: lie.to_string(),
		dataset: String::new(),
		from: vec![north.addr.clone()],
	};
	let auth = south
		.plane
		.key
		.authorize("POST", crate::web::routing::CLAIM, pool::now_secs())
		.header();
	let (status, _) = Http::fetch(
		&south.addr,
		"POST",
		crate::web::routing::CLAIM,
		Some(auth),
		serde_json::to_vec(&claim).unwrap(),
	)
	.await
	.unwrap();
	assert_eq!(status, StatusCode::BAD_GATEWAY);
	assert!(!south.pool.store().has(&lie));
	assert!(!south.pool.store().has(&real));
}

// ── who may ask ────────────────────────────────────────────────────────

/// The only way bytes leave a node, and it is not open.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_blob_endpoint_refuses_an_unsigned_request() {
	let (north, south) = pair("unsigned").await;
	let address = north.pool.put_sealed(b"the family album, sealed").unwrap();
	let path = format!("{}{address}", crate::web::routing::BLOB);

	let (status, _) = Http::fetch(&north.addr, "GET", &path, None, vec![])
		.await
		.unwrap();
	assert_eq!(
		status,
		StatusCode::UNAUTHORIZED,
		"no Authorization at all is a 401 with a challenge"
	);

	// A stranger's key: the signature is perfectly valid and the doc has
	// never heard of it, which is the whole of the access story.
	let stranger = BlobKey::from_bytes([9u8; 32]);
	let auth = stranger.authorize("GET", &path, pool::now_secs()).header();
	let (status, _) = Http::fetch(&north.addr, "GET", &path, Some(auth), vec![])
		.await
		.unwrap();
	assert_eq!(status, StatusCode::FORBIDDEN);

	// …and an enrolled peer gets the bytes.
	let auth = south
		.plane
		.key
		.authorize("GET", &path, pool::now_secs())
		.header();
	let (status, bytes) = Http::fetch(&north.addr, "GET", &path, Some(auth), vec![])
		.await
		.unwrap();
	assert_eq!(status, StatusCode::OK);
	assert_eq!(Address::of(&bytes), address);
}

/// A signature is spent on the request it was made for. Pinned here as well
/// as in `common::blob` because this is where it actually protects
/// something: the claim endpoint writes to disk and the blob endpoint does
/// not.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_signature_for_one_path_is_not_a_key_to_another() {
	let (north, south) = pair("bound").await;
	let address = north.pool.put_sealed(b"the family album, sealed").unwrap();
	let path = format!("{}{address}", crate::web::routing::BLOB);
	let auth = south
		.plane
		.key
		.authorize("GET", "/pool/blob/deadbeef", pool::now_secs())
		.header();
	let (status, _) = Http::fetch(&north.addr, "GET", &path, Some(auth), vec![])
		.await
		.unwrap();
	assert_eq!(status, StatusCode::FORBIDDEN);
}

/// The census answers 200 or 404 and never a redirect — a copy counted off
/// a 307 is a copy that lives somewhere else.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_census_endpoint_is_a_yes_or_a_no() {
	let (north, south) = pair("census").await;
	let here = north.pool.put_sealed(b"the family album, sealed").unwrap();
	let elsewhere = Address::of(b"a photo nobody ever took");
	for (address, expected) in [(here, StatusCode::OK), (elsewhere, StatusCode::NOT_FOUND)]
	{
		let path = format!("{}{address}", crate::web::routing::HOLDS);
		let auth = south
			.plane
			.key
			.authorize("GET", &path, pool::now_secs())
			.header();
		let (status, bytes) = Http::fetch(&north.addr, "GET", &path, Some(auth), vec![])
			.await
			.unwrap();
		assert_eq!(status, expected);
		assert!(bytes.is_empty(), "the census never carries a copy");
	}
}

// ── the claim budget ───────────────────────────────────────────────────

#[test]
fn a_spent_claim_budget_stops_accepting() {
	let claims = Claims {
		budget: Budget {
			max_new_blobs: Some(2),
			..Budget::unlimited()
		},
		spent: Mutex::new(SealStats::default()),
	};
	assert!(claims.charge(10));
	assert!(claims.charge(10));
	assert!(
		!claims.charge(10),
		"an enrolled peer may not fill this box's disk just by asking often"
	);
	// A pull that failed gives its reservation back, or one unreachable
	// source would cost the budget a blob forever.
	claims.refund(1, 10);
	assert!(claims.charge(10));
}

#[test]
fn a_byte_budget_counts_bytes() {
	let claims = Claims {
		budget: Budget {
			max_new_bytes: Some(100),
			..Budget::unlimited()
		},
		spent: Mutex::new(SealStats::default()),
	};
	assert!(claims.charge(60));
	assert!(!claims.charge(60));
	assert!(claims.charge(40), "exactly at the cap is inside it");
	// A pull reserves the ceiling and gives back what it didn't use, so a
	// family whose blobs are 64 KiB doesn't spend a gigabyte on eight of
	// them — the blob still counts, the bytes come back.
	claims.refund(0, 90);
	assert_eq!(
		claims.spent.mlock().new_chunks,
		2,
		"a refused charge costs nothing, and a refund of bytes keeps the blob"
	);
	assert!(claims.charge(90));
}

// ── the transport's parse ──────────────────────────────────────────────

#[test]
fn an_address_without_a_scheme_is_refused_rather_than_guessed() {
	assert_eq!(
		address("https://south.example").unwrap(),
		(true, "south.example".into(), 443)
	);
	assert_eq!(
		address("http://127.0.0.1:4000/").unwrap(),
		(false, "127.0.0.1".into(), 4000)
	);
	// Guessing wrong is either a failed dial or a plaintext one.
	assert!(address("south.example:4000").is_err());
	assert!(address("http://").is_err());
}

/// A blind holder is a legitimate puller — it stores ciphertext and
/// verifies it by address, which is the entire point of the tier. What it
/// may not do is *serve plaintext*, and that refusal lives at the front
/// door (`crate::web`), not here.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_blind_holder_may_still_be_claimed_into() {
	let (north, south) = tiered("blind", Tier::Blind).await;
	let address = north.pool.put_sealed(b"the family album, sealed").unwrap();
	assert!(north.plane.place(&address, &south.as_node()).unwrap());
	assert!(
		south.pool.store().has(&address),
		"a keyless box holds ciphertext it cannot read, and verifies every byte"
	);
}

/// **A blind holder serves what it is for.** Enrolled peers pull its
/// ciphertext exactly as from a member — the tier keeps it out of the
/// *plaintext* paths, never out of the blob plane, or its copy would be
/// unpullable storage. The pull is the same node-key-authenticated GET
/// every holder answers.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_blind_holder_serves_ciphertext_to_an_enrolled_peer() {
	let (north, south) = tiered("blind_serves", Tier::Blind).await;
	let address = north.pool.put_sealed(&dbish(48, 9)).unwrap();
	assert!(north.plane.place(&address, &south.as_node()).unwrap());
	assert!(
		south.pool.store().has(&address),
		"precondition: the blind holder has the ciphertext"
	);

	let path = format!("{}{address}", crate::web::routing::BLOB);
	let auth = north
		.plane
		.key
		.authorize("GET", &path, pool::now_secs())
		.header();
	let (status, bytes) = Http::fetch(&south.addr, "GET", &path, Some(auth), vec![])
		.await
		.unwrap();
	assert_eq!(status, StatusCode::OK);
	assert_eq!(
		Address::of(&bytes),
		address,
		"the copy that crossed is the address's own bytes"
	);
}

/// …and the same address on the same box answers a browser with no bytes
/// and no page. The blob plane is node-key authenticated on every tier; a
/// blind holder is never a browser-facing answerer.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_blind_holder_answers_a_browser_with_no_bytes() {
	let (north, south) = tiered("blind_browser", Tier::Blind).await;
	let address = north.pool.put_sealed(&dbish(48, 10)).unwrap();
	assert!(north.plane.place(&address, &south.as_node()).unwrap());
	assert!(
		south.pool.store().has(&address),
		"precondition: the blind holder has the ciphertext"
	);

	let path = format!("{}{address}", crate::web::routing::BLOB);
	let (status, _) = Http::fetch(&south.addr, "GET", &path, None, vec![])
		.await
		.unwrap();
	assert_eq!(
		status,
		StatusCode::UNAUTHORIZED,
		"a blind holder answered a browser instead of the challenge"
	);
}
