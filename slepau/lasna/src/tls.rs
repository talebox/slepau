//! **The device leg's TLS.** The placement doc is the certificate authority.
//!
//! `:7000` used to be plaintext with a shared secret on the first line: it
//! authenticated, it encrypted nothing, and WireGuard was the documented
//! stopgap. This module removes the stopgap. Both ends of the tunnel present
//! their Ed25519 node key, each checks the other's against the doc's enrolled
//! set, and `LASNA_SECRET` demotes to what it should always have been —
//! belt-and-braces on top of an authenticated, encrypted channel.
//!
//! ## Raw public keys, not certificates
//!
//! There is no X.509 here and no WebPKI. Both ends speak TLS 1.3 with RFC
//! 7250 raw public keys ([`rustls`] negotiates the
//! `client_certificate_type` / `server_certificate_type` extensions as soon
//! as a verifier says [`ServerCertVerifier::requires_raw_public_keys`]), so
//! what travels in the `Certificate` message is a 44-byte Ed25519
//! `SubjectPublicKeyInfo` and nothing else — no names, no validity window,
//! no issuer, nothing for a verifier to be tempted to trust.
//!
//! The alternative was a doc-derived CA: the family root key issuing node
//! certs. It is more conventional and it was refused, because it would put a
//! second signing hierarchy beside `K_ROOT` (which signs docs) and `K_NODE`
//! (which signs heads) — and the whole point of enrollment is that the doc
//! already *is* the list of who is real. A certificate would only restate it,
//! with an expiry date that can disagree with it.
//!
//! WebPKI stays a guest-door concern: the browser-facing TLS the nginx lanes
//! terminate is a different plane with a different trust root, and nothing in
//! this file should ever grow a root store.
//!
//! ## Why a key type of its own
//!
//! [`common::wire::WireKey`] wraps the same `K_NODE` secret and deliberately
//! exposes only `prove()`, so a handshake signature can never be spent as a
//! durability record; [`common::blob::BlobKey`] is a separate newtype over the
//! same bytes for the same reason. [`TunnelKey`] is the third. It never signs
//! anything this repo chose the bytes of — what it signs is TLS 1.3's
//! `CertificateVerify`, whose payload begins with 64 space characters and a
//! fixed context string, so those bytes cannot collide with a
//! `talebox-wire-v1` / `talebox-blob-v1` / `talebox-doc-v1` payload by
//! construction. Same secret on disk, four types, no shared method.
//!
//! ## No flag day
//!
//! [`TlsMode::Auto`], the default, decides from **local** configuration only:
//! TLS if this box has a doc that enrolls it and a node key to key it with,
//! plaintext otherwise, loudly logged either way. It never downgrades because
//! a peer asked it to — a fallback triggered by the far end is an attacker's
//! lever, not a compatibility feature.
//!
//! The relay in `Auto` accepts both: a TLS record starts `0x16` and the
//! plaintext handshake starts `D` or `S`, so one peeked byte tells them apart
//! with no ambiguity. That is what makes a relay upgradeable before its
//! devices are. `LASNA_TLS=require` closes the plaintext door once they have
//! followed.

use std::{
	fmt, io,
	path::{Path, PathBuf},
	pin::Pin,
	str::FromStr,
	sync::{Arc, Mutex},
	task::{Context, Poll},
	time::SystemTime,
};

use common::federation::{Doc, Fed, DOC_FILE, FED_DIR};
use log::{info, warn};
use pool::{PoolError, PoolResult};
use tokio::{
	io::{AsyncRead, AsyncWrite, ReadBuf},
	net::TcpStream,
};
use tokio_rustls::{
	rustls::{
		client::{
			danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
			AlwaysResolvesClientRawPublicKeys,
		},
		crypto::{ring, verify_tls13_signature_with_raw_key, CryptoProvider},
		pki_types::{
			CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName,
			SubjectPublicKeyInfoDer, UnixTime,
		},
		server::{
			danger::{ClientCertVerified, ClientCertVerifier},
			AlwaysResolvesServerRawPublicKeys,
		},
		sign::CertifiedKey,
		version, ClientConfig, DigitallySignedStruct, DistinguishedName, Error as TlsError,
		ServerConfig, SignatureScheme,
	},
	TlsAcceptor, TlsConnector,
};

