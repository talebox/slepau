use std::{collections::VecDeque, net::SocketAddr, time::Instant};

use auth::UserClaims;
use axum::{
	Extension,
	extract::{ConnectInfo, State, WebSocketUpgrade},
	response::Response,
};
use common::{
	proquint::Proquint,
	socket::{SocketMessage, upgrade_socket},
	utils::{LockRecover, LockedAtomic},
};
use log::info;
use samn_common::node::{LimbId, NodeId};
use serde_json::json;

use crate::{
	db::{DB, NodeUiData},
	serve::{AppState, conf, socket_opts},
	views::{self, LimbQuery, limb_history},
};

pub async fn websocket_handler(
	ws: WebSocketUpgrade,
	State(app): State<AppState>,
	Extension(user): Extension<UserClaims>,
	ConnectInfo(address): ConnectInfo<SocketAddr>,
) -> Response {
	let opts = socket_opts(&user);
	let db = app.db;
	upgrade_socket(
		ws,
		user.user,
		address,
		app.resource_tx,
		app.shutdown_rx,
		opts,
		move |m, _ctx| {
			let start = Instant::now();
			let resource = m.resource.clone();
			let r = dispatch(m, &db);
			// Only replies (or errors) get timed, like before
			if !matches!(r, Ok(None)) {
				info!("{}ms for {}", start.elapsed().as_millis(), resource);
			}
			r
		},
	)
}

/// Resource dispatch: turns a request into a reply, or an error reason
fn dispatch(
	m: SocketMessage,
	db: &LockedAtomic<DB>,
) -> Result<Option<SocketMessage>, String> {
	let mut res = m.resource.split('/').collect::<VecDeque<_>>();
	let piece = res.pop_front();

	if piece == Some("commands") {
		return Ok(Some((&db.rlock().commands()).into()));
	} else if piece == Some("edit") {
		if let Some(node_id) = res
			.pop_front()
			.and_then(|piece| Proquint::<NodeId>::from_quint(piece).ok())
			&& let Some(ui_data) = m
				.value
				.to_owned()
				.and_then(|v| serde_json::from_str::<NodeUiData>(&v).ok())
		{
			db.wlock().set_ui_data(node_id.inner(), ui_data);
			// The fact and its row are durable already; this wakes the
			// debounced seal so the pool follows in seconds.
			conf().notify_saved();
			return Ok(None);
		}
	} else if piece == Some("schedule") {
		if let Some(schedule_raw) = m.value.clone() {
			// set_schedule journals the fact and writes schedule.txt itself;
			// the notify wakes the debounced seal so the pool follows.
			db.wlock().set_schedule(schedule_raw);
			conf().notify_saved();
		}
		let raw;
		let parsed;
		{
			let db = db.rlock();
			raw = db.schedule_raw.clone();
			parsed = db.schedule.clone();
		}
		return Ok(Some((&json!({"raw": raw, "parsed": parsed})).into()));
	} else if piece == Some("views")
		&& let Some(piece) = res.pop_front()
		&& piece == "nodes"
	{
		if let Some(node_id) = res
			.pop_front()
			.and_then(|piece| Proquint::<NodeId>::from_quint(piece).ok())
		{
			if let Some(limb_id) = res.pop_front().and_then(|v| v.parse::<LimbId>().ok()) {
				let mut query = LimbQuery {
					node_id,
					limb_id,
					..Default::default()
				};
				if let Some(period) = res.pop_front().and_then(|v| v.parse().ok()) {
					query.period = period;
				}
				if let Some(limit) = res.pop_front().and_then(|v| v.parse().ok()) {
					query.limit = limit;
				}
				// Limb history
				// views/nodes/<node_id>/<limb_id>/period?/limit?
				return Ok(Some((&limb_history(query)).into()));
			} else {
				// Node Detail
				// views/nodes/<node_id>
				return Ok(Some(
					(&views::node_previews_with_cache(&mut db.wlock(), Some(node_id))
						.get(&node_id))
						.into(),
				));
			}
		} else {
			// All nodes preview
			// views/nodes
			return Ok(Some(
				(&views::node_previews_with_cache(&mut db.wlock(), None)).into(),
			));
		}
	}

	Err(format!("Resource '{}' not recognized", m.resource))
}

