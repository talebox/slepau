//! The shell's half of the client core: what the webview is allowed to ask
//! for, and what it hears back.
//!
//! Everything network-shaped lives here or in [`crate::http`]; the webview
//! only renders. Writes go to the journal first, always — this file never
//! sends one straight to the node.
//!
//! The file splits by seam:
//!
//! - [`family`] — the key, the store, the boot ladder and the active cell
//!   every connection is built over (`docs/family_client.md`, F5).
//! - [`paths`] — where a family's leaves live, all spelling the store owns.
//! - [`discover`] — the boxes in this house, for an install that knows no
//!   family and so has no address to pair against (`docs/vidni.md` §7.9).
//! - this file — the shell itself: the caches and views the screen reads,
//!   the core's lifecycle, and the pump that forwards events.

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
	MutexRecover,
	cache::Cache,
	conn::{self, Event, Handle, Status, Uploads},
	family::{FamilyCell, store::Store},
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

pub mod discover;
mod family;
mod paths;
mod tavla_mirror;
pub mod vidni;

pub use discover::Nearby;
pub(crate) use family::link_verdict;
pub use family::{FamilyEntry, FamilyInfo, LinkVerdict};
use tavla_mirror::TavlaMirror;

/// chunk's socket path on the node, and its brotli-binary replies. This
/// is the core's own stream: the journal drains over it, and it is the
/// one the honesty widget speaks for.
/// `TALEBOX_STREAM`/`TALEBOX_BROTLI` exist so a dev loop can point
/// somewhere else without a rebuild.
pub const STREAM: &str = "/chunk/stream";

/// kurji's stream, carried as well.
///
/// A page holds more than one `SocketDB`: chunk's editor pulls kurji's
/// store in through `MediaPicker.svelte`. The two used to be told apart
/// by refusing the second, because every core message reached every
/// bridge socket and two `SocketDB`s numbering their ids from 1 would
/// answer each other's requests. They are told apart by **stream** now —
/// each message names the connection it belongs to, both ways — so the
/// refusal is gone and kurji reads work in the app.
///
/// It is a *secondary* connection ([`Config::primary`]): it carries reads
/// and nothing else. kurji's writes are uploads, and those are POSTs that
/// go through the journal (see [`crate::http::ShellUploader`]).
pub const KURJI_STREAM: &str = "/kurji/stream";

/// tavla's stream, carried the same way: the views every device of a
/// member shares (the sidebar, a transcript, what's answering) and the
/// pings that refresh them. Read-only like kurji's — tavla's writes are
/// HTTP doors through the bridge's `fetch`, and its tokens ride SSE
/// through the front door — so it is a secondary connection too.
pub const TAVLA_STREAM: &str = "/tavla/stream";

/// The read-only connections carried beside the core's own. Each has its
/// own handle, its own journal (opened, never written) and its own cache
/// namespace: resource names are per service (`user` exists on all three),
/// so one map would answer each with another's values.
pub const SECONDARY_STREAMS: [&str; 2] = [KURJI_STREAM, TAVLA_STREAM];

/// Is `stream` one of the carried read-only connections?
pub fn is_secondary(stream: &str) -> bool { SECONDARY_STREAMS.contains(&stream) }

/// The carried streams a **cold wake** brings up, and only those.
///
/// A doorbell with no window looks at exactly one read-only view — tavla's
/// sidebar, for a room that turned unread (`crate::notify::chat_items`) — so
/// that is the one secondary wire `Shell::start_alone` dials. kurji's is not
/// here: nothing a wake says is read from it, and a wire nobody reads is a
/// wire not dialed. A subset of [`SECONDARY_STREAMS`], carried the same way
/// (`Shell::carry`).
pub const ALONE_STREAMS: [&str; 1] = [TAVLA_STREAM];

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
pub fn attach(shell: &Arc<Shell>) { *LIVE.mlock() = Some(Arc::downgrade(shell)); }

/// The running shell, or nothing at all — which is a cold process, and
/// means the caller may open one of its own.
pub fn live() -> Option<Arc<Shell>> {
	LIVE.mlock().as_ref().and_then(std::sync::Weak::upgrade)
}

/// The service a stream belongs to (`/kurji/stream` → `kurji`), which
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
/// `SocketDB` that asked for it (see [`KURJI_STREAM`]).
pub const EV_SOCKET: &str = "talebox://socket";
/// Connection state, for anything that wants it before the widget does
pub const EV_STATUS: &str = "talebox://status";
/// The page is back. The shell froze the webview and has resumed it
/// (Android's onResume, `lib.rs`); a socket the core *carries* never sees its
/// own wire die, so this edge is how the page hears that a ping may have been
/// dropped while it was frozen and its open reads should be asked again
/// (`SocketDB.wake`, `web/common/stores/socket.ts`).
pub const EV_RESUMED: &str = "talebox://resumed";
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

