//! The shell's half of the client core: what the webview is allowed to ask
//! for, and what it hears back.
//!
//! Everything network-shaped lives here or in [`crate::http`]; the webview
//! only renders. Writes go to the journal first, always — this file never
//! sends one straight to the node.

use std::{
	collections::{HashMap, HashSet},
	path::{Path, PathBuf},
	sync::{
		Arc, Mutex,
		atomic::{AtomicBool, AtomicU64, Ordering},
	},
	time::{Duration, SystemTime, UNIX_EPOCH},
};

use client::{
	cache::Cache,
	conn::{self, Config, Event, Handle, Status, Uploads},
	journal::{Journal, Outcome},
	proto::{self, SocketMessage},
	secret::{DeviceKey, FileToken, TokenStore},
	upload::{self, Spool},
};
use log::{debug, info, warn};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Runtime};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::{blob_cache::BlobCache, http::ShellUploader};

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

/// tavla's stream, carried the same way: the views every device of a
/// member shares (the sidebar, a transcript, what's answering) and the
/// pings that refresh them. Read-only like media's — tavla's writes are
/// HTTP doors through the bridge's `fetch`, and its tokens ride SSE
/// through the front door — so it is a secondary connection too.
pub const TAVLA_STREAM: &str = "/tavla/stream";

/// The read-only connections carried beside the core's own. Each has its
/// own handle, its own journal (opened, never written) and its own cache
/// namespace: resource names are per service (`user` exists on all three),
/// so one map would answer each with another's values.
pub const SECONDARY_STREAMS: [&str; 2] = [MEDIA_STREAM, TAVLA_STREAM];

/// Is `stream` one of the carried read-only connections?
pub fn is_secondary(stream: &str) -> bool { SECONDARY_STREAMS.contains(&stream) }

/// The shell this process is running, when one is running.
///
/// A doorbell is answered on a thread the app knows nothing about — Android
/// hands the push to a service, and a service has no `AppHandle` and no way
/// of being given one (`crate::wake`). This is how the wake finds a core
/// that is already up instead of opening a second one over the same journal,
/// which is two writers on one file and the one thing this shell may never
/// do. A `Weak`, because nothing here owns the shell.
static LIVE: Mutex<Option<std::sync::Weak<Shell>>> = Mutex::new(None);

/// Says this shell is the process's, once, from `setup`.
pub fn attach(shell: &Arc<Shell>) { *LIVE.lock().unwrap() = Some(Arc::downgrade(shell)); }

/// The running shell, or nothing at all — which is a cold process, and
/// means the caller may open one of its own.
pub fn live() -> Option<Arc<Shell>> {
	LIVE
		.lock()
		.unwrap()
		.as_ref()
		.and_then(std::sync::Weak::upgrade)
}

