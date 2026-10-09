//! macOS and Windows: Tauri's own tray, which is the right answer there.
//!
//! Both platforms have one real status-area API, `tray-icon` speaks it, and
//! the menu it builds is drawn by the system. None of what makes the Linux
//! path its own file applies — this is the original tray, kept, with the
//! rounded icon from [`super::icon`] so the two doors look alike.
//!
//! Not built on Linux, and so **not covered by `cargo check` on the dev
//! box**: keep it boring, and mirror any behaviour change in
//! [`super::sni`].

use std::error::Error;

use tauri::{
	AppHandle, Manager, Runtime,
	image::Image,
	menu::{Menu, MenuItem},
	tray::TrayIconBuilder,
};

/// Menu item ids, which are the platform's handle on each row — the labels
/// themselves live in `mod.rs` so both backends say the same words.
const OPEN_ID: &str = "open";
const QUIT_ID: &str = "quit";

/// One square, big enough for a Retina menu bar; the system scales down.
const SIZE: u32 = 64;

pub fn build<R: Runtime>(app: &AppHandle<R>) -> Result<(), Box<dyn Error>> {
	let open = MenuItem::with_id(app, OPEN_ID, super::OPEN, true, None::<&str>)?;
	let quit = MenuItem::with_id(app, QUIT_ID, super::QUIT, true, None::<&str>)?;
	let menu = Menu::with_items(app, &[&open, &quit])?;
	let mut tray = TrayIconBuilder::with_id("talebox")
		.tooltip("Talebox")
		.menu(&menu)
		// A left click is how most people expect to reach a tray menu, and
		// on the desktops that only fire it there, the alternative is an
		// icon that does nothing at all. (Linux answers a left click with
		// the window itself — there the menu may be undrawable.)
		.show_menu_on_left_click(true)
		.on_menu_event(|app, event| match event.id().as_ref() {
			OPEN_ID => super::raise(app),
			QUIT_ID => super::leave(app),
			_ => {},
		});
	// The window's icon is the app's icon; a tray without one is a gap in
	// the status area, but it is still a tray, so this doesn't refuse.
	if let Some(icon) = app.default_window_icon() {
		let rgba = super::icon::rounded(icon, SIZE);
		tray = tray.icon(Image::new_owned(rgba, SIZE, SIZE));
	}
	tray.build(app)?;
	Ok(())
}
