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
//! find and can't stop is worse than one you reopen, so if the tray
//! refuses to build — no status area, a session that doesn't do trays —
//! nothing is prevented and a close is a close, exactly as before
//! (docs/notifications.md, "The client half").
//!
//! Desktop only. A phone has a launcher and a task switcher; it does not
//! need a tray, and Android would rather we didn't hold anything open.

use std::sync::atomic::{AtomicBool, Ordering};

use log::{info, warn};
use tauri::{
	AppHandle, Manager, Runtime,
	menu::{Menu, MenuItem},
	tray::TrayIconBuilder,
};

/// The two things the menu does. Exactly two: this is a way back in and a
/// way out, not a second UI.
const OPEN: &str = "open";
const QUIT: &str = "quit";

/// True once a tray actually stands. Nothing may be prevented before it
/// does.
static STANDING: AtomicBool = AtomicBool::new(false);

/// The tray's Quit is the one exit that isn't prevented; this is how the
/// event loop knows which one it is looking at.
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
	match build(app) {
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

fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
	let open = MenuItem::with_id(app, OPEN, "Open Talebox", true, None::<&str>)?;
	let quit = MenuItem::with_id(app, QUIT, "Quit", true, None::<&str>)?;
	let menu = Menu::with_items(app, &[&open, &quit])?;
	let mut tray = TrayIconBuilder::with_id("talebox")
		.tooltip("Talebox")
		.menu(&menu)
		// A left click is how most people expect to reach a tray menu, and
		// on the desktops that only fire it there, the alternative is an
		// icon that does nothing at all.
		.show_menu_on_left_click(true)
		.on_menu_event(|app, event| match event.id().as_ref() {
			OPEN => raise(app),
			QUIT => leave(app),
			_ => {},
		});
	// The window's icon is the app's icon; a tray without one is a gap in
	// the status area, but it is still a tray, so this doesn't refuse.
	if let Some(icon) = app.default_window_icon() {
		tray = tray.icon(icon.clone());
	}
	tray.build(app)?;
	Ok(())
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

/// Really quit. `exit` carries a code, and a coded exit is the one the
/// event loop lets through — but the flag is set first anyway, so nothing
/// on the way out can hide the window instead.
fn leave<R: Runtime>(app: &AppHandle<R>) {
	info!("Quitting.");
	LEAVING.store(true, Ordering::SeqCst);
	app.exit(0);
}
