//! The shell's half of the client core: what the webview is allowed to ask
//! for, and what it hears back.
//!
//! Everything network-shaped lives here or in [`crate::http`]; the webview
//! only renders. Writes go to the journal first, always — this file never
//! sends one straight to the node.

use std::{
	path::{Path, PathBuf},
	sync::{
		atomic::{AtomicU64, Ordering},
		Arc, Mutex,
	},
	time::{Duration, SystemTime, UNIX_EPOCH},
};

use client::{
	cache::Cache,
	conn::{self, Config, Event, Handle, Status, Uploads},
	journal::Journal,
	proto::{self, SocketMessage},
	secret::{DeviceKey, FileToken, TokenStore},
	upload::{self, Spool},
};
use log::{debug, info, warn};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::http::ShellUploader;

/// chunk's socket path on the node, and its brotli-binary replies. This
/// is the core's own stream: the journal drains over it, and it is the
/// one the honesty widget speaks for.
/// `TALEBOX_STREAM`/`TALEBOX_BROTLI` exist so a dev loop can point
/// somewhere else without a rebuild.
pub const STREAM: &str = "/chunk/stream";

/// media's stream, carried as well.
///
/// A page holds more than one `SocketDB`: chunk's editor pulls media's
/// store in through `AllSelectable.svelte`. The two used to be told apart
/// by refusing the second, because every core message reached every
/// bridge socket and two `SocketDB`s numbering their ids from 1 would
/// answer each other's requests. They are told apart by **stream** now —
/// each message names the connection it belongs to, both ways — so the
/// refusal is gone and media reads work in the app.
///
/// It is a *secondary* connection ([`Config::primary`]): it carries reads
/// and nothing else. Media's writes are uploads, and those are POSTs that
/// go through the journal (see [`crate::http::ShellUploader`]).
pub const MEDIA_STREAM: &str = "/media/stream";

/// Socket messages the bridge hands to `SocketDB`'s message listener.
/// Payload: `{stream, text}` — the stream is what routes a reply to the
/// `SocketDB` that asked for it (see [`MEDIA_STREAM`]).
pub const EV_SOCKET: &str = "talebox://socket";
/// Connection state, for anything that wants it before the widget does
pub const EV_STATUS: &str = "talebox://status";
/// The queue: count, resources, state, synced_at
pub const EV_PENDING: &str = "talebox://pending";
/// A queued write landed (applied, created, conflict or duplicate)
pub const EV_ACKED: &str = "talebox://acked";
/// The owner refused a queued write. It stays queued, and it stays loud:
/// silently dropping someone's note is what this design exists to prevent.
pub const EV_REFUSED: &str = "talebox://refused";
/// A client-minted id was taken, so the create was re-queued under a fresh one
pub const EV_REMINTED: &str = "talebox://reminted";

/// What the honesty widget is allowed to say, in `bridge.ts`'s language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PendingKind {
	Ok,
	Offline,
	Syncing,
	SignedOut,
}

/// `PendingState` from `web/common/stores/bridge.ts`, verbatim.
#[derive(Clone, Debug, Serialize)]
pub struct Pending {
	pub count: usize,
	pub resources: Vec<String>,
	pub state: PendingKind,
	/// Unix seconds of the last successful drain
	#[serde(skip_serializing_if = "Option::is_none")]
	pub synced_at: Option<u64>,
}

/// What the first-run screen needs to know
#[derive(Clone, Debug, Serialize)]
pub struct NodeInfo {
	/// `https://…` — own domain, DDNS, or a WireGuard address
	pub node: Option<String>,
	/// Is there a token for that node? (not "is it still valid" — only the
	/// node can answer that, and it says so via [`Pending::state`])
	pub signed_in: bool,
}

/// The queue plus the connection state it has to be read against
struct Live {
	status: Status,
	count: usize,
	resources: Vec<String>,
	synced_at: Option<u64>,
}

impl Live {
	fn kind(&self, signed_in: bool) -> PendingKind {
		if !signed_in {
			return PendingKind::SignedOut;
		}
		match self.status {
			Status::SignedOut => PendingKind::SignedOut,
			// Connecting is offline until proven otherwise: a spinner that
			// might mean "connected" is the lie we're avoiding
			Status::Connecting | Status::Offline(_) => PendingKind::Offline,
			Status::Online if self.count > 0 => PendingKind::Syncing,
			Status::Online => PendingKind::Ok,
		}
	}
}

