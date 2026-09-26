//! Two boxes, one journal, and the hop that empties it.
//!
//! The pen is a fake and everything else is real: two [`crate::blob::Plane`]s
//! in one process, one signed doc naming both, a front door
//! ([`crate::web::routes`], so the union rows are reached through the very
//! decision table a peer hits), a [`Journal`] on disk, and
//! [`deliver`] driving the whole verb over HTTP.
//!
//! **The pen is a fake on purpose.** `chunk`'s intake is `chunk`'s to test —
//! the five rules, the dedupe ring and the device attribution all have their
//! own suite. What is under test here is the transport: who may ask, which
//! box may answer, what crosses, and what a refusal does to a queue.
//!
//! Each test that registers an intake registers it under a **different
//! slepau**, because [`common::node::Plane`] is one per process and
//! `cargo test` runs these at once. A shared key would be two tests handing
//! each other's writes to each other's pen.

use std::{collections::BTreeSet, net::SocketAddr, path::Path, sync::Mutex as StdMutex};

use client::{
	journal::{Entry, Outcome},
	union::{Carried, Took},
};
use common::{
	blob::BlobKey,
	federation::{BoxEntry, DatasetEntry, Doc, Fed, SignedDoc, Write},
	node::Plane as NodePlane,
	utils::MutexRecover,
};
use pool::{
	Pool,
	head::{Applied, HEAD_FORMAT, Head, NodeKey, SignedHead},
	release::RootKey,
	seal::write_key32,
};

use super::*;
use crate::web::Dist;

/// The root that signs this fixture's docs. Never on disk anywhere.
fn root() -> RootKey { RootKey::from_bytes([11u8; 32]) }

/// A scratch folder that takes itself away again, unless the test failed —
/// the journal on disk at the moment of the assertion is the post-mortem.
/// The guard is the workspace's one (`common::test_env::TmpDir`,
/// docs/dedup_2026-08-30.md 2.16); this shim only keeps the module's
/// one-argument call shape.
struct TmpDir(common::test_env::TmpDir);

impl TmpDir {
	fn new(test: &str) -> Self {
		Self(common::test_env::TmpDir::new("talebox_union", test))
	}
}

impl std::ops::Deref for TmpDir {
	type Target = Path;
	fn deref(&self) -> &Path { &self.0 }
}

// ── the fake pen ───────────────────────────────────────────────────────

/// An [`Intake`] that remembers what it was handed, and can be told to
/// refuse everything.
///
/// Keyed per `(user, op)` and not per op, because that is the question the
/// trait asks and the reason it asks it: two campers colliding on a 32-bit
/// proquint must not make one of them invisible.
#[derive(Default)]
struct Pen {
	seen: StdMutex<BTreeSet<(String, String)>>,
	took: StdMutex<Vec<(String, String, Entry)>>,
	/// `Some` makes every `take` a refusal, in the pen's own words.
	refuses: Option<String>,
}

impl Pen {
	fn with_seen(seen: &[(&str, &str)]) -> Self {
		Self {
			seen: StdMutex::new(
				seen
					.iter()
					.map(|(u, o)| ((*u).to_owned(), (*o).to_owned()))
					.collect(),
			),
			..Default::default()
		}
	}

	fn refusing(why: &str) -> Self {
		Self {
			refuses: Some(why.to_owned()),
			..Default::default()
		}
	}

	/// Everything this pen took, as `(who carried it, whose it is, its op)`.
	fn took(&self) -> Vec<(String, String, String)> {
		self
			.took
			.mlock()
			.iter()
			.map(|(from, user, entry)| (from.clone(), user.clone(), entry.op.clone()))
			.collect()
	}
}

impl Intake for Pen {
	fn seen(&self, user: &str, op: &str) -> bool {
		self
			.seen
			.mlock()
			.contains(&(user.to_owned(), op.to_owned()))
	}

	fn take(
		&self,
		from: &str,
		user: &str,
		entry: &Entry,
	) -> Result<Took, common::error::Error> {
		if let Some(why) = &self.refuses {
			return Err(common::error::Error::Refused(why.clone()));
		}
		self
			.took
			.mlock()
			.push((from.into(), user.into(), entry.clone()));
		self
			.seen
			.mlock()
			.insert((user.to_owned(), entry.op.clone()));
		Ok(Took::new(Outcome::Applied, Some(7)))
	}
}

