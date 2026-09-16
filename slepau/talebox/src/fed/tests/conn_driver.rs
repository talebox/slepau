//! The conn driver — build-order step 4 of docs/matrix.md: the real
//! `client::conn` core against the real chunk websocket, in one process.
//!
//! `client/src/conn.rs`'s own tests ride a hand-written fake server over a
//! duplex pipe (`brotli: false`); `slepau/chunk/src/socket.rs`'s exercise
//! only their own side. The protocol constants are pinned separately on
//! each side — a promise of agreement, never a test of it. This driver is
//! where the two halves finally meet: a **real chunk router on a loopback
//! TCP listener** (chunk's production layer stack — auth middleware, rate
//! limit, fence, the brotli-binary socket at `/stream`), dialed by the
//! client core's **default real `connect` path** — real websocket upgrade,
//! real brotli, real PASETO cookie. No test seam is reachable from here
//! (`client::conn::TestConnector` is `#[cfg(test)]` inside the client
//! crate), and that is the point: what these cells prove, they prove of
//! the shipped wire.
//!
//! ## The harness contract (what a cell may lean on)
//!
//! - [`Door`] / [`door`] / [`door_at`] — one real chunk door: its own DB,
//!   fence and client fanout behind a loopback listener. The driver plays
//!   exactly one part production leaves to nginx: it stamps `x-real-ip`.
//! - [`core_at`] — the real client core, spawned the way the app spawns
//!   it, with a token minted under the very keypair the door verifies.
//! - [`token`] — a PASETO v4.public session for a user, minted by the
//!   fixture box's own node key under `talebox-session-v1`, `iss` = that
//!   box's name in the record — what a login would set.
//! - the event helpers ([`online`], [`acked`], [`plucked`], [`stopped`])
//!   — waiting on the core's event stream in real time (these cells are
//!   **not** `start_paused`: a paused clock races real TCP readiness and
//!   fires real-time timeouts spuriously).
//!
//! ## Honest limits (named, per house rule)
//!
//! - **Chunk's `Conf` is process-global**, so every in-process door shares
//!   one sealed-sequence watch and nothing here seals — acks carry no
//!   `seq` and entries clear at ack. A tail can still be made the way a
//!   seq-carrying ack makes one (`Journal::ack`, see
//!   [`died_before_the_seal`]), which is how the redrain cells below reach
//!   the wire; the seal itself stays with floor B's `crash_points`.
//! - **The pocket's registers leg needs process-global singletons** (the
//!   one pool, the plane's gossip), which two boxes in one process cannot
//!   both hold — the client-side carried-head clearing via
//!   `union/registers` is pinned with fakes in `client` and for real on
//!   floor B. The D3 window itself *does* ride the real fed wire here.

use std::sync::{OnceLock, RwLock};

use chunk::db::DB as ChunkDB;
use client::{
	conn::{Config, Event, Handle, Status},
	family::{
		FamilyCell,
		reach::ReachCache,
		source::{Directory, File, RecordSource},
		store::Store,
	},
	journal::{Acked, Outcome},
	reach::SignedReach,
	record::SignedRecord as ClientSigned,
};
use common::{
	test_env::free_port,
	utils::{LockRecover, LockedAtomic},
};
use tokio::{net::TcpListener, sync::mpsc};

use super::*;

/// How long a cell waits for anything on a real loopback wire before
/// calling it lost. Generous because the suite runs wide under `cargo
/// test`; the happy paths finish in milliseconds.
const PATIENCE: Duration = Duration::from_secs(20);

/// The scratch folder the session fixture's keys and record live in — *this
/// process's own*, made once per process by [`session_fed`].
///
/// [`common::test_env::process_dir`], not a fixed `.tmp/` path, because
/// `cargo nextest` gives every test its own process: under one path, each
/// process's `session_fed` emptied the folder while the others were mid-
/// read, which is 13 red cells the first time this suite met nextest.
fn fixture_dir() -> &'static std::path::Path {
	static DIR: OnceLock<std::path::PathBuf> = OnceLock::new();
	DIR.get_or_init(|| common::test_env::process_dir("test_talebox_conn_keys"))
}

/// The seed of the box whose sessions this process's doors verify — fixed,
/// like `auth::test_env`'s, so a fixture can rebuild the signer without
/// carrying it around. Nothing here needs an unpredictable key.
const NODE_SEED: [u8; 32] = [0x42; 32];

/// The seed of the record's *second* box — where a session can be minted
/// without ever standing on this process's own box, so a cell can hand it
/// to a door that is not the one it came from.
const OTHER_SEED: [u8; 32] = [0x43; 32];

/// The seed of the fixture family root: fixed, so a cell can mint a record
/// (`a_record`) and the signer's record agree without passing a key around.
const ROOT_SEED: [u8; 32] = [0x24; 32];

/// The seed of the family root the *client* records are signed under — a
/// separate key from the plane's, so a cell's record never touches the doc
/// `auth::session::resolve` reads.
const CLIENT_SEED: [u8; 32] = [0x25; 32];

/// The fixture family's root secret. `RootKey::from_bytes` is deterministic,
/// so every caller rebuilds the same key the fed signed its doc with.
pub(crate) fn root_key() -> RootKey { RootKey::from_bytes(ROOT_SEED) }

/// The root the client records are signed under. Plain `SignedDoc::sign` —
/// no `Fed` state, so parallel cells never race over a doc in force.
fn client_root() -> RootKey { RootKey::from_bytes(CLIENT_SEED) }

/// This process's box name — what a record calls the door whose key is
/// [`NODE_SEED`].
pub(crate) fn node_name() -> String { box_name(NODE_SEED) }

/// The name a record derives for any box seed: one quint off the public
/// key, `Doc::node_name`'s own rule.
pub(crate) fn box_name(seed: [u8; 32]) -> String {
	Doc::node_name(&WireKey::from_bytes(seed).public())
}

/// **The record this process's box-signed sessions verify against**, minted
/// once and handed to the one plane. It names two boxes — this process's
/// ([`NODE_SEED`]) and [`OTHER_SEED`]'s — so a token minted under either
/// key verifies at any door here: the client's half of `replication.md`'s
/// "Sessions work at any box". The fixture lays the production spelling of
/// a record in force down beside it (`root.pub` + `pool/fed/doc.json`, the
/// [`Fed::sign`] write), while the doors read it through the plane.
///
/// That route is load-bearing in this binary: [`auth::session::doc_in_force`]
/// falls back to a disk reader that reads `POOL_FOLDER` and `K_ROOT_PUB`
/// through process-wide `lazy_static`s, and any fed test that receives a doc
/// calls `common::init::pool()` on the way and latches `POOL_FOLDER` to the
/// dev/default path before a fixture can point it at its own. The plane's
/// doc is read first, so it is immune to that race — the same call `lanli`'s
/// `test_env` makes, for the same reason. (`docs/family_client.md`, "What
/// retires from `conn`": [`token`] and `conn_blind::expired_token` become
/// box-signed fixtures; F4 notes the doors need a record in force.)
pub(crate) fn session_fed() -> Arc<Fed> {
	static FED: OnceLock<Arc<Fed>> = OnceLock::new();
	FED
		.get_or_init(|| {
			let dir = fixture_dir();
			fs::remove_dir_all(dir).ok();
			fs::create_dir_all(dir).unwrap();
			// The box's own half: one node key, and the record that names it.
			fs::write(dir.join("node.k"), NODE_SEED).unwrap();
			let root = root_key();
			fs::write(dir.join("root.pub"), root.public()).unwrap();
			let node_pk = WireKey::from_bytes(NODE_SEED).public();
			let fed = Fed::open(&dir.join("pool"), root.public()).unwrap();
			let mut doc = Doc::bootstrap_at(&Doc::node_name(&node_pk), node_pk, "test", vec![
				"http://test.local:4000".into(),
			]);
			// The second box, so "minted at one, read at another" has a box
			// to name: one record, two keys, either one verifies.
			let other_pk = WireKey::from_bytes(OTHER_SEED).public();
			doc.boxes.insert(Doc::node_name(&other_pk), BoxEntry {
				key: other_pk,
				household: "test".into(),
				share: 1,
				at: vec!["http://test.local:4001".into()],
				root: false,
				blind: false,
				mobile: false,
				pin: vec![],
			});
			fed.sign(&root, &doc).unwrap();
			Arc::new(fed)
		})
		.clone()
}

