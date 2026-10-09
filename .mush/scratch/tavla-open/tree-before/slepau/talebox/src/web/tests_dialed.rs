//! Artifact 2 of `tests/dialed.toml`: the binary's own door answers every
//! path an outside caller dials, and hands it to the answerer under the name
//! the answerer mounted it as.
//!
//! A separate module from `web.rs`'s own `tests` on purpose. That one asks
//! *"does the table implement the rules in `config/routes.toml`"* — its
//! fixtures are hand-written paths. This one asks *"is every path some caller
//! actually types reachable"*, and its input is a registry no reader of this
//! file may edit without also fixing the caller. The two questions failed
//! independently once: every rule in the table was right and `/fed/join`
//! resolved to `Route::NotFound`, because nothing dialed it in a test.
//!
//! The nginx half of the same registry is `tests/route_audit.rs`.

use std::collections::BTreeSet;

use axum::http::Method;
use common::federation::{BoxEntry, Doc};

use super::*;

struct Dialed {
	/// What a caller types at a front door.
	dialed: String,
	/// Where the answerer mounted the handler.
	mounted: String,
	answers: String,
	caller: String,
}

/// `tests/dialed.toml`, parsed.
fn registry() -> Vec<Dialed> {
	let text = include_str!("../../tests/dialed.toml");
	// `toml::Table`, not `toml::Value`: toml 1.x parses a document into a table.
	let doc: toml::Table = text.parse().expect("tests/dialed.toml should parse");
	doc
		.get("path")
		.and_then(|v| v.as_array())
		.expect("tests/dialed.toml needs [[path]] entries")
		.iter()
		.map(|row| {
			let s = |k: &str| {
				row
					.get(k)
					.and_then(|v| v.as_str())
					.map(str::to_owned)
					.unwrap_or_else(|| panic!("tests/dialed.toml: a [[path]] is missing {k}"))
			};
			Dialed {
				dialed: s("dialed"),
				mounted: s("mounted"),
				answers: s("answers"),
				caller: s("caller"),
			}
		})
		.collect()
}

/// The unfederated door, which is the one a *joining* box knocks on: it has
/// no doc yet, so anything that needs one to route is a rule that can't help
/// the ceremony that creates the doc.
fn unfederated(path: &str, method: &Method) -> Route {
	route(path, None, method, Placement::default())
}

/// `POST` for the doors that only exist as writes; `GET` otherwise.
fn method_for(row: &Dialed) -> Method {
	match row.mounted.as_str() {
		"/fed/join" | "/pool/claim" | "/pool/union/offer" | "/login" => Method::POST,
		_ => Method::GET,
	}
}

/// The node's own prefixes, taken from the generated routing table rather than
/// retyped. `routes()` mounts these above the fallback and `scripts/nginx.nu`
/// renders locations for the same constants — one table, two consumers.
fn mounted_by_the_node(path: &str) -> bool {
	path == routing::FED_STREAM
		|| path == routing::PAIR
		|| path == routing::CLAIM
		|| path.starts_with(routing::BLOB)
		|| path.starts_with(routing::HOLDS)
		|| path.starts_with(routing::UNION)
		|| path.starts_with(routing::X)
		|| path.starts_with(routing::DIRECTORY)
}

#[test]
fn every_dialed_path_resolves_somewhere_on_the_nodes_own_door() {
	for row in registry() {
		let method = method_for(&row);
		// Two places a path may legitimately land: a router `routes()` mounted
		// above the fallback, or the fallback table itself. Neither is a 404,
		// and a path that is in *neither* is the bug — a 404 is what every
		// polling caller reads as "not yet", which is how this class of
		// breakage stays invisible.
		let upstream = mounted_by_the_node(&row.dialed);
		let fallback = unfederated(&row.dialed, &method);
		assert!(
			upstream || !matches!(fallback, Route::NotFound),
			"{method} {} is answered by nothing on the binary's own front door, \
			 but {} dials it \u{2014} see tests/dialed.toml",
			row.dialed,
			row.caller
		);
	}
}

