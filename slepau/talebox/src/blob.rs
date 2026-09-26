//! **The blob plane** — the node-key-authenticated HTTP pull.
//!
//! The other half of "blobs never ride the wire". [`common::wire`] carries
//! four ~2 KiB messages and refuses anything larger; the bytes themselves
//! move here, over ordinary HTTP, holder-to-source, never through a
//! middleman. Three endpoints, all of them the *node's* rather than a
//! slepau's, because who holds a blob is a runtime question the placement
//! doc answers:
//!
//! ```text
//! GET  /pool/blob/<address>   the ciphertext, to an enrolled peer
//! GET  /pool/holds/<address>  200 or 404 — the census, no bytes
//! POST /pool/claim            "you hold this now"; the receiver pulls
//! ```
//!
//! ## Everything self-verifies by address
//!
//! An address is `blake3` of the *ciphertext* ([`pool::seal::Address`]), so
//! a puller re-hashes every byte it received before it stores it and a
//! keyless blind-tier holder is exactly as safe as a member. That is why
//! the claim is a claim and not a push: bytes that arrive vouched for by
//! the sender are trusted because of who sent them, and bytes that arrive
//! at their own name are trusted because of what they are. Only the second
//! property survives a compromised peer.
//!
//! ## Who is allowed
//!
//! [`common::blob`] — a signature by an Ed25519 key the doc enrolls, over
//! the method, the path, a timestamp and a nonce. The doc is the CA; there
//! is no WebPKI on this plane. See that module for what the timestamp
//! window does and does not buy.
//!
//! ## The claim is a disk-fill vector, and it is bounded
//!
//! A claim from an enrolled peer for a blob the doc's rendezvous does *not*
//! place here is still honoured — a pin is a legitimate extra copy, and a
//! holder that argued with the doc's arithmetic would break the day two
//! boxes disagreed about an epoch by one. But "enrolled peer may fill my
//! disk" is not a sentence worth leaving unqualified, so [`Claims`] caps
//! total accepted bytes and blobs with a [`pool::Budget`], the way
//! [`pool::Pool::heal`] caps a drain, and an off-rendezvous claim is logged
//! by name.
//!
//! ## The sync/async seam
//!
//! [`pool::Placer`] is synchronous and this is HTTP. See [`Http::block_on`]
//! — getting that bridge wrong deadlocks the node, so it is documented at
//! length rather than inlined.

// The fallible function below answers `Result<_, Response>` — axum's own
// answer type, the shape `IntoResponse` routes are written in. Boxing it for
// a size lint would respell its signature for a memory hint.
#![allow(
	clippy::result_large_err,
	reason = "the Err half is axum's Response, the door's answer type — boxing it respells the route"
)]

use std::{
	sync::{Arc, Mutex, OnceLock},
	time::Duration,
};

use axum::{
	Json, Router,
	body::Body,
	extract::Path,
	http::{HeaderMap, Method, StatusCode, header},
	response::{IntoResponse, Response},
	routing::{get, post},
};
use common::{
	blob::{BLOB_SCHEME, BlobKey},
	federation::{BoxEntry, Doc, Fed},
};
use log::{debug, info, warn};
use pool::{Budget, Node, Placer, Pool, PoolError, PoolResult, SealStats, seal::Address};
use serde::{Deserialize, Serialize};
use tokio::{net::TcpStream, time};
use tokio_rustls::{
	TlsConnector,
	rustls::{ClientConfig, RootCertStore, pki_types::ServerName},
};

/// The wire's parse of a doc address, reused rather than copied: both
/// planes dial the same `addrs` column, so both have to agree about what a
/// scheme-less entry means.
use crate::fed::address;

/// The ceiling on one blob body, in *either* direction.
///
/// A family blob is a chunk-sized ciphertext ([`pool::chunker::CHUNK_MAX`]
/// is 256 KiB), so 128 MiB is not a limit anybody meets by storing photos —
/// it is the limit a release artifact meets, since those are whole sealed
/// blobs rather than chunks of one, and the node binary is tens of
/// megabytes. Its real job is on the *receiving* side: without it a peer
/// answering a pull could stream forever and the address check would never
/// get a chance to run.
pub const BLOB_MAX_BYTES: usize = 128 * 1024 * 1024;

