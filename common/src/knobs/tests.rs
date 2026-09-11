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
	let installed =
		|key: &str| (key == "UPSTREAM_URL").then(|| "http://tarak:8080".to_owned());

	let (v, from) = resolve_from("models.big", &BTreeMap::new(), no_env);
	assert_eq!(v, json!(""), "nobody has said");
	assert_eq!(from, Origin::Default);

	let (v, from) = resolve_from("models.big", &BTreeMap::new(), installed);
	assert_eq!(v, json!("http://tarak:8080"));
	assert_eq!(from, Origin::Env {
		name: "UPSTREAM_URL".into()
	});

	let turned = rows(&[("models.big", json!("http://attic:9000"))]);
	let (v, from) = resolve_from("models.big", &turned, installed);
	assert_eq!(v, json!("http://attic:9000"), "the phone wins");
	assert_eq!(from, Origin::Set);

	// Back to default drops the row — and the installer's value is what is
	// left, not the number that happened to be in force this morning.
	let (v, from) = resolve_from("models.big", &BTreeMap::new(), installed);
	assert_eq!(v, json!("http://tarak:8080"));
	assert_eq!(from, Origin::Env {
		name: "UPSTREAM_URL".into()
	});
}

/// The spellings are tried **in the order the table writes them**, so a box
/// that sets both the service-prefixed name and the bare one gets the
/// answer the installer meant.
#[test]
fn the_env_spellings_are_tried_in_order() {
	let both = |key: &str| match key {
		"TAVLA_UPSTREAM_URL" => Some("http://first".to_owned()),
		"UPSTREAM_URL" => Some("http://second".to_owned()),
		_ => None,
	};
	let (v, from) = resolve_from("models.big", &BTreeMap::new(), both);
	assert_eq!(v, json!("http://first"));
	assert_eq!(from, Origin::Env {
		name: "TAVLA_UPSTREAM_URL".into()
	});

	// …and an empty one is not an answer: an installer that exported the
	// variable and left it blank has said nothing.
	let blank = |key: &str| match key {
		"TAVLA_UPSTREAM_URL" => Some(String::new()),
		"UPSTREAM_URL" => Some("http://second".to_owned()),
		_ => None,
	};
	assert_eq!(
		resolve_from("models.big", &BTreeMap::new(), blank).0,
		json!("http://second")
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
			// The `90d,12m` string the reader already parses — the page
			// composes it from two counts, so nobody types it.
			Kind::Retention => knob.default.is_string(),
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
	assert_eq!(family.key("models.big"), "family/models.big");
	assert_eq!(mine.key("models.big"), "box/lusab/models.big");
	assert_ne!(family.key("models.big"), theirs.key("models.big"));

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
