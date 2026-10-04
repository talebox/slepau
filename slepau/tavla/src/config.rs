//! Paths, configuration, and the shared HTTP client.
//!
//! Two kinds of thing live here, and the split is the whole point.
//!
//! **Plumbing** — where things are: the data folder, media's and lanli's
//! addresses, the deadlines, the tool budget. Env config in the
//! `common::conf` shape: every name resolves as `TAVLA_{NAME}` first and
//! `{NAME}` second, so the one binary and the per-service dev lane read the
//! very same values out of `config/tavla/*.toml` / `config/talebox/*.toml`.
//!
//! **Settings** — what a keeper turns: the models (through [`common::models`],
//! one catalogue and the bindings that ask it), the engines, the tools. Those
//! come from [`common::knobs`] by name, and they are read **at the moment of
//! use**, never at boot. A keeper who points a binding at another row from a
//! phone is obeyed on the next turn, without anybody restarting the box
//! (`docs/auth_super.md`, §§9-10).

use std::{path::PathBuf, time::Duration};

use common::{
	conf::Conf,
	knobs,
	models::{self, Asked, Row},
};

use crate::serve::SERVICE;

/// One env read, through the service's prefix rule.
fn var(name: &str) -> Option<String> { Conf::var(SERVICE, name) }

/// A duration in whole seconds out of the env, `default` when unset or
/// unreadable; zero is refused too — no deadline at all is the bug.
fn secs(name: &str, default: u64) -> Duration {
	Duration::from_secs(
		var(name)
			.and_then(|v| v.parse().ok())
			.filter(|v| *v > 0)
			.unwrap_or(default),
	)
}

// ============================================================================
// Path Utilities
// ============================================================================

/// Runtime data directory (conversations, charts, per-user settings).
///
/// `system_prompt.md` used to live here and doesn't any more: what a
/// household wants of its assistant is `assistant.house_rules`, a textarea
/// in Settings, appended to what the assistant already knows about itself.
///
/// `TAVLA_DATA_FOLDER` decides, and the one binary always sets it
/// (`talebox::first_boot::default_config`), so the defaults below are the
/// standalone binary's answer. **Both are absolute**: the debug one is the
/// repo's `.tmp/`, where every other slepau's dev lane puts its savefiles,
/// and the release one is [`beside_the_binary`].
///
/// The release default used to be a bare `data`, which resolves against
/// the **cwd** — the same folder right up until somebody starts the
/// service from somewhere else: a systemd unit with no `WorkingDirectory`,
/// a shell sitting in `/`, an operator in `/tmp`. Then tavla makes a
/// second, empty data dir and every conversation on the box looks gone.
/// Nothing errors and nothing is lost; the savefiles are fine, in a folder
/// nobody named, and the person looking at an empty assistant has no
/// thread to pull. An absolute default cannot do that.
///
/// Not a setting, deliberately: `config/knobs.toml`'s own sorting rule is
/// that *where things are* is plumbing, and a data directory a phone could
/// re-point mid-run is a box answering out of two folders at once.
pub fn data_dir() -> PathBuf {
	if let Some(dir) = var("DATA_FOLDER") {
		return PathBuf::from(dir);
	}

	#[cfg(debug_assertions)]
	return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.tmp/tavla");

	#[cfg(not(debug_assertions))]
	beside(std::env::current_exe().ok())
}

/// `<the folder `exe` is in>/data` — the release default.
///
/// The binary's own path, because it is the one thing about a deployment
/// that is true however the process was started. A box installed at
/// `/opt/tavla` keeps writing `/opt/tavla/data`, exactly as it did while
/// it was being started from `/opt/tavla`; what changes is that it keeps
/// writing there when it isn't.
///
/// `None` — the executable's path unreadable, which is not a reason to
/// refuse to start — falls back to the old cwd-relative `data`. Takes its
/// input rather than reading it so the rule can be asserted; the `cfg`
/// above is then one line, and not a branch that only compiles in the
/// profile nobody checks.
// The release default's helper; dev builds reach it only from its own test.
#[allow(dead_code)]
fn beside(exe: Option<PathBuf>) -> PathBuf {
	exe
		.as_deref()
		.and_then(std::path::Path::parent)
		.unwrap_or_else(|| std::path::Path::new(""))
		.join("data")
}

// ============================================================================
// Configuration
// ============================================================================

/// How long a connection to the upstream may take to open. Lanli's
/// number: a box that is there answers a SYN in milliseconds; one that
/// black-holes it would otherwise hold the turn for the kernel's minutes.
pub const UPSTREAM_CONNECT_SECS: u64 = 10;

