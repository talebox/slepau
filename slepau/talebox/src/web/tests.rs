//! The door's table and the doc layer, decided with no socket in reach.
//!
//! [`super::route`] returns a value per request rather than a response,
//! so every row of the table — build-time and runtime alike — is an
//! equality assertion. Lifted out of `web.rs` when the module split, for
//! the same reason `fed/tests.rs` is its own file: the tests are longer
//! than the code they cover and they cover all three files.

use std::collections::BTreeSet;

use axum::http::Method;
use common::{
	federation::{BoxEntry, Doc},
	utils::MutexRecover,
};
use pool::Width;

use super::*;

/// The unfederated door: no doc, no name, nobody down. Every existing
/// test routes through this, which is the point — a federation of zero
/// must behave byte-for-byte like chapter 2.
fn get(path: &str) -> Route { route(path, None, &Method::GET, Placement::default()) }

fn file(path: &str) -> Option<String> {
	match get(path) {
		Route::File(v) => Some(v),
		_ => None,
	}
}

// ── the doc layer's fixtures ──────────────────────────────────────

fn entry(pk: u8, household: &str, addrs: &[&str]) -> BoxEntry {
	BoxEntry {
		key: [pk; 32],
		household: household.into(),
		share: 1,
		at: addrs.iter().map(|v| v.to_string()).collect(),
		root: false,
		blind: false,
		mobile: false,
		pin: vec![],
	}
}

/// Two nodes: this box (`north`, no address needed) and one peer with a
/// real one. Returns the doc and the two names.
fn federation() -> (Doc, String, String) {
	let (me, peer) = (Doc::node_name(&[1u8; 32]), Doc::node_name(&[2u8; 32]));
	let mut doc = Doc::bootstrap(&me, [1u8; 32], "north");
	doc.boxes.insert(
		peer.clone(),
		entry(2, "south", &["https://south.example:4000"]),
	);
	(doc, me, peer)
}

struct Fixture {
	doc: Doc,
	me: String,
	peer: String,
	down: BTreeSet<String>,
}

impl Fixture {
	fn new() -> Self {
		let (doc, me, peer) = federation();
		Self {
			doc,
			me,
			peer,
			down: BTreeSet::new(),
		}
	}
	fn placement(&self) -> Placement<'_> {
		Placement {
			doc: Some(&self.doc),
			me: Some(&self.me),
			down: Some(&self.down),
			..Default::default()
		}
	}
	fn get(&self, path: &str) -> Route { route(path, None, &Method::GET, self.placement()) }
	/// An id minted by the peer, so its first quint names the peer.
	fn theirs(&self, rest: &str) -> String { format!("{}-{rest}", self.peer) }
	/// …and one of ours.
	fn mine(&self, rest: &str) -> String { format!("{}-{rest}", self.me) }
}

#[test]
fn the_front_door_is_taleboxs_home() {
	assert_eq!(file("/").as_deref(), Some("talebox/home.html"));
	assert_eq!(
		file("/favicon.png").as_deref(),
		Some("talebox/favicon.png"),
		"root = dist/talebox"
	);
}

#[test]
fn web_is_the_whole_dist() {
	assert_eq!(
		file("/web/chunk/index.abc.js").as_deref(),
		Some("chunk/index.abc.js")
	);
	assert_eq!(
		file("/web/login/index.html").as_deref(),
		Some("login/index.html")
	);
}

#[test]
fn a_deep_spa_route_reloads_into_the_apps_index() {
	// The rule commit dc6784c depends on: `location ~ ^/app` serves the
	// shell, deep route and all
	for path in ["/app", "/app/chunk", "/app/chunk/babab-dabab"] {
		assert_eq!(file(path).as_deref(), Some("shell/shell.html"), "{path}");
	}
	// …and the old member doors bounce to the one member url (`app = true`)
	for (path, to) in [
		("/chunk/app", "/app/chunk"),
		("/chunk/app/babab-dabab", "/app/chunk/babab-dabab"),
		("/kurji/app/xyz", "/app/kurji/xyz"),
		("/auth/app", "/app/auth"),
	] {
		assert_eq!(
			get(path),
			Route::Redirect {
				permanent: false,
				to: to.into()
			},
			"{path}"
		);
	}
	// `/chunk/apple` is not the member door — it's chunk's api
	assert!(
		!matches!(get("/chunk/apple"), Route::Redirect { .. }),
		"/chunk/apple must not match the app bounce"
	);
}

