//! The one binary's config collisions, pinned.
//!
//! `docs/talebox_family.md` names this as a risk (~line 414): *"the
//! services already run side by side, but one process means one env;
//! audit for name clashes before M3."* The audit's resolution is
//! `common::conf::Conf` — every per-service name is read as
//! `{SERVICE}_{NAME}` first, `{NAME}` second — and the resolution is only
//! worth anything if the config that ships actually carries the prefixes.
//!
//! So this loads `config/talebox/{dev,prod}.toml` the way `run_node` does
//! and resolves every carried service's [`Conf`] against it. Two services
//! writing one file is silent data loss; here it is a failing test.
//!
//! The load is [`Conf::resolve_from`], not `set_var` + [`Conf::of`]: this
//! shares a process with the suites that boot real boxes, and a child
//! inherits its parent's environment. Pushing a shipped config into the
//! test runner's own env would hand every box spawned on another thread a
//! `.tmp/node` pool and a port in the 400x block.

use std::{
	collections::{BTreeSet, HashMap},
	fs,
};

use common::conf::Conf;

// One repo/read pair for every audit suite — docs/dedup_2026-08-30.md 2.20.
use crate::{
	audit::{read, repo},
	node,
};

/// The slepau the one binary carries by default (`serve::carried`), in
/// the order it builds them.
const CARRIED: [&str; 5] = ["auth", "chunk", "kurji", "tavla", "vreji"];

/// `KEY="value"` lines, which is all these config files are — the same
/// shape `open … | load-env` reads in `scripts/start.nu`.
fn read_env(rest: &str) -> HashMap<String, String> {
	let text = fs::read_to_string(repo(rest))
		.unwrap_or_else(|err| panic!("{rest} should be readable: {err}"));
	text
		.lines()
		.map(str::trim)
		.filter(|line| !line.starts_with('#'))
		.filter_map(|line| line.split_once('='))
		.map(|(k, v)| {
			(
				k.trim().to_owned(),
				v.trim().trim_matches('"').trim_matches('\'').to_owned(),
			)
		})
		.collect()
}

/// Every name that is a *file or a port* — i.e. every name where two
/// services sharing a value is data loss or a failed bind, rather than a
/// setting they are both meant to agree on.
fn per_service(conf: &Conf) -> Vec<(&'static str, String)> {
	vec![
		("DB_PATH", conf.db_path.clone()),
		("CACHE_PATH", conf.cache_path.clone()),
		("DB_BACKUP_FOLDER", conf.db_backup_folder.clone()),
		("POOL_DATASET", conf.pool_dataset.clone()),
		("SOCKET", conf.socket.to_string()),
	]
}

/// `run_node`'s two loads, in its order: the shared env, then the
/// one-binary env on top — as a map, which is the whole environment a
/// carried service would see.
fn node_env(flavor: &str) -> HashMap<String, String> {
	let mut env = read_env(&format!("config/{flavor}.toml"));
	env.extend(read_env(&format!("config/talebox/{flavor}.toml")));
	env
}

/// One carried service's config, as the one binary would resolve it out of
/// the shipped files.
fn carried(service: &'static str, env: &HashMap<String, String>) -> Conf {
	Conf::resolve_from(service, |key| env.get(key).cloned())
}

#[test]
fn the_shipped_one_binary_config_gives_every_service_its_own_files() {
	let env = node_env("dev");

	let mut seen: HashMap<(&str, String), &str> = HashMap::new();
	for service in CARRIED {
		let conf = carried(service, &env);
		for (name, value) in per_service(&conf) {
			// vreji has no DB of its own — its records are sonnerie's, under
			// the one DB_PATH_LOG — and tavla's savefiles are markdown under
			// TAVLA_DATA_FOLDER, so both are allowed to fall back
			if matches!(service, "vreji" | "tavla") && name != "SOCKET" {
				continue;
			}
			if let Some(other) = seen.insert((name, value.clone()), service) {
				panic!(
					"config/talebox/dev.toml: {other} and {service} would both use \
					{name}='{value}'. One process is one env \u{2014} set \
					{}_{name}.",
					service.to_uppercase()
				);
			}
		}
	}

	// And the datasets specifically, which is what the pool keys on: two
	// services sealing into one dataset would overwrite each other's
	// snapshots inside the one POOL_FOLDER
	assert_eq!(carried("auth", &env).pool_dataset, "auth");
	assert_eq!(carried("chunk", &env).pool_dataset, "chunk");
	// …and the data-at-rest rule, pinned: the service renamed, its dataset
	// did not. `KURJI_DB_PATH` still points at a `media.db.json`, so every
	// head a box already sealed is still the head this box reads
	// (docs/kurji.md seam 5).
	assert_eq!(carried("kurji", &env).pool_dataset, "media");
}

