use std::{
	collections::{BTreeMap, HashMap},
	time::SystemTime,
};

use common::{
	proquint::Proquint,
	samn::{WILDCARD, decode_binary_base64, limb_key, parse_key},
};
use log::info;
use rand::{RngExt, rng};
use samn_common::node::{Limb, LimbId, LimbType, NodeId, NodeInfo};
use serde::{Deserialize, Serialize};
use sonnerie::Wildcard;

use crate::db::{DB, NodeUiData};

#[derive(Serialize, Deserialize, Debug)]
pub struct LimbPreview {
	pub id: LimbId,
	pub data: LimbType,
	/// Last message received, in epoch seconds
	pub last: u64,
}

/// This function is quicker because it recuses logs once to update cache in DB
///
/// Then it just uses the updated cache to answer back.
pub fn node_previews_with_cache(
	db: &mut DB,
	node_id: Option<Proquint<NodeId>>,
) -> HashMap<Proquint<NodeId>, NodePreview> {
	if db.limbs_cache.len() < db.addresses.len() {
		// Cache not built, doing that
		let node_previews = node_previews(db, WILDCARD.into());
		for (node_id, v) in node_previews {
			db.limbs_cache.insert(
				node_id.inner(),
				v.limbs
					.into_iter()
					.map(|(id, limb)| Limb(id, limb.data))
					.collect(),
			);
		}
	}

	// Return cached values
	db.limbs_cache
		.iter()
		.filter(|(n_id, _)| {
			node_id
				.map(|node_id| node_id.inner() == **n_id)
				.unwrap_or(true)
		})
		.map(|(node_id, limbs)| {
			let (last, uptime, info) = db
				.radio_info
				.get(node_id)
				.map(|(_, last, uptime, info)| (*last, *uptime, info.clone()))
				.unwrap_or((0, 0, None));
			(Proquint::<NodeId>::from(*node_id), NodePreview {
				ui: db.node_ui_data.get(node_id).cloned().unwrap_or_default(),
				id: Proquint::<NodeId>::from(*node_id),
				info,
				limbs: limbs
					.iter()
					.map(|Limb(id, limb)| {
						(*id, LimbPreview {
							id: *id,
							data: limb.clone(),
							last: last / 1_000_000_000,
						})
					})
					.collect(),
				last: last / 1_000_000_000,
				uptime,
			})
		})
		.collect()

	// Default::default()
}

#[derive(Serialize, Default, Deserialize, Debug)]
pub struct NodePreview {
	pub ui: NodeUiData,
	pub id: Proquint<NodeId>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub info: Option<NodeInfo>,
	pub limbs: HashMap<LimbId, LimbPreview>,
	/// Last message received, in epoch seconds
	pub last: u64,
	/// Node uptime, in seconds
	pub uptime: u32,
}