pub struct Shell {
	/// The app data dir (`tauri::Manager::path().app_data_dir()`)
	data: PathBuf,
	/// This device's name, shared by every journal it writes and enrolled
	/// at every node it logs into. Never behind the `Mutex` the node is:
	/// it does not change, ever, for as long as the data dir survives.
	device: Arc<DeviceKey>,
	/// The configured home node. Members type this once, on first run.
	node: Mutex<Option<String>>,
	/// Last-known values per resource, with our own queued writes laid over
	/// them: what the UI sees when it opens with no network.
	cache: Mutex<Cache>,
	core: Mutex<Option<Handle>>,
	/// media's stream, read-only. Not the journal's connection.
	media: Mutex<Option<Handle>>,
	live: Mutex<Live>,
	/// Bumped on every (re)start, so a shutting-down core's events can't
	/// speak for the current one
	generation: AtomicU64,
	/// Serializes (re)starts and node switches: two of them interleaving
	/// would race two cores into the same slots.
	start_lock: tokio::sync::Mutex<()>,
	pub http: reqwest::Client,
}

impl Shell {
	/// Opens what's on disk. Nothing connects yet: [`Shell::start`] does
	/// that, once we know there's a node to connect to.
	pub fn open(data: PathBuf) -> Self {
		let node = read_node(&data);
		let cache = Cache::open(cache_path(&data, node.as_deref()))
			.unwrap_or_else(|err| panic!("a writable cache under {}: {err}", data.display()));
		let signed_in = node.is_some()
			&& FileToken::new(token_path(&data, node.as_deref()))
				.get()
				.is_some();
		// A key we can't keep on disk still signs everything this run
		// queues; it just enrols again next time. Losing it costs a
		// re-enrolment, never a note — so it is not worth refusing to start
		// over, the way an unwritable cache is.
		let device = Arc::new(DeviceKey::open(device_path(&data)).unwrap_or_else(|err| {
			warn!("Couldn't keep this device's key ({err}); minting one for now.");
			DeviceKey::mint()
		}));
		info!("This device is {}.", device.id());
		Self {
			data,
			device,
			node: Mutex::new(node),
			cache: Mutex::new(cache),
			core: Mutex::new(None),
			media: Mutex::new(None),
			live: Mutex::new(Live {
				// No token is honestly signed out; with one we're merely not
				// connected yet
				status: if signed_in {
					Status::Connecting
				} else {
					Status::SignedOut
				},
				count: 0,
				resources: Vec::new(),
				synced_at: None,
			}),
			generation: AtomicU64::new(0),
			start_lock: tokio::sync::Mutex::new(()),
			http: reqwest::Client::builder()
				.user_agent(concat!("talebox-app/", env!("CARGO_PKG_VERSION")))
				// The same rustls config the websocket dials home with: WebPKI
				// roots, one stack for the whole app. Without this reqwest 0.13
				// falls back to rustls-platform-verifier, which on Android
				// panics ("Expect rustls-platform-verifier to be initialized")
				// because it needs a JNI init nobody does — killing the fetch
				// task and leaving the webview's promise pending forever.
				.tls_backend_preconfigured(client::conn::tls_config().as_ref().clone())
				// The bridge is a transport shim, not a browser: a 302 from the
				// node carries `Set-Cookie` on the redirect response itself
				// (auth's `/logout` is `302 + auth=; Max-Age=0 + Location: /`),
				// and reqwest drops it when following to the final 200. Not
				// following lets `http::forward` see the cookie and clear the
				// token — the webview's `fetch` shim returns the 302 raw, and
				// no caller acts on the `Location` anyway.
				.redirect(reqwest::redirect::Policy::none())
				.build()
				.expect("an http client"),
		}
	}

	pub fn node(&self) -> Option<String> { self.node.lock().unwrap().clone() }

	/// This device's identity key — what signs the journals and what
	/// [`crate::http`] enrols at a node when a login mints a token.
	pub fn device(&self) -> &Arc<DeviceKey> { &self.device }

	pub fn info(&self) -> NodeInfo {
		NodeInfo {
			node: self.node(),
			signed_in: self.token().get().is_some(),
		}
	}

	/// One token, for the one configured node — so a node switch can never
	/// hand somebody else's cookie to somebody else's server.
	pub fn token(&self) -> FileToken {
		FileToken::new(token_path(&self.data, self.node().as_deref()))
	}

	pub fn config(&self) -> Option<Config> {
		self.node().map(|node| Config {
			// The pocket rides beside the journal, per node: registers and
			// envelopes from one family never hand themselves to another's
			// door (D5–D7).
			pocket: Some(node_dir(&self.data, Some(&node)).join("pocket")),
			node,
			stream: std::env::var("TALEBOX_STREAM").unwrap_or_else(|_| STREAM.into()),
			// chunk speaks brotli-compressed binary replies
			brotli: std::env::var("TALEBOX_BROTLI")
				.map(|v| v != "0")
				.unwrap_or(true),
			primary: true,
		})
	}