use crate::{error::Error, Result};

/// The switch, following `TALEBOX_UPDATE` / `TALEBOX_WEB`'s convention.
pub const TLS_ENV: &str = "LASNA_TLS";

/// The first byte of a TLS record is the content type, and a ClientHello's is
/// `handshake`. No plaintext handshake line can start with it: they start
/// `DEVICE` or `SESSION`.
const TLS_RECORD_HANDSHAKE: u8 = 0x16;

/// The name the device puts in [`ServerName`]. It is a placeholder and it
/// never reaches the wire (SNI is switched off): on this plane a peer is its
/// node key, and a hostname is a routing detail the doc already owns.
const UNUSED_SERVER_NAME: &str = "lasna.invalid";

/// `SubjectPublicKeyInfo ::= SEQUENCE { AlgorithmIdentifier, BIT STRING }`
/// for `id-Ed25519` (OID 1.3.101.112). Ed25519 has no parameters and a fixed
/// key length, so the whole prefix is a constant and the encoding is exactly
/// 44 bytes — which is why this can be matched rather than parsed.
const SPKI_ED25519_PREFIX: [u8; 12] = [
	0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
];
const SPKI_ED25519_LEN: usize = SPKI_ED25519_PREFIX.len() + 32;

/// `OneAsymmetricKey` (PKCS#8 v1) for `id-Ed25519`, wrapping the 32-byte
/// seed in an inner `OCTET STRING`. Constant for the same reason as above.
///
/// Hand-rolled rather than pulled from `ed25519-dalek`'s optional `pkcs8`
/// feature: enabling a feature on a workspace dependency turns it on for
/// every crate in the tree, and 16 bytes of DER that RFC 8410 fixes forever
/// is a smaller thing to own than that.
const PKCS8_ED25519_PREFIX: [u8; 16] = [
	0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22,
	0x04, 0x20,
];

// ── the switch ─────────────────────────────────────────────────────────

/// What `LASNA_TLS` asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TlsMode {
	/// Never. Chapter 2's tunnel, byte for byte.
	Off,
	/// TLS if this box is federated, plaintext if it isn't — and, on the
	/// relay, both accepted so devices can follow at their own pace.
	#[default]
	Auto,
	/// TLS or nothing: a missing doc is a boot failure and a plaintext peer
	/// is a refusal. The intended steady state.
	Require,
}

impl FromStr for TlsMode {
	type Err = Error;
	fn from_str(v: &str) -> Result<Self> {
		match v.trim() {
			"0" | "off" | "false" | "no" => Ok(Self::Off),
			"" | "auto" => Ok(Self::Auto),
			"1" | "on" | "true" | "yes" | "require" => Ok(Self::Require),
			v => Err(Error::InvalidTlsMode(v.into())),
		}
	}
}

impl TlsMode {
	pub fn from_env() -> Result<Self> {
		Self::from_str(&std::env::var(TLS_ENV).unwrap_or_default())
	}

	pub fn as_str(&self) -> &'static str {
		match self {
			Self::Off => "off",
			Self::Auto => "auto",
			Self::Require => "require",
		}
	}
}

// ── the doc, and re-reading it ─────────────────────────────────────────

/// `<pool>/fed/doc.json`, verified against `K_ROOT_PUB`, re-read when it
/// changes on disk.
///
/// lasna is not a slepau and never opens the pool, so it reads the doc the
/// way any other reader does: a root-signed file, verified with the public
/// half this box was enrolled with. That needs no running node, which is the
/// point — a relay must be able to decide who may connect while every node in
/// the family is asleep.
///
/// Re-reading matters more here than the cost of a `stat`. A doc at epoch+1
/// that drops a node is the *only* way that node stops being able to open a
/// tunnel, and a relay that needed restarting to notice would leave the
/// dropped box connected for as long as nobody thought to bounce the service.
pub struct DocSource {
	fed: Fed,
	path: PathBuf,
	/// Size and mtime of the bytes behind the doc in force. `Fed::accept`
	/// writes `.part`-then-rename, so a change of either means a whole new
	/// file, never a half-written one.
	stamp: Mutex<Option<(SystemTime, u64)>>,
}

