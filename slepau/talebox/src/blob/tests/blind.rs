//! The blob plane's **blind cells** — authored under AGENTS.md's blind rule.
//!
//! Everything in this file asserts what the *contract* says should happen
//! (docs/talebox_federation.md's M2/M3 rows and workstreams,
//! docs/promises.toml, docs/offline.md), written by an author who has not
//! read the implementation. A red cell here is a finding — either the code
//! broke a promise or a doc lied — and is never "fixed" by weakening the
//! assertion.

use pool::Placer;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::*;

// ── blind-author toolkit ───────────────────────────────────────────────
//
// Everything below is built from the visible harness (`tiered`/`pair`/
// `Box_`, lines 1–200) and the public surfaces the brief names. No
// implementation body was read to write it.

/// A hand-rolled HTTP/1.1 round trip against a live front door. Raw TCP so
/// nothing follows a redirect, adds an auth header, or hides a status — the
/// adversarial cells need to see exactly what the blob rows answer a
/// browser. `Connection: close` so `read_to_end` returns on the response.
async fn http(
	addr: &str,
	method: &str,
	path: &str,
	headers: &[(&str, &str)],
	body: &str,
) -> (u16, Vec<(String, String)>, String) {
	let hostport = addr.strip_prefix("http://").unwrap().to_owned();
	let req = {
		let mut r =
			format!("{method} {path} HTTP/1.1\r\nHost: {hostport}\r\nConnection: close\r\n");
		for (k, v) in headers {
			r.push_str(&format!("{k}: {v}\r\n"));
		}
		r.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
		r
	};
	let fut = async move {
		let mut s = tokio::net::TcpStream::connect(&hostport).await.unwrap();
		s.write_all(req.as_bytes()).await.unwrap();
		let mut buf = Vec::new();
		s.read_to_end(&mut buf).await.unwrap();
		buf
	};
	let buf = tokio::time::timeout(std::time::Duration::from_secs(5), fut)
		.await
		.expect("the front door did not answer in 5s");
	let text = String::from_utf8_lossy(&buf).into_owned();
	let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
	let mut lines = head.lines();
	let status = lines
		.next()
		.and_then(|l| l.split_whitespace().nth(1))
		.and_then(|s| s.parse().ok())
		.unwrap_or(0);
	let headers = lines
		.filter_map(|l| {
			l.split_once(": ")
				.map(|(k, v)| (k.to_lowercase(), v.to_string()))
		})
		.collect();
	(status, headers, body.to_string())
}

fn location(headers: &[(String, String)]) -> Option<String> {
	headers
		.iter()
		.find(|(k, _)| k == "location")
		.map(|(_, v)| v.clone())
}

/// Finds the on-disk blob file for `hex` anywhere under `dir`, whatever the
/// fan-out — so a tampered-source cell doesn't have to hard-code the store's
/// directory scheme (docs/talebox_recovery.md names it `blobs/<aa>/<bb>/…`).
fn find_blob(dir: &std::path::Path, hex: &str) -> Option<PathBuf> {
	for e in fs::read_dir(dir).ok()? {
		let p = e.ok()?.path();
		if p.is_dir() {
			if let Some(f) = find_blob(&p, hex) {
				return Some(f);
			}
		} else if p.file_name().and_then(|n| n.to_str()) == Some(hex) {
			return Some(p);
		}
	}
	None
}

/// `tiered`, but with the policy's copy count as a knob and the built `Doc`
/// handed back — some cells need `copies:1` (so a blob's sole holder can be
/// the blind box) and the doc itself (to pick such an address). Same shape
/// as the visible harness, nothing more.
async fn boxes(
	test: &str,
	north_cap: &str,
	south_cap: &str,
	copies: usize,
) -> (Box_, Box_, Doc) {
	let (north, north_listener, north_fed) = Box_::open(test, 1, "north").await;
	let (south, south_listener, south_fed) = Box_::open(test, 2, "south").await;

	let mut doc = Doc::bootstrap(&north.name, north.pk, "north");
	doc.nodes.insert(north.name.clone(), north.entry(north_cap));
	doc.nodes.insert(south.name.clone(), south.entry(south_cap));
	doc.policy.default = Policy {
		copies,
		spread: Spread::Households,
		keep: doc.policy.default.keep,
	};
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
	(north, south, doc)
}

fn ghost() -> Address { "0".repeat(64).parse().unwrap() }

// ── the cells ──────────────────────────────────────────────────────────