/// How long the upstream may say nothing — between the request and its
/// headers, and between one chunk and the next — before the turn gives
/// up on it. Not a total: a long answer streams for as long as it likes;
/// silence is the hang. Five minutes because a household box processing
/// a long prompt on CPU can sit that quiet before its first token, and
/// lanli grants its model calls the same.
pub const UPSTREAM_IDLE_SECS: u64 = 300;

// ============================================================================
// The settings a keeper turns
// ============================================================================

/// Where the model that does the thinking answers — the `thinking` binding,
/// asked **now** rather than at boot. `Asked::None` means this box has none
/// yet, and a turn says so (`proxy::NO_MODEL`) instead of dialling nothing;
/// `Asked::Refused` is a binding that names a row nobody wrote, or one that
/// can't read and answer — a sentence, never another endpoint behind the
/// keeper's back (`common::models::ask`).
pub fn model_big() -> Asked { models::ask(models::THINKING) }

/// The quick one, for the odd job beside a turn (`gen_image`'s rewrite) —
/// `models.quick`. This box has none and the job goes without it.
pub fn model_small() -> Asked { models::ask(models::QUICK) }

/// Where pictures are made — `models.draw`. This box has none and `gen_image`
/// refuses, which is the honest answer on a box with nowhere to draw.
pub fn model_images() -> Asked { models::ask(models::DRAW) }

/// Whether the model that does the thinking can see — whether the row the
/// `thinking` binding asks carries `image>text`. Off, an attached picture
/// still lands in the transcript and still reaches the model, as a link it can
/// talk about; on, the picture itself goes along as a part
/// (`crate::attachments`). Off by default: a text model handed image parts
/// refuses the request, and most boxes have one.
pub fn model_sees_images() -> bool {
	matches!(models::ask(models::THINKING), Asked::Model(row) if row.has("image>text"))
}

/// Which engines the web search asks — `assistant.search_engines`.
pub fn search_engines() -> Vec<String> { knobs::list("assistant.search_engines") }

/// How full a chat may get before the turn is refused — `assistant.context`,
/// in tokens, asked **now** like every other setting: a keeper who pastes
/// their model's own window in Settings is obeyed by the next turn.
///
/// Zero means no wall, and that is the one reading of `0` this knob can have:
/// a box must never refuse a turn over a limit it was not given. The wall's
/// sentence says the number in thousands (`proxy::full_sentence`), so a limit
/// under a thousand is the one case it says whole.
pub fn context_limit() -> u64 { knobs::count("assistant.context") }

#[derive(Debug, Clone)]
pub struct AppConfig {
	/// A model address pinned for **this process**, and empty everywhere but
	/// a test: a knob belongs to the whole box and the tests share one, so a
	/// test that runs its own model on a port says so here. Everything else
	/// asks [`AppConfig::upstream_url`], which asks the `thinking` binding.
	pub upstream_url: String,
	/// Whether the model can see pictures, pinned for **this process** the
	/// same way (a test that runs its own vision model says so here). `None`
	/// asks the thinking row's own caps, `image>text`.
	pub vision: Option<bool>,
	/// Where kurji listens — generated images land there as the user's own
	/// records, never in tavla's data dir. See [`kurji_url`].
	pub kurji_url: Option<String>,
	/// Where lanli listens — `find_photos`/`tell_librarian` read and tell
	/// it things there with the asking user's own token. See [`lanli_url`].
	pub lanli_url: Option<String>,
	/// Maximum number of tool-execution round-trips per turn.
	pub max_iterations: u8,
	/// Host whose reachability `system_info` probes (defaults to the
	/// upstream host).
	pub probe_host: Option<String>,
	/// The upstream's deadlines ([`UPSTREAM_CONNECT_SECS`],
	/// [`UPSTREAM_IDLE_SECS`]; `TAVLA_UPSTREAM_CONNECT_SECS` /
	/// `TAVLA_UPSTREAM_IDLE_SECS` override them).
	pub upstream_connect: Duration,
	pub upstream_idle: Duration,
}

impl Default for AppConfig {
	/// What a box that names nothing gets: nothing pinned — so the knobs
	/// answer for every model — media and lanli absent, the deadlines above.
	fn default() -> Self {
		Self {
			upstream_url: String::new(),
			vision: None,
			kurji_url: None,
			lanli_url: None,
			max_iterations: 12,
			probe_host: None,
			upstream_connect: Duration::from_secs(UPSTREAM_CONNECT_SECS),
			upstream_idle: Duration::from_secs(UPSTREAM_IDLE_SECS),
		}
	}
}