#[test]
fn the_pool_is_one_folder_for_the_box() {
	// The claim M3 inherited: "dataset names are already distinct, so the
	// one binary collapses five pools into a single POOL_FOLDER with a
	// config change and nothing else." Verified by there being exactly
	// one POOL_FOLDER left to set.
	let shared = read_env("config/dev.toml");
	assert!(
		shared.contains_key("POOL_FOLDER"),
		"config/dev.toml sets the one pool"
	);
	for service in ["auth", "chunk", "kurji", "tavla", "vreji", "samn", "zarci"] {
		let per = read_env(&format!("config/{service}/dev.toml"));
		assert!(
			!per.contains_key("POOL_FOLDER"),
			"config/{service}/dev.toml still sets its own POOL_FOLDER; \
			the one binary would have {service} sealing into a pool of its own."
		);
	}
	let node = read_env("config/talebox/dev.toml");
	assert!(
		node.contains_key("POOL_FOLDER"),
		"and the node overrides it"
	);
	for service in CARRIED {
		assert!(
			!node.contains_key(&format!("{}_POOL_FOLDER", service.to_uppercase())),
			"one pool per box, not per service"
		);
	}
}

/// **`DB_INIT` is gone**, and this is what keeps it gone.
///
/// It was the last unprefixed per-service name: one URL in one env, and
/// `common::init::init` short-circuited the recovery ladder for *every*
/// carried service at once. Worse than the collision, its body had been
/// commented out for years, so what it actually did was boot an **empty**
/// DB — past the DB file, past the pool head, past the backups — which
/// under M1's pool gets sealed over that head within the hour. And the
/// endpoint it fronted (`/api/mirror/{MAGIC_BEAN}`) is mounted by no
/// service, so it could not have worked even uncommented.
///
/// Deleting it was the resolution; `Conf::var(service, "DB_INIT")` is what
/// a future URL-seeded boot would use, decided when there is an endpoint
/// to seed from. Either way it must never come back unprefixed.
#[test]
fn db_init_cannot_come_back_as_one_url_for_five_services() {
	for rest in ["common/src/utils.rs", "common/src/init/mod.rs"] {
		let text = fs::read_to_string(repo(rest)).unwrap();
		for line in text.lines() {
			assert!(
				!line.contains("DB_INIT") || line.trim_start().starts_with("//"),
				"{rest} reads DB_INIT again: {}\nOne process is one env — if a \
				URL-seeded boot is wanted, it is Conf::var(service, \"DB_INIT\").",
				line.trim()
			);
		}
	}
	// …and no shipped config sets one. `read_env` drops comments, so the
	// commented example in config/dev.toml is history, not configuration.
	for rest in [
		"config/dev.toml",
		"config/prod.toml",
		"config/talebox/dev.toml",
		"config/talebox/prod.toml",
	] {
		assert!(
			!read_env(rest).contains_key("DB_INIT"),
			"{rest} sets DB_INIT"
		);
	}
}

/// The one routing table (`config/routes.toml`), which `scripts/nginx.nu`
/// renders every nginx config from and `build.rs` generates the front
/// door's `routing.rs` from.
fn routes() -> toml::Table {
	fs::read_to_string(repo("config/routes.toml"))
		.expect("config/routes.toml should be readable")
		.parse()
		.expect("config/routes.toml should be valid TOML")
}