/// Points auth's keypair, revocation and device files at a scratch dir
/// under `.tmp/`, and vreji records at the workspace test log — the same
/// bootstrap `auth::test_env::init` does, restated here because that one
/// is `pub(crate)`. Runs before anything dereferences
/// [`auth::validate::KP`], i.e. before the first door or token.
///
/// It also installs the one plane, whose fed (built by [`session_fed`]) is
/// what a box-signed cookie resolves against; a conn cell that opened a door
/// without it would refuse every session the fixtures mint.
pub(crate) fn bootstrap() {
	// `OnceLock`, not `Once`: if the fixture setup fails, the cell that found it
	// says why and the next one re-runs it — a poisoned `Once` would report
	// "previously been poisoned" all over the suite instead.
	static ONCE: OnceLock<()> = OnceLock::new();
	ONCE.get_or_init(|| {
		use pasetors::{
			keys::{AsymmetricKeyPair, Generate},
			version4::V4,
		};
		session_fed();
		let dir = fixture_dir();
		let kp = AsymmetricKeyPair::<V4>::generate().unwrap();
		fs::write(dir.join("public.k"), kp.public.as_bytes()).unwrap();
		fs::write(dir.join("secret.k"), kp.secret.as_bytes()).unwrap();

		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("K_PUBLIC", dir.join("public.k")) };
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("K_SECRET", dir.join("secret.k")) };
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("REVOKED_PATH", dir.join("revoked.json")) };
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("DEVICES_PATH", dir.join("devices.json")) };
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("PUSH_PATH", dir.join("push.json")) };
		common::test_env::log_db();
		// The plane, before any door opens: `auth::session` reads its fed first.
		plane();
		assert!(
			auth::session::doc_in_force().is_some(),
			"the conn fixture's record has to be the one `session::resolve` reads"
		);
	});
}

/// This process's box signer: the node key [`session_fed`] wrote and the
/// name that record derives for it — what `auth::session::Signer::open`
/// builds in production, with the file and the record already in place.
pub(crate) fn signer() -> auth::session::Signer {
	bootstrap();
	let public = WireKey::from_bytes(NODE_SEED).public();
	auth::session::Signer::from_seed(Doc::node_name(&public), NODE_SEED)
		.expect("a fixed 32-byte seed is a valid Ed25519 secret")
}

/// A real session for `user`, exactly as a login mints one: PASETO
/// v4.public under the session domain, `iss` = this box's name in the
/// record, `aud` = `talebox`, signed with the node key every door's record
/// enrolls.
pub(crate) fn token(user: &str) -> String {
	let signer = signer();
	session_signed(&signer, user)
}

/// **A real session minted at the record's second box**: same shape, but
/// `iss` = [`OTHER_SEED`]'s name — a token whose holder has never stood on
/// this process's box, for the door that reads it anyway.
pub(crate) fn token_from_other(user: &str) -> String {
	let public = WireKey::from_bytes(OTHER_SEED).public();
	let signer = auth::session::Signer::from_seed(Doc::node_name(&public), OTHER_SEED)
		.expect("a fixed 32-byte seed is a valid Ed25519 secret");
	session_signed(&signer, user)
}

/// The wire shape both session fixtures mint.
fn session_signed(signer: &auth::session::Signer, user: &str) -> String {
	use pasetors::claims::Claims;
	let mut claims = Claims::new().unwrap();
	claims.issuer(&signer.name).unwrap();
	claims.audience(auth::session::AUDIENCE).unwrap();
	claims.add_additional("user", user.to_owned()).unwrap();
	signer.sign(&claims).expect("a session to sign")
}

/// One real chunk door: chunk's production router — the same
/// [`chunk::serve::router`] `build` mounts, auth middleware, rate limit,
/// fence and the brotli websocket at `/stream` included — behind a
/// loopback listener, with a DB and a client fanout of its own.
pub(crate) struct Door {
	/// `http://127.0.0.1:<port>` — what [`core_at`]'s `node` takes, and
	/// what a `Config` in the app would say.
	pub(crate) node: String,
	/// The door's live DB: seed it before, assert on it after. What a
	/// write lands in, and where the op ring lives.
	pub(crate) db: LockedAtomic<ChunkDB>,
	/// The door's client fanout: a send here reaches every connected
	/// socket, exactly as chunk's own edit pings do. Production capacity
	/// (128, `chunk::serve::build`'s), so a lag cell measures the real
	/// queue and not a convenient one.
	pub(crate) resource_tx: ResourceSender,
	/// The serving task, kept so [`Door::down`] can stop it: aborting it
	/// drops the listener and every connection it holds.
	serve: tokio::task::JoinHandle<()>,
	_shutdown: watch::Sender<()>,
}

impl Door {
	/// **The wire dying under a session**, as real as a power cut: the
	/// listener closes and every connection it holds is dropped.
	pub(crate) fn down(self) { self.serve.abort(); }
}

/// Boots a [`Door`] on any free loopback port. `fence` decides what the
/// door refuses — [`Fence::solo`] fences nothing, `Fence::of(node.fed, …)`
/// answers out of the doc in force, per request, exactly as production.
pub(crate) async fn door(fence: Fence, db: LockedAtomic<ChunkDB>) -> Door {
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	door_at(listener, fence, db).await
}

/// [`door`] on a listener the caller bound — how a cell brings a door up
/// at the very address a client has been dialing in vain.
pub(crate) async fn door_at(
	listener: TcpListener,
	fence: Fence,
	db: LockedAtomic<ChunkDB>,
) -> Door {
	door_with(listener, fence, db, None).await
}

/// [`door_at`] **with the box's own record**: the same chunk router plus a
/// real `GET /f/<own root>` answering `record` — the HTTP the connect
/// prologue's repair fetches (`docs/family_directory.md`'s W1 spelling).
pub(crate) async fn door_serving(
	listener: TcpListener,
	fence: Fence,
	db: LockedAtomic<ChunkDB>,
	record: ClientSigned,
) -> Door {
	door_with(listener, fence, db, Some(record)).await
}