/// Registers a pen as `service`'s intake on this process's one node plane.
///
/// Through [`crate::fed::tests::plane`], like `canon/tests.rs::reader`:
/// [`NodePlane::install`] is once per process and every suite in this binary
/// shares the result, so this takes whichever plane is already there — and
/// that one plane must be the fed suite's, or it would carry no fed and a
/// box-signed session would resolve against no record at all.
fn pen(service: &'static str, pen: Pen) -> Arc<Pen> {
	let pen = Arc::new(pen);
	crate::fed::tests::plane();
	let plane = NodePlane::current().expect("the one plane");
	plane.register_intake(service, pen.clone());
	pen
}

/// **An [`Intake`] with the facts face only** — the fold lane's fake, and
/// the mailbox's inverse. It remembers the JSON facts `adopt_facts` was
/// handed, what it had before the cargo, and can be told to refuse as a
/// forged proof's adapter would.
#[derive(Default)]
struct Folder {
	held: StdMutex<BTreeSet<Held>>,
	got: StdMutex<Vec<serde_json::Value>>,
	/// `Some` makes every `adopt_facts` a refusal, in the pen's own words.
	refuses: Option<String>,
}

impl Folder {
	fn holding(held: &[(&str, &str)]) -> Self {
		Self {
			held: StdMutex::new(
				held
					.iter()
					.map(|(user, op)| Held::new(*user, *op))
					.collect(),
			),
			..Default::default()
		}
	}

	fn refusing(why: &str) -> Self {
		Self {
			refuses: Some(why.to_owned()),
			..Default::default()
		}
	}

	/// Every JSON fact this pen was handed, in order.
	fn got(&self) -> Vec<serde_json::Value> { self.got.mlock().clone() }
}

impl Intake for Folder {
	fn seen(&self, _user: &str, _op: &str) -> bool { false }

	fn take(
		&self,
		_from: &str,
		_user: &str,
		_entry: &Entry,
	) -> Result<Took, common::error::Error> {
		Err(common::error::Error::refused(
			"This pen folds facts; it doesn't take entries.",
		))
	}

	fn facts_held(&self) -> Option<Vec<Held>> {
		Some(self.held.mlock().iter().cloned().collect())
	}

	fn facts_cargo(&self, want: &[Held]) -> Option<Vec<serde_json::Value>> {
		Some(
			want
				.iter()
				.map(|held| serde_json::json!({ "author": held.user, "op": held.op }))
				.collect(),
		)
	}

	fn adopt_facts(
		&self,
		facts: &[serde_json::Value],
	) -> Result<usize, common::error::Error> {
		if let Some(why) = &self.refuses {
			return Err(common::error::Error::Refused(why.clone()));
		}
		let mut landed = 0;
		for fact in facts {
			self.got.mlock().push(fact.clone());
			let user = fact
				.get("author")
				.and_then(|v| v.as_str())
				.unwrap_or_default();
			let op = fact.get("op").and_then(|v| v.as_str()).unwrap_or_default();
			if self.held.mlock().insert(Held::new(user, op)) {
				landed += 1;
			}
		}
		Ok(landed)
	}
}

/// [`pen`]'s mirror: a facts-only fake under one slepau.
fn folder(service: &'static str, folder: Folder) -> Arc<Folder> {
	let folder = Arc::new(folder);
	crate::fed::tests::plane();
	let plane = NodePlane::current().expect("the one plane");
	plane.register_intake(service, folder.clone());
	folder
}

// ── the boxes ──────────────────────────────────────────────────────────

/// One node: its plane, its door, and where the other reaches it.
struct Box_ {
	_dir: TmpDir,
	name: String,
	pk: [u8; 32],
	addr: String,
	plane: Arc<Plane>,
}