	/// media's, on the same node. Plain text, and secondary: the whoami
	/// probe and the seal poll are questions about the node, and the
	/// primary connection has already asked them.
	pub fn media_config(&self) -> Option<Config> {
		self.node().map(|node| Config {
			node,
			stream: MEDIA_STREAM.into(),
			brotli: false,
			primary: false,
			// A read-only connection carries no freshness; the primary does.
			pocket: None,
		})
	}

	/// The core's handle, when there is a node to talk to
	pub fn handle(&self) -> Option<Handle> { self.core.lock().unwrap().clone() }

	/// Every wire the core holds — chunk's and media's. A token change
	/// belongs to all of them: handing it only to the primary leaves media
	/// dialing unauthenticated forever, and its reads never answer.
	pub fn handles(&self) -> Vec<Handle> {
		[self.handle(), self.media.lock().unwrap().clone()]
			.into_iter()
			.flatten()
			.collect()
	}

	/// The handle a stream's messages belong on. An unknown stream has
	/// none, and the bridge is told so rather than being answered by the
	/// wrong service.
	pub fn handle_for(&self, stream: &str) -> Option<Handle> {
		if stream == MEDIA_STREAM {
			self.media.lock().unwrap().clone()
		} else {
			self.handle()
		}
	}

	pub fn pending(&self) -> Pending {
		let live = self.live.lock().unwrap();
		Pending {
			count: live.count,
			resources: live.resources.clone(),
			state: live.kind(self.token().get().is_some()),
			synced_at: live.synced_at,
		}
	}

	/// Canonical-as-of-last-sync with our own queued writes on top: the
	/// cache is written at queue time, so what the user typed offline is
	/// what the app shows them when it reopens.
	pub fn cached(&self, resource: &str) -> Option<String> {
		self.cache.lock().unwrap().get(resource).map(str::to_owned)
	}

	pub fn cache_set(&self, resource: &str, value: &str) {
		self.cache.lock().unwrap().set(resource, value);
	}

	pub fn cache_remove(&self, resource: &str) {
		self.cache.lock().unwrap().remove(resource);
	}

	/// Records a value the **node** sent us, in the form the cache (and so
	/// [`base_for`](Self::base_for)) needs: the raw value, not the wire form.
	///
	/// Every `value` on the wire is `serde_json::to_string(&T)` of whatever
	/// the owner serialized — for `chunks/<id>/value` that's a `ChunkValue
	/// (String)`, i.e. a JSON string. The node hashes the **raw** string for
	/// a write's `base` (see `write_journaled`), and the SPA writes raw text,
	/// so the cache has to hold raw too — otherwise `base_for` hashes the
	/// JSON-encoded form and every edit after a read looks stale → a spurious
	/// conflict copy. Decoding as a `String` undoes the wire encoding for
	/// chunk values; anything that isn't a JSON string (views, `user`, …)
	/// stays as-is, and `base_for` is never asked about those anyway.
	pub fn cache_set_from_node(&self, resource: &str, wire: &str) {
		self.cache_set(resource, &raw_from_wire(wire));
	}

	pub fn cache_flush(&self) {
		if let Err(err) = self.cache.lock().unwrap().flush() {
			warn!("Couldn't persist the cache: {err}");
		}
	}

	/// The `value_hash` a write to `resource` is made against: the version
	/// we last saw from the node (or last wrote ourselves). `None` — nothing
	/// cached — means "a create", which is exactly what the node needs to
	/// hear to accept a client-minted id.
	pub fn base_for(&self, resource: &str) -> Option<String> {
		self.cached(resource).map(|v| fnv1a(&v).to_string())
	}

	/// Points the shell at a node, persists it, and (re)starts the core.
	pub async fn set_node(&self, app: &AppHandle, node: &str) -> Result<NodeInfo, String> {
		let node = validate_node(node)?;
		let _held = self.start_lock.lock().await;
		// The new cache first: if it can't open, nothing has swapped and the
		// old node keeps running as if we were never asked.
		let cache = Cache::open(cache_path(&self.data, Some(&node)))
			.map_err(|err| format!("Couldn't open a cache for {node}: {err}"))?;
		// Retire the old cores *before* the swap: a late pump event or a
		// pocket token landing after it would file the old node's values
		// under the new node's cache and token — one family reading another's.
		self.retire();
		// Journal and cache are per node, so switching them is opening
		// different files, never sharing one
		self.cache_flush();
		write_node(&self.data, &node)?;
		*self.node.lock().unwrap() = Some(node.clone());
		*self.cache.lock().unwrap() = cache;
		self.start_inner(app).await;
		Ok(self.info())
	}

