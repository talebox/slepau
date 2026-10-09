//! What a person has decided about their chats, kept on the box so every
//! device agrees: today, the reasoning effort new conversations start at.
//!
//! One small JSON file per user, `data/users/<user>.json`. The effort a
//! particular conversation runs at lives on that conversation
//! (`ClientMetrics::effort`); this is only the default it copies when it
//! is born.

use std::{fs, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::config::data_dir;

/// What a chat thinks at when nobody said otherwise.
pub const DEFAULT_EFFORT: &str = "high";

#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq, Eq)]
pub struct UserSettings {
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub effort: Option<String>,
}

/// The `user` view: the same fields, with the defaults filled in, so a
/// picker never has to know what "unset" means.
#[derive(Debug, Serialize, Clone)]
pub struct UserView {
	pub effort: String,
}

impl UserSettings {
	pub fn effort(&self) -> &str { self.effort.as_deref().unwrap_or(DEFAULT_EFFORT) }

	pub fn view(&self) -> UserView {
		UserView {
			effort: self.effort().to_string(),
		}
	}
}

/// An effort is a short word the upstream understands (`off`, `low`,
/// `high`, `max`, …) — not a sentence, not a path.
pub fn valid_effort(s: &str) -> bool {
	!s.is_empty()
		&& s.len() <= 16
		&& s
			.chars()
			.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn user_file(user: &str) -> PathBuf {
	assert!(
		!user.is_empty() && !user.contains(['/', '\\', '.']),
		"'{user}' isn't a username"
	);
	data_dir().join("users").join(format!("{user}.json"))
}

pub fn load(user: &str) -> UserSettings {
	fs::read_to_string(user_file(user))
		.ok()
		.and_then(|s| serde_json::from_str(&s).ok())
		.unwrap_or_default()
}

pub fn save(user: &str, settings: &UserSettings) -> std::io::Result<()> {
	let path = user_file(user);
	if let Some(dir) = path.parent() {
		fs::create_dir_all(dir)?;
	}
	fs::write(&path, serde_json::to_string_pretty(settings)?)?;
	crate::socket::ping(user, "user", None);
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn unset_reads_as_the_default() {
		let s = UserSettings::default();
		assert_eq!(s.effort(), DEFAULT_EFFORT);
		assert_eq!(s.view().effort, "high");
		let s = UserSettings {
			effort: Some("max".into()),
		};
		assert_eq!(s.view().effort, "max");
	}

	#[test]
	fn an_effort_is_a_short_word() {
		for ok in ["off", "high", "max", "low", "medium", "x1"] {
			assert!(valid_effort(ok), "{ok}");
		}
		for bad in ["", "High", "very high", "../x", "a".repeat(17).as_str()] {
			assert!(!valid_effort(bad), "{bad}");
		}
	}

	#[test]
	fn settings_round_trip_through_json() {
		let s = UserSettings {
			effort: Some("off".into()),
		};
		let back: UserSettings =
			serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
		assert_eq!(back, s);
		// An empty object — what a default user's own save writes — is the
		// defaults.
		let empty: UserSettings = serde_json::from_str("{}").unwrap();
		assert_eq!(empty, UserSettings::default());
	}
}
