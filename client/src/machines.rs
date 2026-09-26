//! The machine registry's client (`docs/dacru.md`): the list of *your*
//! machines and the relabel. Two calls over the same hand-rolled HTTP the
//! rest of the core uses, on the logged-in token — a machines list is
//! asker-scoped like every other read (`docs/kurji.md`), so the door
//! answers only the asker's own.
//!
//! The device key is dacru's to present on *ingest* ([`crate::batch`]); this
//! module never touches it. Nothing here moves or rewrites a tree entry: a
//! relabel sets the label, and the entry stays keyed by its id.

use serde::{Deserialize, Serialize};

/// Where the machine registry lives, like [`crate::hosts`]'s tree doors.
pub const MACHINES: &str = "/kurji/machines";
/// The relabel.
pub const RENAME: &str = "/kurji/machines/rename";

/// One machine of yours, as the door answers it: the id the tree is keyed
/// by, the nice name it is displayed under, and when this box last heard
/// from it (seconds since epoch; `0` is "never").
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct Machine {
	pub id: String,
	#[serde(default)]
	pub name: String,
	#[serde(default)]
	pub seen: u64,
}

/// The list's answer.
#[derive(Debug, Default, Deserialize)]
pub struct Listing {
	#[serde(default)]
	pub machines: Vec<Machine>,
}

#[cfg(feature = "conn")]
mod wire {
	use super::*;
	use crate::conn::{self, Config};

	/// Your machines, oldest name first. The door's own order is the
	/// answer's, so no sorting client-side.
	pub async fn list(cfg: &Config, token: &str) -> Result<Vec<Machine>, String> {
		let (status, body) = conn::get_raw(cfg, MACHINES, Some(token)).await?;
		if !(200..300).contains(&status) {
			return Err(format!("the node answered {status}: {}", answer_of(&body)));
		}
		let listing: Listing = serde_json::from_slice(&body)
			.map_err(|_| "the node's answer didn't make sense".to_string())?;
		Ok(listing.machines)
	}

	/// Relabel one of your machines. The node's answer — the machine as it
	/// now reads — or its sentence.
	pub async fn rename(
		cfg: &Config,
		token: &str,
		name: &str,
		to: &str,
	) -> Result<Machine, String> {
		let body = serde_json::json!({ "name": name, "to": to }).to_string();
		let (status, answer) = conn::post_raw(
			cfg,
			RENAME,
			Some(token),
			"application/json",
			body.as_bytes(),
		)
		.await?;
		if !(200..300).contains(&status) {
			return Err(format!("{status}: {}", answer.trim()));
		}
		serde_json::from_str(&answer)
			.map_err(|_| "the node's answer didn't make sense".to_string())
	}

	fn answer_of(body: &[u8]) -> String {
		let text = String::from_utf8_lossy(body);
		let text = text.trim();
		if text.is_empty() {
			"nothing to say".into()
		} else {
			text.to_owned()
		}
	}
}

#[cfg(feature = "conn")]
pub use wire::{list, rename};

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_machine_reads_the_doors_shape() {
		let listing: Listing = serde_json::from_str(
			r#"{"machines":[{"id":"babab_dabab","name":"laptop","seen":7}]}"#,
		)
		.unwrap();
		assert_eq!(listing.machines, vec![Machine {
			id: "babab_dabab".into(),
			name: "laptop".into(),
			seen: 7
		}]);
		// A legacy tree the box has never heard from answers a name and 0
		let m: Machine =
			serde_json::from_str(r#"{"id":"babab_dabab","name":"laptop"}"#).unwrap();
		assert_eq!(m.seen, 0);
	}
}