	/// Retires the running cores: the generation bump makes their last
	/// events unspeakable, and both wires are told to stop. Returns the new
	/// generation, the one the next cores will speak under.
	fn retire(&self) -> u64 {
		let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
		for old in [
			self.core.lock().unwrap().take(),
			self.media.lock().unwrap().take(),
		] {
			if let Some(old) = old {
				old.shutdown();
			}
		}
		generation
	}

	/// Starts (or restarts) the core against the configured node.
	///
	/// `async` because `conn::spawn` calls `tokio::spawn`: it needs a
	/// runtime in scope. The previous core, if any, is told to stop and
	/// exits on its own; the generation counter makes sure its last events
	/// can't speak for this one.
	pub async fn start(&self, app: &AppHandle) {
		let _held = self.start_lock.lock().await;
		self.start_inner(app).await;
	}

	/// [`start`](Self::start)'s body, assuming [`Self::start_lock`] is held —
	/// so a `set_node` mid-start can't interleave two cores.
	async fn start_inner(&self, app: &AppHandle) {
		let Some(cfg) = self.config() else {
			info!("No node configured yet; waiting for the first-run screen.");
			return;
		};
		// The journal opens before the old core is touched: a journal that
		// can't persist is a promise we can't keep, and failing here leaves
		// the previous core running instead of leaving nothing at all.
		let journal = match Journal::open(journal_path(&self.data, Some(&cfg.node))) {
			// Everything queued from here on says who wrote it, so a note that
			// reaches the owner by way of another phone still carries its own
			// proof instead of leaning on the socket it arrived on
			Ok(v) => v.signed_by(self.device.clone()),
			Err(err) => {
				warn!("Couldn't open a journal for {}: {err}", cfg.node);
				// Said where the widget can see it, not just in a log: a bare
				// return here strands the app on a spinner forever
				let reason = format!("Couldn't open your journal: {err}");
				self.set_status(Status::Offline(reason.clone()));
				emit(
					app,
					EV_STATUS,
					serde_json::json!({"state": "offline", "reason": reason}),
				);
				emit(app, EV_PENDING, self.pending());
				return;
			},
		};
		// What the member typed before a kill, put back in front of them
		// before the journal moves into the core: see [`replay_pending`].
		replay_pending(&mut self.cache.lock().unwrap(), &journal);
		let generation = self.retire();
		// Queued photos: the bytes beside the journal, posted over the same
		// HTTP the webview's own uploads take. A spool we can't open costs
		// offline uploads and nothing else, so it isn't fatal.
		let uploads = match Spool::open(spool_path(&self.data, Some(&cfg.node))) {
			Ok(spool) => Some(Uploads::new(
				spool,
				Arc::new(ShellUploader::new(self.http.clone(), cfg.node.clone())),
			)),
			Err(err) => {
				warn!(
					"No upload spool for {} ({err}); photos need a network.",
					cfg.node
				);
				None
			},
		};
		let pending = journal.pending_count();
		let (handle, events) =
			conn::spawn_with(cfg.clone(), self.token().get(), journal, uploads);
		*self.core.lock().unwrap() = Some(handle);
		info!(
			"Core started against {}{} ({pending} queued).",
			cfg.node, cfg.stream
		);
		{
			let app = app.clone();
			let stream = cfg.stream.clone();
			tokio::spawn(async move { pump(app, events, generation, stream).await });
		}

		// media's stream, carried beside it. Its journal is opened and never
		// written to: uploads belong to the core's queue above, and every
		// other media message is a read.
		let Some(media_cfg) = self.media_config() else {
			return;
		};
		match Journal::open(media_journal_path(&self.data, Some(&cfg.node)))
			.map(|j| j.signed_by(self.device.clone()))
		{
			Ok(journal) => {
				let (handle, events) =
					conn::spawn_with(media_cfg.clone(), self.token().get(), journal, None);
				*self.media.lock().unwrap() = Some(handle);
				info!("Also carrying {}{}.", media_cfg.node, media_cfg.stream);
				let app = app.clone();
				tokio::spawn(
					async move { pump(app, events, generation, MEDIA_STREAM.into()).await },
				);
			},
			Err(err) => warn!("Couldn't carry {}: {err}", media_cfg.stream),
		}
	}

	fn set_status(&self, status: Status) {
		let mut live = self.live.lock().unwrap();
		live.status = status;
		live.mark_synced();
	}

	fn set_queue(&self, count: usize, resources: Vec<String>) {
		let mut live = self.live.lock().unwrap();
		live.count = count;
		live.resources = resources;
		live.mark_synced();
	}

	fn is_current(&self, generation: u64) -> bool {
		self.generation.load(Ordering::SeqCst) == generation
	}
}

