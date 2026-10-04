//! The one binary's config collisions, pinned.
//!
//! The one binary means one env, and the risk was named before it was
//! built (`docs/talebox_release.md`): audit for name clashes. The audit's
//! resolution is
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
	collections::{BTreeMap, BTreeSet, HashMap},
	fs,
};

use common::conf::Conf;

// One repo/read pair for every audit suite — docs/dedup_2026-08-30.md 2.20.
use crate::{
	audit::{read, repo},
	node,
};

/// **The services `serve::carried` builds with no optional feature on** —
/// the always-carried core, `serve::carried` filtered to the services
/// `config/routes.toml` does not mark `optional`. The shipped config files
/// are about these; an optional service's socket belongs to the lane that
/// turns its feature on.
///
/// This used to be a hand-written `const CARRIED: [&str; 5]` — a second copy
/// of the one table (`audit/dedup_pool_spine.md` §11).
fn always_carried() -> Vec<&'static str> {
	let table = routes();
	let slepau = table["slepau"].as_table().unwrap();
	talebox::serve::carried()
		.into_iter()
		.map(|carried| carried.name)
		.filter(|name| {
			!slepau
				.get(*name)
				.and_then(|svc| svc.get("optional"))
				.and_then(toml::Value::as_bool)
				.unwrap_or(false)
		})
		.collect()
}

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

