/**
 * Mounts the shell chrome and whichever island the path asks for.
 *
 * The chrome is the shell's own Svelte root; the island is a separate one
 * mounted into #island by the registry (docs/ui/plan.md, "The shape").
 *
 * Islands are swapped, never stacked: crossing from one to another destroys
 * the old root first, which is what makes the destroy contract enforceable
 * from one place instead of being every app's private problem. An island's
 * *internal* navigation (chunk moving between its own views) never reaches
 * here — the entry doesn't change, so nothing is torn down.
 */
import Shell from "./Shell.svelte";
import { get } from "svelte/store";
import { navigate } from "routing";
import { REGISTRY, match_route, owns } from "@stores/registry";
import { mount_island } from "@stores/islands";
import { raise, drop } from "@stores/cover";
import { pose$, boot as boot_pose } from "@stores/pose";
import { user_promise } from "@stores/user";
import { run as expansion } from "@utils/expand";
import { watch_history } from "./seam.js";
// **The phone's card is the room's, not one element's** (`@stores/card`,
// `docs/vidni.md` §7.3): while a screen stands, the lock screen's words are the
// bar's fold and its arrows are the bar's own four presses; a detached hand's
// card is its own sound. Tied here, at the one boot the machine has, because
// `@stores/sound` may not import `@stores/bar` — bar.js reads `sound` at its own
// top level, and the cycle would leave one of the two stores unbuilt.
import { bar$, bar_acts } from "@stores/bar";
import { card_refresh, route_card } from "@stores/sound";

route_card(() => ({ bar: get(bar$), acts: bar_acts }));
// the room's echo is the card's other half — the element's own `set`s are
// `@stores/sound`'s (`publish_card`), and this is every echo the bar receives
bar$.subscribe(() => card_refresh());

/**
 * **The shell mounts after the pose is known** (`docs/vidni.md` §3). A
 * television must open as a screen, and the answer is one `shell_state` ask in
 * the app (or the word already in `localStorage` in a browser) — so the mount
 * waits for it rather than drawing the hand's shell and swapping under the
 * room's eye.
 *
 * **A screen has no islands and no history seam.** The pose is the shell's, not
 * an island's (`Shell.svelte` draws it), there are no URLs for a screen to
 * move, and nothing below the guard — the island host, the crossing, the click
 * delegator — has anything to do. So the screen stops here, with `Shell`
 * mounted over the cold line.
 */
