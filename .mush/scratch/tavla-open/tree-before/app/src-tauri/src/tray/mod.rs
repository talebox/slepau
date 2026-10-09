//! The desktop stays up.
//!
//! Closing the window used to end the process, and a process that isn't
//! running renews no session, drains no journal and mirrors nothing. D7's
//! renewal happens at the cliff, whenever that falls; the queue leaves for
//! home the moment the node answers; the mirror walks while nobody is
//! looking. All three need somebody home. So a close hides the window
//! instead, and this is how you find it again.
//!
//! The tray is not decoration, it is the **condition**. An app you can't
//! find and can't stop is worse than one you reopen, so if the tray refuses
//! to build — no status area, a session that doesn't do trays — nothing is
//! prevented and a close is a close, exactly as before
//! (docs/notifications.md, "The client half").
//!
//! ## Two backends, and why
//!
//! [`native`] is Tauri's own tray, which is the right answer on macOS and
//! Windows. On Linux it is not: there it wraps libayatana-appindicator,
//! which exports no `ContextMenu`, never forwards `Activate`, and names its
//! icon by absolute path — where the spec says icon *theme name*, so a host
//! that does a correct theme lookup finds nothing. Under swaybar all three
//! land at once: a red `:(` placeholder that ignores both mouse buttons. A
//! tray that registered, passed every check we knew how to make, and did
//! nothing at all.
//!
//! [`sni`] is ours: StatusNotifierItem and com.canonical.dbusmenu spoken
//! directly, which answers all three. The icon travels as pixels, so nobody
//! has to find a file. `Activate` reaches us, so a left click works even
//! where no menu can be drawn. And the menu is a real dbusmenu for the
//! hosts that draw one.
//!
//! ## The ways out that are not the tray
//!
//! Even so: a status area can render an icon perfectly and still be unable
//! to show a menu. swaybar is exactly that — `// TODO menu`, at the top of
//! `swaybar/tray/item.c` — and nothing we publish can change it. So the
//! tray is no longer the *only* way back in or out. A second `talebox-app`
//! raises this one; `talebox-app --quit` stops it; and the launcher entry
//! carries that as a Quit action, so it is a right-click away from wherever
//! a person starts apps (`lib.rs`, `pkg/talebox.desktop`).
//!
//! Which is the honest shape of the promise: the tray is the comfortable
//! path, not the load-bearing one.

use std::sync::atomic::{AtomicBool, Ordering};

use log::{info, warn};
use tauri::{AppHandle, Manager, Runtime};

mod icon;
#[cfg(not(target_os = "linux"))]
mod native;
#[cfg(target_os = "linux")]
mod sni;

#[cfg(not(target_os = "linux"))]
use native as backend;
#[cfg(target_os = "linux")]
use sni as backend;

/// The two things the menu does. Exactly two: this is a way back in and a
/// way out, not a second UI.
const OPEN: &str = "Open Talebox";
const QUIT: &str = "Quit";

/// True once a tray actually stands. Nothing may be prevented before it
/// does.
static STANDING: AtomicBool = AtomicBool::new(false);

/// Quit is the one exit that isn't prevented; this is how the event loop
/// knows which one it is looking at. Set by [`leave`], whoever asked —
/// the tray's menu item or another launch carrying `--quit`.
static LEAVING: AtomicBool = AtomicBool::new(false);

/// May a close be turned into a hide? Only with a tray up, and never once
/// somebody has actually asked to leave.
pub fn stays_up() -> bool {
	STANDING.load(Ordering::SeqCst) && !LEAVING.load(Ordering::SeqCst)
}

/// Puts a tray in the status area, or says in the log why it couldn't. The
/// answer is load-bearing: only a tray that stands earns the right to
/// prevent a close.
pub fn install<R: Runtime>(app: &AppHandle<R>) -> bool {
	match backend::build(app) {
		Ok(()) => {
			STANDING.store(true, Ordering::SeqCst);
			info!("Tray up: closing the window leaves Talebox running.");
			true
		},
		Err(err) => {
			// Not a bubble and not a dialog. The app works; it just closes
			// when you close it, which is what it did before this existed.
			warn!("No tray here ({err}); closing the window will quit.");
			false
		},
	}
}

/// Back to the front: shown, unminimised and focused — all three, because
/// on some desktops a hidden window that is merely shown comes back behind
/// whatever you were doing.
pub fn raise<R: Runtime>(app: &AppHandle<R>) {
	let Some(window) = app.get_webview_window("main") else {
		return;
	};
	window.unminimize().ok();
	window.show().ok();
	window.set_focus().ok();
}

/// Out of the way, still working. Only ever reached while [`stays_up`].
pub fn hide<R: Runtime>(app: &AppHandle<R>) {
	if let Some(window) = app.get_webview_window("main") {
		window.hide().ok();
	}
}

/// What a left click on the tray does, everywhere.
///
/// Away only if the window is genuinely in front of the person clicking:
/// visible but buried under something else means "I can't see it", and
/// hiding it then would be answering the opposite of what was asked. Ties
/// go to raising — worst case you get a window you already had.
pub fn toggle<R: Runtime>(app: &AppHandle<R>) {
	let Some(window) = app.get_webview_window("main") else {
		return;
	};
	let up = window.is_visible().unwrap_or(false)
		&& window.is_focused().unwrap_or(false)
		&& !window.is_minimized().unwrap_or(false);
	if up { hide(app) } else { raise(app) }
}

/// Really quit. `exit` carries a code, and a coded exit is the one the
/// event loop lets through — but the flag is set first anyway, so nothing
/// on the way out can hide the window instead.
pub fn leave<R: Runtime>(app: &AppHandle<R>) {
	info!("Quitting.");
	LEAVING.store(true, Ordering::SeqCst);
	app.exit(0);
}