impl Live {
	/// Online with an empty queue *is* a successful drain, so that's when
	/// the clock gets set. Everything else leaves it alone: a date the app
	/// can't stand behind is worse than no date.
	fn mark_synced(&mut self) {
		if self.status == Status::Online && self.count == 0 {
			self.synced_at = Some(now());
		}
	}
}

/// Everything a core pushes, forwarded to the webview under the stream it
/// belongs to.
async fn pump(
	app: AppHandle,
	mut events: UnboundedReceiver<Event>,
	generation: u64,
	stream: String,
) {
	let shell = app.state::<std::sync::Arc<Shell>>().inner().clone();
	// media's connection carries reads: its queue is always empty and its
	// health is not what the honesty widget speaks for (chunk's is, and one
	// widget saying two things would be worse than it saying one).
	let primary = stream != MEDIA_STREAM;
	while let Some(event) = events.recv().await {
		if !shell.is_current(generation) {
			debug!("A retired core still had something to say; dropping it.");
			continue;
		}
		if !primary && !matches!(event, Event::Message(_)) {
			debug!("{stream}: {event:?}");
			continue;
		}
		match event {
			Event::Status(status) => {
				let (state, reason) = match &status {
					Status::Connecting => ("connecting", None),
					Status::Online => ("online", None),
					Status::Offline(reason) => ("offline", Some(reason.clone())),
					Status::SignedOut => ("signed_out", None),
				};
				shell.set_status(status);
				emit(
					&app,
					EV_STATUS,
					serde_json::json!({"state": state, "reason": reason}),
				);
				emit(&app, EV_PENDING, shell.pending());
			},
			Event::Message(m) => on_message(&app, &shell, &stream, m),
			Event::Acked {
				op,
				outcome,
				id,
				conflict_id,
			} => {
				debug!("Op {op} landed: {outcome:?} on {id:?} (copy {conflict_id:?}).");
				emit(
					&app,
					EV_ACKED,
					serde_json::json!({
						"op": op,
						"outcome": outcome,
						"id": id,
						"conflict_id": conflict_id,
					}),
				);
			},
			Event::Refused {
				op,
				resource,
				reason,
			} => {
				warn!("The node refused op {op} on {resource}: {reason}. It stays queued.");
				emit(
					&app,
					EV_REFUSED,
					serde_json::json!({"op": op, "resource": resource, "reason": reason}),
				);
			},
			Event::Reminted { from, to } => {
				// The optimistic value follows the note to its new id, so a
				// re-minted create doesn't blank the editor
				if let Some(value) = shell.cached(&from) {
					shell.cache_set(&to, &value);
				}
				emit(
					&app,
					EV_REMINTED,
					serde_json::json!({"from": from, "to": to}),
				);
			},
			Event::Pending { count, resources } => {
				shell.set_queue(count, resources);
				emit(&app, EV_PENDING, shell.pending());
			},
			// A fresh session arrived by pocket (D7). The core is already
			// using it; this end makes it survive a restart.
			Event::Token(token) => {
				info!("A fresh session arrived by pocket; keeping it.");
				shell.token().set(&token).ok();
				// media dials with the token it was spawned with, and a read-only
				// wire never hears about a mint — hand it over, or its reads keep
				// failing auth until the next restart. Not the primary's: its own
				// wire holds the fresh one and is already reconnecting.
				if let Some(media) = shell.handle_for(MEDIA_STREAM) {
					media.set_token(Some(token));
				}
			},
		}
	}
	debug!("Core generation {generation} on {stream} stopped talking.");
}

/// A broadcast, or a reply nobody was holding: cache it and hand it to the
/// webview as text (see `bridge.js` on why text and not binary).
fn on_message(app: &AppHandle, shell: &Shell, stream: &str, m: SocketMessage) {
	// Only the core's own stream feeds the cache. Resource names are per
	// service — `user` and `views/…` exist on both — so caching media's
	// answers under chunk's keys would hand the editor somebody's photo
	// stats as a note, and poison the `base` its next write travels with.
	if stream != MEDIA_STREAM {
		if let Some(value) = &m.value {
			if !m.resource.is_empty() {
				if let Some(resource) = m.resource.strip_suffix("/diff") {
					// A diff is only meaningful to whoever holds the old value —
					// the webview does, we don't, and re-implementing chunk's
					// diff here would be a second source of truth. Re-read the
					// value instead: the cache stays honest, and so does the
					// `base` our next write is made against.
					refresh(app, resource.to_owned());
				} else {
					shell.cache_set_from_node(&m.resource, value);
				}
			}
		}
	}
	emit_socket(app, stream, &proto::to_text(&m));
}

