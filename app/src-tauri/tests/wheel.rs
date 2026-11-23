//! The wheel, in two halves: the page's, and the window's.
//!
//! ```sh
//! cargo test -p talebox-app --test wheel -- --nocapture   # the page's half; the window's skips
//! ```
//!
//! **The page's half** (`the_page_half_*`) drives `wheel.js` itself, in a real
//! `WebKitWebView`, through the one seam `wheel.rs` uses:
//! `window.__talebox_wheel__(x, y, dx, dy, nx, ny)`. No GDK event and no
//! toplevel on the path, so a notch, a smooth delta, fifteen of those units
//! adding up to the notch, a stream of fractional ones, reduced motion and the
//! glide's own shape are all provable on any machine with a webview. The view
//! is laid out in a `GtkWindow` that is realised but **never shown** — no
//! window opens on anybody's session, and the view still has the 600x400 it
//! needs to hit-test and scroll — and its frames are the page's own (`CLOCK`),
//! because a view nobody shows has no compositor's display link to give it
//! `requestAnimationFrame`.
//!
//! **The window's half** (`the_window_carries_the_wheel_*`) is the wiring: a
//! real toplevel, `wheel.rs::attach`, a real wheel from an X pointer, and the
//! same six gestures on home and on an island, side by side.
//!
//! **On a plain run it asserts nothing.** With no flag set it prints one `skip:`
//! line and returns **before creating a window**; with `WHEEL_NESTED=1` alone it
//! creates the window, wires `attach`, and returns with a `note:` before playing
//! a wheel. So what a plain `cargo test` proves about the desktop wheel path is
//! the page's half only: every assertion about a real wheel reaching a real
//! toplevel is behind the two flags below, and a run without them must not be
//! read as green. It needs what a plain run does not have — a real wheel (XTest
//! `xdotool` notches) at a window of the probe's own, with the pointer and the
//! display link a shown window gets. On a session display the webview's scrolling
//! thread can consume the wheel before the toplevel sees it (`the window heard 0
//! wheel(s)`, measured on both backends), so a window opened there would prove
//! nothing and would open a window on somebody's screen.
//!
//! **What a person must do**, from the repo root, with `xdotool` on `PATH` and
//! the display the probe's own, never the session's:
//!
//! ```sh
//! mkdir -p /tmp/wheel-probe && printf 'xwayland enable\n' > /tmp/wheel-probe/sway.conf
//! XDG_RUNTIME_DIR=/tmp/wheel-probe WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 \
//!     sway --config /tmp/wheel-probe/sway.conf &            # gives an Xwayland, :1
//! DISPLAY=:1 GDK_BACKEND=x11 WHEEL_NESTED=1 WHEEL_PROBE=1 \
//!     cargo test -p talebox-app --test wheel -- --nocapture # the window's half runs
//! ```
//!
//! **What each flag buys, exactly.** `WHEEL_NESTED=1` is the permission, not the
//! capability: it says "the display you were handed is the probe's own", and
//! without it the window's half stops before any window exists. With it the probe
//! may put the window at the origin (a headless compositor's window is invisible
//! to everyone but the probe) and rely on the display link a shown window gets —
//! an unshown window has no `requestAnimationFrame` clock the glide could be
//! measured on. `WHEEL_PROBE=1` is what actually plays the wheel: XTest `xdotool`
//! notches at wherever the pointer is, then the engine's own step on its own
//! scroller, home's document, against an island's, over the same six gestures —
//! and the `heard > 0` assertion that the toplevel saw one of them. It assumes no
//! number: the step is measured, not written down, because it is 168px a notch on
//! Wayland and 112px under `GDK_BACKEND=x11` on one machine (2026-11-21). It
//! touches no `/dev/uinput`: `WHEEL_UINPUT=1` is the other mouse, the only road
//! into a Wayland session and the one that drives the pointer of whoever is
//! sitting at the machine — not what this recipe runs.
//!
//! The pages are `shell.scss`'s shape reduced to the scroll seam; the real
//! sheet's numbers are `web/e2e/pixels/scroll.mjs`'s job, not this one's.

use std::{
	cell::RefCell,
	collections::HashMap,
	io::{BufRead, BufReader, Write},
	net::{TcpListener, TcpStream},
	rc::Rc,
	time::{Duration, Instant, SystemTime},
};

use gtk::{gdk, prelude::*};
use webkit2gtk::WebViewExt;

/// An island: the body clips, `#island` is the view and clips, and the view
/// inside it scrolls (`shell.scss`, and every island's `.doc`/`.main`/`.room`).
const ISLAND: &str = r#"<!doctype html><html><head><meta charset="utf-8"><style>
html, body { margin: 0; padding: 0; height: 100%; overflow: hidden; }
body { display: flex; flex-direction: column; }
#island { position: relative; flex: 1; min-height: 0; contain: layout paint; overflow: hidden; }
.doc { position: absolute; inset: 0; overflow: auto; }
p { height: 40px; margin: 0; }
</style></head><body><main id="island"><div class="doc">TALL</div></main></body></html>"#;

/// Home: the document is the scroller, and the engine already does this one.
const DOCUMENT: &str = r#"<!doctype html><html><head><meta charset="utf-8"><style>
html, body { margin: 0; padding: 0; }
body { min-height: 100%; overflow-y: auto; }
p { height: 40px; margin: 0; }
</style></head><body>TALL</body></html>"#;

/// Both at once: an island pinned over a document that scrolls under it (
/// `position: fixed`, so scrolling the document leaves the island where the
/// pointer is). The one page where a step can be learned *and* spent without a
/// reload — the simulated leg's whole reason to exist.
const BOTH: &str = r#"<!doctype html><html><head><meta charset="utf-8"><style>
html, body { margin: 0; padding: 0; }
body { min-height: 100%; }
#island { position: fixed; inset: 0 0 auto 0; height: 200px; contain: layout paint; overflow: hidden; }
.doc { position: absolute; inset: 0; overflow: auto; }
p { height: 40px; margin: 0; }
</style></head><body><main id="island"><div class="doc">TALL</div></main>TALL</body></html>"#;

fn tall(page: &str) -> String { page.replace("TALL", &"<p>line</p>".repeat(150)) }

/// A sampler, defined in the page: every change of one expression's value, with
/// the wall-clock millisecond it was first seen.
///
/// One notch is not one position: the engine *animates* its own scroll, so the
/// distance it covers is a function of time and the endpoint is only the last
/// sample of it. Three roads that all land on the frame the box moved — the
/// `scroll` event the engine does dispatch, `requestAnimationFrame`, and a 2ms
/// timer for a scroll that lands without either — deduplicated on the value, so
/// what comes out is the engine's own curve rather than this harness's poll
/// rate. `performance.timeOrigin + performance.now()` is the wall clock, in
/// milliseconds, so a point can be measured from the wheel that caused it.
///
/// The window's half runs this on a shown window's real display link; the
/// page's half reads the same curve out frame by frame (`curve`).
const SAMPLER: &str = r#"
window.__start_profile__ = (js) => {
	const get = new Function('return (' + js + ')')
	const pts = (window.__pts = [])
	const rec = () => {
		const v = get()
		const t = performance.timeOrigin + performance.now()
		if (!pts.length || pts[pts.length - 1][1] !== v) pts.push([t, v])
	}
	window.__rec = rec
	if (window.__tick) cancelAnimationFrame(window.__tick)
	if (window.__timer) clearInterval(window.__timer)
	const tick = () => { rec(); window.__tick = requestAnimationFrame(tick) }
	window.__tick = requestAnimationFrame(tick)
	window.__timer = setInterval(rec, 2)
	if (!window.__scroll_hooked) {
		window.__scroll_hooked = true
		window.__on_scroll = () => window.__rec && window.__rec()
		addEventListener('scroll', () => window.__on_scroll && window.__on_scroll(), true)
	}
	return 'sampling'
}
window.__stop_profile__ = () => {
	if (window.__tick) cancelAnimationFrame(window.__tick)
	if (window.__timer) clearInterval(window.__timer)
	window.__tick = window.__timer = 0
	return 'stopped'
}
"#;