impl Box_ {
	/// Binds a port and opens a pool, but does not serve yet — the doc has
	/// to name both nodes' real ports, and a port is only real once bound.
	async fn open(test: &str, secret: u8) -> (Self, tokio::net::TcpListener, Arc<Fed>) {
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
				addr: format!("http://127.0.0.1:{port}"),
				plane,
			},
			listener,
			fed,
		)
	}

	/// One household for both, because nothing on this plane asks a
	/// household question — who holds the *pen* is the record's writer
	/// column, and that is what these tests are about.
	fn entry(&self, root: bool) -> BoxEntry {
		BoxEntry {
			key: self.pk,
			household: "here".into(),
			share: 1,
			at: vec![self.addr.clone()],
			root,
			blind: false,
			mobile: false,
			pin: vec![],
		}
	}

	/// The dataset name a service's writes live under in these fixtures: the
	/// bare spelling the clean-install grammar allows, and `media` for kurji
	/// ([`common::conf::DATASET_ALIASES`] is what joins those two).
	fn dataset(&self, dataset: &str) -> String { dataset.to_owned() }

	/// A head signed with this box's own key — the very key the doc enrolls.
	/// The manifest points at nothing: what is under test here is what a head
	/// *says*, never what it stores.
	fn head(&self, dataset: &str, seq: u64, applied: Applied) -> SignedHead {
		NodeKey::load_or_mint(&self._dir.0.join("keys/node.k"))
			.unwrap()
			.sign(Head {
				format: HEAD_FORMAT,
				dataset: dataset.into(),
				manifest: pool::seal::Address::of(&seq.to_le_bytes()),
				seq,
				secs: pool::now_secs(),
				key_epoch: 0,
				applied,
			})
	}
}

/// Two boxes, both serving, both holding the same signed doc. North owns
/// everything it minted; south owns nothing of north's, which is the whole
/// shape of a carrier.
async fn pair(test: &str) -> (Box_, Box_) {
	let (north, north_listener, north_fed) = Box_::open(test, 1).await;
	let (south, south_listener, south_fed) = Box_::open(test, 2).await;

	let mut doc = Doc::bootstrap(&north.name, north.pk, "north");
	doc.boxes.insert(north.name.clone(), north.entry(true));
	doc.boxes.insert(south.name.clone(), south.entry(false));
	// A dataset with one named writer, so the fence has a writer to name and
	// the lane split has a mailbox to keep: after C2 `write = "member"` is
	// the fold lane, and only an explicit `write` keeps the entry lane.
	doc.datasets.insert("chunk".into(), DatasetEntry {
		write: Some(Write::Boxes(vec![north.name.clone()])),
		..Default::default()
	});
	// …and one the carrier mints itself, so a head the pen signs *for the
	// carrier's dataset* has a "not from the pen" to be.
	doc.datasets.insert("carried".into(), DatasetEntry {
		write: Some(Write::Boxes(vec![south.name.clone()])),
		..Default::default()
	});
	// The entry-lane cells need a mailbox, and after the lane split a mailbox
	// is what the record's `write` says: `vreji` and `media` are written here
	// exactly as their own services would write them, so an entry cargo still
	// takes `Intake::take` on the one writer. What those services do with
	// their names is their own suites'.
	for dataset in ["vreji", "media"] {
		doc.datasets.insert(dataset.into(), DatasetEntry {
			write: Some(Write::Boxes(vec![north.name.clone()])),
			..Default::default()
		});
	}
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
	(north, south)
}

/// A stage journal on disk with one write per `(user, op)`, in the order
/// given — the order is the run, and the run is what must not be torn.
fn staged(test: &str, writes: &[(&str, &str)]) -> (TmpDir, Arc<Mutex<Journal>>) {
	let dir = TmpDir::new(test);
	let mut journal = Journal::open(&*dir.0).unwrap();
	for (user, op) in writes {
		journal
			.accept_write(
				user,
				op,
				&format!("chunks/{op}/value"),
				"# Packing list\n",
				None,
				None,
				None,
				Some(1_700_000_000),
			)
			.unwrap();
	}
	(dir, Arc::new(Mutex::new(journal)))
}

/// One signed request at a box's door, as a peer the doc enrolls.
async fn post(
	from: &Box_,
	to: &Box_,
	path: &str,
	body: &impl Serialize,
) -> (StatusCode, Vec<u8>) {
	let auth = from
		.plane
		.key()
		.authorize("POST", path, pool::now_secs())
		.header();
	Http::fetch(
		&to.addr,
		"POST",
		path,
		Some(auth),
		serde_json::to_vec(body).unwrap(),
	)
	.await
	.unwrap()
}

