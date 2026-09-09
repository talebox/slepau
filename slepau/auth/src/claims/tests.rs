//! The claims table: that it holds, and that the four shapes it knows are
//! the four shapes the doors used to know by hand.

use serde_json::json;

use super::*;

/// Every claim names a control and a hand, every one has a sentence, and no
/// name is in the table twice. A claim with no sentence is a control on a
/// screen with nothing to say about itself.
#[test]
fn the_claims_table_is_whole() {
	let table = table();
	assert!(!table.claims.is_empty());

	let mut seen: Vec<&str> = vec![];
	for claim in &table.claims {
		assert!(
			!seen.contains(&claim.name.as_str()),
			"{} is in the table twice",
			claim.name
		);
		seen.push(&claim.name);
		assert!(
			!claim.sentence.is_empty() && !claim.title.is_empty(),
			"{} needs a title and a sentence",
			claim.name
		);
		if claim.kind == Kind::SetOf && !claim.reserved() {
			assert!(
				!claim.options.is_empty(),
				"{} is a set of things and offers none",
				claim.name
			);
		}
	}
}

/// **The four the doors used to know by hand**, still known — the table is a
/// lift, not a rewrite, so nothing a box already saved stops reading.
#[test]
fn the_shapes_the_doors_always_knew_are_the_shapes_the_table_says() {
	assert!(shape("media_limit", &json!(5_000_000_000u64)).is_ok());
	let why = shape("media_limit", &json!("10gb")).unwrap_err();
	assert!(why.contains("media_limit"), "{why}");

	assert!(shape("caps", &json!(["status:read"])).is_ok());
	assert!(
		shape("caps", &json!("status:read")).is_ok(),
		"one is a list of one"
	);
	assert!(shape("caps", &json!(7)).is_err());

	assert!(shape("home", &json!("lusab")).is_ok());
	let why = shape("home", &json!("nowhere")).unwrap_err();
	assert!(why.contains("proquint"), "{why}");

	assert!(shape("photo", &json!("data:image/png;base64,…")).is_ok());
	assert!(shape("photo", &json!(5)).is_err());

	// A claim the table has never heard of is a service's business.
	assert!(shape("tavla_voice", &json!({ "pitch": "low" })).is_ok());
}

/// **The new one.** `tools` is a claim and not a `tavla:tool:<name>` cap
/// because the two have opposite defaults: a grant defaults to *no* and
/// `can()` short-circuits to *yes* for a super, while a tool defaults to
/// *yes* for everyone and is taken away. Forcing one through the other makes
/// the toggles lie.
#[test]
fn tools_is_a_list_of_names_and_empty_means_the_boxs_list() {
	assert!(shape("tools", &json!(["weather", "about"])).is_ok());
	assert!(shape("tools", &json!([])).is_ok());
	assert!(shape("tools", &json!(3)).is_err());

	let none = crate::UserClaims::default();
	assert!(
		none.may_use("weather") && none.may_use("web_search"),
		"nobody has narrowed this member, so the box's list is theirs"
	);

	let narrowed = crate::UserClaims {
		tools: ["weather".to_string()].into(),
		..Default::default()
	};
	assert!(narrowed.may_use("weather"));
	assert!(
		!narrowed.may_use("web_search"),
		"a tool taken away is taken away"
	);
}

/// **The settings page keeps one tools list.** `tools` and `caps` are a
/// person's — set on their record or their invite, never a household default:
/// the box's own knob (`assistant.tools`) is the one tools list a keeper
/// turns, and a grant handed to everyone — including whoever is invited
/// next — is a door left open, not a default. `home` and the media room stay
/// everyone's to set.
#[test]
fn tools_and_grants_are_a_persons_never_a_household_default() {
	let table = table();
	for name in ["tools", "caps"] {
		assert!(
			!table.of(name).unwrap().everyone,
			"{name} is set on a person, not on the household"
		);
	}
	for name in ["home", "media_limit"] {
		assert!(
			table.of(name).unwrap().everyone,
			"{name} is a household default"
		);
	}
}

/// **The box's own, by name.** `user`, `role`, `iat` and `exp` are decided by
/// the login and the clock; the screens never show them, and the edit door
/// refuses them with a sentence rather than saving a claim that quietly does
/// nothing at the next login.
#[test]
fn the_boxs_own_names_are_reserved_and_no_screen_draws_them() {
	for name in ["user", "role", "iat", "exp"] {
		assert!(reserved(name), "{name} is the box's");
		assert!(
			!shown().iter().any(|c| c.name == name),
			"{name} must not be a control on any screen"
		);
	}
	for name in ["home", "media_limit", "tools", "caps", "photo", "birthday"] {
		assert!(!reserved(name), "{name} is somebody's to set");
	}
	// …and a name the table has never heard of is nobody's business but the
	// service that reads it — it is not reserved, it is just not drawn.
	assert!(!reserved("tavla_voice"));
}

/// A claim already on a record that the table doesn't name is shown as it
/// is, with a `×` — removable, never addable from a screen. The map stays
/// open for services, not for keyboards.
#[test]
fn a_claim_the_table_never_heard_of_is_still_shown_to_be_removed() {
	let held = [
		("home".to_string(), json!("lusab")),
		("tavla_voice".to_string(), json!({ "pitch": "low" })),
	]
	.into();
	assert_eq!(strangers(&held), vec!["tavla_voice".to_string()]);
}