/// One wheel exactly as the toplevel saw it, before `wheel.rs` reads the shape
/// out of it — the calibration line the probe prints.
#[derive(Clone, Debug)]
struct Raw {
	dx: f64,
	dy: f64,
	direction: gdk::ScrollDirection,
}

impl Raw {
	fn smooth(&self) -> bool { self.direction == gdk::ScrollDirection::Smooth }
}

impl std::fmt::Display for Raw {
	fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
		write!(
			f,
			"{}{:+.2},{:+.2} {:?}",
			if self.smooth() { "smooth " } else { "notch " },
			self.dx,
			self.dy,
			self.direction
		)
	}
}

/// Record every wheel the window takes, without changing what the app does
/// with it: connected **before** `attach`, and `Proceed` hands the same event
/// on to `wheel.rs`'s own handler, which is the one that answers `Stop`.
fn watch(window: &gtk::Window) -> Rc<RefCell<Vec<Raw>>> {
	let seen = Rc::new(RefCell::new(Vec::new()));
	let log = seen.clone();
	window.connect_scroll_event(move |_, event| {
		let (dx, dy) = event.delta();
		log.borrow_mut().push(Raw {
			dx,
			dy,
			direction: event.direction(),
		});
		gtk::glib::Propagation::Proceed
	});
	seen
}

#[test]
fn the_page_half_scrolls_the_island_by_the_wheels_own_step() { on_gtk(page_half); }

/// The page's half, as a body rather than a test: see `on_gtk` for why it runs
/// on the harness's one GTK thread.
fn page_half() {
	if gtk::init().is_err() {
		eprintln!("SKIP: no display — this probe needs one (`gtk::init` failed)");
		return;
	}
	// A real webview, laid out and hit-testable, with no window on anybody's
	// screen. No GDK event is on this half's path at all: every gesture below is
	// `window.__talebox_wheel__` called exactly as `wheel.rs` calls it, and the
	// page's frames are its own (`CLOCK`) — a view nobody shows has no display
	// link to run one.
	let (_host, page) = hosted();
	// The skeleton above is the shape; `WHEEL_PAGE=<file>` puts the real sheet
	// in its place, which is how a rule that stops the engine scrolling an
	// island was found (2026-11-20).
	let island = std::env::var("WHEEL_PAGE")
		.map(|path| std::fs::read_to_string(path).expect("WHEEL_PAGE is readable"))
		.unwrap_or_else(|_| tall(ISLAND));
	let server = Server::start(vec![
		("/island", island.clone()),
		("/home", tall(DOCUMENT)),
		("/both", tall(BOTH)),
	]);

	// ── 1. the page's half: a notch moves a notch, a unit its own step ─────
	open_page(&page, &server.url("/island"), true);
	let notch = hand(&page, 300.0, 200.0, 0.0, 0.0, 0, 1);
	let unit = hand(&page, 300.0, 200.0, 0.0, 1.0, 0, 0) - notch;
	println!("island: one notch moved {notch:.1}px, one unit {unit:.2}px");
	assert!(notch > 0.0, "a notch did not move the island at all");
	assert!(unit > 0.0, "a smooth unit did not move the island at all");

	// The delta half — the multiplication a hardcoded pixels-per-unit used to
	// be, and the one that made an island fifteen times slower than home on a
	// display whose notch is a single axis unit: the units have to add up to
	// the notch above, on whatever display this runs.
	let whole = hand(&page, 300.0, 200.0, 0.0, 15.0, 0, 0) - notch - unit;
	println!("island: fifteen units moved {whole:.1}px where one notch moved {notch:.1}");
	assert!(
		near(whole, notch),
		"fifteen units moved {whole:.1}px where a notch moves {notch:.1}px"
	);

	set(&page, "document.querySelector('.doc').scrollTop", 0.0);
	let moved = hand(&page, 300.0, 200.0, 0.0, 0.0, 0, -2);
	println!("island: a wheel up clamps at the top ({moved})");
	assert!(moved == 0.0, "a wheel up at the top should stop at the top");

	// ── 1b. the step arrives as motion, not as a jump ──────────────────────
	//
	// The distance is leg 1's; this is the *shape*. Sampled every frame, one
	// notch has to occupy frames — a page that assigns the whole step on the
	// call is a step here (10-90% in one change), and that is the cell a
	// regression to `scrollTop += dy` turns red.
	set(&page, "document.querySelector('.doc').scrollTop", 2000.0);
	frames(&page, 4);
	eval_json(&page, "void window.__talebox_wheel__(300, 200, 0, 0, 0, 1)");
	let glide = Profile::new("1 notch", 0.0, curve(&page, 24));
	glide.print("page");
	glide.trace("page");
	assert!(glide.total() > 0.0, "the notch moved nothing to profile");
	// A step is two changes a frame apart; a glide is several changes over a
	// span of frames. 25ms is half a frame's worth of margin, not a curve.
	assert!(
		glide.points.len() >= 4 && glide.rise() >= 25.0,
		"an island notch arrived in one step: {:.1}px over {} change(s), 10-90% in {:.1}ms",
		glide.total(),
		glide.points.len(),
		glide.rise()
	);

	// ── 1b′. the page says what it did, in one line per gesture ────────────
	//
	// The number the owner's report can be: `bridge.js` copies the webview's
	// console into the app's log, so this is the line that appears in the
	// terminal beside `wheel.rs`'s raw shape — events, what home gets for them,
	// and what the island got.
	let logged = wait_log(&page);
	println!("wheel.js's own line: {logged}");
	assert!(
		logged.contains("gesture:") && logged.contains("home"),
		"the page did not log its gesture: {logged}"
	);

	// ── 1c. the fraction of a touchpad's step is ours to keep ──────────────
	//
	// A smooth event is worth a fraction of a pixel, and there are hundreds of
	// them in a gesture. `scrollTop` reads back through the engine's own pixel
	// grid, so `top + step` computed from a read-back is a step rounded before
	// it is ever applied — the island ends short while home, which the engine
	// moves in one go, does not. The accumulator is the fix: the float position
	// lives in the page, the box is only ever written.
	let unit = number(&page, "window.__talebox_wheel__.step.unit");
	set(&page, "document.querySelector('.doc').scrollTop", 0.0);
	frames(&page, 4);
	let one = number(
		&page,
		"(() => { const el = document.querySelector('.doc'); el.scrollTop = 0.35; return el.scrollTop })()",
	);
	println!("fraction: the engine keeps 0.35px as {one:.3}px");
	set(&page, "document.querySelector('.doc').scrollTop", 0.0);
	let reread = number(
		&page,
		"((el) => { el.scrollTop = 0; for (let i = 0; i < 40; i++) el.scrollTop = el.scrollTop + 0.35; return el.scrollTop })(document.querySelector('.doc'))",
	);
	println!(
		"fraction: forty 0.35px steps added to a re-read scrollTop land at {reread:.2}px where they sum to 14.00"
	);
	for (px, events) in [(0.35, 40_u32), (0.55, 60)] {
		set(&page, "document.querySelector('.doc').scrollTop", 0.0);
		frames(&page, 4);
		let moved = stream(&page, px, events, unit);
		let sum = px * f64::from(events);
		println!(
			"fraction: {events} × {px}px of smooth events moved the box {moved:.2}px of {sum:.2}"
		);
		assert!(
			(moved - sum).abs() <= 1.0,
			"{events} × {px}px sums to {sum:.2}px but the box moved {moved:.2}px"
		);
	}

	// ── 1d. reduced motion: the jump is the whole gesture ──────────────────
	//
	// The setting the rest of the app asks the same question of
	// (`web/common/utils/expand.js`, `stores/cover.js`): under it the box is
	// put where the gesture said, in one write, with no frames in between.
	set(&page, "document.querySelector('.doc').scrollTop", 2000.0);
	frames(&page, 4);
	eval_json(
		&page,
		"window.__real_match_media = window.matchMedia; \
		 window.matchMedia = () => ({ matches: true }); \
		 delete window.__talebox_wheel__; 'calm'",
	);
	install(&page);
	let before = number(&page, BOX);
	eval_json(&page, "void window.__talebox_wheel__(300, 200, 0, 0, 0, 1)");
	// No frame has been stepped: whatever the call itself did is the gesture.
	let jumped = number(&page, BOX) - before;
	let mut points = vec![(0.0, before)];
	points.extend(curve(&page, 8).into_iter().filter(|(_, at)| *at != before));
	let still = Profile::new("1 notch, calm", 0.0, points);
	still.print("page");
	println!(
		"page: reduced motion moved {:.1}px in {} change(s) over {:.1}ms",
		still.total(),
		still.points.len(),
		still.rest()
	);
	assert!(
		near(jumped, notch),
		"reduced motion moved {jumped:.1}px on the call where the notch is {notch:.1}px"
	);
	assert!(
		still.rise() <= 10.0 && still.points.len() <= 3,
		"reduced motion still glided: {:.1}px over {} change(s), 10-90% in {:.1}ms",
		still.total(),
		still.points.len(),
		still.rise()
	);
	eval_json(
		&page,
		"window.matchMedia = window.__real_match_media; delete window.__talebox_wheel__; 'restored'",
	);
	install(&page);

	open_page(&page, &server.url("/home"), false);
	let moved = hand(&page, 300.0, 200.0, 0.0, 0.0, 0, 1);
	println!("document: the page under the pointer moved {moved} (must be 0)");
	assert!(
		moved == 0.0,
		"the page scrolled the document: home would move twice"
	);

	// ── 2. the rule, on a display whose notch is one unit (simulated) ─────
	//
	// **Simulated, and labelled so.** This engine reports a notched wheel as a
	// direction on both backends (the window's half's raw lines), so a smooth
	// event's shape belongs to another desktop — the owner's, if a notch there
	// really is the single axis unit that leaves an island fifteen times slower
	// than home. The engine's half is played here by hand, because nothing on
	// this desk can make this engine answer a smooth wheel it never receives.
	// What it proves is the rule, not the desktop: the page takes its step from
	// the engine's own movement, so a notch of one unit is worth a whole notch.
	open_page(&page, &server.url("/both"), true);
	let engine = 240.0; // deliberately not the seed's 167: no constant can pass this
	// One unit over the document, then the engine's own answer to it — in one
	// turn of the page's clock, because `wheel.js` reads the document back once
	// the gesture has come to rest (400ms later): two calls would let the
	// measurement read a document that had not moved yet.
	eval_json(
		&page,
		&format!(
			"void window.__talebox_wheel__(300, 350, 0, 1.0, 0, 0); \
			 document.scrollingElement.scrollTop = {engine}; 'taught'"
		),
	);
	let taught = wait_step(&page, engine);
	println!(
		"page: the engine's own step here is {taught:.2}px a unit (it moved {engine:.1} for \
		 one)"
	);
	let moved = hand(&page, 300.0, 100.0, 0.0, 1.0, 0, 0); // the same unit, over the island
	println!(
		"page: that unit on the island moved {moved:.1}px (the engine moved {engine:.1})"
	);
	assert!(
		near(moved, engine),
		"an island moved {moved:.1}px where the engine moved {engine:.1}px for the same unit"
	);
}