impl fmt::Debug for DocSource {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("DocSource")
			.field("path", &self.path)
			.field("epoch", &self.fed.doc().map(|d| d.doc_epoch))
			.finish()
	}
}

impl DocSource {
	/// `Ok(None)` when there is no doc at all — a box that hasn't been
	/// federated is not a broken box, and the caller turns that into
	/// chapter 2's plaintext tunnel.
	///
	/// A doc that *is* there and doesn't verify is an error, never a shrug:
	/// silently ignoring it would run an enrolled relay with the access rules
	/// of an unenrolled one.
	pub fn open(pool_root: &Path, root_pub: &Path) -> PoolResult<Option<Self>> {
		let path = pool_root.join(FED_DIR).join(DOC_FILE);
		if !path.exists() {
			return Ok(None);
		}
		let root = Fed::root_public(root_pub)?;
		let fed = Fed::open(pool_root, root)?;
		let source = Self {
			fed,
			path,
			stamp: Mutex::new(None),
		};
		source.stamp_now();
		Ok(Some(source))
	}

	fn on_disk(&self) -> Option<(SystemTime, u64)> {
		std::fs::metadata(&self.path)
			.ok()
			.map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()))
	}

	fn stamp_now(&self) {
		if let Ok(mut slot) = self.stamp.lock() {
			*slot = self.on_disk();
		}
	}

	/// The doc in force, re-reading first if the file moved under us.
	///
	/// Called once per connection rather than from a polling task: the device
	/// leg sees a handful of connections a minute at most, and deciding from
	/// the bytes that are on disk *now* is easier to reason about than
	/// deciding from whatever a timer last managed to load.
	pub fn doc(&self) -> Option<Arc<Doc>> {
		if self.stamp.lock().ok().and_then(|s| *s) != self.on_disk() {
			// Stamped before the reload, so bad bytes are complained about once
			// per change rather than once per connection.
			self.stamp_now();
			match self.fed.reload() {
				Ok(Some(doc)) => info!(
					"Placement doc reloaded: epoch {}, {} nodes enrolled.",
					doc.doc_epoch,
					doc.nodes.len()
				),
				Ok(None) => warn!(
					"{:?} is gone; no placement doc is in force, so no peer can be \
					 checked against one.",
					self.path
				),
				// `Fed::reload` leaves the doc already in force alone when the new
				// bytes don't verify, which is the safe direction: a bad write
				// must never widen who may connect.
				Err(err) => warn!(
					"{:?} changed and doesn't verify ({err}); keeping the doc already in \
					 force.",
					self.path
				),
			}
		}
		self.fed.doc()
	}
}

// ── this box's identity on the tunnel ──────────────────────────────────

/// The `K_NODE` secret, in the one shape rustls can hold it.
///
/// See the module docs for why this is a newtype and not a method on
/// [`common::wire::WireKey`].
pub struct TunnelKey {
	/// The 44-byte Ed25519 SPKI this end presents as its "certificate".
	spki: CertificateDer<'static>,
	node_pk: [u8; 32],
	key: Arc<dyn tokio_rustls::rustls::sign::SigningKey>,
}

