//! tavla, as a library.
//!
//! `main.rs` is a shim over [`run`]; at wire-in [`build`] grows the
//! `common::node::Slepau` shape (shutdown receiver, `common::conf` config)
//! and the `talebox` bin calls the same function.

use std::{net::SocketAddr, path::PathBuf, sync::Arc};

use axum::{
	Router,
	routing::{any, get, post},
};
use tower_http::services::{ServeDir, ServeFile};

use crate::{
	config::{AppConfig, build_http_client},
	ends, proxy,
};

pub const SERVICE: &str = "tavla";
pub const GREETING: &str = "\
	Hey, I'm Tavla!\n\
	I talk with your LLM and hand it tools.\n\
	\n\
	I'm a rusty HTTP slepau\n\
	that aims to be self contained.\n\
	\n\
	";

/// Shared handler state: the config and the one pooled HTTP client
/// (connection pooling only works when reused).
#[derive(Clone)]
pub struct AppState {
	pub config: Arc<AppConfig>,
	pub client: reqwest::Client,
}

/// Where the built web apps live: `TAVLA_WEB` override, the repo's
/// `web/dist_watch` in debug, `./web` in release.
///
/// Standalone-only: once tavla is in `routes.toml` the front door serves
/// these pages and this fallback goes away.
fn web_dist() -> PathBuf {
	if let Ok(dir) = std::env::var("TAVLA_WEB") {
		return PathBuf::from(dir);
	}

	#[cfg(debug_assertions)]
	return PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../web/dist_watch");

	#[cfg(not(debug_assertions))]
	PathBuf::from("web")
}

/// Build tavla's router.
pub fn build(config: AppConfig) -> Router {
	let state = AppState {
		config: Arc::new(config),
		client: build_http_client(),
	};

	let dist = web_dist();
	if !dist.join("tavla/index.html").exists() {
		log::warn!(
			"web app not built at {} (run `yarn watch` in web/)",
			dist.display()
		);
	}

	Router::new()
		.route("/v1/chat/completions", post(proxy::chat_endpoint))
		.route("/images/{image_id}", get(ends::serve_image))
		.route("/charts/{chart_id}", get(ends::serve_chart))
		// Forward the rest of the OpenAI-compatible API (and llama.cpp extras) upstream
		.route("/v1/{*rest}", any(ends::forward))
		.route("/health", any(ends::forward))
		.route("/props", any(ends::forward))
		// Serve the built web app for everything else (standalone-only, see web_dist)
		.nest_service("/web", ServeDir::new(&dist))
		.fallback_service(ServeFile::new(dist.join("tavla/index.html")))
		.with_state(state)
}

/// Load config, bind, serve. What `main.rs` runs.
pub async fn run() {
	env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
		.init();
	print!("{}", GREETING);

	let config = match AppConfig::load() {
		Ok(c) => c,
		Err(e) => {
			log::error!("{}", e);
			return;
		},
	};
	let addr = format!("{}:{}", config.server.host, config.server.port);
	let app = build(config);

	let listener = tokio::net::TcpListener::bind(&addr)
		.await
		.unwrap_or_else(|e| panic!("can't listen on {}: {}", addr, e));
	log::info!("Listening on {}", addr);

	axum::serve(
		listener,
		app.into_make_service_with_connect_info::<SocketAddr>(),
	)
	.await
	.unwrap();
}