/// Where kurji listens, if this box knows: `TAVLA_KURJI_URL`, `KURJI_URL`
/// (the one binary's config and the stack set it), else `KURJI_SOCKET`
/// dressed as a loopback URL. `None` disables `gen_image` and the claims
/// reconciler — a box with no kurji has nowhere to put an image.
pub fn kurji_url() -> Option<String> {
	var("KURJI_URL").or_else(|| {
		var("KURJI_SOCKET").map(|v| format!("http://{}", v.replace("0.0.0.0", "127.0.0.1")))
	})
}

/// Where lanli listens, the same rule: `TAVLA_LANLI_URL`, `LANLI_URL`,
/// else `LANLI_SOCKET` dressed as a loopback URL. `None` disables
/// `find_photos`/`tell_librarian` — a box with no librarian has nothing
/// to find or tell.
pub fn lanli_url() -> Option<String> {
	var("LANLI_URL").or_else(|| {
		var("LANLI_SOCKET").map(|v| format!("http://{}", v.replace("0.0.0.0", "127.0.0.1")))
	})
}

impl AppConfig {
	/// The plumbing, out of the environment, once per process. **The
	/// settings are not here on purpose** — they are read where they are
	/// used, so a phone can turn one and the box notices.
	pub fn from_env() -> Self {
		Self {
			upstream_url: String::new(),
			vision: None,
			kurji_url: kurji_url(),
			lanli_url: lanli_url(),
			max_iterations: var("MAX_ITERATIONS")
				.and_then(|v| v.parse().ok())
				.unwrap_or(12),
			probe_host: var("PROBE_HOST"),
			upstream_connect: secs("UPSTREAM_CONNECT_SECS", UPSTREAM_CONNECT_SECS),
			upstream_idle: secs("UPSTREAM_IDLE_SECS", UPSTREAM_IDLE_SECS),
		}
	}

	/// Where the thinking model answers: this process's pin if it has one —
	/// **the tests' shape**, an address with no catalogue behind it — else the
	/// `thinking` binding as it stands **right now**, so the row a keeper just
	/// pointed it at is the one the next turn dials.
	pub fn upstream_url(&self) -> Asked {
		if self.upstream_url.is_empty() {
			model_big()
		} else {
			Asked::Model(Row {
				url: self.upstream_url.clone(),
				..Default::default()
			})
		}
	}

	/// The address in force as a plain string — the pin, else the thinking
	/// row's. Empty is *no model*, which is no error anywhere but at a turn.
	fn address(&self) -> String {
		match self.upstream_url() {
			Asked::Model(row) => row.url,
			_ => String::new(),
		}
	}

	/// Whether the model can see pictures: this process's pin if it has one,
	/// else the thinking row's `image>text` as it stands right now.
	pub fn sees_images(&self) -> bool { self.vision.unwrap_or_else(model_sees_images) }

	/// Host to probe in `system_info`: explicit config or the model's host.
	pub fn probe_host(&self) -> String {
		if let Some(host) = &self.probe_host {
			return host.clone();
		}
		url::Url::parse(&self.address())
			.ok()
			.and_then(|u| u.host_str().map(|h| h.to_string()))
			.unwrap_or_default()
	}
}

// ============================================================================
// HTTP Client
// ============================================================================

/// Build the shared reqwest client used for upstream requests.
/// Compression is disabled so SSE chunks pass through unmodified.
///
/// Patient, not infinite (lanli's discipline, `sweep.rs`): a connect
/// deadline, and a read deadline that resets on every chunk — so a long
/// answer streams for as long as it likes, while a half-open connection
/// to a hung box, or a model that stops mid-sentence, ends the turn at
/// `upstream_idle` instead of holding the conversation until restart.
/// No total deadline on purpose: silence is the hang, length isn't.
pub fn build_http_client(config: &AppConfig) -> reqwest::Client {
	reqwest::Client::builder()
		.no_gzip()
		.no_brotli()
		.no_deflate()
		.connect_timeout(config.upstream_connect)
		.read_timeout(config.upstream_idle)
		.build()
		.expect("failed to build HTTP client")
}

