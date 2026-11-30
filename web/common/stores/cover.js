/**
 * The shell's cover: what an island swap happens behind.
 *
 * Swapping an island is the most expensive thing this shell does, and it is not
 * expensive because of anything the shell does wrong. Attaching a 2000-node
 * subtree costs ~103ms in WebKitGTK against ~49ms in Firefox, and only ~17ms of
 * that is the insertion — the rest is laying out and painting what just became
 * visible. There is no version of that which is cheap. It can only be spent
 * somewhere nobody is looking.
 *
 * The dive already knew this. It grows a gear past the screen's corners and
 * swaps behind a solid disc, which is why it can afford to destroy one
 * component tree and build another in a single frame. This is the same trick
 * without the gear: a slab of the page's own ground, faded up over everything,
 * the swap done behind it, held until the frames come back (`@utils/calm`),
 * then faded out onto an island that is already assembled.
 *
 * **It belongs to the crossing, not to any one animation**, and that is the
 * whole reason it lives here rather than in `Shell.svelte` where it started.
 * The first version covered the launcher's frame tap, because that was the trip
 * that stuttered worst — and it worked, intermittently, in a way nobody could
 * explain. The explanation was that the frame is an ordinary `<a href>`: tapped
 * while the launcher is still flying open (a second to two and a half,
 * `Machine.svelte`'s `dur_of`), `on_frame` declines it and the click falls
 * through to the shell's delegator, which swapped in full view. Same
 * destination, same cost, no cover — depending on how fast you tapped.
 *
 * So the cover is not the frame tap's. It is every crossing `show()` drives:
 * the delegated links, the back button, and the launcher's frame whichever way
 * it is taken. The dive is the one exception, and only because it brought its
 * own.
 *
 * Reduced motion doesn't get one. There is no animation to protect, so a slab
 * would be a blank screen with a wait behind it — the cost still lands, it just
 * lands honestly, which is what that setting is asking for.
 */
import { writable } from "svelte/store";
import { calm_start, calm_step } from "@utils/calm";
import { armed as expanding } from "@utils/expand";

/**
 * `null` when there is no crossing. `"in"` while the slab fades up — nothing
 * has swapped yet, and it is already eating taps, because from the click to the
 * swap is a fifth of a second in which the page you are leaving is still live.
 * `"hold"` once it is opaque: the swap happens and the wait runs.
 *
 * `Shell.svelte` renders it, and is also the one that reports back when the
 * fade is done — a transition's end is the only honest "it is opaque now", and
 * a timer that agrees with it by arithmetic is a timer that will one day not.
 */
export const cover$ = writable(null);
/**
 * ms up, and ms back down. Down is longer: arriving should read as a reveal,
 * and it plays over whatever entrance the new island is already running.
 *
 * Down is also the **whole** of the crossing's colour change. The cover is
 * opaque from `raised` until the calm wait ends, so the ground's cut — one
 * inline write in `mount_island`, and `#island` and <body> both take it with no
 * transition — happens where nothing can see it. These 280ms of an opaque old
 * ground going transparent over a new one are the only frames in which a
 * palette change is visible at all. Lengthen this to slow the crossfade; there
 * is no other knob, and nothing on the way in or during the hold can add one.
 */
export const UP = 180;
export const DOWN = 280;

/**
 * The ground this crossing is *leaving*, as a hue offset. The slab wears it,
 * pinned, for its whole life — see `Shell.svelte`, which is where the reason it
 * has to be pinned is written down.
 *
 * Read off <body>'s inline offset rather than asked of the registry, because
 * that is where `mount_island` writes it: what is on screen right now is the
 * only honest answer, and it stays the right one on an app's own door, which
 * never announces at all.
 *
 * Captured in `raise` and nowhere else, because that call is the last moment
 * the departing island is still the one on screen — `navigate`, `show` and
 * `announce` are all the arrival. A second crossing that inherits a cover
 * already up deliberately does *not* recapture: the ground the eye last saw is
 * the one to fade from, and by then <body> is already wearing the arrival's.
 */
export const leaving$ = writable(0);

/**
 * …and whether that ground was a darkroom (water.css, `.darkroom`): an island
 * that keeps its lights down in both themes leaves through a slab that does
 * too, or the crossing would fade from a ground the eye never saw. Read off
 * <body>'s class for the same reason the offset is read off its style.
 */
export const leaving_dark$ = writable(false);