/// M2, verbatim: "a blob sealed at north appears at south, with no human."
/// (talebox_federation.md M2 row.) A claim really does make the receiving
/// node fetch the bytes and end up holding them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_blob_sealed_at_north_appears_at_south() {
	let (north, south) = pair("blind_appears").await;
	let addr = north.pool.put_sealed(&dbish(64, 1)).unwrap();
	let placed = north.plane.place(&addr, &south.as_node()).unwrap();
	assert!(placed, "place() reported the copy was not made");
	assert!(
		south.pool.store().has(&addr),
		"M2: a blob sealed at north did not appear at south"
	);
	assert!(
		north.plane.holds(&addr, &south.as_node()).unwrap(),
		"the census disagrees with south's own store"
	);
}

/// Promise 4 / workstream C.4: a blind holder "holds and verifies
/// ciphertext" — it may still be claimed into, it just serves no plaintext.
/// (promises.toml n=4: "a keyless holder verifies everything and reads
/// nothing"; the named test `a_blind_holder_may_still_be_claimed_into`.)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_blind_holder_may_still_be_claimed_into() {
	let (north, south) = tiered("blind_claimed_into", CAP_BLIND).await;
	let addr = north.pool.put_sealed(&dbish(64, 2)).unwrap();
	let placed = north.plane.place(&addr, &south.as_node()).unwrap();
	assert!(
		placed,
		"promise 4: a blind holder may still be claimed into — place() said no"
	);
	assert!(
		south.pool.store().has(&addr),
		"the blind holder did not end up holding the ciphertext it was claimed into"
	);
}

/// Workstream C.2 + `ensure_durable`'s contract: a claim the source cannot
/// satisfy is a *shortfall*, never a faked holder. "the shortfall says so
/// rather than the pool inventing a holder" (pool `place` doc-comment, and
/// the doc's "everything self-verifies by address on arrival").
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_claim_the_source_cannot_satisfy_does_not_fake_a_holder() {
	let (north, south) = pair("blind_ghost_claim").await;
	let addr = ghost(); // north holds nothing at this address
	let r = north.plane.place(&addr, &south.as_node());
	assert!(
		matches!(r, Ok(false)),
		"C.2: a claim the source can't satisfy must be Ok(false) shortfall, got {r:?}"
	);
	assert!(
		!south.pool.store().has(&addr),
		"south stored a blob for an address no source ever served"
	);
}

/// M2: "the holder pulls the bytes itself and re-derives the address before
/// writing them, so a blind holder verifies every byte." (M2 row;
/// workstream C.2.) When the source lies — serves bytes that don't hash to
/// the address — the receiver must refuse them, never store the mismatch.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn tampered_bytes_never_land_at_a_holder() {
	let (north, south) = pair("blind_tamper").await;
	let addr = north.pool.put_sealed(&dbish(80, 3)).unwrap();
	let hex = addr.to_hex();
	// Corrupt the source's own copy: it now serves bytes that don't hash to
	// the address it is serving them under.
	let path = find_blob(&north._dir.0.join("pool/blobs"), &hex)
		.expect("could not locate the sealed blob on north's disk");
	fs::write(&path, b"these are not the sealed bytes").unwrap();

	let placed = north.plane.place(&addr, &south.as_node());
	assert!(
		!south.pool.store().has(&addr),
		"M2: the holder must re-derive before writing — south stored bytes that do \
		 not hash to the claimed address (place={placed:?})"
	);
}

/// The census answers honestly for a blob nobody holds. `/pool/holds` is
/// "200 or 404, and nothing else" (config/routes.toml) — asking whether a
/// peer holds a ghost address must come back false, not a mistaken copy.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_census_says_no_one_holds_a_ghost() {
	let (north, south) = pair("blind_census_ghost").await;
	assert!(
		!north.plane.holds(&ghost(), &south.as_node()).unwrap(),
		"the census claimed south holds a blob that was never sealed"
	);
}

/// The census is node-key authenticated. "Node-key authenticated
/// (`common::blob`) — the doc is the CA here too" (config/routes.toml, the
/// blob plane). An unauthenticated caller must be refused, not answered.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_census_refuses_an_unauthenticated_caller() {
	let (north, _south) = pair("blind_holds_noauth").await;
	let addr = north.pool.put_sealed(&dbish(20, 4)).unwrap();
	let (status, _h, _b) = http(
		&north.addr,
		"GET",
		&format!("/pool/holds/{}", addr.to_hex()),
		&[],
		"",
	)
	.await;
	assert!(
		matches!(status, 401 | 403),
		"routes.toml: /pool/holds is node-key authenticated — an unauthenticated \
		 census got {status}"
	);
}

/// Same endpoint, a forged `Authorization: Node …`. A garbage node header
/// must be rejected exactly like none at all — the doc is the CA, and a key
/// it never named proves nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_census_refuses_a_forged_node_authorization() {
	let (north, _south) = pair("blind_holds_forged").await;
	let addr = north.pool.put_sealed(&dbish(20, 5)).unwrap();
	let (status, _h, _b) = http(
		&north.addr,
		"GET",
		&format!("/pool/holds/{}", addr.to_hex()),
		&[("authorization", "Node deadbeefdeadbeefdeadbeefdeadbeef")],
		"",
	)
	.await;
	assert!(
		matches!(status, 401 | 403),
		"a forged node authorization was accepted by /pool/holds: {status}"
	);
}

