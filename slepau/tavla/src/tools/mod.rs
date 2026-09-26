//! Tool implementations for Tavla.
//!
//! Every tool lives in its own module and exposes:
//! - a `definition() -> Value` returning its OpenAI function schema
//! - a `run(args, ctx) -> Value` runner (async for async-native tools)
//!
//! (`basic.rs` bundles several tiny tools and prefixes those with
//! `def_` / `run_` instead.)
//!
//! The `TOOLS` registry below is the single source of truth wiring a tool
//! name to both its schema and its runner. Adding a tool means writing the
//! module and adding one `ToolSpec` entry here.

pub mod about;
pub mod basic;
// `calculate_expression`'s evaluator: not a tool of its own, no schema or
// runner — `basic` is its only caller, so it is not `pub`.
mod calc;
pub mod execute;
pub mod find_photos;
pub mod gen_chart;
pub mod gen_image;
pub mod lanli_client;
pub mod system_info;
pub mod tell_librarian;
pub mod views;
pub mod weather;
pub mod web_search;

use std::{future::Future, pin::Pin, sync::OnceLock, time::Duration};

use common::knobs;
use serde_json::Value;

use crate::engine::context::ToolContext;

// ============================================================================
// Registry
// ============================================================================

pub type ToolFn = fn(Value, &ToolContext) -> Value;
pub type AsyncToolFn =
	fn(Value, ToolContext) -> Pin<Box<dyn Future<Output = Value> + Send>>;

/// How a tool executes.
pub enum Runner {
	/// Blocking implementation; the executor runs it via `spawn_blocking`.
	Blocking(ToolFn),
	/// Async-native implementation; runs directly on the runtime.
	Async(AsyncToolFn),
}

/// A registered tool: name + OpenAI schema + runner.
pub struct ToolSpec {
	pub name: &'static str,
	pub definition: fn() -> Value,
	pub runner: Runner,
}

pub static TOOLS: &[ToolSpec] = &[
	ToolSpec {
		name: "get_random_number",
		definition: basic::def_random_number,
		runner: Runner::Blocking(basic::run_random_number),
	},
	ToolSpec {
		name: "get_current_time",
		definition: basic::def_current_time,
		runner: Runner::Blocking(basic::run_current_time),
	},
	ToolSpec {
		name: "generate_uuid",
		definition: basic::def_generate_uuid,
		runner: Runner::Blocking(basic::run_generate_uuid),
	},
	ToolSpec {
		name: "calculate_expression",
		definition: basic::def_calculate_expression,
		runner: Runner::Blocking(basic::run_calculate_expression),
	},
	// The web search tool, and the `searxng-rs` catalogue behind it: gated by
	// the `web-search` feature (off by default; the shipped node turns it on).
	// Without it the tool is not registered at all, so nothing offers the model
	// a name whose runner does not exist. The gated-out module itself is
	// `web_search.rs`'s own `#![cfg]`.
	#[cfg(feature = "web-search")]
	ToolSpec {
		name: "web_search",
		definition: web_search::definition,
		runner: Runner::Async(|args, ctx| {
			Box::pin(async move { web_search::run(args, &ctx).await })
		}),
	},
	ToolSpec {
		name: "execute",
		definition: execute::definition,
		runner: Runner::Blocking(execute::run),
	},
	ToolSpec {
		name: "weather",
		definition: weather::definition,
		runner: Runner::Blocking(weather::run),
	},
	ToolSpec {
		name: "gen_image",
		definition: gen_image::definition,
		runner: Runner::Blocking(gen_image::run),
	},
	ToolSpec {
		name: "gen_chart",
		definition: gen_chart::definition,
		runner: Runner::Blocking(gen_chart::run),
	},
	ToolSpec {
		name: "system_info",
		definition: system_info::definition,
		runner: Runner::Blocking(system_info::run),
	},
	// The librarian answers with the user's own token, so these only ever
	// see (and say things about) what the user owns. The cards tool
	// (`review_filing`) never ships (docs/lanli.md, seam 4) — the
	// librarian holds no pen to review a filing with any more.
	ToolSpec {
		name: "find_photos",
		definition: find_photos::definition,
		runner: Runner::Blocking(find_photos::run),
	},
	ToolSpec {
		name: "tell_librarian",
		definition: tell_librarian::definition,
		runner: Runner::Blocking(tell_librarian::run),
	},
	// Seam 9's trio: `search` (find_photos, above), `about` and `views` —
	// each a plain GET with the asker's own token, never tavla's service
	// identity, never proposing or acting (docs/lanli.md, seam 9;
	// `shelves` superseded by kurji's `views`, docs/timeline.md phase 7).
	ToolSpec {
		name: "about",
		definition: about::definition,
		runner: Runner::Blocking(about::run),
	},
	ToolSpec {
		name: "views",
		definition: views::definition,
		runner: Runner::Blocking(views::run),
	},
];