/// **nginx proxies to the table's ports.** A service configured to bind a
/// different one is a 502 with no explanation in any log, so the shipped
/// configs are checked against the table rather than against each other.
///
/// The table is authoritative for the renderer, for the binary's first
/// boot, and for the env the services read.
///
/// Widened per docs/dedup_2026-08-30.md 1.9: every per-service TOML in
/// every lane (prod was unguarded), `URL` beside `SOCKET`, and the
/// cross-service pointers (`KURJI_SOCKET` in five files, chunk's
/// `KURJI_URL`, tavla's `LANLI_SOCKET`) — any key whose stem names a
/// slepau is a claim about that slepau's port, wherever it appears.
#[test]
fn every_shipped_config_binds_the_routing_tables_port() {
	let routes = routes();
	let slepau = routes["slepau"].as_table().unwrap();

	let port_of = |name: &str| {
		slepau
			.get(name)
			.map(|svc| svc["port"].as_integer().unwrap())
	};
	let ends_with_port = |socket: &str, port: i64| socket.ends_with(&format!(":{port}"));

	// Every shipped config that can name a socket or a URL, both lanes.
	let mut files = vec![
		"config/talebox/dev.toml".to_owned(),
		"config/talebox/prod.toml".to_owned(),
	];
	for name in slepau.keys() {
		for lane in ["dev", "prod"] {
			let rest = format!("config/{name}/{lane}.toml");
			if repo(&rest).is_file() {
				files.push(rest);
			}
		}
	}

	for rest in &files {
		// The bare SOCKET/URL keys belong to the file's own service.
		let own = rest.split('/').nth(1).unwrap();
		for (key, value) in read_env(rest) {
			let target = if key == "SOCKET" || key == "URL" {
				own.to_owned()
			} else if let Some(stem) = key
				.strip_suffix("_SOCKET")
				.or_else(|| key.strip_suffix("_URL"))
			{
				stem.to_lowercase()
			} else {
				continue;
			};
			// Stems that aren't a slepau say nothing about the table:
			// TALEBOX_WEB_SOCKET is checked below, TAVLA_UPSTREAM_URL and
			// friends point off-box by design.
			let Some(port) = port_of(&target) else {
				continue;
			};
			assert!(
				ends_with_port(&value, port),
				"{rest} sets {key}={value}, but config/routes.toml gives {target} \
				port {port} — nginx and the front door proxy to the table."
			);
		}
	}

	// And the node's own web listener, which is the only thing serving the
	// dist on a box with no `web/dist` on disk
	let web = routes["web"]["port"].as_integer().unwrap();
	for node in ["config/talebox/dev.toml", "config/talebox/prod.toml"] {
		let socket = read_env(node)
			.get("TALEBOX_WEB_SOCKET")
			.unwrap_or_else(|| panic!("{node} should set TALEBOX_WEB_SOCKET"))
			.clone();
		assert!(
			ends_with_port(&socket, web),
			"{node} serves the web dist on {socket}, but config/routes.toml \
			says [web] port = {web}."
		);
	}
}

/// docs/dedup_2026-08-30.md 1.3 — conf.rs's nothing-configured floor is the
/// front door's port.
///
/// `Conf::build`'s `URL` and `SOCKET` fallbacks are in-code literals no
/// shipped TOML can guard: they are what an *unconfigured* box answers on,
/// which is first boot — the hardest place to debug a 502. So the source is
/// read like a config file (the same file-against-table shape as the rest
/// of this audit) and every port its fallbacks name is pinned to
/// `[web].port`.
#[test]
fn confs_nothing_configured_floor_is_the_front_doors_port() {
	let web = routes()["web"]["port"].as_integer().unwrap();
	let text = read("common/src/conf.rs");
	// The `unwrap_or_else(|| "…".into())` fallback literals that name a
	// port — today `http://localhost:<port>` (URL) and `0.0.0.0:<port>`
	// (SOCKET).
	let ports: Vec<i64> = text
		.match_indices("unwrap_or_else(|| \"")
		.filter_map(|(at, needle)| {
			let literal = &text[at + needle.len()..];
			let literal = &literal[..literal.find('"')?];
			literal.rsplit_once(':')?.1.parse().ok()
		})
		.collect();
	assert_eq!(
		ports.len(),
		2,
		"Conf::build carries two defaulted port literals (URL and SOCKET); \
		 common/src/conf.rs changed shape under this audit — update the scrape \
		 and keep the floor pinned"
	);
	for port in ports {
		assert_eq!(
			port, web,
			"common/src/conf.rs defaults a socket off [web].port = {web} — the \
			 nothing-configured floor has to be the front door's port."
		);
	}
}

/// TOML has no includes, so tavla's upstream URLs are copied by hand into
/// the one-binary config; this pins the pairs per lane so the copies can't
/// drift (docs/dedup_2026-08-30.md 3.5).
#[test]
fn the_one_binary_carries_tavlas_own_upstreams() {
	for lane in ["dev", "prod"] {
		let tavla = read_env(&format!("config/tavla/{lane}.toml"));
		let node = read_env(&format!("config/talebox/{lane}.toml"));
		for key in ["UPSTREAM_URL", "UPSTREAM_SMALL_URL", "IMAGE_GEN_URL"] {
			assert_eq!(
				node.get(&format!("TAVLA_{key}")),
				tavla.get(key),
				"config/talebox/{lane}.toml's TAVLA_{key} and \
				config/tavla/{lane}.toml's {key} are one value copied twice; \
				they have to say the same thing."
			);
		}
	}
}

