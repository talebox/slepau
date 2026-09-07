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
import { navigate } from "routing";
import { REGISTRY, match_route, owns } from "@stores/registry";
import { mount_island } from "@stores/islands";
import { raise, drop } from "@stores/cover";

new Shell({
	target: document.getElementById("chrome"),
});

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
 */
async function show() {
	const next = match_route(location.pathname);
	if (on(next)) return;
	const mine = ++token;
	current?.destroy();
	current = undefined;
	const mounted = await mount_island(host);
	if (mine !== token) return mounted.destroy();
	current = mounted;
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
 * The cover goes up before the URL moves, not after. An island still on screen
 * re-renders when its router hears a path it doesn't have a view for, and that
 * is a frame's work spent on a picture about to be thrown away — better it is
 * thrown away behind something.
 */
async function cross(to) {
	const path = to ? new URL(to, location.href).pathname : location.pathname;
	// An island's *internal* move: no swap, so nothing to cover and nothing to
	// wait for. Its own router hears the navigation and `show` would no-op.
	const next = match_route(path);
	if (on(next)) return void (to && navigate(to));
	// A back/forward has no `to`: the browser moved the URL before `popstate`
	// fired, so the old island's router is about to hear a path it doesn't own
	// and re-render behind a slab that is still fading up. Tear it down here,
	// in the synchronous prefix of this handler — the shell's listener is
	// registered first, so this runs before the routing lib's own popstate
	// listener, and there is nothing left to re-render. The body still wears
	// the departing island's hue (`mount_island` cuts it on mount, not on
	// destroy), so the slab — captured at the raise just below — is the same
	// colour as the ground, and the fade-up plays over nothing. The reveal
	// is unchanged.
	if (!to) { current?.destroy(); current = undefined; }
	// …told where we are going, so the slab can play the arrival's atoms.
	const covered = await raise(next);
	if (to) navigate(to);
	await show();
	if (covered) drop();
}

show();
// Back/forward across islands. Same-island history is the island router's,
// and `show` no-ops for it.
addEventListener("popstate", () => cross());

/**
 * The machine's own door (`Machine.svelte`). A dive navigates at the moment
 * the picked gear covers the screen — there is no real click left by then to
 * delegate, and `navigate()` alone would move the URL without swapping the
 * island (the shell's one footgun). One event, same two calls as a click.
 */
addEventListener("shell:navigate", (e) => {
	navigate(e.detail);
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
	// Only paths this shell actually owns. `match_route` falls back to home
	// for anything under /app, so ask the registry the strict question.
	if (!REGISTRY.some((r) => owns(r, url.pathname))) return;

	e.preventDefault();
	// Through the router's history, not `history.pushState`: `routing`'s
	// listeners are how the islands' Routers hear about the move — one history
	// for the whole page, or the shell and its islands disagree about where
	// they are.
	//
	// It is also why **every** link comes through here, crossing or not: because
	// this is the islands' own history, a link *within* the island you are on is
	// heard by that island's router. Letting those fall through to the browser
	// instead — which is what an earlier crossings check did — means the app's
	// own gear reloads the world and reopens its socket to land on a view
	// already on screen. `cross` asks whether this is a crossing only to decide
	// whether it is worth covering; it navigates either way.
	cross(url.pathname + url.search + url.hash);
});