/// A path is decided by exactly one door. The node's own routes are mounted
/// above the fallback, so the fallback must not also claim them; a slepau's
/// are the fallback's job, so nothing above it may.
///
/// This is what separates "handled upstream" from "handled nowhere" — the
/// distinction the `/fed/join` bug hid in.
#[test]
fn each_dialed_path_is_decided_by_one_door_and_not_two() {
	for row in registry() {
		let method = method_for(&row);
		match row.answers.as_str() {
			"node" => {
				assert!(
					mounted_by_the_node(&row.dialed),
					"{} answers `node`, so it has to be one of the routes \
					 `routes()` mounts from the generated routing table. It is not, \
					 which means nothing above the fallback claims it",
					row.dialed
				);
				// `/x/` is the exception that proves the rule: `route()` hands it
				// back as `Route::Resolve`, and `resolve` knocks on each kind's
				// face *through* the table, so the table answering those faces
				// is the design rather than a second door.
				if !row.dialed.starts_with(routing::X) {
					assert!(
						matches!(table(&row.dialed, &method), Route::NotFound),
						"{} is mounted above the fallback and the fallback table \
						 answers it too, so two doors decide one path",
						row.dialed
					);
				}
			},
			svc => {
				assert!(
					!mounted_by_the_node(&row.dialed),
					"{} answers '{svc}' and the node also mounts it above the \
					 fallback, so a request never reaches the slepau",
					row.dialed
				);
			},
		}
	}
}

/// **The prefix nginx strips is the prefix the handler is mounted under.**
///
/// The half that was wrong: the caller dialed the *unstripped* path. Asserted
/// against the registry's `mounted` rather than against "something with the
/// prefix gone", because a path that arrives stripped but at the wrong depth
/// is the same 404 with a better excuse.
#[test]
fn a_dialed_slepau_path_arrives_at_the_slepau_as_the_path_it_mounted() {
	for row in registry() {
		if row.answers == "node" || row.answers == "file" {
			continue;
		}
		let method = method_for(&row);
		match table(&row.dialed, &method) {
			Route::Proxy {
				service,
				path: arrived,
			} => {
				assert_eq!(
					service, row.answers,
					"{} reached the wrong slepau",
					row.dialed
				);
				assert_eq!(
					arrived, row.mounted,
					"{} arrived at {} as '{arrived}', and the handler is mounted at \
					 '{}'. {} would get a 404 from a door that exists",
					row.dialed, row.answers, row.mounted, row.caller
				);
			},
			other => panic!(
				"{} is how {} must reach {}, and the door said {other:?}",
				row.dialed, row.caller, row.answers
			),
		}
	}
}

/// **The record's prefix no longer routes a dialed path away.** Before the
/// prefix rule was deleted, the first id in any path that named another box
/// was a `307` to that box, and every dialed row carrying an id went to the
/// owner's door. A federated door now answers them locally: a slepau path
/// proxies to the slepau that mounted it, and `/x/` is a local resolve.
#[test]
fn an_id_in_a_dialed_path_is_never_sent_to_another_box() {
	// A record that really carries `babab` — the id prefix the registry's
	// id-bearing rows use — as a peer with a door to dial.
	let (me, theirs) = (Doc::node_name(&[1u8; 32]), "babab");
	let mut doc = Doc::bootstrap(&me, [1u8; 32], "north");
	doc.boxes.insert(theirs.into(), BoxEntry {
		key: [2u8; 32],
		household: "south".into(),
		share: 1,
		at: vec!["https://south.example:4000".into()],
		root: false,
		blind: false,
		mobile: false,
		pin: vec![],
	});
	let down = BTreeSet::new();
	let placement = Placement {
		doc: Some(&doc),
		me: Some(&me),
		down: Some(&down),
		..Default::default()
	};
	let decided = |path: &str| route(path, None, &Method::GET, placement);
	// `/auth/fed/joins/babab-dabab`: a slepau path whose one id names the
	// peer. It proxies to auth, prefix stripped, as it always did.
	assert_eq!(decided("/auth/fed/joins/babab-dabab"), Route::Proxy {
		service: "auth",
		path: "/fed/joins/babab-dabab".into()
	});
	// `/x/babab-dabab`: the universal link is resolved from local indexes.
	assert_eq!(
		decided("/x/babab-dabab"),
		Route::Resolve("babab-dabab".into())
	);
}

/// The one that would have failed on the in-progress join ceremony: the
/// address in an invite is a **front door**, so the bare forms must not
/// resolve — they are a filesystem lookup under the dist, and the 404 that
/// produces is indistinguishable from "the admin hasn't clicked yet".
#[test]
fn the_bare_ceremony_paths_are_not_a_second_way_in() {
	for (bare, method) in [("/fed/join", Method::POST), ("/fed/doc", Method::GET)] {
		let prefixed = format!("/auth{bare}");
		assert!(
			matches!(table(&prefixed, &method), Route::Proxy {
				service: "auth",
				..
			}),
			"{prefixed} is the only address a box with no doc can reach auth's \
			 ceremony doors at; fed::join must dial this and not {bare}"
		);
		assert!(
			!matches!(table(bare, &method), Route::Proxy {
				service: "auth",
				..
			}),
			"{bare} also reaches auth, so the registry's claim that the prefixed \
			 form is the only way in is untrue \u{2014} and a caller with the bare \
			 literal would pass every test while 404ing behind nginx"
		);
	}
}