/// How long one HTTP hop may take: connect, then the whole exchange.
///
/// Generous compared to the wire's, because this one is moving bytes over
/// somebody's uplink rather than trading a handshake.
const CONNECT_SECS: u64 = 15;
const EXCHANGE_SECS: u64 = 300;

// ── the claim ──────────────────────────────────────────────────────────

/// "You are a holder of this address; here is where to get it."
///
/// `from` is a list rather than one address because the source that knows
/// to send a claim is not always the source that is reachable: a NAT'd
/// household lists nothing dialable and names a peer that does.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Claim {
	pub address: String,
	/// Which dataset's policy this copy is for. Empty is honest rather than
	/// invented: [`pool::Placer::place`] is handed an address and a node and
	/// no dataset, and widening that signature would ripple through
	/// `ensure_durable` and `heal`, both of which the plan pins. An empty
	/// dataset means "the default policy", which is what a family that has
	/// set no per-dataset override has anyway.
	pub dataset: String,
	/// Base URLs to pull from, tried in order. `<addr><BLOB><address>`.
	pub from: Vec<String>,
}

/// What the claimant is told, so a `place` that returned `Ok(true)` can say
/// *why* it is true.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Claimed {
	pub address: String,
	/// `true` when the blob was already on disk — a re-claim, and the
	/// commonest answer once a federation has settled.
	pub already: bool,
	pub bytes: u64,
}

/// The accounting behind "an enrolled peer may not fill my disk".
///
/// Deliberately since-boot and in memory: a persistent quota would be a
/// second durable thing to reconcile with the pool, and the failure this
/// guards against (a peer looping on claims) is one a restart legitimately
/// forgives. `Budget::unlimited()` is the default and is logged at open, so
/// an operator who wants the cap knows it is theirs to set.
struct Claims {
	budget: Budget,
	spent: Mutex<SealStats>,
}

impl Claims {
	/// Reads `TALEBOX_CLAIM_MAX_BYTES` / `TALEBOX_CLAIM_MAX_BLOBS`.
	fn from_env() -> Self {
		let parse = |name: &str| {
			std::env::var(name)
				.ok()
				.and_then(|v| v.parse().ok())
				.filter(|v| *v > 0)
		};
		let budget = Budget {
			max_new_bytes: parse("TALEBOX_CLAIM_MAX_BYTES"),
			max_new_blobs: parse("TALEBOX_CLAIM_MAX_BLOBS").map(|v| v as usize),
			pace: None,
		};
		if budget.max_new_bytes.is_none() && budget.max_new_blobs.is_none() {
			info!(
				"[blob] Claims from enrolled peers are unbounded. That is a disk-fill \
				 vector as wide as the doc's enrolled set \u{2014} set \
				 TALEBOX_CLAIM_MAX_BYTES to cap it."
			);
		}
		Self {
			budget,
			spent: Mutex::new(SealStats::default()),
		}
	}

	/// Is there room for one more blob of `bytes`?
	///
	/// Charged *before* the pull, at the ceiling rather than the real size,
	/// because the real size isn't known until the bytes have arrived and by
	/// then the disk has already paid for them. Two peers claiming at once
	/// therefore reserve twice, which is the point: a budget spent only on
	/// completion is a budget a concurrent caller walks straight past.
	fn charge(&self, bytes: u64) -> bool {
		let Ok(mut spent) = self.spent.lock() else {
			return false;
		};
		let over = |cap: Option<u64>, have: u64, add: u64| {
			cap.is_some_and(|cap| have.saturating_add(add) > cap)
		};
		if over(self.budget.max_new_bytes, spent.sealed_bytes, bytes)
			|| over(
				self.budget.max_new_blobs.map(|v| v as u64),
				spent.new_chunks as u64,
				1,
			) {
			return false;
		}
		spent.new_chunks += 1;
		spent.sealed_bytes += bytes;
		true
	}

