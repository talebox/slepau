//! Per-service configuration — the one binary's answer to one env.
//!
//! Every slepau used to read `DB_PATH`, `SOCKET` … straight out of the
//! process environment through a `lazy_static`. That is exactly right for
//! one process per service, and impossible for M3's `talebox` bin, which
//! runs five of them side by side: five services cannot share one
//! `DB_PATH`.
//!
//! So config resolution grew a prefix, and it keeps it where a prefix is
//! what is wanted — a socket, a URL, a tuning number. Every name is looked
//! up as `{SERVICE}_{NAME}` first and `{NAME}` second:
//!
//! ```text
//! CHUNK_SOCKET=0.0.0.0:4002   # the one binary's own port for chunk
//! SOCKET=0.0.0.0:4000         # config/chunk/dev.toml, unchanged
//! ```
//!
//! **The paths are not here any more.** A box's filesystem is its home
//! ([`crate::home`]), one reader and one name per file, so `<SVC>_DB_PATH`,
//! `<SVC>_CACHE_PATH` and `<SVC>_POOL_DATASET` are gone as readers: two
//! services cannot collide on a path the way they can collide on a socket,
//! because they were never asked for one.
//!
//! ## Why a handle and not an ambient name
//!
//! The obvious shape — "set the service name once in `main`, let the
//! `lazy_static`s read it" — cannot work here. A `lazy_static` resolves
//! once per *process*, and the one binary's process is five services; an
//! ambient name would give all of them `chunk`'s socket. So the name is not
//! ambient: [`Conf::of`] takes it, and everything per-service hangs off
//! the returned handle. Reading per-service config without naming a
//! service is then not a runtime error but a *compile* error, because the
//! unscoped globals it would have read no longer exist.
//!
//! [`Conf::of`] refuses a name that isn't a slepau ([`SERVICES`]) rather
//! than inventing a config namespace out of a typo.
//!
//! ## What else lives on the handle
//!
//! Two process-global statics were the same collision wearing different
//! clothes, and they moved here too:
//!
//! - the save→seal notify ([`Conf::notify_saved`]). A `Notify` wakes *one*
//!   waiter; with five seal loops parked on one, chunk's save could wake
//!   auth's loop and chunk's write would wait out the 2-hourly tick.
//! - the sealed sequence ([`Conf::sealed`]). Durable-ack asks "is my write
//!   sealed"; answering with whatever dataset sealed last is a wrong
//!   answer about durability, which is the worst kind.

use std::{
	collections::BTreeMap,
	env,
	net::SocketAddr,
	path::PathBuf,
	str::FromStr,
	sync::{OnceLock, RwLock},
};

pub use client::proto::Sealed;
use tokio::sync::{Notify, watch};

use crate::{home, utils::LockRecover};

/// Every name [`Conf::of`] accepts, and no others — `CHNUK_SOCKET` fails
/// loudly instead of silently defaulting. `lasna` is here because it is a
/// server with a configuration of its own; it is not one of the slepau the
/// node carries (`slepau/talebox/src/serve.rs`).
pub const SERVICES: [&str; 10] = [
	"auth", "chunk", "kurji", "vreji", "samn", "zarci", "lasna", "tavla", "progra", "lanli",
];

/// **The dataset names on the spine** — one per slepau that seals a
/// `db/spine.rs` into the pool.
///
/// The list a ceremony screen offers to pick from: a box that has never
/// sealed its gallery still has `kurji` to give the pen to, and a picker
/// built only from the heads on this disk would offer the future nothing.
/// Alphabetical, so the option list is stable between two answers. A name
/// is bare — which box holds a dataset's pen is the record's `write`, never
/// something the name says.
///
/// **These are dataset names, not service names.** Each is its service's
/// own name since the dataset rename of 2026-09-11.
/// A name is here exactly when some slepau runs
/// [`crate::init::backup::spine_backup_service`] over a `db/spine.rs` and
/// seals under it — eight since 2026-09-11 (vreji keeps a spine but runs
/// no lane, deliberately: `slepau/vreji/src/relay.rs`).
///
/// This list is the *fallback* half of auth's `DocView::known` — a box that
/// has sealed nothing yet still has a pen to give, so the list has to name
/// every dataset a ceremony could.
pub const SEALS: [&str; 8] = [
	"auth", "chunk", "kurji", "lanli", "progra", "samn", "tavla", "zarci",
];

