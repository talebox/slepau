//! The definition for samn's database values
//!
//! ## The keys
//!
//! Every record a radio node leaves is keyed `samn_<node>[_<limb>]` —
//! `samn_babab_dabab`, `samn_babab_dabab_01`. The prefix is the point: the
//! log is one database for the whole box, so without it every sensor in
//! the house surfaced as its own pseudo-service beside `auth` and `chunk`,
//! and a reader asking for "everything samn wrote" had to ask for
//! *everything*. Keys are built and read here so the grammar has one home:
//! [`node_key`], [`limb_key`], [`WILDCARD`], [`parse_key`].
//!
//! Records written under the old bare keys are still in the log — sonnerie
//! is append-only, nothing migrates — and simply stop being read. The
//! rename is append-time only; see the recording rulebook in
//! `docs/ui/vreji.md`.

use base64::prelude::*;
use proquint::Quintable;
use samn_common::node::{Limb, LimbId, NodeId, NodeInfo};
use serde::{Deserialize, Serialize};

use crate::{proquint::Proquint, vreji::log_samn};

/// The prefix every samn key carries. One closed-set service name, not one
/// pseudo-service per radio node.
pub const PREFIX: &str = "samn";
/// Every samn record, and nothing else — what a reader scans instead of
/// the whole log.
pub const WILDCARD: &str = "samn_%";

pub fn encode_binary_base64<T: Serialize>(v: &T) -> String {
	BASE64_STANDARD.encode(postcard::to_vec::<T, 32>(v).unwrap())
}
pub fn decode_binary_base64<'a, T: Deserialize<'a>>(v: &'a mut [u8]) -> T {
	let input = v.to_owned();
	BASE64_STANDARD.decode_slice(input, v).unwrap();
	postcard::from_bytes(v).unwrap()
}

/// A node's own key — where its [`NodeInfo`] lands.
pub fn node_key(id: NodeId) -> String { format!("{PREFIX}_{}", id.to_quint()) }
/// One limb of one node. Hex, uppercase, two digits, as it always was.
pub fn limb_key(id: NodeId, limb: LimbId) -> String {
	format!("{}_{limb:02X}", node_key(id))
}

/// The node (and limb, when there is one) a key names.
///
/// `None` for anything that isn't samn's — the wildcard is scoped, but a
/// reader that ever sees a foreign key must skip it rather than parse an
/// `auth_login` as a proquint.
pub fn parse_key(key: &str) -> Option<(Proquint<NodeId>, Option<LimbId>)> {
	let mut parts = key.split('_');
	if parts.next()? != PREFIX {
		return None;
	}
	// A node id is two quints (`babab_dabab`), so it is two parts.
	let id = format!("{}_{}", parts.next()?, parts.next()?);
	let id = Proquint::<NodeId>::from_quint(&id).ok()?;
	let limb = match parts.next() {
		Some(v) => Some(LimbId::from_str_radix(v, 16).ok()?),
		None => None,
	};
	// `samn_babab_dabab_01_whatever` is not a key this module wrote.
	parts.next().is_none().then_some((id, limb))
}

/// Logs limbs as `samn_<node>_<limb>`.
pub fn log_limbs(id: NodeId, limbs: &[Limb]) {
	for limb in limbs {
		log_samn(&limb_key(id, limb.0), encode_binary_base64(limb));
	}
}
pub fn log_info(id: NodeId, info: &NodeInfo) {
	log_samn(&node_key(id), encode_binary_base64(info));
}

#[cfg(test)]
mod tests {
	use samn_common::node::{Actuator, LimbType};

	use super::*;

	#[test]
	fn a_key_says_samn_and_round_trips() {
		let quint = Proquint::<NodeId>::from(16u32).to_quint();
		assert_eq!(node_key(16), format!("samn_{quint}"));
		assert_eq!(limb_key(16, 9), format!("samn_{quint}_09"));

		assert_eq!(parse_key(&node_key(16)), Some((16u32.into(), None)));
		assert_eq!(
			parse_key(&limb_key(16, 0xAB)),
			Some((16u32.into(), Some(0xAB)))
		);
		// The log is one database for the box: everyone else's keys are
		// skipped, never parsed as a node.
		assert_eq!(parse_key("auth_login"), None);
		assert_eq!(parse_key("chunk_view"), None);
		assert_eq!(parse_key("samn_babab"), None);
	}

	/// The writes ride the batching writer now, so a radio packet neither
	/// blocks on a transaction nor panics when one fails.
	#[test]
	fn a_reading_lands_under_its_samn_key() {
		let since = crate::test_env::own_home_since();
		log_limbs(2048, &[Limb(9, LimbType::Actuator(Actuator::Light(true)))]);

		let records = crate::test_env::keyed_since(&limb_key(2048, 9), since);
		assert_eq!(records.len(), 1, "one reading, one record");
		let mut bytes = records[0].clone().into_bytes();
		let limb: Limb = decode_binary_base64(&mut bytes);
		assert_eq!(limb.0, 9);
	}
}
