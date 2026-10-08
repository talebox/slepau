//! The resolver's rule, and the schema's own promises.
//!
//! The rule is the thing worth pinning: a row beats env, env beats the
//! default, and *back to default* is the row going away — because that is
//! what makes "the phone wins over what the installer shipped" and "law 4"
//! the same sentence.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::*;

fn no_env(_: &str) -> Option<String> { None }

fn rows(pairs: &[(&str, Value)]) -> BTreeMap<String, Value> {
	pairs
		.iter()
		.map(|(k, v)| ((*k).to_owned(), v.clone()))
		.collect()
}

/// **A row beats env beats the default**, and dropping the row uncovers what
/// was underneath rather than freezing today's answer.
#[test]
fn the_phone_wins_over_the_installer_and_the_installer_over_the_default() {
	let installed = |key: &str| (key == "LOOK_BUDGET").then(|| "12".to_owned());

	let (v, from) = resolve_from("librarian.looks_per_sweep", &BTreeMap::new(), no_env);
	assert_eq!(v, json!(64), "nobody has said");
	assert_eq!(from, Origin::Default);

	let (v, from) = resolve_from("librarian.looks_per_sweep", &BTreeMap::new(), installed);
	assert_eq!(v, json!(12));
	assert_eq!(from, Origin::Env {
		name: "LOOK_BUDGET".into()
	});

	let turned = rows(&[("librarian.looks_per_sweep", json!(7))]);
	let (v, from) = resolve_from("librarian.looks_per_sweep", &turned, installed);
	assert_eq!(v, json!(7), "the phone wins");
	assert_eq!(from, Origin::Set);

	// Back to default drops the row — and the installer's value is what is
	// left, not the number that happened to be in force this morning.
	let (v, from) = resolve_from("librarian.looks_per_sweep", &BTreeMap::new(), installed);
	assert_eq!(v, json!(12));
	assert_eq!(from, Origin::Env {
		name: "LOOK_BUDGET".into()
	});
}

/// The spellings are tried **in the order the table writes them**, so a box
/// that sets both the service-prefixed name and the bare one gets the
/// answer the installer meant.
#[test]
fn the_env_spellings_are_tried_in_order() {
	let both = |key: &str| match key {
		"LANLI_LOOK_BUDGET" => Some("11".to_owned()),
		"LOOK_BUDGET" => Some("12".to_owned()),
		_ => None,
	};
	let (v, from) = resolve_from("librarian.looks_per_sweep", &BTreeMap::new(), both);
	assert_eq!(v, json!(11));
	assert_eq!(from, Origin::Env {
		name: "LANLI_LOOK_BUDGET".into()
	});

	// …and an empty one is not an answer: an installer that exported the
	// variable and left it blank has said nothing.
	let blank = |key: &str| match key {
		"LANLI_LOOK_BUDGET" => Some(String::new()),
		"LOOK_BUDGET" => Some("12".to_owned()),
		_ => None,
	};
	assert_eq!(
		resolve_from("librarian.looks_per_sweep", &BTreeMap::new(), blank).0,
		json!(12)
	);
}

/// **An env string is one string; a knob has a shape.** The coercion happens
/// here, once, so `TOOL_WHITELIST=weather,about` and a saved
/// `["weather","about"]` are the same value by the time anybody reads them.
#[test]
fn an_env_string_arrives_in_the_knobs_own_shape() {
	let set =
		|v: &'static str| move |key: &str| (key == "TOOL_WHITELIST").then(|| v.to_owned());
	assert_eq!(
		resolve_from("assistant.tools", &BTreeMap::new(), set("weather, about")).0,
		json!(["weather", "about"]),
		"comma-separated, trimmed"
	);

	let days = |key: &str| (key == "POOL_SCRUB_EVERY_SECS").then(|| "3600".to_owned());
	assert_eq!(
		resolve_from("storage.scrub_every", &BTreeMap::new(), days).0,
		json!(3600)
	);
}

/// A name the table doesn't have degrades; it does not panic a boot.
#[test]
fn a_knob_nobody_wrote_down_is_not_a_boot_failure() {
	let (v, from) = resolve_from("nobody.asked", &BTreeMap::new(), no_env);
	assert_eq!(v, Value::Null);
	assert_eq!(from, Origin::Default);
}

/// **Empty means all of them** for a `set_of`: a tool defaults to yes and is
/// taken away, which is the opposite default from a grant and the reason
/// tools are a claim rather than a cap (docs/auth_super.md, §11).
#[test]
fn an_empty_set_of_allows_everything() {
	assert!(
		super::list("assistant.tools").is_empty(),
		"the shipped default"
	);
	assert!(super::allows("assistant.tools", "weather"));
	assert!(super::allows("assistant.tools", "anything at all"));
}