#[cfg(test)]
mod tests {
	use std::sync::{Arc, Once, RwLock};

	use samn_common::node::{Actuator, Command, Limb, LimbType};
	use serde_json::Value;

	use super::*;
	use crate::radio::CommandMessage;

	static INIT: Once = Once::new();

	/// Takes this process's own home ([`common::test_env::own_home`]), where
	/// the sonnerie time-series DB lands, so view tests neither touch the dev
	/// DB nor panic on a missing `main` file, and seeds one limb record for
	/// node 16 (views only show nodes that have sonnerie records).
	fn test_init() {
		INIT.call_once(|| {
			common::test_env::own_home();
			common::samn::log_limbs(16, &[seed_limb()]);
		});
	}

	fn seed_limb() -> Limb { Limb(9, LimbType::Actuator(Actuator::Light(true))) }

	fn test_db() -> LockedAtomic<DB> { Arc::new(RwLock::new(DB::default())) }

	fn msg(resource: &str) -> SocketMessage {
		SocketMessage {
			resource: resource.into(),
			..Default::default()
		}
	}

	fn msg_value(resource: &str, value: &str) -> SocketMessage {
		SocketMessage {
			resource: resource.into(),
			value: Some(value.into()),
			..Default::default()
		}
	}

	/// Parses a reply's value as JSON
	fn value_json(r: &SocketMessage) -> Value {
		serde_json::from_str(r.value.as_deref().unwrap()).unwrap()
	}

	/// Quint for node id 16
	fn node_quint() -> String { Proquint::<NodeId>::from(16u32).to_quint() }

	#[test]
	fn unknown_resource_errors() {
		test_init();
		let db = test_db();
		assert_eq!(
			dispatch(msg("nope"), &db),
			Err("Resource 'nope' not recognized".into())
		);
	}

	#[test]
	fn commands_replies_with_queue() {
		test_init();
		let db = test_db();

		// Empty queue replies with an empty list
		let r = dispatch(msg("commands"), &db).unwrap().unwrap();
		assert_eq!(value_json(&r), json!([]));

		// A queued command shows up
		db.wlock().command_messages.push_back((
			CommandMessage {
				for_id: 16u32.into(),
				command: Command::Info,
			},
			None,
		));
		let r = dispatch(msg("commands"), &db).unwrap().unwrap();
		let v = value_json(&r);
		assert_eq!(v.as_array().unwrap().len(), 1);
		assert_eq!(v[0]["for_id"], json!(node_quint()));
	}

