//! The catalogue and the bindings — and that a box with no list asks nobody.
//!
//! Every cell here asks a reader with the turned rows and the environment
//! given explicitly (`…_from`), never the process's: `knobs::resolve_from`'s
//! reason — a test that had to `set_var` would race every other test in the
//! process, and the rule is the thing worth pinning.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::*;

/// Nothing installed: no alias spelled anywhere.
fn nothing(_: &str) -> Option<String> { None }

/// A turned file, as `knobs.json` would hold it.
fn turned(pairs: &[(&str, Value)]) -> BTreeMap<String, Value> {
	pairs
		.iter()
		.map(|(name, value)| ((*name).to_owned(), value.clone()))
		.collect()
}

/// What an installer shipped, as the aliases in `env` order. Cloned per
/// reader: a closure that owns its pairs isn't `Copy`, and one test asks two
/// knobs.
fn installed(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> + Clone {
	let pairs: Vec<(String, String)> = pairs
		.iter()
		.map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
		.collect();
	move |name: &str| {
		pairs
			.iter()
			.find(|(k, _)| k == name)
			.map(|(_, v)| v.clone())
	}
}

/// The one row a job got, or a panic saying what it got instead.
#[track_caller]
fn model(knob: &str, rows: &BTreeMap<String, Value>) -> Row {
	match ask_from(knob, rows, nothing) {
		Asked::Model(row) => row,
		other => panic!("{knob} should have a model, got {other:?}"),
	}
}

/// **A row round-trips, and its key reads back as `set` and nothing else.**
///
/// The write-only promise is the whole reason a row has a key at all: the
/// door's copy of a catalogue is what the page draws, and a key that came
/// back out of it would be a bearer token on a phone screen.
#[test]
fn a_row_round_trips_and_a_key_reads_back_only_as_set() {
	let attic = json!([{
		"name": "attic",
		"url": "http://attic:9000",
		"key": "sk-hidden",
		"caps": ["text>text"],
	}]);
	let rows = turned(&[(CATALOGUE, attic)]);

	let read = written_from(&rows);
	assert_eq!(read.len(), 1, "one row back");
	assert_eq!(read[0], Row {
		name: "attic".into(),
		url: "http://attic:9000".into(),
		key: "sk-hidden".into(),
		caps: vec!["text>text".into()],
	});

	let screen = shown(&read[0]);
	assert_eq!(
		screen,
		json!({
			"name": "attic",
			"url": "http://attic:9000",
			"caps": ["text>text"],
			"key_set": true,
		})
	);
	assert!(
		!screen.to_string().contains("sk-hidden"),
		"a key never rides to a screen: {screen}"
	);
	assert_eq!(shown(&Row::default())["key_set"], json!(false));

	// A row that isn't one costs that row, not the box: a hand-edited file is
	// a file somebody typed, and half of it is better than a panic at boot.
	let mixed = json!([
		{ "name": "attic", "url": "http://attic:9000", "caps": ["text>text"] },
		{ "url": "http://nobody:1", "caps": ["text>text"] },
		"not a row at all",
	]);
	assert_eq!(written_from(&turned(&[(CATALOGUE, mixed)])).len(), 1);
}

/// **The door refuses at the keyboard.** A nameless row, a row that can do
/// nothing and a token nobody declared are all sentences the page shows —
/// cheaper to meet here than at the turn that asks for the model.
#[test]
fn a_model_row_needs_a_name_a_cap_and_a_cap_this_box_knows() {
	let row =
		|name: &str, caps: Value| json!({ "name": name, "url": "http://a", "caps": caps });

	assert_eq!(
		saved(&json!([row("", json!(["text>text"]))]), &[]).unwrap_err(),
		"Every model needs a name — it's what a job asks for."
	);
	assert_eq!(
		saved(&json!([row("attic", json!([]))]), &[]).unwrap_err(),
		"'attic' has to say what it can do."
	);
	assert_eq!(
		saved(&json!([row("attic", json!(["text>speach"]))]), &[]).unwrap_err(),
		"'text>speach' isn't something a model can do here."
	);
	assert_eq!(
		saved(
			&json!([
				row("attic", json!(["text>text"])),
				row("attic", json!(["text>image"])),
			]),
			&[]
		)
		.unwrap_err(),
		"Two models are called 'attic' — a name is how the box says which one."
	);

	// A clean list comes back as the file's shape: trimmed, and with `key_set`
	// — a field only the page's copy has — left behind.
	let saved = saved(
		&json!([{
			"name": " attic ",
			"url": " http://attic:9000 ",
			"caps": ["text>text"],
			"key_set": true,
		}]),
		&[],
	)
	.expect("a clean row saves");
	assert_eq!(
		saved,
		json!([{
			"name": "attic",
			"url": "http://attic:9000",
			"caps": ["text>text"],
		}])
	);
}

/// **A key the page never had is a key that stays.** The page sends a row back
/// without one — it never saw it — so the file keeps the row's own; a typed
/// key replaces it, and `""` is how a keeper takes one away.
#[test]
fn a_saved_catalogue_keeps_the_keys_the_page_never_had() {
	let was = vec![Row {
		name: "attic".into(),
		url: "http://attic:9000".into(),
		key: "sk-old".into(),
		caps: vec!["text>text".into()],
	}];
	let sent = |key: Option<&str>| {
		let mut row =
			json!({ "name": "attic", "url": "http://attic:9000", "caps": ["text>text"] });
		if let Some(key) = key {
			row["key"] = json!(key);
		}
		json!([row])
	};

	let kept = saved(&sent(None), &was).expect("saves");
	assert_eq!(kept[0]["key"], json!("sk-old"), "untouched, so unchanged");
	assert_eq!(
		saved(&sent(Some("sk-new")), &was).expect("saves")[0]["key"],
		json!("sk-new")
	);
	let cleared = saved(&sent(Some("")), &was).expect("saves");
	assert!(cleared[0].get("key").is_none(), "taken away: {cleared}");

	// …and a key is refused a place in a fact, exactly as a `secret` is:
	// facts are plaintext on every member box.
	assert!(holds_a_key(&kept), "a row with a key is not a fact");
	assert!(!holds_a_key(&cleared));
	assert!(!holds_a_key(
		&json!([{ "name": "attic", "caps": ["text>text"] }])
	));
}

/// **A binding that names a row nobody wrote answers with a sentence** — the
/// ask happens, and the keeper hears about it. Never another endpoint behind
/// their back.
#[test]
fn a_binding_that_names_a_missing_row_says_so() {
	let rows = turned(&[(DRAW, json!("gallery"))]);
	assert_eq!(
		ask_from(DRAW, &rows, nothing),
		Asked::Refused("No model called 'gallery' — pick one under Models.".to_owned())
	);
}

/// **A binding held to a cap its row hasn't got answers with a sentence too**,
/// and the sentence is the cap's own words — the same fragment the page's chip
/// shows.
#[test]
fn a_binding_whose_row_cannot_do_the_job_says_so() {
	let rows = turned(&[
		(
			CATALOGUE,
			json!([
				{ "name": "chat", "url": "http://attic:9000", "caps": ["text>text"] },
				{ "name": "pictures", "url": "http://attic:8188", "caps": ["text>image"] },
			]),
		),
		(DRAW, json!("chat")),
	]);
	assert_eq!(
		ask_from(DRAW, &rows, nothing),
		Asked::Refused(
			"chat can't draw pictures — pick a model that can, under Models.".to_owned()
		)
	);

	// The other half of the same rule: **empty means the thinking row**, so a
	// drawing job nobody bound to anything is not a keeper's mistake — it is a
	// box with no model that can draw, and it says *that* in the caller's own
	// words.
	let bound = turned(&[
		(
			CATALOGUE,
			json!([
				{ "name": "chat", "url": "http://attic:9000", "caps": ["text>text"] },
			]),
		),
		(THINKING, json!("chat")),
	]);
	assert_eq!(ask_from(DRAW, &bound, nothing), Asked::None);
	assert_eq!(
		ask_from(THINKING, &bound, nothing),
		Asked::Model(Row {
			name: "chat".into(),
			url: "http://attic:9000".into(),
			key: String::new(),
			caps: vec!["text>text".into()],
		})
	);
	assert_eq!(
		chosen_from(DRAW, &bound, nothing),
		"chat",
		"the dropdown draws what is in force, not an empty box"
	);
	// A job nobody can do and nobody bound: no row at all.
	let bare = turned(&[(
		CATALOGUE,
		json!([
			{ "name": "chat", "url": "http://attic:9000", "caps": ["text>text"] },
		]),
	)]);
	assert_eq!(ask_from(DRAW, &bare, nothing), Asked::None);
	assert_eq!(chosen_from(DRAW, &bare, nothing), "");
}

/// **A box with no list asks nobody — an installer's old spellings included.**
///
/// The rows the old per-purpose knobs implied are gone with the knobs: an
/// upgraded box has no models until the keeper picks rows under Models, and
/// nothing stands in for that. What it must not do is invent one — a name that
/// is not in the catalogue is no model, and every job idles saying so.
#[test]
fn a_box_with_no_list_asks_nobody() {
	for rows in [BTreeMap::new(), turned(&[(CATALOGUE, json!([]))])] {
		assert!(catalogue_from(&rows, nothing).is_empty());
		for knob in [THINKING, QUICK, JUDGE, EMBED, HEAR, DRAW] {
			assert_eq!(ask_from(knob, &rows, nothing), Asked::None, "{knob}");
			assert_eq!(chosen_from(knob, &rows, nothing), "", "{knob}");
		}
	}

	// The spellings an installed box was founded with answer nothing now: the
	// knobs they aliased are out of the table, so the env is plumbed to no
	// reader at all.
	let env = installed(&[
		("TAVLA_UPSTREAM_URL", "http://tarak:8079"),
		("LANLI_HEAR_URL", "http://rubendpc:8077/inference"),
		("LANLI_HEAR_KEY", "sk-hear"),
	]);
	let none = BTreeMap::new();
	assert!(catalogue_from(&none, env.clone()).is_empty());
	assert_eq!(ask_from(HEAR, &none, env), Asked::None);
}

/// **A written catalogue is the whole answer**, and a binding that names one
/// of its rows gets it.
#[test]
fn a_written_catalogue_is_the_whole_answer() {
	let rows = turned(&[(
		CATALOGUE,
		json!([
			{ "name": "attic", "url": "http://attic:9000", "caps": ["text>text"] },
		]),
	)]);
	assert_eq!(catalogue_from(&rows, nothing), written_from(&rows));
	assert_eq!(catalogue_from(&rows, nothing).len(), 1);
	assert_eq!(
		ask_from(THINKING, &rows, nothing),
		Asked::None,
		"nothing is bound"
	);
	assert_eq!(chosen_from(THINKING, &rows, nothing), "");
	// **An empty list is a list.** A keeper who takes every row off has said
	// *no models* — a state the box can hold.
	assert!(catalogue_from(&turned(&[(CATALOGUE, json!([]))]), nothing).is_empty());
	// …and a binding that names a written row answers it, with the row's own
	// address and caps.
	let bound = turned(&[
		(
			CATALOGUE,
			json!([
				{ "name": "attic", "url": "http://attic:9000", "caps": ["text>text"] },
				{ "name": "gallery", "url": "http://attic:8188", "caps": ["text>image"] },
			]),
		),
		(DRAW, json!("gallery")),
	]);
	assert_eq!(model(DRAW, &bound).url, "http://attic:8188");
}

/// A knob that isn't a binding is not a job — the readers say so rather than
/// resolving something that was never a model.
#[test]
fn asking_about_something_that_is_not_a_binding_is_refused() {
	for knob in ["models.catalogue", "assistant.name", "nobody.asked"] {
		assert!(matches!(
			ask_from(knob, &BTreeMap::new(), nothing),
			Asked::Refused(_)
		));
	}
}