impl TunnelKey {
	pub fn from_bytes(secret: [u8; 32], provider: &CryptoProvider) -> PoolResult<Self> {
		let mut pkcs8 = Vec::with_capacity(PKCS8_ED25519_PREFIX.len() + 32);
		pkcs8.extend_from_slice(&PKCS8_ED25519_PREFIX);
		pkcs8.extend_from_slice(&secret);
		let key = provider
			.key_provider
			.load_private_key(PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(pkcs8)))
			.map_err(|e| PoolError::Format(format!("node key isn't usable for TLS: {e}")))?;
		// Taken from the signer rather than re-derived here: the bytes rustls
		// will actually put on the wire are the bytes the peer checks against
		// the doc, and deriving them twice is one chance for them to differ.
		let spki = key.public_key().ok_or(PoolError::Signature(
			"TLS provider won't reveal the node key's public half",
		))?;
		let node_pk = node_key_from_spki(spki.as_ref()).ok_or(PoolError::Signature(
			"TLS provider produced something that isn't an Ed25519 public key",
		))?;
		Ok(Self {
			spki: CertificateDer::from(spki.as_ref().to_vec()),
			node_pk,
			key,
		})
	}

	/// Reads `K_NODE`. Absent is an error rather than a mint, exactly as it is
	/// for the wire and the blob plane: the tunnel is not the thing that
	/// should be inventing this box's identity.
	pub fn load(path: &Path, provider: &CryptoProvider) -> PoolResult<Self> {
		let bytes = pool::seal::read_key32(path)?.ok_or_else(|| {
			PoolError::NotFound(format!(
				"{path:?} \u{2014} no node key, so this box can't key the tunnel's TLS \
				 with one. It is minted at pool open."
			))
		})?;
		Self::from_bytes(bytes, provider)
	}

	pub fn public(&self) -> [u8; 32] { self.node_pk }

	/// The SPKI as it goes on the wire. Only the tests want the bytes —
	/// production hands the whole [`CertifiedKey`] to rustls — and what they
	/// check is that what a peer receives is what [`node_key_from_spki`] reads
	/// back out of it.
	#[cfg(test)]
	pub fn spki(&self) -> &[u8] { self.spki.as_ref() }

	fn certified(&self) -> Arc<CertifiedKey> {
		Arc::new(CertifiedKey::new(vec![self.spki.clone()], self.key.clone()))
	}
}

/// The 32 raw bytes inside an Ed25519 `SubjectPublicKeyInfo`, or `None` if it
/// isn't one.
///
/// Strict on purpose. Anything that isn't exactly the RFC 8410 encoding of an
/// Ed25519 key — an RSA key, a real certificate, a re-encoding with a
/// different length form — is refused rather than parsed leniently, because
/// the only thing this plane trusts is a 32-byte key that appears verbatim in
/// the doc, and a lenient reader is how a key that isn't quite that one gets
/// compared anyway.
pub fn node_key_from_spki(spki: &[u8]) -> Option<[u8; 32]> {
	if spki.len() != SPKI_ED25519_LEN
		|| spki[..SPKI_ED25519_PREFIX.len()] != SPKI_ED25519_PREFIX
	{
		return None;
	}
	spki[SPKI_ED25519_PREFIX.len()..].try_into().ok()
}

// ── the verifier: the doc is the CA ────────────────────────────────────

/// **The whole trust decision**, shared by both ends: is the key this peer
/// presented one the placement doc enrolls?
///
/// Returns the peer's name in the doc — one quint, the prefix of every ID it
/// mints — so the connection can be logged as a box rather than as an IP.
///
/// Every refusal says which of the three things went wrong, because the
/// person reading it is holding a tunnel that won't come up and a TLS alert
/// that says only `handshake_failure`.
pub fn enrolled_peer(
	docs: &DocSource,
	presented: &[u8],
) -> std::result::Result<String, TlsError> {
	let Some(node_pk) = node_key_from_spki(presented) else {
		return Err(TlsError::General(format!(
			"A peer presented {} bytes that aren't an Ed25519 raw public key. The \
			 device leg keys TLS off doc-enrolled node keys and accepts nothing else \
			 \u{2014} there is no certificate authority on this plane.",
			presented.len()
		)));
	};
	let Some(doc) = docs.doc() else {
		return Err(TlsError::General(format!(
			"No placement doc is in force on this box, so there is nothing to check \
			 node key {} against. Enroll it, or set {TLS_ENV}=off to go back to the \
			 plaintext tunnel.",
			hex::encode(node_pk)
		)));
	};
	let Some((name, _)) = doc.node_by_key(&node_pk) else {
		return Err(TlsError::General(format!(
			"Node key {} isn't enrolled in this federation's placement doc (epoch {}), \
			 so it may not use the device tunnel. Run the join ceremony and sign a doc \
			 that has it.",
			hex::encode(node_pk),
			doc.doc_epoch
		)));
	};
	Ok(name.to_string())
}

