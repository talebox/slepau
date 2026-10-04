//! What the webview may ask the core for.
//!
//! Everything here is deliberately small: the bridge in `app/src/bridge.js`
//! is the only caller, and it does no thinking of its own.

use std::sync::Arc;

use client::{
	proto::{self, MessageType, SocketMessage},
	secret::TokenStore,
};
use log::{debug, error, info, warn};
use serde::Serialize;
use tauri::{AppHandle, Runtime, State};

use crate::{
	core::{self, FamilyEntry, FamilyInfo, Pending, Shell},
	http::{self, HttpReply, HttpRequest, NO_FAMILY},
};

/// The family this shell holds: its key, its name, its first box, and
/// whether we hold a token for it.
#[tauri::command]
pub fn family_get(shell: State<'_, Arc<Shell>>) -> FamilyInfo { shell.family_info() }

/// First run, or a move to another family: a root key (64 hex), the invite
/// blob `{root, secret?, at}`, or the box's pair link
/// `https://<box>/pair?r=<hex>&a=<address>`. Walks the boot ladder, switches
/// the shell over and restarts the core; a failure leaves the old family
/// running as if we were never asked.
#[tauri::command]
pub async fn family_set<R: Runtime>(
	app: AppHandle<R>,
	shell: State<'_, Arc<Shell>>,
	spec: String,
) -> Result<FamilyInfo, String> {
	let shell = shell.inner().clone();
	info!("Setting the shell's family from what was pasted.");
	shell.set_family(&app, &spec).await
}

/// What this install holds: one row per family, display order, the running
/// one marked — the identity card's switcher reads it.
#[tauri::command]
pub fn families(shell: State<'_, Arc<Shell>>) -> Vec<FamilyEntry> { shell.families() }

/// Moves to another family this install already holds. The same boot ladder
/// as `family_set`, from the key alone: the cached record is the road, so a
/// switch works offline. A failure leaves the old family running as if we
/// were never asked.
#[tauri::command]
pub async fn family_switch<R: Runtime>(
	app: AppHandle<R>,
	shell: State<'_, Arc<Shell>>,
	root: String,
) -> Result<FamilyInfo, String> {
	let shell = shell.inner().clone();
	info!("Switching to another family this shell holds.");
	shell.set_family(&app, &root).await
}

/// Forgets the token. Called by the shell's own sign-out button; a
/// logout from inside a bundled SPA goes through the bridge's `fetch` and
/// is captured by `http::forward` instead.
#[tauri::command]
pub fn logout(shell: State<'_, Arc<Shell>>) -> FamilyInfo {
	shell.token().clear().ok();
	// Signed out is the truth now; the cached claims must not outlive it
	shell.cache_remove(http::WHOAMI);
	for handle in shell.handles() {
		handle.set_token(None);
	}
	shell.family_info()
}

/// The webview's `console.*` (and its uncaught errors), printed by the core.
///
/// WebKitGTK and Android's WebView keep console output to themselves, so a
/// bug that only happens in the webview is invisible from the terminal that
/// started the app — and on a phone there is no terminal to open devtools in
/// at all. `bridge.js` still calls the real console first, so devtools loses
/// nothing; this only adds a copy to the log everything else writes to.
///
/// `target: "webview"` so `LOG_LEVEL=warn,webview=debug` (and its inverse)
/// work the way env_logger's filters already do.
#[tauri::command]
pub fn log(level: String, message: String) {
	match level.as_str() {
		"error" => error!(target: "webview", "{message}"),
		"warn" => warn!(target: "webview", "{message}"),
		"debug" => debug!(target: "webview", "{message}"),
		_ => info!(target: "webview", "{message}"),
	}
}

/// What `SocketDB.send` produced, dispatched the way that service's socket
/// would: a write goes to the journal, a read goes to the box (with the
/// cache as the answer of last resort).
///
/// `stream` names which connection the message belongs on — the app
/// carries chunk's, kurji's and tavla's, and a page holds a `SocketDB` for
/// each. All of them number their request ids from 1, so the stream is the
/// only thing that keeps one from answering another's questions.
#[tauri::command]
pub async fn socket_send<R: Runtime>(
	app: AppHandle<R>,
	shell: State<'_, Arc<Shell>>,
	text: String,
	stream: Option<String>,
) -> Result<(), String> {
	let shell = shell.inner().clone();
	let stream = stream.unwrap_or_else(|| core::STREAM.to_owned());
	let Some(m) = proto::from_text(&text) else {
		return Err(format!("The shell couldn't read '{text}' as a message"));
	};
	// Only chunk has socket writes. kurji's are uploads — a POST through the
	// bridge's `fetch` (see `http::queue_upload`) — and tavla's are doors
	// (PATCH/DELETE through the same `fetch`).
	let is_write = !core::is_secondary(&stream) && core::is_write(&m);
	debug!(
		"Webview → {stream} {} ({}).",
		m.resource,
		if is_write { "write" } else { "read" }
	);
	if is_write {
		let value = m.value.unwrap_or_default();
		let base = m.base.or_else(|| shell.base_for(&m.resource));
		// Answered by the journal, not by the send: `queue` waits on
		// `Handle::write_journaled`, so this Ok means the line is in the
		// journal and this Err is the reason it isn't — a write with no
		// journal to land in included. The grey check (the pending event)
		// tells the truth about the drain.
		let queued = queue(&shell, &m.resource, &value, base.as_deref()).await;
		if let Some(id) = m.id {
			// The shape chunk answers a write with: Ok, no value
			reply(&app, &stream, id, m.resource, queued.map(|()| None));
		}
		return Ok(());
	}

	let answer = read(&shell, &stream, &m.resource, m.value.as_deref()).await;
	let Some(id) = m.id else {
		// Fire-and-forget: the app wants the value on its subscription, not
		// a reply. Mirror the node's broadcast shape (no id, no type).
		if let Ok(Some(value)) = answer {
			core::emit_socket(
				&app,
				&stream,
				&proto::to_text(&SocketMessage {
					resource: m.resource,
					value: Some(value),
					..Default::default()
				}),
			);
		}
		return Ok(());
	};
	reply(&app, &stream, id, m.resource, answer);
	Ok(())
}

/// Answers the webview in the node's own wire shape — built out of
/// `SocketMessage` rather than by hand, so `id`/`type`/`value` are omitted
/// exactly where the node omits them (`SocketDB` reads the difference: a
/// missing `value` leaves a subscription alone, a `null` one clears it).
fn reply<R: Runtime>(
	app: &AppHandle<R>,
	stream: &str,
	id: usize,
	resource: String,
	answer: Result<Option<String>, String>,
) {
	let (_type, value) = match answer {
		Ok(value) => (MessageType::Ok, value),
		// Error values arrive JSON-encoded, the way `common::socket` sends
		// them and `conn` reads them back
		Err(reason) => (
			MessageType::Error,
			Some(serde_json::to_string(&reason).unwrap_or(reason)),
		),
	};
	let out = SocketMessage {
		id: Some(id),
		_type: Some(_type),
		resource,
		value,
		..Default::default()
	};
	core::emit_socket(app, stream, &proto::to_text(&out));
}

/// Queues a write explicitly, `base` and all, and answers with the journal's
/// own answer: Ok once `Handle::write_journaled` has the entry, else the
/// reason it wouldn't take it. `socket_send` is the path the SPAs take; this
/// one exists for anything that knows it is journaling.
///
/// The op id the journal answers with is dropped: nothing that opens this
/// door names one (`socket_send`'s caller hears its op on the acked event).
#[tauri::command]
pub async fn write(
	shell: State<'_, Arc<Shell>>,
	resource: String,
	value: String,
	base: Option<String>,
) -> Result<(), String> {
	let shell = shell.inner().clone();
	let base = base.or_else(|| shell.base_for(&resource));
	queue(&shell, &resource, &value, base.as_deref()).await
}

/// A read, answered by a box when one answers and by the cache when not.
#[tauri::command]
pub async fn request(
	shell: State<'_, Arc<Shell>>,
	resource: String,
	value: Option<String>,
) -> Result<Option<String>, String> {
	let shell = shell.inner().clone();
	read(&shell, core::STREAM, &resource, value.as_deref()).await
}

#[tauri::command]
pub fn pending(shell: State<'_, Arc<Shell>>) -> Pending { shell.pending() }

/// Canonical-as-of-last-sync with our own queued writes on top.
#[tauri::command]
pub fn cached(shell: State<'_, Arc<Shell>>, resource: String) -> Option<String> {
	shell.cached(&resource)
}

/// The transport shim behind the bridge's `fetch`: one HTTP request to the
/// family's boxes, with the core's cookie on it.
#[tauri::command]
pub async fn http_fetch<R: Runtime>(
	app: AppHandle<R>,
	shell: State<'_, Arc<Shell>>,
	request: HttpRequest,
) -> Result<HttpReply, String> {
	let shell = shell.inner().clone();
	http::forward(&app, &shell, request).await
}

/// Saves a file from the node where the member chooses.
///
/// The bridge intercepts the `a[download]` tap (wry drops it on the floor
/// on Android — no download listener exists at all at these versions) and
/// this does what the browser would have: fetch the bytes with the core's
/// cookie — the token never enters the webview — offer the save sheet
/// (SAF's `content://` on Android, a plain path on desktop), write them.
/// A cancelled sheet is a quiet Ok: the member changed their mind, and
/// nothing went wrong.
#[tauri::command]
pub async fn download<R: Runtime>(
	app: AppHandle<R>,
	shell: State<'_, Arc<Shell>>,
	url: String,
	name: Option<String>,
) -> Result<(), String> {
	use tauri_plugin_dialog::DialogExt;
	use tauri_plugin_fs::FsExt;
	let shell = shell.inner().clone();
	let reply =
		http::fetch_bytes(&shell, reqwest::Method::GET, &url, Vec::new(), Vec::new()).await?;
	if !(200..300).contains(&reply.status) {
		return Err(format!("The node answered {} for that file", reply.status));
	}
	let name = name
		.filter(|n| !n.is_empty())
		.unwrap_or_else(|| http::filename_of(&url));
	// The dialog answers on its own thread; a oneshot carries the choice back
	let (tx, rx) = tokio::sync::oneshot::channel();
	app
		.dialog()
		.file()
		.set_file_name(name.as_str())
		.save_file(move |path| {
			tx.send(path).ok();
		});
	let Ok(Some(path)) = rx.await else {
		debug!("The save sheet was closed; nothing written.");
		return Ok(());
	};
	// The fs plugin's open, not std's: it resolves Android's `content://`
	// URIs, and is a plain path everywhere else
	let mut opts = tauri_plugin_fs::OpenOptions::new();
	opts.write(true).create(true).truncate(true);
	let mut file = app
		.fs()
		.open(path, opts)
		.map_err(|err| format!("Couldn't open that spot to write: {err}"))?;
	std::io::Write::write_all(&mut file, &reply.body)
		.map_err(|err| format!("Couldn't finish saving {name}: {err}"))?;
	info!("Saved {name} ({} bytes).", reply.body.len());
	Ok(())
}

/// What the shell's own screen shows while it waits: family, token, queue.
#[derive(Serialize)]
pub struct ShellState {
	pub family: FamilyInfo,
	pub pending: Pending,
	pub version: &'static str,
	/// The triple this build was compiled for (build.rs bakes it in) — how
	/// the update strip picks its own artifact out of a release document.
	pub target: &'static str,
	/// This device's short name (`babab-dabab`), the one every entry it
	/// queues is signed under. A label to read out loud when two phones
	/// disagree about who wrote something — never a credential.
	pub device: String,
	/// Does this device have a code scanner the shell may open
	/// (`scan_available`)? Where it doesn't, the shell draws no Scan button
	/// rather than one that can't do anything.
	pub scan: bool,
}

#[tauri::command]
pub fn shell_state(shell: State<'_, Arc<Shell>>) -> ShellState {
	ShellState {
		family: shell.family_info(),
		pending: shell.pending(),
		version: env!("CARGO_PKG_VERSION"),
		target: env!("APP_TARGET"),
		device: shell.device().id(),
		scan: scan_available(),
	}
}

/// Does this device have a code scanner the app may open?
///
/// Android does: the app's own camera and ML Kit's bundled, on-device
/// detector, reached through the app's `Scanner` Kotlin plugin. Everywhere
/// else there is none — a desktop webcam is not this road — so the shell
/// offers no button at all rather than one that silently does nothing
/// (`shell_state.scan`).
fn scan_available() -> bool { cfg!(target_os = "android") }

/// The platform's own code scanner, one string back — the same thing the
/// first-run field takes, so the human sees what the camera saw before
/// Continue.
///
/// Android opens the app's own camera (`QrScanActivity.kt`, CameraX) and
/// reads frames with ML Kit's *bundled* barcode detector
/// (`com.google.mlkit:barcode-scanning`, model linked into this APK,
/// inference on-device): no Play services *app* is needed, because the
/// scanning never leaves this process. A denied camera, or a phone with
/// none, is refused in a sentence, not with a dead button. Everywhere else
/// there is no button (`scan_available`) and this door answers with a
/// sentence too. `Ok(None)` is the member backing out.
///
/// Nothing here dials the network or touches the family: it hands the string
/// to the shell, which fills the field, and `family_set` still walks the
/// ladder when Continue is pressed.
#[tauri::command]
pub async fn scan<R: Runtime>(app: AppHandle<R>) -> Result<Option<String>, String> {
	platform_scan(&app).await
}

#[cfg(target_os = "android")]
async fn platform_scan<R: Runtime>(app: &AppHandle<R>) -> Result<Option<String>, String> {
	use tauri::Manager;

	#[derive(serde::Deserialize)]
	struct Scanned {
		#[serde(default)]
		value: Option<String>,
	}
	let scanner = app.state::<tauri::plugin::PluginHandle<R>>();
	let scanned: Scanned = scanner
		.run_mobile_plugin_async("scan", ())
		.await
		.map_err(|err| err.to_string())?;
	Ok(scanned.value)
}

#[cfg(not(target_os = "android"))]
async fn platform_scan<R: Runtime>(
	_app: &AppHandle<R>,
) -> Result<Option<String>, String> {
	Err(NO_SCANNER.to_owned())
}

/// What the shell would show if it ever asked a device with no scanner: a
/// sentence that names the road that does work, never a silent nothing.
#[cfg(not(target_os = "android"))]
const NO_SCANNER: &str = "This device has no code scanner — paste the invite link, the blob, or the family key \
	 instead.";

/// Journals a write and mirrors it into the cache, so reopening the app
/// offline shows what the member typed and not what the box last said.
///
/// **The answer is the journal's own.** `Handle::write_journaled` answers
/// once the line is in the journal (the op id) or refuses with the reason;
/// `Handle::write` would answer on the mpsc send instead, and a persist that
/// then failed would arrive only later, as `Event::Refused`
/// (`talebox://refused`) — and a kill between the Ok and the append takes a
/// write somebody was told was saved.
///
/// The cache is written first and either way: it is what the screen shows
/// while the write waits to drain, never a claim about where the write is.
///
/// No core means no journal: the write has nowhere durable to land, and an
/// Ok (or a cache entry the unset family would bequeath to whichever family
/// is set next) would be a lie.
async fn queue(
	shell: &Shell,
	resource: &str,
	value: &str,
	base: Option<&str>,
) -> Result<(), String> {
	let Some(handle) = shell.handle() else {
		return Err(NO_FAMILY.into());
	};
	shell.cache_set(resource, value);
	handle.write_journaled(resource, value, base).await?;
	Ok(())
}

/// The node first, the cache second. Offline is not an error for a read the
/// cache can answer — that's the whole point of having one.
///
/// Each stream reads its own cache: resource names are per service
/// (`user` and `views/…` exist on both chunk and media), so one map for
/// two connections would answer each with the other's values — which is
/// why media has its own namespace rather than none (docs/offline.md).
async fn read(
	shell: &Shell,
	stream: &str,
	resource: &str,
	value: Option<&str>,
) -> Result<Option<String>, String> {
	let handle = shell.handle_for(stream);
	let live = match &handle {
		Some(handle) => handle.request(resource, value).await,
		None => Err(NO_FAMILY.to_owned()),
	};
	match live {
		Ok(Some(v)) => {
			shell.cache_set_from_node_for(stream, resource, &v);
			Ok(Some(v))
		},
		Ok(None) => Ok(None),
		Err(reason) => {
			// A page ask the box couldn't answer is the mirror's to answer —
			// and the mirror's failure is a sentence, never a neighbouring
			// page or a whole view dressed as the window that was asked for.
			if unreachable(&reason)
				&& stream == core::TAVLA_STREAM
				&& let Some(page) = shell.tavla_page(resource, value)?
			{
				debug!("{resource} came from the tavla mirror ({reason}).");
				return Ok(Some(page));
			}
			match shell
				.cached_for(stream, resource)
				.filter(|_| unreachable(&reason))
			{
				Some(v) => {
					debug!("{resource} came from the cache ({reason}).");
					Ok(Some(v))
				},
				// What the node actually said (NotFound, AuthError, …) is news,
				// and a stale cached value would be us inventing an answer
				None => Err(reason),
			}
		},
	}
}

/// Did the read fail because there was nobody to ask, rather than because the
/// box answered? Only the first kind may be served from the cache. These are
/// `conn`'s own words for "nobody to ask", plus our own no-family sentence.
fn unreachable(reason: &str) -> bool {
	matches!(
		reason,
		"Offline" | "Signed out" | "Request timed out" | "Core stopped" | NO_FAMILY
	)
}

#[cfg(test)]
mod tests {
	use std::path::PathBuf;

	use client::{conn, journal::Journal};

	use super::*;

	/// The scan door is the phone's alone: this build has none, so the shell
	/// is told so (`ShellState::scan`) and draws no button to fail — and if
	/// the door is reached anyway, it points at the road that works.
	#[cfg(not(target_os = "android"))]
	#[test]
	fn a_device_with_no_scanner_is_offered_no_button() {
		assert!(!scan_available());
		assert!(NO_SCANNER.contains("paste the invite link"), "{NO_SCANNER}");
		assert!(NO_SCANNER.contains("the family key"), "{NO_SCANNER}");
	}

	/// A `Shell` with a core on it and no box to reach: the `conn` task
	/// journals what it is handed whether or not anybody answers, which is
	/// what "offline is not an error" means. Answers the journal's directory
	/// too, so a cell can read the line back off the disk.
	async fn shell_with_core(name: &str, quota: Option<u64>) -> (Shell, PathBuf) {
		let dir =
			std::env::temp_dir().join(format!("talebox_app_{name}_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		std::fs::create_dir_all(&dir).unwrap();
		let journal_dir = dir.join("journal");
		let mut journal = Journal::open(&journal_dir).unwrap();
		if let Some(bytes) = quota {
			journal = journal.with_quota(bytes);
		}
		// A box that isn't there: loopback refuses at once, and `dial` keeps
		// taking commands while it tries.
		let cfg = conn::Config::at("http://127.0.0.1:9", core::STREAM, false, true).unwrap();
		let (handle, _events) = conn::spawn_with(cfg, None, journal, None);
		let shell = Shell::open_bare(dir.clone());
		shell.attach_core(handle);
		(shell, journal_dir)
	}

	/// **An `Ok` from a write door is the journal's own `Ok`.** `socket_send`
	/// answers the webview on the strength of a write and `write` answers its
	/// caller, both through `queue` — which waits on
	/// `Handle::write_journaled`. So at the moment the door says Ok the line
	/// is on the disk. `Handle::write`'s fire-and-forget send cannot say that:
	/// its append happens later, and a kill in between takes a write the
	/// member was told was saved.
	#[tokio::test]
	async fn a_write_door_says_ok_only_once_the_journal_has_it() {
		let (shell, journal_dir) = shell_with_core("door_journaled", None).await;
		let note = "chunks/niloj_muruz/value";
		queue(&shell, note, "# Mine\n\ntyped offline", None)
			.await
			.unwrap();
		// Read back off the disk rather than out of the running journal: what
		// the door answered above is worth something only if it is there.
		let on_disk = Journal::open(&journal_dir).unwrap();
		assert_eq!(
			on_disk.pending_count(),
			1,
			"the door's Ok has the journal behind it"
		);
		assert_eq!(on_disk.pending_resources(), vec![note.to_owned()]);
		// And the member is not made to wait for the journal to answer before
		// they see what they typed: the cache is written either way.
		assert_eq!(
			shell.cached(note).as_deref(),
			Some("# Mine\n\ntyped offline")
		);
	}

	/// A journal that won't take the write is what the door answers with — its
	/// reason, not a cheerful `Ok` and a `refused` event no store listens for.
	/// `with_quota(0)` is a queue with room for nothing: `Log::push_at` refuses
	/// rather than evict a write of ours.
	#[tokio::test]
	async fn a_journal_that_refuses_the_write_is_what_the_door_answers() {
		let (shell, _journal) = shell_with_core("door_refused", Some(0)).await;
		let reason = queue(&shell, "chunks/niloj_muruz/value", "typed", None)
			.await
			.expect_err("a journal that can take nothing is not an Ok");
		assert!(reason.contains("Couldn't save the write"), "{reason}");
		assert!(reason.contains("queue is full"), "{reason}");
	}

	#[test]
	fn only_a_missing_family_lets_the_cache_answer() {
		// `conn`'s words for "nobody to ask"
		for reason in [
			"Offline",
			"Signed out",
			"Request timed out",
			"Core stopped",
			NO_FAMILY,
		] {
			assert!(unreachable(reason), "{reason} means nobody answered");
		}
		// The box's own words are news, not a reason to serve a stale value
		for reason in ["NotFound", "AuthError", "IdTaken", ""] {
			assert!(!unreachable(reason), "{reason} is the box speaking");
		}
	}

	#[test]
	fn an_error_reply_carries_the_reason_the_way_the_node_would() {
		// `common::socket` JSON-encodes error values; `conn::unquote` undoes
		// it, and so does SocketDB's JSON.parse
		let encoded = serde_json::to_string("NotFound").unwrap();
		assert_eq!(encoded, "\"NotFound\"");
		let out = SocketMessage {
			id: Some(7),
			_type: Some(MessageType::Error),
			resource: "chunks/babab_dabab/value".into(),
			value: Some(encoded),
			..Default::default()
		};
		assert_eq!(
			proto::to_text(&out),
			r#"{"id":7,"type":"Err","resource":"chunks/babab_dabab/value","value":"\"NotFound\""}"#
		);
		// A write's ack: Ok, resource echoed, no value at all — so nothing
		// overwrites the subscription the editor is holding
		let ack = SocketMessage {
			id: Some(8),
			_type: Some(MessageType::Ok),
			resource: "chunks/babab_dabab/value".into(),
			..Default::default()
		};
		assert_eq!(
			proto::to_text(&ack),
			r#"{"id":8,"type":"Ok","resource":"chunks/babab_dabab/value"}"#
		);
	}
}
