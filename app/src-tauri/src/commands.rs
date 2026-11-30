//! What the webview may ask the core for.
//!
//! Everything here is deliberately small: the bridge in `app/src/bridge.js`
//! is the only caller, and it does no thinking of its own.

use std::{path::PathBuf, sync::Arc};

use base64::{Engine, engine::general_purpose::STANDARD as BASE64};
use client::{
	MutexRecover,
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
/// one marked — the account page's switcher reads it.
#[tauri::command]
pub fn families(shell: State<'_, Arc<Shell>>) -> Vec<FamilyEntry> { shell.families() }

/// **The boxes in this house** (`docs/vidni.md` §7.9) — what an install that
/// knows no family asks the network before it asks a person to paste.
///
/// One probe out, answers collected for a second and a bit, and a list shaped
/// for the first-run screen ([`core::discover`]). It **grants nothing**: the
/// caller still hands the picked row to `family_set` as `{root, at}`, exactly
/// as a pasted invite link would, and admission is a pairing code and a hand's
/// signature after that. Empty is an honest answer, not a failure.
#[tauri::command]
pub async fn nearby() -> Vec<core::Nearby> { core::discover::nearby().await }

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

#[tauri::command]
pub fn pending(shell: State<'_, Arc<Shell>>) -> Pending { shell.pending() }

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
/// The one door the app's own downloads end in. The bridge intercepts an
/// `a[download]` tap (`bridge.js`), and Android's WebView hands back the
/// downloads no click explains (`Downloads.kt`) — wry itself does nothing
/// with either on a phone. So this does what the browser would have: fetch
/// the bytes with the core's cookie — the token never enters the webview —
/// offer the save sheet (SAF's `content://` on Android, a plain path on
/// desktop), write them. On Android the sheet can name **Downloads** among
/// its folders, which is where a person looks for a file the app saved.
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
	// What the sheet answered, kept for the rescan below — `open` takes it.
	// On Android that is the document's own `content://` URI.
	#[cfg(target_os = "android")]
	let document = path.to_string();
	let mut file = app
		.fs()
		.open(path, opts)
		.map_err(|err| format!("Couldn't open that spot to write: {err}"))?;
	std::io::Write::write_all(&mut file, &reply.body)
		.map_err(|err| format!("Couldn't finish saving {name}: {err}"))?;
	// Closed before anyone else looks: a rescan reads the file, and a
	// descriptor this process still holds is not what the provider records.
	drop(file);
	info!("Saved {name} ({} bytes).", reply.body.len());
	// **The bytes are on disk; the row is not.** A SAF document carries the
	// provider's own size, written when the sheet made it, and a file closed
	// by another process makes no provider look again — Files, Downloads, the
	// gallery and Recents would keep reading the 0 (`Media.kt`).
	#[cfg(target_os = "android")]
	rescan(&app, &document).await;
	Ok(())
}

/// The app's own Android media plugin (`Media.kt`), in a wrapper of its own:
/// `tauri::plugin::PluginHandle` is one state per type, and the scanner
/// already holds that slot.
#[cfg(target_os = "android")]
pub struct Media(pub tauri::plugin::PluginHandle<tauri::Wry>);

/// Ask the system to look at a document this process just wrote.
///
/// The scan belongs *after* the drop — it reads the file — and the three
/// roads it can take are Kotlin's to choose, not Rust's. A refusal is logged
/// and never fails the save: the file is on disk either way, and a rescan is
/// the system's to refuse. Success is said at `info`, beside the `Saved`
/// line, because both are the witness of a phone reading
/// (`adb logcat -s Talebox`) and a device runs no logger below it.
#[cfg(target_os = "android")]
async fn rescan<R: Runtime>(app: &AppHandle<R>, uri: &str) {
	use tauri::Manager;

	#[derive(serde::Serialize)]
	struct ScanFile<'a> {
		uri: &'a str,
	}
	let plugin = app.state::<Media>();
	match plugin
		.0
		.run_mobile_plugin_async::<()>("scan_file", ScanFile { uri })
		.await
	{
		Ok(()) => info!("Asked the system to rescan {uri}."),
		Err(err) => warn!("Saved the file, but couldn't ask for a rescan: {err}"),
	}
}

/// The phone's media notification (`NowPlaying.kt`), in a wrapper of its own:
/// `PluginHandle` is one state per type, and the scanner and the media scanner
/// already hold theirs.
#[cfg(target_os = "android")]
pub struct NowPlaying(pub tauri::plugin::PluginHandle<tauri::Wry>);

/// The device's own hardware answer (`Vidni.kt`): `UiModeManager`'s mode and
/// `FEATURE_TOUCHSCREEN`. One state per plugin type, as above.
#[cfg(target_os = "android")]
pub struct Vidni(pub tauri::plugin::PluginHandle<tauri::Wry>);

/// One sound, as the phone's own player draws it — `Playing.kt`'s
/// `PlayingArgs`, field for field.
///
/// Not one word here is composed: the page already tells
/// `navigator.mediaSession` all of it — and **the sound is the room's, not one
/// element's**: `web/common/stores/card.js::card_of` folds the bar while a
/// screen stands and the hand's own element when none does. The Android
/// WebView's Chromium has no media-session surface to hear it. This is that
/// half, carried across the door.
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Playing {
	/// The item's identity — the record, or the `src` when a body names no
	/// record. The same key updates the card in place; a new one resets the
	/// session.
	pub key: String,
	pub title: String,
	pub artist: String,
	pub album: String,
	/// An absolute URL the Kotlin side fetches with no credential, or "" — the
	/// page composes it (`stores/bridge.ts`), from the shell's credential-free
	/// origin when it has one, and "" when it has none.
	pub artwork: String,
	pub playing: bool,
	/// Seconds.
	pub position: f64,
	pub duration: f64,
	/// **May the card's ⏮ act?** — a session's previous item, a film's −10 s, or
	/// this sound's own start; the page's fold decides (`web/common/stores/card.js`),
	/// so a notification draws no dead button. Absent means `true`: the pair of
	/// arrows every card drew before the field existed (an old page, a new shell).
	#[serde(default = "on")]
	pub can_prev: bool,
	/// …and its ⏭ — a session's next item, a film's +10 s, and never a lone
	/// sound's. Absent means `true`, as above.
	#[serde(default = "on")]
	pub can_next: bool,
}

/// The default for a capability the page did not name (`Playing::can_prev`,
/// `Playing::can_next`): **`true`**, because the card's arrows are older than
/// the field and an absent one must not take a working button away.
fn on() -> bool { true }

/// The sound the page is holding, said to the phone's notification.
///
/// Android draws it (`NowPlaying.kt`: one `MediaSession` and the media card
/// standing for it, plus the foreground service that keeps the process
/// playing). Everywhere else this is silence — a browser already turns
/// `navigator.mediaSession` into the very same thing, and a desktop shell has
/// no business inventing a second.
#[tauri::command]
pub async fn now_playing<R: Runtime>(
	app: AppHandle<R>,
	args: Playing,
) -> Result<(), String> {
	show_playing(&app, args).await
}

/// The sound is over — stopped by the page, or played to its end. The card
/// comes down and the session is let go.
#[tauri::command]
pub async fn now_playing_clear<R: Runtime>(app: AppHandle<R>) -> Result<(), String> {
	hide_playing(&app).await
}

#[cfg(target_os = "android")]
async fn show_playing<R: Runtime>(
	app: &AppHandle<R>,
	args: Playing,
) -> Result<(), String> {
	use tauri::Manager;

	let plugin = app.state::<NowPlaying>();
	plugin
		.0
		.run_mobile_plugin_async::<()>("update", args)
		.await
		.map_err(|err| err.to_string())
}

#[cfg(not(target_os = "android"))]
async fn show_playing<R: Runtime>(
	_app: &AppHandle<R>,
	_args: Playing,
) -> Result<(), String> {
	Ok(())
}

#[cfg(target_os = "android")]
async fn hide_playing<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
	use tauri::Manager;

	let plugin = app.state::<NowPlaying>();
	plugin
		.0
		.run_mobile_plugin_async::<()>("clear", ())
		.await
		.map_err(|err| err.to_string())
}

