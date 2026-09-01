use std::{collections::VecDeque, net::SocketAddr};

use auth::UserClaims;
use axum::{
	Extension,
	extract::{ConnectInfo, WebSocketUpgrade},
	response::Response,
};
use common::{
	socket::{MessageType, ResourceSender, SocketMessage, upgrade_socket},
	utils::LockedAtomic,
};
use tokio::sync::watch;

use crate::{
	serve::{conf, socket_opts},
	store::{
		Store,
		defs::{ItemId, Product},
	},
};

pub async fn websocket_handler(
	ws: WebSocketUpgrade,
	Extension(user): Extension<UserClaims>,
	Extension(db): Extension<LockedAtomic<Store>>,
	Extension(tx_resource): Extension<ResourceSender>,
	Extension(rx_shutdown): Extension<watch::Receiver<()>>,
	ConnectInfo(address): ConnectInfo<SocketAddr>,
) -> Response {
	let opts = socket_opts(&user);
	let actor = user.user.clone();
	upgrade_socket(
		ws,
		user.user,
		address,
		tx_resource,
		rx_shutdown,
		opts,
		move |m, _ctx| dispatch(m, &db, &actor),
	)
}

/// Resource dispatch: turns a request into a reply, or an error reason
fn dispatch(
	m: SocketMessage,
	db: &LockedAtomic<Store>,
	actor: &str,
) -> Result<Option<SocketMessage>, String> {
	let mut res = m.resource.split('/').collect::<VecDeque<_>>();
	let piece = res.pop_front();

	if piece == Some("products") {
		if let Some(id) = res.pop_front() {
			match id.parse::<ItemId>() {
				Ok(id) => {
					if let Some(value) = m.value {
						// They want to insert a product
						match toml::from_str::<Product>(&value) {
							Ok(product) => {
								db.write().unwrap().set_product(product, actor);
								// The row is durable already; this wakes the
								// debounced seal so the pool follows in seconds
								conf().notify_saved();
								return Ok(Some(MessageType::Ok.into()));
							},
							Err(err) => {
								return Ok(Some(
									(
										MessageType::Error,
										&format!("Failed to parse product: {:?}", err),
									)
										.into(),
								));
							},
						}
					} else {
						// They want a specific product
						let product = db.read().unwrap().get_product(id);
						if let Some(product) = product {
							return Ok(Some((&product).into()));
						} else {
							return Ok(Some((MessageType::Error, &"Product not found").into()));
						}
					}
				},
				Err(err) => {
					return Ok(Some(
						(
							MessageType::Error,
							&format!("Id couldn't be parsed: {:?}", err),
						)
							.into(),
					));
				},
			}
		} else {
			// They want all products
			return Ok(Some((&db.read().unwrap().products()).into()));
		}
	}

	Err(format!("Resource '{}' not recognized", m.resource))
}

#[cfg(test)]
mod tests {
	use std::sync::{Arc, RwLock};

	use serde_json::Value;

	use super::*;

	fn test_db() -> LockedAtomic<Store> { Arc::new(RwLock::new(Store::default())) }

	fn msg(resource: &str) -> SocketMessage {
		SocketMessage {
			resource: resource.into(),
			..Default::default()
		}
	}

	fn msg_with_value(resource: &str, value: String) -> SocketMessage {
		SocketMessage {
			resource: resource.into(),
			value: Some(value),
			..Default::default()
		}
	}

	/// A real ItemId that roundtrips through quint, TOML and resource parsing
	fn test_id() -> ItemId { 42u32.into() }

	/// Minimal valid product TOML; Product's serde(default) fills the rest
	fn product_toml(id: ItemId, name: &str) -> String {
		format!("item_id = \"{id}\"\nname = \"{name}\"\nprice = 1999\n")
	}

	/// Parses a reply's value as JSON
	fn value_json(r: &SocketMessage) -> Value {
		serde_json::from_str(r.value.as_deref().unwrap()).unwrap()
	}

	#[test]
	fn insert_product_ok_and_stored() {
		let db = test_db();
		let id = test_id();
		let r = dispatch(
			msg_with_value(&format!("products/{id}"), product_toml(id, "Widget")),
			&db,
			"tester",
		)
		.unwrap()
		.unwrap();
		assert_eq!(r._type, Some(MessageType::Ok));

		// The product actually landed in the store
		let stored = db.read().unwrap().get_product(id).unwrap();
		assert_eq!(stored.item_id, id);
	}

	#[test]
	fn get_specific_product() {
		let db = test_db();
		let id = test_id();
		dispatch(
			msg_with_value(&format!("products/{id}"), product_toml(id, "Widget")),
			&db,
			"tester",
		)
		.unwrap();

		let r = dispatch(msg(&format!("products/{id}")), &db, "tester")
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(v["item_id"], id.to_quint());
		assert_eq!(v["name"], "Widget");
		assert_eq!(v["price"], 1999);
	}

	#[test]
	fn get_all_products() {
		let db = test_db();
		for (n, name) in [(42u32, "Widget"), (43u32, "Gadget")] {
			let id: ItemId = n.into();
			dispatch(
				msg_with_value(&format!("products/{id}"), product_toml(id, name)),
				&db,
				"tester",
			)
			.unwrap();
		}

		let r = dispatch(msg("products"), &db, "tester").unwrap().unwrap();
		let v = value_json(&r);
		let arr = v.as_array().unwrap();
		assert_eq!(arr.len(), 2);
		let names = arr
			.iter()
			.map(|p| p["name"].as_str().unwrap())
			.collect::<Vec<_>>();
		assert!(names.contains(&"Widget"));
		assert!(names.contains(&"Gadget"));
	}

	#[test]
	fn missing_product_errors() {
		let db = test_db();
		let id = test_id();
		let r = dispatch(msg(&format!("products/{id}")), &db, "tester")
			.unwrap()
			.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));
		assert_eq!(r.value.as_deref(), Some("\"Product not found\""));
	}

	#[test]
	fn unparseable_id_errors() {
		let db = test_db();
		let r = dispatch(msg("products/not_a_quint"), &db, "tester")
			.unwrap()
			.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));
		assert!(
			r.value
				.as_deref()
				.unwrap()
				.starts_with("\"Id couldn't be parsed")
		);
	}

	#[test]
	fn invalid_toml_errors() {
		let db = test_db();
		let id = test_id();
		let r = dispatch(
			msg_with_value(&format!("products/{id}"), "not = = toml".into()),
			&db,
			"tester",
		)
		.unwrap()
		.unwrap();
		assert_eq!(r._type, Some(MessageType::Error));
		assert!(
			r.value
				.as_deref()
				.unwrap()
				.starts_with("\"Failed to parse product")
		);
		// Nothing was inserted
		assert!(db.read().unwrap().products().is_empty());
	}

	#[test]
	fn unknown_resource_errors() {
		let db = test_db();
		assert_eq!(
			dispatch(msg("nope"), &db, "tester"),
			Err("Resource 'nope' not recognized".into())
		);
	}
}