/// The harness's one env table (`node::env_for`) against the shipped
/// `config/talebox/dev.toml` — the guard docs/dedup_2026-08-30.md 1.1 asks
/// for. A key renamed or a slepau added in the shipped config now fails
/// here instead of silently leaving a test lane on a default path; the nu
/// side rides `node_service_env`.
#[test]
fn the_harness_env_table_tracks_the_shipped_config() {
	let dev = read_env("config/talebox/dev.toml");
	let ports = node::Ports {
		auth: 1,
		chunk: 2,
		kurji: 3,
		tavla: 4,
		vreji: 5,
		web: 6,
	};
	let table: BTreeSet<String> = node::env_for(std::path::Path::new("/x"), &ports)
		.into_iter()
		.map(|(key, _)| key)
		.collect();

	// Shipped → harness. Two deliberate gaps: `URL` keys (the suites dial
	// sockets directly, and a test box must never inherit the dev lane's
	// inference upstreams — TAVLA_UPSTREAM_URL & co. point at household
	// machines), and the optional slepau the test build doesn't carry.
	let optional = ["SAMN_", "ZARCI_", "LANLI_", "PROGRA_"];
	for key in dev.keys() {
		if key.contains("URL") || optional.iter().any(|p| key.starts_with(p)) {
			continue;
		}
		assert!(
			table.contains(key),
			"config/talebox/dev.toml sets {key} and node::env_for doesn't — a box \
			the harness boots would run that name on its default path. Add it to \
			the table."
		);
	}

	// Harness → shipped, for the per-service names: a key the harness sets
	// that the shipped config dropped or renamed is the same drift, mirrored.
	for key in &table {
		if CARRIED
			.iter()
			.any(|s| key.starts_with(&format!("{}_", s.to_uppercase())))
		{
			assert!(
				dev.contains_key(key),
				"node::env_for sets {key}, which config/talebox/dev.toml no longer \
				carries — renamed or dropped in the shipped config?"
			);
		}
	}
}

/// **No slepau serves static files**, so no config may say where they are.
///
/// `WEB_DIST` survived years of being read by nothing (`common::utils`
/// commented it out; `common::http::static_routes` is an empty router),
/// pointing at `web/dist/web` — a Parcel target that has never existed.
/// Unread config is worse than no config: it reads like a fact.
///
/// nginx serves the dist from the roots `scripts/nginx.nu` renders, and
/// the one binary serves it from `TALEBOX_WEB_DIST`, which is a different
/// name on purpose. Anything else coming back means two places decide
/// where the web bundles live.
#[test]
fn no_config_claims_to_know_where_the_web_dist_is() {
	let mut files = vec![
		"config/dev.toml".to_owned(),
		"config/prod.toml".to_owned(),
		"config/talebox/dev.toml".to_owned(),
		"config/talebox/prod.toml".to_owned(),
	];
	let slepau = routes();
	for name in slepau["slepau"].as_table().unwrap().keys() {
		files.push(format!("config/{name}/dev.toml"));
	}
	for rest in files {
		if !repo(&rest).is_file() {
			continue;
		}
		for key in read_env(&rest).keys() {
			assert!(
				!(key == "WEB_DIST" || key == "WEB_DIST_LOGIN"),
				"{rest} sets {key}. No slepau reads it — nginx serves the dist \
				(scripts/nginx.nu) and the node serves it from TALEBOX_WEB_DIST."
			);
		}
	}
}