/// The window's half: a real toplevel, `wheel.rs::attach`, and a real wheel.
///
/// **Skipped unless `WHEEL_NESTED=1`** — and the skip is the first thing that
/// happens, before any window exists: on the owner's engine/display the
/// webview's scrolling thread consumes the wheel before the toplevel sees it,
/// so the window path drives nothing there (`the window heard 0 wheel(s)`), and
/// a probe that opens a window on somebody's session is a probe they stop
/// running. Under a nested display (`WLR_BACKENDS=headless` + Xwayland, the
/// header's recipe) the wheel is an XTest one at the probe's own window, the
/// six-gesture table is real, and nobody's session is on it.
#[test]
fn the_window_carries_the_wheel_to_the_island() { on_gtk(window_half); }

/// The window's half, as a body rather than a test (see `on_gtk`).
fn window_half() {
	if std::env::var("WHEEL_NESTED").as_deref() != Ok("1") {
		eprintln!(
			"skip: this display's engine consumes the wheel before the toplevel (0 heard) — \
			 run under a nested display (WHEEL_NESTED=1, see the header); the page's half \
			 above runs anywhere"
		);
		return;
	}
	if gtk::init().is_err() {
		eprintln!("SKIP: no display — this probe needs one (`gtk::init` failed)");
		return;
	}
	let window = gtk::Window::new(gtk::WindowType::Toplevel);
	let page = webkit2gtk::WebView::new();
	window.set_title("talebox-wheel-probe");
	window.set_default_size(600, 400);
	window.add(&page);
	// `WHEEL_NESTED` says the display is the probe's own — the Xwayland a
	// headless compositor started — where a window at the origin is invisible to
	// everyone but the probe, and where the compositor runs a display link for a
	// window it is actually showing (an off-screen window's
	// `requestAnimationFrame` is not a clock a glide can be measured on).
	window.move_(0, 0);
	window.show_all();
	// The recorder first: `Proceed` there hands the same wheel to `attach`'s
	// handler, which is the one that answers `Stop`.
	let seen = watch(&window);
	talebox_app_lib::wheel::attach(&window, &page);

	// The skeleton above is the shape; `WHEEL_PAGE=<file>` puts the real sheet
	// in its place, which is how a rule that stops the engine scrolling an
	// island was found (2026-11-20).
	let island = std::env::var("WHEEL_PAGE")
		.map(|path| std::fs::read_to_string(path).expect("WHEEL_PAGE is readable"))
		.unwrap_or_else(|_| tall(ISLAND));
	let server = Server::start(vec![
		("/island", island.clone()),
		("/home", tall(DOCUMENT)),
		("/both", tall(BOTH)),
	]);

	// ── 3. a real wheel, on both sides of the same seam ────────────────────
	if std::env::var("WHEEL_PROBE").is_err() {
		eprintln!(
			"note: WHEEL_PROBE is unset — the window was attached but no real wheel was \
			 played"
		);
		return;
	}
	let mut mouse = match mouse::Mouse::new() {
		Ok(mouse) => mouse,
		Err(err) => {
			eprintln!(
				"SKIP: no virtual mouse ({err}) — needs /dev/uinput and the `input` group"
			);
			return;
		},
	};
	// Fullscreen, so the wheel cannot miss: a Wayland client cannot place its
	// own window, and where the pointer is is the session's business.
	window.fullscreen();
	pump(800);

	// ── the engine's own hand on its own scroller: home's document ─────────
	// Nothing in this app scrolls that box except the engine (leg 1 says so), so
	// this column is the target every island has to hit — and, once the gesture
	// is over, the step the page has learned from it.
	let doc = "document.scrollingElement.scrollTop";
	open(&page, &server.url("/home"), true);
	warm(&page, &mut mouse, doc);
	let home = gestures(&page, &mut mouse, &seen, "home (document)", doc);

	// The island: ours is the only hand it has on this backend.
	open(&page, &server.url("/island"), false);
	if std::env::var("WHEEL_RESIZE").is_ok() {
		// a resize *after* the page was laid out, which is what a tiling
		// compositor does to the app's window
		window.unfullscreen();
		pump(400);
		window.fullscreen();
		pump(800);
	}
	let island = gestures(
		&page,
		&mut mouse,
		&seen,
		"island (.doc)",
		"document.querySelector('.doc').scrollTop",
	);
	let heard = number(&page, "window.__calls");
	let given = number(&page, "window.__wheels");
	let hands = eval_json(&page, "JSON.stringify(window.__by)");
	println!(
		"island: the window heard {heard} wheel(s), the page was given {given}, each taken \
		 by {hands}"
	);
	assert!(
		heard > 0.0,
		"the wheel never reached the window at all: the toplevel heard {heard:.0} wheel(s) \
		 while the page was given {given:.0}"
	);

	// ── the two sides, side by side ────────────────────────────────────────
	println!(
		"\n{:<16} {:>15} {:>15} {:>9}",
		"gesture", "home px/notch", "island px/notch", "off by"
	);
	let mut worst: f64 = 0.0;
	for ((label, home), (_, island)) in home.iter().zip(&island) {
		println!(
			"{label:<16} {home:>15.1} {island:>15.1} {:>9.1}",
			island - home
		);
		worst = worst.max((island - home).abs());
	}
	assert!(
		worst <= tolerance(&home),
		"an island and home disagree by up to {worst:.1}px a notch: {home:?} against {island:?}"
	);

	// ── 4. the motion, not just the distance ───────────────────────────────
	//
	// One notch is not one position: the engine animates its own document, so
	// the same distance is a curve over time. Home's curve is the target —
	// sampled here from a **real wheel** — and the island's has to have the same
	// shape, because the owner's report is exactly a missing curve (*"there's no
	// inertia"*).
	//
	// **The two columns are taken two different ways, and that is the honest
	// truth of this backend.** On X11/XTest the engine takes the wheel itself
	// before the toplevel sees it (`the window heard 0 wheel(s)` above): home's
	// column is the engine's own animation in its own UI process, and an island
	// wheel is handled there too, so the page's scroller is *not* what moves an
	// island here. Its column is therefore the page's own half played by hand on
	// a real webview — the same six gestures, the same pointer, the same page —
	// which is what a Wayland session (where the engine drops the wheel and
	// `wheel.rs` carries it) actually runs.
	open(&page, &server.url("/home"), true);
	warm(&page, &mut mouse, doc);
	let home_motion = profiles(&page, &mut mouse, "home", doc);
	for (_, profile) in &home_motion {
		profile.trace("home");
	}

	// The page's step cannot be *learned* on this backend: the toplevel never
	// hears the wheel here (`0 wheel(s)` above), so `wheel.js` never watches the
	// document move and is still on its seed. Hand it what home's own gesture
	// just answered on this display — that is exactly what it would have learned
	// on the Wayland session whose wheel the toplevel does hear — and the island
	// is then asked for home's own distance.
	let notch = home_motion[0].1.total().abs();
	eval_json(
		&page,
		&format!(
			"localStorage.setItem('talebox.wheel.step', JSON.stringify({{ notch: {notch}, unit: {notch} / 15 }}))"
		),
	);
	open(&page, &server.url("/island"), false);
	let island_motion = played(&page, "island");
	for (_, profile) in &island_motion {
		profile.trace("island");
	}

	// **Both curves on their own clock**, first movement at zero: home's first
	// event is behind an `xdotool` process (~100ms of process start) that the
	// island's call does not have, and a table that compared those two clocks
	// would be comparing `xdotool` to the engine.
	println!(
		"\n{:<14} {:>14} {:>16} {:>12} {:>12} {:>12}",
		"gesture",
		"home/island px",
		"rest home/island",
		"10% home/isl",
		"50% home/isl",
		"90% home/isl"
	);
	for ((label, raw_home), (_, raw_island)) in home_motion.iter().zip(&island_motion) {
		let home = raw_home.rebased();
		let island = raw_island.rebased();
		println!(
			"{label:<14} {:>7.1}/{:<6.1} {:>7.1}/{:<8.1} {:>5.1}/{:<6.1} {:>5.1}/{:<6.1} {:>5.1}/{:<6.1}",
			home.total(),
			island.total(),
			home.rest(),
			island.rest(),
			home.at(0.1),
			island.at(0.1),
			home.at(0.5),
			island.at(0.5),
			home.at(0.9),
			island.at(0.9)
		);
		assert!(
			(island.total() - home.total()).abs() <= 3.0 + home.total().abs() * 0.03,
			"{label}: the island moved {:.1}px where home moved {:.1}px",
			island.total(),
			home.total()
		);
		assert!(
			island.points.len() >= 4 && island.rise() >= 25.0,
			"{label}: the island arrived in one step ({:.1}px over {} change(s)) where home glided for {:.1}ms",
			island.total(),
			island.points.len(),
			home.rise()
		);
		// The shape, not the speed: half and nine tenths of the distance at the
		// same clock, to within five frames (80ms). A burst of notches lands on
		// different frames from run to run — its own clock moves by ~60ms between
		// runs — and a jump is still nowhere near it.
		assert!(
			(island.at(0.5) - home.at(0.5)).abs() <= 80.0
				&& (island.at(0.9) - home.at(0.9)).abs() <= 80.0,
			"{label}: the island's 50/90% are {:.0}/{:.0}ms where home's are {:.0}/{:.0}ms",
			island.at(0.5),
			island.at(0.9),
			home.at(0.5),
			home.at(0.9)
		);
	}
}