#[cfg(not(target_os = "android"))]
async fn hide_playing<R: Runtime>(_app: &AppHandle<R>) -> Result<(), String> { Ok(()) }

/// **A transport key, back from the notification.**
///
/// The shade has the key — play, pause, previous/next, a ±10 s step, a scrub —
/// and the page is the only thing that can press it: one element, one seek rule,
/// one handler table (`stores/sound.js`'s `handlers`), which the notification
/// must press or the two transports drift apart. So the key travels the road
/// a tapped bubble takes — a Tauri event into the webview ([`EV_MEDIA`]),
/// which `bridge.js` hands to that same table.
///
/// The caller is Android's own thread, through JNI (`NowPlaying.kt`'s
/// `Playing.report`), with no `AppHandle` and nothing of Tauri's in its hand —
/// so the app says once, at setup, what saying it means.
pub type Report = Arc<dyn Fn(&str, f64) + Send + Sync>;

/// The event a notification's key arrives on: `{action, position}`.
pub const EV_MEDIA: &str = "talebox://media";

static MEDIA: std::sync::Mutex<Option<Report>> = std::sync::Mutex::new(None);

/// Says what a notification's key means, once, from `setup`.
pub fn media_with(report: Report) { *MEDIA.mlock() = Some(report); }

/// One key from the shade, in the media session's own vocabulary (which is
/// also the page's): `play`, `pause`, `previoustrack`, `nexttrack`,
/// `seekbackward`, `seekforward`, `seekto` — and where a scrub landed, in
/// seconds.
pub fn media(action: &str, position: f64) {
	if let Some(report) = MEDIA.mlock().clone() {
		report(action, position);
	}
}