/// **The test knobs stay test knobs.**
///
/// Two names make the shipped code cheaper on purpose, and both are only
/// ever set by `tests/it/node/mod.rs`:
///
/// - `ARGON2_LIGHT` — argon2 at the cheapest legal parameters, so a suite
///   about sockets doesn't pay a second per box for a password hash. In a
///   shipped config it is a family's passwords hashed at m=8 KiB, t=1: not
///   a slow login, an unprotected one.
/// - `TALEBOX_JOIN_POLL_MS` — the joiner's poll cadence. Harmless
///   comparatively, and still nothing a config should decide.
///
/// A knob that can be turned on by a file somebody copies is not a test
/// knob; it is a setting. This is what keeps it from becoming one. Every
/// file under `config/`, not just the ones the node loads: a name that
/// appears anywhere in there is a name somebody will paste.
#[test]
fn no_shipped_config_can_turn_a_test_knob_on() {
	let mut checked = 0;
	let mut walk = vec![repo("config")];
	while let Some(dir) = walk.pop() {
		for entry in fs::read_dir(&dir).expect("config/ should be readable") {
			let path = entry.unwrap().path();
			if path.is_dir() {
				walk.push(path);
				continue;
			}
			if path.extension().and_then(|e| e.to_str()) != Some("toml") {
				continue;
			}
			checked += 1;
			let text = fs::read_to_string(&path).unwrap();
			for knob in ["ARGON2_LIGHT", "TALEBOX_JOIN_POLL_MS"] {
				assert!(
					!text.contains(knob),
					"{} names {knob}. It is set by the test harness and by nothing \
					else \u{2014} see pool::escrow::argon2_light.",
					path.display()
				);
			}
		}
	}
	assert!(
		checked > 5,
		"only {checked} config files were read; the walk \
		has drifted and this test is asserting nothing"
	);
}

/// **The sendfile() offload is spelled the same on both sides of the
/// wire, or every download 404s.**
///
/// `MEDIA_XACCEL` names an *internal* nginx location for kurji to hand
/// resolved files to (`docs/kurji_planner.md`'s serving endgame). nginx
/// only declares one — `/_media/original/` and `/_media/cache/`, hardcoded
/// in `scripts/nginx.nu` — and nothing anywhere reconciles the two: point
/// the knob at `/files/` and kurji answers every GET with an
/// `X-Accel-Redirect` into a location that does not exist. nginx returns
/// 404, the service logs a success, and no line in either log says why.
/// That is the hardening plan's S9 residual, and this is what keeps it
/// theoretical: the shipped configs either leave the knob unset or name
/// exactly `/_media/`.
///
/// Commented-out lines count. A config's example value is the value
/// somebody uncomments, so a stale one is the same trap with one extra
/// step — the same reason `no_shipped_config_can_turn_a_test_knob_on`
/// reads the whole file rather than the keys the loader would see. Both
/// spellings are checked (`Conf::var` reads `KURJI_MEDIA_XACCEL` first,
/// bare `MEDIA_XACCEL` second), and the renderer is checked from its own
/// end, so the day the prefix moves it moves in both places or not at all.
#[test]
fn the_shipped_configs_only_offload_under_media() {
	const PREFIX: &str = "/_media/";
	let mut checked = 0;
	let mut named = 0;
	let mut walk = vec![repo("config")];
	while let Some(dir) = walk.pop() {
		for entry in fs::read_dir(&dir).expect("config/ should be readable") {
			let path = entry.unwrap().path();
			if path.is_dir() {
				walk.push(path);
				continue;
			}
			if path.extension().and_then(|e| e.to_str()) != Some("toml") {
				continue;
			}
			checked += 1;
			for line in fs::read_to_string(&path).unwrap().lines() {
				// A commented example is a value in waiting; read it the same way
				let line = line.trim().trim_start_matches('#').trim();
				let Some((key, value)) = line.split_once('=') else {
					continue;
				};
				if !key.trim().ends_with("MEDIA_XACCEL") {
					continue;
				}
				named += 1;
				let value = value.trim().trim_matches('"').trim_matches('\'');
				assert_eq!(
					value,
					PREFIX,
					"{} sets {} to '{value}'. nginx declares {PREFIX} and nothing \
					 else \u{2014} a different prefix is a 404 on every download, \
					 with nothing in either log to say so.",
					path.display(),
					key.trim()
				);
			}
		}
	}
	assert!(
		checked > 5,
		"only {checked} config files were read; the walk \
		has drifted and this test is asserting nothing"
	);
	// The other end of the same handshake: the renderer has to keep
	// declaring the prefix the configs are allowed to name.
	let renderer = read("scripts/nginx.nu");
	for location in ["/_media/original/", "/_media/cache/"] {
		assert!(
			renderer.contains(location),
			"scripts/nginx.nu no longer declares {location}. Either the offload \
			 prefix moved and config/ wasn't told (named in {named} place(s)), or \
			 the internal locations went away and MEDIA_XACCEL is now unusable."
		);
	}
}

