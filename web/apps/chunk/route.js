/**
 * chunk's route, as the island's own furniture hears it.
 *
 * The island is not the page. Two things outlive what the router swaps:
 *
 *   the box    `Index.svelte`'s `.main` — `position: absolute; inset: 0;
 *              overflow: auto` — is chunk's one scroller, and nothing reset it
 *              across a route change: `/trash` entered from a well scrolled to
 *              800 landed at 736, the page's `<h2>` 716px above the viewport,
 *              and leaving `/trash` at 400 opened the *next* page at 400.
 *              **A page opens at its top.**
 *   the panel  the drawer, mounted across every route
 *              (`pages/Views.svelte:40`), has to close when the page under it
 *              changes. It is the shell's own rule — `apps/talebox/shell.js`'s
 *              `move` announces `shell:moved` and `Shell.svelte`'s `on_moved`
 *              closes the launcher for it — but chunk cannot hear it: that
 *              same file's `cross` returns early for an island's *internal*
 *              move (the island on screen already owns the path), so
 *              `shell:moved` never fires for a chunk route change. The drawer
 *              listens to the URL itself, in its own component; this module is
 *              the scroller's half.
 *
 * `globalHistory` is `routing`'s URL, and every way a page changes goes through
 * it: `routing/history.js::navigate` notifies its listeners, and so does
 * back/forward. The scroller reads it rather than the `location` prop
 * `Views.svelte` is handed because the box belongs to `Index.svelte`, one
 * router above the page — this is the one route source both can read.
 *
 * **The pathname decides, not the move.** What a page *is* is its path: a query
 * or a hash that lands on the same path is the same page, and so is a second
 * `navigate` to where you already are. Those keep their offset; resetting for
 * one of them would take a reader away from what they were reading for nothing.
 * (The drawer's rule is the looser one — *any* move closes the panel a door was
 * taken from — and it is written beside the drawer.)
 *
 * Nothing here imports anything, and the history is a parameter: this is the
 * rule `route.test.js` drives against a fake, which is the only way a scroll
 * offset gets checked without a browser.
 */

/** Does moving between these two locations open a new page? */
export const owes_reset = (from, to) => from?.pathname !== to?.pathname;

/**
 * Hold the island's one scroller at the top of whatever page just landed:
 * `box().scrollTop` goes back to 0 on each move onto a new path, and only on
 * one.
 *
 * `box` is a **thunk, not the element**, and that is not decoration: `.main`
 * sits inside the gate's slot (`@comps/Gate.svelte`), which renders only once
 * it has answered who you are — *after* this island's own `onMount`, where the
 * element is still `undefined`. Capturing it there would throw inside
 * `navigate` on the first move and no page would open at all. Asking at the
 * move costs nothing and cannot go stale; nothing to reset is no reset.
 *
 * `history` is `routing`'s `globalHistory` (a stand-in under test). Returns the
 * unlistener, for `onDestroy`.
 */
export function watch_scroller(history, box) {
	let shown = history.location;
	return history.listen(({ location }) => {
		if (!owes_reset(shown, location)) return;
		shown = location;
		const el = box();
		if (el) el.scrollTop = 0;
	});
}