/// The schema itself has to hold: every knob names a group that exists, every
/// name is unique and dotted, every one has a sentence, and every `one_of` /
/// `set_of` offers something to pick.
#[test]
fn the_settings_table_is_whole() {
	let schema = super::schema();
	assert!(!schema.knobs.is_empty() && !schema.groups.is_empty());

	let mut seen: Vec<&str> = vec![];
	for knob in &schema.knobs {
		assert!(
			schema.groups.iter().any(|g| g.name == knob.group),
			"{} is in group '{}', which no [[group]] declares",
			knob.name,
			knob.group
		);
		assert!(
			knob.name.contains('.'),
			"{} is not a dotted knob name",
			knob.name
		);
		assert!(
			!seen.contains(&knob.name.as_str()),
			"{} is in the table twice",
			knob.name
		);
		seen.push(&knob.name);
		assert!(
			!knob.sentence.is_empty() && !knob.title.is_empty(),
			"{} needs a title and a sentence — the page has nothing else to say",
			knob.name
		);
		if matches!(knob.kind, Kind::OneOf | Kind::SetOf) {
			assert!(
				!knob.options.is_empty(),
				"{} is a pick, and offers nothing to pick",
				knob.name
			);
		}
		// The default is written here and nowhere else, so it has to be of
		// the kind it claims.
		let ok = match knob.kind {
			Kind::Bool => knob.default.is_boolean(),
			Kind::Secs | Kind::Bytes | Kind::Count => knob.default.is_u64(),
			Kind::SetOf => knob.default.is_array(),
			Kind::Claims => knob.default.is_object(),
			// A catalogue's rows, written by the keeper and by nobody else:
			// an empty list is the one the box infers over, never a default
			// somebody shipped.
			Kind::Catalogue => knob.default.is_array(),
			// A binding nobody has turned names no row: the fallback to the
			// thinking model is `common::models::ask`'s rule, not a name
			// written into the table — a default naming a row the default
			// catalogue hasn't got would be a promise nothing keeps.
			Kind::Binding => knob.default == json!(""),
			_ => knob.default.is_string(),
		};
		assert!(
			ok,
			"{}'s default {:?} isn't a {:?}",
			knob.name, knob.default, knob.kind
		);
	}

	// A `one_of`'s default has to be one of the things it offers, or the
	// chips render with nothing lit.
	for knob in schema.knobs.iter().filter(|k| k.kind == Kind::OneOf) {
		let default = knob.default.as_str().unwrap_or_default();
		assert!(
			knob.options.iter().any(|o| o.name == default),
			"{}'s default '{default}' is not one of its options",
			knob.name
		);
	}

	// **A binding is held to a cap, and there is only one vocabulary.** Every
	// `cap` names a `[[cap]]` row, and only a binding may require one — the
	// reader refuses a row that hasn't got it, so a binding whose cap nobody
	// declared is a job nothing can ever do.
	for knob in &schema.knobs {
		if knob.kind == Kind::Binding {
			assert!(
				schema.knows_cap(&knob.cap),
				"{} is bound to '{}', which no [[cap]] declares",
				knob.name,
				knob.cap
			);
		} else {
			assert!(
				knob.cap.is_empty(),
				"{} requires a cap it can't have",
				knob.name
			);
		}
	}
	assert!(
		!schema.caps.is_empty(),
		"the box knows no capacities at all"
	);
	let mut caps: Vec<&str> = vec![];
	for cap in &schema.caps {
		let (input, output) = cap
			.name
			.split_once('>')
			.unwrap_or_else(|| panic!("'{}' is not an `input>output` cap", cap.name));
		assert!(
			!input.is_empty() && !output.is_empty() && !output.contains('>'),
			"'{}' is not an `input>output` cap",
			cap.name
		);
		assert!(!cap.sentence.is_empty(), "'{}' says nothing", cap.name);
		assert!(
			!caps.contains(&cap.name.as_str()),
			"'{}' is twice",
			cap.name
		);
		caps.push(&cap.name);
	}

	// **The vocabulary's newest word is the complement of hearing**, and it
	// is a capacity and nothing more: no binding asks for `text>audio` yet, so
	// nothing else in the box holds it (docs/auth_super.md, §10).
	assert!(
		schema.knows_cap("text>audio"),
		"the box no longer knows it can speak"
	);
}

/// **The old model knobs are out of the table, every one of them.**
///
/// They were kept whole for one reason — the inference that carried an
/// upgraded box over (`common::models::inferred`) — and that bridge is gone
/// with them, so a name that is not in the table is not a setting: an upgraded
/// box has no models until the keeper picks rows under Models. The trade is
/// written down in the header of `config/knobs.toml` and `docs/auth_super.md`
/// §10.
#[test]
fn no_old_model_knob_is_a_setting_any_more() {
	let schema = super::schema();
	for name in [
		"models.big",
		"models.big_name",
		"models.small",
		"models.small_name",
		"models.embed_name",
		"models.transcriber",
		"models.transcriber_name",
		"models.transcriber_key",
		"models.images",
		"models.vision",
	] {
		assert!(
			schema.of(name).is_none(),
			"{name} is still a setting, and nothing reads it any more"
		);
	}

	// …and the Models band is the list and its six bindings, nothing else.
	let mut said: Vec<&str> = schema
		.knobs
		.iter()
		.filter(|knob| knob.group == "models")
		.map(|knob| knob.name.as_str())
		.collect();
	said.sort_unstable();
	assert_eq!(said, [
		"models.catalogue",
		"models.draw",
		"models.embed",
		"models.hear",
		"models.judge",
		"models.quick",
		"models.thinking",
	]);
}