#[test]
fn a_services_own_slash_is_its_home_page() {
	assert_eq!(file("/chunk/").as_deref(), Some("chunk/home.html"));
	assert_eq!(file("/auth/").as_deref(), Some("auth/home.html"));
	assert_eq!(file("/kurji/").as_deref(), Some("kurji/home.html"));
}

#[test]
fn the_bare_name_redirects_to_the_slash() {
	// The tarak bug: the front page links `/chunk`, and without this
	// rule it fell through to the door's root and 404'd
	assert_eq!(get("/chunk"), Route::Redirect {
		permanent: true,
		to: "/chunk/".into()
	});
	assert_eq!(get("/auth"), Route::Redirect {
		permanent: true,
		to: "/auth/".into()
	});
	// …but `/chunky` is nobody's
	assert_eq!(get("/chunky"), Route::File("talebox/chunky".into()));
}

#[test]
fn a_root_redirect_bounces_instead_of_serving_a_home() {
	// vreji has no home page — `/vreji/` is the app, not a landing
	for path in ["/vreji", "/vreji/"] {
		assert_eq!(
			get(path),
			Route::Redirect {
				permanent: false,
				to: "/vreji/app".into()
			},
			"{path}"
		);
	}
	// …and vreji's old member door bounces like every `app = true` slepau's
	assert_eq!(get("/vreji/app"), Route::Redirect {
		permanent: false,
		to: "/app/vreji".into()
	});
}

#[test]
fn every_service_page_from_the_routing_table_is_served() {
	// chunk/preview is a separate page in the table, not the SPA fallback
	assert_eq!(
		file("/chunk/preview").as_deref(),
		Some("chunk/preview.html")
	);
	assert_eq!(
		file("/chunk/preview/babab-dabab").as_deref(),
		Some("chunk/preview.html")
	);
}

#[test]
fn the_api_is_proxied_with_the_prefix_stripped() {
	assert_eq!(get("/chunk/chunks"), Route::Proxy {
		service: "chunk",
		path: "/chunks".into()
	});
	assert_eq!(get("/auth/user/babab-dabab/photo"), Route::Proxy {
		service: "auth",
		path: "/user/babab-dabab/photo".into()
	});
	assert_eq!(get("/vreji/logs"), Route::Proxy {
		service: "vreji",
		path: "/logs".into()
	});
	// The websocket rides the same rule: `/chunk/stream` → `/stream`
	assert_eq!(get("/chunk/stream"), Route::Proxy {
		service: "chunk",
		path: "/stream".into()
	});
	assert_eq!(get("/kurji/stream"), Route::Proxy {
		service: "kurji",
		path: "/stream".into()
	});
}

#[test]
fn the_guest_face_is_proxied_with_nothing_stripped() {
	assert_eq!(get("/page/babab-dabab"), Route::Proxy {
		service: "chunk",
		path: "/page/babab-dabab".into()
	});
}

#[test]
fn login_is_a_page_to_read_and_an_api_to_post() {
	assert_eq!(file("/login").as_deref(), Some("login/index.html"));
	assert_eq!(
		file("/login/?path=%2Fchunk").as_deref(),
		Some("login/index.html")
	);
	assert_eq!(
		route("/login", None, &Method::POST, Placement::default()),
		Route::Proxy {
			service: "auth",
			path: "/login".into()
		},
		"the POST half is auth's, path unchanged"
	);
}

#[test]
fn emojis_has_its_one_location() {
	assert_eq!(file("/emojis").as_deref(), Some("emojis/index.html"));
	assert_eq!(file("/emojis/").as_deref(), Some("emojis/index.html"));
}

#[test]
fn nothing_climbs_out_of_the_dist() {
	assert_eq!(get("/web/../../etc/passwd"), Route::NotFound);
	assert_eq!(get("/web/chunk/../login/index.html"), Route::NotFound);
	// Deeper than the door's root, and not a service's: a 404
	assert_eq!(get("/nobody/home"), Route::NotFound);
}