/// The front door's routing table (`routing.rs`) is *generated from the
/// table* (`build.rs`), so a page or a service added there reaches the
/// door without anyone editing Rust. This reads the generated source back
/// against a fresh parse of `config/routes.toml` — the cheapest proof
/// that the generation happened, and that it carried everything.
///
/// This is the successor to the regression test for the bug where
/// `/chunk` 404'd on a deployed box: the door's decision table (redirects
/// included) is now unit-tested in `src/web.rs`, and this test pins that
/// the *inputs* to those decisions come from the table.
#[test]
fn the_front_doors_routing_table_comes_from_the_table() {
	let generated = include_str!(concat!(env!("OUT_DIR"), "/routing.rs"));
	let routes = routes();
	let front = routes["front"].as_table().unwrap();
	let slepau = routes["slepau"].as_table().unwrap();

	// The door's own document root
	let root = front["root"].as_str().unwrap();
	assert!(
		generated.contains(&format!("pub static FRONT_ROOT: &str = {root:?};")),
		"the door's root should be the table's [front].root"
	);

	for name in front["slepau"].as_array().unwrap() {
		let name = name.as_str().unwrap();
		let svc = slepau.get(name).and_then(|s| s.as_table()).unwrap();

		assert!(
			generated.contains(&format!("name: {name:?}")),
			"the door doesn't carry {name}"
		);

		// Every page, in the path shape (`/<svc>` spliced into the matcher)
		if let Some(pages) = svc.get("pages").and_then(|p| p.as_table()) {
			for (matcher, file) in pages {
				let file = file.as_str().unwrap();
				let (exact, path) = if let Some(p) = matcher.strip_prefix("= ") {
					if p == "/" {
						(true, format!("/{name}/"))
					} else {
						(true, format!("/{name}{p}"))
					}
				} else if let Some(p) = matcher.strip_prefix("~ ^") {
					(false, format!("/{name}{p}"))
				} else {
					panic!("routes.toml: unknown page matcher '{matcher}'")
				};
				assert!(
					generated.contains(&format!(
						"Page {{ exact: {exact}, path: {path:?}, file: {file:?} }}"
					)),
					"the door is missing {name}'s page {path} -> {file}"
				);
			}
		}

		// `root_redirect`, e.g. vreji's `/vreji/` -> `/vreji/app`
		if let Some(redirect) = svc.get("root_redirect").and_then(toml::Value::as_str) {
			assert!(
				generated.contains(&format!("root_redirect: Some({redirect:?})")),
				"the door is missing {name}'s root_redirect"
			);
		}
	}

	// The guest face: [front].public, proxied with nothing stripped
	if let Some(public) = front.get("public").and_then(|p| p.as_table()) {
		for (path, service) in public {
			let service = service.as_str().unwrap();
			assert!(
				generated.contains(&format!("({path:?}, {service:?})")),
				"the door is missing the public route {path} -> {service}"
			);
		}
	}

	// The node's own routes — the wire and the universal link. These have no
	// slepau behind them: the placement doc decides where they go, which is
	// why nginx proxies them here instead of rendering the rule twice.
	for (key, name) in [
		("fed_stream", "FED_STREAM"),
		("x", "X"),
		("x_local", "X_LOCAL"),
		// The blob plane: where a holder pulls bytes from and where a claim
		// lands. Same story — the doc decides who holds what, so the door
		// answers and nothing is rendered twice.
		("blob", "BLOB"),
		("holds", "HOLDS"),
		("claim", "CLAIM"),
		// …and entry union, on the same door for the same reason: who holds a
		// dataset's pen is the doc's runtime answer.
		("union", "UNION"),
	] {
		let value = front
			.get(key)
			.and_then(toml::Value::as_str)
			.unwrap_or_else(|| panic!("routes.toml: [front].{key} must be a string"));
		assert!(
			generated.contains(&format!("pub static {name}: &str = {value:?};")),
			"the door is missing [front].{key} = {value}"
		);
	}
}