async fn door_with(
	listener: TcpListener,
	fence: Fence,
	db: LockedAtomic<ChunkDB>,
	record: Option<ClientSigned>,
) -> Door {
	bootstrap();
	let addr = listener.local_addr().unwrap();
	let (shutdown, shutdown_rx) = watch::channel(());
	let resource_tx = broadcast::channel(128).0;
	let app = chunk::serve::router(chunk::serve::AppState {
		db: db.clone(),
		resource_tx: resource_tx.clone(),
		shutdown_rx,
		fence,
		staging: None,
	})
	// The one part nginx plays that the driver has to: the rate limiter's
	// key extractor answers 500 without an `x-real-ip`.
	.layer(axum::middleware::from_fn(
		|mut req: axum::extract::Request, next: axum::middleware::Next| async {
			req.headers_mut().insert(
				"x-real-ip",
				axum::http::HeaderValue::from_static("127.0.0.1"),
			);
			next.run(req).await
		},
	));
	let app = match record {
		None => app,
		Some(record) => {
			let body = serde_json::to_string(&record).unwrap();
			let root = hex::encode(record.root);
			// One route, the box's own record, and a 404 for any other key —
			// exactly what W1's endpoint answers.
			app.route(
				"/f/{key}",
				axum::routing::get(
					move |axum::extract::Path(key): axum::extract::Path<String>| {
						let (body, root) = (body.clone(), root.clone());
						async move {
							if key == root {
								(axum::http::StatusCode::OK, body)
							} else {
								(axum::http::StatusCode::NOT_FOUND, String::new())
							}
						}
					},
				),
			)
		},
	};
	let serve = tokio::spawn(async move {
		axum::serve(
			listener,
			app.into_make_service_with_connect_info::<SocketAddr>(),
		)
		.await
		.ok();
	});
	Door {
		node: format!("http://{addr}"),
		db,
		resource_tx,
		serve,
		_shutdown: shutdown,
	}
}

/// A real record, signed by the fixture root: one box per
/// `(name, seed, at)`, the first as bootstrap. This is a `Doc` in full —
/// `Fed::sign` runs production's own checks — projected to the client's
/// envelope, so boot's verify/fence run against real signed bytes.
pub(crate) fn a_record(epoch: u64, boxes: &[(&str, [u8; 32], &str)]) -> ClientSigned {
	let mut doc = {
		let (name, seed, at) = boxes[0];
		Doc::bootstrap_at(name, WireKey::from_bytes(seed).public(), "test", vec![
			at.to_string(),
		])
	};
	doc.epoch = epoch;
	for (name, seed, at) in &boxes[1..] {
		doc.boxes.insert((*name).to_string(), BoxEntry {
			key: WireKey::from_bytes(*seed).public(),
			household: "test".into(),
			share: 1,
			at: vec![(*at).to_string()],
			root: false,
			blind: false,
			mobile: false,
			pin: vec![],
		});
	}
	let signed = SignedDoc::sign(&client_root(), &doc).unwrap();
	serde_json::from_value(serde_json::to_value(signed).unwrap()).unwrap()
}

/// The family store a journal's core uses: `<journal>.family` beside it, so
/// two cores in one test (a phone and its lost-ack twin) never share one.
fn store_for(journal: &std::path::Path) -> Store {
	Store::open(journal.with_extension("family")).expect("a writable family store")
}

/// Boots `signed` through the real ladder — a record file on disk, the
/// family store, `boot`'s verify and fence — and hands back the cell and
/// the store it lives in, for a cell that wants to assert on either.
pub(crate) fn booted(
	signed: &ClientSigned,
	journal: &std::path::Path,
) -> (Arc<FamilyCell>, Store) {
	let store = store_for(journal);
	let doc = journal.with_extension("doc.json");
	fs::write(&doc, serde_json::to_string(signed).unwrap()).unwrap();
	let sources: Vec<Box<dyn RecordSource>> = vec![Box::new(File::new(&doc))];
	let family = FamilyCell::boot(store.clone(), &signed.root, &sources)
		.expect("the fixture's record boots");
	(family, store)
}

/// The real client core over an already-booted family: the plan, the card
/// cache and `last_good` in the config, the real websocket underneath.
pub(crate) fn core_over(
	family: Arc<FamilyCell>,
	journal: &std::path::Path,
	tok: Option<String>,
) -> (Handle, mpsc::UnboundedReceiver<Event>) {
	let cfg = Config::over(family, "/stream", true, true).expect("a dialable family");
	let journal = Journal::open(journal).expect("a journal directory");
	client::conn::spawn(cfg, tok, journal)
}

/// A record that names this process's box at `node`, fenced above whatever
/// the store already holds: `core_at`/`core_with_token` reuse one journal
/// across a test ("the same device, later, somewhere else"), and two
/// records at one epoch are a fork — the lower digest wins, which would
/// silently keep the earlier address.
fn recording(node: &str, journal: &std::path::Path) -> ClientSigned {
	let root = client_root().public();
	let next = store_for(journal)
		.cached(&root)
		.map_or(1, |held| held.record.epoch + 1);
	a_record(next, &[(&node_name(), NODE_SEED, node)])
}

/// Spawns the real client core against `node` — a family whose record
/// names this process's box at that address (`brotli: true`, chunk's real
/// stream path, the primary connection's whoami and sealed probes) with a
/// token of the caller's choosing. `None` is the stale phone's slot: a
/// garbage or expired cookie.
pub(crate) fn core_with_token(
	node: &str,
	journal: &std::path::Path,
	tok: Option<String>,
) -> (Handle, mpsc::UnboundedReceiver<Event>) {
	let signed = recording(node, journal);
	let (family, _store) = booted(&signed, journal);
	core_over(family, journal, tok)
}

/// [`core_with_token`] with a [`token`] for `user` — the app's own shape.
///
/// `journal` is the phone's disk: reopen the same directory across cores
/// and the queue is exactly what survived — which is how a cell says
/// "the same device, later, somewhere else".
pub(crate) fn core_at(
	node: &str,
	journal: &std::path::Path,
	user: &str,
) -> (Handle, mpsc::UnboundedReceiver<Event>) {
	core_with_token(node, journal, Some(token(user)))
}

/// Waits for the next event `pick` claims, letting everything else pass —
/// status noise, pending counts and broadcasts arrive interleaved, and a
/// cell asserts on the ones it names. Panics, naming `what`, after
/// [`PATIENCE`] or if the core stops first.
pub(crate) async fn plucked<T>(
	rx: &mut mpsc::UnboundedReceiver<Event>,
	what: &str,
	mut pick: impl FnMut(Event) -> Option<T>,
) -> T {
	let deadline = time::Instant::now() + PATIENCE;
	loop {
		match time::timeout_at(deadline, rx.recv()).await {
			Ok(Some(event)) => {
				if let Some(v) = pick(event) {
					return v;
				}
			},
			Ok(None) => panic!("the core stopped while waiting for {what}"),
			Err(_) => panic!("timed out waiting for {what}"),
		}
	}
}

/// Waits until the core says `Online`, poking it along — a core sitting
/// out an offline backoff dials on the poke instead of in a minute, which
/// is exactly what the app's foreground resume does.
pub(crate) async fn online(handle: &Handle, rx: &mut mpsc::UnboundedReceiver<Event>) {
	let deadline = time::Instant::now() + PATIENCE;
	loop {
		handle.poke();
		match time::timeout(Duration::from_millis(200), rx.recv()).await {
			Ok(Some(Event::Status(Status::Online))) => return,
			Ok(Some(_)) => {},
			Ok(None) => panic!("the core stopped while dialing"),
			Err(_) if time::Instant::now() < deadline => {},
			Err(_) => panic!("timed out waiting to come online"),
		}
	}
}

/// Collects the next `n` acks: `(op, outcome, landed id)`.
pub(crate) async fn acked(
	rx: &mut mpsc::UnboundedReceiver<Event>,
	n: usize,
) -> Vec<(String, Outcome, Option<String>)> {
	let mut out = Vec::new();
	while out.len() < n {
		let got = plucked(rx, "an ack", |event| match event {
			Event::Acked {
				op, outcome, id, ..
			} => Some((op, outcome, id)),
			_ => None,
		})
		.await;
		out.push(got);
	}
	out
}