#[test]
fn content_types_are_the_ones_a_module_script_needs() {
	// Serving .js as text/plain is what a hand-rolled config gets
	// wrong, and browsers refuse the module (see scripts/app.nu)
	assert_eq!(
		content_type("chunk/index.js"),
		"text/javascript; charset=utf-8"
	);
	assert_eq!(content_type("chunk/index.html"), "text/html; charset=utf-8");
	assert_eq!(content_type("a.css"), "text/css; charset=utf-8");
}

// ── the runtime doc layer ───────────────────────────────────────

/// **A federation of zero is chapter 2, byte for byte.** Every test
/// above already proves it — they all route with an empty `Placement` —
/// and this says so out loud for the one case that looks federated.
#[test]
fn with_no_doc_an_id_that_looks_foreign_is_still_local() {
	let id = Doc::node_name(&[2u8; 32]);
	assert_eq!(get(&format!("/chunk/chunks/{id}-dabab")), Route::Proxy {
		service: "chunk",
		path: format!("/chunks/{id}-dabab")
	});
}

#[test]
fn a_foreign_prefix_goes_to_its_owner_with_a_307() {
	let f = Fixture::new();
	let id = f.theirs("dabab");
	// A page …
	assert_eq!(f.get(&format!("/chunk/app/{id}")), Route::Owner {
		node: f.peer.clone(),
		to: format!("https://south.example:4000/chunk/app/{id}")
	});
	// … and an api call. One rule, not two.
	assert_eq!(f.get(&format!("/chunk/chunks/{id}")), Route::Owner {
		node: f.peer.clone(),
		to: format!("https://south.example:4000/chunk/chunks/{id}")
	});
}

#[test]
fn the_first_id_in_the_path_decides_not_the_last() {
	// A chunk of theirs that references a photo of ours: the resource
	// being asked for is the chunk, so the chunk's owner answers.
	let f = Fixture::new();
	let (theirs, mine) = (f.theirs("dabab"), f.mine("kabab"));
	assert!(matches!(
		f.get(&format!("/chunk/chunks/{theirs}/kurji/{mine}")),
		Route::Owner { .. }
	));
	// …and the mirror image stays here.
	assert!(matches!(
		f.get(&format!("/chunk/chunks/{mine}/kurji/{theirs}")),
		Route::Proxy { .. }
	));
}

/// **An unknown prefix is local, never a refusal.** Chapter 2's ids have
/// no node prefix at all and still have to open; so does an id from a
/// node this box's doc hasn't heard of yet.
#[test]
fn an_unknown_prefix_is_local() {
	let f = Fixture::new();
	let stranger = Doc::node_name(&[9u8; 32]);
	for id in [
		format!("{stranger}-dabab"),
		"babab-dabab".into(),
		"dabab".into(),
	] {
		assert_eq!(
			f.get(&format!("/chunk/chunks/{id}")),
			Route::Proxy {
				service: "chunk",
				path: format!("/chunks/{id}")
			},
			"{id} is not somebody else's"
		);
	}
}

#[test]
fn our_own_prefix_never_leaves_the_box() {
	let f = Fixture::new();
	let id = f.mine("dabab");
	assert_eq!(f.get(&format!("/chunk/chunks/{id}")), Route::Proxy {
		service: "chunk",
		path: format!("/chunks/{id}")
	});
}

/// A hashed asset name must never be read as an id, whatever the doc
/// happens to be called — the dist is byte-identical on every node.
#[test]
fn the_dist_is_never_federated() {
	let f = Fixture::new();
	let id = f.theirs("dabab");
	assert_eq!(
		f.get(&format!("/web/chunk/{id}.js")),
		Route::File(format!("chunk/{id}.js"))
	);
}

// ── `/x/{id}` universal links ────────────────────────────────────

#[test]
fn a_universal_link_resolves_locally() {
	let f = Fixture::new();
	let id = f.mine("dabab");
	// Ours: nothing in the doc sends it away, so it is asked of the kinds
	// here (`resolve`) — the one decision `route` hands back unfinished.
	assert_eq!(f.get(&format!("/x/{id}")), Route::Resolve(id.clone()));
	// …and on a box with no federation at all, which is where most of
	// them will be pasted.
	assert_eq!(get("/x/babab-dabab"), Route::Resolve("babab-dabab".into()));
}