/// **Both doors answer the node's own routes identically.**
///
/// `/fed/stream`, `/x/` and the four node-plane paths are decided from the
/// placement doc, which is runtime state — an nginx lane cannot render any
/// of those rules, so it proxies them to the binary's own door and decides
/// nothing. If a lane ever stopped doing that, a federated box behind nginx
/// would answer a peer's knock with a 404, its universal links would 404,
/// and a heal looking for the bytes of a blob would be told nobody holds
/// them — on exactly the deployments where those matter most.
///
/// The blob half of this is not hypothetical: it shipped broken. A box that
/// advertises its own `[web].port` served blobs fine, and a box that
/// advertises an nginx address (which is what `scripts/fed.nu`'s ceremony
/// writes) 404'd every pull. Same binary, same doc, different door.
#[test]
fn every_nginx_lane_hands_the_nodes_own_routes_to_the_node() {
	let routes = routes();
	let front = routes["front"].as_table().unwrap();
	let renderer = fs::read_to_string(repo("scripts/nginx.nu"))
		.expect("scripts/nginx.nu should be readable");

	for key in ["fed_stream", "x", "blob", "holds", "claim", "union"] {
		assert!(
			front.contains_key(key),
			"config/routes.toml: [front].{key} is the node's own route; both the \
			 renderer and build.rs read it from there"
		);
		assert!(
			renderer.contains(&format!("get -o {key}"))
				|| renderer.contains(&format!("\"{key}\"")),
			"scripts/nginx.nu never reads [front].{key}, so the nginx lanes would \
			 404 a route the binary's own door answers"
		);
	}
	// …and it proxies them to the node's listener, not to a slepau's.
	assert!(
		renderer.contains("$ctx.routes.web.port + $ctx.offset"),
		"the node's routes have to reach [web].port — no slepau has ever heard \
		 of /fed/stream"
	);
	// A blob may be 128 MiB (`blob::BLOB_MAX_BYTES`) and this door is a TLS
	// terminator, never the path the bytes are *supposed* to take. Proxy
	// buffering spools an upstream response to a temp file on the way past —
	// on a family box, onto the same disk the pool lives on — which turns the
	// relay we tolerate into the middleman the design refuses. The settings
	// live in one reviewable part rather than inline, so this checks the part
	// exists, says no, and is what the blob locations include.
	let part = fs::read_to_string(repo("config/nginx/parts/blob.part")).expect(
		"config/nginx/parts/blob.part should exist — the blob plane's proxy settings",
	);
	assert!(
		part.contains("proxy_buffering off;"),
		"config/nginx/parts/blob.part must turn proxy buffering off: blobs never \
		 flow through a middleman, and a middleman that also spools them onto \
		 the pool's disk is the worst version of one"
	);
	assert!(
		renderer.contains("sites/blob.part"),
		"the blob locations have to include sites/blob.part, or the deliberate \
		 buffering answer above is a file nothing reads"
	);
}

#[test]
fn prod_carries_the_same_prefixes_dev_does() {
	// A config that scopes the dev lane and not the release one is worse
	// than no scoping at all: the failure only shows up in production.
	let dev = read_env("config/talebox/dev.toml");
	let prod = read_env("config/talebox/prod.toml");
	for key in dev.keys() {
		// URLs are the one thing that legitimately differ: prod's come
		// from the deployment's own env, dev's are localhost
		if key.ends_with("_URL") {
			continue;
		}
		// The optional slepau aren't in a release build
		if key.starts_with("SAMN_") || key.starts_with("ZARCI_") {
			continue;
		}
		assert!(
			prod.contains_key(key),
			"config/talebox/prod.toml is missing {key}"
		);
	}
}

// ── the settings table, and the two files that name the same registry ──────
//
// `config/knobs.toml` is the list of what is a setting (docs/auth_super.md,
// §9) and `config/claims.toml` the list of what a person's token may carry
// (§11). Both cross Rust and the screens, both hold a default the code no
// longer holds, and both name the assistant's tool registry — which lives a
// third time, in tavla. Three lists is two chances to drift, so the drift is
// a failing test rather than a keeper's afternoon.

/// Every tool tavla actually has, minus the shell.
///
/// `execute` is deliberately not a tool anybody toggles: it is
/// `assistant.shell`, and a super's turn (docs/auth_super.md, §10).
fn tavla_tools() -> BTreeSet<String> {
	read("slepau/tavla/src/tools/mod.rs")
		.lines()
		.filter_map(|line| line.trim().strip_prefix("name: \""))
		.filter_map(|rest| rest.split('"').next())
		.filter(|name| *name != "execute")
		.map(str::to_owned)
		.collect()
}