	/// Gives back what was reserved and never written: the whole reservation
	/// when a pull failed, and the difference between the ceiling and the
	/// real size when it succeeded. Without the second one, a family whose
	/// blobs are 64 KiB would spend a gigabyte of budget on eight of them.
	fn refund(&self, blobs: usize, bytes: u64) {
		if let Ok(mut spent) = self.spent.lock() {
			spent.new_chunks = spent.new_chunks.saturating_sub(blobs);
			spent.sealed_bytes = spent.sealed_bytes.saturating_sub(bytes);
		}
	}
}

// ── the plane ──────────────────────────────────────────────────────────

/// Everything the blob endpoints and the [`Placer`] share: the doc to check
/// callers against, this box's key to sign its own requests with, and the
/// pool the bytes live in.
///
/// One instance per process. `serve.rs` builds it, hands it to the pool as
/// its placer and to the front door as its handler state, so the box that
/// answers a claim and the box that sends one are accounted for together.
pub struct Plane {
	fed: Arc<Fed>,
	key: BlobKey,
	pool: &'static Pool,
	claims: Claims,
}

impl Plane {
	/// `None` when this box has no pool — the same "not a fault, just not a
	/// federated node" answer [`crate::fed::open`] gives.
	pub fn open(fed: Arc<Fed>) -> PoolResult<Option<Arc<Self>>> {
		let Some(pool) = common::init::pool() else {
			return Ok(None);
		};
		let key = BlobKey::load(std::path::Path::new(pool::K_NODE.as_str()))?;
		Ok(Some(Arc::new(Self::new(fed, key, pool))))
	}

	/// The pieces, given rather than resolved from the environment. One
	/// process has exactly one pool, so the tests — which need two — build
	/// their planes through here.
	pub fn new(fed: Arc<Fed>, key: BlobKey, pool: &'static Pool) -> Self {
		Self {
			fed,
			key,
			pool,
			claims: Claims::from_env(),
		}
	}

	/// The doc in force. `pub(crate)` because [`crate::union`] fences on the
	/// very same one: a plane that authenticated a caller against one doc and
	/// then asked a *different* object who holds the pen is two answers to a
	/// question that has one.
	pub(crate) fn doc(&self) -> Option<Arc<Doc>> { self.fed.doc() }

	/// This box's name in the doc in force, or the empty string — which owns
	/// nothing, and is exactly the answer [`common::fenced::check`] wants from
	/// a box no doc has named yet.
	pub(crate) fn me(&self) -> String { self.fed.me().unwrap_or_default() }

	/// Does *this* box have the bytes? Named `has` and not `holds` so it can
	/// never be confused with [`Placer::holds`], which asks the same question
	/// of somebody else and answers it over the network.
	pub fn has(&self, address: &Address) -> bool { self.pool.store().has(address) }

	/// Checks an `Authorization: Node …` against the doc in force.
	///
	/// A box with no doc refuses everybody rather than nobody: the blob
	/// plane's only notion of "allowed" *is* the doc, so without one there
	/// is nothing to check against, and answering anyway would make an
	/// unfederated box an open blob server.
	///
	/// [`crate::union`] authenticates through this one function too, rather
	/// than growing its own: two node-auth implementations is one too many,
	/// and the second one is always the one that forgets the challenge header
	/// or the `warn!` with the caller's name in it.
	pub(crate) fn caller(
		&self,
		method: &Method,
		path: &str,
		headers: &HeaderMap,
	) -> Result<(String, BoxEntry), Response> {
		let Some(doc) = self.doc() else {
			return Err(refuse(
				StatusCode::FORBIDDEN,
				"This box has no record, so there is nobody it can recognise. \
				 The doc is the CA on this plane.",
			));
		};
		let Some(value) = headers
			.get(header::AUTHORIZATION)
			.and_then(|v| v.to_str().ok())
		else {
			return Err(
				(
					StatusCode::UNAUTHORIZED,
					[(
						header::WWW_AUTHENTICATE,
						format!("{BLOB_SCHEME} realm=\"talebox-pool\""),
					)],
					"The blob plane is node-key authenticated; see common/src/blob.rs.\n",
				)
					.into_response(),
			);
		};
		match common::blob::verify(value, method.as_str(), path, pool::now_secs(), &doc) {
			Ok((name, entry)) => Ok((name.to_owned(), entry.clone())),
			Err(err) => {
				// By name and by reason: the two things a family debugging a
				// stalled heal cannot get from a bare 403.
				warn!("[blob] Refused a {method} on {path}: {err}");
				Err(refuse(StatusCode::FORBIDDEN, &err.to_string()))
			},
		}
	}