/// Stops a core and waits for it to say so. The journal directory is only
/// safe to reopen once the task that owned it is gone, and "gone" is the
/// event channel closing.
pub(crate) async fn stopped(handle: &Handle, rx: &mut mpsc::UnboundedReceiver<Event>) {
	handle.shutdown();
	let deadline = time::Instant::now() + PATIENCE;
	loop {
		match time::timeout_at(deadline, rx.recv()).await {
			Ok(Some(_)) => {},
			Ok(None) => return,
			Err(_) => panic!("the core never stopped"),
		}
	}
}

/// A journal directory, byte for byte — the state of a phone whose
/// session died before any ack arrived, since acks are the only thing a
/// drain ever writes back into the files.
pub(crate) fn copied(from: &std::path::Path, to: &std::path::Path) {
	fs::create_dir_all(to).unwrap();
	for entry in fs::read_dir(from).unwrap() {
		let path = entry.unwrap().path();
		if path.is_file() {
			fs::copy(&path, to.join(path.file_name().unwrap())).unwrap();
		}
	}
}

/// `DB → JSON → DB` — the bytes a pen-move restore unseals, ring
/// included: "the OpRing lives inside `DB` so it serializes and ships
/// with backups, and a restored owner still refuses to double-apply"
/// (`chunk::db::ops`). The seal/unseal crypto around exactly these bytes
/// is pinned in the pool's own tests.
pub(crate) fn restored(db: &LockedAtomic<ChunkDB>) -> LockedAtomic<ChunkDB> {
	let plain = serde_json::to_vec(&*db.rlock()).unwrap();
	Arc::new(RwLock::new(serde_json::from_slice(&plain).unwrap()))
}

/// The raw value a door holds for a chunk, for asserting what landed.
pub(crate) fn value_at(db: &LockedAtomic<ChunkDB>, id: &str) -> Option<String> {
	db.rlock()
		.get_chunk_(id.parse().ok()?)
		.map(|v| v.chunk().value.clone())
}

/// A note's bytes with its own claim in the block (`docs/notes.md`
/// §Identity): line 1, the body, then `id: <id>`. Every write that carries a
/// value sends this shape — the claim is what the owner checks the resource
/// against — and it is what the door stores.
pub(crate) fn note(id: &str, value: &str) -> String {
	format!("{}\n\nid: {id}\n", value.trim_end_matches('\n'))
}

// ── the smoke cell ───────────────────────────────────────────────────────

/// **The real client core and the real chunk door meet for the first
/// time, and agree.** One journaled create rides the real websocket —
/// real upgrade, real PASETO cookie through `auth::validate::authenticate`,
/// real brotli-binary both ways — lands in the door's DB under the
/// client-minted id, and the ack round-trips into the journal. Then the
/// read-modify-write handshake: the view's `value_hash` comes back over
/// the same socket and an edit against it fast-forwards.
///
/// Every leg here was pinned separately before (the client against a
/// text-mode fake, chunk against synthetic messages); none of it had ever
/// crossed a wire whole. If the two sides disagreed about the cookie
/// name, the token rules, a resource name or the binary codec, this cell
/// is where it shows.
#[tokio::test]
async fn a_real_client_lands_a_journaled_write_in_a_real_chunk_door() {
	let tmp = TmpDir::new("conn_smoke");
	let door = door(
		Fence::solo("kilim", "chunk"),
		Arc::new(RwLock::new(ChunkDB::default())),
	)
	.await;
	let (handle, mut rx) = core_at(&door.node, &tmp.0.join("journal"), "john");

	// A create under a client-minted id, the way the app makes one
	// (docs/offline.md): journal first, drained on connect.
	let id = client::proto::mint_op();
	handle.write(
		&format!("chunks/{id}/value"),
		&note(&id, "# Milk\noat, two"),
		None,
	);
	let (_, outcome, landed) = acked(&mut rx, 1).await.remove(0);
	assert_eq!(outcome, Outcome::Created, "a fresh id creates");
	assert_eq!(
		landed.as_deref(),
		Some(id.as_str()),
		"under the id we minted"
	);
	assert_eq!(
		landed.as_deref(),
		Some(id.as_str()),
		"under the id we minted"
	);
	assert_eq!(
		value_at(&door.db, &id).as_deref(),
		Some(note(&id, "# Milk\noat, two").as_str()),
		"and the bytes are in the door's DB"
	);

	// The read leg, over the same brotli socket: the edit view carries the
	// value hash the next write's `base` is made against.
	let view = handle
		.request(&format!("chunks/{id}"), None)
		.await
		.expect("the door answers reads")
		.expect("with a view");
	let view: serde_json::Value = serde_json::from_str(&view).unwrap();
	let base = view["value_hash"]
		.as_str()
		.expect("the edit view names its hash");

	handle.write(
		&format!("chunks/{id}/value"),
		&note(&id, "# Milk\noat, three"),
		Some(base),
	);
	let (_, outcome, _) = acked(&mut rx, 1).await.remove(0);
	assert_eq!(outcome, Outcome::Applied, "a matching base fast-forwards");
	assert_eq!(
		value_at(&door.db, &id).as_deref(),
		Some(note(&id, "# Milk\noat, three").as_str())
	);

	stopped(&handle, &mut rx).await;
}

// ── roaming_journal (catalog row, floor A) ───────────────────────────────