/// One socket message to the webview, named with the stream it belongs to.
///
/// A JSON *string* inside, not an object: `SocketDB.on_message` parses
/// text, and the core has already un-brotli'd it (see `bridge.js`). The
/// stream beside it is what lets two `SocketDB`s share one IPC channel
/// without answering each other's requests.
pub fn emit_socket(app: &AppHandle, stream: &str, text: &str) {
	emit(
		app,
		EV_SOCKET,
		serde_json::json!({"stream": stream, "text": text}),
	);
}

/// Asks the node for a resource's current value, purely to keep the cache
/// (and so the next write's `base`) truthful. Nothing is emitted: the
/// webview already knows, it applied the diff itself.
fn refresh(app: &AppHandle, resource: String) {
	let app = app.clone();
	tokio::spawn(async move {
		let shell = app.state::<std::sync::Arc<Shell>>().inner().clone();
		let Some(handle) = shell.handle() else { return };
		match handle.request(&resource, None).await {
			Ok(Some(value)) => shell.cache_set_from_node(&resource, &value),
			Ok(None) => {},
			Err(reason) => debug!("Couldn't refresh {resource}: {reason}"),
		}
	});
}

pub fn emit<S: Serialize + Clone>(app: &AppHandle, event: &str, payload: S) {
	if let Err(err) = app.emit(event, payload) {
		warn!("Couldn't emit {event}: {err}");
	}
}

/// Persists the cache on a timer, so a kill -9 costs a round trip and never
/// a value. (The journal fsyncs on every append; this doesn't need to.)
pub async fn flush_loop(app: AppHandle) {
	loop {
		tokio::time::sleep(Duration::from_secs(10)).await;
		app.state::<std::sync::Arc<Shell>>().cache_flush();
	}
}

/// Is this message a write the journal must own?
///
/// chunk's only socket write is `chunks/<id>/value` carrying a value;
/// `views/*`, `user` and a bare `chunks/<id>` are reads. Everything else
/// would be a write we invented, so it isn't one.
pub fn is_write(m: &SocketMessage) -> bool {
	if m.value.is_none() {
		return false;
	}
	let mut parts = m.resource.split('/');
	parts.next() == Some("chunks")
		&& parts.next().is_some_and(|id| !id.is_empty())
		&& parts.next() == Some("value")
		&& parts.next().is_none()
}

/// `common::utils::fnv1a`, copied rather than imported: `common` is a server
/// crate (axum, tower) and this app has to build for Android. Same
/// constants, pinned below by the same known vectors.
pub fn fnv1a(v: &str) -> u64 {
	let mut h: u64 = 0xcbf29ce484222325;
	for b in v.as_bytes() {
		h ^= *b as u64;
		h = h.wrapping_mul(0x100000001b3);
	}
	h
}

/// Replays the journal's pending writes into the in-memory cache, oldest
/// first — so the newest entry per resource wins, which is the member's
/// latest intent.
///
/// `commands::queue` mirrors every write into the cache as it journals it,
/// but the cache only flushes every 10s ([`flush_loop`]): a kill inside
/// that window keeps the write (the journal fsyncs as it goes) and loses
/// the mirror, so reopening offline would serve the pre-edit value — the
/// member re-types from stale text and later conflicts with themselves.
/// This replay is what makes [`Shell::cached`]'s promise — what you typed
/// offline is what you see on reopen — true across such a kill. It runs on
/// every start, including the one `set_node` triggers after reopening the
/// cache. Journal values are raw, the same form `queue` mirrors, so this
/// is a plain [`Cache::set`] — never [`raw_from_wire`]. Uploads are bytes
/// in the spool, not values anyone reads back, so they stay out.
fn replay_pending(cache: &mut Cache, journal: &Journal) {
	for entry in journal.iter() {
		if upload::is_upload(&entry.resource) {
			continue;
		}
		cache.set(&entry.resource, &entry.value);
	}
}

/// The raw value a `value` field on the wire carries, undoing the JSON
/// encoding every `From<(&str, &T: Serialize)> for SocketMessage` applies.
///
/// For `chunks/<id>/value` the node sends `ChunkValue(String)`, which
/// serializes as a JSON string; `write_journaled` hashes the **raw** string
/// for a write's `base`, so the cache has to hold raw — not the wire form —
/// or `base_for` hashes the wrong bytes and every edit after a read looks
/// stale. Anything that isn't a JSON string (views, `user`, …) is returned
/// as-is; `base_for` is never asked about those.
fn raw_from_wire(wire: &str) -> String {
	serde_json::from_str::<String>(wire).unwrap_or_else(|_| wire.to_owned())
}

