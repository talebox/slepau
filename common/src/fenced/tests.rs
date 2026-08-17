//! What the fence refuses, and — just as load-bearing — what it doesn't.

use std::{
	fs,
	path::{Path, PathBuf},
	sync::atomic::{AtomicU32, Ordering},
};

use axum::{body::Body, http::Request, middleware, routing::get, Router};
use pool::release::RootKey;
use tower::ServiceExt;

use super::*;
use crate::federation::{DatasetEntry, NodeEntry, SignedDoc, CAP_MEMBER};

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
	let dir =
		std::env::temp_dir().join(format!("fenced-{what}-{}-{n}", std::process::id()));
	fs::remove_dir_all(&dir).ok();
	fs::create_dir_all(&dir).unwrap();
	TmpDir(dir)
}

fn key(byte: u8) -> [u8; 32] { [byte; 32] }
fn root() -> RootKey { RootKey::from_bytes([7u8; 32]) }

/// North (us) and `owner`, built off a caller-chosen key so a test that
/// reads the log back can tell its own refusals from the binary's.
fn two_nodes_owned_by(byte: u8) -> (Doc, String, String) {
	let north = Doc::node_name(&key(1));
	let other = Doc::node_name(&key(byte));
	let mut doc = Doc::bootstrap(&north, key(1), "north");
	doc.nodes.insert(other.clone(), NodeEntry {
		addrs: vec!["https://south.example:4000".into()],
		node_pk: key(byte),
		household: "south".into(),
		caps: [CAP_MEMBER].iter().map(|c| c.to_string()).collect(),
		weight: 1,
		pin: vec![],
	});
	(doc, north, other)
}

/// North (us) and south (the neighbour that will take the pen).
fn two_nodes() -> (Doc, String, String) { two_nodes_owned_by(2) }

/// Hands `dataset` to `owner` — what a checkout ceremony writes.
fn hand_over(doc: &mut Doc, dataset: &str, owner: &str) {
	doc.datasets.insert(dataset.to_string(), DatasetEntry {
		owner: owner.to_string(),
		policy: None,
	});
}

fn write(value: &str) -> SocketMessage {
	SocketMessage {
		resource: "chunks".into(),
		value: Some(value.into()),
		..Default::default()
	}
}

fn read() -> SocketMessage {
	SocketMessage {
		resource: "chunks".into(),
		..Default::default()
	}
}

// ── the decision ───────────────────────────────────────────────────────

#[test]
fn a_non_owner_refuses_a_write_and_still_serves_a_read() {
	let (mut doc, north, south) = two_nodes();
	let dataset = format!("{north}/chunk");
	hand_over(&mut doc, &dataset, &south);

	let fenced = check(Some(&doc), &dataset, &north, true).unwrap_err();
	assert_eq!(fenced.owner, south);
	assert_eq!(fenced.addrs, vec!["https://south.example:4000".to_string()]);
	assert!(
		fenced.to_string().contains("https://south.example:4000"),
		"a refusal a client can't act on is just an error: {fenced}"
	);

	check(Some(&doc), &dataset, &north, false).expect(
		"a fenced node still holds a full verified replica; refusing reads would \
		 turn a routing change into an outage",
	);
}

#[test]
fn an_owner_refuses_neither() {
	let (doc, north, _) = two_nodes();
	let dataset = format!("{north}/chunk");
	check(Some(&doc), &dataset, &north, true).unwrap();
	check(Some(&doc), &dataset, &north, false).unwrap();
}

#[test]
fn a_federation_of_zero_fences_nothing() {
	// Chapter 2, byte for byte: no doc, no owner, no refusal.
	check(None, "chunk", "whoever", true).unwrap();
	check(None, "tuvok/chunk", "whoever", true).unwrap();
}

#[test]
fn an_unowned_dataset_is_writable_everywhere() {
	let (doc, north, south) = two_nodes();
	// `auth` is the one deliberately global unprefixed dataset, and a
	// prefix that names no node is "not federated", never "refuse".
	check(Some(&doc), "auth", &north, true).unwrap();
	check(Some(&doc), "auth", &south, true).unwrap();
	check(Some(&doc), "kilim/chunk", &north, true).unwrap();
}

// ── the two doors agree ────────────────────────────────────────────────

fn fenced_fence(dir: &Path) -> (Fence, String) {
	let (mut doc, north, south) = two_nodes();
	let dataset = format!("{north}/chunk");
	hand_over(&mut doc, &dataset, &south);
	let fed = Fed::open(dir, root().public()).unwrap();
	fed.sign(&root(), &doc).unwrap();
	(Fence::new(Some(Arc::new(fed)), north, &dataset), south)
}

fn app(fence: Fence) -> Router {
	Router::new()
		.route("/chunks", get(|| async { "ok" }).post(|| async { "ok" }))
		.layer(middleware::from_fn(fence_writes))
		.layer(Extension(fence))
}

