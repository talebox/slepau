//! Artifacts 3 and 4 of `tests/dialed.toml`: the rendered nginx answers every
//! dialed path, and the callers dial the form that resolves.
//!
//! The gap this closes, concretely. A joining box's ceremony dialed
//! `POST /fed/join` at the address its invite carried — a front door. nginx
//! exposes auth only as `location /auth/`, and the binary's own table sends
//! anything two segments deep to `Route::NotFound`. So the door existed, was
//! tested six ways through `Router::oneshot`, and was unreachable from the one
//! caller in the world that needed it. Four artifacts, zero tests spanning
//! two of them.
//!
//! `config_audit.rs` does this for *ports*. This is the same audit for paths.
//! The node-door half is `src/web/tests_dialed.rs`.

use std::{collections::BTreeSet, fs, path::PathBuf};

fn repo(rest: &str) -> PathBuf {
	PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).join(rest)
}

fn read(rest: &str) -> String {
	fs::read_to_string(repo(rest))
		.unwrap_or_else(|err| panic!("{rest} should be readable: {err}"))
}

struct Dialed {
	/// What a caller types at a front door.
	dialed: String,
	/// Where the answerer mounted the handler. Equal to `dialed` for a route
	/// the node answers itself; the two differ for every prefixed slepau, and
	/// that difference is what this audit exists for.
	mounted: String,
	answers: String,
	caller: String,
	front_key: Option<String>,
}

fn registry() -> Vec<Dialed> {
	// `toml::Table`, not `toml::Value` — see `promises.rs`.
	let doc: toml::Table = read("slepau/talebox/tests/dialed.toml")
		.parse()
		.expect("tests/dialed.toml should parse");
	doc["path"]
		.as_array()
		.expect("[[path]] entries")
		.iter()
		.map(|row| {
			let s = |k: &str| {
				row[k]
					.as_str()
					.unwrap_or_else(|| panic!("a [[path]] is missing {k}"))
					.to_owned()
			};
			Dialed {
				dialed: s("dialed"),
				mounted: s("mounted"),
				answers: s("answers"),
				caller: s("caller"),
				front_key: row
					.get("front_key")
					.and_then(|v| v.as_str())
					.map(str::to_owned),
			}
		})
		.collect()
}

/// The literal a caller has to contain for a path to be dialable at all. A
/// path with a sample id in it (`/x/babab-dabab`) is registered with the id so
/// the door test has something to route; the caller only ever writes the
/// prefix, so that is what is searched for.
fn dialable_prefix(path: &str) -> &str {
	for prefix in [
		"/x/",
		"/pool/blob/",
		"/pool/holds/",
		"/auth/fed/joins/",
		"/fed/joins/",
	] {
		if path.starts_with(prefix) && path.len() > prefix.len() {
			return prefix;
		}
	}
	path
}

/// **Every dialed path has an nginx location.** The front door is what an
/// invite, a peer and the app all address; a path only the binary's own
/// listener answers is a path that works in `cargo test` and 404s on every
/// deployment that terminates TLS.
#[test]
fn the_rendered_nginx_answers_every_path_a_caller_dials() {
	let renderer = read("scripts/nginx.nu");
	let routes = read("config/routes.toml");

	for row in registry() {
		match (&row.answers[..], &row.front_key) {
			// The node's own routes are declared in `[front]` and rendered from
			// there. `config_audit.rs` already checks the renderer reads the key;
			// what it cannot check is that the key exists for a path a caller
			// dials, because it has no list of those.
			("node", Some(key)) => {
				assert!(
					routes.contains(&format!("{key} =")),
					"config/routes.toml has no [front].{key}, but {} dials {} \u{2014} \
					 so no nginx lane renders a location for it",
					row.caller,
					row.dialed
				);
				assert!(
					renderer.contains(&format!("\"{key}\""))
						|| renderer.contains(&format!("get -o {key}")),
					"scripts/nginx.nu never reads [front].{key}: every lane would 404 \
					 {} for {}",
					row.dialed,
					row.caller
				);
			},
			("node", None) => panic!(
				"{} answers `node` and has no front_key. A node route with no \
				 [front] entry cannot be rendered by any lane",
				row.dialed
			),
			// A slepau path rides its service's `location /<svc>/`, which the
			// renderer writes for every carried slepau. What has to be true is
			// that the *caller* dials the prefixed form.
			(svc, _) => {
				assert!(
					routes.contains(&format!("\"{svc}\"")) || routes.contains(&format!("{svc} =")),
					"config/routes.toml doesn't carry '{svc}', so nothing renders a \
					 location for {}",
					row.dialed
				);
			},
		}
	}
}

/// **The caller dials the form that resolves.** The bug was here and nowhere
/// else: the handler was right, the routing table was right, and the string in
/// the joiner (`fed/join.rs`, `first_boot.rs` when the bug landed) was the
/// unprefixed one.
///
/// Textual rather than behavioural because the caller is a `&str` literal in a
/// synchronous ceremony that runs before tokio exists. Cheap, and it fails on
/// the exact edit that broke it.
#[test]
fn every_caller_dials_the_prefixed_form_of_its_slepaus_path() {
	for row in registry() {
		if row.answers == "node" || row.answers == "file" {
			continue;
		}
		// Only Rust callers are checked here; the JS ones ride
		// `web/common/utils/*` helpers with their own tests.
		if !row.caller.ends_with(".rs") {
			continue;
		}
		let source = read(&row.caller);
		let dialed = dialable_prefix(&row.dialed);
		assert!(
			source.contains(dialed),
			"{} answers {}, and nothing in {} contains the literal '{dialed}'. \
			 nginx exposes {} only as `location /{}/`, so any other form is a \
			 filesystem lookup under the dist — a 404 that every polling caller \
			 reads as \"not yet\"",
			row.dialed,
			row.answers,
			row.caller,
			row.answers,
			row.answers
		);
		// The bare form is only a hazard where it differs from the dialed one.
		// `/login` is mounted and dialed under the same name on purpose.
		let bare = dialable_prefix(&row.mounted);
		if bare != dialed {
			assert!(
				!source.contains(&format!("\"{bare}\"")),
				"{} still contains the bare literal \"{bare}\". Both forms in one \
				 file is how half a ceremony reaches the door",
				row.caller
			);
		}
	}
}

/// A path registered twice, or two registrations that collide on a prefix, is
/// two doors deciding one string.
#[test]
fn the_registry_names_each_path_once() {
	let mut seen = BTreeSet::new();
	for row in registry() {
		assert!(
			seen.insert(row.dialed.clone()),
			"tests/dialed.toml lists {} twice",
			row.dialed
		);
	}
}

/// Every caller named in the registry exists. A registry pointing at a moved
/// file is a test that passes because it checked nothing.
#[test]
fn every_caller_in_the_registry_is_a_file_that_exists() {
	for row in registry() {
		assert!(
			repo(&row.caller).exists(),
			"tests/dialed.toml names {} as the caller of {}, and that file is gone",
			row.caller,
			row.dialed
		);
	}
}