/// Which slepau a dataset belongs to — its bare name, and nothing else.
///
/// Dataset names are bare (`chunk`, `kurji`), so the name itself is the
/// answer. `None` is a name no slepau answers for, which the callers read as
/// "not a channel this box has" rather than guessing: an old spelling, or a
/// `<node>/<service>` tail, names a channel this box does not carry.
pub fn service_of_dataset(dataset: &str) -> Option<&'static str> {
	SERVICES
		.iter()
		.find(|service| **service == dataset)
		.copied()
}

// ── the declared names ──────────────────────────────────────────────────────

/// **The list of what is configuration** — `config/names.toml`, baked in at
/// build the way `config/knobs.toml` and `config/regex.toml` already are.
///
/// Declaredness has to be uniform or it is decoration. Before this table the
/// per-service names were declared by [`Conf::build`] happening to read them,
/// the box-level ones by a `lazy_static` somewhere in some crate, and the
/// test knobs by a hand-written list inside `config_audit` — three kinds of
/// declaration, so three things to forget. What was in fact forgotten was
/// `WEB_DIST`: shipped in six configs, read by nothing, pointing at a Parcel
/// target that had never existed. Unread config reads like a fact.
///
/// The file itself says what each scope means and what is deliberately left
/// out of it.
const NAMES_TOML: &str = include_str!("../../config/names.toml");

/// What an env name is *about* — and therefore who may disagree about it.
/// See `config/names.toml` for what each one commits to.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
	/// Per-service, through [`Conf::var`]. Every file and every port.
	Service,
	/// One value for the whole box, whoever is asking.
	Box,
	/// The one binary's own — `talebox`, not a slepau it carries.
	Node,
	/// A client program's own — the mount, the pocket, the app. One per
	/// person, never beside a slepau.
	Client,
	/// Read by a `build.rs` and baked in at compile time.
	Build,
	/// A test harness's, and no config file's.
	Test,
}

/// One declared env name.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Name {
	pub name: String,
	pub scope: Scope,
	/// One clause: what it decides, for whoever is changing it.
	pub about: String,
}

#[derive(serde::Deserialize, Default)]
struct Names {
	#[serde(default, rename = "name")]
	names: Vec<Name>,
}

/// Panics on a table that doesn't parse, and that is the point: a build
/// whose config declaration is unreadable is a build that can't tell
/// configuration from a typo.
fn parse_names(text: &str) -> Vec<Name> {
	toml::from_str::<Names>(text)
		.expect("config/names.toml is the config declaration; it must parse")
		.names
}

/// Every env name this repo reads, as `config/names.toml` writes it down.
pub fn names() -> &'static [Name] {
	static NAMES: OnceLock<Vec<Name>> = OnceLock::new();
	NAMES.get_or_init(|| parse_names(NAMES_TOML))
}

/// The declaration for `name`, or `None` for a name nothing here reads.
pub fn declared(name: &str) -> Option<&'static Name> {
	names().iter().find(|v| v.name == name)
}

/// What a config key means: the declared name it resolves to, and the
/// service whose prefix it carried, if any.
///
/// `AUTH_SOCKET` is `SOCKET` for `auth`; a bare `SOCKET` is `SOCKET` for
/// whoever reads it. `KURJI_URL` is declared whole *and* resolves as `URL`
/// for kurji — the same fact said twice, and either reading is right, so
/// the whole name is tried first.
///
/// `None` is a key this repo reads nowhere.
pub fn declared_key(key: &str) -> Option<(&'static Name, Option<&'static str>)> {
	if let Some(name) = declared(key) {
		return Some((name, None));
	}
	let (prefix, rest) = key.split_once('_')?;
	let service = SERVICES
		.iter()
		.find(|s| s.eq_ignore_ascii_case(prefix))
		.copied()?;
	declared(rest).map(|name| (name, Some(service)))
}