/// How far the two sides may disagree, in pixels a notch: a few, not a factor.
/// The tiny part goes with the larger step so a 500px notch is not held to a
/// 400px one's slack.
fn tolerance(home: &[(String, f64)]) -> f64 {
	let biggest = home.iter().map(|(_, per)| per.abs()).fold(0.0, f64::max);
	3.0 + biggest * 0.02
}

/// One gesture, the same six ways on both sides: a single notch, three notches
/// in one burst, and a fast flick of five — each direction. Answers with pixels
/// a notch per gesture, and prints what the window saw for each, so the shape
/// can be read off the log.
fn gestures(
	page: &webkit2gtk::WebView,
	mouse: &mut mouse::Mouse,
	seen: &Rc<RefCell<Vec<Raw>>>,
	what: &str,
	js: &str,
) -> Vec<(String, f64)> {
	let mut out = Vec::new();
	for (label, clicks, gap) in [
		("1 notch Up", 1, 0_u64),
		("3 notches Up", 3, 0),
		("flick Up", 5, 0),
		("1 notch Down", -1, 0),
		("3 notches Down", -3, 0),
		("flick Down", -5, 0),
	] {
		// Far enough from both ends that no gesture below is clamped: a clamped
		// gesture is not a speed, it is a wall.
		set(page, js, if clicks > 0 { 2000.0 } else { 3000.0 });
		pump(300);
		let (moved, events) = gesture(page, mouse, seen, js, clicks, gap);
		let per = moved / f64::from(clicks.abs());
		println!(
			"{what:18} {label:14} {moved:8.1}px = {per:7.1}px a notch, {} wheel(s): {}",
			events.len(),
			events
				.iter()
				.map(|event| event.to_string())
				.collect::<Vec<_>>()
				.join(" | ")
		);
		out.push((label.to_string(), per));
	}
	out
}

/// `clicks` notches (`-` is down) `gap` ms apart, aimed at whatever the pointer
/// is already over. Answers with how far the box `js` names moved, and with
/// every wheel the window took meanwhile.
fn gesture(
	page: &webkit2gtk::WebView,
	mouse: &mut mouse::Mouse,
	seen: &Rc<RefCell<Vec<Raw>>>,
	js: &str,
	clicks: i32,
	gap: u64,
) -> (f64, Vec<Raw>) {
	seen.borrow_mut().clear();
	let before = number(page, js);
	let dir = if clicks < 0 { -1 } else { 1 };
	// One command for the whole gesture: a flick is five notches back to back,
	// not five process starts (see `mouse::notches`).
	mouse.notches(dir, clicks.abs(), gap);
	// Long enough for the engine's own glide to land: a wheel is a scroll and a
	// scroll can be animated, and half of it counted is a wrong number.
	pump(900);
	let moved = number(page, js) - before;
	let events = seen.borrow().clone();
	(moved, events)
}