#[test]
fn a_universal_link_to_a_foreign_id_goes_to_its_owner() {
	let f = Fixture::new();
	let id = f.theirs("dabab");
	assert_eq!(f.get(&format!("/x/{id}")), Route::Owner {
		node: f.peer.clone(),
		to: format!("https://south.example:4000/x/{id}")
	});
}

/// **A 307 into a hole is worse than a replica.** The owner is down, so
/// the door serves what this box holds; the read is honest and a *write*
/// is still refused by `common::fenced` against the same doc, so this
/// can't be mistaken for authority moving.
#[test]
fn a_universal_link_falls_back_to_the_replica_while_the_owner_is_down() {
	let mut f = Fixture::new();
	let id = f.theirs("dabab");
	f.down.insert(f.peer.clone());
	assert_eq!(f.get(&format!("/x/{id}")), Route::Resolve(id.clone()));
	// The same fallback for an ordinary path, because it is the same rule.
	assert_eq!(f.get(&format!("/chunk/chunks/{id}")), Route::Proxy {
		service: "chunk",
		path: format!("/chunks/{id}")
	});
}

/// An owner the doc gives no address for cannot be redirected to — it is
/// the NAT'd household that dials out. Local, not a 502.
#[test]
fn an_owner_with_no_address_is_served_from_here() {
	let mut f = Fixture::new();
	f.doc.boxes.get_mut(&f.peer).unwrap().at.clear();
	let id = f.theirs("dabab");
	assert!(matches!(f.get(&format!("/x/{id}")), Route::Resolve(_)));
	// The same for an ordinary path: `foreign()` points at a box only when
	// the record can dial it.
	assert_eq!(f.get(&format!("/chunk/chunks/{id}")), Route::Proxy {
		service: "chunk",
		path: format!("/chunks/{id}")
	});
}

/// **A blind owner is not a door either.** It holds ciphertext and no key,
/// so a 307 to it is a caller stranded at a box whose every plaintext
/// answer is a refusal — the same no-road answer an address-less owner
/// gets. Its ids stay local.
#[test]
fn a_blind_owner_is_never_a_door() {
	let mut f = Fixture::new();
	let id = f.theirs("dabab");
	f.doc.boxes.get_mut(&f.peer).unwrap().blind = true;
	// An api call and a page: one rule, not two.
	assert_eq!(f.get(&format!("/chunk/chunks/{id}")), Route::Proxy {
		service: "chunk",
		path: format!("/chunks/{id}")
	});
	assert_eq!(f.get(&format!("/chunk/app/{id}")), Route::Redirect {
		permanent: false,
		to: format!("/app/chunk/{id}")
	});
	// …and the door is shut because of the tier, not a fixture that forgot
	// an address: clearing `blind` puts the 307 back.
	f.doc.boxes.get_mut(&f.peer).unwrap().blind = false;
	assert!(matches!(
		f.get(&format!("/chunk/chunks/{id}")),
		Route::Owner { .. }
	));
}

#[test]
fn a_universal_link_with_nothing_after_it_is_a_404() {
	assert_eq!(get("/x/"), Route::NotFound);
	assert_eq!(get("/x/../../etc/passwd"), Route::NotFound);
	// An id is one segment; deeper under the prefix is nobody's.
	assert_eq!(get("/x/babab-dabab/more"), Route::NotFound);
}

/// The wire is the node's, not a slepau's: it is an axum route on the
/// door itself, so the fallback table must never claim it.
#[test]
fn the_wire_is_not_in_the_fallback_table() {
	assert_eq!(routing::FED_STREAM, "/fed/stream");
	assert!(
		matches!(get(routing::FED_STREAM), Route::NotFound),
		"`/fed/stream` is answered by crate::fed's handler, above the \
		 fallback — if the table started routing it, the wire would be \
		 proxied to a slepau that has never heard of it"
	);
}

/// The rewrite target has to be a route the table actually carries, or a
/// local `/x/` is a 404 and the scheme is a lie on every box but the
/// owner's.
#[test]
fn the_universal_links_local_target_is_a_route_that_exists() {
	assert!(
		routing::PUBLIC
			.iter()
			.any(|(prefix, _)| *prefix == routing::X_LOCAL),
		"[front].x_local ({}) must be one of [front].public's prefixes",
		routing::X_LOCAL
	);
}