// ── the round trip ─────────────────────────────────────────────────────

/// **D2's whole point, end to end.** South holds two campers' writes for a
/// dataset north owns. North already applied one of them; it asks for the
/// other, takes it, and both leave south's queue — one because it crossed,
/// one because it never had to.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_the_pen_lacks_rides_over_and_what_it_already_had_clears_for_free() {
	let (north, south) = pair("round_trip").await;
	let dataset = north.dataset("chunk");
	let pen = pen("chunk", Pen::with_seen(&[("john", "b")]));
	let (_dir, journal) = staged("round_trip", &[("anna", "a"), ("john", "b")]);

	let count = deliver(
		&south.plane,
		std::slice::from_ref(&north.addr),
		&dataset,
		&journal,
	)
	.await;

	assert_eq!(count.offered, 2, "both campers' writes were offered");
	assert_eq!(count.sent, 1, "the pen asked for the one it lacked");
	assert_eq!(count.known, 1, "…and said it already had the other");
	assert_eq!(count.cleared, 2, "both left the queue");
	assert_eq!(count.refused, 0);
	assert_eq!(
		journal.mlock().carried_count(),
		0,
		"the stage is empty: the campers' grey checks fill while they're off-grid"
	);
	// The one that crossed, and only that one. John's write never left
	// south's disk — an id was enough to clear it.
	assert_eq!(pen.took(), vec![(
		south.name.clone(),
		"anna".to_owned(),
		"a".to_owned()
	)]);
}

/// The offer's two lists, straight off the door, with no journal in the way.
/// Pinned separately because [`deliver`] can only tell you what it did with
/// the answer, not what the answer was.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_offer_comes_back_split_into_wanted_and_already_here() {
	let (north, south) = pair("offer").await;
	let _pen = pen("vreji", Pen::with_seen(&[("john", "b")]));
	let offer = Offer {
		dataset: north.dataset("vreji"),
		held: vec![Held::new("anna", "a"), Held::new("john", "b")],
	};
	let (status, body) = post(&south, &north, &offer_path(), &offer).await;
	assert_eq!(status, StatusCode::OK);
	let want: Want = serde_json::from_slice(&body).unwrap();
	assert_eq!(want.want, vec![Held::new("anna", "a")]);
	assert_eq!(want.known, vec![Held::new("john", "b")]);
}

// ── the lane ───────────────────────────────────────────────────────────

/// **The lane predicate, enumerated.** A record that names exactly one
/// writer is a mailbox; a member dataset, a root dataset, a list of writers,
/// a dataset the record never mentions and no record at all are all folds.
#[test]
fn the_lane_follows_the_records_one_writer_rule() {
	let mut doc = Doc::bootstrap("north", [1u8; 32], "here");
	let set = |doc: &mut Doc, dataset: &str, write: Write| {
		doc.datasets.insert(dataset.into(), DatasetEntry {
			write: Some(write),
			..Default::default()
		});
	};
	set(&mut doc, "member", Write::Member);
	set(&mut doc, "root", Write::Root);
	set(&mut doc, "one", Write::Boxes(vec!["north".into()]));
	set(
		&mut doc,
		"several",
		Write::Boxes(vec!["north".into(), "south".into()]),
	);

	assert_eq!(lane(Some(&doc), "member"), Lane::Fold);
	assert_eq!(lane(Some(&doc), "root"), Lane::Fold);
	assert_eq!(lane(Some(&doc), "one"), Lane::Mailbox);
	assert_eq!(lane(Some(&doc), "several"), Lane::Fold);
	// A dataset the record never names takes the defaults, which say member.
	assert_eq!(lane(Some(&doc), "unnamed"), Lane::Fold);
	// No record at all: nobody is named, so nothing is a mailbox.
	assert_eq!(lane(None, "one"), Lane::Fold);
}