/// One notch, and however many it takes, until the box moves: a virtual mouse
/// is not noticed at once, and how long that takes is the session's business.
fn warm(page: &webkit2gtk::WebView, mouse: &mut mouse::Mouse, js: &str) {
	set(page, js, 2000.0);
	let before = number(page, js);
	for _ in 0..15 {
		mouse.notch();
		pump(400);
		if number(page, js) != before {
			return;
		}
	}
	eprintln!(
		"note: the first wheel(s) moved nothing ({js}) — is the pointer over the window?"
	);
}

/// Put the box `js` names at a given `scrollTop`.
fn set(page: &webkit2gtk::WebView, js: &str, top: f64) {
	eval_json(page, &format!("{js} = {top}"));
}

/// GTK may be initialised from **one thread only** — gtk-rs panics on a second
/// one — and `cargo test` gives each test a thread of its own. So each half
/// hands its body to the harness's one GTK thread, one at a time; a panic in a
/// body comes back here and is resumed, so it is still the test's failure.
fn on_gtk(body: impl FnOnce() + Send + 'static) {
	type Job = Box<dyn FnOnce() + Send>;
	static QUEUE: std::sync::OnceLock<std::sync::mpsc::Sender<Job>> =
		std::sync::OnceLock::new();
	let queue = QUEUE.get_or_init(|| {
		let (queue, jobs) = std::sync::mpsc::channel::<Job>();
		std::thread::spawn(move || {
			for job in jobs {
				job();
			}
		});
		queue
	});
	let (answer, answered) = std::sync::mpsc::channel::<std::thread::Result<()>>();
	queue
		.send(Box::new(move || {
			let said = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| body()));
			let _ = answer.send(said);
		}))
		.expect("the GTK thread is gone");
	match answered.recv().expect("the GTK thread answered") {
		Ok(()) => {},
		Err(panic) => std::panic::resume_unwind(panic),
	}
}

/// A real `WebKitWebView`, laid out and hit-testable, with **no window on
/// anybody's screen**: a `GtkWindow` realised (so the view has its size, and
/// `elementFromPoint` has a page to find an island in) and never shown (so no
/// surface ever reaches the session — a test must not open a window on `:0`).
/// A view nobody shows has no display link; its frames come from `CLOCK`.
fn hosted() -> (gtk::Window, webkit2gtk::WebView) {
	let host = gtk::Window::new(gtk::WindowType::Toplevel);
	let page = webkit2gtk::WebView::new();
	host.set_title("talebox-wheel-page");
	host.set_default_size(600, 400);
	host.add(&page);
	host.realize();
	host.size_allocate(&gdk::Rectangle::new(0, 0, 600, 400));
	(host, page)
}

/// The page's own frame clock, for a view nobody shows.
///
/// Measured: an unmapped `WebKitWebView` calls `requestAnimationFrame` zero
/// times in 1.5s — no compositor, no display link — so a glide measured against
/// it is a glide measured against nothing. This gives the page a clock the
/// harness turns: `performance.now` is `window.__now`, `requestAnimationFrame`
/// queues, and `window.__steps(n, ms)` runs `n` frames of `ms` exactly as a
/// display link would have. A frame is 16ms — a 60Hz link — so the curve is a
/// fact of `wheel.js`, not of the window manager, on any machine with a webview.
const CLOCK: &str = r#"
(() => {
	window.__now = performance.now()
	performance.now = () => window.__now
	window.__raf = []
	window.__raf_id = 0
	window.requestAnimationFrame = (cb) => {
		const id = ++window.__raf_id
		window.__raf.push([id, cb])
		return id
	}
	window.cancelAnimationFrame = (id) => {
		window.__raf = window.__raf.filter((pair) => pair[0] !== id)
	}
	/** One frame: advance the clock, then call everything due in it. */
	window.__step = (ms) => {
		window.__now += ms
		const due = window.__raf
		window.__raf = []
		for (const [, cb] of due) cb(window.__now)
		return window.__raf.length
	}
	window.__steps = (n, ms) => {
		for (let i = 0; i < n; i++) window.__step(ms)
		return window.__raf.length
	}
	return 'clock'
})()
"#;

/// Give the page the harness's clock (`CLOCK`); it goes in before the wheel is
/// installed, so every `requestAnimationFrame` the page asks for afterwards is
/// the harness's — `wheel.js`'s glide and the sampler's alike.
fn clock(page: &webkit2gtk::WebView) {
	let said = eval_json(page, CLOCK);
	assert!(
		said.contains("clock"),
		"the page's clock did not install: {said}"
	);
}

/// Turn the page's clock: `n` frames of 16ms — `n` display links' worth.
fn frames(page: &webkit2gtk::WebView, n: u32) {
	eval_json(page, &format!("void window.__steps({n}, 16)"));
}

/// The box `BOX`'s curve over `n` frames of the page's clock, from where it
/// stands now: (millisecond, position) for every frame that *changed* it — the
/// same list `SAMPLER` records in a page, read out here where the frame's own
/// time is known, so the curve does not depend on when the page's timer or its
/// scroll event happened to be dispatched.
fn curve(page: &webkit2gtk::WebView, n: u32) -> Vec<(f64, f64)> {
	let mut points = vec![(0.0, number(page, BOX))];
	for frame in 1..=n {
		frames(page, 1);
		let at = f64::from(frame) * 16.0;
		let now = number(page, BOX);
		if now != points.last().expect("a start").1 {
			points.push((at, now));
		}
	}
	points
}

/// The page as the app hands it over: the wheel's own script, plus counters, so
/// a failure can say which link broke — no script, no scroll, or no wheel. An
/// install that did not land says so here rather than as a zero three asserts
/// later.
fn install(page: &webkit2gtk::WebView) {
	let said = eval_json(
		page,
		&format!(
			"{}\n{SAMPLER}\n\
			 (() => {{ \
			 window.__calls = 0; window.__wheels = 0; window.__by = {{}}; \
			 /* the page's own gesture line, kept for the probe to read */ \
			 window.__wheel_logs = []; \
			 if (!window.__wheel_logs_wrapped) {{ \
			     window.__wheel_logs_wrapped = 1; \
			     const real_info = console.info.bind(console); \
			     console.info = (...a) => {{ window.__wheel_logs.push(a.join(' ')); real_info(...a) }}; \
			 }} \
			 const f = window.__talebox_wheel__; \
			 if (typeof f !== 'function') throw new Error('wheel.js did not land'); \
			 const g = (...a) => {{ \
			     window.__calls++; const hand = f(...a); \
			     window.__by[hand] = (window.__by[hand] || 0) + 1; return hand; \
			 }}; \
			 /* the page's own step, through the wrapper: the probe reads it */ \
			 Object.defineProperty(g, 'step', {{ get: () => f.step }}); \
			 window.__talebox_wheel__ = g; \
			 addEventListener('wheel', () => window.__wheels++, {{ capture: true, passive: true }}); \
			 return 'wrapped'; \
			 }})()",
			talebox_app_lib::wheel::PAGE
		),
	);
	assert!(
		said.contains("wrapped"),
		"the page's wheel did not install: {said}"
	);
}

/// Load a page over the probe's own origin; `fresh` forgets the step an earlier
/// leg taught, so this leg starts from the seed.
fn load(page: &webkit2gtk::WebView, url: &str, fresh: bool) {
	page.load_uri(url);
	// Not a fixed sleep: a fresh web process's first layout can take any amount
	// of time, and a page that is not laid out yet has nothing under the pointer.
	let end = Instant::now() + Duration::from_secs(10);
	while Instant::now() < end {
		pump(100);
		if eval_json(page, "document.readyState").contains("complete")
			&& number(page, "document.body && document.body.scrollHeight") > 0.0
		{
			break;
		}
	}
	if fresh {
		eval_json(page, "localStorage.clear()");
	}
}