/// **A journal that queued at one door drains at its successor exactly
/// once.** The roaming story, end to end on real wires:
///
/// 1. The phone queues three notes against its home door A (north's chunk)
///    while A is down — the real core, really offline. A byte copy of the
///    journal is taken here: it is exactly the journal of a session whose
///    acks were all lost, since acks are the only thing a drain writes
///    back to disk.
/// 2. A comes up at the same address; the queue drains; three `Created`
///    acks; three notes in A's DB and three ops in its ring.
/// 3. **The D3 window rides the real fed wire**: north signs a head
///    carrying its applied window (the same `OpRing::applied` →
///    `Applied` conversion the seal loop makes) and east — a second
///    federated box — receives it whole over a real `/fed/stream` socket.
/// 4. The pen moves (doc epoch 2 hands the bare `roam_notes` dataset to
///    east), and door C opens on east over a restore of A's snapshot — the ring
///    ships inside the DB bytes, which is the whole cross-door idempotence
///    machinery.
/// 5. The lost-ack journal drains against door C: three `Duplicate` acks
///    naming the original ids, the journal empties, and **nothing is
///    double-applied** — C still holds exactly three notes, unchanged.
/// 6. And the fence half of roaming: a fresh write at the ex-owner's door
///    is refused with the sentence that names east, stays in the journal,
///    and lands at door C as an ordinary create. Nothing was lost at any
///    door, and nothing landed twice.
#[tokio::test]
async fn a_journal_queued_at_one_door_drains_at_its_successor_exactly_once() {
	let tmp = TmpDir::new("conn_roam");
	let (journal, journal_roam) = (tmp.0.join("journal"), tmp.0.join("journal_roam"));
	let (mut a, mut c) = (Box_::new("conn_roam_north"), Box_::new("conn_roam_east"));
	let e1 = doc_owning(&a, &c, 1, None, "roam_notes", &a.name);
	let (na, nc) = (a.open(&e1), c.open(&e1));
	// A name no service answers for: the pen moves below would otherwise
	// announce a close on the process-shared `chunk` fanout, where the
	// serialized pen-move cells (see `tests.rs::PEN_MOVES`) read closes by
	// name.
	let dataset = "roam_notes".to_string();

	// 1. Queue against A while A is down. The port is real and really
	// closed — leased and left unbound, the reconnect test's trick.
	let addr = SocketAddr::from(([127, 0, 0, 1], free_port()));
	let (handle, mut rx) = core_at(&format!("http://{addr}"), &journal, "john");
	let ids: Vec<String> = (0..3).map(|_| client::proto::mint_op()).collect();
	for (i, id) in ids.iter().enumerate() {
		handle.write(
			&format!("chunks/{id}/value"),
			&note(id, &format!("# Roam {i}\nnote")),
			None,
		);
	}
	plucked(&mut rx, "the queue to hold all three", |event| {
		matches!(event, Event::Pending { count: 3, .. }).then_some(())
	})
	.await;
	// The lost-ack twin, before any ack can reach the files.
	copied(&journal, &journal_roam);

	// 2. A comes up at the very address; the drain lands everything.
	let db_a: LockedAtomic<ChunkDB> = Arc::new(RwLock::new(ChunkDB::default()));
	let _door_a = door_at(
		TcpListener::bind(addr).await.unwrap(),
		Fence::of(na.fed.clone(), dataset.clone()),
		db_a.clone(),
	)
	.await;
	online(&handle, &mut rx).await;
	let landed = acked(&mut rx, 3).await;
	assert!(
		landed
			.iter()
			.all(|(_, outcome, _)| *outcome == Outcome::Created),
		"three fresh creates at home: {landed:?}"
	);
	let ops: Vec<String> = landed.iter().map(|(op, ..)| op.clone()).collect();
	for id in &ids {
		assert!(value_at(&db_a, id).is_some(), "{id} is in A's DB");
	}
	stopped(&handle, &mut rx).await;

	// 3. The D3 window rides the real fed wire: the head north signs
	// carries its ring's applied window, and east receives it whole.
	let applied: Applied = db_a
		.rlock()
		.applied()
		.into_iter()
		.map(|held| (held.user, held.op))
		.collect();
	na.heads
		.accept(&a.head_saying(&dataset, 1, applied))
		.unwrap();
	let fed_addr = serve(na.clone()).await;
	wire_to(nc.clone(), fed_addr).await;
	until("east to hold north's head", || {
		nc.heads.high_water(&dataset).unwrap().seq == 1
	})
	.await;
	let head = nc.heads.latest(&dataset).unwrap().expect("the stored head");
	for op in &ops {
		assert!(
			head.head.applied.has("john", op),
			"east's copy of the head still names {op} — the window survived the wire"
		);
	}

	// 4. The pen moves to east, and door C opens over a restore of A's
	// snapshot — the ring rides inside the DB bytes.
	let e2 = doc_owning(&a, &c, 2, None, &dataset, &c.name);
	assert!(na.take_doc(&c.name, &e2));
	nc.take_doc(&a.name, &e2);
	until("both boxes on epoch 2", || {
		na.fed.seen_epoch() == 2 && nc.fed.seen_epoch() == 2
	})
	.await;
	let db_c = restored(&db_a);
	let door_c = door(Fence::of(nc.fed.clone(), dataset.clone()), db_c.clone()).await;

	// 5. The lost-ack journal drains against door C: duplicates, not
	// copies. The ring that rode the snapshot answers with the original
	// outcome, and nothing lands twice.
	let (handle, mut rx) = core_at(&door_c.node, &journal_roam, "john");
	let replayed = acked(&mut rx, 3).await;
	for (op, outcome, landed) in &replayed {
		assert_eq!(
			*outcome,
			Outcome::Duplicate,
			"{op} was already in the dataset's history"
		);
		assert!(
			landed
				.as_deref()
				.is_some_and(|id| ids.iter().any(|v| v == id)),
			"and the ack names the note it landed on the first time: {landed:?}"
		);
	}
	plucked(&mut rx, "the roaming queue to empty", |event| {
		matches!(event, Event::Pending { count: 0, .. }).then_some(())
	})
	.await;
	assert_eq!(
		db_c.rlock().get_chunks("john").len(),
		3,
		"exactly the three notes — no copy, no second create"
	);
	for (i, id) in ids.iter().enumerate() {
		assert_eq!(
			value_at(&db_c, id).as_deref(),
			Some(note(id, &format!("# Roam {i}\nnote")).as_str()),
			"and the values are the ones that landed at A"
		);
	}
	stopped(&handle, &mut rx).await;

	// 6. The fence half: the ex-owner refuses a fresh write with the
	// sentence that names the new pen, keeps nothing, eats nothing.
	let (handle, mut rx) = core_at(&format!("http://{addr}"), &journal_roam, "john");
	let fresh = client::proto::mint_op();
	handle.write(
		&format!("chunks/{fresh}/value"),
		&note(&fresh, "# Late\nnote"),
		None,
	);
	let reason = plucked(&mut rx, "the fenced refusal", |event| match event {
		Event::Refused { reason, .. } => Some(reason),
		_ => None,
	})
	.await;
	assert!(
		reason.contains(&c.name) && reason.contains("refuses writes"),
		"the refusal names where the pen went: {reason}"
	);
	// Let the union legs finish too: the offer names the fresh op, and a
	// fenced box must refuse the cargo rather than become a second carrier.
	time::sleep(Duration::from_millis(500)).await;
	stopped(&handle, &mut rx).await;
	assert_eq!(
		Journal::open(&journal_roam).unwrap().pending_count(),
		1,
		"the refused write is still in the journal, not eaten by any door"
	);

	// …and it lands at the door that holds the pen, an ordinary create.
	let (handle, mut rx) = core_at(&door_c.node, &journal_roam, "john");
	let (_, outcome, landed) = acked(&mut rx, 1).await.remove(0);
	assert_eq!(outcome, Outcome::Created);
	assert_eq!(landed.as_deref(), Some(fresh.as_str()));
	assert_eq!(db_c.rlock().get_chunks("john").len(), 4);
	stopped(&handle, &mut rx).await;
}

// ── watcher_lag, the socket half (catalog row, floor A) ──────────────────

/// **A client that lags the fanout loses pings and nothing else.** The
/// fast-writer/slow-subscriber split, now on the client-facing socket:
/// chunk's fanout is a `broadcast(128)`, and `common::socket`'s
/// `handle_socket` answers `RecvError::Lagged` by skipping the missed
/// messages with a warning — never by closing the connection. The
/// transport twin (`matrix.rs`'s wire-queue cell) pinned the same shape
/// between peers; this is the last unpinned `Lagged` arm in the stack.
///
/// The burst is synchronous — 137 broadcasts into the 128-queue with no
/// await between them, on the test's single-threaded runtime — so the
/// socket task provably cannot drain mid-burst and the overflow is
/// deterministic: the doomed ping is sent first, so it is among the nine
/// skipped, and the survivor last, so it is among the delivered. What
/// that costs, by class, is the transport cell's bill again: a skipped
/// ping is lost silently and finally, and the socket survives to deliver
/// the next one.
#[tokio::test]
async fn a_client_that_lags_the_fanout_loses_pings_but_never_its_socket() {
	let tmp = TmpDir::new("conn_lag");
	let db: LockedAtomic<ChunkDB> = Arc::new(RwLock::new(ChunkDB::default()));
	let door = door(Fence::solo("kilim", "chunk"), db).await;
	let (handle, mut rx) = core_at(&door.node, &tmp.0.join("journal"), "john");

	// Fully up: online, and a round trip proves the dispatch — and
	// therefore the fanout subscription, which is older — is live.
	online(&handle, &mut rx).await;
	handle
		.request("user", None)
		.await
		.expect("a live socket answers");

	// The burst: doomed first (provably among the skipped), 135 of
	// filler, the survivor last (provably among the delivered).
	door
		.resource_tx
		.send(ResourceMessage::from("conn_lag_doomed"))
		.unwrap();
	for _ in 0..135u32 {
		door
			.resource_tx
			.send(ResourceMessage::from("conn_lag_filler"))
			.unwrap();
	}
	door
		.resource_tx
		.send(ResourceMessage::from("conn_lag_survivor"))
		.unwrap();

	// The survivor arrives on the same session: any status change on the
	// way is a reconnect, which is exactly what lag must not cost.
	let mut doomed = false;
	plucked(&mut rx, "the survivor ping", |event| match event {
		Event::Message(m) if m.resource == "conn_lag_doomed" => {
			doomed = true;
			None
		},
		Event::Message(m) if m.resource == "conn_lag_survivor" => Some(()),
		Event::Status(status) => {
			panic!("a lagged fanout must not cost the session (went {status:?})")
		},
		_ => None,
	})
	.await;
	assert!(
		!doomed,
		"a skipped ping is lost by design, not re-delivered"
	);

	// And the very socket still answers — a warning was the whole price.
	let me = handle
		.request("user", None)
		.await
		.expect("the lagged socket still answers")
		.expect("with a value");
	assert!(me.contains("john"));
	stopped(&handle, &mut rx).await;
}