/// **A fold cargo lands through the hop's one call.** The fake records the
/// JSON values it was handed; every landing is `Some`, and `take` — which a
/// mailbox cargo would have called — never fires.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_fold_cargo_folds_through_the_hops_one_call() {
	let (north, south) = pair("fold_cargo").await;
	let folder = folder("auth", Folder::default());
	let facts = vec![
		serde_json::json!({ "author": "anna", "op": "babab_babab" }),
		serde_json::json!({ "author": "john", "op": "lusab_babad" }),
	];
	let cargo = Cargo {
		dataset: north.dataset("auth"),
		entries: facts
			.iter()
			.map(|fact| Carried {
				user: fact["author"].as_str().unwrap().to_owned(),
				entry: fact.clone(),
			})
			.collect(),
	};
	let (status, body) = post(&south, &north, &cargo_path(), &cargo).await;
	assert_eq!(status, StatusCode::OK);
	let landings: Landings = serde_json::from_slice(&body).unwrap();
	assert_eq!(landings.landings.len(), 2, "one landing per fact");
	assert!(
		landings.landings.iter().all(|l| l.outcome.is_some()),
		"every named op in the adopted cargo is Some: {landings:?}"
	);
	assert_eq!(
		folder.got(),
		facts,
		"the pen got the facts, verbatim, in one call"
	);
}

/// **A fold offer is answered from the facts the box holds**, not from a
/// journal's dedupe ring — the same `wanted` split, the other face.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_fold_offer_asks_what_the_box_already_holds() {
	let (north, south) = pair("fold_offer").await;
	let _folder = folder("lasna", Folder::holding(&[("anna", "a")]));
	let offer = Offer {
		dataset: north.dataset("lasna"),
		held: vec![Held::new("anna", "a"), Held::new("john", "b")],
	};
	let (status, body) = post(&south, &north, &offer_path(), &offer).await;
	assert_eq!(status, StatusCode::OK);
	let want: Want = serde_json::from_slice(&body).unwrap();
	assert_eq!(want.known, vec![Held::new("anna", "a")]);
	assert_eq!(want.want, vec![Held::new("john", "b")]);
}

/// **A carried name that isn't the fact's author refuses the whole cargo.**
/// The envelope's bookkeeping and the fact's own word disagree; nothing
/// reaches the pen, and every landing is a refusal the carrier keeps.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_carried_user_that_isnt_the_facts_author_refuses_the_whole_cargo() {
	let (north, south) = pair("fold_mismatch").await;
	let folder = folder("tavla", Folder::default());
	let cargo = Cargo {
		dataset: north.dataset("tavla"),
		entries: vec![Carried {
			user: "john".into(),
			entry: serde_json::json!({ "author": "anna", "op": "babab_babab" }),
		}],
	};
	let (status, body) = post(&south, &north, &cargo_path(), &cargo).await;
	assert_eq!(
		status,
		StatusCode::OK,
		"a refusal is a landing, not a status"
	);
	let landings: Landings = serde_json::from_slice(&body).unwrap();
	assert_eq!(landings.landings.len(), 1);
	assert!(landings.landings[0].outcome.is_none());
	assert!(
		landings.landings[0]
			.why
			.as_deref()
			.unwrap_or_default()
			.contains("author"),
		"the sentence names what disagreed: {landings:?}"
	);
	assert!(folder.got().is_empty(), "the pen never saw the cargo");
}

/// **A refused fold lands nothing.** A malformed or forged fact is the
/// adapter's judgment; what the hop must do is refuse the whole cargo and
/// hand the carrier a landing that clears nothing, which is what a `None`
/// outcome is for (promise 2's loud direction).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refused_fold_keeps_every_fact_on_the_carrier() {
	let (north, south) = pair("fold_refused").await;
	let folder = folder("zarci", Folder::refusing("The fact doesn't verify."));
	let cargo = Cargo {
		dataset: north.dataset("zarci"),
		entries: vec![Carried {
			user: "anna".into(),
			entry: serde_json::json!({ "author": "anna", "op": "babab_babab" }),
		}],
	};
	let (status, body) = post(&south, &north, &cargo_path(), &cargo).await;
	assert_eq!(status, StatusCode::OK);
	let landings: Landings = serde_json::from_slice(&body).unwrap();
	assert_eq!(landings.landings.len(), 1);
	assert!(landings.landings[0].outcome.is_none());
	assert!(
		landings.landings[0]
			.why
			.as_deref()
			.unwrap_or_default()
			.contains("doesn't verify"),
		"the adapter's own sentence crosses: {landings:?}"
	);
	assert!(folder.got().is_empty(), "a refusal lands nothing");
}