/// **The screen's remote, from the hardware** (`Vidni.kt`,
/// `MainActivity.dispatchKeyEvent`): one key down or up, as the page's own
/// `keydown`/`keyup` would carry it. The page is the only thing that says what
/// a key *means* (`Vidni.svelte`, `vidni.js::remote_act`), and the Android event
/// never reaches the WebView — Kotlin consumed it — so this is the **only** copy
/// of a screen's D-pad press: one press, one answer.
pub const EV_KEY: &str = "talebox://key";

/// Says what a screen's key means, once, from `setup`: `bridge.js` replays it
/// as the page's own key event, which is the one key handler the room has.
pub type Keyed = Arc<dyn Fn(&str, &str, bool) + Send + Sync>;

static KEY: std::sync::Mutex<Option<Keyed>> = std::sync::Mutex::new(None);

/// Says what a screen's key means, once, from `setup`.
pub fn keys_with(report: Keyed) { *KEY.mlock() = Some(report); }

/// One key of a screen's remote: the name a DOM `key` would carry, the phase
/// (`"down"`/`"up"`), and whether Android called it a repeat.
pub fn key(name: &str, phase: &str, repeat: bool) {
	if let Some(report) = KEY.mlock().clone() {
		report(name, phase, repeat);
	}
}

/// Android's end of the notification's transport: one plain function, called
/// from `Playing.kt` on whatever thread the session's callback runs on.
#[cfg(target_os = "android")]
pub mod android {
	use std::panic::AssertUnwindSafe;

	use tauri::wry::prelude::{JClass, JNIEnv, JString};

	/// `Playing.report(action, position)` — the shade pressed a key. Never lets
	/// a panic cross back into Java: unwinding through a JNI frame is undefined,
	/// and a phone aborting because a transport key went nowhere is far worse
	/// than the key.
	#[unsafe(no_mangle)]
	pub extern "system" fn Java_dev_talebox_app_Playing_report<'a>(
		mut env: JNIEnv<'a>,
		_class: JClass<'a>,
		action: JString<'a>,
		position: f64,
	) {
		let Some(action) = env.get_string(&action).ok().map(Into::<String>::into) else {
			return;
		};
		let _ =
			std::panic::catch_unwind(AssertUnwindSafe(|| super::media(&action, position)));
	}

	/// `Remote.key(key, phase, repeat)` — a screen's remote pressed a key
	/// (`MainActivity.dispatchKeyEvent` consumed the Android event, so the page
	/// hears this replay and nothing else). The same never-cross-JNI rule as
	/// `Playing.report`: a television aborting because a remote's key went
	/// nowhere is far worse than the key.
	#[unsafe(no_mangle)]
	pub extern "system" fn Java_dev_talebox_app_Remote_key<'a>(
		mut env: JNIEnv<'a>,
		_class: JClass<'a>,
		key: JString<'a>,
		phase: JString<'a>,
		repeat: u8,
	) {
		let Some(key) = env.get_string(&key).ok().map(Into::<String>::into) else {
			return;
		};
		let Some(phase) = env.get_string(&phase).ok().map(Into::<String>::into) else {
			return;
		};
		let _ = std::panic::catch_unwind(AssertUnwindSafe(|| {
			super::key(&key, &phase, repeat != 0)
		}));
	}
}

/// The largest file this door will carry to the page.
///
/// The bytes ride Tauri's IPC as JSON, so they are base64 — a third larger
/// than the file, and whole in memory on both sides of the wire at once.
/// 32 MiB is where that stops being a rounding error on a phone.
const PASTE_CAP: u64 = 33_554_432;

/// What the shell read from a path the person pasted.
///
/// `name` is the file's own basename — what a record is filed under — and
/// `path` where it really was, which is not always what was pasted (a
/// `file://` URL is a URL, not a path). `bytes` is base64 because Tauri's IPC
/// is JSON.
#[derive(Serialize)]
pub struct Pasted {
	name: String,
	path: String,
	r#type: String,
	size: u64,
	bytes: String,
}

