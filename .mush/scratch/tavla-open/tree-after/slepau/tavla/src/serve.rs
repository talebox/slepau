//! tavla, as a library.
//!
//! `main.rs` is a shim over [`build`] and the `talebox` bin calls the same
//! function, so there is one copy of tavla's wiring. No static serving and
//! no CORS here: nginx (or the node's own front door) serves the web dist
//! and terminates the doors — a slepau answers its API and nothing else.

use std::sync::Arc;

use axum::{
	Router,
	extract::DefaultBodyLimit,
	middleware::from_fn,
	routing::{any, delete, get, patch, post},
};
use common::{
	conf::Conf,
	init::backup::spine_backup_service,
	models::Asked,
	node::Slepau,
	socket::{ResourceMessage, ResourceSender},
	utils::{LockRecover, governor},
};
use log::warn;
use tokio::sync::{broadcast, watch};
use tower_governor::GovernorLayer;

use crate::{
	claims,
	config::{AppConfig, build_http_client},
	conversation::spine,
	ends, once, proxy,
	relay::Relay,
	socket,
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
/// now, the fanout the stream's pings ride, the shutdown the socket
/// loop watches, and the box's local writer when it has one.
///
/// Boot-time singletons only. Who is asking ([`auth::UserClaims`]) stays
/// a request extension — that is what extensions are for.
#[derive(Clone)]
pub struct AppState {
	pub config: Arc<AppConfig>,
	pub client: reqwest::Client,
	pub turns: Arc<Turns>,
	pub resource_tx: ResourceSender,
	pub shutdown_rx: watch::Receiver<()>,
	/// The spine the boot handed back, and the name it authors answers
	/// under — `None` on a box with no node key (the tests' shape). Every
	/// save takes it from here; nothing looks one up.
	pub writer: Option<spine::Writer>,
	/// The client ids that have already landed, per conversation — a device's
	/// retry after a lost reply saves nothing ([`crate::once`]). Memory, not a
	/// fact: a restart forgets them, and the residue is named there.
	pub recent: Arc<once::Once>,
}

pub async fn build(shutdown_rx: watch::Receiver<()>) -> Slepau {
	let conf = conf();
	let config = AppConfig::from_env();
	// A box with no model still boots — the refusal is at the turn, and a
	// keeper can point the thinking binding somewhere from Settings without
	// restarting anything.
	if !matches!(config.upstream_url(), Asked::Model(_)) {
		warn!("No model yet; chats say so until a super sets one up in Settings.");
	}
	if config.kurji_url.is_none() {
		warn!(
			"No KURJI_URL/KURJI_SOCKET; gen_image is off (an image needs a \
			 media record to live in)."
		);
	}
	// Only views and bare pings ride this channel — mid-turn pings are
	// throttled at the turn (`crate::turns`), so the queue stays shallow.
	let (resource_tx, _resource_rx) = broadcast::channel::<ResourceMessage>(1024);
	socket::set_sender(resource_tx.clone());
	// The pusher rides the same fanout the sockets do — one subscriber per
	// service process, so a phone with no socket open still hears that a
	// turn of theirs finished (`common::push`).
	common::push::subscribe(resource_tx.clone());
	// tavla's spine (`docs/family_services.md`, tavla): the fact log the
	// transcripts fold from. Boot opens it, signs with the box key when there
	// is one (which also builds the writer every local save commits through),
	// and repairs the markdown files the log already speaks for — the files
	// are the fold's view, never its input.
	let (spine, writer) = spine::boot();
	// The seal lane: checkpoint + ops-since into the pool, debounced on
	// `notify_saved`. redb commits are the log's truth on this box; the seal
	// is what publishes the dataset's history past it (the zarci lane,
	// docs/family_services.md tavla).
	let backup = tokio::spawn(spine_backup_service(
		conf,
		spine.rlock().clone(),
		shutdown_rx.clone(),
	));
	// Where a cargo of facts that arrived from another box becomes this box's
	// log. Registered on the plane, unconditionally — who may write this
	// dataset is the record's runtime answer, and the fence is what refuses
	// what this box may not take, on this path as on every other.
	if let Some(plane) = common::node::Plane::current() {
		plane.register_intake(
			SERVICE,
			Arc::new(Relay::new(
				spine,
				crate::config::data_dir(),
				resource_tx.clone(),
			)),
		);
	}
	let state = AppState {
		client: build_http_client(&config),
		config: Arc::new(config),
		turns: Turns::new(),
		resource_tx,
		shutdown_rx: shutdown_rx.clone(),
		writer,
		recent: once::Once::new(),
	};

	// The reference registry's keeper: states what conversations reference
	// to media, so GC keeps the generated images alive (docs/anchor.md M0d).
	let claims = tokio::spawn(claims::claims_service(shutdown_rx.clone()));
	// The turn reaper: a turn silent past `turns::TURN_TTL` leaves the
	// registry, so a leak never locks its conversation until a restart.
	let reaper = tokio::spawn(Turns::reaper(
		state.turns.clone(),
		state.writer.clone(),
		shutdown_rx.clone(),
	));

	let app = router(state);
	Slepau::bind(conf, app, vec![claims, reaper, backup], Box::new(|| {})).await
}

/// The most a request body may carry — the passthrough's, and (through
/// axum's `Json`) a chat's. A prompt with a long pasted document fits
/// many times over; what doesn't fit isn't a chat.
pub const BODY_MAX: usize = 2 * 1024 * 1024;

/// tavla's routes, with no listener behind them.
///
/// Split out of [`build`] so the layer stack that actually serves — who
/// may pass, how much they may carry, how often — is the one the tests
/// drive. A second router written for the tests would agree with this one
/// right up until it didn't.
pub fn router(state: AppState) -> Router {
	// The per-address limiter every slepau mounts (chunk, auth, lasna), in
	// auth's two tiers: the standard one on the API, a relaxed one on the
	// charts — a transcript loads its charts in one burst, and a 429 on
	// the sixth `<img>` is a broken page, not a defended door.
	let limiter = |per_second, burst| GovernorLayer::new(governor(per_second, burst));
	let required = || from_fn(auth::validate::flow::auth_required);

	// Both spellings, like media: nginx and the front door strip `/tavla/`,
	// a direct dev port doesn't.
	let api = Router::new()
		.route("/v1/chat/completions", post(proxy::chat_endpoint))
		.route("/tavla/v1/chat/completions", post(proxy::chat_endpoint))
		// The rest of the OpenAI-compatible surface, proxied upstream
		// unchanged (model lists and llama.cpp extras) — for members only:
		// a stranger must never reach the household's inference box.
		.route(
			"/v1/{*rest}",
			any(ends::forward).layer::<_, std::convert::Infallible>(required()),
		)
		.route(
			"/tavla/v1/{*rest}",
			any(ends::forward).layer::<_, std::convert::Infallible>(required()),
		)
		// The member's own doors: the stream of views and pings, the
		// conversation doors (effort, title, dropping a message, delete,
		// stopping the running turn), and the user's defaults.
		.merge(member_routes(""))
		.merge(member_routes("/tavla"))
		// What a body may carry: axum's `Json` reads it, and so does the
		// passthrough (`ends::forward`), so nothing buffers past it.
		.layer(DefaultBodyLimit::max(BODY_MAX))
		// Every route: tavla has no public face — who is asking decides
		// whose conversations load and which tools exist.
		.layer(from_fn(auth::validate::authenticate))
		// Outermost, so a flood is refused before a token is verified.
		.layer(limiter(2, 5));

	// Charts stay tavla's own files: they are derivable (the data lives
	// in the transcript), so they aren't records the way images are. They are
	// still a member's files — a chart belongs to a conversation — so the
	// same `required` line the rest of tavla's surface keeps stands here too:
	// a stranger gets a login sentence, not a picture. (Which *member* a chart
	// is for is the room's question, and rooms are the generalization's
	// membership check, not this one.)
	let charts = Router::new()
		.route(
			"/charts/{chart_id}",
			get(ends::serve_chart).layer::<_, std::convert::Infallible>(required()),
		)
		.route(
			"/tavla/charts/{chart_id}",
			get(ends::serve_chart).layer::<_, std::convert::Infallible>(required()),
		)
		.layer(from_fn(auth::validate::authenticate))
		.layer(limiter(5, 30));

	Router::new().merge(api).merge(charts).with_state(state)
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
			&format!("{prefix}/conversations/{{id}}/export"),
			get(ends::export_conversation).layer::<_, std::convert::Infallible>(required()),
		)
		// The id as an address: the shell opened on the room, which is where
		// the door's 307 sends a pasted `/x/{id}` (`talebox/src/web/resolve.rs`).
		.route(
			&format!("{prefix}/conversations/{{id}}"),
			get(ends::get_conversation).layer::<_, std::convert::Infallible>(required()),
		)
		// A node key as an address: the shell opened on the chat that draws
		// it, at that message — where the door's 307 sends a four-quint
		// `/x/{id}` that is a message (`talebox/src/web/resolve.rs`).
		.route(
			&format!("{prefix}/messages/{{key}}"),
			get(ends::get_message).layer::<_, std::convert::Infallible>(required()),
		)
		// The two doors a person's own words go through: the plain message
		// (`docs/tavla.md` §2 — saves, pings, touches no model) and the
		// watermark (`/seen` — idempotent, monotone, and nobody else's
		// business).
		.route(
			&format!("{prefix}/conversations/{{id}}/messages"),
			post(ends::post_message).layer::<_, std::convert::Infallible>(required()),
		)
		.route(
			&format!("{prefix}/conversations/{{id}}/seen"),
			post(ends::post_seen).layer::<_, std::convert::Infallible>(required()),
		)
		.route(
			&format!("{prefix}/conversations/{{id}}/turn"),
			delete(ends::stop_turn).layer::<_, std::convert::Infallible>(required()),
		)
		.route(
			&format!("{prefix}/user"),
			patch(ends::patch_user).layer::<_, std::convert::Infallible>(required()),
		)
}
