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
pub mod http;
pub mod notify;
pub mod protocol;
// A phone has a launcher and a task switcher; only a desktop needs telling
// where its window went.
#[cfg(desktop)]
pub mod tray;

/// `window.__talebox__`, injected before the SPA boots so `SocketDB` and
/// `fetchE` find a bridge the moment they look for one. An init script (not
/// a `<script>` tag in the HTML) because the bundles we host are the ones
/// nginx serves, byte for byte, and we don't get to edit them.
const BRIDGE: &str = include_str!("../../src/bridge.js");

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
	let env = env_logger::Env::default()
		.filter_or("LOG_LEVEL", "info")
		.write_style_or("LOG_STYLE", "auto");
	env_logger::init_from_env(env);

	// One crypto provider for the whole app: ring, the same one `client`'s
	// tokio-rustls picks, so the shell and the core never disagree about TLS.
	rustls::crypto::ring::default_provider()
		.install_default()
		.ok();

	print!(
		"\
Hi, I'm the Talebox app!\n\
Your notes live here first, and go home when they can.\n\n\
The webview renders; the core owns the network.\n\n"
	);

	let app = tauri::Builder::default()
		// Ours, not Tauri's: `/media/…` and friends are the node's, everything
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
			commands::node_get,
			commands::node_set,
			commands::logout,
			commands::log,
			commands::socket_send,
			commands::write,
			commands::request,
			commands::pending,
			commands::cached,
			commands::http_fetch,
			commands::download,
			commands::shell_state,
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

			// The window is built here rather than in tauri.conf.json so the
			// bridge can ride along as an init script
			let window =
				WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
					.title("Talebox")
					.inner_size(1100.0, 800.0)
					.initialization_script(BRIDGE);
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
			// wry ships no download behaviour at all: without this, Home's
			// "Download my data" and media's `?raw=true` links are silent
			// no-ops. Android's WebView needs its own listener — a known gap.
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
			window.build()?;

			let handle = app.handle().clone();

			// How a notice reaches a person. The desktop has a service for
			// it; a phone in the foreground says nothing, because the thing
			// that will speak for it is the OS's own wake (later, and in
			// Kotlin). Either way the webview gets no new IPC — the ACL
			// stays `core:default`.
			#[cfg(desktop)]
			let deliver: Box<dyn notify::Deliver> = {
				let handle = handle.clone();
				Box::new(notify::Native::new(Arc::new(move |path: &str| {
					// The window may be hidden — a notice you can click but
					// not read is a joke — and then the path, which
					// `bridge.js` turns into an `<a>` click so the shell's
					// delegator swaps the island as well as the URL.
					tray::raise(&handle);
					core::emit(&handle, notify::EV_OPEN, serde_json::json!({"path": path}));
				})))
			};
			#[cfg(not(desktop))]
			let deliver: Box<dyn notify::Deliver> = Box::new(notify::Quiet);
			app.manage(Arc::new(notify::Notify::new(deliver)));

			// The tray decides whether a close may become a hide: no tray,
			// no hiding (tray.rs). It goes up before the core does, so the
			// first close is already answered correctly.
			#[cfg(desktop)]
			tray::install(&handle);

			// `conn::spawn` wants a runtime in scope; `setup` runs before the
			// event loop, so blocking here is just "start the core, then go"
			tauri::async_runtime::block_on(shell.start(&handle));
			tauri::async_runtime::spawn(core::flush_loop(handle.clone()));
			// A machine left open for a week should still notice a release;
			// the strip on the home island is the truth either way.
			tauri::async_runtime::spawn(notify::update_loop(handle));
			Ok(())
		})
		.build(tauri::generate_context!());

	match app {
		Ok(app) => app.run(|app, event| match event {
			// Closing the window puts Talebox away; it does not stop it.
			// A process that isn't running renews no session, drains no
			// journal and mirrors nothing — see tray.rs. Only with a tray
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
			// None` is a person asking; the tray's Quit asks with a code,
			// and that one goes through.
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
				// Both wires — chunk's and media's — get told, not just the primary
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
			},
			_ => {},
		}),
		Err(err) => error!("The shell couldn't start: {err}"),
	}
}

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