/// The claim endpoint is node-key authenticated too — becoming a holder is
/// a peer action, never a browser's. "a claim goes over HTTP" only for an
/// authenticated peer (M2 row; config/routes.toml `claim`).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_claim_endpoint_refuses_an_unauthenticated_caller() {
	let (north, _south) = pair("blind_claim_noauth").await;
	let (status, _h, _b) = http(
		&north.addr,
		"POST",
		"/pool/claim",
		&[("content-type", "application/json")],
		"{}",
	)
	.await;
	assert!(
		matches!(status, 401 | 403),
		"/pool/claim answered an unauthenticated caller with {status}"
	);
}

/// M3, pinned: "a 307 never lands on a blind holder." With `copies:1`, an
/// address whose sole rendezvous holder is the blind box has *no* member to
/// serve it — so the box asked for it must refuse (404), never redirect a
/// client onto the blind holder. (talebox_federation.md M3 row; workstream
/// D.3; the risks section's "blind-holder blob serving discipline".)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_307_never_lands_on_a_blind_holder() {
	let (north, south, doc) = boxes("blind_307", CAP_MEMBER, CAP_BLIND, 1).await;
	// Find an address rendezvous-owned solely by the blind south, and seal it
	// there (north never holds it).
	let mut chosen = None;
	for seed in 1..96u64 {
		let addr = south.pool.put_sealed(&dbish(24, seed)).unwrap();
		let holders = doc.holders_of(&addr, "chunk");
		if holders.len() == 1 && holders[0].1.node_pk == south.pk {
			chosen = Some(addr);
			break;
		}
		south.pool.store().delete(&addr).ok();
	}
	let addr = chosen.expect("no blind-only address found in 95 tries");
	assert!(
		!north.pool.store().has(&addr),
		"precondition: north must not hold it"
	);

	let (status, headers, _b) = http(
		&north.addr,
		"GET",
		&format!("/pool/blob/{}", addr.to_hex()),
		&[],
		"",
	)
	.await;
	let loc = location(&headers);
	if status == 307 {
		let l = loc.clone().unwrap_or_default();
		assert!(
			!l.contains(&south.addr),
			"M3: a 307 landed on the blind holder south ({l})"
		);
	}
	// Strictest reading: with no member holder, the honest answer is 404.
	assert!(
		status != 307,
		"M3: a blob whose only holder is blind must not 307 at all (got 307 -> {loc:?})"
	);
}

/// The positive control for the redirect machinery, so the blind-negative
/// cell above can't pass on a "404 for everything" implementation: with two
/// members and `copies:1`, a client asking a box that does not hold a blob
/// is 307'd to the member that does. "a box that does *not* hold it answers
/// 307 to a member-tier holder" (config/routes.toml; M3 row).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_facing_blob_get_redirects_to_a_member_holder() {
	let (north, south, doc) = boxes("blind_redirect", CAP_MEMBER, CAP_MEMBER, 1).await;
	// An address rendezvous-owned by north, sealed there; south does not hold it.
	let mut chosen = None;
	for seed in 1..96u64 {
		let addr = north.pool.put_sealed(&dbish(24, seed)).unwrap();
		let holders = doc.holders_of(&addr, "chunk");
		if holders.len() == 1 && holders[0].1.node_pk == north.pk {
			chosen = Some(addr);
			break;
		}
		north.pool.store().delete(&addr).ok();
	}
	let addr = chosen.expect("no north-owned address found in 95 tries");
	assert!(
		!south.pool.store().has(&addr),
		"precondition: south must not hold it"
	);

	let (status, headers, _b) = http(
		&south.addr,
		"GET",
		&format!("/pool/blob/{}", addr.to_hex()),
		&[],
		"",
	)
	.await;
	let loc = location(&headers);
	assert_eq!(
		status, 307,
		"M3: a client asking a non-holder for a blob should be 307'd to a member \
		 holder, got {status} (loc={loc:?})"
	);
	assert!(
		loc.as_deref().unwrap_or_default().contains(&north.addr),
		"the 307 should point at north, the member that holds it (loc={loc:?})"
	);
}

