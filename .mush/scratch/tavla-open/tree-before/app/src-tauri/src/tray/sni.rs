//! Linux's tray, spoken directly.
//!
//! StatusNotifierItem is a D-Bus interface and a menu is a second one
//! (com.canonical.dbusmenu). Nothing about either needs GTK, and going
//! through libayatana-appindicator to reach them costs all three things
//! that make a tray a tray:
//!
//! - **The icon.** appindicator publishes `IconName` as an absolute path to
//!   a PNG under `$XDG_RUNTIME_DIR` and no `IconPixmap` at all. The spec
//!   says `IconName` is an icon *theme* name; a host that looks one up
//!   properly — swaybar does — searches for `…/<that whole path>.png.png`,
//!   finds nothing, and draws its own placeholder. Here the icon travels as
//!   pixels, so there is nothing to look up.
//! - **The click.** appindicator's item exports `Activate` but never
//!   forwards it, and exports no `ContextMenu` whatsoever. Here `Activate`
//!   arrives as [`Tray::activate`] and does the obvious thing.
//! - **The menu.** ksni serves the dbusmenu itself, so the hosts that draw
//!   menus get a real one.
//!
//! What this still cannot fix is a host with no menu support at all —
//! swaybar reads the `Menu` property and never uses it. That is why a left
//! click is a whole interaction here (show/hide) rather than "open the
//! menu": on such a bar it is the only gesture there is, and `mod.rs`
//! carries the ways out that need no status area.

use std::error::Error;

use ksni::{Icon, MenuItem, ToolTip, Tray, TrayMethods, menu::StandardItem};
use tauri::{AppHandle, Runtime};

/// The ladder of sizes we offer. A host picks the pixmap closest to its own
/// height and scales from there, so a few rungs beat one big square:
/// swaybar's bar is ~22px tall, a HiDPI panel's four times that.
const SIZES: [u32; 5] = [16, 24, 32, 48, 64];

struct Talebox<R: Runtime> {
	app: AppHandle<R>,
	/// Rendered once at install: the window icon never changes, and a
	/// property read is not the place to be resampling anything.
	icons: Vec<Icon>,
}

impl<R: Runtime> Tray for Talebox<R> {
	/// Unique to this app and the same every session, which is what the
	/// spec asks for and what lets a panel remember where we sit.
	fn id(&self) -> String { "talebox".into() }

	fn title(&self) -> String { "Talebox".into() }

	fn tool_tip(&self) -> ToolTip {
		ToolTip {
			title: "Talebox".into(),
			description: "Your notes, going home".into(),
			..Default::default()
		}
	}

	fn icon_pixmap(&self) -> Vec<Icon> { self.icons.clone() }

	/// A left click, on every host that has one. Deliberately *not*
	/// `MENU_ON_ACTIVATE` (ksni's default, left alone): that sets
	/// `ItemIsMenu`, which tells swaybar to answer a left click with
	/// `ContextMenu` instead — a menu it cannot draw — and we would be back
	/// to an icon that does nothing.
	fn activate(&mut self, _x: i32, _y: i32) { super::toggle(&self.app); }

	/// Middle click. The same thing: it is the other gesture a bar with no
	/// menus can deliver, and doing nothing with it would be a waste.
	fn secondary_activate(&mut self, _x: i32, _y: i32) { super::toggle(&self.app); }

	fn menu(&self) -> Vec<MenuItem<Self>> {
		vec![
			StandardItem {
				label: super::OPEN.into(),
				activate: Box::new(|tray: &mut Self| super::raise(&tray.app)),
				..Default::default()
			}
			.into(),
			MenuItem::Separator,
			StandardItem {
				label: super::QUIT.into(),
				activate: Box::new(|tray: &mut Self| super::leave(&tray.app)),
				..Default::default()
			}
			.into(),
		]
	}
}

/// Stand the tray up, or say why not.
///
/// The error is the useful part: ksni registers with the
/// StatusNotifierWatcher and asks whether any host is listening, so a
/// failure here means "nothing will ever show this" and not merely "the
/// object exists". That is a far better answer than the one we used to act
/// on, which was only ever "the object exists".
pub fn build<R: Runtime>(app: &AppHandle<R>) -> Result<(), Box<dyn Error>> {
	let tray = Talebox {
		app: app.clone(),
		icons: pixmaps(app),
	};
	// `setup` runs before the event loop, on the main thread, with Tauri's
	// tokio runtime already up — the same place `shell.start` is awaited.
	let handle = tauri::async_runtime::block_on(tray.spawn())?;
	// The service is its own task and outlives this handle; we keep it only
	// so the channel it holds stays open for as long as the process does,
	// rather than depending on what a closed one does to ksni's loop.
	std::mem::forget(handle);
	Ok(())
}

/// The app icon as ARGB32 pixmaps, one per rung of [`SIZES`].
///
/// Premultiplied, which the SNI spec declines to say either way. The hosts
/// that read pixmaps here hand the buffer straight to cairo as
/// `CAIRO_FORMAT_ARGB32`, and that format *is* premultiplied; Qt's readers
/// assume it isn't. Only the corners' anti-aliased pixels differ under
/// either reading — everything inside the rounded square is opaque, where
/// the two are the same bytes — so this follows the one we can point at.
fn pixmaps<R: Runtime>(app: &AppHandle<R>) -> Vec<Icon> {
	let Some(src) = app.default_window_icon() else {
		// No embedded icon is a build problem, not a runtime one, and a
		// tray with a gap where its icon goes is still a working tray.
		log::warn!("No app icon to put in the tray.");
		return Vec::new();
	};
	SIZES
		.iter()
		.map(|&size| {
			let rgba = super::icon::rounded(src, size);
			let data = rgba
				.as_chunks::<4>()
				.0
				.iter()
				.flat_map(|px| {
					let a = px[3] as u32;
					let pm = |c: u8| ((c as u32 * a + 127) / 255) as u8;
					// Network byte order, so the alpha byte leads.
					[px[3], pm(px[0]), pm(px[1]), pm(px[2])]
				})
				.collect();
			Icon {
				width: size as i32,
				height: size as i32,
				data,
			}
		})
		.collect()
}