async function mount() {
	await boot_pose();
	// **A screen with no session must draw the pairing pose, not a blank.**
	// `/auth/user` is already one ask for every page (`@stores/user`); waiting
	// for it here is the difference between the screen's first frame being the
	// code it wants approved and being a black rectangle that swaps under the
	// room's eye.
	await user_promise.then(
		() => {},
		() => {},
	);

	new Shell({
		target: document.getElementById("chrome"),
	});

	if (get(pose$) === "screen") return;

	const host = document.getElementById("island");
let current;
/**
 * Mounting is async, so two fast navigations could both be in flight. The
 * token makes the last one win: an earlier mount that finishes late throws
 * its own instance away instead of leaving two islands in the host.
 */
let token = 0;

/**
 * Is `entry` the island on screen? Not when what is on screen is the
 * sentence that stands in for it (`@stores/stranded`): a link to *that*
 * island is a crossing to try again — back online, the import works — and
 * not an internal move to leave to a router that never loaded.
 */
const on = (entry) => current?.entry === entry && !current.stranded;

/**
 * `mount_island` never rejects — a failed import mounts the stranded island
 * instead — so this never leaves `current` undefined behind a raised cover.
 *
 * **The one move, and the one place an expansion becomes a view transition**
 * (`@utils/expand`): a media element names itself in its own click, and the
 * wrapper lives here rather than in each caller, so a caller that changes (a
 * search hit, a notice, the back button) keeps the transition without new
 * wiring. With no marked element — or no `startViewTransition`, or reduced
 * motion — the same function runs the swap plainly.
 */
async function show() {
	const next = match_route(location.pathname);
	if (on(next)) return;
	return expansion(async () => {
		const mine = ++token;
		current?.destroy();
		current = undefined;
		const mounted = await mount_island(host);
		if (mine !== token) return mounted.destroy();
		current = mounted;
	});
}

/**
 * A crossing, behind the shell's cover (`@stores/cover`).
 *
 * Every way into another island lands here except the dive, which brings its
 * own cover — a gear the size of the screen. That is the whole rule, and it is
 * stated as one because the alternative was discovered the hard way: a cover
 * hung off one *animation* covers whichever taps happen to reach that
 * animation, and the ones that don't cost exactly as much with nothing in
 * front of them.
 *
 * Two shapes, and the difference is only *when* the URL moved:
 *
 *   `cross(to)`  we are about to move it — the cover goes up first
 *   `cross()`    it already moved and we are catching up
 *
 * The cover goes up before the URL moves where we have the choice. An island
 * still on screen re-renders when its router hears a path it doesn't have a
 * view for, and that is a frame's work spent on a picture about to be thrown
 * away — better it is thrown away behind something.
 */
async function cross(to) {
	const path = to ? new URL(to, location.href).pathname : location.pathname;
	// An island's *internal* move: no swap, so nothing to cover and nothing to
	// wait for. Its own router hears the navigation and `show` would no-op.
	const next = match_route(path);
	if (on(next)) return void (to && move(to));
	// The URL moved before we heard (a back/forward, or a `navigate()` the
	// seam below caught), so the old island's router is about to hear a path
	// it doesn't own and re-render behind a slab that is still fading up. Tear
	// it down here, in the synchronous prefix of this handler — the seam's
	// `popstate` listener is registered at boot, ahead of any island router's,
	// and its `pushState` wrapper runs inside the call itself, before
	// `routing`'s `navigate` notifies anyone. Either way there is nothing left
	// to re-render by the time the routers hear. The body
	// still wears the departing island's hue (`mount_island` cuts it on mount,
	// not on destroy), so the slab — captured at the raise just below — is the
	// same colour as the ground, and the fade-up plays over nothing. The
	// reveal is unchanged.
	if (!to) { current?.destroy(); current = undefined; }
	// …told where we are going, so the slab can play the arrival's atoms.
	// `raise` itself stands down for an expansion (`@stores/cover`): the
	// browser's view transition is the crossing, and a slab would hide it.
	const covered = await raise(next);
	if (to) move(to);
	await show();
	if (covered) drop();
}

/**
 * Paths this shell has an island for — the same strict question the click
 * delegator asks, because `match_route` falls back to home for anything under
 * /app. A URL move to anywhere else (a login bounce, an app's own door) is not
 * a crossing and there is nothing to swap to.
 */
const ours = (path) => REGISTRY.some((r) => owns(r, path));

/**
 * **Every** URL move swaps the island, whoever moved it (`./seam.js`).
 *
 * `navigate()` used to move the URL and nothing else. The island on screen
 * stayed mounted, its router had no route for the new path, and the page went
 * blank until a reload — the shell's one footgun, and the most confusing shape
 * a bug can take, because reloading fixes it. The swap now hangs off the URL
 * moving rather than off the caller remembering to ask for it, so `navigate()`
 * anywhere *is* `show()`.
 *
 * Registered at boot, which is what puts the seam's `popstate` listener ahead
 * of every island router's — see `cross`.
 */
const hold = watch_history(() => ours(location.pathname) && cross());

/**
 * `navigate`, with the seam held shut: this caller is doing the swap itself,
 * or is the crossing that already raised the cover.
 *
 * **And a move closes the launcher.** The launcher is a pose of the page it was
 * opened over (`Shell.svelte`), so a door taken from inside it — the identity
 * card's Settings, a gear, the frame — *is* that page being left. Nothing said
 * so, and the pose outlived the page: the settings island arrived wearing the
 * gears and the card, and only a reload got rid of them.
 *
 * Announced, never *edited* into history — and announced **after** the URL has
 * moved. The ordering is the contract here, not style: `close_overlay` clears
 * the `overlay` flag from whichever entry is current, so closing before the
 * move would strip it from the launcher's own entry and Back would land
 * somewhere the launcher never was. Announced late, the new entry has no flag
 * to clear and the launcher's keeps its own — so Back from wherever the door
 * landed brings the launcher back, which is what Back means from inside
 * something you launched (the dive's own contract, `Machine`'s `covered`).
 */
const move = (to, opts) => {
	const out = hold(() => navigate(to, opts));
	dispatchEvent(new CustomEvent("shell:moved"));
	return out;
};

show();

/**
 * The machine's own door (`Machine.svelte`). A dive navigates at the moment
 * the picked gear covers the screen — there is no real click left by then to
 * delegate. It is the one crossing that must *not* raise the shell's slab: it
 * brought its own cover, and two covers over one swap is one of them fading up
 * over nothing. So it does the swap itself and holds the seam shut while the
 * URL moves.
 */
addEventListener("shell:navigate", (e) => {
	move(e.detail);
	show();
});

/**
 * …and its refusal. `dive_from` declines a gear it can't fly (not settled,
 * already diving) so the trip still happens — but with no gear covering it,
 * which makes it an ordinary crossing and not the dive's exception. The gears
 * are `<a href>`s that spend their own click, so this can't be left to the
 * delegator the way the launcher's frame can.
 */
addEventListener("shell:cross", (e) => cross(e.detail));

/**
 * **An outside landing keeps its ancestors, and the invariant is the whole
 * scheme: no surface entry without its ancestors beneath it.** A notice, a deep
 * link, a shared link arrive with no history of their own (the bridge marks its
 * own anchor, `app/src/bridge.js`), so the island's **front** is pushed first —
 * its `prefix` in the registry, the URL it really renders (`/app/tavla` the
 * list, `/app/chunk` the well), read here rather than invented — and then the
 * target on top, so Back walks home → front → surface and only leaves the app
 * after the chain.
 *
 * **`hold` for the front, `cross` for the target**: the pair is two entries but
 * one swap, so the island is not torn down and rebuilt for a front only the
 * history needs. It is pushed **unconditionally** — even when the bar already
 * reads the target's URL (a held room's list), pushing the same URL is legal and
 * adds a real entry Back can reach.
 *
 * **One suppression.** When the app already stands *on the target's surface* —
 * the URL is the target's and the registry entry's own screen mark is in
 * `history.state` (`entry.screen`, `apps/tavla/lib/screens.js`) — the landing
 * does nothing: you are there, and Back is correct precisely because every other
 * road in obeyed the invariant. Without it, a warm tap on the chat being read
 * would stack a front and a target for nothing.
 *
 * **Internal navigation is untouched**: a row's tap, a drawer link, a `<Link>`
 * already stand on the entry they need, and the mark on the anchor is the whole
 * difference between the two roads.
 */
async function land_outside(to) {
	const url = new URL(to, location.href);
	const entry = match_route(url.pathname);
	const target = url.pathname + url.search + url.hash;
	const here = location.pathname + location.search + location.hash;
	const front = entry?.prefix ?? url.pathname;
	// **Already on the target's place**: the island's own marked surface when it
	// has one (`entry.screen`, tavla's chat), or the island's front when the
	// target *is* that front. You are there, and the ancestors are already beneath
	// (the invariant above) — so nothing moves and no pair is stacked for a warm
	// tap on what is already on screen. A surface URL the app only *holds* (a
	// phone's list, the bar still reading `?c=<room>`) is **not** this place, and
	// the landing pushes its front under it.
	const on_place = entry?.screen ? history.state?.[entry.screen] != null : target === front;
	if (target === here && on_place) return;
	// The front is an *ancestor* only when it differs from the target; landing on
	// the front itself is its own one push (`cross` below), never two of the same
	// URL.
	if (target !== front) hold(() => navigate(front, { state: history.state }));
	await cross(target);
}

/**
 * Crossing islands is navigation, not a page load.
 *
 * Without this every in-shell link reloads the world: nginx serves shell.html
 * again, the chrome is rebuilt, the bundle re-evaluated and the socket
 * reopened — and then the back button does it a second time. The grace in
 * `SocketDB` cannot survive a page load, so the only way it ever pays is if
 * the shell keeps its own navigation in the shell.
 *
 * Delegated from the document, so no island has to know it is in one: an
 * island writes an ordinary `<a href>` and it works through either door.
 * Everything that isn't plainly a same-origin link into a registered island
 * is left completely alone — other origins, downloads, targets, new-tab and
 * modified clicks are all real navigations and stay real.
 */
addEventListener("click", (e) => {
	if (e.defaultPrevented || e.button !== 0) return;
	if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
	const a = e.target?.closest?.("a[href]");
	if (!a || a.getAttribute("target") || a.hasAttribute("download")) return;

	// `getAttribute`, not `.href`: the gears are SVG anchors, and on an
	// SVGAElement `.href` is an SVGAnimatedString, not a string. Reading it
	// stringifies to "[object SVGAnimatedString]", `new URL` throws, the
	// exception eats the rest of this listener — including the
	// preventDefault — and the browser quietly does a full page load instead.
	// Which is exactly what a gear did: the most obvious way into an island
	// was the one link that couldn't be intercepted.
	let url;
	try {
		url = new URL(a.getAttribute("href"), location.href);
	} catch {
		return;
	}
	if (url.origin !== location.origin) return;
	// Only paths this shell actually owns — the same question the seam asks.
	if (!ours(url.pathname)) return;

	e.preventDefault();
	// Through the router's history (`cross` → `move` → `navigate`), not a bare
	// `history.pushState`: `routing`'s listeners are how the islands' Routers
	// hear about the move — one history for the whole page, or the shell and
	// its islands disagree about where they are.
	//
	// It is also why **every** link comes through here, crossing or not: because
	// this is the islands' own history, a link *within* the island you are on is
	// heard by that island's router. Letting those fall through to the browser
	// instead — which is what an earlier crossings check did — means the app's
	// own gear reloads the world and reopens its socket to land on a view
	// already on screen. `cross` asks whether this is a crossing only to decide
	// whether it is worth covering; it navigates either way.
	const to = url.pathname + url.search + url.hash;
	// **An outside landing** carries its ancestors (the marked anchor is the
	// bridge's — a notice, a deep link, a shared link); every other link is
	// internal navigation and takes the one move.
	if (a.dataset.landing) return void land_outside(to);
	cross(to);
});
}

mount();