/// **The shell's read-a-path door.**
///
/// A person copies files in their file manager and pastes into a page; what
/// that clipboard carries is `text/uri-list` — `file:///home/…`, or a bare
/// absolute path — and never the bytes. A web page cannot read a path: no
/// browser has ever had that power. **Only this shell, running as the person
/// they are, may read a path they pasted**, which is why
/// `web/common/stores/bridge.ts`'s `read_path` is `undefined` in a browser
/// and every caller is expected to tell (`if (read_path)`).
///
/// The door reads exactly the one path it was handed: it globs nothing and
/// walks no directory — a folder is refused, not descended.
///
/// Every refusal is a sentence the caller can show: a relative path, a
/// `file://` URL naming another host (a share is not ours to read), a
/// `content://` URI a phone's clipboard hands out, an empty string, a NUL in
/// the path, a folder, something that isn't a plain file at all (a device's
/// bytes need never end, and no cap could stop that read), a file that is
/// missing or unreadable (`std::io::Error` speaks for itself there), and
/// anything over `PASTE_CAP` — whose base64 would be a third larger again, so
/// that one is the attach button's or a drop's job.
#[tauri::command]
pub async fn read_path(path: String) -> Result<Pasted, String> {
	let file = path_of(&path)?;
	let meta = std::fs::metadata(&file).map_err(|err| unread(&path, err))?;
	if meta.is_dir() {
		return Err(format!("'{path}' is a folder — paste the files inside it"));
	}
	if !meta.is_file() {
		return Err(format!(
			"'{path}' isn't a plain file whose bytes end — the shell reads files, not devices"
		));
	}
	if meta.len() > PASTE_CAP {
		return Err(too_big(&path, meta.len()));
	}
	let bytes = std::fs::read(&file).map_err(|err| unread(&path, err))?;
	// The metadata was a claim about a file that may have grown since
	let size = bytes.len() as u64;
	if size > PASTE_CAP {
		return Err(too_big(&path, size));
	}
	let Some(name) = file.file_name().map(|n| n.to_string_lossy().into_owned()) else {
		return Err(format!("'{path}' has no name of its own to file it under"));
	};
	debug!("The webview read {name} ({size} bytes) from {path}.");
	Ok(Pasted {
		r#type: mime_of(&name).to_owned(),
		name,
		path: file.to_string_lossy().into_owned(),
		size,
		bytes: BASE64.encode(&bytes),
	})
}

/// The one path `pasted` names, or the sentence saying why it names none.
///
/// A path a file manager puts on the clipboard is absolute, and the URL it
/// puts beside it is a `file:` one. Everything else a clipboard can offer is
/// refused by name: another machine's share, a scheme this shell has no door
/// for (a phone's `content://` above all), or a relative path, which would be
/// relative to a working directory the person never chose.
fn path_of(pasted: &str) -> Result<PathBuf, String> {
	if pasted.is_empty() {
		return Err(
			"An empty string names no file — paste a file's own path, or use the \
			attach button"
				.to_owned(),
		);
	}
	if pasted.contains('\0') {
		return Err(format!(
			"'{pasted}' has a NUL byte in it — no file here is named that"
		));
	}
	if let Some(scheme) = scheme_of(pasted) {
		if !scheme.eq_ignore_ascii_case("file") {
			return Err(format!(
				"'{pasted}' is a {scheme}: URI — this device's clipboard gives URIs the \
				 shell cannot read — use the attach button"
			));
		}
		return url_path(pasted);
	}
	if pasted.starts_with('/') {
		return Ok(PathBuf::from(pasted));
	}
	Err(format!(
		"'{pasted}' is a relative path — the shell reads absolute paths and file:// URLs"
	))
}

/// The scheme `pasted` wears, if it wears one. `file:///home/x` and
/// `content://media/1` do; `/home/bob/a:b` does not — std's own rule, the
/// same one `Url` follows: `[A-Za-z][A-Za-z0-9+.-]*` before the first `:`.
fn scheme_of(pasted: &str) -> Option<&str> {
	let (scheme, _) = pasted.split_once(':')?;
	let mut chars = scheme.chars();
	chars.next().filter(char::is_ascii_alphabetic)?;
	chars
		.all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
		.then_some(scheme)
}