// ── redrain_past_the_ring (catalog row, floor A) ─────────────────────────
//
// CLIENT-7: the crash redrain trusts chunk's op-id dedupe to answer
// `duplicate`, and that dedupe is a ring of the last 256 ops per *user*
// (`chunk::db::ops::RING_SIZE`) — the same 256 as the tail's own cap
// (`AWAITING_MAX`). A phone that died between the ack and the seal, whose
// person kept writing from another device meanwhile, re-sends an op the
// door has forgotten. Promise 2 says what may happen then: nothing lost,
// at most a *visible* copy. These two cells ask for the stronger thing the
// resend is supposed to be — a no-op — once per way a write can land twice.

/// A phone that died between the ack and the seal: `op` is the one write
/// in its awaiting-durable tail. The tail is made the way a seq-carrying
/// ack makes it — `Journal::ack`, the very call the session makes on the
/// owner's answer — because nothing in this harness seals (chunk's `Conf`
/// is process-global) and that is the only leg the wire can't play here.
fn died_before_the_seal(journal: &std::path::Path, op: &str, outcome: Outcome) {
	let mut j = Journal::open(journal).unwrap();
	j.mark_sent(op);
	assert_eq!(j.ack(op, outcome, Some(1)).unwrap(), Acked::Awaiting(1));
}

/// The door forgets `op`: the person keeps writing — from their other
/// phone, say — until their ring, the last `RING_SIZE` ops per *user*, no
/// longer has it. Each record is the one a landed write makes; the outcome
/// is the one the door recorded for `op` itself. Answers how many it took.
fn forgotten(db: &LockedAtomic<ChunkDB>, user: &str, op: &str) -> usize {
	let recorded = db
		.rlock()
		.op_seen(user, op)
		.expect("the door remembers the op it applied");
	let mut written = 0;
	while db.rlock().op_seen(user, op).is_some() {
		db.wlock()
			.op_record(user, &client::proto::mint_op(), recorded.clone());
		written += 1;
		assert!(written <= 100_000, "the ring never forgets {op}?");
	}
	written
}

/// The phone comes back on `journal` against `door`: the tail goes again,
/// the door answers it before it answers the read that follows on the
/// same socket, and any re-mint the answer set off has had its moment.
async fn redrained(door: &Door, journal: &std::path::Path) {
	let (handle, mut rx) = core_at(&door.node, journal, "john");
	online(&handle, &mut rx).await;
	handle
		.request("user", None)
		.await
		.expect("the socket answers after the resend");
	time::sleep(Duration::from_millis(300)).await;
	stopped(&handle, &mut rx).await;
}

/// **A create the door has forgotten goes again after a crash, and makes
/// no second note.** The note was created under a client-minted id and
/// acked; the phone died before the seal; the person's other phone wrote
/// enough that the door's ring let the op go. The resend is a create
/// whose id the door already holds. The promise: still one note, the one
/// that landed.
#[tokio::test]
async fn a_create_the_ring_forgot_goes_again_and_makes_no_second_note() {
	let tmp = TmpDir::new("conn_ring_create");
	let (journal, twin) = (tmp.0.join("journal"), tmp.0.join("journal_twin"));
	let db: LockedAtomic<ChunkDB> = Arc::new(RwLock::new(ChunkDB::default()));
	let door = door(Fence::solo("kilim", "chunk"), db.clone()).await;

	// 1. Queued offline, the way a note typed on the train is; the twin is
	// this journal before any ack reached it.
	let id = client::proto::mint_op();
	let resource = format!("chunks/{id}/value");
	let op = Journal::open(&journal)
		.unwrap()
		.push(&resource, &note(&id, "# Camp\nnote"), None)
		.unwrap();
	copied(&journal, &twin);

	// 2. It lands: created, in the DB, in the ring.
	let (handle, mut rx) = core_at(&door.node, &journal, "john");
	let (landed_op, outcome, landed) = acked(&mut rx, 1).await.remove(0);
	assert_eq!(
		(landed_op.as_str(), outcome, landed.as_deref()),
		(op.as_str(), Outcome::Created, Some(id.as_str()))
	);
	stopped(&handle, &mut rx).await;
	assert!(db.rlock().op_seen("john", &op).is_some());

	// 3. The phone died before the seal; the door forgot the op meanwhile.
	died_before_the_seal(&twin, &op, Outcome::Created);
	let written = forgotten(&db, "john", &op);

	// 4. The phone comes back on the twin, and the tail goes again.
	redrained(&door, &twin).await;

	// The promise: one note, the one that landed, nothing beside it.
	assert_eq!(
		db.rlock().get_chunks("john").len(),
		1,
		"a resent create the ring forgot (after {written} other writes) must not make a second note"
	);
	assert_eq!(
		value_at(&db, &id).as_deref(),
		Some(note(&id, "# Camp\nnote").as_str())
	);
}

/// **An edit the door has forgotten goes again after a crash, and mints
/// no copy.** The same crash, on an edit: its base was the note's hash
/// before the edit; the note now carries the edit's own hash, so a door
/// that has forgotten the op sees a stale base — the shape that mints a
/// conflict copy. The promise: the note as the edit left it, and nothing
/// beside it — a copy of content that already landed is not a conflict
/// anybody had.
#[tokio::test]
async fn an_edit_the_ring_forgot_goes_again_and_mints_no_copy() {
	let tmp = TmpDir::new("conn_ring_edit");
	let (journal, twin) = (tmp.0.join("journal"), tmp.0.join("journal_twin"));
	let db: LockedAtomic<ChunkDB> = Arc::new(RwLock::new(ChunkDB::default()));
	let door = door(Fence::solo("kilim", "chunk"), db.clone()).await;

	// 1. A note, and the hash its edit is made against.
	let (handle, mut rx) = core_at(&door.node, &journal, "john");
	let id = client::proto::mint_op();
	let resource = format!("chunks/{id}/value");
	handle.write(&resource, &note(&id, "# Milk\noat, two"), None);
	let (_, outcome, _) = acked(&mut rx, 1).await.remove(0);
	assert_eq!(outcome, Outcome::Created);
	let view = handle
		.request(&format!("chunks/{id}"), None)
		.await
		.expect("the door answers reads")
		.expect("with a view");
	let view: serde_json::Value = serde_json::from_str(&view).unwrap();
	let base = view["value_hash"]
		.as_str()
		.expect("the edit view names its hash")
		.to_owned();
	stopped(&handle, &mut rx).await;

	// 2. The edit, queued offline; the twin is the journal before its ack.
	let op = Journal::open(&journal)
		.unwrap()
		.push(&resource, &note(&id, "# Milk\noat, three"), Some(&base))
		.unwrap();
	copied(&journal, &twin);
	let (handle, mut rx) = core_at(&door.node, &journal, "john");
	let (landed_op, outcome, _) = acked(&mut rx, 1).await.remove(0);
	assert_eq!(
		(landed_op.as_str(), outcome),
		(op.as_str(), Outcome::Applied),
		"a matching base fast-forwards"
	);
	stopped(&handle, &mut rx).await;
	assert_eq!(
		value_at(&db, &id).as_deref(),
		Some(note(&id, "# Milk\noat, three").as_str())
	);

	// 3. The phone died before the seal; the door forgot the op meanwhile.
	died_before_the_seal(&twin, &op, Outcome::Applied);
	let written = forgotten(&db, "john", &op);

	// 4. The phone comes back on the twin, and the tail goes again.
	redrained(&door, &twin).await;

	// The promise: the note as the edit left it, and no copy of it.
	assert_eq!(
		db.rlock().get_chunks("john").len(),
		1,
		"a resent edit the ring forgot (after {written} other writes) must not mint a conflict copy of what already landed"
	);
	assert_eq!(
		value_at(&db, &id).as_deref(),
		Some(note(&id, "# Milk\noat, three").as_str())
	);
}

