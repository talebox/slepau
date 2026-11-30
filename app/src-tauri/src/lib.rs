//! The Talebox app shell.
//!
//! The webview renders the Svelte bundles that already exist; **all network
//! belongs to the core** (`client`), which lives on this side of the IPC.
//! Writes enter the journal first, always — online is just a journal that
//! drains instantly.
//!
//! `run()` carries the mobile entry point and `main.rs` is the thin desktop
//! entry, which is the standard Tauri 2 layout for a mobile-ready app:
//! Android calls into the cdylib, the desktop calls into `main`.

use std::sync::Arc;

use log::{error, info, warn};
use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};

// Public for one consumer: `app_headless` (src/bin/headless.rs), the shell
// with no webview attached (docs/app_testing.md). Nothing else links this lib.
mod blob_cache;
pub mod commands;
pub mod core;
pub mod deeplink;
pub mod http;
pub mod marks;
// Element media's road (`<img>`, `<audio>`, `<video>`, `<object>`), which is a
// loopback HTTP origin and not the scheme door: a door that answers in one
// piece is a video that cannot be scrubbed.
pub mod media_origin;
pub mod notify;
pub mod protocol;
// A phone has a launcher and a task switcher; only a desktop needs telling
// where its window went.
#[cfg(desktop)]
pub mod tray;
pub mod wake;
// The one thing the desktop's engine does not do for us: a wheel is scrolled
// in its own process and never reaches an island's box (`wheel.rs`).
#[cfg(target_os = "linux")]
pub mod wheel;

/// `window.__talebox__`, injected before the SPA boots so `SocketDB` and
/// `fetchE` find a bridge the moment they look for one. An init script (not
/// a `<script>` tag in the HTML) because the bundles we host are the ones
/// nginx serves, byte for byte, and we don't get to edit them.
const BRIDGE: &str = include_str!("../../src/bridge.js");

/// Where the core's own log goes.
///
/// Desktop and headless keep `env_logger` on stderr, byte for byte what
/// they have always written (`app_headless` still sets its own up in
/// `bin/headless.rs`). Android is the one place with nowhere to read
/// stderr: an app's is discarded, so the lines written expressly as the
/// witness of a phone-side silence (`wake.rs`'s `Doorbell: …`) went
/// nowhere at all. There the `log` facade points at logcat instead, under
/// the very tag the Kotlin half logs with (`Doorbell.kt`), so
/// `adb logcat -s Talebox` reads both sides of the JNI door as one stream.
///
/// Idempotent, and called from both ends: `run()` on an ordinary launch,
/// and `wake::once`/`wake::remember` on the path a UnifiedPush distributor
/// takes — which starts this process with no activity, and so runs neither
/// `run()` nor anything else that would install a logger.
pub fn init_logging() {
	static ONCE: std::sync::Once = std::sync::Once::new();
	ONCE.call_once(setup_logging);
}

#[cfg(not(target_os = "android"))]
fn setup_logging() {
	let env = env_logger::Env::default()
		.filter_or("LOG_LEVEL", "info")
		.write_style_or("LOG_STYLE", "auto");
	env_logger::init_from_env(env);
}

/// Android's own log, reached without the crate the platform is usually
/// spoken to through.
///
/// `liblog`'s `__android_log_write` is one symbol in the NDK's own sysroot
/// and the `log` facade above it is already in the tree via `env_logger`, so
/// a phone gets a logger for the cost of a `-llog`. A level filter still
/// answers for `info`, the floor the desktop lane starts at; no environment
/// on a device sets `LOG_LEVEL`, and a build poked at from a shell may.
#[cfg(target_os = "android")]
fn setup_logging() {
	log::set_logger(&LOGCAT).ok();
	let level = std::env::var("LOG_LEVEL")
		.ok()
		.and_then(|level| level.parse().ok())
		.unwrap_or(log::LevelFilter::Info);
	log::set_max_level(level);
}