/// A page for the window's half: loaded, and installed on a real display link.
fn open(page: &webkit2gtk::WebView, url: &str, fresh: bool) {
	load(page, url, fresh);
	install(page);
}

/// A page for the page's half: loaded, given the harness's clock, and installed.
fn open_page(page: &webkit2gtk::WebView, url: &str, fresh: bool) {
	load(page, url, fresh);
	clock(page);
	install(page);
}

/// The box `hand` reads: the island's own view, or the document on a page that
/// has no island.
const BOX: &str = "document.querySelector('.doc') ? document.querySelector('.doc').scrollTop \
	 : document.scrollingElement.scrollTop";

/// Call the page's end of the wheel the way `wheel.rs` does — the pointer, then
/// the wheel's shape — and answer with what the box it aimed at is now at: the
/// island's `.doc`, or the document on a page that has no island.
///
/// **Reads from rest.** The page glides (`wheel.js`), so the position one frame
/// after the call is a fraction of the distance; the frames are stepped until
/// the box is quiet, which is the gesture's answer.
fn hand(
	page: &webkit2gtk::WebView,
	x: f64,
	y: f64,
	dx: f64,
	dy: f64,
	nx: i32,
	ny: i32,
) -> f64 {
	eval_json(
		page,
		&format!("window.__talebox_wheel__({x}, {y}, {dx}, {dy}, {nx}, {ny})"),
	);
	// The page decides on the next frame (the engine's own wheel, if any, lands
	// after the call that asked — see `wheel.js`), and a glide arrives over many.
	landed(page)
}

/// Step the page's clock until the box `BOX` stops moving, and answer with
/// where it landed: quiet for four frames *after it started moving*, or — for a
/// gesture that moved nothing at all (a wall) — a quarter of a second of frames.
fn landed(page: &webkit2gtk::WebView) -> f64 {
	let first = number(page, BOX);
	let mut was = first;
	let mut still = 0;
	for frame in 1..=240 {
		frames(page, 1);
		let now = number(page, BOX);
		if now == was {
			still += 1;
			if was != first && still >= 4 {
				break;
			}
			if was == first && frame >= 16 {
				break;
			}
		} else {
			still = 0;
			was = now;
		}
	}
	was
}

/// The page's last gesture line, once it has said it: `wheel.js` logs on a
/// timer, and a view nobody shows runs timers late (WebKit throttles them).
fn wait_log(page: &webkit2gtk::WebView) -> String {
	let end = Instant::now() + Duration::from_secs(5);
	loop {
		let said = eval_json(page, "String((window.__wheel_logs || []).slice(-1)[0])");
		if !said.is_empty() && said != "undefined" {
			return said;
		}
		if Instant::now() > end {
			return said;
		}
		pump(50);
	}
}

/// The step the page has learned, once it has read its document back: the
/// measurement runs on a timer after the gesture comes to rest, so this waits
/// for the page to answer rather than a fixed sleep.
fn wait_step(page: &webkit2gtk::WebView, want: f64) -> f64 {
	let end = Instant::now() + Duration::from_secs(5);
	loop {
		let step = number(page, "window.__talebox_wheel__.step.unit");
		if (step - want).abs() <= 0.5 || Instant::now() > end {
			return step;
		}
		pump(50);
	}
}

/// A trackpad's stream: `events` calls of `px` each, a frame apart, and where
/// the box landed. The page's own seam, called exactly as `wheel.rs` calls it
/// (a smooth event carries axis units, so `px` is turned back into them here).
fn stream(page: &webkit2gtk::WebView, px: f64, events: u32, unit: f64) -> f64 {
	for _ in 0..events {
		eval_json(
			page,
			&format!(
				"void window.__talebox_wheel__(300, 200, 0, {}, 0, 0)",
				px / unit
			),
		);
		frames(page, 1);
	}
	landed(page)
}

/// The wall clock in milliseconds — the window's half's clock, which a shown
/// window's real display link stamps with. The page's half steps the page's own
/// (`CLOCK`).
fn now_ms() -> f64 {
	SystemTime::now()
		.duration_since(SystemTime::UNIX_EPOCH)
		.map(|d| d.as_secs_f64() * 1000.0)
		.unwrap_or(0.0)
}

/// Start sampling the box `js` names: from here until `sample_stop`, every
/// position it takes is recorded with the millisecond it was first seen.
fn sample_start(page: &webkit2gtk::WebView, js: &str) {
	let said = eval_json(page, &format!("String(window.__start_profile__({js:?}))"));
	assert!(
		said.contains("sampling"),
		"the page's sampler did not start: {said}"
	);
}

fn sample_stop(page: &webkit2gtk::WebView) {
	eval_json(page, "String(window.__stop_profile__())");
}

/// Every change since `sample_start`, as (millisecond, position).
fn sample_read(page: &webkit2gtk::WebView) -> Vec<(f64, f64)> {
	let text = eval_json(page, "window.__pts.map((p) => p[0] + ' ' + p[1]).join(';')");
	text
		.split(';')
		.filter_map(|pair| {
			let pair = pair.trim_matches(['"', '\'']);
			let (t, v) = pair.split_once(' ')?;
			Some((t.trim().parse().ok()?, v.trim().parse().ok()?))
		})
		.collect()
}

/// The box's motion for one gesture: where it was, in milliseconds from the
/// wheel that asked for it, at every change on the way.
struct Profile {
	label: String,
	points: Vec<(f64, f64)>,
}

impl Profile {
	fn new(label: &str, wheeled_at: f64, points: Vec<(f64, f64)>) -> Profile {
		Profile {
			label: label.to_string(),
			points: points
				.into_iter()
				.map(|(t, v)| (t - wheeled_at, v))
				.collect(),
		}
	}

	fn start(&self) -> f64 { self.points.first().map(|p| p.1).unwrap_or(0.0) }
	fn end(&self) -> f64 { self.points.last().map(|p| p.1).unwrap_or(0.0) }
	fn total(&self) -> f64 { self.end() - self.start() }

	/// When `frac` of the gesture's own distance had been covered, linear
	/// between the two changes that bracket it and never before the first one:
	/// the idle between the wheel and the engine's first frame is not motion.
	fn at(&self, frac: f64) -> f64 {
		let total = self.total();
		if total == 0.0 || self.points.len() < 2 {
			return self.rest();
		}
		let first = self
			.points
			.iter()
			.position(|(_, v)| *v != self.start())
			.unwrap_or(0);
		if first + 1 >= self.points.len()
			|| frac <= (self.points[first].1 - self.start()) / total
		{
			return self.points[first].0;
		}
		for pair in self.points[first..].windows(2) {
			let ((t0, v0), (t1, v1)) = (pair[0], pair[1]);
			let f1 = (v1 - self.start()) / total;
			if f1 >= frac {
				let f0 = (v0 - self.start()) / total;
				if f1 == f0 {
					return t0;
				}
				return t0 + (t1 - t0) * (frac - f0) / (f1 - f0);
			}
		}
		self.rest()
	}

	/// When it stopped moving: the last change, from the wheel.
	fn rest(&self) -> f64 { self.points.last().map(|p| p.0).unwrap_or(0.0) }

	/// The same curve on its own clock: **the first change is zero**.
	///
	/// Home's first event cannot be timestamped — it arrives through an `xdotool`
	/// process that takes ~100ms to start — so the comparison that is fair to
	/// both sides is from the first frame either one moved.
	fn rebased(&self) -> Profile {
		let first = self
			.points
			.iter()
			.position(|(_, v)| *v != self.start())
			.map(|i| self.points[i].0)
			.unwrap_or(0.0);
		Profile {
			label: self.label.clone(),
			points: self.points.iter().map(|(t, v)| (t - first, *v)).collect(),
		}
	}