/// **A secret never comes back.** The kind is the whole mechanism, so
/// anything holding a key has to declare it and the page shows `set` /
/// `not set` rather than the value.
#[test]
fn anything_that_holds_a_key_is_a_secret() {
	for knob in &super::schema().knobs {
		if knob.name.ends_with("_key") {
			assert!(
				knob.kind.is_secret(),
				"{} holds a key and isn't a secret",
				knob.name
			);
		}
	}
}

/// **The scope is the wire's whole rule**: `family` is the only word a cargo
/// may carry, and the two register keys can never collide.
#[test]
fn a_scope_says_who_a_row_is_for() {
	let family = Scope::Family;
	let mine = Scope::Box {
		node: "lusab".into(),
	};
	let theirs = Scope::Box {
		node: "kabab".into(),
	};

	assert!(family.is_family() && !mine.is_family());
	assert!(mine.is_for("lusab") && !mine.is_for("kabab"));
	assert!(!family.is_for("lusab"), "the family's row is nobody's own");

	// One name, three registers — distinct keys, so a box override can never
	// overwrite the family's word in the same slot.
	assert_eq!(family.key("assistant.name"), "family/assistant.name");
	assert_eq!(mine.key("assistant.name"), "box/lusab/assistant.name");
	assert_ne!(family.key("assistant.name"), theirs.key("assistant.name"));

	// …and the serde spelling the ops carry is stable: a unit scope is the
	// bare word, a box names itself.
	assert_eq!(serde_json::to_value(&family).unwrap(), json!("family"));
	assert_eq!(
		serde_json::to_value(&mine).unwrap(),
		json!({ "box": { "node": "lusab" } })
	);
	assert_eq!(
		serde_json::from_value::<Scope>(json!("family")).unwrap(),
		Scope::Family
	);
}

/// **A value the kind can't hold never reaches the file.** The doors ask it
/// (`auth::knobs::save` and `talebox::settings`, `common::knobs::holds`); the
/// rule lives here because it is about the schema and not about a door. A
/// `secs` row holding `"1d"` reads as zero — the binary's own answer — while
/// the page prints `undefined`: turned, and meaning nothing, with no failure
/// anywhere to say so.
#[test]
fn a_value_the_kind_cannot_hold_is_refused() {
	let schema = schema();
	let of = |name: &str| schema.of(name).unwrap();

	// The seconds knob somebody typed a duration into.
	let why = holds(of("signin.lasts"), &json!("1d")).unwrap_err();
	assert!(why.contains("seconds"), "{why}");
	assert!(holds(of("signin.lasts"), &json!(3600)).is_ok());
	// A toggle that got a number, a list that got a word, a pick outside its
	// own choices.
	assert!(holds(of("assistant.shell"), &json!(1)).is_err());
	assert!(holds(of("assistant.tools"), &json!("weather")).is_err());
	assert!(holds(of("updates.channel"), &json!("sometimes")).is_err());
	assert!(holds(of("updates.channel"), &json!("canary")).is_ok());
	// The two kinds with a shape of their own are not asked here: their own
	// readers name the row they refused (`models::saved`).
	assert!(holds(of("models.catalogue"), &json!("nonsense")).is_ok());
	assert!(holds(of("models.thinking"), &json!(7)).is_ok());
}

/// **A `zone` row is held to the database, not to words.** Empty is *the
/// machine's own* — the row's shipped default — and every other value has to be
/// a name this box can parse, so a keeper cannot set a clock the box would
/// silently not be on (the reader's own fallback is a line in the log, and a log
/// is not where a setting should go wrong). The parse, not the page's list: an
/// installer's alias (`US/Eastern`) is the same clock as `America/New_York`, and
/// the CLI takes it.
#[test]
fn a_zone_knob_takes_a_zone_name_and_not_a_word() {
	let schema = schema();
	let zone = schema.of("household.zone").expect("the house's clock");
	assert_eq!(zone.kind, Kind::Zone);
	assert!(
		holds(zone, &json!("")).is_ok(),
		"empty is the machine's own"
	);
	assert!(holds(zone, &json!("America/New_York")).is_ok());
	assert!(
		holds(zone, &json!("US/Eastern")).is_ok(),
		"an alias is a clock"
	);
	assert!(holds(zone, &json!(5)).is_err(), "and not a number");
	let why = holds(zone, &json!("Mars/Olympus")).unwrap_err();
	assert!(why.contains("zone name"), "{why}");
}