/// The same tag the Kotlin half uses (`Doorbell.kt`), so one filter reads
/// both halves.
#[cfg(target_os = "android")]
const ANDROID_TAG: &std::ffi::CStr = c"Talebox";

#[cfg(target_os = "android")]
struct Logcat;

/// The one instance [`log::set_logger`] is handed; a unit struct so it costs
/// nothing to keep for the life of the process.
#[cfg(target_os = "android")]
static LOGCAT: Logcat = Logcat;

#[cfg(target_os = "android")]
impl log::Log for Logcat {
	fn enabled(&self, metadata: &log::Metadata) -> bool {
		metadata.level() <= log::max_level()
	}

	fn log(&self, record: &log::Record) {
		// Priorities from `android/log.h`: verbose … fatal. Mapped rather
		// than guessed, because logcat's own filter is the only reader.
		let prio = match record.level() {
			log::Level::Error => 6,
			log::Level::Warn => 5,
			log::Level::Info => 4,
			log::Level::Debug => 3,
			log::Level::Trace => 2,
		};
		// `__android_log_write` wants a C string; a message carrying a NUL
		// would be truncated there, and one never should.
		let Ok(text) = std::ffi::CString::new(record.args().to_string()) else {
			return;
		};
		// SAFETY: both pointers are valid NUL-terminated C strings that
		// outlive the call, and `__android_log_write` only reads them.
		unsafe {
			__android_log_write(prio, ANDROID_TAG.as_ptr(), text.as_ptr());
		}
	}

	fn flush(&self) {}
}