	/// 10% to 90% of the distance — 0 for a step, a real span for a glide. The
	/// shape this file holds an island to.
	fn rise(&self) -> f64 { self.at(0.9) - self.at(0.1) }

	fn print(&self, what: &str) {
		println!(
			"{what:7} {:14} {:7.1}px rest {:6.1}ms  10% {:6.1}  50% {:6.1}  90% {:6.1} ({} changes)",
			self.label,
			self.total(),
			self.rest(),
			self.at(0.1),
			self.at(0.5),
			self.at(0.9),
			self.points.len()
		);
	}

	/// Every change in one line, for a curve that has to be fitted by eye.
	fn trace(&self, what: &str) {
		println!(
			"{what} {} curve: {}",
			self.label,
			self
				.points
				.iter()
				.map(|(t, v)| format!("{t:.0}:{:.1}", v - self.start()))
				.collect::<Vec<_>>()
				.join(" ")
		);
	}
}

/// The same six gestures as `gestures`, sampled every frame: the engine's own
/// motion rather than its endpoint. (The real wheel's `--repeat` fires its
/// notches as one burst after its own delay, so all three multi-notch rows are
/// bursts on both sides — the cadence a hand gives them too.)
fn profiles(
	page: &webkit2gtk::WebView,
	mouse: &mut mouse::Mouse,
	what: &str,
	js: &str,
) -> Vec<(String, Profile)> {
	let mut out = Vec::new();
	for (label, clicks, gap) in [
		("1 notch Up", 1_i32, 0_u64),
		("3 notches Up", 3, 0),
		("flick Up", 5, 0),
		("1 notch Down", -1, 0),
		("3 notches Down", -3, 0),
		("flick Down", -5, 0),
	] {
		set(page, js, if clicks > 0 { 2000.0 } else { 3000.0 });
		pump(300);
		sample_start(page, js);
		let wheeled_at = now_ms();
		let dir = if clicks < 0 { -1 } else { 1 };
		mouse.notches(dir, clicks.abs(), gap);
		// Long enough for the glide to land, whatever it is.
		pump(1600);
		let profile = Profile::new(label, wheeled_at, sample_read(page));
		profile.print(what);
		out.push((label.to_string(), profile));
		sample_stop(page);
	}
	out
}

/// The island's half of the same six gestures, **played by hand**: the page's
/// own seam called the way `wheel.rs` calls it, on a real webview and its real
/// engine. This is not a simulation of the app's wheel — it is the app's wheel
/// with the last hop (the toplevel) taken out, which on X11/XTest is the only
/// way to reach it: there the engine handles the wheel itself and the toplevel
/// never hears it (leg 3's `0 wheel(s)`). On Wayland, where the engine drops it
/// and `wheel.rs` carries it, this is exactly what an island runs.
fn played(page: &webkit2gtk::WebView, what: &str) -> Vec<(String, Profile)> {
	const JS: &str = "document.querySelector('.doc').scrollTop";
	let mut out = Vec::new();
	for (label, clicks, gap) in [
		("1 notch Up", 1_i32, 0_u64),
		("3 notches Up", 3, 0),
		("flick Up", 5, 0),
		("1 notch Down", -1, 0),
		("3 notches Down", -3, 0),
		("flick Down", -5, 0),
	] {
		set(page, JS, if clicks > 0 { 2000.0 } else { 3000.0 });
		pump(300);
		sample_start(page, JS);
		let wheeled_at = now_ms();
		// `ny` is GTK's own sign, the one `wheel.rs::shape` hands over: up is
		// negative, which is the direction the engine moves its document.
		let dir = if clicks > 0 { -1_i32 } else { 1 };
		for click in 0..clicks.abs() {
			if click > 0 {
				// The cadence the real wheel had: `xdotool`'s own repeat is one
				// notch a frame, so a flick here is not five events in one turn.
				pump(if gap > 0 { gap } else { 16 });
			}
			eval_json(
				page,
				&format!("void window.__talebox_wheel__(300, 200, 0, 0, 0, {dir})"),
			);
		}
		pump(1200);
		let profile = Profile::new(label, wheeled_at, sample_read(page));
		profile.print(what);
		out.push((label.to_string(), profile));
		sample_stop(page);
	}
	out
}

fn near(a: f64, b: f64) -> bool { (a - b).abs() <= 0.5 }

/// What the page answers with, as text — an exception included, because a
/// script that threw and one that said nothing are different failures.
fn eval_json(page: &webkit2gtk::WebView, js: &str) -> String {
	let (tx, rx) = std::sync::mpsc::channel();
	let js = js.to_string();
	page.evaluate_javascript(
		&js,
		None,
		None,
		None::<&gtk::gio::Cancellable>,
		move |res| {
			let _ = tx.send(match res {
				Ok(value) => value.to_string(),
				Err(err) => format!("<error: {err}>"),
			});
		},
	);
	let end = Instant::now() + Duration::from_secs(5);
	while Instant::now() < end {
		if let Ok(text) = rx.try_recv() {
			return text;
		}
		pump(10);
	}
	String::from("<no answer>")
}

/// A number the page answers with, or 0 if it cannot. Read as text and parsed
/// here: `evaluate_javascript`'s value is whatever the page's own script made,
/// and a number is the one thing this harness needs from it — `String(...)` says
/// it in the page's own words, whichever way the binding hands the value over.
fn number(page: &webkit2gtk::WebView, js: &str) -> f64 {
	eval_json(page, &format!("String({js})"))
		.trim()
		.parse()
		.unwrap_or(0.0)
}

/// Let GTK and WebKit run for a while, closed to outside input.
fn pump(ms: u64) {
	let end = Instant::now() + Duration::from_millis(ms);
	while Instant::now() < end {
		while gtk::glib::MainContext::default().iteration(false) {}
		std::thread::sleep(Duration::from_millis(2));
	}
}

/// The probe's pages, over real HTTP.
///
/// A `load_html` page has no origin, so the step the page learns on one page
/// would not be there on the next — and sharing it is exactly what the app's
/// own pages do (one origin, one display), so the probe has to share one too.
struct Server {
	base: String,
}

impl Server {
	fn start(pages: Vec<(&'static str, String)>) -> Server {
		let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
		let base = format!("http://{}", listener.local_addr().expect("a bound port"));
		let pages: HashMap<String, String> = pages
			.into_iter()
			.map(|(path, html)| (path.to_string(), html))
			.collect();
		std::thread::spawn(move || {
			for stream in listener.incoming().flatten() {
				answer(stream, &pages);
			}
		});
		Server { base }
	}

	fn url(&self, path: &str) -> String { format!("{}{path}", self.base) }
}

fn answer(mut stream: TcpStream, pages: &HashMap<String, String>) {
	let mut reader = BufReader::new(stream.try_clone().expect("a readable request"));
	let mut request = String::new();
	if reader.read_line(&mut request).is_err() {
		return;
	}
	let path = request.split(' ').nth(1).unwrap_or("/").to_string();
	// The rest of the request head, up to the blank line: we serve no bodies.
	loop {
		let mut line = String::new();
		match reader.read_line(&mut line) {
			Ok(0) | Err(_) => break,
			Ok(_) if line.trim().is_empty() => break,
			Ok(_) => {},
		}
	}
	let body = pages.get(&path).map(String::as_str).unwrap_or("");
	let status = if pages.contains_key(&path) {
		"200 OK"
	} else {
		"404 Not Found"
	};
	let _ = write!(
		stream,
		"HTTP/1.1 {status}\r\ncontent-type: text/html; charset=utf-8\r\n\
		 content-length: {}\r\nconnection: close\r\n\r\n{body}",
		body.len()
	);
}

/// A wheel, from outside this process.
///
/// Two ways in, and the default is the one that cannot touch the person at the
/// machine. **XTest** — `xdotool click 4|5`, a wheel's notches — against an X
/// display the probe was *given* (`DISPLAY`), which on a shared desk is a
/// nested one (`Xvfb`, or the Xwayland a headless compositor starts), never the
/// session's own: whatever it does lands in that display and nowhere else. A
/// kernel device on `/dev/uinput` is the only road into a Wayland session, and
/// there it drives the pointer of whoever is sitting at the computer — that is
/// `WHEEL_UINPUT=1`, and it is not what a shared machine runs.
mod mouse {
	use std::{
		fs::{File, OpenOptions},
		io::Write,
		os::unix::io::AsRawFd,
	};