/// Node Previews agregattes all latest known data about X key.
pub fn node_previews(db: &DB, key: String) -> HashMap<Proquint<NodeId>, NodePreview> {
	// The window the dropoff below samples by is the records themselves, not
	// `now`: `x` says where a record sits between the oldest and the newest
	// record this selection holds, so the newest is `x = 0` and is never
	// dropped — the one record a preview cannot do without. Measured to
	// `now`, a selection of a single record made that record's own age the
	// whole window, so it read as `x = 1`, "the oldest", and went with 98.98 %
	// probability: `views/nodes/<id>` answered `null`, "unknown node", for a
	// node the box holds a record for, and the read survived only while it
	// landed inside the record's own wall-clock second — the load flake
	// `docs/matrix.md`'s tail records for `socket::tests::views_nodes_single`.
	//
	// Sonnerie reads a key oldest-first and has no time index
	// (`slepau/vreji/src/fed.rs::node_stream`), so the newest is not the last
	// record read: one stamp-only pass over the same selection — no keys
	// parsed, no values decoded — ahead of the fold that reads them.
	let filter = Wildcard::new(&key);
	let log = common::sonnerie::db();
	let newest = log
		.get_filter(&filter)
		.into_iter()
		.map(|r| r.timestamp_nanos() / 1_000_000_000)
		.max()
		.unwrap_or(0);

	let mut first = 0u64;
	let mut skipped = 0;
	let mut total = 0;
	let mut rand_g = rng();
	let uptime = |node_id| {
		db.radio_info
			.get(&node_id)
			.map(|(_, last, uptime, _)| (*last, *uptime))
			.unwrap_or((0, 0))
	};
	let result: HashMap<Proquint<NodeId>, NodePreview> = log
		.get_filter(&filter)
		.into_iter()
		.fold(HashMap::new(), |mut acc, r| {
			total += 1;
			// return acc;

			// We're gonna implement a dropoff function to make this a bit quicker
			let record_seconds = r.timestamp_nanos() / 1_000_000_000;
			if first == 0 {
				first = record_seconds
			}
			let span = newest.saturating_sub(first);
			let random: f32 = rand_g.random();
			// 0 for the newest record in the selection, 1 for the oldest. A
			// selection with no span — every record in one instant — has no old
			// end, so what it holds is what the preview is made of.
			let x = if span == 0 {
				0.
			} else {
				newest.saturating_sub(record_seconds) as f32 / span as f32
			};
			// With this function we skip about 88% of entries
			// The function we currently use is 1/(x+.99)^12 + .01
			if random > (1. / (x + 0.99).powi(12) + 0.01) {
				skipped += 1;
				return acc;
			}

			// The log is one database for the whole box, so a key that isn't
			// samn's is somebody else's record and is skipped — never parsed as
			// a node id it was never going to be.
			let Some((id_node, id_limb)) = parse_key(r.key()) else {
				return acc;
			};

			let (last, uptime) = uptime(id_node.inner());

			let node = acc.entry(id_node);
			if let Some(id_limb) = id_limb {
				// Deserialize Limb
				let mut bytes = r.get::<String>(0).into_bytes();
				let limb: Limb = decode_binary_base64(&mut bytes);

				node
					.and_modify(|node| {
						node
							.limbs
							.entry(id_limb)
							.and_modify(|limb_| {
								if record_seconds > limb_.last {
									limb_.data = limb.1.clone();
									limb_.last = record_seconds;
								}
							})
							.or_insert_with(|| LimbPreview {
								id: id_limb,
								data: limb.1.clone(),
								last: record_seconds,
							});
					})
					.or_insert_with(|| NodePreview {
						id: id_node,
						limbs: HashMap::from([(id_limb, LimbPreview {
							id: id_limb,
							data: limb.1.clone(),
							last: record_seconds,
						})]),
						last,
						uptime,
						info: Default::default(),
						ui: db
							.node_ui_data
							.get(&id_node.inner())
							.cloned()
							.unwrap_or_default(),
					});
			} else {
				// Deserialize Info
				let mut bytes = r.get::<String>(0).into_bytes();
				let info: NodeInfo = decode_binary_base64(&mut bytes);
				node
					.and_modify(|node| {
						if record_seconds > node.last {
							node.info = Some(info.clone());
							node.last = record_seconds;
						}
					})
					.or_insert_with(|| NodePreview {
						id: id_node,
						info: Some(info),
						last,
						uptime,
						limbs: Default::default(),
						ui: db
							.node_ui_data
							.get(&id_node.inner())
							.cloned()
							.unwrap_or_default(),
					});
			}

			acc
		});
	info!(
		"Skipped {skipped} out of {total}, about {:.0}%",
		skipped as f32 / total as f32 * 100.
	);
	result
}

#[derive(Deserialize, Clone)]
#[serde(default)]
pub struct LimbQuery {
	pub node_id: Proquint<NodeId>,
	pub limb_id: LimbId,

	pub period: usize, // in sec
	pub limit: usize,  // in # of periods
}
impl Default for LimbQuery {
	fn default() -> Self {
		Self {
			node_id: Default::default(),
			limb_id: Default::default(),

			period: 60 * 10, // 10 min
			limit: 24,       // 24 periods (10 min, 4 hrs)
		}
	}
}

pub fn limb_history(query: LimbQuery) -> BTreeMap<u64, LimbType> {
	let now = SystemTime::now()
		.duration_since(SystemTime::UNIX_EPOCH)
		.unwrap()
		.as_secs();

	common::sonnerie::db()
		.get(&limb_key(query.node_id.inner(), query.limb_id))
		.into_iter()
		.fold(BTreeMap::new(), |mut acc, r| {
			let time = r.timestamp_nanos() / 1_000_000_000; // Seconds
			let time_diff = now - time;
			if time_diff as usize >= query.limit * query.period {
				return acc;
			}

			let mut bytes = r.get::<String>(0).into_bytes();
			let limb: Limb = decode_binary_base64(&mut bytes);
			let limb_type = limb.1;
			let time_entry = time_diff / query.period as u64;
			acc
				.entry(time_entry)
				.and_modify(|v| *v = v.clone() + limb_type.clone())
				.or_insert(limb_type);

			acc
		})
}

// #[cfg(test)]
// mod tests {
// 	#[test]
// 	fn nodes_bench
// }