/// The shell. Named once, because two settings turn on the same word.
const EXECUTE: &str = "execute";

/// **The rule**, over the two settings rather than off the box's own — so a
/// test can ask it without turning a knob every other test in the process
/// shares.
///
/// Two questions, and they have opposite answers. Every tool but the shell
/// is **on until somebody turns it off**: `assistant.tools` is a set where
/// empty means all of them, so a box nobody has opened Settings on has the
/// lot. The shell is the other way round — off until this box says yes
/// (`assistant.shell`), and even then it exists only for a **keeper's**
/// turn: a shell here is the super's, by the rule the whole ladder is drawn
/// from (docs/auth_super.md, "The rule" — could the keeper do it anyway
/// with a shell on the machine? then it is super's). An admin runs the
/// people, and the assistant handing them a shell would be the box arriving
/// by the back door.
/// **Who is asking**, as far as a tool is concerned: whether they keep the
/// box, and which tools are theirs.
///
/// Two facts, carried together, because `execute` reads one of them and
/// every other tool reads the other — and a turn that had only the bool
/// would be a turn where a parent's limit on a kid quietly did nothing.
#[derive(Clone, Debug, Default)]
pub struct Asker {
	/// A super's turn. The one gate `execute` has, beside the box's switch.
	pub keeper: bool,
	/// The person's own tools. **Empty is the box's list**, not none.
	pub tools: std::collections::BTreeSet<String>,
}

impl Asker {
	/// Off a verified token.
	pub fn of(claims: &auth::UserClaims) -> Self {
		Self {
			keeper: claims.is_super(),
			tools: claims.tools.clone(),
		}
	}

	/// The person's half of `box ∩ person`.
	fn may_use(&self, name: &str) -> bool {
		self.tools.is_empty() || self.tools.iter().any(|t| t == name)
	}
}

fn allowed_by(
	name: &str,
	may_use: impl Fn(&str) -> bool,
	shell: bool,
	keeper: bool,
) -> bool {
	if name == EXECUTE {
		// Not a tool anybody turns on with the rest — it is not even in
		// `assistant.tools`' options.
		return shell && keeper;
	}
	may_use(name)
}

/// May this tool exist for this request? [`allowed_by`] over what this box
/// says right now — read per call, so a super turning the shell off has it
/// gone from the next turn without a restart.
/// **Box ∩ person.** The household's list is a ceiling and the person's is a
/// second filter under it: a tool the box has turned off is off for
/// everybody, and a tool taken away from one member is off for them and
/// nobody else (docs/auth_super.md, §11). Both default to *yes* — empty
/// means all of them, on either side — because a tool is taken away, never
/// granted.
fn allowed(t: &ToolSpec, who: &Asker) -> bool {
	allowed_by(
		t.name,
		|name| knobs::allows("assistant.tools", name) && who.may_use(name),
		knobs::flag("assistant.shell"),
		who.keeper,
	)
}

/// Look up a tool by name, respecting what the box allows, what this person
/// is allowed, and the shell gate.
pub fn find(name: &str, who: &Asker) -> Option<&'static ToolSpec> {
	TOOLS
		.iter()
		.find(|t| t.name == name)
		.filter(|t| allowed(t, who))
}