/// Every value that is a *file or a port* — i.e. every one where two
/// services holding the same one is data loss or a failed bind, rather
/// than a setting they are both meant to agree on.
///
/// These are the [`Conf`]'s own fields, not the environment's: a box's
/// paths are its home plus a name and a dataset is the service's own name,
/// so the socket is the only one an env can still move. The rest are here
/// because "no two carried services share a file" is the claim the one
/// binary rests on, and checking it costs four strings.
fn per_service(conf: &Conf) -> Vec<(&'static str, String)> {
	vec![
		("spine", conf.spine_path.to_string_lossy().into_owned()),
		("savefile", conf.db_path.clone()),
		("dataset", conf.pool_dataset.to_owned()),
		("socket", conf.socket.to_string()),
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
	for service in always_carried() {
		let conf = carried(service, &env);
		for (name, value) in per_service(&conf) {
			if let Some(other) = seen.insert((name, value.clone()), service) {
				panic!(
					"config/talebox/dev.toml: {other} and {service} would both \
					 use one {name}='{value}'. One process is one env \
					 \u{2014} no two carried services can share a {name}."
				);
			}
		}
	}

	// And the datasets specifically, which is what the pool keys on: two
	// services sealing into one dataset would overwrite each other's
	// snapshots inside the one pool.
	assert_eq!(carried("auth", &env).pool_dataset, "auth");
	assert_eq!(carried("chunk", &env).pool_dataset, "chunk");
	// …and kurji's too, since the dataset rename of 2026-09-11: the file
	// and the dataset moved together under the clean-install rule (no box in
	// the field holds heads under `media` to orphan; docs/persistence.md
	// keeps the naming record).
	assert_eq!(carried("kurji", &env).pool_dataset, "kurji");
	// tavla's `Conf` has no DB_PATH for a derivation to read, so this name
	// was once the whole fix: unsaid, it answered `db` and would share the
	// one pool with any other fallback (docs/family_services.md, tavla's
	// built note).
	assert_eq!(carried("tavla", &env).pool_dataset, "tavla");

	// **And each one is settled by the code now, not by the file** (D4).
	// The dataset used to be derived from `DB_PATH`'s filename — identity
	// for the most durable data a box holds, hanging off the spelling of a
	// file first boot renames to `.imported` and never opens again — and
	// then it was a `{SVC}_POOL_DATASET` line a config could disagree with.
	// `Conf::pool_dataset` is a `&'static str` whose only value is the
	// service's name, so there is no name left to get wrong.
	for service in always_carried() {
		assert_eq!(
			carried(service, &env).pool_dataset,
			service,
			"{service}'s dataset is the service's own name"
		);
	}
}

#[test]
fn the_home_is_one_folder_for_the_box() {
	// The claim M3 inherited was "dataset names are already distinct, so the
	// one binary collapses five pools into a single POOL_FOLDER with a
	// config change and nothing else." The home went further: there is no
	// pool folder to set, because a box's filesystem is one home
	// (`pool/src/home.rs::home`) and the pool, every spine, key and registry
	// is that home plus a name (docs/data_dir.md). So the claim is now
	// "exactly one home is named, and the shared lane file is where" —
	// verified by there being no second copy anywhere.
	let shared = read_env("config/dev.toml");
	assert!(
		shared.contains_key("TALEBOX_DATA"),
		"config/dev.toml names the lane's one home"
	);
	for service in ["auth", "chunk", "kurji", "tavla", "vreji", "samn", "zarci"] {
		let per = read_env(&format!("config/{service}/dev.toml"));
		assert!(
			!per.contains_key("TALEBOX_DATA"),
			"config/{service}/dev.toml names a home of its own; a per-service \
			 home is a second box, and the one binary would write two."
		);
	}
	let node = read_env("config/talebox/dev.toml");
	assert!(
		!node.contains_key("TALEBOX_DATA"),
		"and the node inherits the lane's home rather than naming its own"
	);
	for service in always_carried() {
		assert!(
			!node.contains_key(&format!("{}_TALEBOX_DATA", service.to_uppercase())),
			"one home per box, not per service"
		);
	}
}

/// **`DB_INIT` is gone**, and this is what keeps it gone.
///
/// It was the last unprefixed per-service name: one URL in one env, and
/// the plain recovery ladder short-circuited for *every* carried service at
/// once. Worse than the collision, its body had been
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

/// **The three tables that say which services the node carries agree.**
///
/// A service is carried by the shipped node if `serve::carried` builds it:
/// the five the binary always builds, plus the optional ones whose cargo
/// feature the release turns on. That set is stated a second time as
/// `config/routes.toml`'s `node = true` markers — what `scripts/stack.nu`
/// reads for every lane's env — and a third as the feature list
/// `scripts/build.nu`'s `NODE_FEATURES` names. The last drift is recorded in
/// `scripts/stack.nu`: a lane that omitted a carried service set no socket,
/// the binary fell back to the compiled-in `:4000`, and two boxes fought
/// over the front door. This cell makes the next drift a red test instead of
/// a release.
///
/// A test that *reads* the files is fine — `routes.toml` already crosses
/// nu↔Rust and `build.rs` generates from it; a test that *copies* the table
/// is not.
#[test]
fn the_node_markers_the_build_features_and_carried_agree() {
	let table = routes();
	let slepau = table["slepau"].as_table().unwrap();

	// The routing table's markers: `node = true` is "the one binary carries
	// this slepau".
	let marked: BTreeSet<&str> = slepau
		.iter()
		.filter(|(_, svc)| {
			svc
				.get("node")
				.and_then(toml::Value::as_bool)
				.unwrap_or(false)
		})
		.map(|(name, _)| name.as_str())
		.collect();

	// The release's feature list, read from the one place it is written.
	let features: BTreeSet<String> = read("scripts/build.nu")
		.lines()
		.find_map(|line| {
			line
				.trim()
				.strip_prefix("export const NODE_FEATURES")
				.and_then(|rest| rest.split_once('='))
				.and_then(|(_, rest)| rest.split_once('"'))
				.and_then(|(_, rest)| rest.split_once('"'))
				.map(|(list, _)| list)
		})
		.unwrap_or_else(|| {
			panic!("scripts/build.nu should export NODE_FEATURES = \"feature,…\"")
		})
		.split(',')
		.map(str::trim)
		.filter(|feature| !feature.is_empty())
		.map(str::to_owned)
		.collect();

	// What the shipped node carries: the always-core `carried` builds, plus
	// every optional slepau whose feature `NODE_FEATURES` names. The optional
	// services `carried` builds *here* come off NODE_FEATURES, not off this
	// test build — a bare `cargo nextest -p talebox` compiles lanli and progra
	// out, and the release compiles them in.
	let core: BTreeSet<&str> = always_carried().into_iter().collect();
	let shipped: BTreeSet<&str> = core
		.iter()
		.copied()
		.chain(
			features
				.iter()
				.filter(|feature| slepau.contains_key(feature.as_str()))
				.map(String::as_str),
		)
		.collect();

	assert_eq!(
		marked, shipped,
		"config/routes.toml's `node = true` markers and scripts/build.nu's \
		 NODE_FEATURES disagree with serve::carried() about what the node \
		 carries: marked {marked:?}, carried-and-shipped {shipped:?}. A service \
		 the build carries and the table doesn't route (or the other way round) \
		 boots on a fallback socket or 404s its own page."
	);

	// **The dataset a service seals under is the routing table's own name**
	// (`audit/dedup_pool_spine.md` §11): the pool directory is a fact two
	// tables share — `common::conf::SEALS` (the ceremony picker's list) and
	// `Conf::pool_dataset`. `SERVICE_DEFAULTS.stem` used to spell it a third
	// time; the redesign made it the service's own name, and this pins the
	// two that are left.
	for name in &marked {
		assert!(
			common::conf::SERVICES.contains(name),
			"config/routes.toml marks `{name}` node = true, but it is no slepau \
			 (common::conf::SERVICES) — its dataset name would be a directory \
			 nothing else knows."
		);
	}
	for dataset in common::conf::SEALS {
		assert!(
			common::conf::SERVICES.contains(&dataset),
			"common::conf::SEALS names `{dataset}`, which is no slepau"
		);
		assert_eq!(
			Conf::of(dataset).pool_dataset,
			dataset,
			"`{dataset}` seals into a pool dataset named `{}` — the name the \
			 routing table, the build and the ceremony picker all call it is \
			 `{dataset}`.",
			Conf::of(dataset).pool_dataset
		);
	}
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
			// TALEBOX_WEB_SOCKET is checked below.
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

/// TOML has no includes, so the value tavla and the one-binary config must
/// agree on is copied by hand into both; this pins it per lane so the copy
/// can't drift (docs/dedup_2026-08-30.md 3.5).
///
/// **The model endpoints used to be here** — `UPSTREAM_URL`,
/// `UPSTREAM_SMALL_URL`, `IMAGE_GEN_URL` — and are not any more: which row
/// answers which job is the keeper's Models list (`common::models::ask`,
/// `config/knobs.toml`), so there is nothing left to copy.
#[test]
fn the_one_binary_carries_tavlas_own_box() {
	for lane in ["dev", "prod"] {
		let tavla = read_env(&format!("config/tavla/{lane}.toml"));
		let node = read_env(&format!("config/talebox/{lane}.toml"));
		// `POOL_DATASET`/`TAVLA_POOL_DATASET` used to be the second pair here,
		// copied by hand into both files. There is nothing to copy any more:
		// the dataset is the service's own name (`Conf::pool_dataset`), so a
		// config that says otherwise says nothing.
		{
			let (theirs, ours) = ("KURJI_SOCKET", "KURJI_SOCKET");
			assert_eq!(
				node.get(ours),
				tavla.get(theirs),
				"config/talebox/{lane}.toml's {ours} and config/tavla/{lane}.toml's \
				{theirs} are one value copied twice; they have to say the same thing."
			);
		}
	}
}

/// **The retired path names — empty, and the mechanism kept.**
///
/// The shipped configs are another lane's, and a harness that quietly dropped
/// lines out of them would be two lanes editing one file. So this list was the
/// audit saying "yes, I see them, they are on their way out" rather than a
/// hole in the check: each row had to still be in the shipped file and still
/// be absent from the table, so the day the config lane landed, this failed
/// and the row went with it. That day came (2026-10-04): the home-relative
/// redesign landed, `config/talebox/dev.toml` names no path at all — a box's
/// filesystem is its home (`common::home`), and a service's spine, its
/// savefile, its folders, the one pool and the one log are that home plus a
/// name — and every row went with it. The list stays empty so the next name of
/// that shape has the place it goes, and the two directions below keep
/// checking it.
const RETIRED: [&str; 0] = [];

/// The harness's one env table (`node::env_for`) against the shipped
/// `config/talebox/dev.toml` — the guard docs/dedup_2026-08-30.md 1.1 asks
/// for. A key renamed or a slepau added in the shipped config now fails
/// here instead of silently leaving a test lane on a default socket.
#[test]
fn the_harness_env_table_tracks_the_shipped_config() {
	let dev = read_env("config/talebox/dev.toml");
	let ports = node::Ports {
		auth: 1,
		chunk: 2,
		kurji: 3,
		tavla: 4,
		vreji: 5,
		lanli: 6,
		progra: 7,
		web: 8,
	};
	let table: BTreeSet<String> = node::env_for(std::path::Path::new("/x"), &ports)
		.into_iter()
		.map(|(key, _)| key)
		.collect();

	// Shipped → harness. Two deliberate gaps: `URL` keys (the suites dial
	// sockets directly, and a test box must never inherit the dev lane's
	// addresses), and the optional slepau this lane never builds.
	let optional = ["SAMN_", "ZARCI_"];
	for key in dev.keys() {
		if key.contains("URL")
			|| optional.iter().any(|p| key.starts_with(p))
			|| RETIRED.contains(&key.as_str())
		{
			continue;
		}
		assert!(
			table.contains(key),
			"config/talebox/dev.toml sets {key} and node::env_for doesn't — a box \
			the harness boots would run that name on its default value. Add it \
			to the table."
		);
	}

	// …and the exclusion is a list of names that are really there and really
	// unread. The day the config lane takes one out, this fails and the row
	// goes with it — which is the whole reason it is a list here and not
	// silence.
	for name in RETIRED {
		assert!(
			dev.contains_key(name),
			"config/talebox/dev.toml no longer sets {name} — the config lane \
			 has landed; take the row out of RETIRED."
		);
		assert!(
			!table.contains(name),
			"node::env_for sets {name} and RETIRED calls it retired: pick one."
		);
	}

	// Harness → shipped, for the per-service names: a key the harness sets
	// that the shipped config dropped or renamed is the same drift, mirrored.
	for key in &table {
		if always_carried()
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
/// commented it out; `common::http::static_routes` was an empty router,
/// and the module went with it), pointing at `web/dist/web` — a Parcel
/// target that has never existed.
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
/// Some names make the shipped code cheaper on purpose, and every one of
/// them is set by `tests/it/node/mod.rs` and by nothing else:
///
/// - `ARGON2_LIGHT` — argon2 at the cheapest legal parameters, so a suite
///   about sockets doesn't pay a second per box for a password hash. In a
///   shipped config it is a family's passwords hashed at m=8 KiB, t=1: not
///   a slow login, an unprotected one.
/// - `TALEBOX_JOIN_POLL_MS` — the joiner's poll cadence. Harmless
///   comparatively, and still nothing a config should decide.
/// - `POOL_FLIP_CRASH_AFTER`, `MEDIA_SPINE_KILL_DIR` — the two that make a
///   process die mid-write, so the heal and the recovery can be proved.
///
/// A knob that can be turned on by a file somebody copies is not a test
/// knob; it is a setting. This is what keeps it from becoming one. Every
/// file under `config/`, not just the ones the node loads: a name that
/// appears anywhere in there is a name somebody will paste, and a commented
/// example is a value in waiting.
///
/// The list is `config/names.toml`'s `scope = "test"` rows rather than two
/// names typed here, so a test knob added later is covered the day it is
/// declared — which is the day the schema check starts requiring it to be.
/// The declaration files themselves are skipped: they say what these names
/// *are*, which is the opposite of setting one.
#[test]
fn no_shipped_config_can_turn_a_test_knob_on() {
	let knobs: Vec<&str> = common::conf::names()
		.iter()
		.filter(|n| n.scope == common::conf::Scope::Test)
		.map(|n| n.name.as_str())
		.collect();
	assert!(knobs.len() >= 2, "the test knobs should have been readable");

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
			// The schemas declare; the environments set. `names.toml` has to
			// name every test knob — that is what makes this list right.
			let name = path.file_name().unwrap_or_default().to_string_lossy();
			if matches!(name.as_ref(), "names.toml" | "knobs.toml" | "claims.toml") {
				continue;
			}
			checked += 1;
			let text = fs::read_to_string(&path).unwrap();
			for knob in &knobs {
				assert!(
					!text.contains(knob),
					"{} names {knob}. It is set by the test harness and by nothing \
					else \u{2014} see config/names.toml's scope = \"test\" rows.",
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
	// slepau behind them: the record decides where they go, which is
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
		// The pair page: the URL a scanned code carries, public and rendered
		// from the record. A lane that never proxied it would 404 a camera.
		("pair", "PAIR"),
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
/// record, which is runtime state — an nginx lane cannot render any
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

/// Every installer spelling `config/knobs.toml` says a knob shadows.
///
/// These are declared *there* and not in `config/names.toml`: a lifted
/// setting's value belongs to the knob, and the env names live on only as
/// aliases. The schema check below reads both lists for exactly that reason.
fn knob_aliases() -> BTreeSet<String> {
	read("config/knobs.toml")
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

/// **The picture styles are one list too.** `config/claims.toml`'s `style`
/// options are the styles tavla gates `gen_image` by (its
/// `pub const ADULT_STYLE_*` names, read by the schema gate and by the
/// coercion in the runner). An option nobody can pick is a toggle that does
/// nothing; a style with no option is a picture nobody can be granted.
#[test]
fn the_adult_styles_are_the_same_list_in_both_places() {
	let named: BTreeSet<String> = read("slepau/tavla/src/tools/gen_image.rs")
		.lines()
		.filter_map(|line| line.trim().strip_prefix("pub const ADULT_STYLE_"))
		.filter_map(|rest| rest.split_once("= \""))
		.filter_map(|(_, v)| v.split('"').next())
		.map(str::to_owned)
		.collect();
	assert!(
		!named.is_empty(),
		"the adult styles should have been readable"
	);

	let offered = options_of("config/claims.toml", "style");
	assert_eq!(
		offered, named,
		"config/claims.toml's style options and tavla's adult styles have drifted"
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
	let aliases = knob_aliases();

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

// ── the schema check ───────────────────────────────────────────────────────
//
// `config/names.toml` is the list of what is configuration, `config/knobs.toml`
// the list of what is a setting. Between them they explain every name a box
// may be handed, and these three tests are what makes that a fact rather than
// an intention — in both directions, because dead config and unread config are
// the same bug seen from two ends.
//
// This is the successor to policing dead names by hand. `WEB_DIST` and
// `DB_INIT` keep their own tests above: those pin *why* each one is gone, in
// prose a schema can't carry, and a check that catches a class is no reason to
// forget the two instances that cost the most.

/// Every shipped config that is an environment — `KEY="value"` lines, the
/// shape `open … | load-env` reads. The tables beside them (`knobs.toml`,
/// `claims.toml`, `regex.toml`, `routes.toml`, `names.toml`) are schemas,
/// not environments, and nothing loads them into a process.
fn env_files() -> Vec<String> {
	let mut files = vec![
		"config/dev.toml".to_owned(),
		"config/prod.toml".to_owned(),
		"config/talebox/dev.toml".to_owned(),
		"config/talebox/prod.toml".to_owned(),
	];
	for service in common::conf::SERVICES {
		for lane in ["dev", "prod"] {
			let rest = format!("config/{service}/{lane}.toml");
			if repo(&rest).is_file() {
				files.push(rest);
			}
		}
	}
	files
}

/// **A config key nothing declares is refused.**
///
/// The failure this closes is `WEB_DIST`: six shipped configs named it, no
/// slepau had read it in years, and it pointed at a Parcel target that never
/// existed. Nothing failed while that was true — unread config reads like a
/// fact, which is what makes it worse than no config at all. A hand-written
/// test caught that one name once somebody noticed; this catches the class.
///
/// A key passes if `common::conf::declared_key` resolves it (whole, or as
/// `{SERVICE}_{NAME}` over a declared name) or if it is an installer
/// spelling `config/knobs.toml` says a knob shadows. Nothing else.
#[test]
fn every_shipped_config_key_is_declared_somewhere() {
	let aliases = knob_aliases();
	let alias = |key: &str| {
		aliases.contains(key)
			|| key.split_once('_').is_some_and(|(prefix, rest)| {
				common::conf::SERVICES
					.iter()
					.any(|s| s.eq_ignore_ascii_case(prefix))
					&& aliases.contains(rest)
			})
	};

	let mut undeclared: Vec<String> = vec![];
	let mut checked = 0;
	for rest in env_files() {
		for key in read_env(&rest).keys() {
			checked += 1;
			if common::conf::declared_key(key).is_none() && !alias(key) {
				undeclared.push(format!("{rest} sets {key}"));
			}
		}
	}
	// A floor, not a count: its job is to catch a walk that has stopped
	// finding things. It sat at 100 while the per-path names were still
	// shipped; the home-relative migration deleted about sixty of them (a
	// box's paths are its home plus a name now, docs/data_dir.md), so it
	// sits just under what is left.
	assert!(
		checked > 50,
		"only {checked} keys were read; the walk has drifted and this test is \
		 asserting nothing"
	);
	assert!(
		undeclared.is_empty(),
		"config nothing reads is worse than no config \u{2014} it reads like a \
		 fact. Declare the name in config/names.toml (or as a knob's `env` \
		 alias in config/knobs.toml), or delete the line:\n{}",
		undeclared.join("\n")
	);
}

/// **…and a declared name nothing reads is refused too.**
///
/// The same bug from the other end: a name stops being read, the declaration
/// stays, and the table starts lying about what a box does with its config.
/// A table that is allowed to keep names nothing reads is a table nobody can
/// trust to answer "what does this box actually look at".
///
/// Shipped sources only. `config/names.toml` deliberately holds no
/// harness-only name (`IT_*`, `MATRIX_*`, the blind-anchor sidecars), so a
/// declaration that only a test reads is a declaration that has gone stale.
#[test]
fn every_declared_name_is_a_name_something_reads() {
	let shipped: String = crate::audit::rust_sources()
		.into_iter()
		.filter(|(path, _)| {
			!path.contains("/tests/")
				&& !path.ends_with("tests.rs")
				&& !path.ends_with("test_env.rs")
		})
		.map(|(_, text)| text)
		.collect();
	assert!(
		shipped.len() > 100_000,
		"the sources should have been readable"
	);

	let unread: Vec<&str> = common::conf::names()
		.iter()
		.map(|name| name.name.as_str())
		.filter(|name| !shipped.contains(&format!("\"{name}\"")))
		.collect();
	assert!(
		unread.is_empty(),
		"config/names.toml declares {unread:?}, which no shipped source reads. \
		 A declaration nothing reads is the same lie as config nothing reads \
		 \u{2014} take the row out, or find where the read went."
	);
}

/// **A name read by shipped code and declared nowhere is refused.**
///
/// The two directions above both start from a table: a config key must be
/// declared ([`every_shipped_config_key_is_declared_somewhere`]) and a
/// declared name must be read ([`every_declared_name_is_a_name_something_reads`]).
/// Neither catches the leak this closes — a name *read* by shipped code that no
/// table knows. That is how `config/names.toml` stopped being "every env name
/// this repo reads": `TALEBOX_DIRECTORY`, `DACRU_FRESH_MS`, the
/// `TALEBOX_HEAL_*` family, `TALEBOX_CLAIM_MAX_BYTES` and a `LASNA_*` that
/// skipped the list were all read and undeclared, and nothing failed.
///
/// A name passes if `config/names.toml` declares it — whole, or as
/// `{SERVICE}_{NAME}` over a declared name, which is the same rule
/// [`every_shipped_config_key_is_declared_somewhere`] applies to the shipped
/// files (`AUTH_SOCKET` is `SOCKET` for auth, `common/src/conf.rs`) — or if
/// it is in [`NOT_CONFIGURATION`] with a reason. Nothing else — and the
/// reason is the point, because a name that is read and not configuration is
/// a decision somebody made, not an absence nobody noticed.
///
/// Two holes, both named rather than hidden: a name bound to a local before the
/// read (`let key = "…"; env::var(key)`, which the `IT_*`/`MATRIX_*` harnesses
/// do with names only they read) and a new wrapper whose name nobody added to
/// [`READ_HELPERS`].
#[test]
fn every_env_name_shipped_code_reads_is_declared() {
	let roots = [
		"common/",
		"pool/",
		"client/",
		"dacru/",
		"slepau/",
		"app/src-tauri/",
	];
	let excluded: HashMap<&str, &str> = NOT_CONFIGURATION.into_iter().collect();
	let declared: BTreeSet<&str> = common::conf::names()
		.iter()
		.map(|name| name.name.as_str())
		.collect();

	let mut reads: BTreeMap<String, String> = BTreeMap::new();
	let mut sites = 0;
	for (path, text) in crate::audit::rust_sources() {
		if !roots.iter().any(|root| path.starts_with(root)) {
			continue;
		}
		for name in read_names(&text) {
			sites += 1;
			reads.entry(name).or_insert_with(|| path.clone());
		}
	}
	// A floor, not a count: its job is to catch a walk that has stopped
	// finding things — a `roots` entry that no longer matches, a helper whose
	// call site moved — not to pin today's number. It was `150`/`100` while
	// the per-path names were still read; the migration retired about
	// twenty-five of them (a box's paths are its home plus a name now), so it
	// sits just under what is left.
	assert!(
		sites > 140 && reads.len() > 95,
		"only {sites} reads over {} names were found; the walk has drifted \
		 and this test is asserting nothing",
		reads.len()
	);

	// An exclusion that nothing reads, or that the table also declares, is
	// this file's own lie — the list is only worth having if it is true.
	for (name, reason) in NOT_CONFIGURATION {
		assert!(
			reads.contains_key(name),
			"config_audit excludes {name} ({reason}), but no shipped source \
			 reads it any more \u{2014} take the entry out"
		);
		assert!(
			!declared.contains(name),
			"config_audit excludes {name} and config/names.toml declares it: \
			 pick one"
		);
	}

	let undeclared: Vec<String> = reads
		.iter()
		.filter(|(name, _)| {
			common::conf::declared_key(name).is_none() && !excluded.contains_key(name.as_str())
		})
		.map(|(name, path)| format!("{name} (read in {path})"))
		.collect();
	assert!(
		undeclared.is_empty(),
		"shipped code reads names config/names.toml does not declare:\n{}\n\n\
		 Declare each name in config/names.toml, or add it to this file's \
		 NOT_CONFIGURATION with the reason it is not configuration.",
		undeclared.join("\n")
	);
}

/// The callees that take an environment name as their argument. `var`/`var_os`
/// is [`Conf`]'s rule and every service's own helper over it; the rest are the
/// local wrappers this tree reads through (`talebox::heal::number`,
/// `blob::parse`, `lanli::groups::num`, `first_boot::env_or`). A read that goes
/// through a new wrapper is checked the day its name is added here.
const READ_HELPERS: [&str; 6] = ["var", "var_os", "number", "parse", "num", "env_or"];

/// **Names read by shipped code that are deliberately not configuration.**
///
/// Every one is a real read and none belongs in `config/names.toml`: a
/// harness's own handshake, cargo's or a build script's variable, the operating
/// system's, or a name a unit test invents. The list is the point — each entry
/// writes down *why* the absence is a decision, so the next reader doesn't have
/// to guess whether it was a leak.
const NOT_CONFIGURATION: [(&str, &str); 31] = [
	// A harness's own, set and read by test code alone.
	(
		"BLIND_PROGRA_SIDECAR",
		"the blind-anchor progra suite's own sidecar",
	),
	("IT_ADOPT_DATA", "an IT_* name, the adopt suite's own"),
	("IT_ADOPT_DIR", "an IT_* name, the adopt suite's own"),
	("IT_ADOPT_UNDO", "an IT_* name, the adopt suite's own"),
	("IT_DACRU_DATA", "an IT_* name, the ingest suite's own"),
	("IT_DACRU_DIR", "an IT_* name, the ingest suite's own"),
	("IT_LANLI", "an IT_* name, the lanli suite's own"),
	("IT_PROGRA", "an IT_* name, the progra suite's own"),
	(
		"LANLI_BLIND_SERVE",
		"the blind-anchor filing suite's own sidecar",
	),
	("MATRIX_SEED", "a MATRIX_* name, the federation soak's own"),
	("MATRIX_SOAK", "a MATRIX_* name, the federation soak's own"),
	(
		"TALEBOX_DIR_CHILD",
		"the port lease's child-spawn handshake",
	),
	(
		"TALEBOX_PORT_CHILD",
		"the port lease's child-spawn handshake",
	),
	("TALEBOX_TEST_PORT_BLOCK", "the port lease's block selector"),
	(
		"KURJI_RESTORE_DIR",
		"an #[ignore]d sidecar test's scratch dir",
	),
	(
		"PROFILE_MP",
		"kurji's evidence-corpus profiling input, set by hand",
	),
	(
		"PROFILE_PHOTO",
		"kurji's evidence-corpus profiling input, set by hand",
	),
	("URL_CONFTEST", "a name conf.rs's own unit test invents"),
	("EMPTY_CONFTEST", "a name conf.rs's own unit test invents"),
	(
		"NOBODY_SETS_THIS_CONFTEST",
		"a name conf.rs's own unit test invents",
	),
	// The operating system's and cargo's — a box's config never answers them.
	("HOME", "the OS's, read for dacru's default folders"),
	("PATH", "the OS's, read to find a tool"),
	("USER", "the OS's, read by the port lease's lock name"),
	("XDG_DATA_HOME", "the OS's, dacru's data-dir fallback"),
	("XDG_CONFIG_HOME", "the OS's, dacru's config-dir fallback"),
	("NOTIFY_SOCKET", "systemd's, dacru's daemon readiness"),
	("CARGO_MANIFEST_DIR", "cargo's, read by build scripts"),
	(
		"CARGO_FEATURE_EMBED_WEB",
		"cargo's, the talebox build script's feature probe",
	),
	(
		"CARGO_TARGET_DIR",
		"cargo's, a test finds the built binary with it",
	),
	("OUT_DIR", "cargo's, read by build scripts"),
	("TARGET", "cargo's, read by the app's build script"),
];

/// Every environment name `text` reads, by the literals this table reads
/// through: `env::var`/`env::var_os` any path, [`READ_HELPERS`]' names, and
/// `Conf::var(SERVICE, "NAME")`'s second argument. Comment lines are skipped
/// so this file's own prose is not mistaken for a read.
fn read_names(text: &str) -> Vec<String> {
	let mut out = vec![];
	for raw in text.lines() {
		if raw.trim_start().starts_with("//") || raw.trim_start().starts_with('*') {
			continue;
		}
		let mut at = 0;
		while let Some(open) = raw[at..].find('"') {
			let open = at + open;
			let Some(close) = raw[open + 1..].find('"') else {
				break;
			};
			let close = open + 1 + close;
			let name = &raw[open + 1..close];
			if env_shaped(name) && is_read(&raw[..open]) {
				out.push(name.to_owned());
			}
			at = close + 1;
		}
	}
	out
}

/// Shaped like an environment name — `FOO`, `DB_PATH`, never `AUTH_` or
/// `lowercase`.
fn env_shaped(name: &str) -> bool {
	name.len() >= 3
		&& name.starts_with(|c: char| c.is_ascii_uppercase())
		&& !name.ends_with('_')
		&& name
			.chars()
			.all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// Is the text immediately before a name literal a read of it?
fn is_read(before: &str) -> bool {
	let before = before.trim_end();
	if let Some(head) = before.strip_suffix('(') {
		let start = head
			.rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == ':'))
			.map_or(0, |i| i + 1);
		return READ_HELPERS.contains(&head[start..].rsplit("::").next().unwrap_or(""));
	}
	// `Conf::var(SERVICE, "NAME")` — the name is the second argument, so the
	// callee test above can't see it.
	if before.ends_with(',')
		&& let Some(mut at) = before.rfind("Conf::var(")
	{
		at += "Conf::var(".len();
		return !before[at..].contains(')');
	}
	false
}

/// **A port is per-service, and there are no shared-file names left.**
///
/// `SOCKET` and `URL` are what `talebox::serve::check_collisions` refuses to
/// boot without: two carried services holding one of these is a failed bind.
///
/// The second list here used to pin the *shared files* — the device registry,
/// the revocation table and its carried watermark, the push registry, the
/// knobs file, the pool, the activity log — as `Scope::Box`, because "one
/// file, whoever is asking" was the finding that came out of sorting them:
/// `auth::device::{attribute, enroll, user_of}` are called from chunk
/// (`socket.rs`, `union.rs`, `relay.rs`), so an `AUTH_DEVICES_PATH` would give
/// auth one registry and chunk another, and a device enrolled through one
/// door would be invisible at the other. None of those names exists any more:
/// a box's filesystem is its home (`pool/src/home.rs::home`, docs/data_dir.md),
/// so every one of them is that home plus a name and there is no spelling left
/// for a config to disagree about. The finding became structural.
#[test]
fn files_and_ports_are_per_service_and_the_shared_files_are_not() {
	use common::conf::Scope;
	let scope_of = |name: &str| {
		common::conf::declared(name)
			.unwrap_or_else(|| panic!("config/names.toml should declare {name}"))
			.scope
	};
	for name in ["SOCKET", "URL"] {
		assert_eq!(
			scope_of(name),
			Scope::Service,
			"{name} is a port \u{2014} two carried services sharing one is a \
			 failed bind"
		);
	}
}