/// The service a stream belongs to (`/media/stream` → `media`), which
/// names its files beside chunk's.
fn service_of(stream: &str) -> &str {
	stream
		.trim_start_matches('/')
		.split('/')
		.next()
		.unwrap_or("")
}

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
	/// `count` is everything waiting — the journal *and* the delete queue —
	/// so "Syncing" covers a drain of either kind.
	fn kind(&self, signed_in: bool, count: usize) -> PendingKind {
		if !signed_in {
			return PendingKind::SignedOut;
		}
		match self.status {
			Status::SignedOut => PendingKind::SignedOut,
			// Connecting is offline until proven otherwise: a spinner that
			// might mean "connected" is the lie we're avoiding
			Status::Connecting | Status::Offline(_) => PendingKind::Offline,
			Status::Online if count > 0 => PendingKind::Syncing,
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
	/// The owner's own last word per resource, without our writes over it —
	/// the thing to fall back to when one of those writes turns out not to
	/// have landed ([`Shell::retract`]).
	///
	/// In memory, and only for the primary stream: this exists to undo a
	/// prediction made in this run, and a run that ended took its
	/// predictions with it. Kept beside the cache rather than in it because
	/// the cache is what the screen reads and the screen must keep showing
	/// what the member typed.
	confirmed: Mutex<HashMap<String, String>>,
	/// The secondary streams' last-known answers, one namespace each:
	/// resource names are per service (`user`, `views/…` exist on chunk,
	/// media and tavla alike), so one map would answer each with another's
	/// values. Keyed by stream (`SECONDARY_STREAMS`).
	caches: Mutex<HashMap<String, Cache>>,
	/// Notes deleted offline, waiting for the node: plain ids. The journal
	/// can't say "delete" (an `Entry` is a signed value), so this queue rides
	/// beside it — see docs/offline.md, "Deletes".
	deletes: Mutex<Vec<String>>,
	/// Viewed media bytes, for offline viewing (docs/offline.md, "Media")
	blobs: Mutex<BlobCache>,
	/// One mirror walk at a time (see [`resync`])
	resyncing: AtomicBool,
	core: Mutex<Option<Handle>>,
	/// The secondary streams, read-only, by stream. Not the journal's
	/// connection.
	secondary: Mutex<HashMap<String, Handle>>,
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
		let caches = open_caches(&data, node.as_deref())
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
		let deletes = read_deletes(&data, node.as_deref());
		let blobs = BlobCache::new(blobs_dir(&data, node.as_deref()));
		Self {
			data,
			device,
			node: Mutex::new(node),
			cache: Mutex::new(cache),
			caches: Mutex::new(caches),
			confirmed: Mutex::new(HashMap::new()),
			deletes: Mutex::new(deletes),
			blobs: Mutex::new(blobs),
			resyncing: AtomicBool::new(false),
			core: Mutex::new(None),
			secondary: Mutex::new(HashMap::new()),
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

	/// Where everything this shell keeps lives. Device-wide things sit at
	/// the root of it (the signing key, the wake-up address); a household's
	/// journal, cache and token hang under `nodes/<slug>/`.
	pub fn data(&self) -> &Path { &self.data }

	/// What this device has already said about this household's notes, or
	/// nothing at all before a node is configured — see
	/// [`crate::notify::Told`].
	pub fn notices(&self) -> Option<PathBuf> {
		self
			.node()
			.map(|node| notices_path(&self.data, Some(&node)))
	}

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

	/// A secondary stream's config, on the same node. Plain text, and
	/// secondary: the whoami probe and the seal poll are questions about the
	/// node, and the primary connection has already asked them.
	pub fn secondary_config(&self, stream: &str) -> Option<Config> {
		self.node().map(|node| Config {
			node,
			stream: stream.into(),
			brotli: false,
			primary: false,
			// A read-only connection carries no freshness; the primary does.
			pocket: None,
		})
	}

	/// The core's handle, when there is a node to talk to
	pub fn handle(&self) -> Option<Handle> { self.core.lock().unwrap().clone() }

	/// Every wire the core holds — chunk's and the secondary ones. A token
	/// change belongs to all of them: handing it only to the primary leaves
	/// the others dialing unauthenticated forever, and their reads never
	/// answer.
	pub fn handles(&self) -> Vec<Handle> {
		let mut all: Vec<Handle> = self.handle().into_iter().collect();
		all.extend(self.secondary.lock().unwrap().values().cloned());
		all
	}

	/// The handle a stream's messages belong on. An unknown stream has
	/// none, and the bridge is told so rather than being answered by the
	/// wrong service.
	pub fn handle_for(&self, stream: &str) -> Option<Handle> {
		if is_secondary(stream) {
			self.secondary.lock().unwrap().get(stream).cloned()
		} else {
			self.handle()
		}
	}

	pub fn pending(&self) -> Pending {
		// Queued deletes are pending writes like any other: they count, they
		// name their notes, and "Syncing" covers their drain too.
		let deletes = self.deletes.lock().unwrap().clone();
		let live = self.live.lock().unwrap();
		let count = live.count + deletes.len();
		let mut resources = live.resources.clone();
		resources.extend(deletes.iter().map(|id| format!("chunks/{id}")));
		Pending {
			count,
			resources,
			state: live.kind(self.token().get().is_some(), count),
			synced_at: live.synced_at,
		}
	}

	/// What the *journal* still holds — the delete drain waits on this, so a
	/// queued create can't be deleted before it lands.
	pub fn journal_count(&self) -> usize { self.live.lock().unwrap().count }

	/// Canonical-as-of-last-sync with our own queued writes on top: the
	/// cache is written at queue time, so what the user typed offline is
	/// what the app shows them when it reopens.
	///
	/// The list views get this device's own story laid over them — queued
	/// creates prepended to the notes list, queued deletes filtered out of
	/// every view — because the node's lists can't know either yet
	/// (docs/offline.md).
	pub fn cached(&self, resource: &str) -> Option<String> {
		if resource == "views/notes" {
			return self.cached_notes();
		}
		let raw = self.cache.lock().unwrap().get(resource).map(str::to_owned);
		if resource.starts_with("views/") {
			return raw.map(|v| self.without_deleted(&v));
		}
		raw
	}

	/// The cached notes list with queued creates on top and queued deletes
	/// gone. A create's row is synthesized from its cached value — the node's
	/// preview shape, near enough for a list — and prepended, the way the
	/// node sorts (newest first).
	fn cached_notes(&self) -> Option<String> {
		let raw = self
			.cache
			.lock()
			.unwrap()
			.get("views/notes")
			.map(str::to_owned);
		let mut rows: Vec<serde_json::Value> = raw
			.as_deref()
			.and_then(|v| serde_json::from_str(v).ok())
			.unwrap_or_default();
		let deleted = self.deleted_ids();
		rows.retain(|row| row_id(row).is_none_or(|id| !deleted.contains(id)));
		let listed: HashSet<String> = rows
			.iter()
			.filter_map(|r| row_id(r).map(str::to_owned))
			.collect();
		let pending = self.live.lock().unwrap().resources.clone();
		let mut fresh = Vec::new();
		for resource in pending {
			let Some(id) = resource
				.strip_prefix("chunks/")
				.and_then(|r| r.strip_suffix("/value"))
			else {
				continue;
			};
			if listed.contains(id) || deleted.contains(id) {
				continue;
			}
			let Some(value) = self.cache.lock().unwrap().get(&resource).map(str::to_owned)
			else {
				continue;
			};
			fresh.push(serde_json::json!({
				"id": id,
				"modified": now(),
				"value": value_short(&value),
			}));
		}
		if raw.is_none() && fresh.is_empty() {
			return None;
		}
		fresh.extend(rows);
		serde_json::to_string(&fresh).ok()
	}

	/// A cached view without the notes this device deleted offline. Anything
	/// that isn't a list of rows passes through untouched.
	fn without_deleted(&self, raw: &str) -> String {
		let deleted = self.deleted_ids();
		if deleted.is_empty() {
			return raw.to_owned();
		}
		let Ok(mut rows) = serde_json::from_str::<Vec<serde_json::Value>>(raw) else {
			return raw.to_owned();
		};
		rows.retain(|row| row_id(row).is_none_or(|id| !deleted.contains(id)));
		serde_json::to_string(&rows).unwrap_or_else(|_| raw.to_owned())
	}

	fn deleted_ids(&self) -> HashSet<String> {
		self.deletes.lock().unwrap().iter().cloned().collect()
	}

	/// Queues ids the node couldn't be told to delete and hides them from
	/// the mirror at once: the notes disappear here now, and at home when
	/// it's back (docs/offline.md, "Deletes").
	pub fn queue_deletes(&self, ids: &[String]) {
		let node = self.node();
		{
			let mut deletes = self.deletes.lock().unwrap();
			for id in ids {
				if !deletes.contains(id) {
					deletes.push(id.clone());
				}
			}
			write_deletes(&self.data, node.as_deref(), &deletes);
		}
		let mut cache = self.cache.lock().unwrap();
		for id in ids {
			cache.remove(&format!("chunks/{id}"));
			cache.remove(&format!("chunks/{id}/value"));
		}
	}

	pub fn deletes(&self) -> Vec<String> { self.deletes.lock().unwrap().clone() }

	/// The node answered for these ids — they leave the queue.
	pub fn confirm_deletes(&self, ids: &[String]) {
		let node = self.node();
		let mut deletes = self.deletes.lock().unwrap();
		deletes.retain(|id| !ids.contains(id));
		write_deletes(&self.data, node.as_deref(), &deletes);
	}

	/// Viewed media bytes, by their path-and-query key.
	pub fn blob_get(&self, key: &str) -> Option<(String, Vec<u8>)> {
		self.blobs.lock().unwrap().get(key)
	}

	pub fn blob_put(&self, key: &str, content_type: &str, bytes: &[u8]) {
		self.blobs.lock().unwrap().put(key, content_type, bytes);
	}

	/// The node's search, answered from the mirror: a case-insensitive
	/// substring walk over every value held, newest first — what
	/// `local_search` (crate::http) serves when the node can't be asked.
	pub fn search_cached(&self, term: &str) -> Vec<serde_json::Value> {
		let term = term.trim().to_lowercase();
		if term.is_empty() {
			return Vec::new();
		}
		let deleted = self.deleted_ids();
		let cache = self.cache.lock().unwrap();
		let mut rows: Vec<(u64, serde_json::Value)> = cache
			.entries()
			.filter_map(|(resource, value)| {
				let id = resource.strip_prefix("chunks/")?.strip_suffix("/value")?;
				if deleted.contains(id) || !value.to_lowercase().contains(&term) {
					return None;
				}
				let modified = cache
					.get(&format!("chunks/{id}"))
					.and_then(|v| serde_json::from_str::<serde_json::Value>(v).ok())
					.and_then(|v| v.get("modified")?.as_u64());
				Some((
					modified.unwrap_or(0),
					serde_json::json!({
						"id": id,
						"value": value_short(value),
						"modified": modified,
					}),
				))
			})
			.collect();
		rows.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
		rows.into_iter().map(|(_, row)| row).collect()
	}

	pub fn cache_set(&self, resource: &str, value: &str) {
		self.cache.lock().unwrap().set(resource, value);
	}

	pub fn cache_remove(&self, resource: &str) {
		self.cache.lock().unwrap().remove(resource);
	}

	/// [`cached`](Self::cached), for the stream the question belongs to.
	pub fn cached_for(&self, stream: &str, resource: &str) -> Option<String> {
		if is_secondary(stream) {
			return self
				.caches
				.lock()
				.unwrap()
				.get(stream)
				.and_then(|cache| cache.get(resource).map(str::to_owned));
		}
		self.cached(resource)
	}

	/// [`cache_set_from_node`](Self::cache_set_from_node), per stream.
	pub fn cache_set_from_node_for(&self, stream: &str, resource: &str, wire: &str) {
		if is_secondary(stream) {
			if let Some(cache) = self.caches.lock().unwrap().get_mut(stream) {
				cache.set(resource, &raw_from_wire(wire));
			}
		} else {
			self.cache_set_from_node(resource, wire);
		}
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
		let raw = raw_from_wire(wire);
		self
			.confirmed
			.lock()
			.unwrap()
			.insert(resource.to_owned(), raw.clone());
		self.cache_set(resource, &raw);
	}

	/// **Take back a prediction the owner didn't take.**
	///
	/// A queued write is laid over the cache the moment it is queued, so
	/// the screen shows what was typed and so the *next* write can be based
	/// on it without waiting for an ack — typing runs ahead of the wire, and
	/// that is the point. It is a prediction that the write will land, and
	/// it is right almost always.
	///
	/// When it isn't — the owner refused the write, or took it as a copy —
	/// the cache is left naming a version the owner never held, and
	/// [`base_for`](Self::base_for) hands that to every later write. Each
	/// one is then stale by construction, and a stale base with write access
	/// is another conflict copy: one per save, for as long as somebody keeps
	/// typing. That is how one refusal became fourteen copies of one note in
	/// twenty-seven seconds on a real box.
	///
	/// So a prediction that failed is rolled back to the owner's own last
	/// word. From memory, not from the wire: this runs on the ack of a write
	/// that just failed, and asking the node again would put the fix behind
	/// the very connection that might be gone. `false` when there is nothing
	/// to roll back to — nothing of this resource was ever read here, which
	/// makes the write a create, and creates are re-minted, not re-based.
	pub fn retract(&self, resource: &str) -> bool {
		let confirmed = self.confirmed.lock().unwrap().get(resource).cloned();
		match confirmed {
			Some(value) => {
				self.cache_set(resource, &value);
				true
			},
			None => false,
		}
	}

	pub fn cache_flush(&self) {
		if let Err(err) = self.cache.lock().unwrap().flush() {
			warn!("Couldn't persist the cache: {err}");
		}
		for (stream, cache) in self.caches.lock().unwrap().iter_mut() {
			if let Err(err) = cache.flush() {
				warn!("Couldn't persist {}'s cache: {err}", service_of(stream));
			}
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
	pub async fn set_node<R: Runtime>(
		&self,
		app: &AppHandle<R>,
		node: &str,
	) -> Result<NodeInfo, String> {
		let node = validate_node(node)?;
		let _held = self.start_lock.lock().await;
		// The new caches first: if either can't open, nothing has swapped and
		// the old node keeps running as if we were never asked.
		let cache = Cache::open(cache_path(&self.data, Some(&node)))
			.map_err(|err| format!("Couldn't open a cache for {node}: {err}"))?;
		let caches = open_caches(&self.data, Some(&node))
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
		*self.caches.lock().unwrap() = caches;
		// Whose last word it was is part of the answer: another node's
		// values are not something to roll this one's writes back to
		self.confirmed.lock().unwrap().clear();
		// The delete queue and the media bytes are per node, like everything
		// else under `nodes/`
		*self.deletes.lock().unwrap() = read_deletes(&self.data, Some(&node));
		*self.blobs.lock().unwrap() = BlobCache::new(blobs_dir(&self.data, Some(&node)));
		self.start_inner(app).await;
		Ok(self.info())
	}

	/// Retires the running cores: the generation bump makes their last
	/// events unspeakable, and both wires are told to stop. Returns the new
	/// generation, the one the next cores will speak under.
	fn retire(&self) -> u64 {
		let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
		let mut old: Vec<Handle> = self.core.lock().unwrap().take().into_iter().collect();
		old.extend(self.secondary.lock().unwrap().drain().map(|(_, h)| h));
		for old in old {
			old.shutdown();
		}
		generation
	}

	/// Starts (or restarts) the core against the configured node.
	///
	/// `async` because `conn::spawn` calls `tokio::spawn`: it needs a
	/// runtime in scope. The previous core, if any, is told to stop and
	/// exits on its own; the generation counter makes sure its last events
	/// can't speak for this one.
	pub async fn start<R: Runtime>(&self, app: &AppHandle<R>) {
		let _held = self.start_lock.lock().await;
		self.start_inner(app).await;
	}

	/// [`start`](Self::start)'s body, assuming [`Self::start_lock`] is held —
	/// so a `set_node` mid-start can't interleave two cores.
	async fn start_inner<R: Runtime>(&self, app: &AppHandle<R>) {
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
		// What we've already said, per household: the told-set lives beside
		// this node's journal, because what one family was told is not
		// another's business (docs/notifications.md, "The budget").
		crate::notify::point_at(app, Some(notices_path(&self.data, Some(&cfg.node))));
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

		// The secondary streams, carried beside it: media's and tavla's.
		// Each journal is opened and never written to: uploads belong to the
		// core's queue above, tavla's writes are HTTP doors, and every other
		// message on these wires is a read.
		for stream in SECONDARY_STREAMS {
			let Some(sec_cfg) = self.secondary_config(stream) else {
				continue;
			};
			match Journal::open(secondary_journal_path(&self.data, Some(&cfg.node), stream))
				.map(|j| j.signed_by(self.device.clone()))
			{
				Ok(journal) => {
					let (handle, events) =
						conn::spawn_with(sec_cfg.clone(), self.token().get(), journal, None);
					self
						.secondary
						.lock()
						.unwrap()
						.insert(stream.to_string(), handle);
					info!("Also carrying {}{}.", sec_cfg.node, sec_cfg.stream);
					let app = app.clone();
					tokio::spawn(
						async move { pump(app, events, generation, stream.to_string()).await },
					);
				},
				Err(err) => warn!("Couldn't carry {}: {err}", sec_cfg.stream),
			}
		}
	}

	/// Starts the core with nobody to talk to, and waits until it answers.
	///
	/// [`start`](Self::start)'s twin for a process that has no app around
	/// it. A phone woken by a doorbell (`crate::wake`) has no window, no
	/// event loop and nothing a [`pump`] could speak to, so this spawns the
	/// wire, drains its events on the floor, and answers once the node is
	/// actually reachable.
	///
	/// `false` means the wake has nothing to look at — no node, no journal,
	/// or a node that wouldn't answer inside `patience` — and a wake that
	/// can't look says nothing at all, exactly like every other failure in
	/// this feature.
	pub(crate) async fn start_alone(&self, patience: Duration) -> bool {
		// Never over a core that is already up: its journal is open, and a
		// second writer on one journal is the thing this shell may never do.
		if self.handle().is_some() {
			return true;
		}
		let _held = self.start_lock.lock().await;
		let Some(cfg) = self.config() else {
			return false;
		};
		let journal = match Journal::open(journal_path(&self.data, Some(&cfg.node))) {
			Ok(v) => v.signed_by(self.device.clone()),
			Err(err) => {
				warn!("No journal for {} ({err}); nothing to wake for.", cfg.node);
				return false;
			},
		};
		let (handle, mut events) =
			conn::spawn_with(cfg.clone(), self.token().get(), journal, None);
		*self.core.lock().unwrap() = Some(handle);
		let (online, woke) = tokio::sync::oneshot::channel();
		// The token store and not `&self`: the task outlives this call, and a
		// pocket-minted session arriving mid-wake is worth keeping — it is
		// the same D7 renewal the desktop's pump does, and a wake that threw
		// it away would leave the phone signed out at the cliff.
		let tokens = self.token();
		tokio::spawn(async move {
			let mut online = Some(online);
			while let Some(event) = events.recv().await {
				match event {
					Event::Status(Status::Online) => {
						if let Some(tx) = online.take() {
							tx.send(()).ok();
						}
					},
					Event::Token(token) => {
						tokens.set(&token).ok();
					},
					_ => {},
				}
			}
		});
		matches!(tokio::time::timeout(patience, woke).await, Ok(Ok(())))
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
async fn pump<R: Runtime>(
	app: AppHandle<R>,
	mut events: UnboundedReceiver<Event>,
	generation: u64,
	stream: String,
) {
	let shell = app.state::<std::sync::Arc<Shell>>().inner().clone();
	// A secondary connection carries reads: its queue is always empty and
	// its health is not what the honesty widget speaks for (chunk's is, and
	// one widget saying two things would be worse than it saying one).
	let primary = !is_secondary(&stream);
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
				let online = matches!(&status, Status::Online);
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
				// The node is back: what was deleted here leaves for home, and
				// the mirror catches up with everything this device hasn't seen
				if online {
					tokio::spawn(crate::http::drain_deletes(app.clone()));
					tokio::spawn(resync(app.clone()));
					// …and the two questions a reconnect is the moment to ask:
					// is anything waiting in the inbox, and is this still the
					// build the family runs.
					let app = app.clone();
					tokio::spawn(async move {
						crate::notify::conflicts(&app).await;
						crate::notify::update(&app).await;
					});
				}
			},
			Event::Message(m) => on_message(&app, &shell, &stream, m),
			Event::Acked {
				op,
				resource,
				outcome,
				id,
				conflict_id,
			} => {
				debug!("Op {op} landed: {outcome:?} on {id:?} (copy {conflict_id:?}).");
				// Our own write came back as a copy. The ping for it is
				// addressed to us too, but this is the one that can't be
				// missed — and the inbox is where it now lives.
				if outcome == Outcome::Conflict {
					// The copy is where our words went, so the note itself still
					// holds the owner's. Roll the base back to those or the next
					// save is stale again, and the one after that (`retract`).
					shell.retract(&resource);
					let app = app.clone();
					tokio::spawn(async move { crate::notify::conflicts(&app).await });
				}
				emit(
					&app,
					EV_ACKED,
					serde_json::json!({
						"op": op,
						"resource": resource,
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
				// Refused is the other way a prediction fails: the words never
				// landed, so what we laid over the cache is not what the owner
				// holds and nothing later may be based on it.
				shell.retract(&resource);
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
				let drained = count == 0;
				shell.set_queue(count, resources);
				emit(&app, EV_PENDING, shell.pending());
				// The journal just emptied — queued deletes may go now (they
				// wait for it, so a queued create can't be deleted first)
				if drained {
					tokio::spawn(crate::http::drain_deletes(app.clone()));
				}
			},
			// A fresh session arrived by pocket (D7). The core is already
			// using it; this end makes it survive a restart.
			Event::Token(token) => {
				info!("A fresh session arrived by pocket; keeping it.");
				shell.token().set(&token).ok();
				// The secondary wires dial with the token they were spawned with,
				// and a read-only wire never hears about a mint — hand it over, or
				// their reads keep failing auth until the next restart. Not the
				// primary's: its own wire holds the fresh one and is already
				// reconnecting.
				for stream in SECONDARY_STREAMS {
					if let Some(wire) = shell.handle_for(stream) {
						wire.set_token(Some(token.clone()));
					}
				}
			},
		}
	}
	debug!("Core generation {generation} on {stream} stopped talking.");
}

/// A broadcast, or a reply nobody was holding: cache it and hand it to the
/// webview as text (see `bridge.js` on why text and not binary).
fn on_message<R: Runtime>(
	app: &AppHandle<R>,
	shell: &Shell,
	stream: &str,
	m: SocketMessage,
) {
	// Each stream feeds its own cache — resource names are per service
	// (`user`, `views/…` exist on all of them), which is why the secondary
	// streams have their own namespaces instead of being left uncached: one
	// map would hand the editor somebody's photo stats as a note, and
	// poison the `base` its next write travels with.
	if let Some(value) = &m.value
		&& !m.resource.is_empty()
	{
		if is_secondary(stream) {
			shell.cache_set_from_node_for(stream, &m.resource, value);
		} else if let Some(resource) = m.resource.strip_suffix("/diff") {
			// A diff is only meaningful to whoever holds the old value —
			// the webview does, we don't, and re-implementing chunk's
			// diff here would be a second source of truth. Re-read the
			// value instead: the cache stays honest, and so does the
			// `base` our next write is made against.
			refresh(app, resource.to_owned());
		} else {
			shell.cache_set_from_node(&m.resource, value);
		}
	} else if !is_secondary(stream) && !m.resource.is_empty() {
		// A ping with no value: "something of yours changed", already
		// scoped at the emitter to the people it concerns. It is the only
		// event the whole notification feature runs on — see
		// [`crate::notify::ping`] and docs/notifications.md.
		crate::notify::ping(app, &m.resource);
	}
	emit_socket(app, stream, &proto::to_text(&m));
}

/// One socket message to the webview, named with the stream it belongs to.
///
/// A JSON *string* inside, not an object: `SocketDB.on_message` parses
/// text, and the core has already un-brotli'd it (see `bridge.js`). The
/// stream beside it is what lets two `SocketDB`s share one IPC channel
/// without answering each other's requests.
pub fn emit_socket<R: Runtime>(app: &AppHandle<R>, stream: &str, text: &str) {
	emit(
		app,
		EV_SOCKET,
		serde_json::json!({"stream": stream, "text": text}),
	);
}

/// Asks the node for a resource's current value, purely to keep the cache
/// (and so the next write's `base`) truthful. Nothing is emitted: the
/// webview already knows, it applied the diff itself.
fn refresh<R: Runtime>(app: &AppHandle<R>, resource: String) {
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

pub fn emit<S: Serialize + Clone, R: Runtime>(
	app: &AppHandle<R>,
	event: &str,
	payload: S,
) {
	if let Err(err) = app.emit(event, payload) {
		warn!("Couldn't emit {event}: {err}");
	}
}

/// Persists the cache on a timer, so a kill -9 costs a round trip and never
/// a value. (The journal fsyncs on every append; this doesn't need to.)
pub async fn flush_loop<R: Runtime>(app: AppHandle<R>) {
	loop {
		tokio::time::sleep(Duration::from_secs(10)).await;
		app.state::<std::sync::Arc<Shell>>().cache_flush();
	}
}

/// Where the mirror keeps its index: the note ids held at last sync, so a
/// cold start knows what it's serving. The leading slash keeps the key out
/// of the socket resources' namespace, like [`crate::http::WHOAMI`].
const IDS: &str = "/talebox/ids";

/// One row of `views/notes` — only what staleness needs (dacru's shape).
#[derive(Deserialize)]
struct NoteRow {
	id: String,
	#[serde(default)]
	modified: Option<u64>,
}

/// The mirror walk (docs/offline.md): the node's list, the dead dropped,
/// the stale refreshed — so offline reads stop depending on what this
/// device happened to touch. dacru's `Syncer::resync`, ported. Runs on
/// every `Online`, one at a time.
pub async fn resync<R: Runtime>(app: AppHandle<R>) {
	let shell = app.state::<Arc<Shell>>().inner().clone();
	if shell.resyncing.swap(true, Ordering::SeqCst) {
		return;
	}
	// A device that has never walked holds nothing, so *everything* it
	// finds is new — which isn't news, it's a first sync. The baseline walk
	// marks told and says nothing (docs/notifications.md, "Honest residue").
	let baseline = shell.cached(IDS).is_none();
	let fresh = resync_walk(&shell).await;
	shell.resyncing.store(false, Ordering::SeqCst);
	crate::notify::shared(&app, fresh, baseline);
}

/// [`resync`] for a wake: the same walk, and the two things the caller
/// needs to know about it — what arrived, and whether this device had ever
/// walked before. A first walk holds nothing, so everything it finds is
/// "new", which is a first sync and not news.
///
/// A walk already in flight answers as a baseline: somebody else is
/// already speaking for what it finds.
pub(crate) async fn walk_alone(shell: &Arc<Shell>) -> (Vec<crate::notify::Item>, bool) {
	if shell.resyncing.swap(true, Ordering::SeqCst) {
		return (Vec::new(), true);
	}
	let baseline = shell.cached(IDS).is_none();
	let fresh = resync_walk(shell).await;
	shell.resyncing.store(false, Ordering::SeqCst);
	(fresh, baseline)
}

/// Returns the walk's diff: the notes this device had never held and did
/// not write, which is the whole of "shared with you". Nothing is composed
/// here — the walk knows what arrived, [`crate::notify`] knows what to say.
async fn resync_walk(shell: &Arc<Shell>) -> Vec<crate::notify::Item> {
	let mut arrived = Vec::new();
	let Some(handle) = shell.handle() else {
		return arrived;
	};
	let list = match handle.request("views/notes", None).await {
		Ok(Some(v)) => v,
		Ok(None) => return arrived,
		Err(reason) => {
			debug!("No mirror walk: {reason}");
			return arrived;
		},
	};
	shell.cache_set_from_node("views/notes", &list);
	let Ok(rows) = serde_json::from_str::<Vec<NoteRow>>(&list) else {
		warn!("views/notes answered something that isn't a list of notes");
		return arrived;
	};

	let pending: Vec<String> = shell.live.lock().unwrap().resources.clone();
	let is_pending = |resource: &str| pending.iter().any(|r| r == resource);
	let deleted = shell.deleted_ids();
	let alive: HashSet<&str> = rows.iter().map(|r| r.id.as_str()).collect();

	// The dead: ids we hold that the node no longer lists — unless the
	// journal is still carrying them (a create on its way out is a birth,
	// not a death).
	let known: Vec<String> = shell
		.cached(IDS)
		.and_then(|v| serde_json::from_str(&v).ok())
		.unwrap_or_default();
	for id in &known {
		if !alive.contains(id.as_str()) && !is_pending(&format!("chunks/{id}/value")) {
			shell.cache_remove(&format!("chunks/{id}"));
			shell.cache_remove(&format!("chunks/{id}/value"));
		}
	}
	// …and the other side of the same list: what we had never held. The
	// walk is the only place that knows, because it is the one that reads
	// the ids the mirror held a moment ago.
	let held: HashSet<&str> = known.iter().map(String::as_str).collect();
	let me = crate::notify::me(shell);

	for row in &rows {
		// A note we're deleting isn't worth re-mirroring
		if deleted.contains(&row.id) {
			continue;
		}
		// Fresh: the held view already says what the list says
		let fresh = shell
			.cached(&format!("chunks/{}", row.id))
			.and_then(|v| serde_json::from_str::<serde_json::Value>(&v).ok())
			.and_then(|v| v.get("modified").and_then(|m| m.as_u64()))
			.zip(row.modified)
			.is_some_and(|(have, want)| have == want);
		if fresh {
			continue;
		}
		let view = format!("chunks/{}", row.id);
		if let Ok(Some(v)) = handle.request(&view, None).await {
			shell.cache_set_from_node(&view, &v);
			// A note nobody here has ever held, and not one of ours on its
			// way out: somebody shared it. `chunks/<id>` is where the owner
			// and the title live — the notes list carries neither.
			if !held.contains(row.id.as_str())
				&& !is_pending(&format!("chunks/{}/value", row.id))
				&& let Some(item) = crate::notify::shared_from(&row.id, &v, me.as_deref())
			{
				arrived.push(item);
			}
		}
		// …but never over a pending write: what the member typed offline
		// stays what they see, and the node's version lands after the drain
		let value = format!("chunks/{}/value", row.id);
		if !is_pending(&value)
			&& let Ok(Some(v)) = handle.request(&value, None).await
		{
			shell.cache_set_from_node(&value, &v);
		}
	}

	let mut ids: Vec<&str> = alive.into_iter().collect();
	ids.sort_unstable();
	shell.cache_set(IDS, &serde_json::to_string(&ids).unwrap_or_default());
	shell.cache_flush();
	info!("Mirror: holding {} notes for offline.", ids.len());
	arrived
}

/// A view row's id, wherever the row shape keeps it.
fn row_id(row: &serde_json::Value) -> Option<&str> { row.get("id")?.as_str() }

/// The node's list preview, re-made here: ten lines or 200 chars,
/// whichever ends first (`ChunkView::value_short`).
pub fn value_short(value: &str) -> String {
	let mut line = 0;
	let mut chars = 0;
	value
		.chars()
		.take_while(|c| {
			if line >= 10 || chars >= 200 {
				return false;
			}
			if *c == '\n' {
				line += 1;
			}
			chars += 1;
			true
		})
		.collect()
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
/// What this device has already said about this node's notes — the two
/// informational rows' told-set ([`crate::notify::Told`]). Per node, like
/// everything else under `nodes/`.
fn notices_path(data: &Path, node: Option<&str>) -> PathBuf {
	node_dir(data, node).join("notices.json")
}
/// A secondary connection needs a journal to be handed; it never gets a
/// write (`media.journal`, `tavla.journal`)
fn secondary_journal_path(data: &Path, node: Option<&str>, stream: &str) -> PathBuf {
	node_dir(data, node).join(format!("{}.journal", service_of(stream)))
}
/// A secondary stream's last-known answers — its own namespace, beside
/// chunk's (`media_cache.json`, `tavla_cache.json`)
fn secondary_cache_path(data: &Path, node: Option<&str>, stream: &str) -> PathBuf {
	node_dir(data, node).join(format!("{}_cache.json", service_of(stream)))
}
/// One cache per secondary stream. All or nothing: a node whose caches
/// can't open is a node we don't switch to.
fn open_caches(
	data: &Path,
	node: Option<&str>,
) -> Result<HashMap<String, Cache>, String> {
	SECONDARY_STREAMS
		.iter()
		.map(|stream| {
			Cache::open(secondary_cache_path(data, node, stream))
				.map(|cache| (stream.to_string(), cache))
				.map_err(|err| err.to_string())
		})
		.collect()
}
/// Viewed media bytes, for offline viewing
fn blobs_dir(data: &Path, node: Option<&str>) -> PathBuf {
	node_dir(data, node).join("media_blobs")
}
/// Notes deleted offline, waiting for the node
fn deletes_path(data: &Path, node: Option<&str>) -> PathBuf {
	node_dir(data, node).join("deletes.json")
}

fn read_deletes(data: &Path, node: Option<&str>) -> Vec<String> {
	std::fs::read_to_string(deletes_path(data, node))
		.ok()
		.and_then(|v| serde_json::from_str(&v).ok())
		.unwrap_or_default()
}

/// Persists the delete queue; an empty queue leaves no file behind.
fn write_deletes(data: &Path, node: Option<&str>, ids: &[String]) {
	let path = deletes_path(data, node);
	if ids.is_empty() {
		std::fs::remove_file(&path).ok();
		return;
	}
	if let Some(dir) = path.parent() {
		std::fs::create_dir_all(dir).ok();
	}
	if let Err(err) = std::fs::write(&path, serde_json::to_string(ids).unwrap_or_default())
	{
		warn!("Couldn't keep the delete queue: {err}");
	}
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
		assert_eq!(live.kind(true, live.count), PendingKind::Ok);
		live.count = 2;
		assert_eq!(live.kind(true, live.count), PendingKind::Syncing);
		// A queued delete is pending like anything else: it syncs too
		assert_eq!(live.kind(true, live.count + 1), PendingKind::Syncing);
		// No token: never "syncing", because nothing is going to drain
		assert_eq!(live.kind(false, live.count), PendingKind::SignedOut);
		live.status = Status::Connecting;
		assert_eq!(live.kind(true, live.count), PendingKind::Offline);
		live.status = Status::Offline("Connection lost".into());
		assert_eq!(live.kind(true, live.count), PendingKind::Offline);
		live.status = Status::SignedOut;
		assert_eq!(live.kind(true, live.count), PendingKind::SignedOut);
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
	fn secondary_streams_keep_their_own_files() {
		// media's names are the ones it always had; tavla's sit beside them.
		let data = Path::new("/d");
		assert!(is_secondary(MEDIA_STREAM) && is_secondary(TAVLA_STREAM));
		assert!(!is_secondary(STREAM));
		assert!(
			secondary_cache_path(data, Some("n"), MEDIA_STREAM).ends_with("media_cache.json")
		);
		assert!(
			secondary_cache_path(data, Some("n"), TAVLA_STREAM).ends_with("tavla_cache.json")
		);
		assert!(
			secondary_journal_path(data, Some("n"), MEDIA_STREAM).ends_with("media.journal")
		);
		assert!(
			secondary_journal_path(data, Some("n"), TAVLA_STREAM).ends_with("tavla.journal")
		);
		assert_eq!(service_of("/tavla/stream"), "tavla");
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

	fn shell(name: &str) -> Shell {
		let dir =
			std::env::temp_dir().join(format!("talebox_app_{name}_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		std::fs::create_dir_all(&dir).unwrap();
		Shell::open(dir)
	}

	/// **One failed write must not cost more than one copy.** A queued write
	/// is laid over the cache so the next one can be based on it without
	/// waiting — right nearly always, and when it isn't, every save after it
	/// is stale by construction: a conflict copy each, for as long as
	/// somebody keeps typing. A real box made fourteen that way.
	#[test]
	fn a_write_the_owner_didnt_take_gives_the_base_back() {
		let shell = shell("retract");
		let note = "chunks/niloj_muruz/value";
		let theirs = "# THINGS TO DO\n\n- contact paper\n";
		shell.cache_set_from_node(note, &serde_json::to_string(theirs).unwrap());
		assert_eq!(shell.base_for(note), Some(fnv1a(theirs).to_string()));

		// Typed, queued, laid over the cache — the prediction
		shell.cache_set(note, "# Things to\n\n- contact paper\n");
		assert_ne!(
			shell.base_for(note),
			Some(fnv1a(theirs).to_string()),
			"a queued write is what the next one stands on"
		);

		// …which the owner didn't take. The words live in a copy now, and
		// the note still holds theirs.
		assert!(shell.retract(note));
		assert_eq!(
			shell.base_for(note),
			Some(fnv1a(theirs).to_string()),
			"the next save is based on what the owner actually holds"
		);
	}

	/// From memory, never from the wire: the ack that says a write failed
	/// may well be the last thing to arrive before the line goes, and a
	/// rollback that needed the node would leave the base poisoned exactly
	/// when it matters.
	#[test]
	fn a_retraction_needs_no_node_and_a_create_has_nothing_to_give_back() {
		let shell = shell("retract_offline");
		let fresh = "chunks/kajad_dokot/value";
		// Nothing of this one was ever read here — it is a create, and
		// creates are re-minted, not re-based
		shell.cache_set(fresh, "# Fresh\n\ntyped offline");
		assert!(!shell.retract(fresh));
		assert_eq!(
			shell.cached(fresh).as_deref(),
			Some("# Fresh\n\ntyped offline"),
			"and what was typed is still on the screen"
		);
	}

	/// Only the owner's word is ever confirmed. A run of saves lays guess
	/// over guess, and rolling back to one of those would be rolling back
	/// to another version the owner never held — the same bug one step
	/// along. What the member typed is not lost by this: on a conflict it
	/// is in the copy, and the editor still holds it, so the next save
	/// puts it on the note the base now names.
	#[test]
	fn a_node_value_is_confirmed_but_our_own_is_not() {
		let shell = shell("retract_confirmed");
		let note = "chunks/niloj_muruz/value";
		shell.cache_set_from_node(note, &serde_json::to_string("one").unwrap());
		shell.cache_set(note, "two");
		shell.cache_set(note, "three");
		assert!(shell.retract(note));
		assert_eq!(
			shell.cached(note).as_deref(),
			Some("one"),
			"the owner's last word, not the last thing we guessed"
		);
	}

	#[test]
	fn a_queued_create_rides_on_top_of_the_notes_list() {
		let shell = shell("create_overlay");
		// What the node last said, and what the member typed offline (the
		// cache is written at queue time, so the value is already here)
		shell.cache_set(
			"views/notes",
			r#"[{"id":"babab_dabab","modified":5,"value":"old"}]"#,
		);
		shell.cache_set("chunks/kajad_dokot/value", "# Fresh\n\ntyped offline");
		shell.set_queue(1, vec!["chunks/kajad_dokot/value".into()]);

		let rows: Vec<serde_json::Value> =
			serde_json::from_str(&shell.cached("views/notes").unwrap()).unwrap();
		assert_eq!(rows.len(), 2);
		// Prepended, the way the node sorts: newest first
		assert_eq!(rows[0]["id"], "kajad_dokot");
		assert_eq!(rows[0]["value"], "# Fresh\n\ntyped offline");
		assert_eq!(rows[1]["id"], "babab_dabab");

		// A pending *edit* of a listed note is not a second row
		shell.cache_set("chunks/babab_dabab/value", "edited offline");
		shell.set_queue(2, vec![
			"chunks/kajad_dokot/value".into(),
			"chunks/babab_dabab/value".into(),
		]);
		let rows: Vec<serde_json::Value> =
			serde_json::from_str(&shell.cached("views/notes").unwrap()).unwrap();
		assert_eq!(rows.len(), 2);

		// No cached list at all: a queued create still makes a list of one,
		// because the note exists the moment it's queued
		shell.cache_remove("views/notes");
		let rows: Vec<serde_json::Value> =
			serde_json::from_str(&shell.cached("views/notes").unwrap()).unwrap();
		assert_eq!(rows.len(), 2, "both queued values synthesize rows");
	}

	#[test]
	fn a_deleted_note_is_gone_here_before_its_gone_at_home() {
		let shell = shell("delete_queue");
		shell.cache_set(
			"views/notes",
			r#"[{"id":"babab_dabab","modified":5},{"id":"kajad_dokot","modified":9}]"#,
		);
		shell.cache_set("chunks/babab_dabab", r#"{"id":"babab_dabab","modified":5}"#);
		shell.cache_set("chunks/babab_dabab/value", "# Old\n");

		shell.queue_deletes(&["babab_dabab".to_owned()]);
		// …twice is once: the queue holds ids, not requests
		shell.queue_deletes(&["babab_dabab".to_owned()]);
		assert_eq!(shell.deletes(), vec!["babab_dabab".to_owned()]);

		// Gone from the mirror at once: the list, the view, the value
		let rows: Vec<serde_json::Value> =
			serde_json::from_str(&shell.cached("views/notes").unwrap()).unwrap();
		assert_eq!(rows.len(), 1);
		assert_eq!(rows[0]["id"], "kajad_dokot");
		assert_eq!(shell.cached("chunks/babab_dabab/value"), None);

		// …and counted like any other pending write, under the note's name
		let pending = shell.pending();
		assert_eq!(pending.count, 1);
		assert!(pending.resources.contains(&"chunks/babab_dabab".to_owned()));

		// The queue survives a restart: deletes.json is beside the journal
		let reopened = Shell::open(shell.data.clone());
		assert_eq!(reopened.deletes(), vec!["babab_dabab".to_owned()]);

		// The node answered: the id leaves the queue, and the file with it
		shell.confirm_deletes(&["babab_dabab".to_owned()]);
		assert!(shell.deletes().is_empty());
		assert!(!deletes_path(&shell.data, shell.node().as_deref()).exists());
	}

	#[test]
	fn search_walks_the_mirror_newest_first() {
		let shell = shell("search");
		shell.cache_set(
			"chunks/babab_dabab",
			r#"{"id":"babab_dabab","modified":10}"#,
		);
		shell.cache_set("chunks/babab_dabab/value", "Grocery list\nmilk, eggs");
		shell.cache_set(
			"chunks/kajad_dokot",
			r#"{"id":"kajad_dokot","modified":20}"#,
		);
		shell.cache_set("chunks/kajad_dokot/value", "MILK delivery friday");
		shell.cache_set("chunks/lusab_babad/value", "nothing here");

		// Case-insensitive, newest first
		let rows = shell.search_cached(" milk ");
		assert_eq!(rows.len(), 2);
		assert_eq!(rows[0]["id"], "kajad_dokot");
		assert_eq!(rows[1]["id"], "babab_dabab");

		// An empty term answers nothing rather than everything
		assert!(shell.search_cached("  ").is_empty());
		assert!(shell.search_cached("zebra").is_empty());

		// A note deleted offline is not a search result
		shell.queue_deletes(&["kajad_dokot".to_owned()]);
		let rows = shell.search_cached("milk");
		assert_eq!(rows.len(), 1);
		assert_eq!(rows[0]["id"], "babab_dabab");
	}

	#[test]
	fn a_preview_is_ten_lines_or_200_chars() {
		// Chunk's own preview shape (`ChunkView::value_short`), re-made here
		assert_eq!(value_short("x\n".repeat(12).as_str()), "x\n".repeat(10));
		assert_eq!(value_short(&"a".repeat(300)).chars().count(), 200);
		assert_eq!(value_short("short"), "short");
	}
}