/// The path a `file:` URL names, percent-decoded, or the sentence saying why
/// it names nothing on this device.
///
/// `file:///home/x` and RFC 8089's `file:/home/x` are paths here; a
/// `file://share/x` names another machine entirely, and that is a refusal —
/// an NFS or SMB share is not ours to open just because it was pasted.
fn url_path(pasted: &str) -> Result<PathBuf, String> {
	// Five ASCII bytes, whatever case `file:` was written in (`scheme_of`)
	let rest = &pasted["file:".len()..];
	let body = rest.strip_prefix("//").unwrap_or(rest);
	if !body.starts_with('/') {
		let host = body.split('/').next().unwrap_or_default();
		return Err(if host.is_empty() {
			format!("'{pasted}' names no path at all — paste the file's own path")
		} else {
			format!(
				"'{pasted}' names {host}, a file on another machine — the shell reads only files on this one"
			)
		});
	}
	let path = percent_decode(body).map_err(|()| {
		format!(
			"'{pasted}' decodes to bytes that aren't UTF-8 — the shell can't name that file"
		)
	})?;
	Ok(PathBuf::from(path))
}

/// Percent-decodes a `file:` URL's path — `%20` for a space, which is how a
/// file manager writes every name it cannot put in a URL bare.
///
/// `+` is left as itself: in a path it is a plus sign, and only a query
/// string reads it as a space.
fn percent_decode(raw: &str) -> Result<String, ()> {
	let bytes = raw.as_bytes();
	let mut out = Vec::with_capacity(bytes.len());
	let mut i = 0;
	while i < bytes.len() {
		let hex = if bytes[i] == b'%' && i + 3 <= bytes.len() {
			std::str::from_utf8(&bytes[i + 1..i + 3])
				.ok()
				.and_then(|hex| u8::from_str_radix(hex, 16).ok())
		} else {
			None
		};
		match hex {
			Some(byte) => {
				out.push(byte);
				i += 3;
			},
			None => {
				out.push(bytes[i]);
				i += 1;
			},
		}
	}
	String::from_utf8(out).map_err(|_| ())
}

/// A file the file system would not read, in its own words: `No such file or
/// directory (os error 2)` says more than we ever could, and the sentence has
/// to name which path it was about.
fn unread(path: &str, err: std::io::Error) -> String {
	use std::io::ErrorKind::{NotFound, PermissionDenied};
	match err.kind() {
		NotFound => format!("There's nothing at '{path}': {err}"),
		PermissionDenied => format!("'{path}' can't be read as this person: {err}"),
		_ => format!("Couldn't read '{path}': {err}"),
	}
}

/// The refusal that names a number, a cap, and the door that can take the
/// file instead — the one thing a person can act on.
fn too_big(path: &str, size: u64) -> String {
	format!(
		"'{path}' is {size} bytes — over the {PASTE_CAP} the shell hands a page as base64. \
		 Attach or drop the file instead"
	)
}

/// A mime guessed from the extension: **a guess, and a short table on
/// purpose**. The box's own probe is the real decider — it sniffs the bytes,
/// and what it says is what the record keeps. This only spares the upload
/// door a round trip it does not need, and `application/octet-stream` is the
/// honest answer for every extension the table has never heard of.
fn mime_of(name: &str) -> &'static str {
	let ext = name
		.rsplit_once('.')
		.map(|(_, ext)| ext.to_ascii_lowercase());
	match ext.as_deref() {
		Some("png") => "image/png",
		Some("jpg" | "jpeg") => "image/jpeg",
		Some("gif") => "image/gif",
		Some("webp") => "image/webp",
		Some("svg") => "image/svg+xml",
		Some("avif") => "image/avif",
		Some("bmp") => "image/bmp",
		Some("heic") => "image/heic",
		Some("tif" | "tiff") => "image/tiff",
		Some("mp4") => "video/mp4",
		Some("webm") => "video/webm",
		Some("mov") => "video/quicktime",
		Some("mkv") => "video/x-matroska",
		Some("mp3") => "audio/mpeg",
		Some("ogg") => "audio/ogg",
		Some("wav") => "audio/wav",
		Some("m4a") => "audio/mp4",
		Some("flac") => "audio/flac",
		Some(
			"txt" | "log" | "md" | "csv" | "tsv" | "json" | "xml" | "html" | "css" | "js"
			| "rs" | "sh",
		) => "text/plain",
		Some("pdf") => "application/pdf",
		Some("zip") => "application/zip",
		_ => "application/octet-stream",
	}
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
	/// **The pose's two halves and its answer** (`docs/vidni.md` §1). `pose` is
	/// `resolve`'s answer for this boot — the page draws it and decides nothing;
	/// `word` is the member's saved choice; `touch` is what the hardware said,
	/// and the settings row is offered only where it is true. Flattened so the
	/// bridge reads them beside `version`/`target`.
	#[serde(flatten)]
	pub vidni: PoseState,
}