/// The auth cookie's value off a request's headers — the user's own token,
/// forwarded when tavla acts *for* them (the image POST to media).
pub fn auth_cookie(headers: &axum::http::HeaderMap) -> Option<String> {
	headers
		.get(axum::http::header::COOKIE)?
		.to_str()
		.ok()?
		.split(';')
		.filter_map(|kv| kv.trim().split_once('='))
		.find(|(k, _)| *k == "auth")
		.map(|(_, v)| v.to_string())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn test_data_dir() {
		// Debug builds land in the repo's .tmp; either way the leaf is tavla's.
		assert!(data_dir().ends_with("tavla") || data_dir().ends_with("data"));
	}

	/// **The release data dir is absolute**, so a service started from the
	/// wrong directory writes where it always did rather than making a
	/// second, empty one that looks like the data is gone.
	#[test]
	fn the_release_default_hangs_off_the_binary_not_the_cwd() {
		assert_eq!(
			beside(Some(PathBuf::from("/opt/tavla/tavla"))),
			PathBuf::from("/opt/tavla/data")
		);
		// Unreadable is the one case that keeps the old, cwd-relative
		// answer: no path is no reason to refuse to start.
		assert_eq!(beside(None), PathBuf::from("data"));
	}

	#[test]
	fn test_auth_cookie() {
		let mut headers = axum::http::HeaderMap::new();
		headers.insert(
			axum::http::header::COOKIE,
			"other=1; auth=v4.public.token; x=2".parse().unwrap(),
		);
		assert_eq!(auth_cookie(&headers).as_deref(), Some("v4.public.token"));
		assert_eq!(auth_cookie(&Default::default()), None);
	}

	#[test]
	fn a_pinned_model_is_a_test_s_own_and_the_probe_follows_it() {
		// Nothing is pinned in production, so the `thinking` binding is the
		// answer — asked here and not at boot, which is the whole point of
		// the lift.
		let boxed = AppConfig::from_env();
		assert_eq!(boxed.upstream_url, "", "nothing is frozen at boot");
		assert_eq!(boxed.upstream_url(), model_big());

		// A test running its own model on a port says so, and everything
		// that follows the address — the probe included — follows the pin.
		let pinned = AppConfig {
			upstream_url: "http://here:9000".into(),
			..Default::default()
		};
		assert_eq!(
			pinned.upstream_url(),
			Asked::Model(Row {
				url: "http://here:9000".into(),
				..Default::default()
			})
		);
		assert_eq!(pinned.probe_host(), "here");
	}

	/// **A pinned box is a box with one address and no row behind it**: the
	/// pin answers, and the picture gate is still the thinking row's — a pin
	/// is the tests' shape, never a second source of truth.
	#[test]
	fn a_pin_answers_the_address_and_the_row_answers_the_cap() {
		let pinned = AppConfig {
			upstream_url: "http://here:9000".into(),
			..Default::default()
		};
		assert!(
			matches!(pinned.upstream_url(), Asked::Model(row) if row.url == "http://here:9000")
		);
		// Nothing is pinned about seeing, so the row's own cap decides…
		assert_eq!(pinned.sees_images(), model_sees_images());
		// …and a test that pinned a blind model stays blind either way.
		let blind = AppConfig {
			vision: Some(false),
			..Default::default()
		};
		assert!(!blind.sees_images());
	}

	#[test]
	fn the_defaults_live_in_the_table_and_nowhere_here() {
		// What this file used to hold as consts, config/knobs.toml holds now
		// — and nowhere else (docs/auth_super.md, §9).
		let schema = knobs::schema();
		let engines = &schema.of("assistant.search_engines").unwrap().default;
		assert_eq!(
			engines,
			&serde_json::json!(["duckduckgo", "brave", "wikipedia"])
		);
		// A box with no model has none: every binding rests at the empty string,
		// which means *the thinking row*, and the thinking row is nobody's
		// until the keeper picks one. The refusal is at the turn, so nothing
		// here guesses an address to dial.
		for job in [
			models::THINKING,
			models::QUICK,
			models::JUDGE,
			models::EMBED,
			models::HEAR,
			models::DRAW,
		] {
			assert_eq!(
				schema.of(job).unwrap().default,
				serde_json::json!(""),
				"{job}"
			);
		}
		assert_eq!(
			schema.of(models::CATALOGUE).unwrap().default,
			serde_json::json!([])
		);
		// The context guard's wall is a setting too, and 150k tokens is the
		// table's answer — the sentence a person reads at the wall says it back
		// (`proxy::full_sentence`).
		assert_eq!(
			schema.of("assistant.context").unwrap().default,
			serde_json::json!(150_000)
		);
	}
}