#[cfg(target_os = "android")]
#[link(name = "log")]
unsafe extern "C" {
	fn __android_log_write(
		prio: std::ffi::c_int,
		tag: *const std::ffi::c_char,
		text: *const std::ffi::c_char,
	) -> std::ffi::c_int;
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
	init_logging();

	// One crypto provider for the whole app: ring, the same one `client`'s
	// tokio-rustls picks, so the shell and the core never disagree about TLS.
	rustls::crypto::ring::default_provider()
		.install_default()
		.ok();

	// `--quit` is a message to the Talebox that is already up, not a launch
	// of a new one — saying hello would be answering the wrong question.
	if !quit_requested() {
		print!(
			"\
Hi, I'm the Talebox app!\n\
Your notes live here first, and go home when they can.\n\n\
The webview renders; the core owns the network.\n\n"
		);
	}

	let builder = tauri::Builder::default();
	// Before anything else, because this is what decides whether this process
	// is Talebox or a message to the Talebox already running. Two answers,
	// and both of them are ways past a status area that can't help:
	//
	//   talebox-app          → raise the window that exists
	//   talebox-app --quit   → stop it
	//
	// The launcher entry is the first line and its Quit action is the second
	// (`pkg/talebox.desktop`), so a person who closed the window has a way
	// back in and a way out wherever they start apps — no tray required. It
	// also keeps a second core off the same journal, which nothing else did.
	//
	// The plugin's own setup runs at the end of `build()`, before the setup
	// hook below: a second launch is gone before it can open anything.
	#[cfg(desktop)]
	let builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
		if argv.iter().any(|arg| arg == "--quit") {
			info!("Asked to quit.");
			tray::leave(app);
		} else {
			info!("Already running — here's the window.");
			tray::raise(app);
		}
	}));

	// The phone's own code scanner: a Kotlin plugin class (`Scanner.kt`)
	// that opens our camera (`QrScanActivity.kt`) and reads frames with ML
	// Kit's bundled, on-device detector (`commands::scan`). Android only:
	// everywhere else `shell_state.scan` is false and the shell draws no
	// button at all.
	#[cfg(target_os = "android")]
	let builder = builder.plugin(
		tauri::plugin::Builder::<tauri::Wry, ()>::new("scanner")
			.setup(|app, api| {
				let scanner = api.register_android_plugin("dev.talebox.app", "Scanner")?;
				app.manage(scanner);
				Ok(())
			})
			.build(),
	);

	// The phone's media scanner: one call, straight after a download is
	// written, so Files, Downloads, the gallery and Recents read the bytes
	// rather than the 0 the provider recorded when it made the row
	// (`Media.kt`, `commands::download`). Android only, Rust-only — the webview
	// never reaches it, so the ACL stays `core:default`.
	#[cfg(target_os = "android")]
	let builder = builder.plugin(
		tauri::plugin::Builder::<tauri::Wry, ()>::new("media")
			.setup(|app, api| {
				let media = api.register_android_plugin("dev.talebox.app", "Media")?;
				app.manage(commands::Media(media));
				Ok(())
			})
			.build(),
	);

	// The phone's media notification: the Kotlin half of what a browser already
	// gives `navigator.mediaSession` for free (`NowPlaying.kt` — one
	// `MediaSession`, the shade's card, and a `mediaPlayback` foreground service
	// so a backgrounded app keeps playing). Android only; the page reaches it
	// through `bridge.js`'s `now_playing` and the two commands below, never
	// through the plugin door itself.
	#[cfg(target_os = "android")]
	let builder = builder.plugin(
		tauri::plugin::Builder::<tauri::Wry, ()>::new("nowplaying")
			.setup(|app, api| {
				let playing = api.register_android_plugin("dev.talebox.app", "NowPlaying")?;
				app.manage(commands::NowPlaying(playing));
				Ok(())
			})
			.build(),
	);

	// The phone's hardware, said once per boot: which pose this device opens as
	// (`Vidni.kt`, `docs/vidni.md` §1). Android only; elsewhere the answer is a
	// hand (`commands::hardware`). No permission and no ACL — the webview reaches
	// it only through `shell_state`, which Rust answers.
	#[cfg(target_os = "android")]
	let builder = builder.plugin(
		tauri::plugin::Builder::<tauri::Wry, ()>::new("vidni")
			.setup(|app, api| {
				let vidni = api.register_android_plugin("dev.talebox.app", "Vidni")?;
				app.manage(commands::Vidni(vidni));
				Ok(())
			})
			.build(),
	);

	let app = builder
		// The `talebox://` door. Registered after single-instance on
		// purpose: that plugin's `deep-link` feature forwards a second
		// launch's argv into this instance, and only a plugin registered
		// later can be found by it at callback time.
		.plugin(tauri_plugin_deep_link::init())
		// Ours, not Tauri's: `/kurji/…` and friends are the node's, everything
		// else is the embedded bundle. An `<img>` is not a `fetch` and never
		// reaches the bridge, so the door has to be here.
		.register_asynchronous_uri_scheme_protocol(protocol::SCHEME, protocol::front_door)
		// All three plugins are called from Rust only — capabilities gate
		// webview→plugin IPC, so none of them grow the ACL (which stays at
		// `core:default`).
		.plugin(tauri_plugin_opener::init())
		.plugin(tauri_plugin_dialog::init())
		.plugin(tauri_plugin_fs::init())
		.invoke_handler(tauri::generate_handler![
			commands::family_get,
			commands::family_set,
			commands::families,
			commands::family_switch,
			// The boxes in this house — the first-run screen's road to an
			// address nobody told it (`docs/vidni.md` §7.9).
			commands::nearby,
			commands::logout,
			commands::log,
			commands::socket_send,
			commands::pending,
			commands::http_fetch,
			commands::download,
			commands::read_path,
			commands::shell_state,
			commands::device_word,
			// The pose's other half, said to the window: a screen stays lit, a hand
			// sleeps (`Vidni.kt`, `commands::screen_awake`).
			commands::screen_awake,
			commands::scan,
			// The phone's media notification: one sound said to the shade, and
			// its own transport keys travelling back the way a tapped bubble
			// does (`NowPlaying.kt`, `commands::EV_MEDIA`). Silence on every
			// platform whose browser already draws one.
			commands::now_playing,
			commands::now_playing_clear,
			deeplink::deep_link_current,
			// A cold start's tap: the path a notice click left behind before the
			// webview had a listener to hear it (`notify::open`).
			notify::open_current,
		])
		.setup(|app| {
			// The journal, the cache and the one token all live here
			let data = app
				.path()
				.app_data_dir()
				.map_err(|err| format!("no app data dir: {err}"))?;
			let data = std::env::var("TALEBOX_DATA")
				.map(Into::into)
				.unwrap_or(data);
			std::fs::create_dir_all(&data)?;
			info!("Data dir: {}", data.display());

			let shell = Arc::new(core::Shell::open(data));
			app.manage(shell.clone());
			// …and again where a thread with no `AppHandle` can find it. A
			// push arrives on one of those (`wake`), and the alternative is a
			// second core over the same journal.
			core::attach(&shell);

			// Element media's own origin, before the window exists so the url is
			// true when the first bundle boots. A custom-scheme handler buffers a
			// whole body and hands it over with no length on it, which is a video
			// that cannot be scrubbed, so `<img>`/`<audio>`/`<video>`/`<object>`
			// load from a loopback port with real HTTP semantics instead
			// (`media_origin.rs`). Held in managed state for as long as the app
			// runs; a launch that could not take the port says so in the script
			// below and the web stays on the door.
			let media = media_origin::Origin::start(shell.clone());
			let script = media_origin::script(BRIDGE, media.as_deref());
			// The page's end of the wheel (`wheel.rs`). Linux only: every other
			// platform's webview already delivers a wheel to the page.
			#[cfg(target_os = "linux")]
			let script = format!("{script}\n{}", wheel::PAGE);
			app.manage(media);

			// The window is built here rather than in tauri.conf.json so the
			// bridge can ride along as an init script
			let window =
				WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
					.title("Talebox")
					.inner_size(1100.0, 800.0)
					// Started by the session at login (`pkg/talebox-autostart.desktop`)
					// and not by a person: be there, in the tray, without
					// putting a window in front of whatever they meant to do.
					// Answered again below — with no tray there is no hiding.
					.visible(!started_hidden())
					.initialization_script(script);
			// The browser this webview replaces had an address bar and a
			// Back-to-safety; we have neither, so an external link in a note
			// must not take the whole app with it — it opens in the system
			// browser where it belongs. The rule is an allowlist, though, not
			// "ours vs. the world": decide-policy also fires for URLs only a
			// webview can make sense of (`about:blank`, `data:`, `blob:`, a
			// redirect hop the door hands back raw), and xdg-open renders each
			// of those as a brand-new, *empty* browser window.
			let window = window.on_navigation(|url| {
				if !external(url) {
					return true;
				}
				info!("Opening {url} in the browser.");
				if let Err(err) = tauri_plugin_opener::open_url(url.as_str(), None::<String>) {
					warn!("Couldn't open {url} in the browser: {err}");
					// The hand-over failed — stranding the user on a dead
					// navigation is worse than letting the webview try.
					return true;
				}
				false
			});
			// wry ships no download behaviour of its own: this is the
			// desktop's hook into what the webview starts — a navigation a node
			// answers with `Content-Disposition: attachment` above all. A click
			// on an `a[download]` node path never gets this far: the bridge has
			// already handed it to the core, on every platform. Android has no
			// such hook to hang this on at all, so its WebView gets a listener
			// instead (`Downloads.kt`) that ends in that same core door.
			#[cfg(desktop)]
			let window = window.on_download(|webview, event| {
				if let tauri::webview::DownloadEvent::Requested { url, destination } = event {
					let dir = webview
						.path()
						.download_dir()
						.or_else(|_| webview.path().app_data_dir())
						.unwrap_or_else(|_| std::env::temp_dir());
					let name = url
						.path_segments()
						.and_then(|s| s.rev().find(|s| !s.is_empty()))
						.unwrap_or("download");
					*destination = unique_path(&dir, name);
					info!("Saving {url} to {}.", destination.display());
				}
				true
			});
			let window = window.build()?;

			// The wheel the engine keeps to itself, taken at the window
			// (`wheel.rs`). Here rather than in the builder because it needs the
			// webview that now exists; `with_webview` runs the closure on the
			// main thread, which is the only thread GTK may be asked anything on.
			#[cfg(target_os = "linux")]
			{
				let page = window.clone();
				window.with_webview(move |webview| {
					if let Ok(window) = page.gtk_window() {
						wheel::attach(&window, &webview.inner());
					}
				})?;
			}

			let handle = app.handle().clone();

			// What a tap on a notice does, whoever caught it: hand the shell
			// one of its own paths. `bridge.js` turns it into an `<a>` click
			// so the delegator swaps the island as well as the URL — a bare
			// `navigate()` is this codebase's one routing footgun.
			let open: notify::Open = {
				let handle = handle.clone();
				Arc::new(move |opened: &notify::Opened| {
					// The window may be hidden or gone; a notice you can click
					// but not read is a joke.
					#[cfg(desktop)]
					tray::raise(&handle);
					// The whole path goes, seq and all, so a live listener can tell
					// this emit from the cold-start read of the same tap
					// (`notify::open` stored it; `bridge.js` applies it once).
					core::emit(&handle, notify::EV_OPEN, opened);
				})
			};
			// Android taps arrive through the JNI door, on a thread that has
			// none of this in its hand (`wake::android`).
			notify::opens_with(open.clone());

			// A transport key pressed in the phone's media notification comes back
			// through the JNI door too, and goes out the same road: the shade's
			// play is the page's play, pressed on the page's own handler table
			// (`stores/sound.js`, `bridge.js`'s `on_media`).
			#[cfg(target_os = "android")]
			commands::media_with({
				let handle = handle.clone();
				Arc::new(move |action: &str, position: f64| {
					core::emit(
						&handle,
						commands::EV_MEDIA,
						serde_json::json!({ "action": action, "position": position }),
					);
				})
			});

			// A screen's remote is the page's too (`Vidni.svelte`'s one keymap,
			// `vidni.js::remote_act`): Android consumes the D-pad key before the
			// WebView can answer it with a focus walk or a click on whatever has the
			// focus (`MainActivity.dispatchKeyEvent`), and the page hears the key from
			// here instead — one press, one answer.
			#[cfg(target_os = "android")]
			commands::keys_with({
				let handle = handle.clone();
				Arc::new(move |key: &str, phase: &str, repeat: bool| {
					core::emit(
						&handle,
						commands::EV_KEY,
						serde_json::json!({ "key": key, "phase": phase, "repeat": repeat }),
					);
				})
			});

			// How a notice reaches a person. The desktop has a service for
			// it; a phone says nothing here on purpose — the OS channel
			// speaks for it, on the far side of the same door. Either way the
			// webview gets no new IPC — the ACL stays `core:default`.
			#[cfg(desktop)]
			let deliver: Box<dyn notify::Deliver> = Box::new(notify::Native::new());
			#[cfg(not(desktop))]
			let deliver: Box<dyn notify::Deliver> = Box::new(notify::Quiet);
			let notify = Arc::new(notify::Notify::new(deliver));
			notify::attach(&notify);
			app.manage(notify);

			// The tray decides whether a close may become a hide: no tray,
			// no hiding (tray.rs). It goes up before the core does, so the
			// first close is already answered correctly.
			#[cfg(desktop)]
			if !tray::install(&handle) && started_hidden() {
				// No status area to be found in, so being invisible would
				// make this an app you can't find and can't stop — the exact
				// thing the tray exists to prevent. Show it and be a window.
				tray::raise(&handle);
			}

			// `conn::spawn` wants a runtime in scope; `setup` runs before the
			// event loop, so blocking here is just "start the core, then go"
			tauri::async_runtime::block_on(shell.start(&handle));
			// A wake-up address can move while nobody is looking — a
			// distributor rotates it, or is uninstalled — and enrolling only
			// ever happened at a login, which for somebody already signed in
			// may be months away. Saying this device's name once at every
			// start is what makes an address that moved correct itself on the
			// next open. Best-effort, off the boot path, silent (`http`).
			if let Some(token) = client::secret::TokenStore::get(&shell.token()) {
				tauri::async_runtime::spawn(http::enroll(shell.clone(), token));
			}
			// The `talebox://` door, armed once the core can answer a link's
			// family: a cold-start URL (read from the argv or the launch
			// intent before any screen existed) is queued and handed over
			// when the shell asks.
			deeplink::install(&handle);
			tauri::async_runtime::spawn(core::flush_loop(handle.clone()));
			// A machine left open for a week should still notice a release;
			// the strip on the home island is the truth either way.
			tauri::async_runtime::spawn(notify::update_loop(handle));
			Ok(())
		})
		.build(tauri::generate_context!());

	let app = match app {
		Ok(app) => app,
		Err(err) => {
			error!("The shell couldn't start: {err}");
			return;
		},
	};

	// Still holding the single-instance name with `--quit` on the command
	// line means the plugin found nobody to hand it to. Nothing is running,
	// so there is nothing to stop — and nothing has been opened yet either.
	#[cfg(desktop)]
	if quit_requested() {
		println!("Talebox isn't running.");
		return;
	}

	app.run(|app, event| match event {
		// Closing the window puts Talebox away; it does not stop it.
		// A process that isn't running renews no session, drains no
		// journal and mirrors nothing — see `tray/`. Only with a tray
		// up, because an app you can't find is worse than one you
		// reopen.
		#[cfg(desktop)]
		RunEvent::WindowEvent {
			event: tauri::WindowEvent::CloseRequested { api, .. },
			..
		} if tray::stays_up() => {
			api.prevent_close();
			tray::hide(app);
		},
		// The last window closing would end the loop on its own. `code:
		// None` is a person asking; every real Quit — the tray's item,
		// another launch carrying `--quit` — asks with a code through
		// `tray::leave`, and those go through.
		#[cfg(desktop)]
		RunEvent::ExitRequested {
			code: None, api, ..
		} if tray::stays_up() => {
			api.prevent_exit();
		},
		RunEvent::Exit => {
			// The journal fsyncs as it goes; the cache doesn't, so it
			// gets one last chance to be right
			let shell = app.state::<Arc<core::Shell>>();
			shell.cache_flush();
			// Both wires — chunk's and kurji's — get told, not just the primary
			for handle in shell.handles() {
				handle.shutdown();
			}
			info!("Goodbye!");
		},
		// The two lifecycle hooks Android actually delivers to Rust: onPause
		// and onResume arrive as mobile-only *WindowEvents* (tao's
		// Suspended/Resumed → tauri app.rs:192–194). `RunEvent::Resumed` never
		// fires on this stack — it rides `StartCause::Poll`, and nothing ever
		// sets `ControlFlow::Poll` — and `RunEvent::Exit` needs an onDestroy
		// Android rarely grants: past onPause the process is frozen and then
		// killed with no further callbacks. So onPause is the last reliable
		// moment to flush the cache, and onResume the first to shake the wires.
		#[cfg(mobile)]
		RunEvent::WindowEvent {
			event: tauri::WindowEvent::Suspended,
			..
		} => {
			app.state::<Arc<core::Shell>>().cache_flush();
		},
		// Coming back: a wire that died while we were frozen is still
		// counting out a backoff that grew while nobody was looking, and
		// the corner widget is the first thing the user reads.
		#[cfg(mobile)]
		RunEvent::WindowEvent {
			event: tauri::WindowEvent::Resumed,
			..
		} => {
			let shell = app.state::<Arc<core::Shell>>();
			for handle in shell.handles() {
				handle.poke();
			}
			// The wire redialing is the core's business; the *transcript* is the
			// webview's read. A socket the core carries (chunk's, kurji's,
			// tavla's) is never closed by it, so the page is never told its wire
			// lapsed — its only re-ask is the reconnect it never gets. This is
			// that moment: ask every open read again (`EV_RESUMED`).
			core::emit(app, core::EV_RESUMED, ());
		},
		_ => {},
	})
}