// ── who may answer ─────────────────────────────────────────────────────

/// **A box without the pen refuses the union, and says where the pen went.**
///
/// Taking the entries would make south a second carrier for writes it could
/// only relay again. The refusal is the doc's own sentence, addresses
/// included, so the carrier can go to the right door instead of debugging
/// its own deployment.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_box_that_doesnt_hold_the_pen_refuses_and_names_where_it_went() {
	let (north, south) = pair("fenced").await;
	// North's dataset, offered to south, who owns nothing of north's.
	let offer = Offer {
		dataset: north.dataset("chunk"),
		held: vec![Held::new("anna", "a")],
	};
	let (status, body) = post(&north, &south, &offer_path(), &offer).await;
	assert_eq!(
		status,
		StatusCode::CONFLICT,
		"the same 409 every other fenced write gets"
	);
	let body = String::from_utf8_lossy(&body);
	assert!(
		body.contains(&north.name) && body.contains(&north.addr),
		"the refusal has to carry the owner and its address, or a carrier \
		 learns only that it failed: {body}"
	);
}

/// The same fence, on the endpoint that would have written to disk.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cargo_for_a_dataset_this_box_doesnt_own_is_refused_too() {
	let (north, south) = pair("fenced_cargo").await;
	let cargo = Cargo {
		dataset: north.dataset("chunk"),
		entries: vec![carried("anna", "a")],
	};
	let (status, _) = post(&north, &south, &cargo_path(), &cargo).await;
	assert_eq!(status, StatusCode::CONFLICT);
}

/// **The doc is the CA here too**, through the one function `blob` refuses
/// with — a signature that verifies perfectly and a key nobody enrolled is
/// the whole of the access story.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_caller_the_doc_never_enrolled_is_refused() {
	let (north, _south) = pair("stranger").await;
	let offer = Offer {
		dataset: north.dataset("chunk"),
		held: vec![Held::new("anna", "a")],
	};
	let body = serde_json::to_vec(&offer).unwrap();

	let (status, _) = Http::fetch(&north.addr, "POST", &offer_path(), None, body.clone())
		.await
		.unwrap();
	assert_eq!(
		status,
		StatusCode::UNAUTHORIZED,
		"no Authorization at all is a 401 with a challenge"
	);

	let stranger = BlobKey::from_bytes([9u8; 32]);
	let auth = stranger
		.authorize("POST", &offer_path(), pool::now_secs())
		.header();
	let (status, _) = Http::fetch(&north.addr, "POST", &offer_path(), Some(auth), body)
		.await
		.unwrap();
	assert_eq!(status, StatusCode::FORBIDDEN);
}

/// The same ceiling `Wire::decode` has, from the other side: an enrolled
/// peer may not make this box parse and apply an unbounded body. The rest
/// rides the next round, which is what [`UNION_MAX`] is for.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cargo_over_the_ceiling_is_refused() {
	let (north, south) = pair("ceiling").await;
	let cargo = Cargo {
		dataset: north.dataset("chunk"),
		entries: (0..UNION_MAX + 1)
			.map(|i| carried("anna", &i.to_string()))
			.collect(),
	};
	let (status, body) = post(&south, &north, &cargo_path(), &cargo).await;
	assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
	assert!(
		String::from_utf8_lossy(&body).contains(&UNION_MAX.to_string()),
		"the refusal says what the ceiling is"
	);
}

// ── what a refusal does to a queue ─────────────────────────────────────