/// One verifier, worn two ways. The relay checks the device and the device
/// checks the relay against the same rule, so there is exactly one answer to
/// "who is allowed on this tunnel" and it lives in one place.
struct DocIsTheCa {
	docs: Arc<DocSource>,
	provider: Arc<CryptoProvider>,
}

impl fmt::Debug for DocIsTheCa {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("DocIsTheCa")
			.field("docs", &self.docs)
			.finish()
	}
}

impl DocIsTheCa {
	fn verify_rpk_signature(
		&self,
		message: &[u8],
		cert: &CertificateDer<'_>,
		dss: &DigitallySignedStruct,
	) -> std::result::Result<HandshakeSignatureValid, TlsError> {
		verify_tls13_signature_with_raw_key(
			message,
			&SubjectPublicKeyInfoDer::from(cert.as_ref()),
			dss,
			&self.provider.signature_verification_algorithms,
		)
	}
}

/// Only Ed25519. Advertising one scheme keeps the handshake honest about what
/// this plane actually is: if a peer can't sign with its node key, there is no
/// second identity it could fall back to.
fn ed25519_only() -> Vec<SignatureScheme> { vec![SignatureScheme::ED25519] }

impl ServerCertVerifier for DocIsTheCa {
	fn verify_server_cert(
		&self,
		end_entity: &CertificateDer<'_>,
		intermediates: &[CertificateDer<'_>],
		_server_name: &ServerName<'_>,
		_ocsp: &[u8],
		_now: UnixTime,
	) -> std::result::Result<ServerCertVerified, TlsError> {
		if !intermediates.is_empty() {
			return Err(TlsError::General(
				"The relay sent a chain. There are no chains on this plane: the doc is \
				 the only authority, and a key either appears in it or doesn't."
					.into(),
			));
		}
		let name = enrolled_peer(&self.docs, end_entity.as_ref())?;
		log::debug!("Relay identified itself as node {name}");
		Ok(ServerCertVerified::assertion())
	}

	fn verify_tls12_signature(
		&self,
		_message: &[u8],
		_cert: &CertificateDer<'_>,
		_dss: &DigitallySignedStruct,
	) -> std::result::Result<HandshakeSignatureValid, TlsError> {
		// Unreachable: the config offers TLS 1.3 alone, because raw public
		// keys are a 1.3 feature. Saying so beats a misleading `unimplemented`.
		Err(TlsError::General(
			"The device leg speaks TLS 1.3 only; raw public keys have no TLS 1.2 form".into(),
		))
	}

	fn verify_tls13_signature(
		&self,
		message: &[u8],
		cert: &CertificateDer<'_>,
		dss: &DigitallySignedStruct,
	) -> std::result::Result<HandshakeSignatureValid, TlsError> {
		self.verify_rpk_signature(message, cert, dss)
	}

	fn supported_verify_schemes(&self) -> Vec<SignatureScheme> { ed25519_only() }

	fn requires_raw_public_keys(&self) -> bool { true }
}

impl ClientCertVerifier for DocIsTheCa {
	/// Empty, and it must be: a hint list is a list of *certificate*
	/// authorities, and there are none. The device knows which key to present
	/// without being told.
	fn root_hint_subjects(&self) -> &[DistinguishedName] { &[] }