/// **One reply a bubble typed and this device has not landed yet.** The text
/// is a person's own message and the room is the one its bubble named; the
/// `client_id` is the id this device mints for it, and the box dedupes on it
/// (`slepau/tavla/src/ends.rs::post_message`, `crate::once`) — so a retry that
/// follows a lost reply saves nothing twice.
///
/// It is the device's own act, local-only: one outbox per family, drained over
/// HTTP exactly as the delete queue is (`crate::http::drain_outbox`). Nothing
/// here is server-side state about a device or its shades.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Outgoing {
	pub room: String,
	pub text: String,
	pub client_id: String,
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
	/// The app data dir (`tauri::Manager::path().app_data_dir()`) — the
	/// device's, and the root of the family store.
	data: PathBuf,
	/// The family layout: the index, one directory per family, and the
	/// device key above them (`client::family::store`).
	store: Store,
	/// This device's name, shared by every journal it writes and enrolled
	/// at every box it logs into. Never behind the `Mutex` the family is:
	/// it does not change, ever, for as long as the data dir survives.
	device: Arc<DeviceKey>,
	/// The member's word about this device's pose — `auto`/`screen`/`hand`,
	/// read once from `device.json` beside `device.key` and written back when
	/// the account page's row is tapped (`docs/vidni.md` §1). The *answer* is
	/// never stored: [`vidni::resolve`] answers again each boot, from this word
	/// and the hardware Kotlin read.
	word: Mutex<vidni::Word>,
	/// The active family: the record in force, its boxes and `last_good`,
	/// shared with every `Config` built from it.
	family: Mutex<Option<Arc<FamilyCell>>>,
	/// A key we hold but couldn't boot yet — the cache is gone or torn and
	/// no road answered. The screen shows the sentence, never a URL prompt
	/// (`docs/family_client.md`, "Boot, key first").
	pending: Mutex<Option<[u8; 32]>>,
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
	/// **Replies a bubble typed, waiting for the node** ([`Outgoing`]). A phone
	/// that answers a bubble may have no wire, so the words are kept here —
	/// the device's own act, beside the delete queue and per family
	/// (docs/notifications.md, "Reply").
	outbox: Mutex<Vec<Outgoing>>,
	/// Viewed media bytes, for offline viewing (docs/offline.md, "Media")
	blobs: Mutex<BlobCache>,
	/// tavla's conversation state here: what this device holds of each of the
	/// family's conversations, so a page can be answered from here when the
	/// box can't be asked. Per family, beside [`Self::caches`], and opened,
	/// swapped and flushed where the caches are.
	tavla: Mutex<TavlaMirror>,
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
	/// that, once a family is booted.
	///
	/// Key first, and offline: the family this install last chose is booted
	/// from its cached record (or the record file a lane handed over); a
	/// runtime [`family::Env`] may point somewhere else for this run; a
	/// per-family build's baked key is the last word. Nothing here dials —
	/// the first session's repair road is where a stale record heals.
	pub fn open(data: PathBuf) -> Self { Self::open_with(data, family::Env::read()) }

	/// [`Shell::open`] with the lane's road injected, so a test can open a
	/// data dir without the process's own environment.
	pub(crate) fn open_with(data: PathBuf, env: family::Env) -> Self {
		let store = match Store::open(&data) {
			Ok(store) => store,
			Err(err) => panic!("a family store under {}: {err}", data.display()),
		};
		// The key, in the order a fresh install knows it: a lane's
		// `TALEBOX_ROOT`, the family this install last chose, a per-family
		// build's baked key.
		let root = env
			.root
			.or_else(|| store.active().map(|entry| entry.root))
			.or_else(family::embedded_root);
		let booted = root.and_then(|root| {
			match family::open_family(&store, root, env.record.as_deref()) {
				Ok(cell) => Some((root, cell)),
				Err(err) => {
					info!(
						"Family {} isn't booted from what's here yet: {err}",
						family::hex(&root)
					);
					None
				},
			}
		});
		// A key with no record is still this shell's family — the screen
		// needs its name, and a later boot (or `family_set`) can heal it.
		let pending = match &booted {
			Some((root, _)) => {
				if store.active().map(|entry| entry.root) != Some(*root) {
					store.switch(root).ok();
				}
				None
			},
			None => root,
		};
		let active = booted.as_ref().map(|(root, _)| *root).or(pending);
		let family = booted.map(|(_, cell)| cell);
		let cache = Cache::open(paths::cache_path(&store, active.as_ref()))
			.unwrap_or_else(|err| panic!("a writable cache under {}: {err}", data.display()));
		let caches = paths::open_caches(&store, active.as_ref())
			.unwrap_or_else(|err| panic!("a writable cache under {}: {err}", data.display()));
		let tavla = TavlaMirror::open(paths::tavla_mirror_path(&store, active.as_ref()))
			.unwrap_or_else(|err| panic!("a tavla mirror under {}: {err}", data.display()));
		let signed_in = active.is_some()
			&& FileToken::new(paths::token_path(&store, active.as_ref()))
				.get()
				.is_some();
		// A key we can't keep on disk still signs everything this run
		// queues; it just enrols again next time. Losing it costs a
		// re-enrolment, never a note — so it is not worth refusing to start
		// over, the way an unwritable cache is.
		let device = Arc::new(DeviceKey::open(store.device_key_path()).unwrap_or_else(
			|err| {
				warn!("Couldn't keep this device's key ({err}); minting one for now.");
				DeviceKey::mint()
			},
		));
		info!("This device is {}.", device.id());
		if let Some(root) = active {
			info!("Family {}.", family::hex(&root));
		}
		let deletes = paths::read_deletes(&store, active.as_ref());
		let outbox = paths::read_outbox(&store, active.as_ref());
		let blobs = BlobCache::new(paths::blobs_dir(&store, active.as_ref()));
		// The pose's word, beside the one device-wide leaf. Read before a family
		// can exist, which is what lets a television open as a screen.
		let word = vidni::read_word(&data);
		Self {
			data,
			store,
			device,
			word: Mutex::new(word),
			family: Mutex::new(family),
			pending: Mutex::new(pending),
			cache: Mutex::new(cache),
			caches: Mutex::new(caches),
			confirmed: Mutex::new(HashMap::new()),
			deletes: Mutex::new(deletes),
			outbox: Mutex::new(outbox),
			blobs: Mutex::new(blobs),
			tavla: Mutex::new(tavla),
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
				// box carries `Set-Cookie` on the redirect response itself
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

	/// A test's open: no ambient lane, no process environment. `pub(crate)`
	/// because the app's other test modules open a shell too.
	#[cfg(test)]
	pub(crate) fn open_bare(data: PathBuf) -> Self {
		Self::open_with(data, family::Env::none())
	}

	/// A test's core: the [`Handle`] a started one would have left in
	/// [`Self::core`], so a cell can pin what a command does with the core's
	/// own answer without a family to boot. The handle comes from
	/// `client::conn::spawn_with`, whose task journals whether or not a box
	/// answers (`commands`' own tests, `a_write_door_says_ok_only_once_the_
	/// journal_has_it`).
	#[cfg(test)]
	pub(crate) fn attach_core(&self, handle: Handle) { *self.core.mlock() = Some(handle); }

	/// A test's secondary wire: the handle [`Self::handle_for`] and
	/// [`Self::cached_for`] answer from, without a family to boot — the
	/// cold look's side of `start_alone` (`core::ALONE_STREAMS`), reachable
	/// in a cell.
	#[cfg(test)]
	pub(crate) fn attach_secondary(&self, stream: &str, handle: Handle) {
		self.secondary.mlock().insert(stream.to_string(), handle);
	}

	/// Where everything this shell keeps lives. Device-wide things sit at
	/// the root of it (the signing key, the wake-up address); a family's
	/// journal, cache and token hang under `families/<hex root>/`.
	pub fn data(&self) -> &Path { &self.data }

	/// What this device has already said about this family's notes, or
	/// nothing at all before a family is set — see [`crate::notify::Told`].
	pub fn notices(&self) -> Option<PathBuf> {
		self
			.active_root()
			.map(|root| paths::notices_path(&self.store, Some(&root)))
	}

	/// This device's identity key — what signs the journals and what
	/// [`crate::http`] enrols at a box when a login mints a token.
	pub fn device(&self) -> &Arc<DeviceKey> { &self.device }

	/// The member's word about this device's pose (`docs/vidni.md` §1).
	pub fn word(&self) -> vidni::Word { *self.word.mlock() }

	/// Keep a new word in memory and on disk. The disk write is the house's
	/// (`write_atomic`), and a refusal is the disk's — the caller says it rather
	/// than promising a setting that will not survive a reboot.
	pub fn set_word(&self, word: vidni::Word) -> Result<(), String> {
		vidni::write_word(&self.data, word)?;
		*self.word.mlock() = word;
		Ok(())
	}

	/// One token, for the one family — so a switch can never hand somebody
	/// else's cookie to somebody else's family.
	pub fn token(&self) -> FileToken {
		FileToken::new(paths::token_path(&self.store, self.active_root().as_ref()))
	}

	/// The core's handle, when there is a family to talk to
	pub fn handle(&self) -> Option<Handle> { self.core.mlock().clone() }

	/// Every wire the core holds — chunk's and the secondary ones. A token
	/// change belongs to all of them: handing it only to the primary leaves
	/// the others dialing unauthenticated forever, and their reads never
	/// answer.
	pub fn handles(&self) -> Vec<Handle> {
		let mut all: Vec<Handle> = self.handle().into_iter().collect();
		all.extend(self.secondary.mlock().values().cloned());
		all
	}

	/// The handle a stream's messages belong on. An unknown stream has
	/// none, and the bridge is told so rather than being answered by the
	/// wrong service.
	pub fn handle_for(&self, stream: &str) -> Option<Handle> {
		if is_secondary(stream) {
			self.secondary.mlock().get(stream).cloned()
		} else {
			self.handle()
		}
	}

	pub fn pending(&self) -> Pending {
		// Queued deletes and replies are pending writes like any other: they
		// count, they name what they touch, and "Syncing" covers their drain too.
		let deletes = self.deletes.mlock().clone();
		let outbox = self.outbox.mlock().clone();
		let live = self.live.mlock();
		let count = live.count + deletes.len() + outbox.len();
		let mut resources = live.resources.clone();
		resources.extend(deletes.iter().map(|id| format!("chunks/{id}")));
		resources.extend(
			outbox
				.iter()
				.map(|out| format!("conversations/{}/messages", out.room)),
		);
		Pending {
			count,
			resources,
			state: live.kind(self.token().get().is_some(), count),
			synced_at: live.synced_at,
		}
	}

	/// What the *journal* still holds — the delete drain waits on this, so a
	/// queued create can't be deleted before it lands.
	pub fn journal_count(&self) -> usize { self.live.mlock().count }

	/// Canonical-as-of-last-sync with our own queued writes on top: the
	/// cache is written at queue time, so what the user typed offline is
	/// what the app shows them when it reopens.
	///
	/// The list views get this device's own story laid over them — queued
	/// creates prepended to the notes list, queued deletes filtered out of
	/// every view — because the node's lists can't know either yet
	/// (docs/offline.md).
	///
	/// **A note's view gets its queued patch laid over it**, for the same
	/// reason: the editor reads `chunks/<id>` and the queue holds
	/// `chunks/<id>/patch`, so answering with the node's pre-edit fields would
	/// open the editor on stale words — and a save from there coalesces onto
	/// the same patch and replaces the queued edit (docs/offline.md, "A queued
	/// patch is what the editor reopens on").
	///
	/// **A list's rows get it too.** A card is a row of `views/notes` or a
	/// well's child, and the node's row is the pre-edit words: the socket is
	/// what repaints it, so with no box a cold start would keep showing them
	/// long after the person had typed new ones. The web's own echo covers the
	/// session that typed it (`web/apps/chunk/owed.js`); the journal is what
	/// covers the next cold start, so it is folded here (`docs/offline.md`,
	/// "A card is the words this device typed").
	pub fn cached(&self, resource: &str) -> Option<String> {
		if resource == "views/notes" {
			return self.cached_notes();
		}
		let raw = self.cache.mlock().get(resource).map(str::to_owned);
		if resource.starts_with("views/") {
			return raw.map(|v| self.without_deleted(&v));
		}
		match (view_id(resource), raw) {
			(Some(id), Some(view)) => Some(self.with_queued_patch(id, &view)),
			(_, raw) => raw,
		}
	}

	/// A note's view with the patch the journal still holds for it folded over
	/// the fields — title, body, parents, access. Everything else stays the
	/// node's word, **`value_hash` most of all**: that names the version of
	/// record a save is measured against, and the patch has not landed (see
	/// [`fold_patch`]).
	fn with_queued_patch(&self, id: &str, view: &str) -> String {
		match self.queued_patch(id).and_then(|p| fold_patch(view, &p)) {
			Some(folded) => folded,
			None => view.to_owned(),
		}
	}

	/// The queued patch the journal still holds for `id`, if any. A resource the
	/// queue has drained is nobody's: the node's answer is the truth again.
	fn queued_patch(&self, id: &str) -> Option<String> {
		let resource = format!("chunks/{id}/patch");
		if !self.live.mlock().resources.contains(&resource) {
			return None;
		}
		self.cache.mlock().get(&resource).map(str::to_owned)
	}

	/// Fold the queued patch over one **row** of a view — a card's words, one
	/// level up from the note's own read. A field the patch doesn't name is the
	/// row's, and everything a patch never touches — `value_hash`, the counts,
	/// the unread mark, the owner — stays the box's (`docs/offline.md`).
	fn with_queued_row(&self, row: &mut serde_json::Value) {
		let Some(id) = row.get("id").and_then(|v| v.as_str()).map(str::to_owned) else {
			return;
		};
		let Some(patch) = self.queued_patch(&id) else {
			return;
		};
		let Ok(patch) = serde_json::from_str::<serde_json::Value>(&patch) else {
			return;
		};
		fold_patch_into(row, &patch);
	}

	/// [`with_queued_row`] wherever a view keeps a row: a list of them
	/// (`views/notes`, and the same shape other lists answer with), or a well's
	/// `[note, children]` tree where every child is a `[view, children]` pair.
	fn with_queued_rows(&self, view: &mut serde_json::Value) {
		if let Some(items) = view.as_array_mut() {
			for item in items {
				self.with_queued_rows(item);
			}
			return;
		}
		self.with_queued_row(view);
	}

	/// The cached notes list with queued creates on top and queued deletes
	/// gone. A create's row is synthesized from the **fields** the journal
	/// holds — a patch is `{title, body, parents, access}`, and the box assembles the
	/// note, so the fields are all this side ever has (`docs/notes.md`) — and
	/// prepended, the way the node sorts (newest first).
	///
	/// Only a patch makes a row. A whole-value write is somebody's bytes and
	/// this is no place to read a note out of them: the value door is the
	/// mount's and the raw editor's, both of which edit notes the node has
	/// already seen (so their row is the node's own).
	fn cached_notes(&self) -> Option<String> {
		let raw = self.cache.mlock().get("views/notes").map(str::to_owned);
		let mut rows: Vec<serde_json::Value> = raw
			.as_deref()
			.and_then(|v| serde_json::from_str(v).ok())
			.unwrap_or_default();
		let deleted = self.deleted_ids();
		rows.retain(|row| row_id(row).is_none_or(|id| !deleted.contains(id)));
		// A **listed** note this device edited offline is the node's old words in
		// the box's list, and a cold start has opened no editor to fold it: the
		// journal is the only thing that still knows what was typed. A create's
		// row below carries its patch's fields already.
		for row in rows.iter_mut() {
			self.with_queued_row(row);
		}
		let listed: HashSet<String> = rows
			.iter()
			.filter_map(|r| row_id(r).map(str::to_owned))
			.collect();
		let pending = self.live.mlock().resources.clone();
		let mut fresh = Vec::new();
		for resource in pending {
			let Some(id) = resource
				.strip_prefix("chunks/")
				.and_then(|r| r.strip_suffix("/patch"))
			else {
				continue;
			};
			if listed.contains(id) || deleted.contains(id) {
				continue;
			}
			let Some(fields) = self.cached(&resource).and_then(|v| patch_fields(&v)) else {
				continue;
			};
			let preview = value_short(&fields.body);
			fresh.push(serde_json::json!({
				"id": id,
				"modified": now(),
				// `body` is what a card renders and `value` is what the older
				// rows carried; both are the same excerpt here.
				"value": preview,
				"body": preview,
				"props": { "title": fields.title },
			}));
		}
		if raw.is_none() && fresh.is_empty() {
			return None;
		}
		fresh.extend(rows);
		serde_json::to_string(&fresh).ok()
	}

	/// A cached view with the notes this device deleted offline gone, and with
	/// the queued patches it typed folded over every row the view still keeps —
	/// a list's rows and a well's children both. Anything that isn't JSON passes
	/// through untouched.
	fn without_deleted(&self, raw: &str) -> String {
		let deleted = self.deleted_ids();
		let writing = self.live.mlock().resources.iter().any(|r| is_patch(r));
		if deleted.is_empty() && !writing {
			return raw.to_owned();
		}
		let Ok(mut view) = serde_json::from_str::<serde_json::Value>(raw) else {
			return raw.to_owned();
		};
		if !deleted.is_empty()
			&& let Some(rows) = view.as_array_mut()
		{
			rows.retain(|row| row_id(row).is_none_or(|id| !deleted.contains(id)));
		}
		self.with_queued_rows(&mut view);
		serde_json::to_string(&view).unwrap_or_else(|_| raw.to_owned())
	}

	fn deleted_ids(&self) -> HashSet<String> {
		self.deletes.mlock().iter().cloned().collect()
	}

	/// Queues ids the box couldn't be told to delete and hides them from
	/// the mirror at once: the notes disappear here now, and at home when
	/// it's back (docs/offline.md, "Deletes").
	pub fn queue_deletes(&self, ids: &[String]) {
		let root = self.active_root();
		{
			let mut deletes = self.deletes.mlock();
			for id in ids {
				if !deletes.contains(id) {
					deletes.push(id.clone());
				}
			}
			paths::write_deletes(&self.store, root.as_ref(), &deletes);
		}
		let mut cache = self.cache.mlock();
		for id in ids {
			cache.remove(&format!("chunks/{id}"));
			cache.remove(&format!("chunks/{id}/value"));
		}
	}

	pub fn deletes(&self) -> Vec<String> { self.deletes.mlock().clone() }

	/// The box answered for these ids — they leave the queue.
	pub fn confirm_deletes(&self, ids: &[String]) {
		let root = self.active_root();
		let mut deletes = self.deletes.mlock();
		deletes.retain(|id| !ids.contains(id));
		paths::write_deletes(&self.store, root.as_ref(), &deletes);
	}

	/// **Keeps a reply a bubble typed until the wire can carry it.** The words
	/// are the member's, and a phone that answers a bubble is a phone that may
	/// have no wire — so they are durable here, deduped by the id this device
	/// minted for the message, and drained by [`crate::http::drain_outbox`] the
	/// way the delete queue is.
	///
	/// **`Err` is the disk refusing to keep them** — the one case where nothing
	/// is queued, so nothing is kept in memory either (a promise the file can't
	/// back is the silence `wake::reply` exists to end).
	pub fn queue_reply(&self, out: &Outgoing) -> Result<(), String> {
		let root = self.active_root();
		let mut outbox = self.outbox.mlock();
		let fresh = !outbox.iter().any(|e| e.client_id == out.client_id);
		if fresh {
			outbox.push(out.clone());
		}
		match paths::write_outbox(&self.store, root.as_ref(), &outbox) {
			Ok(()) => Ok(()),
			Err(why) => {
				// Nothing half-kept: a word in memory the file never held would be
				// posted by a later flush, exactly the reply the member was told
				// the disk refused.
				if fresh {
					outbox.retain(|e| e.client_id != out.client_id);
				}
				Err(why)
			},
		}
	}

	pub fn outbox(&self) -> Vec<Outgoing> { self.outbox.mlock().clone() }

	/// The box has answered for this message — a yes or a no — and it leaves
	/// the outbox.
	pub fn confirm_reply(&self, client_id: &str) {
		let root = self.active_root();
		let mut outbox = self.outbox.mlock();
		outbox.retain(|e| e.client_id != client_id);
		if let Err(err) = paths::write_outbox(&self.store, root.as_ref(), &outbox) {
			warn!("Couldn't keep the reply outbox: {err}");
		}
	}

	/// Viewed media bytes, by their path-and-query key.
	pub fn blob_get(&self, key: &str) -> Option<(String, Vec<u8>)> {
		self.blobs.mlock().get(key)
	}

	pub fn blob_put(&self, key: &str, content_type: &str, bytes: &[u8]) {
		self.blobs.mlock().put(key, content_type, bytes);
	}

	/// The local file holding a media key's bytes, when we hold them — what a
	/// notification's picture points at ([`crate::notify::tails`]).
	pub fn blob_path(&self, key: &str) -> Option<String> {
		self
			.blobs
			.mlock()
			.path(key)
			.map(|p| p.to_string_lossy().into_owned())
	}

	/// The node's search, answered from the mirror: a case-insensitive
	/// substring walk over every note held, newest first — what
	/// `local_search` (crate::http) serves when the node can't be asked.
	///
	/// **The words searched are the fields**, never a note's text: a row's
	/// title and body come from the view the mirror holds (`props.title`,
	/// `body`) or from a queued create's patch, which is the same two fields
	/// the node's own search covers (`slepau/chunk/src/ends.rs`). The mirror's
	/// `chunks/<id>/value` entries are the whole text — base chains and the
	/// raw editor's — and are deliberately not walked.
	pub fn search_cached(&self, term: &str) -> Vec<serde_json::Value> {
		let term = term.trim().to_lowercase();
		if term.is_empty() {
			return Vec::new();
		}
		let deleted = self.deleted_ids();
		let cache = self.cache.mlock();
		let mut rows: Vec<(u64, serde_json::Value)> = Vec::new();
		let mut seen: HashSet<String> = HashSet::new();
		let mut push = |id: &str, title: String, body: String| {
			// One row per note, whoever got here first: a note with both a view
			// and a queued patch is shown from the view.
			if !seen.insert(id.to_owned()) {
				return;
			}
			if deleted.contains(id) {
				return;
			}
			if !title.to_lowercase().contains(&term) && !body.to_lowercase().contains(&term) {
				return;
			}
			let modified = cache
				.get(&format!("chunks/{id}"))
				.and_then(|v| serde_json::from_str::<serde_json::Value>(v).ok())
				.and_then(|v| v.get("modified")?.as_u64());
			let preview = value_short(&body);
			rows.push((
				modified.unwrap_or(0),
				serde_json::json!({
					"id": id,
					"value": preview,
					"body": preview,
					"props": { "title": title },
					"modified": modified,
				}),
			));
		};
		for (resource, view) in cache.entries() {
			let Some(id) = resource
				.strip_prefix("chunks/")
				.filter(|r| !r.contains('/'))
			else {
				continue;
			};
			if let Ok(view) = serde_json::from_str::<serde_json::Value>(view) {
				push(
					id,
					view
						.get("props")
						.and_then(|p| p.get("title"))
						.and_then(|t| t.as_str())
						.unwrap_or_default()
						.to_owned(),
					view
						.get("body")
						.and_then(|b| b.as_str())
						.unwrap_or_default()
						.to_owned(),
				);
			}
		}
		// …and the creates still in the journal, which have no view yet: their
		// patch holds the same two fields.
		for resource in self.live.mlock().resources.clone() {
			let Some(id) = resource
				.strip_prefix("chunks/")
				.and_then(|r| r.strip_suffix("/patch"))
			else {
				continue;
			};
			if let Some(fields) = cache.get(&resource).and_then(patch_fields) {
				push(id, fields.title, fields.body);
			}
		}
		rows.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
		rows.into_iter().map(|(_, row)| row).collect()
	}

	pub fn cache_set(&self, resource: &str, value: &str) {
		self.cache.mlock().set(resource, value);
	}

	pub fn cache_remove(&self, resource: &str) { self.cache.mlock().remove(resource); }

	/// [`cached`](Self::cached), for the stream the question belongs to.
	pub fn cached_for(&self, stream: &str, resource: &str) -> Option<String> {
		if is_secondary(stream) {
			return self
				.caches
				.mlock()
				.get(stream)
				.and_then(|cache| cache.get(resource).map(str::to_owned));
		}
		self.cached(resource)
	}

	/// [`cache_set_from_node`](Self::cache_set_from_node), per stream.
	pub fn cache_set_from_node_for(&self, stream: &str, resource: &str, wire: &str) {
		if is_secondary(stream) {
			let raw = raw_from_wire(wire);
			// Every tavla transcript answer — whole view, tail or page — is
			// absorbed into the family's mirror as it passes, so a page can be
			// answered from here when the box can't be asked (`tavla_mirror`).
			//
			// **A page is a read, not the view** (`docs/tavla_sync.md`, device
			// rule 1). The whole-file cache is what a cold boot reads as the
			// conversation itself, so a page goes to the mirror and nowhere else:
			// left there it would stand as the chat, with the rest of it gone.
			let view = stream != TAVLA_STREAM || self.absorb_tavla(resource, &raw);
			if view && let Some(cache) = self.caches.mlock().get_mut(stream) {
				cache.set(resource, &raw);
			}
		} else {
			self.cache_set_from_node(resource, wire);
		}
	}

	/// Absorbs a `conversations/<id>` answer into this family's tavla mirror.
	///
	/// The wire value is the transcript JSON; anything else (the sidebar's
	/// `conversations` list, a `user` view) is not the mirror's business and
	/// passes by. The sidebar keeps its own cache, untouched.
	///
	/// **Returns whether the whole-file cache may hold this answer** — true for
	/// everything but a page ([`is_whole_view`]).
	pub(crate) fn absorb_tavla(&self, resource: &str, raw: &str) -> bool {
		let Some(id) = conversation_id(resource) else {
			return true;
		};
		let Ok(answer) = serde_json::from_str::<serde_json::Value>(raw) else {
			warn!("tavla answered something for {id} that isn't a transcript");
			return true;
		};
		self.tavla.mlock().absorb(id, &answer);
		is_whole_view(&answer)
	}

	/// **A page ask, answered from the mirror**, when the box could not be
	/// asked. `Ok(None)` means the ask was not a page ask — no `around` key —
	/// and belongs to the whole-file cache as before; `Err` is the mirror's
	/// sentence when it holds no page around the key. A neighbouring page or
	/// a whole view is never returned as if it were the one asked for.
	pub(crate) fn tavla_page(
		&self,
		resource: &str,
		value: Option<&str>,
	) -> Result<Option<String>, String> {
		let Some(id) = conversation_id(resource) else {
			return Ok(None);
		};
		let Some(value) = value else {
			return Ok(None);
		};
		let Ok(ask) = serde_json::from_str::<serde_json::Value>(value) else {
			return Ok(None);
		};
		let Some(around) = ask
			.get("around")
			.and_then(|around| around.as_str())
			.filter(|around| !around.is_empty())
		else {
			return Ok(None);
		};
		let limit = ask.get("limit").and_then(serde_json::Value::as_u64);
		let page = self
			.tavla
			.mlock()
			.page(id, around, limit.map(|limit| limit as usize))?;
		info!("A page of {id} around {around} came from the mirror.");
		Ok(Some(page))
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
			.mlock()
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
		let confirmed = self.confirmed.mlock().get(resource).cloned();
		match confirmed {
			Some(value) => {
				self.cache_set(resource, &value);
				true
			},
			None => false,
		}
	}

	pub fn cache_flush(&self) {
		if let Err(err) = self.cache.mlock().flush() {
			warn!("Couldn't persist the cache: {err}");
		}
		for (stream, cache) in self.caches.mlock().iter_mut() {
			if let Err(err) = cache.flush() {
				warn!("Couldn't persist {}'s cache: {err}", service_of(stream));
			}
		}
		if let Err(err) = self.tavla.mlock().flush() {
			warn!("Couldn't persist the tavla mirror: {err}");
		}
	}

	/// The `value_hash` a write to `resource` is made against: the version
	/// we last saw from the node (or last wrote ourselves). `None` — nothing
	/// cached — means "a create", which is exactly what the node needs to
	/// hear to accept a client-minted id.
	///
	/// **Never for a patch** ([`is_patch`]): a patch names its own base inside
	/// the fields it carries, and what is cached at `chunks/<id>/patch` is the
	/// patch itself — hashing that would hand the node a version no note ever
	/// had, and refuse the write against itself.
	pub fn base_for(&self, resource: &str) -> Option<String> {
		if is_patch(resource) {
			return None;
		}
		self.cached(resource).map(|v| fnv1a(&v).to_string())
	}

	/// Retires the running cores: the generation bump makes their last
	/// events unspeakable, and both wires are told to stop. Returns the new
	/// generation, the one the next cores will speak under.
	fn retire(&self) -> u64 {
		let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
		let mut old: Vec<Handle> = self.core.mlock().take().into_iter().collect();
		old.extend(self.secondary.mlock().drain().map(|(_, h)| h));
		for old in old {
			old.shutdown();
		}
		generation
	}

	/// Starts (or restarts) the core against the active family.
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
	/// so a `set_family` mid-start can't interleave two cores.
	async fn start_inner<R: Runtime>(&self, app: &AppHandle<R>) {
		let Some(root) = self.active_root() else {
			info!("No family yet; waiting for the first-run screen.");
			return;
		};
		let cfg = match self.config().await {
			Ok(cfg) => cfg,
			// A key with no record, or a record that names nowhere to dial
			// even after the directory was asked: said where the widget can
			// see it, never a URL prompt.
			Err(reason) => {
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
		// The journal opens before the old core is touched: a journal that
		// can't persist is a promise we can't keep, and failing here leaves
		// the previous core running instead of leaving nothing at all.
		let journal = match Journal::open(paths::journal_path(&self.store, Some(&root))) {
			// Everything queued from here on says who wrote it, so a note that
			// reaches the owner by way of another phone still carries its own
			// proof instead of leaning on the socket it arrived on
			Ok(v) => v.signed_by(self.device.clone()),
			Err(err) => {
				warn!("Couldn't open a journal for {}: {err}", cfg.target.base);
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
		replay_pending(&mut self.cache.mlock(), &journal);
		let generation = self.retire();
		// Queued photos: the bytes beside the journal, posted over the same
		// HTTP the webview's own uploads take. A spool we can't open costs
		// offline uploads and nothing else, so it isn't fatal.
		let uploads = match Spool::open(paths::spool_path(&self.store, Some(&root))) {
			Ok(spool) => Some(Uploads::new(
				spool,
				Arc::new(ShellUploader::new(self.http.clone())),
			)),
			Err(err) => {
				warn!(
					"No upload spool for family {} ({err}); photos need a network.",
					family::hex(&root)
				);
				None
			},
		};
		// What we've already said, per family: the told-set lives beside
		// this family's journal, because what one family was told is not
		// another's business (docs/notifications.md, "The budget").
		crate::notify::point_at(app, Some(paths::notices_path(&self.store, Some(&root))));
		let pending = journal.pending_count();
		let (handle, events) =
			conn::spawn_with(cfg.clone(), self.token().get(), journal, uploads);
		*self.core.mlock() = Some(handle);
		info!(
			"Core started against {}{} ({pending} queued).",
			cfg.target.base, cfg.stream
		);
		{
			let app = app.clone();
			let stream = cfg.stream.clone();
			tokio::spawn(async move { pump(app, events, generation, stream).await });
		}

		// The secondary streams, carried beside it: kurji's and tavla's.
		// Each journal is opened and never written to: uploads belong to the
		// core's queue above, tavla's writes are HTTP doors, and every other
		// message on these wires is a read.
		for stream in SECONDARY_STREAMS {
			let Some(events) = self.carry(&root, stream).await else {
				continue;
			};
			let app = app.clone();
			tokio::spawn(
				async move { pump(app, events, generation, stream.to_string()).await },
			);
		}
	}

	/// Opens one read-only stream's journal and dials its wire — the one road
	/// both [`start_inner`](Self::start_inner) and
	/// [`start_alone`](Self::start_alone) take, so a warm process and a cold
	/// wake carry a stream the same way. The handle is kept under its stream
	/// (`Shell::handle_for`); the caller listens on what comes back.
	///
	/// `None` when there is nowhere to dial or no journal to sign — exactly a
	/// warm start's `continue` leaves the stream uncarried.
	async fn carry(
		&self,
		root: &[u8; 32],
		stream: &str,
	) -> Option<UnboundedReceiver<Event>> {
		let cfg = self.secondary_config(stream).await.ok()?;
		let journal = match Journal::open(paths::secondary_journal_path(
			&self.store,
			Some(root),
			stream,
		))
		.map(|j| j.signed_by(self.device.clone()))
		{
			Ok(journal) => journal,
			Err(err) => {
				warn!("Couldn't carry {stream}: {err}");
				return None;
			},
		};
		let (handle, events) =
			conn::spawn_with(cfg.clone(), self.token().get(), journal, None);
		self.secondary.mlock().insert(stream.to_string(), handle);
		info!("Also carrying {}{}.", cfg.target.base, cfg.stream);
		Some(events)
	}

	/// Starts the core with nobody to talk to, and waits until it answers.
	///
	/// [`start`](Self::start)'s twin for a process that has no app around
	/// it. A phone woken by a doorbell (`crate::wake`) has no window, no
	/// event loop and nothing a [`pump`] could speak to, so this spawns the
	/// wire, drains its events on the floor, and answers once a box is
	/// actually reachable.
	///
	/// It carries the read-only wires a cold look reads too
	/// ([`ALONE_STREAMS`]) — without tavla's, the room row has no view to
	/// diff (`crate::notify::chat_items`) and wakes with no chat in them.
	///
	/// `false` means the wake has nothing to look at — no family, no journal,
	/// or a box that wouldn't answer inside `patience` — and a wake that
	/// can't look says nothing at all, exactly like every other failure in
	/// this feature.
	pub(crate) async fn start_alone(&self, patience: Duration) -> bool {
		// One deadline for the whole wake: the door, and the read-only wires
		// the look is about to read. A wire that never answers inside it is a
		// row that says nothing, and the rest of the wake still speaks.
		let deadline = tokio::time::Instant::now() + patience;
		// Never over a core that is already up: its journal is open, and a
		// second writer on one journal is the thing this shell may never do.
		//
		// But a warm process still has to wait for the wires the look reads.
		// Android frees a backgrounded app's sockets — the node's journal
		// shows `ResetWithoutClosingHandshake` — so the app's own wires are
		// torn down under it: the handle is carried and dialing, `wake::once`
		// poked it, and this is where the wake waits for it instead of racing
		// its own read — a request that lands on a dialing wire is answered
		// "Offline" and the room row would say nothing. A wire already online
		// answers at once.
		if self.handle().is_some() {
			self.alone_wires_online(deadline).await;
			return true;
		}
		let _held = self.start_lock.lock().await;
		let Some(root) = self.active_root() else {
			return false;
		};
		let Ok(cfg) = self.config().await else {
			return false;
		};
		let journal = match Journal::open(paths::journal_path(&self.store, Some(&root))) {
			Ok(v) => v.signed_by(self.device.clone()),
			Err(err) => {
				warn!(
					"No journal for family {} ({err}); nothing to wake for.",
					family::hex(&root)
				);
				return false;
			},
		};
		// The look that follows reads tavla's sidebar
		// (`crate::notify::chat_items`), and that view rides a **secondary**
		// wire a cold process does not have. Carry it the same way a warm
		// start does, before anything is asked of it. Its events are drained on
		// the floor: the wait below reads the wire's own readiness
		// (`Handle::online`), and a wire keeps speaking only while somebody
		// holds its events.
		for stream in ALONE_STREAMS {
			if let Some(mut events) = self.carry(&root, stream).await {
				tokio::spawn(async move { while events.recv().await.is_some() {} });
			}
		}
		let (handle, mut events) =
			conn::spawn_with(cfg.clone(), self.token().get(), journal, None);
		*self.core.mlock() = Some(handle);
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
		if !matches!(tokio::time::timeout_at(deadline, woke).await, Ok(Ok(()))) {
			return false;
		}
		// …then the wires the room row is read over, waited for the one road
		// both a cold and a warm wake take. A request to a wire still dialing
		// is answered "Offline" and the room row would say nothing.
		self.alone_wires_online(deadline).await;
		true
	}

	/// Waits, until `deadline`, for the read-only wires a wake's look reads
	/// ([`ALONE_STREAMS`]) to come online — the read-only half of the door wait
	/// above, and the whole of a warm wake's wait. A wire already up answers at
	/// once; a wire that never comes up inside the budget leaves the look to fail
	/// on its own, exactly as a cold wake with no answering wire does. Nothing is
	/// dialed here: the streams are carried already (`Shell::carry`, or the app's
	/// own handles), and the readiness it waits on is the wire's own
	/// (`Handle::online`).
	async fn alone_wires_online(&self, deadline: tokio::time::Instant) {
		for stream in ALONE_STREAMS {
			let Some(mut handle) = self.handle_for(stream) else {
				continue;
			};
			let _ = tokio::time::timeout_at(deadline, handle.online()).await;
		}
	}

	fn set_status(&self, status: Status) {
		let mut live = self.live.mlock();
		live.status = status;
		live.mark_synced();
	}

	fn set_queue(&self, count: usize, resources: Vec<String>) {
		let mut live = self.live.mlock();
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
					// …and anything a bubble typed while the wire was down goes too.
					tokio::spawn(crate::http::drain_outbox(app.clone()));
					tokio::spawn(resync(app.clone()));
					// …and the two questions a reconnect is the moment to ask:
					// is anything waiting in the inbox, and is this still the
					// build the family runs. A room that turned unread while the
					// wire was down asks its own question here: its pings were
					// never delivered, so nothing else would look.
					let app = app.clone();
					tokio::spawn(async move {
						crate::notify::conflicts(&app).await;
						crate::notify::update(&app).await;
						crate::notify::chats(&app).await;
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
	} else if !m.resource.is_empty() {
		// A ping with no value: "something of yours changed", already
		// scoped at the emitter to the people it concerns. It is the only
		// event the whole notification feature runs on — see
		// [`crate::notify::ping`] and docs/notifications.md. Both kinds of
		// wire speak it: chunk's share and copy pings come in on the core's
		// own connection, tavla's room pings on the carried secondary
		// (`core::TAVLA_STREAM`).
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

	let pending: Vec<String> = shell.live.mlock().resources.clone();
	let is_pending = |resource: &str| pending.iter().any(|r| r == resource);
	// Is the journal still carrying a write for this note? Either shape
	// counts: a create and an edit from the field editor are a `patch`, and a
	// whole `value` is the raw editor's or the mount's (`docs/notes.md`) —
	// both are ours and unlanded, and neither is a reason to forget the note.
	let writing = |id: &str| {
		is_pending(&format!("chunks/{id}/value")) || is_pending(&format!("chunks/{id}/patch"))
	};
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
		if !alive.contains(id.as_str()) && !writing(id) {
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
				&& !writing(&row.id)
				&& let Some(item) = crate::notify::shared_from(&row.id, &v, me.as_deref())
			{
				arrived.push(item);
			}
		}
		// …but never over a pending write: what the member typed offline
		// stays what they see, and the node's version lands after the drain.
		// Only a whole-value write is pending *here*: a queued patch's words
		// live at `chunks/<id>/patch`, which this walk never touches — and a
		// read folds them back over this view (`Shell::cached`).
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

/// The id a **tavla transcript** resource names: `conversations/<id>`, and
/// nothing below it — never the sidebar (`conversations` itself).
pub(crate) fn conversation_id(resource: &str) -> Option<&str> {
	let id = resource.strip_prefix("conversations/")?;
	(!id.is_empty() && !id.contains('/')).then_some(id)
}

/// Whether a tavla transcript answer is the **whole read** rather than a page.
///
/// The door's whole view carries no neighbour above it and neither edge
/// (`slepau/tavla/src/socket.rs::dispatch`); a page carries the message above
/// its first, or says the log continues at one end. A page wide enough to be
/// the whole read reads as one, and that is honest — the bytes are the same.
fn is_whole_view(answer: &serde_json::Value) -> bool {
	let edge = |key: &str| {
		answer
			.get(key)
			.and_then(serde_json::Value::as_bool)
			.unwrap_or(false)
	};
	answer.get("before").is_none_or(serde_json::Value::is_null)
		&& !edge("has_before")
		&& !edge("has_after")
}

/// A view row's id, wherever the row shape keeps it.
fn row_id(row: &serde_json::Value) -> Option<&str> { row.get("id")?.as_str() }

/// The id a **view** read names: `chunks/<id>`, and nothing below it — not a
/// value, not a patch, not a diff, not a list.
fn view_id(resource: &str) -> Option<&str> {
	let id = resource.strip_prefix("chunks/")?;
	if id.is_empty() || id.contains('/') {
		return None;
	}
	Some(id)
}

/// A view with a **queued patch**'s fields folded over it — the read an
/// editor gets offline, where the queue holds what was typed and the mirror
/// holds what the node last said (`docs/offline.md`).
///
/// Title, body, parents and access are the patch's — **when it carries them**:
/// a patch's fields are all optional, and a field it doesn't name is left as
/// the node has it. Those four are the whole of a patch (`Patch`:
/// `{title?, body?, parents?, access?, base}`), and `base` is not a field a
/// view keeps: it names the *version of record*, which is what the next save
/// is measured against. Hashing the patched text instead would hand the node a
/// version no note ever had, and every save made from this view would be
/// refused — or land as a phantom conflict copy. **`value_hash` is the
/// node's, as are the counts, the unread mark and the owner.**
///
/// `None` when there is nothing to fold: bytes that aren't JSON objects, or
/// a patch that names no field at all.
fn fold_patch(view: &str, patch: &str) -> Option<String> {
	let mut out: serde_json::Value = serde_json::from_str(view).ok()?;
	let patch: serde_json::Value = serde_json::from_str(patch).ok()?;
	fold_patch_into(&mut out, &patch).then(|| serde_json::to_string(&out).ok())?
}

/// [`fold_patch`] over values already parsed — the same rule for a note's own
/// view and for a list row folded one level up ([`Shell::with_queued_row`]).
///
/// A view's title, parents and access are three of its props, so those are
/// edited where they live; the rest of the map (the ref, the shares' expansion,
/// whatever else the node extracted) is left exactly as it was, and `body` is
/// the view's own field. `false` when there is nothing to fold: a view that is
/// no object, or a patch that names no field.
fn fold_patch_into(view: &mut serde_json::Value, patch: &serde_json::Value) -> bool {
	let Some(fields) = patch.as_object() else {
		return false;
	};
	let body = fields.get("body").and_then(|b| b.as_str());
	let title = fields.get("title").and_then(|t| t.as_str());
	let parents = fields.get("parents").filter(|p| p.is_array());
	let access = fields.get("access").filter(|a| a.is_array());
	if body.is_none() && title.is_none() && parents.is_none() && access.is_none() {
		return false;
	}
	let Some(view) = view.as_object_mut() else {
		return false;
	};
	if let Some(body) = body {
		view.insert("body".into(), serde_json::json!(body));
	}
	// A view's title, parents and access are props, so those are edited where
	// they live — the rest of the map (the ref, the shares, whatever else the
	// node extracted) is left exactly as it was.
	let props = view.entry("props").or_insert_with(|| serde_json::json!({}));
	if !props.is_object() {
		*props = serde_json::json!({});
	}
	if let Some(props) = props.as_object_mut() {
		if let Some(title) = title {
			props.insert("title".into(), serde_json::json!(title));
		}
		if let Some(parents) = parents {
			props.insert("parents".into(), parents.clone());
		}
		if let Some(access) = access {
			props.insert("access".into(), access.clone());
		}
	}

	// `value_hash` is not among them, on purpose: it is the version of record.
	true
}

/// The fields a **patch** carries — `{title?, body?, parents?, access?, base}`
/// (`slepau/chunk/src/db/dbchunk.rs`), the one shape an editor's save and a
/// create both speak (`docs/notes.md`, "Writes are field-shaped"). [`Fields`]
/// holds the two a preview needs; a fold reads all four (`fold_patch`).
struct Fields {
	title: String,
	body: String,
}

/// A queued patch's own fields, or `None` when the bytes aren't one.
///
/// **This is not a note being parsed.** A patch is this side's own protocol
/// message and what it carries is two fields; the note — its line 1, its
/// block, its claim — is assembled where the bytes are, which is why the app
/// has no title line to read and no block to lose.
fn patch_fields(raw: &str) -> Option<Fields> {
	let v: serde_json::Value = serde_json::from_str(raw).ok()?;
	Some(Fields {
		title: v
			.get("title")
			.and_then(|t| t.as_str())
			.unwrap_or_default()
			.to_owned(),
		body: v
			.get("body")
			.and_then(|b| b.as_str())
			.unwrap_or_default()
			.to_owned(),
	})
}

/// The node's list preview, re-made here: ten lines or 200 chars,
/// whichever ends first (`ChunkView::value_short`).
///
/// **Of a body** — the view's excerpt is one now (`docs/notes.md`), so what
/// this is handed is a note's `body` field or a queued patch's, never a
/// whole value with its title line and its block in it.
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
/// chunk has two socket writes, and both are the web's: `chunks/<id>/value`
/// carries a whole note, and `chunks/<id>/patch` carries the *fields* —
/// `{title?, body?, parents?, access?, base}` — which the node assembles into
/// one (`docs/notes.md`, "Writes are field-shaped"). The patch is what the field
/// editor and every create speak, so a core that didn't journal it would
/// lose exactly the writes offline exists for. `views/*`, `user` and a bare
/// `chunks/<id>` are reads; everything else would be a write we invented, so
/// it isn't one.
pub fn is_write(m: &SocketMessage) -> bool {
	if m.value.is_none() {
		return false;
	}
	let kinds = ["value", "patch"];
	let mut parts = m.resource.split('/');
	parts.next() == Some("chunks")
		&& parts.next().is_some_and(|id| !id.is_empty())
		&& parts.next().is_some_and(|kind| kinds.contains(&kind))
		&& parts.next().is_none()
}

/// Is this resource a **field patch** — the write that names its own base?
///
/// A patch carries the version it was edited from inside its own JSON
/// (`Patch::base`), so the core must not hang one on it: [`Shell::base_for`]
/// would hash the *patch* cached at that resource, which is a version no
/// note ever had, and the node would refuse the write against itself.
pub fn is_patch(resource: &str) -> bool {
	let mut parts = resource.split('/');
	parts.next() == Some("chunks")
		&& parts.next().is_some_and(|id| !id.is_empty())
		&& parts.next() == Some("patch")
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
/// every start, including the one `set_family` triggers after reopening the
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

fn now() -> u64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map(|d| d.as_secs())
		.unwrap_or(0)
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
	fn only_a_chunk_value_or_patch_with_a_value_is_a_write() {
		// Two shapes, and both are the web's: `chunks/<id>/value` is a whole
		// note — the raw editor's, the mount's — and `chunks/<id>/patch` is
		// the fields a create and a field edit carry (`docs/notes.md`,
		// "Writes are field-shaped"). A patch the core didn't journal would
		// be exactly the offline write it exists to keep.
		assert!(is_write(&msg("chunks/babab_dabab/value", Some("# Note\n"))));
		assert!(is_write(&msg(
			"chunks/babab_dabab/patch",
			Some(r#"{"title":"Note","body":"","parents":[]}"#)
		)));
		// Reads, every one of them
		assert!(!is_write(&msg("chunks/babab_dabab/value", None)));
		assert!(!is_write(&msg("chunks/babab_dabab/patch", None)));
		assert!(!is_write(&msg("chunks/babab_dabab", Some("x"))));
		assert!(!is_write(&msg("chunks/babab_dabab/value/diff", Some("x"))));
		assert!(!is_write(&msg("views/notes", Some("x"))));
		assert!(!is_write(&msg("user", Some("x"))));
		assert!(!is_write(&msg("chunks//value", Some("x"))));
		assert!(!is_write(&msg("chunks//patch", Some("x"))));
	}

	#[test]
	fn a_patch_brings_its_own_base_and_never_has_one_hung_on_it() {
		assert!(is_patch("chunks/babab_dabab/patch"));
		for resource in [
			"chunks/babab_dabab/value",
			"chunks/babab_dabab",
			"chunks/babab_dabab/patch/diff",
			"views/notes",
			"chunks//patch",
		] {
			assert!(!is_patch(resource), "{resource} is not a patch");
		}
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
		// One set of files per secondary stream, named after its service, all
		// under the family's directory.
		let dir =
			std::env::temp_dir().join(format!("talebox_app_secondary_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		let store = Store::open(&dir).unwrap();
		let root = [7u8; 32];
		assert!(is_secondary(KURJI_STREAM) && is_secondary(TAVLA_STREAM));
		assert!(!is_secondary(STREAM));
		assert!(
			paths::secondary_cache_path(&store, Some(&root), KURJI_STREAM)
				.ends_with("kurji_cache.json")
		);
		assert!(
			paths::secondary_cache_path(&store, Some(&root), TAVLA_STREAM)
				.ends_with("tavla_cache.json")
		);
		assert!(
			paths::secondary_journal_path(&store, Some(&root), KURJI_STREAM)
				.ends_with("kurji.journal")
		);
		assert!(
			paths::secondary_journal_path(&store, Some(&root), TAVLA_STREAM)
				.ends_with("tavla.journal")
		);
		assert_eq!(service_of("/tavla/stream"), "tavla");
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **A cold wake carries the wire its look reads.** The room row diffs
	/// tavla's sidebar (`crate::notify::chat_items`), so that is the one
	/// read-only stream `start_alone` brings up — and kurji's is not, because
	/// no wake reads it. Both roads stay drawn from `SECONDARY_STREAMS`.
	#[test]
	fn a_cold_wake_carries_only_the_wire_its_look_reads() {
		assert_eq!(ALONE_STREAMS, [TAVLA_STREAM]);
		for stream in ALONE_STREAMS {
			assert!(is_secondary(stream), "{stream} is a carried stream");
			assert!(SECONDARY_STREAMS.contains(&stream));
		}
		assert!(!ALONE_STREAMS.contains(&KURJI_STREAM));
	}

	/// A box that answers every read with `view`, blocking, on its own thread:
	/// the smallest real secondary wire a cold look can read (tavla over
	/// `ws://`, `crate::notify::chat_items`).
	fn answering_box(view: &str) -> (u16, std::thread::JoinHandle<()>) {
		answering_box_after(view, Duration::ZERO)
	}

	/// [`answering_box`], holding its answer back by `delay` before it
	/// accepts: the wire is still dialing when a look runs, which is what a
	/// warm wake meets after Android frees the app's sockets.
	fn answering_box_after(
		view: &str,
		delay: Duration,
	) -> (u16, std::thread::JoinHandle<()>) {
		use tungstenite::Message;
		let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
		let port = listener.local_addr().unwrap().port();
		let view = view.to_owned();
		let box_thread = std::thread::spawn(move || {
			std::thread::sleep(delay);
			let (stream, _) = listener.accept().unwrap();
			let mut ws = tungstenite::accept(stream).unwrap();
			loop {
				let Ok(message) = ws.read() else { break };
				let Message::Text(text) = message else {
					continue;
				};
				let Some(ask) = proto::from_text(&text) else {
					continue;
				};
				let answer = SocketMessage {
					id: ask.id,
					resource: ask.resource,
					value: Some(view.clone()),
					..Default::default()
				};
				if ws
					.send(Message::Text(proto::to_text(&answer).into()))
					.is_err()
				{
					break;
				}
			}
		});
		(port, box_thread)
	}

	/// **The cold look's read, and the bug's own shape.** A room row rides
	/// tavla's secondary wire (`crate::notify::chat_items`), and on a cold wake
	/// that is the wire `start_alone` brings up (`ALONE_STREAMS`). Here is that
	/// wire, real, over a loopback socket, answering one `conversations` read —
	/// with this device's mirror holding **exactly what the look reads**, which
	/// is what a live process's own socket leaves there in milliseconds. The
	/// member has been told nothing, so the room still bubbles: the mirror is
	/// the process's knowledge, not the row's memory
	/// (`crate::notify::Notify::chat_look`).
	#[tokio::test]
	async fn a_room_that_turned_unread_is_read_off_the_secondary_wire() {
		let read = r#"[{"id":"c","title":"the kitchen","unread":false,"updated":1,
			    "members":["me","Anna"]}]"#;
		let now = r#"[{"id":"c","title":"the kitchen","unread":true,"updated":2,
		    "members":["me","Anna"],
		    "last":{"author":"anna","name":"Anna","preview":"…","at":1}}]"#;
		let (port, _box) = answering_box(now);
		let shell = shell("chat_wire");
		let notify = crate::notify::Notify::new(Box::new(crate::notify::Quiet));
		// A room the sidebar calls read is never a rise.
		assert!(notify.chat_look(read).risen.is_empty());
		// A ping's own walk got there first: the cache already holds the rise.
		shell.cache_set_from_node_for(TAVLA_STREAM, "conversations", now);
		let addr = format!("http://127.0.0.1:{port}");
		let cfg = conn::Config::at(addr, TAVLA_STREAM, false, false).unwrap();
		let dir = std::env::temp_dir()
			.join(format!("talebox_app_chat_wire_j_{}", std::process::id()));
		let journal = Journal::open(dir).unwrap();
		let (handle, mut events) =
			conn::spawn_with(cfg, Some("a-token".into()), journal, None);
		shell.attach_secondary(TAVLA_STREAM, handle);
		// A read racing the dial is answered "Offline", so the look waits for
		// the wire the way `start_alone` waits for its own.
		loop {
			match tokio::time::timeout(Duration::from_secs(5), events.recv()).await {
				Ok(Some(Event::Status(Status::Online))) => break,
				Ok(Some(_)) => continue,
				Ok(None) | Err(_) => panic!("the secondary wire never came online"),
			}
		}
		let rooms = crate::notify::chat_items(&Arc::new(shell), &notify).await;
		assert_eq!(
			rooms.risen.len(),
			1,
			"the read answered, not Rooms::default()"
		);
		assert_eq!(rooms.risen[0].key, "c:2");
		assert_eq!(rooms.risen[0].what, "the kitchen");
		assert_eq!(rooms.risen[0].who.as_deref(), Some("Anna"));
		assert!(!rooms.risen[0].by_box, "a person wrote, not the box");
	}

	/// **A warm look waits for the wire it is about to read.** The app is alive
	/// in the background; Android has freed its sockets, so its tavla wire is
	/// carried but still dialing when the doorbell rings. `start_alone` must not
	/// answer from the core being up alone — that is the race the owner's logcat
	/// caught (`Connected to …/tavla/stream` 46 ms *after* the look), and the
	/// wake said nothing. Here the box holds its answer back, so the read can
	/// only succeed if the wake waited for the wire.
	#[tokio::test]
	async fn a_warm_look_waits_for_the_wire_it_reads() {
		let read = r#"[{"id":"c","title":"Hi there","unread":false,"updated":1,
		    "members":["me","milo"]}]"#;
		let now = r#"[{"id":"c","title":"Hi there","unread":true,"updated":2,
		    "members":["me","milo"],
		    "last":{"author":"milo","name":"milo","preview":"…","at":1}}]"#;
		// The wire is not up yet: the box takes its time before it answers.
		let (port, _box) = answering_box_after(now, Duration::from_millis(300));
		let shell = shell("warm_wire");
		let notify = crate::notify::Notify::new(Box::new(crate::notify::Quiet));
		// A room the sidebar calls read is never a rise.
		assert!(notify.chat_look(read).risen.is_empty());
		// A core is up: this is a warm process (`wake::once`'s own branch), told
		// by a handle nobody reads here.
		let core_dir =
			std::env::temp_dir().join(format!("talebox_app_warm_core_{}", std::process::id()));
		let core_journal = Journal::open(core_dir).unwrap();
		let dead = conn::Config::at("http://127.0.0.1:1", STREAM, false, true).unwrap();
		let (core, _core_events) =
			conn::spawn_with(dead, Some("a-token".into()), core_journal, None);
		shell.attach_core(core);
		// Its tavla wire is carried already — as `Shell::carry` leaves it — and
		// still dialing.
		let addr = format!("http://127.0.0.1:{port}");
		let cfg = conn::Config::at(addr, TAVLA_STREAM, false, false).unwrap();
		let dir = std::env::temp_dir()
			.join(format!("talebox_app_warm_wire_j_{}", std::process::id()));
		let journal = Journal::open(dir).unwrap();
		let (handle, _events) = conn::spawn_with(cfg, Some("a-token".into()), journal, None);
		shell.attach_secondary(TAVLA_STREAM, handle);
		// The wake: warm, and it must wait for the wire its look reads.
		assert!(shell.start_alone(Duration::from_secs(5)).await);
		let items = crate::notify::chat_items(&Arc::new(shell), &notify).await;
		assert_eq!(
			items.risen.len(),
			1,
			"the read answered, not Rooms::default()"
		);
		assert_eq!(items.risen[0].key, "c:2");
		assert_eq!(items.risen[0].who.as_deref(), Some("milo"));
	}

	#[test]
	fn the_tavla_mirror_is_a_family_leaf_of_its_own() {
		let dir = std::env::temp_dir()
			.join(format!("talebox_app_tavla_mirror_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		let store = Store::open(&dir).unwrap();
		let a = [7u8; 32];
		let b = [8u8; 32];
		assert!(paths::tavla_mirror_path(&store, Some(&a)).ends_with("tavla_mirror.json"));
		assert_ne!(
			paths::tavla_mirror_path(&store, Some(&a)),
			paths::tavla_mirror_path(&store, Some(&b)),
			"one family's mirror is not another's"
		);
		// The sidebar's cache is its own file, untouched
		assert_ne!(
			paths::tavla_mirror_path(&store, Some(&a)),
			paths::secondary_cache_path(&store, Some(&a), TAVLA_STREAM)
		);
		// Only a transcript resource is the mirror's business
		assert_eq!(conversation_id("conversations/room"), Some("room"));
		assert_eq!(conversation_id("conversations"), None);
		assert_eq!(conversation_id("conversations/"), None);
		assert_eq!(conversation_id("conversations/room/messages"), None);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **The bridge a page ask takes.** A tavla transcript answer is absorbed
	/// as it passes `cache_set_from_node_for`, and a page ask with an `around`
	/// is answered from the mirror — while a whole-view ask (no `around`) is
	/// left to the whole-file cache, and an anchor no run holds is a sentence.
	#[test]
	fn a_tavla_answer_is_absorbed_and_a_page_ask_comes_back_from_here() {
		let shell = shell("tavla_bridge");
		let transcript = serde_json::json!({
			"id": "room", "seq": 3, "title": "A chat",
			"effort": null, "effort_used": null, "head": "k2",
			"messages": [
				{"role":"user","author":"anna","name":"anna","content":"one","node":"k1","at":1},
				{"role":"user","author":"anna","name":"anna","content":"two","node":"k2","at":2},
			],
			"pending": null, "before": null, "has_before": false, "has_after": false,
		});
		// What the node sends on the wire: the transcript as a JSON string
		let wire = serde_json::to_string(&transcript.to_string()).unwrap();
		shell.cache_set_from_node_for(TAVLA_STREAM, "conversations/room", &wire);
		let page = shell
			.tavla_page("conversations/room", Some(r#"{"around":"k2","limit":2}"#))
			.unwrap()
			.expect("the mirror holds k2");
		let page: serde_json::Value = serde_json::from_str(&page).unwrap();
		assert_eq!(
			page["cached"], true,
			"the answer says the box did not give it"
		);
		assert_eq!(page["messages"].as_array().unwrap().len(), 2);
		assert_eq!(page["seq"], 3);
		// A whole-view ask is not a page ask: the whole-file cache answers it
		assert!(
			shell
				.tavla_page("conversations/room", None)
				.unwrap()
				.is_none()
		);
		// An anchor no run holds is a sentence, never a neighbouring page
		assert!(
			shell
				.tavla_page("conversations/room", Some(r#"{"around":"nope"}"#))
				.is_err()
		);
	}

	/// **A page never stands in the whole-file cache as the chat.** That cache is
	/// what a cold boot reads as the conversation, so an answer that is a page —
	/// a neighbour above it, or an edge that says the log continues — belongs to
	/// the mirror alone, while the whole view still lands there as it always did.
	#[test]
	fn a_page_is_never_written_into_the_whole_file_cache() {
		let shell = shell("tavla_page_cache");
		let whole = serde_json::json!({
			"id": "room", "seq": 3, "title": "A chat",
			"effort": null, "effort_used": null, "head": "k1",
			"messages": [
				{"role":"user","author":"anna","name":"anna","content":"the whole view","node":"k1","at":1},
			],
			"pending": null,
		});
		shell.cache_set_from_node_for(
			TAVLA_STREAM,
			"conversations/room",
			&serde_json::to_string(&whole.to_string()).unwrap(),
		);
		let held = shell
			.cached_for(TAVLA_STREAM, "conversations/room")
			.expect("a whole view is cached as before");
		assert!(held.contains("the whole view"));
		// A page of the same conversation: a neighbour above it, and history
		// below. It must not replace what the cache holds.
		let page = serde_json::json!({
			"id": "room", "seq": 4, "title": "A chat",
			"effort": null, "effort_used": null, "head": "k3",
			"messages": [
				{"role":"user","author":"anna","name":"anna","content":"a page","node":"k2","at":2},
			],
			"before": {"role":"user","author":"anna","name":"anna","content":"above","node":"k1","at":1},
			"has_before": true, "has_after": true, "pending": null,
		});
		shell.cache_set_from_node_for(
			TAVLA_STREAM,
			"conversations/room",
			&serde_json::to_string(&page.to_string()).unwrap(),
		);
		let held = shell
			.cached_for(TAVLA_STREAM, "conversations/room")
			.expect("the whole view is still there");
		assert!(!held.contains("a page"), "a page is not the chat");
		// The mirror took it all the same: the page is answered from here.
		assert!(
			shell
				.tavla_page("conversations/room", Some(r#"{"around":"k2"}"#))
				.is_ok()
		);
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
		// A test opens without the process's own lane: no ambient family.
		Shell::open_with(dir, family::Env::none())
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
		// What the node last said, and what the member typed offline. A create
		// is a **field patch** (`store.js`'s `actions.chunks.new`): the fields
		// are the whole of it, no base. The cache is written at queue time, so
		// the patch is already here
		shell.cache_set(
			"views/notes",
			r#"[{"id":"babab_dabab","modified":5,"value":"old"}]"#,
		);
		shell.cache_set(
			"chunks/kajad_dokot/patch",
			r#"{"title":"Fresh","body":"typed offline","parents":[]}"#,
		);
		shell.set_queue(1, vec!["chunks/kajad_dokot/patch".into()]);

		let rows: Vec<serde_json::Value> =
			serde_json::from_str(&shell.cached("views/notes").unwrap()).unwrap();
		assert_eq!(rows.len(), 2);
		// Prepended, the way the node sorts: newest first — and the row is the
		// patch's fields, the title as a prop and the body as its excerpt
		assert_eq!(rows[0]["id"], "kajad_dokot");
		assert_eq!(rows[0]["props"]["title"], "Fresh");
		assert_eq!(rows[0]["value"], "typed offline");
		assert_eq!(rows[1]["id"], "babab_dabab");

		// A pending *edit* of a listed note is not a second row, though it too
		// is a patch now — the fields a save sends, and the base it read them at
		shell.cache_set(
			"chunks/babab_dabab/patch",
			r#"{"title":"Old","body":"edited offline","parents":[],"base":"7"}"#,
		);
		shell.set_queue(2, vec![
			"chunks/kajad_dokot/patch".into(),
			"chunks/babab_dabab/patch".into(),
		]);
		let rows: Vec<serde_json::Value> =
			serde_json::from_str(&shell.cached("views/notes").unwrap()).unwrap();
		assert_eq!(rows.len(), 2);

		// No cached list at all: a queued patch still makes a row, because the
		// note exists the moment it's queued — and with nothing listed, both do
		shell.cache_remove("views/notes");
		let rows: Vec<serde_json::Value> =
			serde_json::from_str(&shell.cached("views/notes").unwrap()).unwrap();
		assert_eq!(rows.len(), 2, "both queued patches synthesize rows");
	}

	/// **A queued patch is what the editor reopens on.** Offline, a view read is
	/// answered from the mirror; the queue holds the edit at
	/// `chunks/<id>/patch`, a resource the read never touches — so the editor
	/// would open on the node's pre-edit fields, and a save from there
	/// coalesces onto the same patch (`client/src/journal.rs::Log::push_at`,
	/// newest wins) and silently replaces the queued edit. A read of
	/// `chunks/<id>` folds the patch's fields over the view's instead
	/// (`docs/offline.md`).
	///
	/// **The base stays the node's `value_hash`** — the version of record, which
	/// is what the next save is measured against. Hashing the patched text would
	/// name a version no note ever had: a refusal, or a phantom conflict copy,
	/// on every offline reopen.
	#[test]
	fn a_queued_patch_is_what_a_note_view_read_answers_with() {
		let shell = shell("patch_overlay");
		let id = "niloj_muruz";
		let view_of = |id: &str| {
			format!(
				r#"{{"id":"{id}","modified":7,"props":{{"title":"THINGS TO DO","ref":"things-to-do","parents":["babab_dabab"]}},"body":"- contact paper\n","value_hash":"8811"}}"#
			)
		};
		let view = view_of(id);
		shell.cache_set(&format!("chunks/{id}"), &view);

		// Nothing queued: the node's own view, byte for byte
		assert_eq!(
			shell.cached(&format!("chunks/{id}")).as_deref(),
			Some(view.as_str())
		);

		// The member typed offline, and the queue holds it: the fields an editor
		// opens on now, and the base it opens them at — a patch's `base` names the
		// version it was edited from, which is the node's `value_hash`
		let patch = r#"{"title":"THINGS TO DO!","body":"- contact paper\n- milk\n","parents":["babab_dabab","kajad_dokot"],"base":"8811"}"#;
		shell.cache_set(&format!("chunks/{id}/patch"), patch);
		shell.set_queue(1, vec![format!("chunks/{id}/patch")]);

		let read: serde_json::Value =
			serde_json::from_str(&shell.cached(&format!("chunks/{id}")).unwrap()).unwrap();
		assert_eq!(read["props"]["title"], "THINGS TO DO!");
		assert_eq!(read["body"], "- contact paper\n- milk\n");
		assert_eq!(
			read["props"]["parents"],
			serde_json::json!(["babab_dabab", "kajad_dokot"])
		);
		// What the node sent that a patch doesn't name is the node's still
		assert_eq!(read["props"]["ref"], "things-to-do");
		assert_eq!(read["modified"], 7);
		// **The node's version of record, not a hash of the patched text**
		assert_eq!(read["value_hash"], "8811");

		// …so a save made from what was read is exactly what is queued: the fields
		// the editor holds, and the base they were read at
		assert_eq!(resave(&read), patch, "nothing is lost by coalescing");

		// A note with no queued patch is untouched
		let other = view_of("kajad_dokot");
		shell.cache_set("chunks/kajad_dokot", &other);
		assert_eq!(
			shell.cached("chunks/kajad_dokot").as_deref(),
			Some(other.as_str())
		);

		// …and neither is one whose patch has *left* the queue: what landed is the
		// node's from then on, through the ordinary ack → refresh path
		shell.set_queue(0, vec![]);
		assert_eq!(
			shell.cached(&format!("chunks/{id}")).as_deref(),
			Some(view.as_str())
		);
	}

	/// `pages/fields.js::patch_of`'s shape: every field the editor holds, in the
	/// order a save sends them, then the base when the view names one.
	fn resave(view: &serde_json::Value) -> String {
		let field = |v: &serde_json::Value| serde_json::to_string(v).unwrap();
		format!(
			r#"{{"title":{},"body":{},"parents":{},"base":{}}}"#,
			field(&view["props"]["title"]),
			field(&view["body"]),
			field(&view["props"]["parents"]),
			field(&view["value_hash"]),
		)
	}

	/// **A cold start's card is the words this device typed.** The owner,
	/// offline: he edited a note twice and the card in Well kept the old words.
	/// The web's echo (`web/apps/chunk/owed.js`) only lives for the session that
	/// typed them; a restart has nothing but the journal, and the box's
	/// `views/notes` row still holds the pre-edit words. So the row a list read
	/// answers with is folded exactly as the note's own view is
	/// (`docs/offline.md`, "A card is the words this device typed").
	#[test]
	fn a_queued_patch_is_folded_over_the_listed_row_a_cold_start_reads() {
		let shell = shell("cold_start_card");
		let id = "niloj_muruz";
		// What the box last said: the old words, and the facts that are its own.
		shell.cache_set(
			"views/notes",
			r#"[{"id":"niloj_muruz","modified":7,"value":"- contact paper","body":"- contact paper\n","props":{"title":"THINGS TO DO"},"owner":"john","unread":true}]"#,
		);
		// What he typed offline, still in the journal, and no editor has opened
		// in this process to fold it anywhere else.
		shell.cache_set(
			&format!("chunks/{id}/patch"),
			r#"{"title":"THINGS TO DO!","body":"- contact paper\n- milk\n","access":[{"user":"ana","access":"Write"}],"base":"8811"}"#,
		);
		shell.set_queue(1, vec![format!("chunks/{id}/patch")]);

		let rows: Vec<serde_json::Value> =
			serde_json::from_str(&shell.cached("views/notes").unwrap()).unwrap();
		assert_eq!(rows.len(), 1, "a listed row, not a second one");
		assert_eq!(rows[0]["props"]["title"], "THINGS TO DO!");
		assert_eq!(rows[0]["body"], "- contact paper\n- milk\n");
		assert_eq!(
			rows[0]["props"]["access"],
			serde_json::json!([{"user": "ana", "access": "Write"}]),
			"a row's shares are the editor's own, from the same patch"
		);
		// **Only the fields are ours.** The age, the unread mark and the owner
		// stay the box's, and a row carries no version for the patch to touch.
		assert_eq!(rows[0]["modified"], 7);
		assert_eq!(rows[0]["unread"], true);
		assert_eq!(rows[0]["owner"], "john");

		// The queue drained: the row is the box's again.
		shell.set_queue(0, vec![]);
		let rows: Vec<serde_json::Value> =
			serde_json::from_str(&shell.cached("views/notes").unwrap()).unwrap();
		assert_eq!(rows[0]["props"]["title"], "THINGS TO DO");
	}

	/// **A well's child is a row too.** `views/well/<id>` is `[this note, its
	/// children]`, each child a `[view, children]` pair; the note's own read
	/// never reaches them and the socket that would repaint them is dead air
	/// offline. The journal's patch is folded wherever the tree keeps a row, and
	/// the well's shape — who is whose child — stays the box's.
	#[test]
	fn a_queued_patch_is_folded_over_a_well_child() {
		let shell = shell("cold_start_well");
		let child = "niloj_muruz";
		shell.cache_set(
			"views/well/babab_dabab",
			r#"[{"id":"babab_dabab","modified":5,"props":{"title":"Groceries"},"body":"milk\n","children":1,"unread":false},[[{"id":"niloj_muruz","modified":7,"props":{"title":"THINGS TO DO","parents":["babab_dabab"]},"body":"- contact paper\n","parents":1,"children":0,"unread":true,"owner":"john"},[]]]]"#,
		);
		shell.cache_set(
			&format!("chunks/{child}/patch"),
			r#"{"title":"THINGS TO DO!","body":"- contact paper\n- milk\n","base":"8811"}"#,
		);
		shell.set_queue(1, vec![format!("chunks/{child}/patch")]);

		let well: serde_json::Value =
			serde_json::from_str(&shell.cached("views/well/babab_dabab").unwrap()).unwrap();
		// The parent's card is the box's: nothing is queued for it.
		assert_eq!(well[0]["props"]["title"], "Groceries");
		// The child's is this device's words.
		assert_eq!(well[1][0][0]["props"]["title"], "THINGS TO DO!");
		assert_eq!(well[1][0][0]["body"], "- contact paper\n- milk\n");
		// …and its facts are still the box's.
		assert_eq!(well[1][0][0]["modified"], 7);
		assert_eq!(well[1][0][0]["unread"], true);
		assert_eq!(well[1][0][0]["parents"], 1);
		assert_eq!(well[1][0][0]["children"], 0);
		assert_eq!(well[1][0][0]["owner"], "john");
	}

	/// **`access` rides the fold like the other three fields.** A save that
	/// moves the shares is `{title, body, parents, access}`
	/// (`docs/offline.md`), so an offline reopen — and an editor's share picker,
	/// which reads names off these rows — must see the shares that save named,
	/// not the box's old ones. The view's `value_hash` and every prop the patch
	/// didn't name are still the box's.
	#[test]
	fn access_travels_with_the_fold() {
		let shell = shell("patch_access");
		let id = "niloj_muruz";
		let view = format!(
			r#"{{"id":"{id}","modified":7,"props":{{"title":"THINGS TO DO","ref":"things-to-do","parents":["babab_dabab"],"access":[{{"user":"ana","access":"Read"}}]}},"body":"- contact paper\n","value_hash":"8811"}}"#
		);
		shell.cache_set(&format!("chunks/{id}"), &view);
		let patch = r#"{"title":"THINGS TO DO","body":"- contact paper\n","parents":["babab_dabab"],"access":[{"user":"ana","access":"Write"},{"user":"public","access":"Read"}],"base":"8811"}"#;
		shell.cache_set(&format!("chunks/{id}/patch"), patch);
		shell.set_queue(1, vec![format!("chunks/{id}/patch")]);

		let read: serde_json::Value =
			serde_json::from_str(&shell.cached(&format!("chunks/{id}")).unwrap()).unwrap();
		assert_eq!(
			read["props"]["access"],
			serde_json::json!([
				{"user": "ana", "access": "Write"},
				{"user": "public", "access": "Read"},
			]),
			"the shares that save named are the ones the editor reopens on"
		);
		// …and what the patch doesn't name is the node's still.
		assert_eq!(read["props"]["ref"], "things-to-do");
		assert_eq!(read["value_hash"], "8811");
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
		let reopened = Shell::open_with(shell.data.clone(), family::Env::none());
		assert_eq!(reopened.deletes(), vec!["babab_dabab".to_owned()]);

		// The box answered: the id leaves the queue, and the file with it
		shell.confirm_deletes(&["babab_dabab".to_owned()]);
		assert!(shell.deletes().is_empty());
		assert!(!paths::deletes_path(&shell.store, shell.active_root().as_ref()).exists());
	}

	/// **A reply typed into a bubble waits in the outbox** until the box has
	/// heard it — the durable, per-device queue a phone with no wire leans on
	/// (docs/notifications.md, "Reply"). The same shape the delete queue keeps:
	/// deduped by its own key, counted as a pending write, and gone with its
	/// file the moment the box answers.
	#[test]
	fn a_reply_waits_in_the_outbox_until_the_box_has_it() {
		let shell = shell("outbox");
		let out = Outgoing {
			room: "babab_dabab".to_owned(),
			text: "see you at six".to_owned(),
			client_id: "kabab_dabad".to_owned(),
		};
		shell.queue_reply(&out).unwrap();
		// …twice is once: the queue is deduped by the id the device minted for
		// the message, so a retry never lands twice.
		shell.queue_reply(&out).unwrap();
		assert_eq!(shell.outbox(), vec![out.clone()]);

		// Counted like any other pending write, under the room it will land in
		let pending = shell.pending();
		assert_eq!(pending.count, 1);
		assert!(
			pending
				.resources
				.contains(&"conversations/babab_dabab/messages".to_owned())
		);

		// The queue survives a restart: outbox.json is beside the journal
		let reopened = Shell::open_with(shell.data.clone(), family::Env::none());
		assert_eq!(reopened.outbox(), vec![out.clone()]);

		// The box answered: the entry leaves the queue, and the file with it
		shell.confirm_reply("kabab_dabad");
		assert!(shell.outbox().is_empty());
		assert!(!paths::outbox_path(&shell.store, shell.active_root().as_ref()).exists());
	}

	/// **One bad outbox entry does not cost the rest.** A torn file
	/// can no longer come from [`crate::core::paths::write_outbox`] — the house
	/// write is a `tmp` + rename — but a complete entry the shape no longer
	/// matches (an older build, a hand edit) must not read as an empty queue: the
	/// member's other words stay, and the read names how many did not
	/// (`paths::read_leaf`).
	#[test]
	fn one_bad_outbox_entry_does_not_take_the_good_ones() {
		let shell = shell("outbox_shape");
		let path = paths::outbox_path(&shell.store, shell.active_root().as_ref());
		std::fs::write(
			&path,
			r#"[{"room":"r","text":"hi","client_id":"k"},{"room":"r"}]"#,
		)
		.unwrap();
		let reopened = Shell::open_with(shell.data.clone(), family::Env::none());
		let out = reopened.outbox();
		assert_eq!(out.len(), 1, "the entry that matches the shape is kept");
		assert_eq!(out[0].text, "hi");
	}

	/// **A reply the disk would not keep is refused, not promised.** A word
	/// `write_outbox` could not make durable must not answer `""` ("queued"):
	/// nothing was kept, so `wake::reply` answers the reason and the member hears
	/// it (`Bubbles.kt`'s `Notices.failed`) — the one silence this app will not
	/// keep.
	#[test]
	fn a_reply_the_disk_would_not_keep_is_refused() {
		let shell = shell("outbox_nowhere");
		let path = paths::outbox_path(&shell.store, shell.active_root().as_ref());
		// A directory where the house write's `tmp` goes: `File::create` cannot
		// make it, so the write fails without a read-only dir or a port.
		let mut name = path.file_name().unwrap().to_os_string();
		name.push(".tmp");
		std::fs::create_dir_all(path.with_file_name(name)).unwrap();
		let out = Outgoing {
			room: "r".to_owned(),
			text: "hi".to_owned(),
			client_id: "k".to_owned(),
		};
		assert!(
			shell.queue_reply(&out).is_err(),
			"the disk refused it, and the caller hears"
		);
		assert!(
			shell.outbox().is_empty(),
			"nothing lingers that the file never held"
		);
	}

	#[test]
	fn search_walks_the_mirror_newest_first() {
		let shell = shell("search");
		// A view's **fields** are the words a mirror holds (`props.title`, and
		// the `body` the view carries whole) — the same two the node's own
		// search covers (`slepau/chunk/src/ends.rs`)
		shell.cache_set(
			"chunks/babab_dabab",
			r#"{"id":"babab_dabab","modified":10,"props":{"title":"Grocery list"},"body":"milk, eggs"}"#,
		);
		shell.cache_set(
			"chunks/kajad_dokot",
			r#"{"id":"kajad_dokot","modified":20,"props":{"title":"Deliveries"},"body":"MILK delivery friday"}"#,
		);
		// A whole value is here too (a base chain, the raw editor's), and its
		// text says the term twice — but text is not walked, so it is not a hit
		shell.cache_set(
			"chunks/lusab_babad",
			r#"{"id":"lusab_babad","props":{"title":"Nothing"},"body":"nothing here"}"#,
		);
		shell.cache_set(
			"chunks/lusab_babad/value",
			"# Nothing\n\nmilk, and milk again\n",
		);

		// Case-insensitive, newest first
		let rows = shell.search_cached(" milk ");
		assert_eq!(
			rows.len(),
			2,
			"the two whose fields answer, never the raw text"
		);
		assert_eq!(rows[0]["id"], "kajad_dokot");
		assert_eq!(rows[1]["id"], "babab_dabab");

		// A title is a field too, and it answers on its own
		let rows = shell.search_cached("grocery");
		assert_eq!(rows.len(), 1);
		assert_eq!(rows[0]["id"], "babab_dabab");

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