/// Did the session start us, rather than a person?
///
/// `--hidden` is what the autostart entry passes, and the only difference
/// it makes is that the window waits in the tray instead of opening over
/// whatever the member actually meant to do at login. Everything else — the
/// session renewing, the journal draining, the mirror walking — is why
/// there is an autostart entry at all (`app/pkg/talebox-autostart.desktop`).
fn started_hidden() -> bool { std::env::args().any(|arg| arg == "--hidden") }

/// Is this launch asking the running Talebox to stop?
///
/// The way out for a desktop whose status area can draw our icon but not
/// our menu — swaybar is one — and the `Exec` behind the launcher entry's
/// Quit action (`app/pkg/talebox.desktop`). Handled twice: by the
/// single-instance plugin on the process that is actually up, and by `run`
/// itself when it turns out nobody was.
fn quit_requested() -> bool { std::env::args().any(|arg| arg == "--quit") }

/// `photo.jpg` → `photo (1).jpg` when the first name is taken, the way a
/// browser's download folder does it.
#[cfg(desktop)]
fn unique_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
	let first = dir.join(name);
	if !first.exists() {
		return first;
	}
	let (stem, ext) = match name.rsplit_once('.') {
		Some((stem, ext)) if !stem.is_empty() => (stem, format!(".{ext}")),
		_ => (name, String::new()),
	};
	(1..)
		.map(|n| dir.join(format!("{stem} ({n}){ext}")))
		.find(|p| !p.exists())
		.expect("an unused name, eventually")
}