	// `linux/uinput.h`'s own numbers: `_IOW('U', n, int)` and the struct-sized
	// `UI_DEV_SETUP`, which are ABI and not ours to invent.
	const UI_SET_EVBIT: libc::c_ulong = 0x4004_5564;
	const UI_SET_KEYBIT: libc::c_ulong = 0x4004_5565;
	const UI_SET_RELBIT: libc::c_ulong = 0x4004_5566;
	const UI_DEV_SETUP: libc::c_ulong = 0x405c_5503;
	const UI_DEV_CREATE: libc::c_ulong = 0x5501;
	const UI_DEV_DESTROY: libc::c_ulong = 0x5502;

	const EV_SYN: u16 = 0;
	const EV_KEY: u16 = 1;
	const EV_REL: u16 = 2;
	const SYN_REPORT: u16 = 0;
	const REL_WHEEL: u16 = 8;
	const REL_WHEEL_HI_RES: u16 = 0x0b;
	const BTN_LEFT: u16 = 0x110;
	const BUS_USB: u16 = 0x03;

	/// `struct uinput_setup`, which libc does not bind.
	#[repr(C)]
	struct Setup {
		id: libc::input_id,
		name: [libc::c_char; 80],
		ff_effects_max: u32,
	}

	pub struct Mouse(Kind);

	enum Kind {
		/// `xdotool click 4|5`: a wheel's notches, as XTest sees them, on the X
		/// display the probe was handed.
		Xtest,
		/// A device made here on `/dev/uinput`, destroyed when dropped.
		Uinput(File),
	}

	impl Mouse {
		pub fn new() -> std::io::Result<Mouse> {
			if std::env::var("WHEEL_UINPUT").is_ok() {
				return Ok(Mouse(Kind::Uinput(uinput()?)));
			}
			// The default: XTest, which cannot reach a display nobody gave us.
			let there = std::process::Command::new("xdotool")
				.arg("getmouselocation")
				.stdout(std::process::Stdio::null())
				.stderr(std::process::Stdio::null())
				.status();
			match there {
				Ok(said) if said.success() => Ok(Mouse(Kind::Xtest)),
				_ => Err(std::io::Error::new(
					std::io::ErrorKind::NotFound,
					"no `xdotool` on an X display (`DISPLAY`) — the probe's wheel needs one",
				)),
			}
		}

		/// One notch down.
		pub fn notch(&mut self) { self.wheel(-1); }

		/// `n` notches in `dir`, `gap` ms apart — **one** command, because an X11
		/// probe's wheel is an `xdotool` process: five of them one at a time is
		/// half a second of process starts, which is a slow drift and not a
		/// flick. `--repeat`/`--delay` are xdotool's own buttons, back to back.
		pub fn notches(&mut self, dir: i32, n: i32, gap: u64) {
			if matches!(&self.0, Kind::Uinput(_)) {
				for i in 0..n {
					if i > 0 && gap > 0 {
						std::thread::sleep(std::time::Duration::from_millis(gap));
					}
					self.wheel(dir);
				}
				return;
			}
			let button = if dir > 0 { "4" } else { "5" };
			let said = std::process::Command::new("xdotool")
				.args([
					"click",
					"--repeat",
					&n.to_string(),
					"--delay",
					&gap.to_string(),
					button,
				])
				.status()
				.expect("running xdotool");
			assert!(
				said.success(),
				"`xdotool click --repeat {n} --delay {gap} {button}` failed: {said}"
			);
		}

		/// One notch in `dir` (`-1` down, `1` up).
		pub fn wheel(&mut self, dir: i32) {
			match &mut self.0 {
				// Buttons 4 and 5 are X's wheel, up and down. One process a
				// notch: five of them land within a few tens of ms, which is a
				// flick, and a notched wheel is one event a notch anyway.
				Kind::Xtest => {
					let button = if dir > 0 { "4" } else { "5" };
					let said = std::process::Command::new("xdotool")
						.args(["click", button])
						.status()
						.expect("running xdotool");
					assert!(said.success(), "`xdotool click {button}` failed: {said}");
				},
				// `REL_WHEEL_HI_RES` rides along so devices that think in fine
				// steps see the same notch as the ones that do not — the pair
				// libinput itself documents.
				Kind::Uinput(file) => {
					send(file, EV_REL, REL_WHEEL, dir);
					send(file, EV_REL, REL_WHEEL_HI_RES, dir * 120);
					send(file, EV_SYN, SYN_REPORT, 0);
				},
			}
		}
	}

	/// A mouse of our own on the kernel's input layer.
	fn uinput() -> std::io::Result<File> {
		{
			let file = OpenOptions::new().write(true).open("/dev/uinput")?;
			let fd = file.as_raw_fd();
			let mut setup = Setup {
				id: libc::input_id {
					bustype: BUS_USB,
					vendor: 0x1234,
					product: 0x5678,
					version: 1,
				},
				name: [0; 80],
				ff_effects_max: 0,
			};
			for (to, byte) in setup.name.iter_mut().zip(b"talebox-wheel-probe") {
				*to = *byte as libc::c_char;
			}
			// SAFETY: every request is the one `linux/uinput.h` defines for the
			// argument passed, on a file opened for writing, before `UI_DEV_CREATE`.
			unsafe {
				for (request, arg) in [
					(UI_SET_EVBIT, EV_KEY as libc::c_int),
					(UI_SET_KEYBIT, BTN_LEFT as libc::c_int),
					(UI_SET_EVBIT, EV_REL as libc::c_int),
					(UI_SET_RELBIT, REL_WHEEL as libc::c_int),
					(UI_SET_RELBIT, REL_WHEEL_HI_RES as libc::c_int),
				] {
					if libc::ioctl(fd, request, arg) < 0 {
						return Err(std::io::Error::last_os_error());
					}
				}
				if libc::ioctl(fd, UI_DEV_SETUP, &setup as *const Setup) < 0 {
					return Err(std::io::Error::last_os_error());
				}
				if libc::ioctl(fd, UI_DEV_CREATE) < 0 {
					return Err(std::io::Error::last_os_error());
				}
			}
			let mouse = file;
			// The session has to notice the device before its first event means
			// anything: libinput picks it up from udev, not from this process.
			std::thread::sleep(std::time::Duration::from_millis(700));
			Ok(mouse)
		}
	}

	fn send(file: &mut File, type_: u16, code: u16, value: i32) {
		let event = libc::input_event {
			time: libc::timeval {
				tv_sec: 0,
				tv_usec: 0,
			},
			type_,
			code,
			value,
		};
		// SAFETY: reading the bytes of an initialised `input_event`, which is
		// what the kernel's uinput node expects to be written.
		let bytes = unsafe {
			std::slice::from_raw_parts(
				&event as *const _ as *const u8,
				std::mem::size_of::<libc::input_event>(),
			)
		};
		file.write_all(bytes).expect("writing to /dev/uinput");
	}

	impl Drop for Mouse {
		fn drop(&mut self) {
			if let Kind::Uinput(file) = &self.0 {
				// SAFETY: the same file `UI_DEV_CREATE` was called on.
				unsafe { libc::ioctl(file.as_raw_fd(), UI_DEV_DESTROY) };
			}
		}
	}
}