/// **A refused landing clears nothing.** The pen would not take it and said
/// why; the carrier keeps holding it, loudly, because dropping somebody's
/// note on the strength of one error string is exactly the silent loss the
/// journal exists to refuse. A wedged entry is visible in a pending count;
/// a discarded one is not.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refused_landing_leaves_the_write_on_the_carriers_disk() {
	let (north, south) = pair("refused").await;
	// The dataset is still spelled `media` and the service is `kurji` —
	// [`common::conf::DATASET_ALIASES`] is what joins them, and this is the
	// one cell that would notice if it stopped.
	let dataset = north.dataset("media");
	let _pen = pen("kurji", Pen::refusing("that resource has no pen here"));
	let (_dir, journal) = staged("refused", &[("anna", "a")]);

	let count = deliver(
		&south.plane,
		std::slice::from_ref(&north.addr),
		&dataset,
		&journal,
	)
	.await;

	assert_eq!(count.sent, 1, "it was wanted, and it went");
	assert_eq!(count.refused, 1);
	assert_eq!(count.cleared, 0);
	assert_eq!(
		journal.mlock().carried_count(),
		1,
		"the carrier is still holding it, which is the only honest thing to do"
	);
	assert!(
		count.to_string().contains("REFUSED"),
		"and the one line a human reads says so"
	);
}

/// A carrier with nothing held spends no round trip saying so — which is
/// every stage on every beacon, so it had better be free.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_empty_journal_asks_nobody_anything() {
	let (_dir, journal) = staged("empty", &[]);
	let (north, south) = pair("empty").await;
	// An address nothing is listening on: reaching it at all would fail the
	// test, which is the point.
	let count = deliver(
		&south.plane,
		&["http://127.0.0.1:1".to_owned()],
		&north.dataset("chunk"),
		&journal,
	)
	.await;
	assert_eq!(count, Unioned::default());
}

// ── the half with no round trip in it ─────────────────────────────────

/// **D3, on the journal it empties.** North's head names one of the two
/// writes south is holding and a sequence that covers what south already
/// delivered. Nothing is asked, nothing crosses, and a camper's queue is
/// shorter.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_head_clears_the_queue_with_nobody_in_the_middle() {
	let (north, _south) = pair("heard").await;
	let (_dir, journal) = staged("heard", &[("anna", "a"), ("john", "b")]);
	// John's write went home in his own pocket last Saturday, and was acked
	// under a sequence this box has been waiting on ever since.
	journal
		.mlock()
		.land(&[Landing::landed(
			&Held::new("john", "b"),
			Took::new(Outcome::Applied, Some(4)),
		)])
		.unwrap();

	let applied: Applied = [("anna".to_owned(), "a".to_owned())].into_iter().collect();
	let head = north.head(&north.dataset("chunk"), 5, applied);
	assert_eq!(news(&head.head, &journal), (1, 1));
	assert_eq!(
		journal.mlock().carried_count(),
		0,
		"anna's grey check fills at a campsite with no signal, off a signature \
		 that drove past in somebody's pocket"
	);

	// Saying it twice is free: the entries are gone and a re-announced head
	// is what every reconnect looks like.
	assert_eq!(news(&head.head, &journal), (0, 0));
}

/// **News is only news from the pen.** A holder's own snapshot of somebody
/// else's dataset is a legal head, and its idea of what "applied" means is
/// its local view — which is exactly the say-so that must never empty a
/// queue.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_head_from_a_box_that_doesnt_hold_the_pen_is_not_news() {
	let (north, south) = pair("heard_pen").await;
	let doc = north.plane.doc().expect("both boxes took the doc");
	let dataset = north.dataset("chunk");
	let applied: Applied = [("anna".to_owned(), "a".to_owned())].into_iter().collect();

	assert!(from_the_pen(
		&doc,
		&north.head(&dataset, 5, applied.clone())
	));
	assert!(
		!from_the_pen(&doc, &south.head(&dataset, 5, applied)),
		"south holds a replica of north's notes and may seal one; what it may \
		 not do is tell a camper their write landed"
	);
	// And who *carried* it never comes into it — that is a pocket, and a
	// pocket says nothing.
	assert!(!from_the_pen(
		&doc,
		&north.head(&south.dataset("carried"), 5, Applied::default())
	));
}

/// One entry, as a carrier would ship it.
fn carried(user: &str, op: &str) -> Carried<Entry> {
	Carried {
		user: user.to_owned(),
		entry: Entry {
			op: op.to_owned(),
			resource: format!("chunks/{op}/value"),
			value: "# Packing list\n".to_owned(),
			base: None,
			queued_at: 1_700_000_000,
			..Default::default()
		},
	}
}
