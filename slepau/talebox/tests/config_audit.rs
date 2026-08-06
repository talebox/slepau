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

use std::{collections::HashMap, env, fs, path::PathBuf};

use common::conf::Conf;

/// The slepau the one binary carries by default (`serve::carried`), in
/// the order it builds them.
const CARRIED: [&str; 4] = ["auth", "chunk", "media", "vreji"];

fn repo(rest: &str) -> PathBuf {
	PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).join(rest)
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

/// Every name that is a *file or a port* — i.e. every name where two
/// services sharing a value is data loss or a failed bind, rather than a
/// setting they are both meant to agree on.
fn per_service(conf: &'static Conf) -> Vec<(&'static str, String)> {
	vec![
		("DB_PATH", conf.db_path.clone()),
		("CACHE_PATH", conf.cache_path.clone()),
		("DB_BACKUP_FOLDER", conf.db_backup_folder.clone()),
		("POOL_DATASET", conf.pool_dataset.clone()),
		("SOCKET", conf.socket.to_string()),
	]
}

#[test]
fn the_shipped_one_binary_config_gives_every_service_its_own_files() {
	// `run_node`'s two loads, in its order: the shared env, then the
	// one-binary env on top
	for (key, value) in read_env("config/dev.toml") {
		env::set_var(key, value);
	}
	for (key, value) in read_env("config/talebox/dev.toml") {
		env::set_var(key, value);
	}

	let mut seen: HashMap<(&str, String), &str> = HashMap::new();
	for service in CARRIED {
		let conf = Conf::of(service);
		for (name, value) in per_service(conf) {
			// vreji has no DB of its own — its records are sonnerie's,
			// under the one DB_PATH_LOG — so it is allowed to fall back
			if service == "vreji" && name != "SOCKET" {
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
	assert_eq!(Conf::of("auth").pool_dataset, "auth");
	assert_eq!(Conf::of("chunk").pool_dataset, "chunk");
	assert_eq!(Conf::of("media").pool_dataset, "media");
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
	for service in ["auth", "chunk", "media", "vreji", "samn", "zarci"] {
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