/// The `options` of one `set_of` in one of the two schema files.
fn options_of(file: &str, knob: &str) -> BTreeSet<String> {
	let text = read(file);
	let at = text
		.find(&format!("name = \"{knob}\""))
		.unwrap_or_else(|| panic!("{file} should declare {knob}"));
	let rest = &text[at..];
	let open = rest
		.find("options = [")
		.unwrap_or_else(|| panic!("{file}'s {knob} should offer options"));
	let close = rest[open..]
		.find("\n]")
		.unwrap_or_else(|| panic!("{file}'s {knob} options should close"));
	rest[open..open + close]
		.lines()
		.filter_map(|line| line.trim().strip_prefix("{ name = \""))
		.filter_map(|rest| rest.split('"').next())
		.map(str::to_owned)
		.collect()
}

/// **One registry, named in three files.** A tool added to tavla and not to
/// the two tables is a tool no keeper can turn off and no parent can take
/// away from a kid; a name in a table that tavla doesn't have is a toggle
/// that does nothing. Both are silent, so both fail here.
#[test]
fn the_tool_registry_is_the_same_list_in_all_three_places() {
	let tavla = tavla_tools();
	assert!(!tavla.is_empty(), "the registry should have been readable");

	let boxes = options_of("config/knobs.toml", "assistant.tools");
	assert_eq!(
		boxes, tavla,
		"config/knobs.toml's assistant.tools and tavla's TOOLS have drifted"
	);

	let people = options_of("config/claims.toml", "tools");
	assert_eq!(
		people, tavla,
		"config/claims.toml's tools and tavla's TOOLS have drifted"
	);

	// The shell is not a toggle in either list — it has its own knob, its
	// own confirm, and a gate no whitelist can open.
	assert!(!boxes.contains("execute") && !people.contains("execute"));
}

/// **Every grant the code names is a grant somebody can give.** A `CAP_*`
/// const with no row in `config/claims.toml` is a capability that exists in
/// Rust and on no screen — which is how `status:read` sat un-grantable
/// behind an admin's ambient short-circuit for a year.
#[test]
fn every_cap_the_code_names_is_an_option_on_the_claims_control() {
	let named: BTreeSet<String> = read("slepau/auth/src/lib.rs")
		.lines()
		.filter_map(|line| line.trim().strip_prefix("pub const CAP_"))
		.filter_map(|rest| rest.split_once("= \""))
		.filter_map(|(_, v)| v.split('"').next())
		.map(str::to_owned)
		.collect();
	assert!(!named.is_empty(), "the caps should have been readable");

	let offered = options_of("config/claims.toml", "caps");
	assert_eq!(
		offered, named,
		"config/claims.toml's caps and auth's CAP_* consts have drifted"
	);
}

/// **A knob's installer aliases are aliases, not a second reader.** Once a
/// name is a setting, the code reads it by its knob name; a service still
/// reaching for the env spelling would be a box where the settings page
/// saves a value nothing obeys.
///
/// The shipped configs keep naming them — that is the whole point of an
/// alias — so this checks the *readers*, not the configs.
#[test]
fn nothing_still_reads_a_lifted_setting_by_its_env_name() {
	let aliases: BTreeSet<String> = read("config/knobs.toml")
		.lines()
		.filter_map(|line| line.trim().strip_prefix("env = ["))
		.flat_map(|rest| {
			rest
				.trim_end_matches(']')
				.split(',')
				.map(|v| v.trim().trim_matches('"').to_owned())
				.collect::<Vec<_>>()
		})
		.filter(|v| !v.is_empty())
		.collect();
	assert!(!aliases.is_empty(), "the aliases should have been readable");

	// Where a lifted name may still legitimately appear: `common::knobs`
	// resolves through them (that IS the alias mechanism), and the shipped
	// configs and this audit name them as strings.
	let allowed = [
		"common/src/knobs.rs",
		"config/",
		"slepau/talebox/tests/it/config_audit.rs",
	];

	let mut still: Vec<String> = vec![];
	for (path, text) in crate::audit::rust_sources() {
		if allowed.iter().any(|ok| path.contains(ok)) {
			continue;
		}
		for alias in &aliases {
			// Exactly the read shapes, so a name merely *mentioned* — in a
			// comment, in a test's fixture — is not mistaken for a read:
			// `var("NAME")` covers `env::var` and each service's own helper,
			// and `, "NAME")` covers `Conf::var(SERVICE, "NAME")`.
			for shape in [format!("var(\"{alias}\")"), format!(", \"{alias}\")")] {
				if text.contains(&shape) {
					still.push(format!("{path} still reads {alias}"));
					break;
				}
			}
		}
	}
	assert!(
		still.is_empty(),
		"a lifted setting is read by its knob name, never its env spelling:\n{}",
		still.join("\n")
	);
}