	#[test]
	fn edit_stores_ui_data() {
		test_init();
		let db = test_db();
		let quint = node_quint();

		let r = dispatch(
			msg_value(&format!("edit/{quint}"), r#"{"name":"Kitchen"}"#),
			&db,
		);
		// Fire-and-forget: no reply
		assert_eq!(r, Ok(None));

		// But the ui_data was actually stored
		assert_eq!(db.rlock().node_ui_data.get(&16u32).unwrap().name, "Kitchen");
	}

	#[test]
	fn edit_with_bad_id_errors() {
		test_init();
		let db = test_db();
		assert_eq!(
			dispatch(msg_value("edit/nope", r#"{"name":"Kitchen"}"#), &db),
			Err("Resource 'edit/nope' not recognized".into())
		);
		// Nothing was stored
		assert!(db.rlock().node_ui_data.is_empty());
	}

	#[test]
	fn edit_with_bad_value_errors() {
		test_init();
		let db = test_db();
		let quint = node_quint();
		let resource = format!("edit/{quint}");
		assert_eq!(
			dispatch(msg_value(&resource, "not json"), &db),
			Err(format!("Resource '{resource}' not recognized"))
		);
		// A missing value isn't an edit either
		assert_eq!(
			dispatch(msg(&resource), &db),
			Err(format!("Resource '{resource}' not recognized"))
		);
		assert!(db.rlock().node_ui_data.is_empty());
	}

	#[test]
	fn schedule_set_then_get_roundtrip() {
		test_init();
		let db = test_db();
		let raw =
			"at 9am for hizig_dujig set light on\nat midnight for hizig_dujig set light off";

		// Set
		let r = dispatch(msg_value("schedule", raw), &db).unwrap().unwrap();
		let v = value_json(&r);
		assert_eq!(v["raw"], json!(raw));
		assert_eq!(v["parsed"]["events"].as_array().unwrap().len(), 2);

		// Get (no value) returns the same state
		let r = dispatch(msg("schedule"), &db).unwrap().unwrap();
		assert_eq!(value_json(&r), v);
	}

	#[test]
	fn views_nodes_replies() {
		test_init();
		let db = test_db();

		// No known nodes: empty map
		let r = dispatch(msg("views/nodes"), &db).unwrap().unwrap();
		assert_eq!(value_json(&r), json!({}));

		// A known node shows up as a preview with the seeded limb
		db.wlock().issue_address(16, true);
		let r = dispatch(msg("views/nodes"), &db).unwrap().unwrap();
		let v = value_json(&r);
		let preview = &v[&node_quint()];
		assert_eq!(preview["id"], json!(node_quint()));
		assert_eq!(preview["ui"]["name"], json!(""));
		assert_eq!(
			preview["limbs"]["9"]["data"],
			json!(LimbType::Actuator(Actuator::Light(true)))
		);
		// No radio_info: the node's own last-seen is 0
		assert_eq!(preview["last"], json!(0));
	}

	#[test]
	fn views_nodes_single() {
		test_init();
		let db = test_db();
		db.wlock().issue_address(16, true);

		let r = dispatch(msg(&format!("views/nodes/{}", node_quint())), &db)
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(v["id"], json!(node_quint()));
		assert!(v["limbs"]["9"].is_object());

		// An unknown node serializes as null
		let unknown = Proquint::<NodeId>::from(22u32).to_quint();
		let r = dispatch(msg(&format!("views/nodes/{unknown}")), &db)
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r), Value::Null);
	}

	/// The dropoff samples by the window the records themselves span
	/// ([`crate::views::node_previews`]), so the newest record of a selection
	/// is never dropped — and one record has no span at all.
	///
	/// Written straight through sonnerie with a stamp of this cell's own, an
	/// hour back: [`test_init`]'s seed carries `now`, and a second, newer
	/// record would be the selection's newest and hide the one under test.
	/// Before the window was the records' own, every run answered `null`,
	/// "unknown node", for this node with 98.98 % probability — the load
	/// flake `docs/matrix.md`'s tail records for `views_nodes_single`.
	#[test]
	fn a_lone_record_an_hour_old_is_still_a_preview() {
		common::test_env::own_home();
		let db = test_db();
		db.wlock().issue_address(16, true);

		let at = chrono::Utc::now().naive_utc() - chrono::TimeDelta::hours(1);
		let mut t = sonnerie::CreateTx::new(&common::sonnerie::log_dir()).unwrap();
		t.add_record(
			&common::samn::limb_key(16, 9),
			at,
			sonnerie::record(common::samn::encode_binary_base64(&seed_limb())),
		)
		.unwrap();
		t.commit().unwrap();

		let r = dispatch(msg(&format!("views/nodes/{}", node_quint())), &db)
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(v["id"], json!(node_quint()));
		assert_eq!(
			v["limbs"]["9"]["data"],
			json!(LimbType::Actuator(Actuator::Light(true)))
		);
	}

	#[test]
	fn views_limb_history() {
		test_init();
		let db = test_db();
		// The seeded record is recent, so it lands in the current period
		let r = dispatch(msg(&format!("views/nodes/{}/9", node_quint())), &db)
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(v.as_object().unwrap().len(), 1);
		assert_eq!(v["0"], json!(LimbType::Actuator(Actuator::Light(true))));

		// An unseeded limb has no history
		let r = dispatch(msg(&format!("views/nodes/{}/8", node_quint())), &db)
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r), json!({}));
	}
}