	/// This box's key, for a plane that signs its own requests with it.
	///
	/// An accessor and not a public field: [`crate::union`] is the one caller
	/// outside this module, it wants exactly [`BlobKey::authorize`], and a
	/// `pub` field would be an invitation to hold the node's signing key
	/// somewhere it can't be found by grepping for this name.
	pub(crate) fn key(&self) -> &BlobKey { &self.key }

	/// Where a peer should come back to for our copies. The record's own
	/// spelling of this box's addresses, so a claim names us the way every
	/// other node already knows us.
	fn my_addrs(&self) -> Vec<String> {
		let (Some(doc), Some(me)) = (self.doc(), self.fed.me()) else {
			return vec![];
		};
		doc
			.node(&me)
			.map(|entry| entry.at.clone())
			.unwrap_or_default()
	}
}

/// A refusal with its reason in the body. Every one of these is read by a
/// human staring at a heal that isn't healing.
fn refuse(status: StatusCode, why: &str) -> Response {
	(status, format!("{why}\n")).into_response()
}

// ── the endpoints ──────────────────────────────────────────────────────

/// The two endpoints that are pure node-plane RPCs.
///
/// `GET <BLOB>{address}` is deliberately **not** here: it is the one blob
/// route whose answer the record decides (this box's copy, or a 307
/// to a member-tier holder), so it belongs in the front door's decision
/// table beside every other doc-decided route rather than in a handler that
/// would have to reimplement it. See [`crate::web::route`].
pub fn routes(plane: Option<Arc<Plane>>) -> Router {
	let Some(plane) = plane else {
		return Router::new();
	};
	let holds = plane.clone();
	Router::new()
		.route(
			&format!("{}{{address}}", crate::web::routing::HOLDS),
			get(move |Path(address): Path<String>, headers: HeaderMap| {
				let plane = holds.clone();
				async move { holds_endpoint(&plane, &address, &headers) }
			}),
		)
		.route(
			crate::web::routing::CLAIM,
			post(move |headers: HeaderMap, Json(claim): Json<Claim>| {
				let plane = plane.clone();
				async move { claim_endpoint(plane, claim, headers).await }
			}),
		)
}

/// `GET <HOLDS>{address}` — the census. 200 or 404, and no bytes either way.
fn holds_endpoint(plane: &Plane, address: &str, headers: &HeaderMap) -> Response {
	let path = format!("{}{address}", crate::web::routing::HOLDS);
	if let Err(response) = plane.caller(&Method::GET, &path, headers) {
		return response;
	}
	let Ok(address) = address.parse::<Address>() else {
		return refuse(StatusCode::BAD_REQUEST, "Not a blob address");
	};
	if plane.has(&address) {
		StatusCode::OK.into_response()
	} else {
		StatusCode::NOT_FOUND.into_response()
	}
}

