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

async function show() {
	const next = match_route(location.pathname);
	if (current?.entry === next) return;
	const mine = ++token;
	current?.destroy();
	current = undefined;
	const mounted = await mount_island(host);
	if (mine !== token) return mounted.destroy();
	current = mounted;
}

show();
// Back/forward across islands. Same-island history is the island router's,
// and `show` no-ops for it.
addEventListener("popstate", show);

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
	// It is also why there is no "only crossings" case here: because this is the
	// islands' own history, a link *within* the island the user is already on is
	// heard by that island's router, and `show` no-ops for it. Letting those
	// fall through to the browser instead — which is what an earlier crossings
	// check did — means the app's own gear reloads the world and reopens its
	// socket to land on a view already on screen.
	navigate(url.pathname + url.search + url.hash);
	show();
});
