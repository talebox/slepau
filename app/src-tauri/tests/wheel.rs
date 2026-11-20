//! The wheel, proved with a real window.
//!
//! ```sh
//! cargo test -p talebox-app --test wheel -- --nocapture            # the page's half
//! WHEEL_PROBE=1 cargo test -p talebox-app --test wheel -- --nocapture   # + a real wheel
//! ```
//!
//! Three legs, and the last one is the bug.
//!
//! 1. **The page's half** — a real `WebKitWebView`, laid out like an island
//!    (`shell.scss`), called exactly the way `wheel.rs` calls it: a notch and a
//!    smooth delta must each move the box their own step, and the document is
//!    never the page's to move.
//! 2. **The rule, on a display this desk is not** (simulated, and labelled):
//!    an engine that moves its document 240px for one axis unit — which is the
//!    shape of the owner's report if a notch there is one unit, fifteen times
//!    the pixels-per-unit seed — must make an island move 240px for the same
//!    unit. Nothing on this desk can make this engine answer a smooth wheel it
//!    never receives, so the engine's half is played by hand here.
//!
//! 3. **A real wheel** — only with `WHEEL_PROBE=1`, because it takes the screen
//!    and the pointer for half a minute: a fullscreen window and a virtual
//!    mouse on `/dev/uinput` (the `input` group). A Wayland client cannot be
//!    sent input from outside any other way. It measures the engine's own step
//!    on its own scroller (home's document) and then an island's, over the same
//!    gestures, and holds the two together: the island's step is the engine's
//!    own, learned on the way through, on whichever backend runs this.
//!
//! Leg 3 assumes no number: it gives the engine's own **document** the same
//! wheel first and holds the island to what comes back. The two are different
//! numbers on different backends — 168px a notch on Wayland and 112px under
//! `GDK_BACKEND=x11` on one machine (2026-11-21) — which is why the step is
//! measured and not written down.
//!
//! The pages are `shell.scss`'s shape reduced to the scroll seam; the real
//! sheet's numbers are `web/e2e/pixels/scroll.mjs`'s job, not this one's.