/// `GET <BLOB>{address}` — the bytes, to an enrolled peer.
///
/// Read whole rather than streamed. A blob is a chunk-sized ciphertext
/// ([`BLOB_MAX_BYTES`] is the ceiling and a release artifact is the only
/// thing that approaches it), and [`pool::store::Store::get`] re-hashes what
/// it read before handing it back — a corrupt blob is an error at the door
/// rather than something a peer discovers halfway through a stream and has
/// to unwind.
pub async fn serve_blob(
	plane: &Plane,
	address: &Address,
	method: &Method,
	headers: &HeaderMap,
) -> Response {
	let path = format!("{}{address}", crate::web::routing::BLOB);
	let (name, _) = match plane.caller(method, &path, headers) {
		Ok(v) => v,
		Err(response) => return response,
	};
	let bytes = match plane.pool.store().get(address) {
		Ok(v) => v,
		Err(PoolError::NotFound(_)) => return StatusCode::NOT_FOUND.into_response(),
		Err(err) => {
			// Corrupt, unreadable: a 500 and the address, because this one is
			// this box's problem and the scrub will want to know.
			warn!("[blob] {address} is here but unreadable: {err}");
			return refuse(StatusCode::INTERNAL_SERVER_ERROR, &err.to_string());
		},
	};
	debug!("[blob] {name} pulled {address} ({} bytes).", bytes.len());
	let headers = [
		(header::CONTENT_TYPE, "application/octet-stream".to_owned()),
		(header::CONTENT_LENGTH, bytes.len().to_string()),
	];
	// A HEAD asks the same question and must not carry the answer's body;
	// the length header is the part it wanted.
	if method == Method::HEAD {
		return (headers, Body::empty()).into_response();
	}
	(headers, bytes).into_response()
}

/// `POST <CLAIM>` — "you hold this now". The receiving node pulls.
async fn claim_endpoint(plane: Arc<Plane>, claim: Claim, headers: HeaderMap) -> Response {
	let (name, _) = match plane.caller(&Method::POST, crate::web::routing::CLAIM, &headers)
	{
		Ok(v) => v,
		Err(response) => return response,
	};
	let Ok(address) = claim.address.parse::<Address>() else {
		return refuse(StatusCode::BAD_REQUEST, "Not a blob address");
	};
	if plane.has(&address) {
		// The commonest answer once a federation has settled, and the reason
		// `place` is idempotent: a re-claim costs one stat call.
		return Json(Claimed {
			address: claim.address,
			already: true,
			bytes: plane.pool.store().size_of(&address).unwrap_or(0),
		})
		.into_response();
	}

	// A claim the doc's rendezvous doesn't place here is legitimate — a pin
	// is an extra copy on purpose — but it is also how a disk fills, so it
	// is honoured *and* said out loud with the peer's name on it.
	if let Some(doc) = plane.doc() {
		let mine = plane.fed.me();
		let placed = doc
			.holders_of(&address, &claim.dataset)
			.iter()
			.any(|(holder, _)| Some(*holder) == mine.as_deref());
		if !placed {
			info!(
				"[blob] {name} claims {address} for '{}', which this box isn't a \
				 rendezvous holder of. Honouring it as a pin.",
				claim.dataset
			);
		}
	}

	match pull(&plane, &address, &claim.from).await {
		Ok(bytes) => Json(Claimed {
			address: claim.address,
			already: false,
			bytes,
		})
		.into_response(),
		Err(why) => {
			warn!("[blob] Couldn't honour {name}'s claim on {address}: {why}");
			refuse(StatusCode::BAD_GATEWAY, &why)
		},
	}
}

/// Fetches `address` from the first source that answers with bytes that
/// hash to it, and stores it.
///
/// The address check is not a nicety here, it is the trust model: a source
/// named in a claim is whoever the claimant said it was, and the only
/// reason it is safe to fetch from them is that
/// [`pool::store::Store::put`] re-derives the address and a mismatch never
/// reaches the disk.
async fn pull(plane: &Plane, address: &Address, from: &[String]) -> Result<u64, String> {
	if from.is_empty() {
		return Err("the claim named nowhere to pull from".into());
	}
	if !plane.claims.charge(BLOB_MAX_BYTES as u64) {
		return Err(format!(
			"this box's claim budget is spent (TALEBOX_CLAIM_MAX_BYTES / \
			 _MAX_BLOBS); {address} was not pulled"
		));
	}
	let outcome = pull_charged(plane, address, from).await;
	match &outcome {
		// Kept: one blob, its real size. The rest of the reservation goes back.
		Ok(size) => plane.claims.refund(0, BLOB_MAX_BYTES as u64 - size),
		// Nothing landed, so nothing is owed.
		Err(_) => plane.claims.refund(1, BLOB_MAX_BYTES as u64),
	}
	outcome
}