// ── which local kind holds a universal link ───────────────────────

/// A door whose slepau answer by script — `(service, status)` per kind,
/// the body naming who spoke, `400` for anyone unscripted (the shape
/// refusal a wrong-kinded id gets from `Path<ChunkId>`) — remembering
/// every knock: who was asked, and at what path.
async fn resolved(
	id: &str,
	script: &[(&str, StatusCode)],
) -> (Response, Vec<(&'static str, String)>) {
	let knocks = std::sync::Mutex::new(Vec::new());
	let answer = resolve(id, |service, path| {
		let knocks = &knocks;
		Box::pin(async move {
			knocks.mlock().push((service, path));
			let status = script
				.iter()
				.find(|(who, _)| *who == service)
				.map_or(StatusCode::BAD_REQUEST, |(_, status)| *status);
			(status, service.to_owned()).into_response()
		})
	})
	.await;
	(answer, knocks.into_inner().unwrap())
}

async fn body(answer: Response) -> String {
	let bytes = axum::body::to_bytes(answer.into_body(), usize::MAX)
		.await
		.unwrap();
	String::from_utf8(bytes.to_vec()).unwrap()
}

/// **The finding.** Every local `/x/` used to be rewritten to chunk's
/// `/page/`, so a media id — half of what the search overlay and
/// `Resolve.svelte` hand out — landed on chunk's "doesn't have access".
#[tokio::test]
async fn a_universal_link_to_a_media_id_lands_on_kurjis_face() {
	let id = "todis_binap_samip_kiput";
	let (answer, knocks) = resolved(id, &[
		("chunk", StatusCode::BAD_REQUEST),
		("kurji", StatusCode::OK),
	])
	.await;
	assert_eq!(answer.status(), StatusCode::OK);
	assert_eq!(body(answer).await, "kurji");
	// chunk first, at the guest face; then kurji at its own door, the
	// prefix stripped the way every `/kurji/` request arrives.
	assert_eq!(knocks, vec![
		("chunk", format!("/page/{id}")),
		("kurji", format!("/{id}")),
	]);
}

#[tokio::test]
async fn a_universal_link_to_a_chunk_id_still_lands_on_chunks_face() {
	let id = "babab_dabab";
	let (answer, knocks) = resolved(id, &[("chunk", StatusCode::OK)]).await;
	assert_eq!(answer.status(), StatusCode::OK);
	assert_eq!(body(answer).await, "chunk");
	// …and nobody else was bothered.
	assert_eq!(knocks, vec![("chunk", format!("/page/{id}"))]);
}

#[tokio::test]
async fn an_id_no_kind_recognises_is_an_honest_404() {
	let (answer, _) = resolved("babab", &[]).await;
	assert_eq!(answer.status(), StatusCode::NOT_FOUND);
	assert!(body(answer).await.contains("babab"));
}

/// A `404` from the kind that knows the id's shape is that kind's word,
/// not the door's: chunk's page has the login button, kurji's line says
/// to ask the owner for a link. The door's own sentence is only for an id
/// no kind recognises at all.
#[tokio::test]
async fn a_refusal_comes_in_the_words_of_the_kind_that_knows_the_id() {
	let (answer, _) = resolved("babab_dabab", &[("chunk", StatusCode::NOT_FOUND)]).await;
	assert_eq!(answer.status(), StatusCode::NOT_FOUND);
	assert_eq!(body(answer).await, "chunk");
	let (answer, _) = resolved("todis_binap_samip_kiput", &[(
		"kurji",
		StatusCode::NOT_FOUND,
	)])
	.await;
	assert_eq!(answer.status(), StatusCode::NOT_FOUND);
	assert_eq!(body(answer).await, "kurji");
}

/// **Couldn't ask is not nobody has it** (P2). A kind that answered 429
/// or 5xx — or that isn't running, which the proxy reports as 502 — never
/// got to say whether the id is its; reading that as a 404 would send a
/// human away from a page that exists.
#[tokio::test]
async fn a_kind_that_couldnt_be_asked_is_never_read_as_nobody() {
	for status in [
		StatusCode::BAD_GATEWAY,
		StatusCode::TOO_MANY_REQUESTS,
		StatusCode::INTERNAL_SERVER_ERROR,
	] {
		let (answer, _) = resolved("babab_dabab", &[("chunk", status)]).await;
		assert_eq!(
			answer.status(),
			status,
			"chunk said {status}; the door must not say 404"
		);
	}
	// …but a kind that *did* answer wins over one that couldn't.
	let (answer, _) = resolved("todis_binap_samip_kiput", &[
		("chunk", StatusCode::BAD_GATEWAY),
		("kurji", StatusCode::OK),
	])
	.await;
	assert_eq!(body(answer).await, "kurji");
}

/// Every kind's face has to be a route the table proxies to that very
/// service, or the door would knock where nobody lives and read the
/// silence as "not here".
#[test]
fn every_kinds_face_is_a_proxy_on_this_door() {
	assert!(
		KINDS.iter().any(|kind| kind.service == "kurji"),
		"kurji mints ids the overlay hands out; it has to be a kind"
	);
	for kind in KINDS {
		match table(&(kind.face)("babab_dabab"), &Method::GET) {
			Route::Proxy { service, .. } => {
				assert_eq!(service, kind.service, "{}'s face", kind.service)
			},
			other => panic!("{}'s face routes to {other:?}, not a proxy", kind.service),
		}
	}
}

// ── the blob plane ────────────────────────────────────────────

/// Three nodes and one blob: this box (`north`, member, holds nothing
/// here), a member peer and a **blind** peer, both with addresses. The
/// policy asks for enough copies that the blind one is genuinely a
/// holder — the whole point is that being a holder is not the same as
/// being allowed to serve.
struct Blobs {
	doc: Doc,
	me: String,
	member: String,
	blind: String,
	down: BTreeSet<String>,
	held: BTreeSet<Address>,
}

impl Blobs {
	fn new() -> Self {
		let me = Doc::node_name(&[1u8; 32]);
		let mut doc = Doc::bootstrap(&me, [1u8; 32], "north");
		// Every box is a holder, so `holders_of` can't dodge the question
		// by simply not ranking the blind one.
		doc.dataset_defaults.blobs = Width::Count(3);
		let member = Doc::node_name(&[2u8; 32]);
		doc.boxes.insert(
			member.clone(),
			entry(2, "south", &["https://south.example"]),
		);
		let blind = Doc::node_name(&[3u8; 32]);
		let mut keyless = entry(3, "cousins", &["https://cousins.example"]);
		keyless.blind = true;
		doc.boxes.insert(blind.clone(), keyless);
		Self {
			doc,
			me,
			member,
			blind,
			down: BTreeSet::new(),
			held: BTreeSet::new(),
		}
	}
	fn get(&self, path: &str) -> Route {
		let held = |address: &Address| self.held.contains(address);
		route(path, None, &Method::GET, Placement {
			doc: Some(&self.doc),
			me: Some(&self.me),
			down: Some(&self.down),
			held: Some(&held),
			blind: false,
		})
	}
	fn path(address: &Address) -> String { format!("{}{address}", routing::BLOB) }
}

/// An address that this fixture's doc places on all three nodes.
fn an_address(seed: &[u8]) -> Address { Address::of(seed) }

#[test]
fn a_blob_this_box_holds_is_served_from_here() {
	let mut f = Blobs::new();
	let address = an_address(b"the family album");
	f.held.insert(address);
	assert_eq!(f.get(&Blobs::path(&address)), Route::Blob(address));
}

#[test]
fn a_blob_this_box_hasnt_got_is_a_307_to_a_holder() {
	let f = Blobs::new();
	let address = an_address(b"the family album");
	match f.get(&Blobs::path(&address)) {
		Route::Holder { node, to } => {
			assert_eq!(node, f.member);
			assert_eq!(
				to,
				format!("https://south.example{}", Blobs::path(&address))
			);
		},
		other => panic!("expected a 307 to the member holder, got {other:?}"),
	}
}

/// **A 307 never lands on a blind holder.** The plan names this twice —
/// workstream D's tests and "Blind-holder blob serving discipline" — and
/// asks for a test rather than a comment, because the failure is silent:
/// a browser sent to a keyless box gets ciphertext and renders nothing,
/// and the box that could have answered never hears about it.
///
/// Every address, not one: `holders_of` is a hash draw, so a single
/// fixture blob would only prove that *this* blob happened to rank the
/// member first.
#[test]
fn a_307_never_lands_on_a_blind_holder() {
	let mut f = Blobs::new();
	f.down.insert(f.member.clone());
	for seed in 0..64u8 {
		let address = an_address(&[seed; 8]);
		assert!(
			f.doc
				.holders_of(&address, "")
				.iter()
				.any(|(node, _)| *node == f.blind),
			"the fixture has to actually place {address} on the blind box"
		);
		// The only member holder is down, so if tiers were ignored the blind
		// box is exactly what a "nearest holder" rule would pick.
		assert_eq!(
			f.get(&Blobs::path(&address)),
			Route::NotFound,
			"a blind holder holds ciphertext and no key; an honest 404 beats a \
			 307 to a box that cannot read what it stores"
		);
	}
}

/// The mirror of the rule above: serving placement counts keys, so the
/// member holder answers even when the blind one ranks ahead of it.
#[test]
fn the_307_set_is_the_member_subset_of_the_holders() {
	let f = Blobs::new();
	for seed in 0..64u8 {
		let address = an_address(&[seed; 8]);
		match f.get(&Blobs::path(&address)) {
			Route::Holder { node, .. } => assert_eq!(node, f.member),
			other => panic!("{address} should go to the member holder, got {other:?}"),
		}
	}
}

/// **A blind holder is in one set and never the other.** Durability counts
/// it — it holds a verified copy for K — and serving does not: without the
/// family key it can hand a browser nothing. The 307 rule reads exactly
/// this relation, so it is pinned on every address, not through one
/// address's luck.
#[test]
fn a_blind_holder_holds_for_k_and_never_serves() {
	let f = Blobs::new();
	for seed in 0..64u8 {
		let address = an_address(&[seed; 8]);
		assert!(
			f.doc
				.holders_of(&address, "")
				.iter()
				.any(|(node, _)| *node == f.blind),
			"the fixture has to actually place {address} on the blind box"
		);
		assert!(
			!f.doc
				.serving_holders(&address, "")
				.iter()
				.any(|(node, _)| *node == f.blind),
			"a blind holder can unseal nothing, so it is never in the 307 set"
		);
	}
}

/// **A holder the record cannot dial is not a door either.** The candidate
/// set is `serving_holders`, but an address-less holder must be skipped
/// like a stopped one — not let to end the search — or one NAT'd member
/// would hide every road behind it.
#[test]
fn a_blob_307_skips_a_holder_with_no_address() {
	let me = Doc::node_name(&[1u8; 32]);
	let mut doc = Doc::bootstrap(&me, [1u8; 32], "north");
	doc.dataset_defaults.blobs = Width::Count(3);
	let nameless = Doc::node_name(&[2u8; 32]);
	doc.boxes.insert(nameless.clone(), entry(2, "south", &[]));
	let member = Doc::node_name(&[3u8; 32]);
	doc
		.boxes
		.insert(member.clone(), entry(3, "east", &["https://east.example"]));
	let down = BTreeSet::new();
	let placement = Placement {
		doc: Some(&doc),
		me: Some(&me),
		down: Some(&down),
		..Default::default()
	};
	let mut checked = 0;
	for seed in 0..96u8 {
		let address = an_address(&[seed; 8]);
		// Only an address that ranks the address-less holder first exercises
		// the skip; everywhere else the first candidate already answers.
		if doc
			.serving_holders(&address, "")
			.first()
			.map(|(node, _)| *node)
			!= Some(nameless.as_str())
		{
			continue;
		}
		assert_eq!(
			route(&Blobs::path(&address), None, &Method::GET, placement),
			Route::Holder {
				node: member.clone(),
				to: format!("https://east.example{}", Blobs::path(&address))
			},
			"the address-less holder was not skipped to reach the one with a road"
		);
		checked += 1;
	}
	assert!(
		checked > 0,
		"no address ranked the address-less holder first"
	);
}

/// A holder that stopped beaconing is a hole, and the door's existing
/// rule for holes applies here too.
#[test]
fn a_307_never_lands_on_a_peer_that_is_down() {
	let mut f = Blobs::new();
	f.down.insert(f.member.clone());
	let address = an_address(b"the family album");
	assert_eq!(f.get(&Blobs::path(&address)), Route::NotFound);
}

/// A box with no federation at all keeps chapter 2's answer: there is no
/// doc to name a holder, so there is nothing to redirect to.
#[test]
fn with_no_doc_a_blob_request_is_a_404_and_never_a_redirect() {
	let address = an_address(b"the family album");
	assert_eq!(get(&Blobs::path(&address)), Route::NotFound);
}

#[test]
fn something_that_isnt_an_address_under_the_blob_prefix_is_a_404() {
	let f = Blobs::new();
	for rest in ["", "nonsense", "../../etc/passwd", "ab"] {
		assert_eq!(f.get(&format!("{}{rest}", routing::BLOB)), Route::NotFound);
	}
}

/// An address is 64 hex characters and no dash, so the one routing rule
/// — first id in the path wins — has nothing to say about it. Pinned
/// because the two rules run one after the other and the order matters.
#[test]
fn a_blob_address_is_never_read_as_an_id() {
	let mut f = Blobs::new();
	let address = an_address(b"the family album");
	f.held.insert(address);
	assert_eq!(f.get(&Blobs::path(&address)), Route::Blob(address));
}

/// The census endpoint, the claim and both union endpoints are the node's
/// own axum routes, so the fallback table must never claim them — exactly
/// as it must never claim the wire.
#[test]
fn the_node_plane_routes_are_not_in_the_fallback_table() {
	assert_eq!(routing::BLOB, "/pool/blob/");
	assert_eq!(routing::HOLDS, "/pool/holds/");
	assert_eq!(routing::CLAIM, "/pool/claim");
	assert_eq!(routing::UNION, "/pool/union/");
	for path in [
		routing::HOLDS.to_owned(),
		routing::CLAIM.to_owned(),
		format!("{}offer", routing::UNION),
		format!("{}cargo", routing::UNION),
	] {
		assert!(
			matches!(get(&path), Route::NotFound),
			"{path} is answered by crate::blob's or crate::union's handler, above \
			 the fallback"
		);
	}
}

// ── a blind holder serves no plaintext ────────────────────────────

fn blind(path: &str) -> Route {
	route(path, None, &Method::GET, Placement {
		blind: true,
		..Default::default()
	})
}

/// **Defense in depth, pinned.** A blind holder has this family's
/// ciphertext and no key to read it. Every plaintext path on this door is
/// a proxy to a slepau, so it refuses all of them — the guest face above
/// all, which is the one path that hands a *browser* family content with
/// no login in the way.
#[test]
fn a_blind_holder_refuses_a_plaintext_path_even_if_asked() {
	for path in [
		"/page/babab-dabab",
		"/x/babab-dabab",
		"/chunk/chunks/babab-dabab",
		"/kurji/kurji/babab-dabab",
	] {
		assert!(
			matches!(blind(path), Route::Refused(_)),
			"{path} would have handed a browser plaintext from a keyless box"
		);
		// …and the same door, not blind, does serve it. Otherwise this test
		// would pass just as well against a typo'd path.
		assert!(
			matches!(get(path), Route::Proxy { .. } | Route::Resolve(_)),
			"{path} should be a proxy on a member box"
		);
	}
}

/// …and it still serves what it *is* for. The dist is byte-identical on
/// every node and contains nothing of the family's, and a blob is
/// ciphertext: refusing those would turn a blind holder into a box that
/// holds copies nobody can ever pull.
#[test]
fn a_blind_holder_still_serves_the_dist_and_its_ciphertext() {
	assert_eq!(
		blind("/web/chunk/index.js"),
		Route::File("chunk/index.js".into())
	);
	let address = an_address(b"the family album");
	let held = |a: &Address| *a == address;
	assert_eq!(
		route(&Blobs::path(&address), None, &Method::GET, Placement {
			blind: true,
			held: Some(&held),
			..Default::default()
		}),
		Route::Blob(address)
	);
}

#[test]
fn the_dataset_comes_out_of_the_query_or_defaults() {
	assert_eq!(dataset(None), "");
	assert_eq!(dataset(Some("dataset=north%2Fchunk")), "north%2Fchunk");
	assert_eq!(dataset(Some("a=1&dataset=chunk")), "chunk");
	assert_eq!(dataset(Some("datasetish=chunk")), "");
}