use std::{
	cell::RefCell,
	collections::HashMap,
	io::{BufRead, BufReader, Write},
	net::{TcpListener, TcpStream},
	rc::Rc,
	time::{Duration, Instant},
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
fn the_wheel_that_reaches_the_window_scrolls_the_island() {
	if gtk::init().is_err() {
		eprintln!("SKIP: no display — this probe needs one (`gtk::init` failed)");
		return;
	}
	let window = gtk::Window::new(gtk::WindowType::Toplevel);
	let page = webkit2gtk::WebView::new();
	window.set_title("talebox-wheel-probe");
	window.set_default_size(600, 400);
	window.add(&page);
	// Out of the way, where a client may place itself (X11): a probe that pops a
	// window over someone's work is a probe they stop running. Wayland has no
	// placement, so there the window is wherever the compositor puts it — which
	// is why the real-wheel leg below is the only one that wants a toplevel at
	// all, and asks for it in so many words (`WHEEL_PROBE`).
	window.move_(-4000, -4000);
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

	// ── 1. the page's half: a notch moves a notch, a unit its own step ─────
	open(&page, &server.url("/island"), true);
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

	open(&page, &server.url("/home"), false);
	let moved = hand(&page, 300.0, 200.0, 0.0, 0.0, 0, 1);
	println!("document: the page under the pointer moved {moved} (must be 0)");
	assert!(
		moved == 0.0,
		"the page scrolled the document: home would move twice"
	);

	// ── 2. the rule, on a display whose notch is one unit (simulated) ─────
	//
	// **Simulated, and labelled so.** This engine reports a notched wheel as a
	// direction on both backends (leg 3's raw lines), so a smooth event's shape
	// belongs to another desktop — the owner's, if a notch there really is the
	// single axis unit that leaves an island fifteen times slower than home.
	// The engine's half is played here by hand, because nothing on this desk can
	// make this engine answer a smooth wheel it never receives. What it proves
	// is the rule, not the desktop: the page takes its step from the engine's
	// own movement, so a notch of one unit is worth a whole notch.
	open(&page, &server.url("/both"), true);
	let engine = 240.0; // deliberately not the seed's 167: no constant can pass this
	hand(&page, 300.0, 350.0, 0.0, 1.0, 0, 0); // one unit, over the document
	set(&page, "document.scrollingElement.scrollTop", engine);
	pump(900); // the page reads the document back once it has come to rest
	let moved = hand(&page, 300.0, 100.0, 0.0, 1.0, 0, 0); // the same unit, over the island
	println!(
		"page: that unit on the island moved {moved:.1}px (the engine moved {engine:.1})"
	);
	assert!(
		near(moved, engine),
		"an island moved {moved:.1}px where the engine moved {engine:.1}px for the same unit"
	);

	// ── 3. a real wheel, on both sides of the same seam ────────────────────
	if std::env::var("WHEEL_PROBE").is_err() {
		eprintln!("note: WHEEL_PROBE is unset — the real-wheel leg was not run");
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
		heard > 0.0 || given > 0.0,
		"the wheel never reached the app at all: nothing heard it"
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
}

/// How far the two sides may disagree, in pixels a notch: a few, not a factor.
/// The tiny part goes with the larger step so a 500px notch is not held to a
/// 400px one's slack.
fn tolerance(home: &[(String, f64)]) -> f64 {
	let biggest = home.iter().map(|(_, per)| per.abs()).fold(0.0, f64::max);
	3.0 + biggest * 0.02
}

/// One gesture, the same six ways on both sides: a single notch, three notches
/// taken one at a time, and a fast flick of five — each direction. Answers with
/// pixels a notch per gesture, and prints what the window saw for each, so the
/// shape can be read off the log.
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
		("3 notches Up", 3, 200),
		("flick Up", 5, 0),
		("1 notch Down", -1, 0),
		("3 notches Down", -3, 200),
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
	for click in 0..clicks.abs() {
		if click > 0 && gap > 0 {
			pump(gap);
		}
		mouse.wheel(dir);
	}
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

/// The page as the app hands it over: the wheel's own script, plus counters, so
/// a failure can say which link broke — no script, no scroll, or no wheel. An
/// install that did not land says so here rather than as a zero three asserts
/// later.
fn install(page: &webkit2gtk::WebView) {
	let said = eval_json(
		page,
		&format!(
			"{}\n\
			 window.__calls = 0; window.__wheels = 0; window.__by = {{}}; \
			 const f = window.__talebox_wheel__; \
			 if (typeof f !== 'function') throw new Error('wheel.js did not land'); \
			 const g = (...a) => {{ \
			     window.__calls++; const hand = f(...a); \
			     window.__by[hand] = (window.__by[hand] || 0) + 1; return hand; \
			 }}; \
			 window.__talebox_wheel__ = g; \
			 addEventListener('wheel', () => window.__wheels++, {{ capture: true, passive: true }}); \
			 'wrapped'",
			talebox_app_lib::wheel::PAGE
		),
	);
	assert!(
		said.contains("wrapped"),
		"the page's wheel did not install: {said}"
	);
}

/// Load a page over the probe's own origin and install the wheel; `fresh`
/// forgets the step an earlier leg taught, so this leg starts from the seed.
fn open(page: &webkit2gtk::WebView, url: &str, fresh: bool) {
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
	install(page);
}

/// Call the page's end of the wheel the way `wheel.rs` does — the pointer, then
/// the wheel's shape — and answer with what the box it aimed at is now at: the
/// island's `.doc`, or the document on a page that has no island.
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
	pump(60); // the page decides on the next turn: the engine's own wheel, if
	// any, lands after the call that asked (see `wheel.js`)
	number(
		page,
		"document.querySelector('.doc') ? document.querySelector('.doc').scrollTop \
		 : document.scrollingElement.scrollTop",
	)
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

/// A virtual mouse: the only wheel a Wayland session accepts from a program
/// that is not the person at the keyboard (2026-11-20). It is created when
/// asked for and destroyed when dropped.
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

	pub struct Mouse(File);

	impl Mouse {
		pub fn new() -> std::io::Result<Mouse> {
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
			let mouse = Mouse(file);
			// The session has to notice the device before its first event means
			// anything: libinput picks it up from udev, not from this process.
			std::thread::sleep(std::time::Duration::from_millis(700));
			Ok(mouse)
		}

		/// One notch down. `REL_WHEEL_HI_RES` rides along so devices that think
		/// in fine steps see the same notch as the ones that do not — the pair
		/// libinput itself documents.
		pub fn notch(&mut self) { self.wheel(-1); }

		/// One notch in `dir` (`-1` down, `1` up).
		pub fn wheel(&mut self, dir: i32) {
			self.send(EV_REL, REL_WHEEL, dir);
			self.send(EV_REL, REL_WHEEL_HI_RES, dir * 120);
			self.send(EV_SYN, SYN_REPORT, 0);
		}

		fn send(&mut self, type_: u16, code: u16, value: i32) {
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
			self.0.write_all(bytes).expect("writing to /dev/uinput");
		}
	}

	impl Drop for Mouse {
		fn drop(&mut self) {
			// SAFETY: the same file `UI_DEV_CREATE` was called on.
			unsafe { libc::ioctl(self.0.as_raw_fd(), UI_DEV_DESTROY) };
		}
	}
}