async fn pull_charged(
	plane: &Plane,
	address: &Address,
	from: &[String],
) -> Result<u64, String> {
	let path = format!("{}{address}", crate::web::routing::BLOB);
	let mut why = vec![];
	for source in from {
		let source = source.trim_end_matches('/');
		let auth = plane.key.authorize("GET", &path, pool::now_secs()).header();
		match Http::fetch(source, "GET", &path, Some(auth), Vec::new()).await {
			Ok((StatusCode::OK, bytes)) => {
				let got = Address::of(&bytes);
				if got != *address {
					// The one thing a source cannot lie about. Try the next.
					why.push(format!("{source} answered with {got}, not {address}"));
					continue;
				}
				let size = bytes.len() as u64;
				plane
					.pool
					.store()
					.put(&bytes)
					.map_err(|err| format!("{source} sent it but the disk didn't: {err}"))?;
				info!("[blob] Pulled {address} from {source} ({size} bytes).");
				return Ok(size);
			},
			Ok((status, _)) => why.push(format!("{source} answered {status}")),
			Err(err) => why.push(format!("{source}: {err}")),
		}
	}
	Err(why.join("; "))
}

// ── the placer ─────────────────────────────────────────────────────────

/// **The wire's seam, cashed in.** [`pool::Placer`] over HTTP.
///
/// `place` posts a claim and lets the holder pull; `holds` asks the census
/// endpoint. Neither ever carries a blob toward a node that didn't ask for
/// it, which is the property [`pool::Placer`]'s own docs spend a paragraph
/// on.
impl Placer for Plane {
	fn place(&self, address: &Address, node: &Node) -> PoolResult<bool> {
		let Some(addrs) = self.addrs_of(node) else {
			return Ok(false);
		};
		let claim = Claim {
			address: address.to_string(),
			dataset: String::new(),
			from: self.my_addrs(),
		};
		if claim.from.is_empty() {
			// A NAT'd box lists no address, so there is nowhere for a holder to
			// pull *from*. Reporting `false` keeps the shortfall honest instead
			// of sending a claim that can only fail.
			debug!(
				"[blob] This box has no address in the doc, so a claim on {address} \
				 would name nowhere to pull from. Reporting short."
			);
			return Ok(false);
		}
		let body = serde_json::to_vec(&claim)
			.map_err(|err| PoolError::Format(format!("claim: {err}")))?;
		Ok(
			self.ask(&addrs, "POST", crate::web::routing::CLAIM, body, |status| {
				status == StatusCode::OK
			}),
		)
	}

	fn holds(&self, address: &Address, node: &Node) -> PoolResult<bool> {
		let Some(addrs) = self.addrs_of(node) else {
			return Ok(false);
		};
		let path = format!("{}{address}", crate::web::routing::HOLDS);
		Ok(self.ask(&addrs, "GET", &path, Vec::new(), |status| {
			status == StatusCode::OK
		}))
	}
}

impl Plane {
	/// Where the doc says this placement candidate lives. `None` — no entry,
	/// or an entry with no address — is a node that cannot be asked, which
	/// the [`Placer`] reports as "doesn't hold it" rather than as an error:
	/// an unreachable holder is a shortfall, and a shortfall is amber, not a
	/// failed seal.
	fn addrs_of(&self, node: &Node) -> Option<Vec<String>> {
		let doc = self.doc()?;
		let (_, entry) = doc.node_by_key(&node.key)?;
		(!entry.at.is_empty()).then(|| entry.at.clone())
	}

