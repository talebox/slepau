//! The wheel, which the desktop's engine keeps to itself.
//!
//! WebKitGTK (2.54 here) scrolls in its own UI process. The document moves, but
//! the page never sees a `wheel` event — a listener on `window` and one on the
//! scroller both never fire, while a `scroll` listener does (measured twice,
//! 2026-11-02) — and an inner `overflow: auto` box never moves at all. That is
//! home's shape and nothing else's: home scrolls the **document**, the one
//! scroller the UI process handles itself. Every other pose scrolls an inner
//! box inside an island that may not scroll (`shell.scss` says why), so those
//! poses had no wheel: *the desktop talebox-app does not scroll at all*
//! (owner, 2026-11-02).
//!
//! Two dead ends are recorded here because they are why this file is shaped
//! the way it is (both probed 2026-11-16):
//!
//! - An `EventControllerScroll` on the **webview widget** never fired: the
//!   wheel is the scrolling thread's before GTK asks that widget anything.
//! - `tao`'s window `scroll_event` is no road either — it only forwards a
//!   `MouseWheel` that tauri-runtime-wry never reads.
//!
//! What is left is the one place GTK already holds the event: the **toplevel's
//! own `scroll-event`**, which fires for a wheel the webview returned `false`
//! on. That `false` is not a promise, and measuring it bought a warning: this
//! engine scrolls in its scrolling thread and answers `false` anyway, and a
//! wheel it *does* scroll is still dispatched to the page (2026-11-20). So the
//! window cannot tell a wheel that landed from one that was dropped, and does
//! not try: it carries every wheel over, and the page (`wheel.js`) moves the box
//! under the pointer by the engine's own measured step. Where the engine works,
//! that is the same distance in one step instead of a glide; where it does not
//! — the machines this bug is for — it is the only scroll there is. The
//! document is never the page's to scroll (`wheel.js` says why).

use std::sync::atomic::{AtomicI64, Ordering};

use gtk::{gdk, glib, prelude::*};
use webkit2gtk::WebViewExt;

/// One notched wheel, in CSS pixels.
///
/// Not chosen: measured 2026-11-20 by giving this engine's own document one
/// notch at a time on the display this app runs on (Wayland — 167px a notch,
/// three notches 500px). A wheel over an island then lands where the same
/// wheel over home lands, which is the whole point of taking the event.
///
/// It is *this* display's number and no other's: the same notch moves the same
/// engine 54px under X11, where three of them are 162px. That is not a gap to
/// paper over — X11 is the one place the engine scrolls an island's own box by
/// itself, so the fallback (the page being given no wheel at all) is never
/// reached there.
pub const NOTCH: f64 = 167.0; // `pub` for the probe's failure line

/// A smooth (trackpad) event's delta is the display's own scroll unit, not
/// pixels: the same measurement, per unit — this engine moves its document
/// 11.1px per axis unit on Wayland (15 units, one notch, is the [`NOTCH`]
/// above), and the wheel over an island should move it the same.
const UNIT: f64 = NOTCH / 15.0;

/// Wire this window's wheel to the page it shows.
///
/// `window` is the toplevel (any `gtk::Window` will do — the app's is a
/// `gtk::ApplicationWindow`, the probe's is a plain one), and `page` is the
/// `WebKitWebView` to hand the wheel to. Both must live as long as the
/// connection, which is why the page is cloned into the handler.
pub fn attach<W: IsA<gtk::Window> + IsA<gtk::Widget>>(
	window: &W,
	page: &webkit2gtk::WebView,
) {
	let page = page.clone();
	window.connect_scroll_event(move |_, event| {
		let Some((dx, dy)) = pixels(event) else {
			// A stop event, or a wheel with nowhere to go: not ours to answer.
			return glib::Propagation::Proceed;
		};
		let (x, y) = point(&page, event);
		report(dx, dy, x, y);
		let js = format!("window.__talebox_wheel__?.({x}, {y}, {dx}, {dy})");
		page.evaluate_javascript(&js, None, None, None::<&gtk::gio::Cancellable>, |_| {});
		// Nothing above a toplevel is listening; `Stop` keeps it that way.
		glib::Propagation::Stop
	});
}

/// Where the wheel is, in the page's own coordinates.
///
/// The event carries root-window coordinates, and GTK3 measures those in
/// device-independent pixels — the same unit WebKit lays the page out in — so
/// the only work is subtracting the webview's own origin. A point outside the
/// page's box hit-tests to nothing and scrolls nothing; that is the wanted
/// answer, so there is nothing to clamp.
fn point(page: &webkit2gtk::WebView, event: &gdk::EventScroll) -> (f64, f64) {
	let (rx, ry) = event.root();
	let (wx, wy) = page.window().map(|w| w.root_origin()).unwrap_or((0, 0));
	(rx - f64::from(wx), ry - f64::from(wy))
}

/// The wheel's motion in CSS pixels.
///
/// A trackpad sends fractional deltas of its own (`GDK_SCROLL_SMOOTH`, the
/// only direction that carries them), a notched wheel only a direction — and
/// the engine's step for that notch is one of ours.
fn pixels(event: &gdk::EventScroll) -> Option<(f64, f64)> {
	let (dx, dy) = event.delta();
	if dx != 0.0 || dy != 0.0 {
		return Some((dx * UNIT, dy * UNIT));
	}
	match event.direction() {
		gdk::ScrollDirection::Up => Some((0.0, -NOTCH)),
		gdk::ScrollDirection::Down => Some((0.0, NOTCH)),
		gdk::ScrollDirection::Left => Some((-NOTCH, 0.0)),
		gdk::ScrollDirection::Right => Some((NOTCH, 0.0)),
		// `Smooth` with both deltas zero is a stop; a new direction is not one
		// this code can guess at.
		_ => None,
	}
}

/// One line per gesture, never per event.
///
/// A wheel arrives in bursts (a trackpad at ~60 Hz) and the terminal that ran
/// the app is the only place this can be read from — the webview's own console
/// never reaches it (`app/readme.md`). One line per gesture is a wheel that can
/// be diagnosed without drowning the log in itself; the page's answer to it is
/// one `console.debug` per decision, copied to the same log under
/// `LOG_LEVEL=debug`.
fn report(dx: f64, dy: f64, x: f64, y: f64) {
	/// A gap this long ends a gesture. Long enough to separate two flicks,
	/// short enough that a lost wheel is visible on the first notch.
	const GESTURE_MS: i64 = 250;
	static LAST: AtomicI64 = AtomicI64::new(0);
	let now = glib::monotonic_time() / 1000;
	if now - LAST.load(Ordering::Relaxed) < GESTURE_MS {
		return;
	}
	LAST.store(now, Ordering::Relaxed);
	log::info!("wheel: {dx:+.0} {dy:+.0} at ({x:.0}, {y:.0})");
}

/// The page's end of the same wheel: which box under the pointer may move, and
/// by how much. Injected as an init script (`lib.rs`), so it is there before
/// any bundle boots.
pub const PAGE: &str = include_str!("wheel.js");
