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
//! Two dead ends are recorded here because they are why this file is shaped the
//! way it is (both probed 2026-11-16):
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
//! under the pointer. Where the engine works, that is the same distance in the
//! same motion; where it does not — the machines this bug is for —
//! it is the only scroll there is. The document is never the page's to
//! scroll (`wheel.js` says why).
//!
//! **The page's answer is a glide, not a step** (owner, 2026-11-21: *"scroll not
//! working the same way as home, there's no inertia"*). Home's own document is
//! animated by the engine, and sampling it every frame from a real wheel
//! (`tests/wheel.rs`, the profile leg) gives the spec: one notch covers ~11% of
//! its distance in the first frame, half by ~10–20ms, 90% by ~40–50ms, and is
//! at rest 65–80ms after the event — and a burst of five notches overlaps into a
//! ~190ms run, which is the inertia the eye reads. `wheel.js` chases the
//! accumulated target with a critically damped approach rather than assigning
//! the distance, so a notch is the same motion here as there, a flick carries,
//! and a second notch retargets mid-flight without a hitch. It also keeps its
//! own float position per box: this engine keeps `scrollTop` on whole pixels
//! (`0.35` reads back `0`, measured 2026-11-21), so a touchpad's fractional step
//! has to be accumulated in the page and not in the box.
//!
//! **What this file carries is the wheel's shape, not its distance.** How far a
//! notch goes is the engine's own number for its own display — 168px on Wayland
//! and 112px under X11 on one machine, and fifteen axis units to a notch on the
//! one, one unit on the other (measured 2026-11-20/21, `tests/wheel.rs`) — so a
//! step computed *here*, from a constant, is a step for one display: islands
//! scrolled 1.5× too fast under X11, and the owner's own report is that class of
//! bug at fifteen (`app/TO_FIX.md`). The page measures the engine instead, on
//! the one box the engine scrolls itself.

use std::sync::atomic::{AtomicI64, Ordering};

use gtk::{gdk, glib, prelude::*};
use webkit2gtk::WebViewExt;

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
		let Some(wheel) = shape(event) else {
			// A stop event, or a wheel with nowhere to go: not ours to answer.
			return glib::Propagation::Proceed;
		};
		let (x, y) = point(&page, event);
		report(&wheel, x, y);
		let Wheel { dx, dy, nx, ny, .. } = wheel;
		let js = format!("window.__talebox_wheel__?.({x}, {y}, {dx}, {dy}, {nx}, {ny})");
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

/// A wheel, in the terms the page needs: which shape it is and how much of it.
///
/// A notched wheel says only a direction — `delta()` is `(0.0, 0.0)` and it is
/// the direction that moves the page — while a smooth (trackpad) event carries
/// fractional deltas of the display's own axis units and no direction worth
/// reading. One wheel is one or the other; nothing here guesses at a distance.
struct Wheel {
	/// The event's own deltas: a smooth event's, in the display's axis units;
	/// zero for a notched wheel.
	dx: f64,
	dy: f64,
	/// How many notches it is: ±1 on one axis for a notched wheel, zero for a
	/// smooth event. Which way a notch goes is GTK's own sign — `Up` moves the
	/// box up, which is what the engine does with the same event.
	nx: i32,
	ny: i32,
	direction: gdk::ScrollDirection,
}

impl Wheel {
	/// The raw shape, for the one log line: what the next person needs to
	/// calibrate anything against this display without a debugger.
	fn shape(&self) -> String {
		match (self.nx, self.ny) {
			(0, 0) => format!("smooth dx={:+.2} dy={:+.2}", self.dx, self.dy),
			_ => format!(
				"notch {:?} nx={:+} ny={:+}",
				self.direction, self.nx, self.ny
			),
		}
	}
}

/// The wheel's shape, or `None` for a stop event.
///
/// `Smooth` with both deltas zero is the end of a gesture, and a direction this
/// code cannot guess at is not one it should move anything for.
fn shape(event: &gdk::EventScroll) -> Option<Wheel> {
	let (dx, dy) = event.delta();
	if dx != 0.0 || dy != 0.0 {
		return Some(Wheel {
			dx,
			dy,
			nx: 0,
			ny: 0,
			direction: event.direction(),
		});
	}
	let (nx, ny) = match event.direction() {
		gdk::ScrollDirection::Up => (0, -1),
		gdk::ScrollDirection::Down => (0, 1),
		gdk::ScrollDirection::Left => (-1, 0),
		gdk::ScrollDirection::Right => (1, 0),
		_ => return None,
	};
	Some(Wheel {
		dx: 0.0,
		dy: 0.0,
		nx,
		ny,
		direction: event.direction(),
	})
}

/// One line per gesture, never per event.
///
/// A wheel arrives in bursts (a trackpad at ~60 Hz) and the terminal that ran
/// the app is the only place this can be read from — the webview's own console
/// never reaches it (`app/readme.md`). One line per gesture is a wheel that can
/// be diagnosed without drowning the log in itself; the page's answer to it is
/// one `console.info` per gesture — its events, what the engine moves home for
/// them, and what the island got — copied to the same log by `bridge.js`. The
/// shape is the line's whole point: a notch and a smooth event are different
/// lengths on different displays, and the page's step is measured from the
/// engine's own answer to the same shape.
fn report(wheel: &Wheel, x: f64, y: f64) {
	/// A gap this long ends a gesture. Long enough to separate two flicks,
	/// short enough that a lost wheel is visible on the first notch.
	const GESTURE_MS: i64 = 250;
	static LAST: AtomicI64 = AtomicI64::new(0);
	let now = glib::monotonic_time() / 1000;
	if now - LAST.load(Ordering::Relaxed) < GESTURE_MS {
		return;
	}
	LAST.store(now, Ordering::Relaxed);
	let shape = wheel.shape();
	log::info!("wheel: {shape} at ({x:.0}, {y:.0})");
}

/// The page's end of the same wheel: which box under the pointer may move, and
/// how far the engine's own step says that shape goes. Injected as an init
/// script (`lib.rs`), so it is there before any bundle boots.
pub const PAGE: &str = include_str!("wheel.js");