	/// One request against the first of a node's addresses that answers.
	///
	/// Swallows transport failures into `false` on purpose: every caller is
	/// a durability question ("does it hold this?", "does it now?"), and the
	/// honest answer when a peer is unreachable is *no*. An `Err` here would
	/// turn a sleeping cousin's box into a failed snapshot.
	fn ask(
		&self,
		addrs: &[String],
		method: &str,
		path: &str,
		body: Vec<u8>,
		ok: impl Fn(StatusCode) -> bool,
	) -> bool {
		for addr in addrs {
			let addr = addr.trim_end_matches('/');
			let auth = self.key.authorize(method, path, pool::now_secs()).header();
			let body = body.clone();
			let answer = Http::block_on(Http::fetch(addr, method, path, Some(auth), body));
			match answer {
				Ok(Ok((status, _))) => {
					if ok(status) {
						return true;
					}
					debug!("[blob] {addr} answered {status} to {method} {path}");
				},
				Ok(Err(err)) => debug!("[blob] {addr}: {err}"),
				Err(err) => {
					warn!("[blob] Couldn't reach {addr} for {method} {path}: {err}");
					return false;
				},
			}
		}
		false
	}
}

// ── the transport ──────────────────────────────────────────────────────

/// One HTTP exchange, and the bridge from [`Placer`]'s synchronous world
/// into it.
pub struct Http;

impl Http {
	/// **The sync-over-async bridge, and why it is this one.**
	///
	/// [`pool::Placer`]'s methods are synchronous (`fn place(&self, …) ->
	/// PoolResult<bool>`), and they are called from inside
	/// [`pool::Pool::ensure_durable`] and [`pool::Pool::heal`] — which the
	/// services call from their own async tasks, on the multi-thread runtime
	/// `main.rs` builds. Three ways to cross that, two of which break the
	/// node:
	///
	/// - `Handle::current().block_on(fut)` alone **panics**: tokio refuses to
	///   block a worker thread that is inside a runtime, because the future
	///   being awaited may need that very worker to make progress.
	/// - Building a nested runtime works, but every claim would spin up and
	///   tear down a reactor, and a `heal` pass makes one call per blob per
	///   peer.
	/// - [`tokio::task::block_in_place`] tells the multi-thread scheduler
	///   that this worker is about to block, so it hands the worker's other
	///   tasks to a sibling first. That is exactly the situation here, and it
	///   is what this uses.
	///
	/// `block_in_place` itself panics on a **current-thread** runtime (there
	/// is no sibling to hand the work to), which is not a hypothetical: the
	/// `doc push` CLI builds one deliberately (`crate::doc::deliver`, and it
	/// says why), and a `#[tokio::test]` is one by default. So the flavour is
	/// checked, and a current-thread runtime gets its own thread with its own
	/// reactor rather than a panic. Off a runtime entirely — a plain
	/// `talebox` subcommand — a short-lived current-thread runtime is built
	/// here and dropped, the same shape `crate::doc::deliver` uses.
	///
	/// The outer `PoolResult` is "couldn't get a runtime to ask with", which
	/// is a different fact from "asked, and the peer said no".
	pub fn block_on<F>(future: F) -> PoolResult<F::Output>
	where
		F: std::future::Future + Send,
		F::Output: Send,
	{
		use tokio::runtime::{Handle, RuntimeFlavor};
		match Handle::try_current() {
			Ok(handle) if handle.runtime_flavor() == RuntimeFlavor::MultiThread => {
				Ok(tokio::task::block_in_place(|| handle.block_on(future)))
			},
			// A current-thread runtime: blocking it would deadlock and
			// `block_in_place` would panic, so the work goes to a thread that
			// owns nothing. Scoped, so `future` may borrow.
			Ok(_) => std::thread::scope(|scope| {
				scope
					.spawn(|| Self::own_runtime(future))
					.join()
					.map_err(|_| PoolError::Io("the blob plane's thread panicked".into()))?
			}),
			Err(_) => Self::own_runtime(future),
		}
	}

	fn own_runtime<F: std::future::Future>(future: F) -> PoolResult<F::Output> {
		tokio::runtime::Builder::new_current_thread()
			.enable_all()
			.build()
			.map(|runtime| runtime.block_on(future))
			.map_err(|err| PoolError::Io(format!("no runtime to reach a peer with: {err}")))
	}