/// `https://host[:port]`, the way the first-run screen asks for it.
/// Rejected reasons are shown to a human verbatim, so they read like
/// sentences.
pub fn validate_node(node: &str) -> Result<String, String> {
	let node = node.trim().trim_end_matches('/').to_owned();
	if node.is_empty() {
		return Err("A node address, like https://talebox.example".into());
	}
	let rest = match node.split_once("://") {
		Some(("https", rest)) => rest,
		Some(("http", rest)) => rest,
		Some((scheme, _)) => return Err(format!("'{scheme}://' isn't http:// or https://")),
		None => return Err(format!("'{node}' needs an https:// in front of it")),
	};
	if rest.is_empty() || rest.starts_with('/') {
		return Err(format!("'{node}' has no host"));
	}
	if rest.contains('/') {
		return Err(format!("'{node}' should be a host, with no path after it"));
	}
	Ok(node)
}

fn now() -> u64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map(|d| d.as_secs())
		.unwrap_or(0)
}

/// One directory per node, so switching nodes never mixes two queues, two
/// caches or two tokens.
fn node_dir(data: &Path, node: Option<&str>) -> PathBuf {
	data.join("nodes").join(slug(node.unwrap_or("unset")))
}
fn journal_path(data: &Path, node: Option<&str>) -> PathBuf {
	node_dir(data, node).join("journal")
}
fn cache_path(data: &Path, node: Option<&str>) -> PathBuf {
	node_dir(data, node).join("cache.json")
}
fn token_path(data: &Path, node: Option<&str>) -> PathBuf {
	node_dir(data, node).join("token")
}
/// Queued photos: bytes beside the journal that names them
fn spool_path(data: &Path, node: Option<&str>) -> PathBuf {
	node_dir(data, node).join("spool")
}
/// media's connection needs a journal to be handed; it never gets a write
fn media_journal_path(data: &Path, node: Option<&str>) -> PathBuf {
	node_dir(data, node).join("media.journal")
}

/// The device key, deliberately **above** `nodes/`: a token is a node's to
/// issue and honour, but this is the phone's own name. Filing it per node
/// would mint a second identity on a node switch, and one phone reading as
/// two devices is exactly what a signature is supposed to prevent.
fn device_path(data: &Path) -> PathBuf { data.join("device.key") }

/// A node address as a directory name: readable, and never a path.
fn slug(node: &str) -> String {
	node
		.chars()
		.map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
		.collect()
}

/// The configured node lives next to the journals, in plain text: one line
/// a human can read, edit, or delete to start over.
fn read_node(data: &Path) -> Option<String> {
	let stored = std::fs::read_to_string(data.join("node"))
		.ok()
		.map(|v| v.trim().to_owned())
		.filter(|v| !v.is_empty());
	// The dev loop (and `test_e2e`) point the app at a stack with an env
	// var, exactly like the headless binary does
	let node = stored.or_else(|| std::env::var("TALEBOX_NODE").ok());
	node.and_then(|v| validate_node(&v).ok())
}