	fn verify_client_cert(
		&self,
		end_entity: &CertificateDer<'_>,
		intermediates: &[CertificateDer<'_>],
		_now: UnixTime,
	) -> std::result::Result<ClientCertVerified, TlsError> {
		if !intermediates.is_empty() {
			return Err(TlsError::General(
				"A peer sent a chain. There are no chains on this plane: the doc is the \
				 only authority, and a key either appears in it or doesn't."
					.into(),
			));
		}
		enrolled_peer(&self.docs, end_entity.as_ref())?;
		Ok(ClientCertVerified::assertion())
	}

	fn verify_tls12_signature(
		&self,
		_message: &[u8],
		_cert: &CertificateDer<'_>,
		_dss: &DigitallySignedStruct,
	) -> std::result::Result<HandshakeSignatureValid, TlsError> {
		Err(TlsError::General(
			"The device leg speaks TLS 1.3 only; raw public keys have no TLS 1.2 form".into(),
		))
	}

	fn verify_tls13_signature(
		&self,
		message: &[u8],
		cert: &CertificateDer<'_>,
		dss: &DigitallySignedStruct,
	) -> std::result::Result<HandshakeSignatureValid, TlsError> {
		self.verify_rpk_signature(message, cert, dss)
	}

	fn supported_verify_schemes(&self) -> Vec<SignatureScheme> { ed25519_only() }

	fn requires_raw_public_keys(&self) -> bool { true }
}

// ── the leg itself ─────────────────────────────────────────────────────

/// One end of the tunnel, wrapped or not.
///
/// The two halves of lasna hand these to `copy_bidirectional` and to
/// `tokio::io::split`, neither of which cares which variant it got — which is
/// the only reason turning TLS on didn't need two copies of the splice loop.
#[derive(Debug)]
pub enum Leg {
	Plain(TcpStream),
	/// What the relay accepted.
	Server(Box<tokio_rustls::server::TlsStream<TcpStream>>),
	/// What the device dialled.
	Client(Box<tokio_rustls::client::TlsStream<TcpStream>>),
}

macro_rules! dispatch {
	($self:expr, $s:pat => $body:expr) => {
		match $self.get_mut() {
			Leg::Plain($s) => $body,
			Leg::Server($s) => $body,
			Leg::Client($s) => $body,
		}
	};
}

impl Leg {
	pub fn is_tls(&self) -> bool { !matches!(self, Self::Plain(_)) }

	/// The socket underneath, for the keepalive timings the control channel
	/// sets on itself.
	pub fn tcp(&self) -> &TcpStream {
		match self {
			Self::Plain(s) => s,
			Self::Server(s) => s.get_ref().0,
			Self::Client(s) => s.get_ref().0,
		}
	}
}

impl AsyncRead for Leg {
	fn poll_read(
		self: Pin<&mut Self>,
		cx: &mut Context<'_>,
		buf: &mut ReadBuf<'_>,
	) -> Poll<io::Result<()>> {
		dispatch!(self, s => Pin::new(s).poll_read(cx, buf))
	}
}

impl AsyncWrite for Leg {
	fn poll_write(
		self: Pin<&mut Self>,
		cx: &mut Context<'_>,
		buf: &[u8],
	) -> Poll<io::Result<usize>> {
		dispatch!(self, s => Pin::new(s).poll_write(cx, buf))
	}

	fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
		dispatch!(self, s => Pin::new(s).poll_flush(cx))
	}

	fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
		dispatch!(self, s => Pin::new(s).poll_shutdown(cx))
	}

	fn poll_write_vectored(
		self: Pin<&mut Self>,
		cx: &mut Context<'_>,
		bufs: &[io::IoSlice<'_>],
	) -> Poll<io::Result<usize>> {
		dispatch!(self, s => Pin::new(s).poll_write_vectored(cx, bufs))
	}

	fn is_write_vectored(&self) -> bool {
		match self {
			Self::Plain(s) => s.is_write_vectored(),
			Self::Server(s) => s.is_write_vectored(),
			Self::Client(s) => s.is_write_vectored(),
		}
	}
}

// ── what the two halves hold ───────────────────────────────────────────

/// Everything TLS needs, once this box turns out to have it.
struct Wired {
	acceptor: TlsAcceptor,
	connector: TlsConnector,
	/// This box's own name in the doc, for the boot line.
	name: String,
}

/// The device leg's TLS, as one thing both halves carry.
pub struct Tls {
	mode: TlsMode,
	/// `None` in [`TlsMode::Off`], and in [`TlsMode::Auto`] on a box with no
	/// doc — which is chapter 2's tunnel, unchanged.
	wired: Option<Wired>,
}

impl fmt::Debug for Tls {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.describe())
	}
}

