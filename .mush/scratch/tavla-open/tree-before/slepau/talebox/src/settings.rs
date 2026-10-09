//! **`talebox settings`** — the shell's door to a stopped box's knobs
//! (`docs/auth_super.md`, §9).
//!
//! A *running* box is turned from the settings page: auth is the only writer
//! of `knobs.json`, and it seals what it writes. This is the other door — the
//! one for a box that isn't serving yet, or isn't serving any more:
//!
//! ```text
//! talebox settings                          # every setting, and where its value comes from
//! talebox settings models.thinking          # one
//! talebox settings models.thinking attic    # turn it
//! talebox settings models.thinking --unset  # back to default
//! ```
//!
//! It writes the file and **does not seal** — sealing is auth's, on the pen
//! it holds, and a CLI that sealed would be a second writer with no lock. The
//! next save from the page carries these along; a keeper who only ever uses
//! the shell has the file, which is what every service on the box reads.
//!
//! Beside `spine … config` rather than inside it, because they are two
//! different stores now: the spine's config rows are the core's own
//! bookkeeping, and the box's settings are one file every service reads.

use clap::Args;
use common::knobs::{self, Kind, Origin};
use serde_json::Value;

#[derive(Args)]
pub struct SettingsArgs {
	/// The knob, dotted — `models.thinking`. Left out, every setting is listed.
	pub name: Option<String>,
	/// What to turn it to. Left out, its value is printed.
	pub value: Option<String>,
	/// Back to the default: the row goes, and whatever the box's config says
	/// is what is underneath again.
	#[arg(long)]
	pub unset: bool,
}

pub fn run(args: SettingsArgs) -> Result<(), String> {
	let schema = knobs::schema();

	let Some(name) = args.name else {
		for knob in &schema.knobs {
			let (value, origin) = knobs::resolve(&knob.name);
			println!(
				"{}\t{}\t{}",
				knob.name,
				shown(knob.kind, &value),
				said(&origin)
			);
		}
		return Ok(());
	};

	let Some(knob) = schema.of(&name) else {
		return Err(format!(
			"'{name}' isn't a setting this box has. `talebox settings` lists them."
		));
	};

	if args.unset {
		let mut rows = knobs::turned();
		let had = rows.remove(&name).is_some();
		knobs::write(&rows).map_err(|e| e.to_string())?;
		let (value, origin) = knobs::resolve(&name);
		println!(
			"{name}: {} \u{2014} {}",
			shown(knob.kind, &value),
			if had {
				said(&origin)
			} else {
				"already the default".into()
			}
		);
		return Ok(());
	}

	let Some(text) = args.value else {
		let (value, origin) = knobs::resolve(&name);
		println!("{}\t{}", shown(knob.kind, &value), said(&origin));
		return Ok(());
	};

	// JSON when it parses, so a list or a number arrives as one; a bare word
	// is the string it looks like — the same forgiveness `spine … config` has.
	let value = serde_json::from_str::<Value>(&text).unwrap_or(Value::String(text));
	// **The kind's own shape, before anything is written** — `1d` into a
	// seconds knob used to land in the file and read as zero, with no failure
	// anywhere (`common::knobs::holds`).
	knobs::holds(knob, &value)?;
	let mut rows = knobs::turned();
	rows.insert(name.clone(), value);
	knobs::write(&rows).map_err(|e| e.to_string())?;
	let (value, _) = knobs::resolve(&name);
	println!("{name}: {}, set here.", shown(knob.kind, &value));
	Ok(())
}

/// What a value looks like on a terminal — and a secret never looks like
/// itself, whoever is reading.
fn shown(kind: Kind, value: &Value) -> String {
	if kind.is_secret() {
		return match value.as_str() {
			Some(v) if !v.is_empty() => "set".into(),
			_ => "not set".into(),
		};
	}
	// A catalogue's keys are secrets wearing a list: each row answers
	// `key_set`, and the token stays on the box (`common::models::shown_all`).
	if kind == Kind::Catalogue {
		return common::models::shown_all(value).to_string();
	}
	match value {
		Value::String(s) if s.is_empty() => "\u{2014}".into(),
		Value::String(s) => s.clone(),
		v => v.to_string(),
	}
}

/// Where it came from, in the same three words the page uses.
fn said(origin: &Origin) -> String {
	match origin {
		Origin::Default => "default".into(),
		Origin::Env { name } => format!("from the box's config ({name})"),
		Origin::Set => "set here".into(),
	}
}