// ── F3: the dial plan on real wires ──────────────────────────────────────

/// A real loopback HTTP directory: one `std` listener, one answer per
/// accepted connection, serving `signed` on `/f/<its root>` and 404 for
/// anything else. The shipped plain fetcher dials it for real — this is the
/// no-seam rule's record source, not an injected `RecordSource`.
fn record_stub(signed: &ClientSigned) -> String {
	let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
	let base = format!("http://{}", listener.local_addr().unwrap());
	let body = serde_json::to_string(signed).unwrap();
	let path = format!("/f/{}", hex::encode(signed.root));
	// The thread outlives the cell and exits with the process; there is no
	// stop signal because a test's whole life is one boot.
	std::thread::spawn(move || {
		use std::io::{Read, Write};
		for stream in listener.incoming() {
			let Ok(mut stream) = stream else { break };
			let mut raw = Vec::new();
			let mut buf = [0u8; 1024];
			while !raw.windows(4).any(|w| w == b"\r\n\r\n") {
				let Ok(n) = stream.read(&mut buf) else { break };
				if n == 0 {
					break;
				}
				raw.extend_from_slice(&buf[..n]);
			}
			let request = String::from_utf8_lossy(&raw);
			let line = request.lines().next().unwrap_or_default();
			let (status, reply) = if line == format!("GET {path} HTTP/1.1") {
				("200 OK", body.clone())
			} else {
				("404 Not Found", String::new())
			};
			let answer = format!(
				"HTTP/1.1 {status}\r\ncontent-type: application/json\r\n\
				 content-length: {}\r\nconnection: close\r\n\r\n{reply}",
				reply.len()
			);
			stream.write_all(answer.as_bytes()).ok();
		}
	});
	base
}

/// A reach card signed by the fixture box's own key — the box's half, with
/// `common::reach::CardKey`; the client never signs one.
fn a_card(at: &str, secs: u64) -> SignedReach {
	let signed = common::reach::CardKey::from_bytes(NODE_SEED)
		.sign(&common::reach::ReachCard {
			key: [0u8; 32],
			at: vec![at.to_string()],
			relay: String::new(),
			secs,
		})
		.unwrap();
	serde_json::from_value(serde_json::to_value(signed).unwrap()).unwrap()
}

/// An address nobody is listening on: a leased port nothing binds until a
/// cell binds it itself. `common::test_env::free_port`, not bind-`:0` and
/// drop — the release races, and this suite is not the only process alive.
async fn vacant() -> SocketAddr { SocketAddr::from(([127, 0, 0, 1], free_port())) }

/// **A key alone boots against the second box.** The record is fetched from
/// a real loopback directory (the shipped `GET /f/<root>`), names a dead
/// seed first and the live door second, and the journal — queued before
/// anything answered — drains where the plan landed. Nothing here is a
/// `RecordSource` fake: the directory is a listener, the dial is TCP, the
/// websocket real.
#[tokio::test]
async fn a_key_alone_boots_against_the_second_box() {
	let tmp = TmpDir::new("conn_boot");
	let journal = tmp.0.join("journal");
	let dead = vacant().await;
	let door_b = door(
		Fence::solo("kilim", "chunk"),
		Arc::new(RwLock::new(ChunkDB::default())),
	)
	.await;
	let signed = a_record(1, &[
		(&box_name([0x51; 32]), [0x51; 32], &format!("http://{dead}")),
		(&node_name(), NODE_SEED, &door_b.node),
	]);
	let store = store_for(&journal);
	let stub = record_stub(&signed);
	let sources: Vec<Box<dyn RecordSource>> = vec![Box::new(Directory::new(vec![stub]))];
	let family =
		FamilyCell::boot(store, &signed.root, &sources).expect("the stub's record boots");
	let (handle, mut rx) = core_over(family, &journal, Some(token("john")));

	online(&handle, &mut rx).await;
	let id = client::proto::mint_op();
	handle.write(
		&format!("chunks/{id}/value"),
		&note(&id, "# Two\nnote"),
		None,
	);
	let (_, outcome, landed) = acked(&mut rx, 1).await.remove(0);
	assert_eq!(outcome, Outcome::Created);
	assert_eq!(landed.as_deref(), Some(id.as_str()));
	assert!(
		value_at(&door_b.db, &id).is_some(),
		"the write drained at the second box"
	);
	stopped(&handle, &mut rx).await;
}

/// **A dead seed yields to the box's own reach card.** The record's only
/// road is a dead address; the card — signed by the box itself, keyed to
/// the key the record names — carries the live one, and the plan reaches
/// for it only after the seed has failed.
#[tokio::test]
async fn a_dead_seed_yields_to_the_boxes_own_reach_card() {
	let tmp = TmpDir::new("conn_card");
	let journal = tmp.0.join("journal");
	let dead = vacant().await;
	let door_b = door(
		Fence::solo("kilim", "chunk"),
		Arc::new(RwLock::new(ChunkDB::default())),
	)
	.await;
	let signed = a_record(1, &[(&node_name(), NODE_SEED, &format!("http://{dead}"))]);
	// The card is seeded before boot, exactly as a beacon would have left it,
	// and the record is cached so boot starts from disk with no source.
	let store = store_for(&journal);
	let record = signed.verify(&signed.root).unwrap();
	store
		.save_record(&signed.root, &signed, &record)
		.expect("a writable cache");
	let mut cards = ReachCache::open(store.reach_path(&signed.root), &record);
	assert!(
		cards.accept(a_card(&door_b.node, 9), &record).unwrap(),
		"the record names the card's box"
	);
	let sources: Vec<Box<dyn RecordSource>> = Vec::new();
	let family =
		FamilyCell::boot(store, &signed.root, &sources).expect("the cache holds the record");
	let (handle, mut rx) = core_over(family, &journal, Some(token("john")));

	online(&handle, &mut rx).await;
	let id = client::proto::mint_op();
	handle.write(
		&format!("chunks/{id}/value"),
		&note(&id, "# Found you\n"),
		None,
	);
	let (_, outcome, landed) = acked(&mut rx, 1).await.remove(0);
	assert_eq!(outcome, Outcome::Created);
	assert_eq!(landed.as_deref(), Some(id.as_str()));
	assert!(
		value_at(&door_b.db, &id).is_some(),
		"the card's address was the one that answered"
	);
	stopped(&handle, &mut rx).await;
}