impl Tls {
	/// Chapter 2's tunnel: no TLS, `LASNA_SECRET` alone.
	pub fn off() -> Self {
		Self {
			mode: TlsMode::Off,
			wired: None,
		}
	}

	pub fn enabled(&self) -> bool { self.wired.is_some() }

	/// This box's name in the doc, once TLS is up.
	pub fn name(&self) -> Option<&str> { self.wired.as_ref().map(|w| w.name.as_str()) }

	/// The half-line both halves log once they are up, so an operator can read
	/// off a running relay whether the tunnel is encrypted and as whom,
	/// without a packet capture.
	pub fn describe(&self) -> String {
		if !self.enabled() {
			return format!("in plaintext ({TLS_ENV}={})", self.mode.as_str());
		}
		format!(
			"over TLS as node {} ({TLS_ENV}={})",
			self.name().unwrap_or_default(),
			self.mode.as_str()
		)
	}

	/// Reads `LASNA_TLS`, the doc and `K_NODE`, and says out loud which mode
	/// the relay came up in — an operator looking at a tunnel that is or isn't
	/// encrypted should not have to infer it from a packet capture.
	///
	/// `Err` only ever means [`TlsMode::Require`] couldn't be honoured; every
	/// [`TlsMode::Auto`] shortfall is a warning and a plaintext tunnel.
	pub fn from_env() -> Result<Self> {
		let mode = TlsMode::from_env()?;
		if mode == TlsMode::Off {
			info!(
				"{TLS_ENV}=off: the device leg is plaintext. LASNA_SECRET authenticates \
				 it and nothing encrypts it."
			);
			return Ok(Self::off());
		}
		Self::open(
			mode,
			Path::new(pool::POOL_FOLDER.as_str()),
			Path::new(pool::K_ROOT_PUB.as_str()),
			Path::new(pool::K_NODE.as_str()),
		)
	}