/// One service's slice of the process environment, plus the per-service
/// state that used to be a global static. Resolved once, on [`Conf::of`].
pub struct Conf {
	/// Which slepau this is, lowercase — the env prefix, minus the case.
	pub service: &'static str,
	/// The spine's file: [`home::spine`], i.e. `<home>/<service>.spine.redb`.
	///
	/// This is the service's live truth, and no name decides it: a box's
	/// filesystem is its home, and the home is one reader.
	pub spine_path: PathBuf,
	/// The **pre-spine savefile** the recovery ladder still reads as its
	/// first rung — `<home>/<service>.db.json`.
	///
	/// Nothing writes one any more except the founding ceremony's people
	/// file, and the import rung that reads it is on its way out with it: the
	/// ladder and this field go together. It is here rather than in each
	/// caller so a savefile-era box has exactly one rung left to fall
	/// through, in one place.
	pub db_path: String,
	/// The dataset this service's spine seals under, inside the *one*
	/// [`home::pool`]. Distinct names are what let the one binary collapse
	/// five pools into one.
	///
	/// **It is the service's own name, and it is a `&'static str`.** No
	/// environment sets it and nothing derives it from the spelling of a
	/// file: `{SERVICE}_POOL_DATASET` and the filename derivation both used
	/// to, and both are what let identity for the most durable data a box
	/// holds hang off something that could move. [`SEALS`] says which
	/// services seal at all; one outside it has a name it never uses.
	pub pool_dataset: &'static str,
	/// The socket we listen to requests from.
	pub socket: SocketAddr,
	/// The URL is where users go to access this slepau.
	pub url: String,
	/// Whether [`Conf::url`] is https.
	pub secure: bool,

	/// The DB moved; the seal loop should debounce and snapshot.
	saved: Notify,
	/// What this service has sealed, and when.
	sealed: watch::Sender<Option<Sealed>>,
}

fn registry() -> &'static RwLock<BTreeMap<&'static str, &'static Conf>> {
	static REGISTRY: OnceLock<RwLock<BTreeMap<&'static str, &'static Conf>>> =
		OnceLock::new();
	REGISTRY.get_or_init(Default::default)
}