/// The pose, as the page reads it: what this boot answers, the word behind it,
/// and whether a hand could drive it.
#[derive(Serialize)]
pub struct PoseState {
	pub pose: &'static str,
	pub word: &'static str,
	pub touch: bool,
}

impl PoseState {
	fn of(word: core::vidni::Word, hardware: core::vidni::Hardware) -> Self {
		Self {
			pose: core::vidni::resolve(word, hardware).as_str(),
			word: word.as_str(),
			touch: hardware.touch,
		}
	}
}

/// The hardware half of the pose, read once per boot by the side that can see
/// it (`docs/vidni.md` §1). Android answers `{ui_mode, touch}` from
/// `UiModeManager.getCurrentModeType()` and `FEATURE_TOUCHSCREEN`
/// (`app/src-tauri/gen/android/…/Vidni.kt`, the way `Scanner.kt` reads its
/// camera). Everywhere else there is no `UiModeManager`, and a desktop's window
/// is driven by a keyboard and a mouse — [`core::vidni::Hardware::desktop`].
/// A refusal is a hand-driven box and is logged, as is the answer itself:
/// `adb logcat -s Talebox` is how a television with no inspector says which
/// half it gave (`docs/vidni.md` §8), and the pose must still be drawn either
/// way.
async fn hardware<R: Runtime>(app: &AppHandle<R>) -> core::vidni::Hardware {
	#[cfg(target_os = "android")]
	{
		use tauri::Manager;

		#[derive(serde::Deserialize)]
		struct Answer {
			#[serde(default)]
			ui_mode: i32,
			#[serde(default)]
			touch: bool,
		}
		let plugin = app.state::<Vidni>();
		return match plugin
			.0
			.run_mobile_plugin_async::<Answer>("hardware", ())
			.await
		{
			Ok(answer) => {
				// **The one witness a television can be asked for** (`adb logcat -s
				// Talebox`): the two numbers Kotlin answered, so "the answer never
				// arrived" (the warn below) and "the answer was wrong" read
				// differently on a device with no inspector (`docs/vidni.md` §8).
				info!(
					"This device says ui_mode={} touch={}.",
					answer.ui_mode, answer.touch
				);
				core::vidni::Hardware {
					ui_mode: core::vidni::UiMode::from_android(answer.ui_mode),
					touch: answer.touch,
				}
			},
			Err(err) => {
				warn!("The device wouldn't say what it is ({err}); drawing a hand.");
				core::vidni::Hardware::desktop()
			},
		};
	}
	#[cfg(not(target_os = "android"))]
	{
		let _ = app;
		core::vidni::Hardware::desktop()
	}
}

#[tauri::command]
pub async fn shell_state<R: Runtime>(
	app: AppHandle<R>,
	shell: State<'_, Arc<Shell>>,
) -> Result<ShellState, String> {
	Ok(ShellState {
		family: shell.family_info(),
		pending: shell.pending(),
		version: env!("CARGO_PKG_VERSION"),
		target: env!("APP_TARGET"),
		device: shell.device().id(),
		scan: scan_available(),
		vidni: PoseState::of(shell.word(), hardware(&app).await),
	})
}

/// **The account page's row writes the word back** (`docs/vidni.md` §1). The
/// word is the member's; the answer is `resolve`'s, read again here so a tap
/// ("be a hand" on a tabletop) is drawn at once and not only next boot.
#[tauri::command]
pub async fn device_word<R: Runtime>(
	app: AppHandle<R>,
	shell: State<'_, Arc<Shell>>,
	word: String,
) -> Result<PoseState, String> {
	let word = core::vidni::Word::parse(&word)
		.ok_or_else(|| format!("`{word}` is not a pose — auto, screen or hand."))?;
	shell.set_word(word)?;
	Ok(PoseState::of(word, hardware(&app).await))
}

/// **This window is a screen, or it is not** — the pose's fact, said to the
/// side that owns the window (`docs/vidni.md` §3).
///
/// One flag, set or cleared on the activity's window (`Vidni.kt`:
/// `FLAG_KEEP_SCREEN_ON`): no permission and no wake lock, and nothing about
/// the display that outlives the pose. **The reason is the pose's own**: a
/// screen is a wall display nobody touches, so the system's sleep timer must
/// not dim it mid-album; a hand is a phone in a pocket, and one that stayed
/// lit would drain the battery it was put away with — so a screen that became
/// a hand clears the flag on the same call.
///
/// **Nothing decides the pose here.** Rust and the page already know it
/// (`resolve`, `@stores/pose`); this is a dumb setter like `device_word`. A
/// window's flags are per-window, so Kotlin keeps the last word and re-applies
/// it when the activity is (re)created (`Vidni.kt`'s companion,
/// `MainActivity.onResume`); a process death loses it, and the page's boot
/// says the pose again.
///
/// Everywhere but Android there is no window of ours to hold awake — a
/// desktop's and a browser tab's timer are their own — so this answers `Ok`
/// and never refuses a page for asking.
#[tauri::command]
pub async fn screen_awake<R: Runtime>(
	app: AppHandle<R>,
	awake: bool,
) -> Result<(), String> {
	platform_screen_awake(&app, awake).await
}