/// The one question `on_navigation` asks: does this URL belong to the system
/// browser, or to us? An allowlist, not "ours vs. the world" — decide-policy
/// also fires for URLs only a webview can make sense of (`about:blank`,
/// `data:`, `blob:`), and xdg-open renders each of those as a brand-new,
/// *empty* browser window.
fn external(url: &tauri::Url) -> bool {
	match url.scheme() {
		// Ours: the bundle's own origin — `tauri://localhost` here,
		// `http(s)://tauri.localhost` where wry serves the custom scheme
		// over http (Windows/Android).
		protocol::SCHEME => false,
		"http" | "https" => url.host_str() != Some("tauri.localhost"),
		// Webview-internal; handing these out is the empty window.
		"about" | "data" | "javascript" | "blob" => false,
		// `mailto:` and friends — deep links into other apps.
		_ => true,
	}
}

#[cfg(test)]
mod tests {
	use tauri::Url;

	use super::external;

	fn external_str(url: &str) -> bool { external(&Url::parse(url).unwrap()) }

	#[test]
	fn only_a_real_external_url_leaves_the_webview() {
		// The webview-internal ones are the regression: xdg-open renders each
		// of them as a brand-new, *empty* browser window — that was the bug.
		for url in [
			"about:blank",
			"data:text/html,<p>hi</p>",
			"blob:tauri://localhost/6b1c9f2a-0000-4000-8000-000000000000",
			"javascript:void(0)",
		] {
			assert!(!external_str(url), "{url} must never leave the webview");
		}
	}

	#[test]
	fn our_own_pages_never_leave_regardless_of_how_they_arrive() {
		for url in [
			"tauri://localhost/",
			"tauri://localhost/app",
			"tauri://localhost/login?path=/app",
			// wry serves the custom scheme over http on Windows/Android
			"http://tauri.localhost/app",
			"https://tauri.localhost/app/chunk/babab-dabab",
		] {
			assert!(!external_str(url), "{url} is ours");
		}
	}

	#[test]
	fn a_foreign_page_or_a_deep_link_is_the_browsers_business() {
		for url in [
			"https://example.com/cool-article",
			"http://192.168.1.20:8123/app",
			"mailto:friend@example.com",
		] {
			assert!(external_str(url), "{url} opens outside");
		}
	}
}