/// A blind box "serves nothing plaintext" (workstream C.4; M3 row). Even
/// holding the ciphertext, a client-facing blob GET to a blind box must not
/// answer with the bytes — it redirects to a member or refuses.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_blind_box_serves_no_bytes_to_a_client() {
	let (north, south) = tiered("blind_no_serve", CAP_BLIND).await;
	let addr = north.pool.put_sealed(&dbish(60, 6)).unwrap();
	assert!(
		north.plane.place(&addr, &south.as_node()).unwrap(),
		"precondition: the blind box should hold the ciphertext"
	);
	assert!(
		south.pool.store().has(&addr),
		"precondition: south holds it"
	);

	let (status, headers, body) = http(
		&south.addr,
		"GET",
		&format!("/pool/blob/{}", addr.to_hex()),
		&[],
		"",
	)
	.await;
	assert!(
		status != 200,
		"C.4: a blind box serves nothing — south answered a client blob GET with 200 \
		 ({} body bytes, loc={:?})",
		body.len(),
		location(&headers)
	);
}

/// Workstream D.3: "durability placement counts every holder; serving
/// placement counts keys." A blind holder is in `holders_of` (it holds a
/// copy for K) but never in the serving set (the 307 subset) — and a doc
/// that demotes a member to blind takes it out of serving while keeping it
/// for durability.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn demotion_to_blind_leaves_serving_but_not_durability() {
	let (north, _nl, _nf) = Box_::open("blind_demote", 1, "north").await;
	let (south, _sl, _sf) = Box_::open("blind_demote", 2, "south").await;
	let doc_for = |south_cap: &str| {
		let mut doc = Doc::bootstrap(&north.name, north.pk, "north");
		doc
			.nodes
			.insert(north.name.clone(), north.entry(CAP_MEMBER));
		doc.nodes.insert(south.name.clone(), south.entry(south_cap));
		doc.policy.default = Policy {
			copies: 2,
			spread: Spread::Households,
			keep: doc.policy.default.keep,
		};
		doc
	};
	let member_doc = doc_for(CAP_MEMBER);
	let blind_doc = doc_for(CAP_BLIND);
	let addr = north.pool.put_sealed(&dbish(24, 7)).unwrap();
	let serves = |doc: &Doc| {
		doc
			.serving_holders(&addr, "chunk")
			.iter()
			.any(|(_, e)| e.node_pk == south.pk)
	};
	let holds = |doc: &Doc| {
		doc
			.holders_of(&addr, "chunk")
			.iter()
			.any(|(_, e)| e.node_pk == south.pk)
	};

	assert!(
		serves(&member_doc),
		"a member south should be in the serving set"
	);
	assert!(
		!serves(&blind_doc),
		"D.3: serving counts keys — a blind holder must never be in the 307 set"
	);
	assert!(
		holds(&blind_doc),
		"D.3: durability counts every holder — a blind holder still holds for K"
	);
}

/// Workstream C.1: "mobile nodes are excluded: pins hold, never count —
/// otherwise the pool believes blobs are safe and then the Pi drives away."
/// A mobile node must not appear among the nodes counted toward K.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_mobile_node_is_never_counted_toward_k() {
	let (north, _nl, _nf) = Box_::open("blind_mobile", 1, "north").await;
	let (south, _sl, _sf) = Box_::open("blind_mobile", 2, "south").await;
	let mut doc = Doc::bootstrap(&north.name, north.pk, "north");
	doc
		.nodes
		.insert(north.name.clone(), north.entry(CAP_MEMBER));
	doc
		.nodes
		.insert(south.name.clone(), south.entry(CAP_MOBILE));
	doc.policy.default = Policy {
		copies: 2,
		spread: Spread::Households,
		keep: doc.policy.default.keep,
	};
	let counted: Vec<[u8; 32]> = doc.placement_nodes().iter().map(|n| n.key).collect();
	assert!(
		counted.contains(&north.pk),
		"north should be counted toward K"
	);
	assert!(
		!counted.contains(&south.pk),
		"C.1: a mobile node must never count toward K — south is in placement_nodes"
	);
}

/// Promise 3 / durable-ack: "a box that cannot reach K says so instead of
/// reporting green." With `copies:2 x households` and only one node
/// reachable, `ensure_durable` must report a shortfall (amber), not a clean
/// durability. (promises.toml n=3; talebox_federation.md workstream C.5.)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ensure_durable_reports_shortfall_when_it_cannot_reach_k() {
	let (north, _south) = pair("blind_shortfall").await;
	let addr = north.pool.put_sealed(&dbish(24, 8)).unwrap();
	let policy = Policy {
		copies: 2,
		spread: Spread::Households,
		keep: Policy::default().keep,
	};
	let nodes = vec![north.as_node()];
	let d = north.pool.ensure_durable(&addr, &policy, &nodes).unwrap();
	assert!(
		d.shortfall.is_some(),
		"promise 3: copies:2 across households with one node reachable reported no \
		 shortfall (copies={}, households={}, placed={:?})",
		d.copies,
		d.households,
		d.placed
	);
}