fn write_node(data: &Path, node: &str) -> Result<(), String> {
	std::fs::create_dir_all(data)
		.and_then(|_| std::fs::write(data.join("node"), node))
		.map_err(|err| format!("Couldn't remember that node: {err}"))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn msg(resource: &str, value: Option<&str>) -> SocketMessage {
		SocketMessage {
			resource: resource.into(),
			value: value.map(Into::into),
			..Default::default()
		}
	}

	#[test]
	fn fnv1a_matches_the_server() {
		// Same vectors as common::utils::fnv1a's own test: the base a write
		// travels with has to hash the way the node hashes
		assert_eq!(fnv1a(""), 0xcbf29ce484222325);
		assert_eq!(fnv1a("a"), 0xaf63dc4c8601ec8c);
		assert_eq!(fnv1a("foobar"), 0x85944171f73967e8);
	}

	#[test]
	fn base_for_hashes_the_raw_value_not_the_wire_form() {
		// The node sends `value = serde_json::to_string(&ChunkValue(raw))`,
		// i.e. a JSON string on the wire; the node's `write_journaled` hashes
		// the **raw** value for the `base` comparison. A write's base must be
		// `fnv1a(raw)`, so a value cached from the node (`cache_set_from_node`)
		// has to be decoded before it's hashed — otherwise every edit after a
		// read is a spurious conflict. (The e2e suite pins this contract:
		// `base = fnv1a(raw)`.)
		let raw = "# Shared\n\nthe original\n";
		// what the node sends: `serde_json::to_string(&ChunkValue(raw))`
		let wire = serde_json::to_string(raw).unwrap();
		// `cache_set_from_node` decodes wire → raw before storing
		let cached = raw_from_wire(&wire);
		assert_eq!(cached, raw);
		// and `base_for` is `fnv1a(cached)` — which must equal `fnv1a(raw)`,
		// the bytes the node hashes
		assert_eq!(fnv1a(&cached), fnv1a(raw));
		// A JSON object (views, user) is left untouched, not mis-decoded
		let view = serde_json::json!({"a": 1}).to_string();
		assert_eq!(raw_from_wire(&view), view);
	}

	#[test]
	fn only_a_chunk_value_with_a_value_is_a_write() {
		assert!(is_write(&msg("chunks/babab_dabab/value", Some("# Note\n"))));
		// Reads, every one of them
		assert!(!is_write(&msg("chunks/babab_dabab/value", None)));
		assert!(!is_write(&msg("chunks/babab_dabab", Some("x"))));
		assert!(!is_write(&msg("chunks/babab_dabab/value/diff", Some("x"))));
		assert!(!is_write(&msg("views/notes", Some("x"))));
		assert!(!is_write(&msg("user", Some("x"))));
		assert!(!is_write(&msg("chunks//value", Some("x"))));
	}

	#[test]
	fn node_addresses_read_like_sentences() {
		assert_eq!(
			validate_node(" https://talebox.example/ ").unwrap(),
			"https://talebox.example"
		);
		assert_eq!(
			validate_node("http://10.0.0.2:4002").unwrap(),
			"http://10.0.0.2:4002"
		);
		assert!(validate_node("").is_err());
		assert!(validate_node("talebox.example").is_err());
		assert!(validate_node("ftp://talebox.example").is_err());
		assert!(validate_node("https://").is_err());
		assert!(validate_node("https://talebox.example/chunk").is_err());
	}

	#[test]
	fn a_slug_is_never_a_path() {
		let s = slug("https://talebox.example:8443");
		assert!(!s.contains('/') && !s.contains('.') && !s.contains(':'));
		assert_eq!(s, "https___talebox_example_8443");
	}

	#[test]
	fn state_reads_the_queue_against_the_connection() {
		let mut live = Live {
			status: Status::Online,
			count: 0,
			resources: vec![],
			synced_at: None,
		};
		assert_eq!(live.kind(true), PendingKind::Ok);
		live.count = 2;
		assert_eq!(live.kind(true), PendingKind::Syncing);
		// No token: never "syncing", because nothing is going to drain
		assert_eq!(live.kind(false), PendingKind::SignedOut);
		live.status = Status::Connecting;
		assert_eq!(live.kind(true), PendingKind::Offline);
		live.status = Status::Offline("Connection lost".into());
		assert_eq!(live.kind(true), PendingKind::Offline);
		live.status = Status::SignedOut;
		assert_eq!(live.kind(true), PendingKind::SignedOut);
	}

	#[test]
	fn replay_puts_the_journal_back_on_top_of_the_cache() {
		// A kill inside the cache's 10s flush window: the journal kept the
		// member's edit, the cache still holds what the node last said
		let dir =
			std::env::temp_dir().join(format!("talebox_app_replay_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		std::fs::create_dir_all(&dir).unwrap();
		let mut cache = Cache::open(dir.join("cache.json")).unwrap();
		let mut journal = Journal::open(dir.join("journal")).unwrap();
		cache.set("chunks/babab_dabab/value", "what the node last said");
		let op = journal
			.push("chunks/babab_dabab/value", "typed offline", Some("h1"))
			.unwrap();
		// One in flight, one accumulating: oldest→newest replay means the
		// newest — the member's latest intent — is what the cache ends up with
		journal.mark_sent(&op);
		journal
			.push(
				"chunks/babab_dabab/value",
				"typed offline, twice",
				Some("h1"),
			)
			.unwrap();
		// An upload is bytes in the spool, never a value anyone reads back
		journal
			.push("media/uploads/babab_dabab", r#"{"mime":"image/png"}"#, None)
			.unwrap();

		replay_pending(&mut cache, &journal);
		assert_eq!(
			cache.get("chunks/babab_dabab/value"),
			Some("typed offline, twice")
		);
		assert_eq!(cache.get("media/uploads/babab_dabab"), None);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn only_a_real_drain_dates_a_sync() {
		let mut live = Live {
			status: Status::Offline("nope".into()),
			count: 1,
			resources: vec![],
			synced_at: None,
		};
		live.mark_synced();
		assert_eq!(live.synced_at, None, "offline with a queue dates nothing");
		live.status = Status::Online;
		live.mark_synced();
		assert_eq!(live.synced_at, None, "a queue that hasn't drained either");
		live.count = 0;
		live.mark_synced();
		assert!(live.synced_at.is_some());
	}
}
