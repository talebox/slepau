//! **The `talebox://` door.** A shared link can open the app, and what it
//! carries is the *same pair link a paste carries* — one format, a second
//! door: `talebox://pair?r=<64-hex root>&a=<address>`, `a` repeatable, the
//! same string `web/apps/talebox/pair.js` builds for the box's `/pair` page
//! and the same string `family_set` already accepts.
//!
//! Nothing here parses. The URL goes to [`core::link_verdict`], which is
//! `core::family::Spec::parse` — the one parser a typed key, an invite blob
//! and an `https` pair link already take — and the shell hands the URL back
//! to `family_set` when it means to act (`app/src/shell.js`). A scheme is a
//! door, never a second format.
//!
//! ## Why the plugin, and what each platform proves
//!
//! The scheme itself is Tauri's `deep-link` plugin, so the per-platform
//! registration is not ours to fumble:
//!
//! - **Android**: the plugin reads the `VIEW` intent; the filter lives in
//!   the tracked manifest (`gen/android/app/src/main/AndroidManifest.xml`)
//!   and the plugin's build re-writes it from `tauri.conf.json`. A warm app
//!   gets it through `onNewIntent` (`launchMode="singleTask"`); a cold start
//!   gets the launch URL. The actual tap on a device is a device-pass.
//! - **Linux** (the only desktop that ships): the OS opens a link by running
//!   a *second* `talebox-app` with the URL as its only argument. The
//!   single-instance plugin's `deep-link` feature forwards that argv to the
//!   instance already running, and the plugin fires the event there. A
//!   packaged build declares `MimeType=x-scheme-handler/talebox;` in its
//!   `.desktop` file; an unpackaged one registers itself at startup
//!   ([`register_once`]).
//! - **Windows/macOS/iOS**: the plugin is linked but nothing here registers
//!   or proves them — this app ships Android and Arch.
//!
//! ## The honest gap
//!
//! A custom scheme cannot be verified the way an `https` app link can, so
//! with more than one app claiming `talebox` Android may show a chooser; and
//! an `https` app link is impossible here anyway, because an intent filter
//! needs a concrete host and the host is each box's own address.
//!
//! ## Cold start
//!
//! The plugin reads the argv/intent at its own setup, before a webview (or
//! this listener) exists, so the URL would otherwise be lost. It is queued in
//! [`Links`] and the shell takes it at load with `deep_link_current`; the
//! `seq` stamp means a link that is both emitted and taken is acted on once.

use std::sync::Mutex;

use client::MutexRecover;
use log::{info, warn};
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_deep_link::DeepLinkExt;

use crate::core::{self, LinkVerdict};

/// The scheme this door answers to. One spelling, here and in
/// `tauri.conf.json` and the Android manifest.
const SCHEME: &str = "talebox";

/// The event a webview hears when a shared link arrives. The shell is the
/// only screen that configures a family, so it is the only listener.
pub const EV_PAIR: &str = "talebox://pair";

/// The last link, and how many we have seen. `current` is taken by the
/// webview at load, so a cold start's URL is not lost and a later page
/// reload does not act on it again.
#[derive(Default)]
pub(crate) struct Links(Mutex<(u64, Option<LinkVerdict>)>);

/// Registers the plugin's event and hands cold-start URLs to the shell.
///
/// Called from `lib.rs`'s setup, after the window exists and the core is up:
/// a link should land on a screen that can act on it, not on a window still
/// being built.
pub fn install<R: Runtime>(app: &AppHandle<R>) {
	app.manage(Links::default());

	let handle = app.clone();
	app.deep_link().on_open_url(move |event| {
		for url in event.urls() {
			deliver(&handle, url.as_str());
		}
	});

	// A cold start's URL was read from the argv (Linux/Windows) or the launch
	// intent (Android) before this listener existed; `get_current` is the one
	// read that catches both.
	match app.deep_link().get_current() {
		Ok(Some(urls)) => {
			for url in urls {
				deliver(app, url.as_str());
			}
		},
		Ok(None) => {},
		Err(err) => warn!("Couldn't read a deep link at startup: {err}"),
	}

	register_once(app);
}

/// One URL through the one parser, queued and announced. A refusal is
/// announced too: the parser's own sentence is what the person reads.
fn deliver<R: Runtime>(app: &AppHandle<R>, url: &str) {
	let mut verdict = core::link_verdict(url);
	match &verdict.reason {
		Some(reason) => warn!("A {SCHEME}:// link was refused: {reason}"),
		None => info!(
			"A {SCHEME}:// link names family {}",
			verdict.name.as_deref().unwrap_or("?")
		),
	}
	// A link is a person asking to see the app: a window hidden in the tray
	// must come forward, or the ask is answered invisibly.
	#[cfg(desktop)]
	crate::tray::raise(app);

	let links = app.state::<Links>();
	let mut guard = links.0.mlock();
	guard.0 += 1;
	verdict.seq = guard.0;
	guard.1 = Some(verdict.clone());
	drop(guard);
	core::emit(app, EV_PAIR, verdict);
}

/// The cold-start read: what the shell asks for once it is running. Takes
/// (never peeks), so a page reload does not re-open a link already acted on.
#[tauri::command]
pub fn deep_link_current<R: Runtime>(app: AppHandle<R>) -> Option<LinkVerdict> {
	app.state::<Links>().0.mlock().1.take()
}

/// An unpackaged build (a checkout run by hand, `cargo tauri dev`) has no
/// `.desktop` file declaring the scheme, so point the desktop at this build
/// once. A package installs its own handler and this does nothing.
#[cfg(desktop)]
fn register_once<R: Runtime>(app: &AppHandle<R>) {
	match app.deep_link().is_registered(SCHEME) {
		Ok(true) => {},
		Ok(false) => {
			if let Err(err) = app.deep_link().register_all() {
				warn!("Couldn't register {SCHEME}:// with the desktop: {err}");
			}
		},
		// macOS registers through the bundle, and a machine with no
		// `xdg-mime` has nothing to register with — both are non-events.
		Err(_) => {},
	}
}

#[cfg(not(desktop))]
fn register_once<R: Runtime>(_app: &AppHandle<R>) {}