/// All tool schemas this request may see, in registry order.
///
/// The `woman` style is always stripped from `gen_image`'s schema: nsfw is
/// a claim someday, not a server config, so today it is off for everyone.
pub fn get_tool_definitions(who: &Asker) -> Vec<Value> {
	TOOLS
		.iter()
		.filter(|t| allowed(t, who))
		.map(|t| {
			let def = (t.definition)();
			if t.name == "gen_image" {
				strip_woman_style(&def)
			} else {
				def
			}
		})
		.collect()
}

/// Remove `"woman"` from the `gen_image` style enum so the LLM never offers it.
fn strip_woman_style(def: &Value) -> Value {
	let mut d = def.clone();
	if let Some(style) = d
		.get_mut("function")
		.and_then(|f| f.get_mut("parameters"))
		.and_then(|p| p.get_mut("properties"))
		.and_then(|p| p.get_mut("style"))
		.and_then(|s| s.get_mut("enum"))
		.and_then(|e| e.as_array_mut())
	{
		style.retain(|v| v.as_str() != Some("woman"));
	}
	d
}

// ============================================================================
// Shared HTTP client
// ============================================================================

/// Shared blocking HTTP client for tools (connection pooling + sane timeouts).
/// Only call from blocking runners (`Runner::Blocking` runs on a blocking
/// thread, so this is safe there).
pub(crate) fn http_client() -> &'static reqwest::blocking::Client {
	static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
	CLIENT.get_or_init(|| {
		reqwest::blocking::Client::builder()
			.connect_timeout(Duration::from_secs(5))
			.timeout(Duration::from_secs(20))
			.user_agent("tavla-tools/0.1")
			.build()
			.expect("failed to build blocking HTTP client")
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn test_registry_names_match_definitions() {
		let mut seen = std::collections::HashSet::new();
		for spec in TOOLS {
			assert!(seen.insert(spec.name), "duplicate tool name: {}", spec.name);
			let def = (spec.definition)();
			assert_eq!(
				def["function"]["name"].as_str(),
				Some(spec.name),
				"schema name mismatch for '{}'",
				spec.name
			);
			assert_eq!(def["type"].as_str(), Some("function"));
			assert!(
				def["function"]["parameters"]["type"].as_str() == Some("object"),
				"'{}' parameters must be an object schema",
				spec.name
			);
		}
	}

	/// Every tool on, which is what a box nobody has touched says.
	fn all(_: &str) -> bool { true }
	/// …and a box that has turned every one of them off.
	fn none(_: &str) -> bool { false }

	/// A turn nobody has narrowed: not the keeper's, every tool theirs.
	fn anybody() -> Asker { Asker::default() }

	/// **The gate, two-sided**: a build without `web-search` registers no
	/// `web_search` at all — the cfg on the `ToolSpec` entry is what keeps a box
	/// from advertising a tool it cannot run — and a build with it does. Which
	/// shape is on is the build's, not a runtime knob: no setting can conjure a
	/// runner the binary does not carry.
	#[test]
	fn web_search_is_registered_exactly_when_the_feature_is_on() {
		#[cfg(feature = "web-search")]
		assert!(find("web_search", &anybody()).is_some());
		#[cfg(not(feature = "web-search"))]
		assert!(find("web_search", &anybody()).is_none());
	}

	#[test]
	fn test_find() {
		assert!(find("nope", &anybody()).is_none());
		assert!(find("weather", &anybody()).is_some());

		// One tool turned off is one tool gone; the rest stay.
		let only_weather = |name: &str| name == "weather";
		assert!(allowed_by("weather", only_weather, false, false));
		assert!(!allowed_by("web_search", only_weather, false, false));

		// Empty means all of them, and that is the table's own answer — a
		// keeper who never opens Settings has every tool.
		assert_eq!(
			knobs::schema().of("assistant.tools").unwrap().default,
			Value::Array(vec![]),
		);
	}

	/// **Box ∩ person** (docs/auth_super.md, §11). The household's list is a
	/// ceiling; a member's own is a second filter under it. Both default to
	/// *yes* — a tool is taken away, never granted — so a member nobody has
	/// narrowed gets exactly what the box allows, and a tool the box has
	/// turned off is off for everybody including the person it was left on
	/// for.
	#[test]
	fn a_tool_needs_the_box_and_the_person_to_allow_it() {
		let kid = |tools: &[&str]| Asker {
			keeper: false,
			tools: tools.iter().map(|t| (*t).to_string()).collect(),
		};

		// Nobody has said anything: the box's list is theirs.
		assert!(allowed_by("web_search", all, false, false));

		// The parent takes web search away from one member. Everything else
		// they have stays; nobody else is touched.
		let narrowed = kid(&["weather", "about"]);
		assert!(narrowed.may_use("weather") && !narrowed.may_use("web_search"));
		assert!(
			anybody().may_use("web_search"),
			"and their sibling still has it"
		);

		// The box turns web search off for the household: the member it was
		// left on for loses it too — a ceiling is a ceiling.
		assert!(!allowed_by("web_search", none, false, false));

		// The whole rule, through the shipped path: box ∩ person.
		let box_allows = |name: &str| name != "gen_image";
		let theirs = kid(&["weather", "gen_image"]);
		assert!(allowed_by(
			"weather",
			|n| box_allows(n) && theirs.may_use(n),
			false,
			false
		));
		assert!(
			!allowed_by(
				"gen_image",
				|n| box_allows(n) && theirs.may_use(n),
				false,
				false
			),
			"theirs, but not the box's"
		);
		assert!(
			!allowed_by(
				"web_search",
				|n| box_allows(n) && theirs.may_use(n),
				false,
				false
			),
			"the box's, but not theirs"
		);
	}

	#[test]
	fn execute_is_the_keepers_only_and_never_a_default() {
		// The box's switch is off out of the box, so even its keeper gets no
		// shell until a super says so in Settings.
		assert_eq!(
			knobs::schema().of("assistant.shell").unwrap().default,
			Value::Bool(false),
			"a shell is off, and off is right"
		);
		assert!(!allowed_by(EXECUTE, all, false, true));
		assert!(!allowed_by(EXECUTE, all, false, false));

		// Turned on, it is still only a keeper's turn: a shell here is the
		// super's, and an admin runs the people, not the machine.
		assert!(allowed_by(EXECUTE, all, true, true));
		assert!(!allowed_by(EXECUTE, all, true, false));

		// The tools set has no say either way — `assistant.shell` replaced
		// "named in the whitelist", and `execute` is not one of the tools a
		// keeper can toggle with the rest.
		assert!(allowed_by(EXECUTE, none, true, true));
		assert!(
			!knobs::schema()
				.of("assistant.tools")
				.unwrap()
				.options
				.iter()
				.any(|o| o.name == EXECUTE),
			"a shell is never offered beside the tools"
		);

		// …and the schema handed to the model says the same thing.
		let names = |defs: Vec<Value>| {
			defs
				.iter()
				.map(|d| d["function"]["name"].as_str().unwrap().to_owned())
				.collect::<Vec<_>>()
		};
		assert!(!names(get_tool_definitions(&anybody())).contains(&EXECUTE.into()));
	}

	#[test]
	fn the_woman_style_is_always_stripped() {
		// nsfw is a claim someday, not a server config — no turn sees it
		let styles = |def: &Value| {
			def["function"]["parameters"]["properties"]["style"]["enum"]
				.as_array()
				.cloned()
				.unwrap_or_default()
		};
		let raw = gen_image::definition();
		assert!(
			styles(&raw).iter().any(|v| v == "woman"),
			"the raw schema still has one to strip"
		);
		assert!(
			!styles(&strip_woman_style(&raw))
				.iter()
				.any(|v| v == "woman")
		);
		assert!(
			get_tool_definitions(&Asker {
				keeper: true,
				..Default::default()
			})
			.iter()
			.all(|d| !styles(d).iter().any(|v| v == "woman")),
			"and nothing a turn is handed carries it"
		);
	}
}