impl Conf {
	/// This service's config, resolved on the first call and shared after.
	///
	/// # Panics
	///
	/// On a name that isn't in [`SERVICES`], and on a `SOCKET` that isn't
	/// an address — the same `expect` the global had.
	pub fn of(service: &'static str) -> &'static Conf {
		assert!(
			SERVICES.contains(&service),
			"'{service}' isn't a slepau; config would resolve to nothing. \
			One of {SERVICES:?}."
		);
		if let Some(v) = registry().rlock().get(service) {
			return v;
		}
		let mut confs = registry().wlock();
		// Another thread may have won the race to build it
		confs
			.entry(service)
			.or_insert_with(|| Box::leak(Box::new(Conf::resolve(service))))
	}

	/// `{SERVICE}_{name}`, then `{name}`. An empty prefixed value is no
	/// value: a config that sets `KURJI_XACCEL=""` means "unset for
	/// kurji", not "shadow the shared one with nothing".
	pub fn var(service: &str, name: &str) -> Option<String> {
		Conf::var_from(service, name, |key| env::var(key).ok())
	}

	/// [`Conf::var`]'s rule over an environment given explicitly.
	///
	/// The rule and the process env are separable on purpose: `talebox`'s
	/// config audit checks the *shipped* `config/**.toml` against it, and
	/// it shares a process with tests that are booting real boxes, which
	/// inherit whatever it would have had to `set_var` to be asked.
	pub fn var_from(
		service: &str,
		name: &str,
		get: impl Fn(&str) -> Option<String>,
	) -> Option<String> {
		get(&format!("{}_{name}", service.to_uppercase()))
			.filter(|v| !v.is_empty())
			.or_else(|| get(name))
	}

	/// One service's config resolved out of an arbitrary environment —
	/// [`Conf::of`] without the memo and without the process. Same defaults,
	/// same order, so an audit that reads a `.toml` through this is asking
	/// the real question.
	///
	/// # Panics
	///
	/// Same as [`Conf::of`].
	pub fn resolve_from(
		service: &'static str,
		get: impl Fn(&str) -> Option<String>,
	) -> Conf {
		assert!(
			SERVICES.contains(&service),
			"'{service}' isn't a slepau; config would resolve to nothing. \
			One of {SERVICES:?}."
		);
		Conf::build(service, |name| Conf::var_from(service, name, &get))
	}

	fn resolve(service: &'static str) -> Conf {
		Conf::build(service, |name| Conf::var(service, name))
	}

	fn build(service: &'static str, var: impl Fn(&str) -> Option<String>) -> Conf {
		let url = var("URL").unwrap_or_else(|| "http://localhost:4000".into());
		Conf {
			service,
			spine_path: home::spine(service),
			db_path: home::file(&format!("{service}.db.json"))
				.to_string_lossy()
				.into_owned(),
			pool_dataset: service,
			socket: SocketAddr::from_str(
				var("SOCKET")
					.unwrap_or_else(|| "0.0.0.0:4000".into())
					.as_str(),
			)
			.expect("Socket address to be valid"),
			secure: url.starts_with("https"),
			url,
			saved: Notify::const_new(),
			sealed: watch::channel(None).0,
		}
	}

	/// Tells *this service's* seal loop the DB moved.
	///
	/// Cheap, non-blocking and coalescing: a burst of these is one seal,
	/// [`crate::init::backup::SEAL_DEBOUNCE_SECS`] after the burst
	/// settles. Every door that changes the DB without a save calls it
	/// (chunk's `ends`, samn's socket and radio, zarci's socket, auth's
	/// refresh), which is how the RPO against the local disk stays in
	/// seconds.
	pub fn notify_saved(&self) { self.saved.notify_one(); }

	/// Resolves on the next [`Conf::notify_saved`]. A notify raised while
	/// nobody is waiting is kept, so a save during a seal isn't lost.
	pub(crate) async fn saved(&self) { self.saved.notified().await; }

	/// What this service has sealed, and when — the value of the `sealed`
	/// socket resource.
	///
	/// `None` until [`crate::init::backup::spine_backup_service`] has opened a
	/// pool, and `None` forever on a node that can't: a node that doesn't
	/// seal must not promise durability it can't deliver, and a client
	/// that gets no sequence keeps today's behavior (the entry clears at
	/// ack).
	pub fn sealed(&self) -> Option<Sealed> { *self.sealed.borrow() }

	/// The highest snapshot sequence this service has sealed.
	pub fn sealed_seq(&self) -> Option<u64> { self.sealed().map(|v| v.seq) }

	/// The sequence the *next* seal will carry: what a write landing right
	/// now will be sealed under.
	///
	/// `chunk` hands this back with the write's outcome and the client's
	/// journal keeps the entry in its awaiting-durable tail until
	/// [`Conf::sealed_seq`] reaches it. It only ever moves up, so a write
	/// acked at `n` is covered by every seal from `n` onwards.
	pub fn pending_seq(&self) -> Option<u64> { self.sealed_seq().map(|v| v + 1) }

	/// Fires on every seal. `common::socket::handle_socket` broadcasts the
	/// `sealed` resource off this, so a connected client learns without
	/// asking.
	pub fn sealed_watch(&self) -> watch::Receiver<Option<Sealed>> {
		self.sealed.subscribe()
	}

	/// Publishes a sequence, quietly when nothing moved — a redundant
	/// broadcast to every open socket is a cost with no reader.
	pub(crate) fn publish_sealed(&self, seq: u64, secs: u64) {
		let v = Some(Sealed { seq, secs });
		if *self.sealed.borrow() != v {
			self.sealed.send_replace(v);
		}
	}
}

impl std::fmt::Debug for Conf {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Conf")
			.field("service", &self.service)
			.field("spine_path", &self.spine_path)
			.field("db_path", &self.db_path)
			.field("pool_dataset", &self.pool_dataset)
			.field("socket", &self.socket)
			.field("url", &self.url)
			.finish()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// `Conf::var` is the whole resolution rule; the struct just calls it
	/// once per name. Env vars are process-global, so these use names no
	/// other test reads.
	#[test]
	fn a_prefix_wins_and_a_missing_one_falls_back() {
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("URL_CONFTEST", "http://shared.test") };
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("CHUNK_URL_CONFTEST", "http://chunk.test") };
		assert_eq!(
			Conf::var("chunk", "URL_CONFTEST").as_deref(),
			Some("http://chunk.test"),
			"the service's own name wins"
		);
		assert_eq!(
			Conf::var("auth", "URL_CONFTEST").as_deref(),
			Some("http://shared.test"),
			"no prefix set: the old, unscoped value — bit for bit"
		);
		assert_eq!(Conf::var("auth", "NOBODY_SETS_THIS_CONFTEST"), None);
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::remove_var("URL_CONFTEST") };
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::remove_var("CHUNK_URL_CONFTEST") };
	}

	#[test]
	fn an_empty_prefixed_value_is_no_value() {
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("EMPTY_CONFTEST", "shared") };
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::set_var("KURJI_EMPTY_CONFTEST", "") };
		assert_eq!(
			Conf::var("kurji", "EMPTY_CONFTEST").as_deref(),
			Some("shared")
		);
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::remove_var("EMPTY_CONFTEST") };
		// FIXME: Audit that the environment access only happens in single-threaded code.
		unsafe { std::env::remove_var("KURJI_EMPTY_CONFTEST") };
	}

	/// **A dataset name is bare or it is not a channel.** The retired `media`
	/// spelling and the prefix-era `<node>/<service>` tail are not read: a box
	/// that hears either answers "no channel", never kurji.
	#[test]
	fn a_dataset_name_is_bare_or_it_is_no_channel() {
		assert_eq!(service_of_dataset("kurji"), Some("kurji"));
		assert_eq!(service_of_dataset("chunk"), Some("chunk"));
		assert_eq!(service_of_dataset("media"), None, "the retired name");
		assert_eq!(service_of_dataset("node/kurji"), None, "the prefixed tail");
		assert_eq!(service_of_dataset(""), None);
	}

	#[test]
	#[should_panic(expected = "isn't a slepau")]
	fn config_without_a_service_name_is_a_hard_error() {
		// A typo must not quietly resolve to the unprefixed defaults and
		// have two services share one DB_PATH
		Conf::of("chnuk");
	}

	#[test]
	fn every_service_resolves_and_is_its_own_handle() {
		for service in SERVICES {
			let conf = Conf::of(service);
			assert_eq!(conf.service, service);
			assert!(std::ptr::eq(conf, Conf::of(service)), "memoized");
		}
		assert!(!std::ptr::eq(Conf::of("auth"), Conf::of("chunk")));
	}

	/// **`POOL_DATASET` is gone**, and this is what keeps it gone: the
	/// dataset is the service's own name, a `&'static str` on the handle — so
	/// there is no name to set, no filename to derive it from, and no way for
	/// a carried service to seal under a dataset nobody chose. That was the
	/// class of bug audit B1/#202 read: a carried service with no defaults
	/// row, booting on whatever the fallback said.
	#[test]
	fn a_dataset_is_the_services_own_name() {
		for service in SERVICES {
			let conf = Conf::of(service);
			assert_eq!(conf.pool_dataset, service);
			assert!(
				conf.pool_dataset.len() <= 32,
				"what `pool`'s Heads::check_name accepts"
			);
		}
		// …and the two spellings that used to decide it are dead: no name in
		// the environment reaches the dataset, and none reaches the files.
		let conf = Conf::resolve_from("kurji", |name| match name {
			"KURJI_POOL_DATASET" | "POOL_DATASET" => Some("elsewhere".to_owned()),
			"KURJI_DB_PATH" | "DB_PATH" => Some("node/moved.db.json".to_owned()),
			_ => None,
		});
		assert_eq!(conf.pool_dataset, "kurji");
		assert_eq!(
			conf.spine_path,
			home::spine("kurji"),
			"and the spine is the home's, whatever a DB_PATH might have said"
		);
	}

	#[test]
	fn every_name_the_configs_carry_is_declared() {
		// The table's own floor — `config_audit` checks it against the
		// shipped files; this checks the resolution rule underneath.
		assert_eq!(
			declared_key("SOCKET").map(|(n, s)| (n.scope, s)),
			Some((Scope::Service, None))
		);
		assert_eq!(
			declared_key("CHUNK_SOCKET").map(|(n, s)| (n.name.as_str(), s)),
			Some(("SOCKET", Some("chunk")))
		);
		// A typo'd prefix is not a namespace, and a name nothing reads is
		// not configuration.
		assert!(declared_key("CHNUK_SOCKET").is_none());
		assert!(declared_key("WEB_DIST").is_none());
	}

	#[test]
	fn the_sealed_sequence_is_per_service() {
		let (auth, chunk) = (Conf::of("auth"), Conf::of("chunk"));
		assert_eq!(chunk.sealed_seq(), None);
		auth.publish_sealed(7, 1);
		assert_eq!(
			chunk.sealed_seq(),
			None,
			"auth sealing says nothing about chunk's durability"
		);
		assert_eq!(auth.pending_seq(), Some(8));
	}
}
