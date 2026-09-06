//! tavla, as a library.
//!
//! `main.rs` is a shim over [`build`] and the `talebox` bin calls the same
//! function, so there is one copy of tavla's wiring. No static serving and
//! no CORS here: nginx (or the node's own front door) serves the web dist
//! and terminates the doors — a slepau answers its API and nothing else.

use std::sync::Arc;

use axum::{
	Extension, Router,
	middleware::from_fn,
	routing::{any, get, patch, post},
};
use common::{
	conf::Conf,
	node::Slepau,
	socket::{ResourceMessage, ResourceSender},
};
use log::warn;
use tokio::sync::{broadcast, watch};

use crate::{
	claims,
	config::{AppConfig, build_http_client},
	ends, proxy, socket,
	turns::Turns,
};

pub const SERVICE: &str = "tavla";
pub const GREETING: &str = "\
	Hey, I'm Tavla!\n\
	I talk with your LLM and hand it tools.\n\
	\n\
	I'm a rusty HTTP slepau\n\
	that aims to be self contained.\n\
	\n\
	Cookie `auth` tells me who you are 😉\n\
	\n\
	";

/// tavla's slice of the environment: `TAVLA_SOCKET`, else `SOCKET`, …
pub fn conf() -> &'static Conf { Conf::of(SERVICE) }

/// Shared handler state: the config, the one pooled HTTP client
/// (connection pooling only works when reused), the turns running right
/// now, and the fanout the stream's pings ride.
#[derive(Clone)]
pub struct AppState {
	pub config: Arc<AppConfig>,
	pub client: reqwest::Client,
	pub turns: Arc<Turns>,
	pub resource_tx: ResourceSender,
}

pub async fn build(shutdown_rx: watch::Receiver<()>) -> Slepau {
	let conf = conf();
	let config = AppConfig::from_env();
	if config.upstream_url.is_empty() {
		warn!("No TAVLA_UPSTREAM_URL; chat turns will answer with an error.");
	}
	if config.media_url.is_none() {
		warn!(
			"No MEDIA_URL/MEDIA_SOCKET; gen_image is off (an image needs a \
			 media record to live in)."
		);
	}
	// Token events ride this channel too, one per delta; a socket that lags
	// skips messages (and its client re-requests the snapshot on the gap), so
	// a deep queue keeps that rare.
	let (resource_tx, _resource_rx) = broadcast::channel::<ResourceMessage>(1024);
	socket::set_sender(resource_tx.clone());
	let state = AppState {
		config: Arc::new(config),
		client: build_http_client(),
		turns: Turns::new(),
		resource_tx,
	};

	// The reference registry's keeper: states what conversations reference
	// to media, so GC keeps the generated images alive (docs/anchor.md M0d).
	let claims = tokio::spawn(claims::claims_service(shutdown_rx.clone()));

	// Both spellings, like media: nginx and the front door strip `/tavla/`,
	// a direct dev port doesn't.
	let app = Router::new()
		.route("/v1/chat/completions", post(proxy::chat_endpoint))
		.route("/tavla/v1/chat/completions", post(proxy::chat_endpoint))
		// Charts stay tavla's own files: they are derivable (the data lives
		// in the transcript), so they aren't records the way images are.
		.route("/charts/{chart_id}", get(ends::serve_chart))
		.route("/tavla/charts/{chart_id}", get(ends::serve_chart))
		// The rest of the OpenAI-compatible surface, proxied upstream
		// unchanged (model lists and llama.cpp extras).
		.route("/v1/{*rest}", any(ends::forward))
		.route("/tavla/v1/{*rest}", any(ends::forward))
		// The member's own doors: the stream of views and pings, the
		// conversation doors (effort, dropping a message, delete, attaching
		// to and stopping the running turn), and the user's defaults.
		.merge(member_routes(""))
		.merge(member_routes("/tavla"))
		// Every route: tavla has no public face — who is asking decides
		// whose conversations load and which tools exist.
		.layer(from_fn(auth::validate::authenticate))
		.layer(Extension(shutdown_rx.clone()))
		.with_state(state);

	Slepau::bind(conf, app, vec![claims], Box::new(|| {})).await
}

/// The doors only a signed-in member may open, under `prefix`.
fn member_routes(prefix: &str) -> Router<AppState> {
	let required = || from_fn(auth::validate::flow::auth_required);
	Router::new()
		.route(
			&format!("{prefix}/stream"),
			get(socket::websocket_handler).layer::<_, std::convert::Infallible>(required()),
		)
		.route(
			&format!("{prefix}/conversations/{{id}}"),
			patch(ends::patch_conversation)
				.delete(ends::delete_conversation)
				.layer::<_, std::convert::Infallible>(required()),
		)
		.route(
			&format!("{prefix}/conversations/{{id}}/turn"),
			get(ends::attach_turn)
				.delete(ends::stop_turn)
				.layer::<_, std::convert::Infallible>(required()),
		)
		.route(
			&format!("{prefix}/user"),
			patch(ends::patch_user).layer::<_, std::convert::Infallible>(required()),
		)
}
