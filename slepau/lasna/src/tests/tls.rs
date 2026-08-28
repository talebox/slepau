//! The device leg's TLS, as far as one process can check it.
//!
//! What is here: the trust decision (enrolled, not enrolled, dropped at
//! epoch+1 and re-read without a restart), the no-doc fallback, and a real
//! loopback handshake through the listener the relay actually runs. What is
//! not here is anything about the network the tunnel exists to cross — see
//! `readme.md`.

use std::{
	path::{Path, PathBuf},
	sync::{Arc, Once},
	time::Duration,
};

use common::federation::{
	CAP_MEMBER, DOC_FILE, DOC_FORMAT, Doc, FED_DIR, NodeEntry, SignedDoc,
};
use ed25519_dalek::SigningKey;
use pool::{release::RootKey, seal::write_key32};
use tokio::{
	io::{AsyncReadExt, AsyncWriteExt},
	net::{TcpListener, TcpStream},
	time::timeout,
};
use tokio_rustls::rustls::crypto::ring;

use crate::{
	DEVICE_CONNECTIONS, DeviceId,
	device::serve_device_connections,
	error::Error,
	tls::{DocSource, Leg, Tls, TlsMode, TunnelKey, enrolled_peer, node_key_from_spki},
};

/// Stand-in for a real 256-bit `LASNA_SECRET`, same value as the handshake
/// tests use.
const SECRET: &str = "3f7a1c9e5b2d804661aa73c0fe19d8b425c6e70918f3ad5cbb42e60d7a1c93f8";

// ── scaffolding ────────────────────────────────────────────────────────

/// A directory that cleans up after itself. lasna has no `tempfile`
/// dependency and one test module is not a reason to grow one.
struct Tmp(PathBuf);

impl Tmp {
	fn new(what: &str) -> Self {
		let dir = std::env::temp_dir().join(format!(
			"lasna-{what}-{}-{:x}",
			std::process::id(),
			rand_u64()
		));
		std::fs::create_dir_all(&dir).unwrap();
		Self(dir)
	}
	fn path(&self) -> &Path { &self.0 }
	fn join(&self, name: &str) -> PathBuf { self.0.join(name) }
}