async fn body_of(res: Response) -> Fenced {
	let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
		.await
		.unwrap();
	serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn the_http_and_socket_doors_produce_the_same_refusal() {
	let dir = tmp("doors");
	let (fence, south) = fenced_fence(&dir);

	let socket = fence.check_socket(&write("hello")).unwrap_err();

	let res = app(fence.clone())
		.oneshot(
			Request::builder()
				.method("POST")
				.uri("/chunks")
				.body(Body::empty())
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(res.status(), StatusCode::CONFLICT);
	let http = body_of(res).await;

	assert_eq!(
		http, socket,
		"two guards would eventually disagree, and the one they disagreed about \
		 would be the write that got through"
	);
	assert_eq!(http.owner, south);
}

#[tokio::test]
async fn both_doors_still_serve_reads() {
	let dir = tmp("reads");
	let (fence, _) = fenced_fence(&dir);

	fence
		.check_socket(&read())
		.expect("a socket read is served");

	let res = app(fence)
		.oneshot(
			Request::builder()
				.uri("/chunks")
				.body(Body::empty())
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_router_with_no_fence_is_a_service_that_never_joined_one() {
	let res = Router::new()
		.route("/chunks", get(|| async { "ok" }).post(|| async { "ok" }))
		.layer(middleware::from_fn(fence_writes))
		.oneshot(
			Request::builder()
				.method("POST")
				.uri("/chunks")
				.body(Body::empty())
				.unwrap(),
		)
		.await
		.unwrap();
	assert_eq!(res.status(), StatusCode::OK);
}

// ── wired to doc receipt ───────────────────────────────────────────────

#[test]
fn the_write_after_the_doc_lands_is_already_fenced() {
	let dir = tmp("receipt");
	let (mut doc, north, south) = two_nodes();
	let dataset = format!("{north}/chunk");
	let fed = Arc::new(Fed::open(&dir, root().public()).unwrap());
	fed.sign(&root(), &doc).unwrap();
	let fence = Fence::new(Some(fed.clone()), &north, &dataset);

	fence.check(true).expect("we hold the pen at epoch 1");

	// The flip: one signature, no restart, no deployment.
	hand_over(&mut doc, &dataset, &south);
	fed
		.accept(
			&SignedDoc::sign(&root(), &{
				let mut d = doc.clone();
				d.doc_epoch = 2;
				d
			})
			.unwrap(),
		)
		.unwrap();

	assert_eq!(
		fence.check(true).unwrap_err().owner,
		south,
		"there is no window between learning we lost the pen and stopping"
	);
	fence.check(false).unwrap();
}

#[test]
fn a_box_that_joins_after_boot_is_not_fenced_out_of_its_own_dataset() {
	let dir = tmp("joins");
	let (mut doc, north, south) = two_nodes();
	let dataset = format!("{north}/chunk");
	// A box booting before it belongs to anything: a pool, a node key, and
	// no placement doc — so no name either.
	let fed = Arc::new(Fed::open(&dir, root().public()).unwrap().as_node(key(1)));
	let fence = Fence::of(fed.clone(), &dataset);
	assert_eq!(fence.me(), "", "nothing has told it who it is yet");
	fence
		.check(true)
		.expect("and a federation of zero fences nothing");

	// The join: the first doc lands and names this box.
	fed.sign(&root(), &doc).unwrap();
	assert_eq!(fence.me(), north);
	fence.check(true).expect(
		"a `me` read once at boot would still be the empty string here, and \
		 the empty string owns nothing — so joining a federation would fence \
		 the node out of its own dataset until somebody restarted it",
	);

	// …and the flip still lands, off the very same fence.
	hand_over(&mut doc, &dataset, &south);
	fed
		.accept(
			&SignedDoc::sign(&root(), &{
				let mut d = doc.clone();
				d.doc_epoch = 2;
				d
			})
			.unwrap(),
		)
		.unwrap();
	assert_eq!(fence.check(true).unwrap_err().owner, south);
	fence.check(false).unwrap();
}

// ── the refusal, written down ───────────────────────────────────

/// The safety screen's `fed_fence` column read a key nothing ever wrote,
/// so "why are my writes refused" was permanently unanswerable. Its own
/// owner (key 9) so the assertion is about this test's refusal and not
/// about whichever other one shares the binary.
#[test]
fn a_refused_write_is_written_down() {
	let since = crate::test_env::log_db_since();
	let (mut doc, north, owner) = two_nodes_owned_by(9);
	let dataset = format!("{north}/chunk");
	hand_over(&mut doc, &dataset, &owner);

	check(Some(&doc), &dataset, &north, true).unwrap_err();

	let id = u64::from(u16::from_quint(&owner).unwrap());
	let mine: Vec<_> = crate::test_env::node_logged_since("fed_fence", since)
		.into_iter()
		.filter(|v| v[0] == id)
		.collect();
	assert_eq!(mine.len(), 1, "one refusal, one record: {mine:?}");
	assert_eq!(mine[0][1], doc.doc_epoch, "the epoch that moved the pen");
	assert_eq!(mine[0][2], 1, "writes refused");

	// A read is not a refusal, and neither is a write we still own.
	check(Some(&doc), &dataset, &north, false).unwrap();
	check(Some(&doc), &dataset, &owner, true).unwrap();
	assert_eq!(
		crate::test_env::node_logged_since("fed_fence", since)
			.into_iter()
			.filter(|v| v[0] == id)
			.count(),
		1,
		"only a refusal writes a fence record"
	);
}

#[test]
fn a_solo_fence_never_refuses() {
	let fence = Fence::solo("babab", "babab/chunk");
	assert!(fence.doc().is_none());
	fence.check(true).unwrap();
	fence.check_socket(&write("hello")).unwrap();
}

// ── what counts as a write ─────────────────────────────────────────────

#[test]
fn everything_rfc_9110_doesnt_call_safe_is_a_write() {
	for method in [Method::GET, Method::HEAD, Method::OPTIONS, Method::TRACE] {
		assert!(!is_write(&method), "{method} is safe");
	}
	for method in [
		Method::POST,
		Method::PUT,
		Method::PATCH,
		Method::DELETE,
		Method::from_bytes(b"PROPPATCH").unwrap(),
	] {
		assert!(
			is_write(&method),
			"{method} isn't safe, so it is fenced rather than waved through"
		);
	}
}

#[test]
fn a_socket_message_carrying_a_value_is_a_write() {
	let dir = tmp("value");
	let (fence, _) = fenced_fence(&dir);
	assert!(fence.check_socket(&read()).is_ok());
	assert!(fence.check_socket(&write("hello")).is_err());
}