#[cfg(target_os = "android")]
async fn platform_screen_awake<R: Runtime>(
	app: &AppHandle<R>,
	awake: bool,
) -> Result<(), String> {
	use tauri::Manager;

	#[derive(serde::Serialize)]
	struct Lit {
		awake: bool,
	}
	let plugin = app.state::<Vidni>();
	plugin
		.0
		.run_mobile_plugin_async::<()>("awake", Lit { awake })
		.await
		.map_err(|err| err.to_string())
}

#[cfg(not(target_os = "android"))]
async fn platform_screen_awake<R: Runtime>(
	_app: &AppHandle<R>,
	_awake: bool,
) -> Result<(), String> {
	Ok(())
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

	/// A directory of a cell's own under the system temp dir — never in the
	/// repo tree — named for the cell, so two cells never share one and a
	/// rerun starts empty.
	fn temp_dir(name: &str) -> PathBuf {
		let dir =
			std::env::temp_dir().join(format!("talebox_app_{name}_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		std::fs::create_dir_all(&dir).unwrap();
		dir
	}

	/// The refusal `read_path` answered a path with. `Pasted` carries a file's
	/// bytes and derives no `Debug`, so `expect_err` has nothing to print —
	/// this takes the reason out by hand instead.
	async fn refused(path: &str) -> String {
		match read_path(path.to_owned()).await {
			Err(reason) => reason,
			Ok(pasted) => panic!("'{path}' was read ({}) instead of refused", pasted.size),
		}
	}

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
		let dir = temp_dir(name);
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

	/// A real file, read through the door: its own basename, its byte length,
	/// the mime its extension names, and bytes that decode back to exactly
	/// what was written. The extension table is a guess and a short one, so an
	/// extension it has never heard of says `application/octet-stream` rather
	/// than inventing a type.
	#[tokio::test]
	async fn a_path_the_person_pasted_comes_back_as_the_file_it_names() {
		let bytes = b"# Mine\n\ntyped here\n";
		let at = temp_dir("paste_read").join("Niloj_note.txt");
		std::fs::write(&at, bytes).unwrap();
		let pasted = read_path(at.to_string_lossy().into_owned()).await.unwrap();
		assert_eq!(pasted.name, "Niloj_note.txt");
		assert_eq!(pasted.path, at.to_string_lossy());
		assert_eq!(pasted.size, bytes.len() as u64);
		assert_eq!(pasted.r#type, "text/plain");
		assert_eq!(BASE64.decode(&pasted.bytes).unwrap(), bytes);
		assert_eq!(mime_of("a.heic"), "image/heic");
		assert_eq!(mime_of("a.MP4"), "video/mp4");
		assert_eq!(mime_of("a.tar.zst"), "application/octet-stream");
		assert_eq!(mime_of("no_extension"), "application/octet-stream");
	}

	/// The same file as a `file://` URL — which is what a file manager really
	/// puts on the clipboard, percent-encoded spaces and all — and the plain
	/// path beside it, read the same way.
	#[tokio::test]
	async fn a_file_url_is_the_one_path_it_names() {
		let dir = temp_dir("paste_url");
		let at = dir.join("My Note & photo.png");
		std::fs::write(&at, b"png-ish").unwrap();
		let url = format!(
			"file://{}",
			at.to_string_lossy().replace(' ', "%20").replace('&', "%26")
		);
		let pasted = read_path(url.clone()).await.unwrap();
		assert_eq!(pasted.name, "My Note & photo.png");
		assert_eq!(pasted.r#type, "image/png");
		assert_eq!(BASE64.decode(&pasted.bytes).unwrap(), b"png-ish");
		assert_eq!(pasted.path, at.to_string_lossy());
		// The door reads one path, and a URL is only another way to name it
		let again = read_path(at.to_string_lossy().into_owned()).await.unwrap();
		assert_eq!(again.bytes, pasted.bytes);
		assert_eq!(again.name, pasted.name);
	}

	/// Every way a path can be the wrong one, each refused in a sentence that
	/// names what was pasted and, where there is one, the road that works
	/// instead. `read_path("")` is one of these, not a panic.
	#[tokio::test]
	async fn a_path_the_shell_cannot_read_is_a_sentence_about_it() {
		let dir = temp_dir("paste_wrong");
		std::fs::write(dir.join("here.txt"), b"hi").unwrap();

		let reason = refused(&dir.join("gone.txt").to_string_lossy()).await;
		assert!(reason.contains("gone.txt"), "{reason}");
		assert!(reason.contains("No such file"), "{reason}");

		let reason = refused(&dir.to_string_lossy()).await;
		assert!(reason.contains("is a folder"), "{reason}");
		assert!(reason.contains("paste the files inside it"), "{reason}");

		let reason = refused("notes/todo.txt").await;
		assert!(reason.contains("notes/todo.txt"), "{reason}");
		assert!(reason.contains("relative"), "{reason}");

		let reason = refused("file://share/notes/todo.txt").await;
		assert!(reason.contains("share"), "{reason}");
		assert!(reason.contains("another machine"), "{reason}");

		let reason = refused("").await;
		assert!(reason.contains("empty"), "{reason}");

		let reason = refused("content://media/external/images/1").await;
		assert!(
			reason.contains("content://media/external/images/1"),
			"{reason}"
		);
		assert!(
			reason.contains("this device's clipboard gives URIs the shell cannot read"),
			"{reason}"
		);
		assert!(reason.contains("attach button"), "{reason}");

		// A device's bytes need never end, so the cap could never stop that
		// read: anything that isn't a plain file is refused before it starts
		#[cfg(unix)]
		{
			let reason = refused("/dev/null").await;
			assert!(reason.contains("isn't a plain file"), "{reason}");
		}
	}

	/// The cap is the door's one honest number, said with the size that broke
	/// it and the door that can take the file; and a NUL is refused before any
	/// file system ever sees the path.
	#[tokio::test]
	async fn a_file_too_big_to_carry_is_told_to_attach_instead() {
		let at = temp_dir("paste_cap").join("huge.bin");
		std::fs::write(&at, vec![0u8; PASTE_CAP as usize + 1]).unwrap();
		let reason = refused(&at.to_string_lossy()).await;
		assert!(reason.contains("huge.bin"), "{reason}");
		assert!(reason.contains("33554433"), "{reason}");
		assert!(reason.contains("33554432"), "{reason}");
		assert!(reason.contains("Attach or drop"), "{reason}");

		let reason = refused("/tmp/a\0b").await;
		assert!(reason.contains("NUL"), "{reason}");
	}

	/// **An old page and a new shell still agree on the card's arrows.** The page
	/// ships with the shell, but a cached page outlives an update: a state with no
	/// `can_prev`/`can_next` must keep the arrows every card drew, and a state
	/// that names them must be heard (`web/common/stores/card.js` is the fold that
	/// decides, and `NowPlaying.kt` is what draws them).
	#[test]
	fn a_card_without_capabilities_keeps_its_arrows() {
		let bare: Playing = serde_json::from_value(serde_json::json!({
			"key": "abc", "title": "note", "artist": "", "album": "",
			"artwork": "", "playing": true, "position": 1.0, "duration": 2.0,
		}))
		.expect("an old page's state is still one sound");
		assert!(
			bare.can_prev && bare.can_next,
			"absent means the arrows every card drew"
		);

		let named: Playing = serde_json::from_value(serde_json::json!({
			"key": "abc", "title": "note", "artist": "", "album": "",
			"artwork": "", "playing": false, "position": 0.0, "duration": 0.0,
			"can_prev": false, "can_next": true,
		}))
		.expect("the fold's own answer");
		assert!(!named.can_prev, "a still draws no ⏮");
		assert!(named.can_next);
	}

	/// **The notification's keys reach the page.** The shade and the lock screen
	/// are one transport and `stores/sound.js` is the other; this is the wire
	/// between them (`Playing.report` → `commands::media` → `EV_MEDIA` →
	/// `bridge.js`'s `on_media`), and a key that stopped half-way would be a
	/// notification whose buttons do nothing at all. The static is the
	/// process's own, so this cell is the only one that touches it.
	#[test]
	fn a_key_from_the_notification_reaches_whoever_listens() {
		use client::MutexRecover;

		let heard = Arc::new(std::sync::Mutex::new(Vec::new()));
		let sink = heard.clone();
		media_with(Arc::new(move |action: &str, position: f64| {
			sink.mlock().push((action.to_owned(), position));
		}));
		media("seekforward", 0.0);
		media("seekto", 12.5);
		assert_eq!(
			*heard.mlock(),
			vec![("seekforward".to_owned(), 0.0), ("seekto".to_owned(), 12.5)],
			"the action and where a scrub landed, both"
		);
	}
}