impl Drop for Tmp {
	fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

fn rand_u64() -> u64 {
	use std::{
		collections::hash_map::RandomState,
		hash::{BuildHasher, Hasher},
	};
	RandomState::new().build_hasher().finish()
}

/// A deterministic node key: the secret bytes, and the public half a doc
/// would carry.
fn node_key(seed: u8) -> ([u8; 32], [u8; 32]) {
	let secret = [seed; 32];
	(
		secret,
		SigningKey::from_bytes(&secret).verifying_key().to_bytes(),
	)
}

/// A placement doc enrolling exactly these node keys.
fn doc_with(epoch: u64, keys: &[[u8; 32]]) -> Doc {
	let mut doc = Doc {
		format: DOC_FORMAT,
		doc_epoch: epoch,
		..Default::default()
	};
	for pk in keys {
		doc.nodes.insert(Doc::node_name(pk), NodeEntry {
			node_pk: *pk,
			household: "test".into(),
			caps: [CAP_MEMBER.to_string()].into_iter().collect(),
			weight: 1,
			..Default::default()
		});
	}
	doc
}

/// Writes `<dir>/fed/doc.json` the way `Fed::accept` would, but at whatever
/// epoch the test asked for.
fn write_doc(dir: &Path, root: &RootKey, doc: &Doc) {
	let fed = dir.join(FED_DIR);
	std::fs::create_dir_all(&fed).unwrap();
	let signed = SignedDoc::sign(root, doc).unwrap();
	std::fs::write(
		fed.join(DOC_FILE),
		serde_json::to_string_pretty(&signed).unwrap(),
	)
	.unwrap();
}

/// A box that holds `doc`, keyed by `secret`: pool dir, root public half and
/// `K_NODE`, laid out where `Tls::open` looks for them.
fn federated_box(what: &str, root: &RootKey, doc: &Doc, secret: [u8; 32]) -> Tmp {
	let dir = Tmp::new(what);
	write_doc(dir.path(), root, doc);
	write_key32(&dir.join("root.pub"), &root.public()).unwrap();
	write_key32(&dir.join("node.k"), &secret).unwrap();
	dir
}

fn open_tls(mode: TlsMode, dir: &Tmp) -> crate::Result<Tls> {
	Tls::open(mode, dir.path(), &dir.join("root.pub"), &dir.join("node.k"))
}

fn spki_of(secret: [u8; 32]) -> Vec<u8> {
	TunnelKey::from_bytes(secret, &ring::default_provider())
		.unwrap()
		.spki()
		.to_vec()
}

/// `handle_device_connection` reads `LASNA_SECRET` through the process-wide
/// lazy static; nothing else in this crate's tests touches it.
fn with_secret() {
	static ONCE: Once = Once::new();
	// FIXME: Audit that the environment access only happens in single-threaded code.
	ONCE.call_once(|| unsafe { std::env::set_var("LASNA_SECRET", SECRET) });
	assert_eq!(crate::secret().unwrap(), SECRET);
}

// ── the key, and the bytes it goes on the wire as ──────────────────────

#[test]
fn the_wire_format_is_the_node_key_and_nothing_else() {
	let (secret, public) = node_key(7);
	let key = TunnelKey::from_bytes(secret, &ring::default_provider()).unwrap();

	// The hand-rolled PKCS#8 wrapper really did hand rustls *this* key: if
	// the seed had been misplaced by a byte, the public half would differ.
	assert_eq!(key.public(), public);
	// And what a peer receives reads back as exactly those 32 bytes, which is
	// the whole basis for comparing it against the doc.
	assert_eq!(node_key_from_spki(key.spki()), Some(public));
	assert_eq!(key.spki().len(), 44);
}

#[test]
fn anything_that_isnt_an_ed25519_public_key_is_refused() {
	let (secret, _) = node_key(9);
	let good = spki_of(secret);

	assert!(node_key_from_spki(&[]).is_none(), "empty");
	assert!(node_key_from_spki(&good[..43]).is_none(), "truncated");
	assert!(
		node_key_from_spki(&[good.as_slice(), b"x"].concat()).is_none(),
		"trailing junk"
	);
	// Right length, wrong algorithm identifier — an RSA or P-256 SPKI, or a
	// re-encoding: none of them is the key the doc enrolls.
	let mut wrong_alg = good.clone();
	wrong_alg[8] = 0x71;
	assert!(node_key_from_spki(&wrong_alg).is_none(), "not Ed25519");
}

// ── the doc is the CA ──────────────────────────────────────────────────

#[test]
fn the_doc_decides_who_may_open_the_tunnel() {
	let root = RootKey::mint();
	let (_, enrolled) = node_key(1);
	let (stranger_secret, stranger) = node_key(2);
	let dir = Tmp::new("ca");
	write_doc(dir.path(), &root, &doc_with(4, &[enrolled]));
	write_key32(&dir.join("root.pub"), &root.public()).unwrap();

	let docs = DocSource::open(dir.path(), &dir.join("root.pub"))
		.unwrap()
		.expect("a doc is on disk");

	let (enrolled_secret, _) = node_key(1);
	assert_eq!(
		enrolled_peer(&docs, &spki_of(enrolled_secret)).unwrap(),
		Doc::node_name(&enrolled),
		"an enrolled key is admitted, under its one-quint name"
	);

	let err = enrolled_peer(&docs, &spki_of(stranger_secret)).unwrap_err();
	let msg = err.to_string();
	assert!(msg.contains(&hex::encode(stranger)), "names the key: {msg}");
	assert!(msg.contains("isn't enrolled"), "says why: {msg}");
	assert!(
		msg.contains("epoch 4"),
		"says which doc it looked in: {msg}"
	);

	let err = enrolled_peer(&docs, b"not a key at all").unwrap_err();
	assert!(
		err.to_string().contains("raw public key"),
		"a non-key is refused as one: {err}"
	);
}

#[test]
fn a_dropped_node_is_refused_once_the_doc_is_reread() {
	let root = RootKey::mint();
	let (keeper_secret, keeper) = node_key(11);
	let (dropped_secret, dropped) = node_key(12);
	let dir = Tmp::new("dropped");
	write_doc(dir.path(), &root, &doc_with(1, &[keeper, dropped]));
	write_key32(&dir.join("root.pub"), &root.public()).unwrap();

	let docs = DocSource::open(dir.path(), &dir.join("root.pub"))
		.unwrap()
		.unwrap();
	assert!(enrolled_peer(&docs, &spki_of(keeper_secret)).is_ok());
	assert!(enrolled_peer(&docs, &spki_of(dropped_secret)).is_ok());

	// Epoch 2 drops one of them. No restart, no reopen: the relay is holding
	// this exact `DocSource`, and the next connection must already know.
	write_doc(dir.path(), &root, &doc_with(2, &[keeper]));

	assert!(
		enrolled_peer(&docs, &spki_of(keeper_secret)).is_ok(),
		"the node still in the doc is unaffected"
	);
	let err = enrolled_peer(&docs, &spki_of(dropped_secret)).unwrap_err();
	assert!(
		err.to_string().contains("epoch 2"),
		"refused against the doc in force now, not the one we booted with: {err}"
	);
	assert_eq!(docs.doc().unwrap().doc_epoch, 2);
}

// ── the no-doc fallback ────────────────────────────────────────────────

#[tokio::test]
async fn a_box_with_no_doc_keeps_chapter_twos_tunnel() {
	let dir = Tmp::new("nodoc");
	let tls = open_tls(TlsMode::Auto, &dir).expect("no doc is not an error");
	assert!(!tls.enabled(), "nothing to key TLS with, so no TLS");
	assert_eq!(tls.name(), None);
	assert_eq!(tls.describe(), "in plaintext (LASNA_TLS=auto)");

	// And the leg still carries a plaintext handshake, byte for byte.
	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let addr = listener.local_addr().unwrap();
	let accepted = tokio::spawn(async move {
		let (socket, _) = listener.accept().await.unwrap();
		socket
	});
	let mut client = TcpStream::connect(addr).await.unwrap();
	client.write_all(b"DEVICE losab x\n").await.unwrap();
	let leg = tls.accept(accepted.await.unwrap()).await.unwrap();
	assert!(matches!(leg, Leg::Plain(_)));

	// `require` on the same box is a boot failure, loudly: a relay that was
	// told to insist on TLS must not come up without it.
	let err = open_tls(TlsMode::Require, &dir).unwrap_err();
	assert!(matches!(err, Error::TlsUnavailable(_)), "{err}");
	assert!(err.to_string().contains("placement doc"), "{err}");
}

/// A device that joins the federation while lasna is running: the leg
/// starts plaintext and the reconnect backoff upgrades it once the doc and
/// keys land, with no restart (`main` swaps in what `upgraded` returns).
#[test]
fn a_doc_arriving_mid_run_upgrades_the_device_leg() {
	let dir = Tmp::new("upgrade");
	let (root_pub, node_k) = (dir.join("root.pub"), dir.join("node.k"));

	let tls = open_tls(TlsMode::Auto, &dir).unwrap();
	assert!(!tls.enabled());
	// Nothing on disk yet: keep what we have, quietly.
	assert!(tls.upgraded(dir.path(), &root_pub, &node_k).is_none());

	// The join ceremony delivers the doc and the keys.
	let root = RootKey::mint();
	let (secret, public) = node_key(41);
	write_doc(dir.path(), &root, &doc_with(1, &[public]));
	write_key32(&root_pub, &root.public()).unwrap();
	write_key32(&node_k, &secret).unwrap();

	let upgraded = tls.upgraded(dir.path(), &root_pub, &node_k).unwrap();
	assert!(upgraded.enabled(), "the backoff picks the doc up");
	// A wired leg never re-opens — the doc's *contents* already re-read live
	// — and `off` means off, doc or no doc.
	assert!(upgraded.upgraded(dir.path(), &root_pub, &node_k).is_none());
	assert!(
		Tls::off()
			.upgraded(dir.path(), &root_pub, &node_k)
			.is_none()
	);
}

#[test]
fn a_box_the_doc_doesnt_know_wont_pretend_to_be_wired() {
	let root = RootKey::mint();
	let (mine, _) = node_key(21);
	let (_, somebody_else) = node_key(22);
	// The doc is real and verifies; it just doesn't have us in it.
	let dir = federated_box("stranger", &root, &doc_with(3, &[somebody_else]), mine);

	let tls = open_tls(TlsMode::Auto, &dir).unwrap();
	assert!(
		!tls.enabled(),
		"a key no peer will accept can't complete a handshake either way"
	);
	assert!(matches!(
		open_tls(TlsMode::Require, &dir).unwrap_err(),
		Error::TlsUnavailable(_)
	));
}

// ── the switch ─────────────────────────────────────────────────────────

#[test]
fn the_env_switch_reads_the_way_the_others_do() {
	use std::str::FromStr;
	for off in ["off", "0", "false", "no"] {
		assert_eq!(TlsMode::from_str(off).unwrap(), TlsMode::Off, "{off}");
	}
	for on in ["on", "1", "true", "yes", "require"] {
		assert_eq!(TlsMode::from_str(on).unwrap(), TlsMode::Require, "{on}");
	}
	// Unset and empty both mean the default, which is the one that adapts.
	assert_eq!(TlsMode::from_str("").unwrap(), TlsMode::Auto);
	assert_eq!(TlsMode::from_str(" auto ").unwrap(), TlsMode::Auto);
	assert!(matches!(
		TlsMode::from_str("maybe"),
		Err(Error::InvalidTlsMode(_))
	));
	assert!(!Tls::off().enabled());
}

#[tokio::test]
async fn require_refuses_a_plaintext_peer_by_name() {
	let root = RootKey::mint();
	let (relay_secret, relay) = node_key(31);
	let (_, device) = node_key(32);
	let dir = federated_box(
		"require",
		&root,
		&doc_with(1, &[relay, device]),
		relay_secret,
	);
	let tls = open_tls(TlsMode::Require, &dir).unwrap();
	assert!(tls.enabled());

	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let addr = listener.local_addr().unwrap();
	let accepted = tokio::spawn(async move { listener.accept().await.unwrap().0 });
	let mut client = TcpStream::connect(addr).await.unwrap();
	client.write_all(b"DEVICE losab x\n").await.unwrap();

	let err = tls.accept(accepted.await.unwrap()).await.unwrap_err();
	assert!(matches!(err, Error::TlsRequired), "{err}");
	assert!(
		err.to_string().contains("placement doc"),
		"the refusal points at the fix: {err}"
	);
}

#[tokio::test]
async fn a_tls_peer_meeting_a_plaintext_relay_is_told_so() {
	let dir = Tmp::new("mismatch");
	let tls = open_tls(TlsMode::Auto, &dir).unwrap();

	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let addr = listener.local_addr().unwrap();
	let accepted = tokio::spawn(async move { listener.accept().await.unwrap().0 });
	let mut client = TcpStream::connect(addr).await.unwrap();
	// The first byte of any ClientHello record.
	client.write_all(&[0x16, 0x03, 0x01]).await.unwrap();

	let err = tls.accept(accepted.await.unwrap()).await.unwrap_err();
	assert!(matches!(err, Error::TlsUnexpected), "{err}");
}

// ── the loopback round trip ────────────────────────────────────────────

/// The relay's real listener, the relay's real handler, and a device that
/// dials it exactly as `run_device_client` does: mutual raw-public-key TLS,
/// then the `DEVICE` line inside it.
#[tokio::test]
async fn the_device_leg_speaks_tls_end_to_end() {
	with_secret();
	let root = RootKey::mint();
	let (relay_secret, relay) = node_key(41);
	let (device_secret, device) = node_key(42);
	let doc = doc_with(1, &[relay, device]);
	let relay_dir = federated_box("relay", &root, &doc, relay_secret);
	let device_dir = federated_box("device", &root, &doc, device_secret);

	let relay_tls = Arc::new(open_tls(TlsMode::Require, &relay_dir).unwrap());
	let device_tls = open_tls(TlsMode::Require, &device_dir).unwrap();
	assert_eq!(relay_tls.name().unwrap(), Doc::node_name(&relay));

	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let addr = listener.local_addr().unwrap();
	let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(());
	tokio::spawn(serve_device_connections(
		listener,
		relay_tls.clone(),
		shutdown_rx,
	));

	let device_id = DeviceId::from_quint("lusab").unwrap();
	let mut leg = device_tls
		.connect(TcpStream::connect(addr).await.unwrap())
		.await
		.expect("both keys are in the doc, so the handshake completes");
	assert!(leg.is_tls());
	leg
		.write_all(format!("DEVICE {device_id} {SECRET}\n").as_bytes())
		.await
		.unwrap();
	leg.flush().await.unwrap();

	assert!(
		registered(device_id).await,
		"the relay registered the device over TLS"
	);

	// Hanging up deregisters it, the same as it always did.
	drop(leg);
	assert!(deregistered(device_id).await);
	shutdown_tx.send(()).unwrap();
}

/// The dropped node's other half: it still holds the doc that enrolled it, so
/// it comes up wired and dials with confidence — and the relay, holding
/// epoch 2, refuses it anyway.
#[tokio::test]
async fn a_node_the_relays_doc_dropped_gets_nowhere() {
	with_secret();
	let root = RootKey::mint();
	let (relay_secret, relay) = node_key(51);
	let (device_secret, device) = node_key(52);

	let relay_dir = federated_box("relay-2", &root, &doc_with(2, &[relay]), relay_secret);
	// The device's copy is the older one, which still has it.
	let device_dir = federated_box(
		"device-2",
		&root,
		&doc_with(1, &[relay, device]),
		device_secret,
	);

	let relay_tls = Arc::new(open_tls(TlsMode::Require, &relay_dir).unwrap());
	let device_tls = open_tls(TlsMode::Require, &device_dir).unwrap();

	let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
	let addr = listener.local_addr().unwrap();
	let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(());
	tokio::spawn(serve_device_connections(listener, relay_tls, shutdown_rx));

	let device_id = DeviceId::from_quint("lusaf").unwrap();
	// TLS 1.3 lets the client finish before the server has judged its
	// certificate, so the refusal may land on the connect, on the write, or
	// as an alert on the first read. All three are the same outcome.
	let refused = async {
		let mut leg = device_tls
			.connect(TcpStream::connect(addr).await.unwrap())
			.await?;
		leg
			.write_all(format!("DEVICE {device_id} {SECRET}\n").as_bytes())
			.await?;
		leg.flush().await?;
		let mut buf = [0u8; 8];
		match leg.read(&mut buf).await {
			Ok(0) => Err(Error::ConnectionClosed),
			Ok(_) => Ok(()),
			Err(err) => Err(Error::Io(err)),
		}
	};
	assert!(
		timeout(Duration::from_secs(5), refused)
			.await
			.unwrap()
			.is_err(),
		"the relay's doc doesn't enroll this key, so the tunnel never opens"
	);
	assert!(
		!registered(device_id).await,
		"and it certainly never claimed the subdomain"
	);
	shutdown_tx.send(()).unwrap();
}

/// The relay registers from a spawned task, so both directions are polled
/// rather than slept on.
async fn registered(id: DeviceId) -> bool {
	for _ in 0..100 {
		if DEVICE_CONNECTIONS.read().await.contains_key(&id) {
			return true;
		}
		tokio::time::sleep(Duration::from_millis(20)).await;
	}
	false
}

async fn deregistered(id: DeviceId) -> bool {
	for _ in 0..100 {
		if !DEVICE_CONNECTIONS.read().await.contains_key(&id) {
			return true;
		}
		tokio::time::sleep(Duration::from_millis(20)).await;
	}
	false
}
