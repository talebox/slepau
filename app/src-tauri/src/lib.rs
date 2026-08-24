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

mod commands;
mod core;
mod http;
mod protocol;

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
			// browser where it belongs. Ours is the bundle's own origin:
			// `tauri://localhost` here, `http(s)://tauri.localhost` where wry
			// serves the custom scheme over http (Windows/Android).
			let window = window.on_navigation(|url| {
				let ours = url.scheme() == protocol::SCHEME
					|| (matches!(url.scheme(), "http" | "https")
						&& url.host_str() == Some("tauri.localhost"));
				if !ours {
					info!("Opening {url} in the browser.");
					if let Err(err) = tauri_plugin_opener::open_url(url.as_str(), None::<String>) {
						warn!("Couldn't open {url} in the browser: {err}");
					}
				}
				ours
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
			// `conn::spawn` wants a runtime in scope; `setup` runs before the
			// event loop, so blocking here is just "start the core, then go"
			tauri::async_runtime::block_on(shell.start(&handle));
			tauri::async_runtime::spawn(core::flush_loop(handle));
			Ok(())
		})
		.build(tauri::generate_context!());

	match app {
		Ok(app) => app.run(|app, event| match event {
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