/// **A stale record is refused and repaired on contact.** The cache holds
/// epoch 1 and boots; the box holds epoch 2 and serves it on `GET /f/<root>`
/// in the connect prologue. The family moves to 2 without the session
/// noticing — and when the same box offers epoch 1 back, the fence refuses
/// it and the cache stays where it was.
#[tokio::test]
async fn a_stale_record_is_refused_and_repaired_on_contact() {
	let tmp = TmpDir::new("conn_repair");
	let journal = tmp.0.join("journal");
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let addr = listener.local_addr().unwrap();
	let node = format!("http://{addr}");
	let fresh = a_record(2, &[(&node_name(), NODE_SEED, &node)]);
	let stale = a_record(1, &[(&node_name(), NODE_SEED, &node)]);
	let door_a = door_serving(
		listener,
		Fence::solo("kilim", "chunk"),
		Arc::new(RwLock::new(ChunkDB::default())),
		fresh.clone(),
	)
	.await;
	let store = store_for(&journal);
	store
		.save_record(&stale.root, &stale, &stale.verify(&stale.root).unwrap())
		.expect("a writable cache");
	let sources: Vec<Box<dyn RecordSource>> = Vec::new();
	let family = FamilyCell::boot(store.clone(), &stale.root, &sources)
		.expect("the cache holds the stale record");
	let (handle, mut rx) = core_over(family.clone(), &journal, Some(token("john")));

	online(&handle, &mut rx).await;
	until("the repair to adopt epoch 2", || {
		store
			.cached(&stale.root)
			.is_some_and(|held| held.record.epoch == 2)
	})
	.await;
	// The session never noticed: a write still lands at the box.
	let id = client::proto::mint_op();
	handle.write(
		&format!("chunks/{id}/value"),
		&note(&id, "# Repaired\n"),
		None,
	);
	let (_, outcome, _) = acked(&mut rx, 1).await.remove(0);
	assert_eq!(outcome, Outcome::Created);
	assert!(value_at(&door_a.db, &id).is_some());

	// …and a record behind what we hold is refused, stated, never adopted.
	let verdict = family.repair(&stale).expect("the candidate verifies");
	assert_eq!(verdict, client::family::Fence::Behind);
	assert_eq!(
		store.cached(&stale.root).unwrap().record.epoch,
		2,
		"the cache is still the winner"
	);
	stopped(&handle, &mut rx).await;
}

/// **A journal queued at one box drains at the next.** The record names two
/// live doors; the core lands its first write at A, then A's wire dies
/// mid-session and the second note — queued while the session is dying —
/// drains at B, the next road the plan offers. What already landed stays
/// where it landed.
#[tokio::test]
async fn a_journal_queued_at_one_box_drains_at_the_next() {
	let tmp = TmpDir::new("conn_next");
	let journal = tmp.0.join("journal");
	let db_a: LockedAtomic<ChunkDB> = Arc::new(RwLock::new(ChunkDB::default()));
	let db_b: LockedAtomic<ChunkDB> = Arc::new(RwLock::new(ChunkDB::default()));
	let door_a = door(Fence::solo("kilim", "chunk"), db_a.clone()).await;
	let door_b = door(Fence::solo("kilim", "chunk"), db_b.clone()).await;
	// The plan walks the record's boxes in BTreeMap order — by name, not by
	// the order this cell names them — so the first road is whichever name
	// sorts lower.
	let (node, other) = (node_name(), box_name([0x52; 32]));
	let a_first = node < other;
	let (first_name, first_seed, first_at, second_name, second_seed, second_at) = if a_first
	{
		(
			node.as_str(),
			NODE_SEED,
			door_a.node.as_str(),
			other.as_str(),
			[0x52; 32],
			door_b.node.as_str(),
		)
	} else {
		(
			other.as_str(),
			[0x52; 32],
			door_b.node.as_str(),
			node.as_str(),
			NODE_SEED,
			door_a.node.as_str(),
		)
	};
	let signed = a_record(1, &[
		(first_name, first_seed, first_at),
		(second_name, second_seed, second_at),
	]);
	let (db_first, db_second) = if a_first {
		(&db_a, &db_b)
	} else {
		(&db_b, &db_a)
	};
	let (family, _store) = booted(&signed, &journal);
	let (handle, mut rx) = core_over(family, &journal, Some(token("john")));

	// The first note lands at the first road — this is the box the journal
	// was queued against while the session was alive.
	online(&handle, &mut rx).await;
	let first = client::proto::mint_op();
	handle.write(
		&format!("chunks/{first}/value"),
		&note(&first, "# At one\n"),
		None,
	);
	let (_, outcome, _) = acked(&mut rx, 1).await.remove(0);
	assert_eq!(outcome, Outcome::Created);
	assert!(value_at(db_first, &first).is_some());

	// That wire dies under the session; the next note is queued mid-drain.
	if a_first {
		door_a.down();
	} else {
		door_b.down();
	}
	let second = client::proto::mint_op();
	handle.write(
		&format!("chunks/{second}/value"),
		&note(&second, "# At the next\n"),
		None,
	);
	let (_, outcome, landed) = acked(&mut rx, 1).await.remove(0);
	assert_eq!(outcome, Outcome::Created, "the next road carried it");
	assert_eq!(landed.as_deref(), Some(second.as_str()));
	assert!(
		value_at(db_second, &second).is_some(),
		"the note queued as the first box died drained at the next"
	);
	assert!(
		value_at(db_first, &first).is_some(),
		"and what had already landed stayed there"
	);
	stopped(&handle, &mut rx).await;
}

// ── F4: a session at any box ─────────────────────────────────────────────

/// **A session minted at one box is read at another.** The record in force
/// ([`session_fed`]'s, whose `root.pub` + `fed/doc.json` the fixture lays
/// down) names two boxes; the device's session is minted under the *second*
/// box's key — `iss` = that box — and offered at a door that is not where
/// it was minted. The door's auth middleware resolves `iss` against the
/// record, finds the key, and lets the client in: which door answered is no
/// part of who the client is (`docs/replication.md`, "Identity under
/// replication"; the client's half of "Sessions work at any box").
#[tokio::test]
async fn a_session_minted_at_one_box_is_read_at_another() {
	let tmp = TmpDir::new("conn_any_box");
	let door_a = door(
		Fence::solo("kilim", "chunk"),
		Arc::new(RwLock::new(ChunkDB::default())),
	)
	.await;
	let door_b = door(
		Fence::solo("kilim", "chunk"),
		Arc::new(RwLock::new(ChunkDB::default())),
	)
	.await;
	// One session, minted at the record's second box.
	let tok = token_from_other("john");

	// Offered at B: the client comes Online and its note lands there.
	let journal_b = tmp.0.join("journal_b");
	let (handle_b, mut rx_b) = core_with_token(&door_b.node, &journal_b, Some(tok.clone()));
	online(&handle_b, &mut rx_b).await;
	let id = client::proto::mint_op();
	handle_b.write(
		&format!("chunks/{id}/value"),
		&note(&id, "# Minted over there\n"),
		None,
	);
	let (_, outcome, landed) = acked(&mut rx_b, 1).await.remove(0);
	assert_eq!(outcome, Outcome::Created);
	assert_eq!(landed.as_deref(), Some(id.as_str()));
	assert!(
		value_at(&door_b.db, &id).is_some(),
		"B read the session and took the write"
	);
	assert!(value_at(&door_a.db, &id).is_none(), "A never heard of it");
	stopped(&handle_b, &mut rx_b).await;

	// …and the very same token is at home at A too: both doors stand on the
	// one record in force, so neither one is *the* box of this session.
	let journal_a = tmp.0.join("journal_a");
	let (handle_a, mut rx_a) = core_with_token(&door_a.node, &journal_a, Some(tok));
	online(&handle_a, &mut rx_a).await;
	stopped(&handle_a, &mut rx_a).await;
}