	/// `<base><path>`, with the body read whole and capped at
	/// [`BLOB_MAX_BYTES`].
	///
	/// Its own connection per request rather than a pooled client: the
	/// hyper-util pool this crate already builds is HTTP-only
	/// (`crate::web`'s loopback proxy), and a peer may well sit behind
	/// `https://`. One connection per blob is noise beside the blob.
	pub async fn fetch(
		base: &str,
		method: &str,
		path: &str,
		auth: Option<String>,
		body: Vec<u8>,
	) -> Result<(StatusCode, Vec<u8>), String> {
		time::timeout(
			Duration::from_secs(EXCHANGE_SECS),
			Self::exchange(base, method, path, auth, body),
		)
		.await
		.map_err(|_| format!("didn't finish within {EXCHANGE_SECS}s"))?
	}

	async fn exchange(
		base: &str,
		method: &str,
		path: &str,
		auth: Option<String>,
		body: Vec<u8>,
	) -> Result<(StatusCode, Vec<u8>), String> {
		let (tls, host, port) = address(base)?;
		let tcp = time::timeout(
			Duration::from_secs(CONNECT_SECS),
			TcpStream::connect((host.as_str(), port)),
		)
		.await
		.map_err(|_| format!("didn't answer within {CONNECT_SECS}s"))?
		.map_err(|err| err.to_string())?;
		tcp.set_nodelay(true).ok();

		let io: Box<dyn Io> = if tls {
			let name = ServerName::try_from(host.clone())
				.map_err(|_| format!("'{host}' is not a valid server name"))?;
			Box::new(
				TlsConnector::from(tls_config())
					.connect(name, tcp)
					.await
					.map_err(|err| format!("TLS to {host}: {err}"))?,
			)
		} else {
			Box::new(tcp)
		};

		let (mut sender, connection) =
			hyper::client::conn::http1::handshake(hyper_util::rt::TokioIo::new(io))
				.await
				.map_err(|err| err.to_string())?;
		// The connection task drives the socket while `send_request` awaits
		// the response; it ends when the sender is dropped.
		tokio::spawn(async move {
			connection.await.ok();
		});

		let mut request = hyper::Request::builder()
			.method(method)
			.uri(path)
			.header(header::HOST, format!("{host}:{port}"))
			.header(header::CONTENT_LENGTH, body.len());
		if !body.is_empty() {
			request = request.header(header::CONTENT_TYPE, "application/json");
		}
		if let Some(auth) = auth {
			request = request.header(header::AUTHORIZATION, auth);
		}
		let request = request
			.body(Body::from(body))
			.map_err(|err| err.to_string())?;
		let response = sender
			.send_request(request)
			.await
			.map_err(|err| err.to_string())?;
		let status = response.status();
		let bytes = axum::body::to_bytes(Body::new(response.into_body()), BLOB_MAX_BYTES)
			.await
			.map_err(|err| format!("reading the answer: {err}"))?;
		Ok((status, bytes.to_vec()))
	}
}

/// Either leg, so the exchange above doesn't care which one it got.
trait Io: tokio::io::AsyncRead + tokio::io::AsyncWrite + Send + Unpin + 'static {}
impl<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Send + Unpin + 'static> Io for T {}

/// WebPKI roots, for a peer behind a public certificate.
///
/// **Not** what authenticates the peer — [`common::blob`] is, against the
/// doc. TLS here buys confidentiality on a hop that may cross the open
/// internet, and the thing worth hiding on it is the `Authorization`
/// header: the body is ciphertext that names itself.
fn tls_config() -> Arc<ClientConfig> {
	static CONFIG: OnceLock<Arc<ClientConfig>> = OnceLock::new();
	CONFIG
		.get_or_init(|| {
			let roots = RootCertStore {
				roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
			};
			Arc::new(
				ClientConfig::builder()
					.with_root_certificates(roots)
					.with_no_client_auth(),
			)
		})
		.clone()
}

#[cfg(test)]
mod tests;