	/// The part `from_env` can point at a temporary directory.
	pub fn open(
		mode: TlsMode,
		pool_root: &Path,
		root_pub: &Path,
		node_key: &Path,
	) -> Result<Self> {
		let unfederated = |why: String| -> Result<Self> {
			if mode == TlsMode::Require {
				return Err(Error::TlsUnavailable(why));
			}
			warn!(
				"{why} The device leg stays plaintext, exactly as it was before this box \
				 was federated; LASNA_SECRET still authenticates it. Set \
				 {TLS_ENV}=require once the doc reaches this box."
			);
			Ok(Self { mode, wired: None })
		};

		let docs = match DocSource::open(pool_root, root_pub) {
			Ok(Some(docs)) => docs,
			Ok(None) => {
				return unfederated(format!(
					"No placement doc at {:?}, so there are no node keys to key TLS with.",
					pool_root.join(FED_DIR).join(DOC_FILE)
				))
			},
			Err(err) => return unfederated(format!("Placement doc unusable: {err}.")),
		};

		let provider = Arc::new(ring::default_provider());
		let key = match TunnelKey::load(node_key, &provider) {
			Ok(key) => key,
			Err(err) => return unfederated(format!("No usable node key: {err}.")),
		};

		// A key the doc doesn't know cannot complete a handshake in either
		// direction, so coming up "with TLS" on one would only turn a clear
		// misconfiguration into an unexplained connection failure later.
		let Some(name) = docs
			.doc()
			.and_then(|d| d.node_by_key(&key.public()).map(|(n, _)| n.to_string()))
		else {
			return unfederated(format!(
				"This box's node key {} isn't enrolled in the placement doc it holds.",
				hex::encode(key.public())
			));
		};

		let docs = Arc::new(docs);
		let verifier = Arc::new(DocIsTheCa {
			docs: docs.clone(),
			provider: provider.clone(),
		});

		// Client auth is mandatory by default once a verifier is set, and it
		// must stay that way: a relay that merely *offered* it would splice a
		// stranger's stream to a device's subdomain on the strength of a shared
		// secret alone, which is the hole this whole module closes.
		let server = ServerConfig::builder_with_provider(provider.clone())
			.with_protocol_versions(&[&version::TLS13])
			.map_err(|e| Error::TlsUnavailable(e.to_string()))?
			.with_client_cert_verifier(verifier.clone())
			.with_cert_resolver(Arc::new(AlwaysResolvesServerRawPublicKeys::new(
				key.certified(),
			)));

		let mut client = ClientConfig::builder_with_provider(provider)
			.with_protocol_versions(&[&version::TLS13])
			.map_err(|e| Error::TlsUnavailable(e.to_string()))?
			.dangerous()
			.with_custom_certificate_verifier(verifier)
			.with_client_cert_resolver(Arc::new(AlwaysResolvesClientRawPublicKeys::new(
				key.certified(),
			)));
		// The relay's identity is its node key, not its name, and sending a
		// placeholder SNI would only invite something in the middle to route
		// on it.
		client.enable_sni = false;

		info!(
			"Device leg speaks TLS ({TLS_ENV}={}), keyed by node {name} ({}). Peers must \
			 be enrolled in the placement doc; LASNA_SECRET still authenticates the \
			 handshake line inside it.",
			mode.as_str(),
			hex::encode(key.public())
		);

		Ok(Self {
			mode,
			wired: Some(Wired {
				acceptor: TlsAcceptor::from(Arc::new(server)),
				connector: TlsConnector::from(Arc::new(client)),
				name,
			}),
		})
	}

	/// Takes a freshly accepted socket and returns the leg the handshake line
	/// should be read from.
	///
	/// One peeked byte decides. In [`TlsMode::Auto`] both are allowed, so a
	/// relay can be upgraded before the devices dialling it are; in
	/// [`TlsMode::Require`] a plaintext peer is refused by name, because
	/// "connection closed" is not a diagnosis anybody can act on.
	pub async fn accept(&self, socket: TcpStream) -> Result<Leg> {
		let mut first = [0u8; 1];
		// 0 means the peer hung up before saying anything; let the handshake
		// read report that, so there is one place that error comes from.
		let looks_tls =
			socket.peek(&mut first).await? > 0 && first[0] == TLS_RECORD_HANDSHAKE;
		let Some(wired) = &self.wired else {
			// A peer that is further along than this relay: name that, rather
			// than let the handshake parser call a ClientHello a malformed line.
			return if looks_tls {
				Err(Error::TlsUnexpected)
			} else {
				Ok(Leg::Plain(socket))
			};
		};
		if !looks_tls {
			return match self.mode {
				TlsMode::Require => Err(Error::TlsRequired),
				_ => Ok(Leg::Plain(socket)),
			};
		}
		Ok(Leg::Server(Box::new(
			wired.acceptor.accept(socket).await.map_err(Error::Tls)?,
		)))
	}

	/// The device end of the same decision — made from what *this* box holds,
	/// never from what the relay answered. A downgrade the far end can trigger
	/// is not a fallback, it is the attack.
	pub async fn connect(&self, socket: TcpStream) -> Result<Leg> {
		let Some(wired) = &self.wired else {
			return Ok(Leg::Plain(socket));
		};
		let name = ServerName::try_from(UNUSED_SERVER_NAME)
			.map_err(|_| Error::TlsUnavailable("placeholder server name".into()))?;
		Ok(Leg::Client(Box::new(
			wired
				.connector
				.connect(name, socket)
				.await
				.map_err(Error::Tls)?,
		)))
	}
}