/**
 * …and the island it is *arriving* at — the registry entry, or null. The slab
 * plays the arrival's atoms dialect over the leaving ground (`Shell.svelte`):
 * the destination speaking while the swap happens behind it. Set on every
 * `raise`, including one that inherits a cover already up — the ground the eye
 * fades from stays pinned (`leaving$`), but the atoms must be the island you
 * are actually going to.
 */
export const arriving$ = writable(null);

const reduce = globalThis.matchMedia?.("(prefers-reduced-motion: reduce)");

let phase = null;
/** when the slab last started its fade-out — `covering`'s tail */
let dropped_at = -Infinity;
const set = (p) => cover$.set((phase = p));
/** everyone waiting for it to be opaque */
let waiting = [];
/** which crossing owns the cover — a `drop` from an older one is not news */
let gen = 0;
/**
 * The wait's one frame handle. **Kept, so a chain can be cancelled:** the first
 * rAF used to be dropped on the floor, which left a newer crossing unable to
 * stop it and let a second `drop` start a second chain beside the first.
 */
let drop_raf = 0;

/**
 * Ask for the cover. Resolves once it is opaque and the swap can happen —
 * or immediately with `false` when there isn't going to be one, which is the
 * caller's cue to cross plainly and not to `drop`. `to` is the registry entry
 * this crossing arrives at (for `arriving$`); the store stays registry-free —
 * the caller already matched the route to know a crossing was happening.
 */
export function raise(to) {
	// **An expansion brings its own motion.** A media element named itself in
	// the click (`@utils/expand`), and the browser's view transition is the
	// crossing — a slab over it would hide the one thing being watched. No
	// cover, no arrival's atoms (they are a cover's face).
	if (expanding()) return Promise.resolve(false);
	gen++;
	arriving$.set(to ?? null);
	if (reduce?.matches) return Promise.resolve(false);
	if (phase === "hold") return Promise.resolve(true);
	if (phase !== "in") {
		const body = globalThis.document?.body;
		leaving$.set(body?.style.getPropertyValue("--hue-offset") || 0);
		leaving_dark$.set(!!body?.classList.contains("darkroom"));
		set("in");
	}
	return new Promise((r) => waiting.push(r));
}

/** `Shell.svelte`: the fade is done, the screen is ours */
export function raised() {
	set("hold");
	const w = waiting;
	waiting = [];
	for (const r of w) r(true);
}

/**
 * Let it go — but not yet. The island is *built*; the frames after that are
 * where its layout, its first paint and the old one's garbage land, and
 * uncovering into those is the stutter this exists to hide. So the wait runs
 * first, on raw frame deltas, and clearing the store is the release: the fade
 * out and whatever entrance was holding for it are the same assignment.
 */
export function drop() {
	const mine = gen;
	const c = calm_start();
	let last = performance.now();
	// one chain: a second `drop` (or a newer crossing) takes the handle over
	if (drop_raf) cancelAnimationFrame(drop_raf);
	drop_raf = 0;
	const tick = (t) => {
		// a newer crossing took the cover while we were waiting on this one
		if (mine !== gen) return;
		let done = false;
		try {
			const dt = (t - last) / 1000;
			last = t;
			if (calm_step(c, dt)) {
				dropped_at = performance.now();
				set(null);
				done = true;
			}
		} catch (e) {
			// **a wait that cannot be measured is over.** The slab is a full screen
			// over everything, so the one thing it may never do is stay up because a
			// frame threw: uncover now and say why. `Machine.svelte:433`'s rule with
			// the release where the re-arm would be — a cover whose measure is broken
			// has no next frame to owe.
			dropped_at = performance.now();
			set(null);
			done = true;
			console.error("the cover's wait threw; uncovering now", e);
		} finally {
			if (!done) drop_raf = requestAnimationFrame(tick);
		}
	};
	drop_raf = requestAnimationFrame(tick);
}

/**
 * Is the slab on screen right now — rising, held, or still fading out?
 *
 * For islands that animate their own repaints (kurji's view transitions): a
 * scene change performed under the cover is paid for twice — once for pixels
 * nobody can see, and once more because view-transition snapshots paint in
 * the browser's *top layer*, above any z-index this document has, so the
 * arriving island's cells flash **over** the slab for the transition's length.
 * The dive's gear survives that only because kurji pins its group at z 20;
 * the slab has no name up there. Ask this before performing; a swap while it
 * answers true should just cut.
 *
 * The `DOWN` tail is the fade-out: `cover$` clears the moment the release
 * starts, but the slab is still half-on-screen for those 280ms and a snapshot
 * would still paint over it.
 */
export function covering() {
	return phase != null || performance.now() - dropped_at < DOWN;
}
