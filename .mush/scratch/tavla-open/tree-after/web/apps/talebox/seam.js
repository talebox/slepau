/**
 * The history seam: one subscription to every way the URL moves.
 *
 * Split out of `shell.js` and given no imports at all — no DOM, no Svelte, no
 * Parcel aliases — for one reason. What this holds shut is a blank page, and a
 * blank page is the one failure no unit test can see: the island stays mounted,
 * its router has no route for the new path, nothing renders, and a reload fixes
 * it. What *can* be checked is whether the seam fires, and that is the whole
 * mechanism. `seam.test.js` drives this against a fake window.
 *
 * Before it, the swap hung off the caller: `show()` was called beside
 * `navigate()` by the click delegator and by nobody else, so every other way of
 * moving the URL — a `<Link>`, a bare `navigate()`, a raw `history.pushState`
 * (`apps/vreji/store.js`) — moved it and left the island behind. That invariant
 * was held by hand in three places: a regex lint over the tree, a runtime
 * refusal in `Link.svelte`, and a section of AGENTS.md, none of which could see
 * a target computed at runtime.
 */

/**
 * Call `moved()` whenever the URL moves — `pushState`, `replaceState` or a
 * back/forward — and hand back the one escape hatch.
 *
 * A replace is watched for the same reason a push is: the island on screen
 * doesn't own the new path either way.
 *
 * `scope` is the window (a stand-in under test). Wrapping is cooperative: the
 * Talebox app's bridge (`app/src/bridge.js`) wraps the same two methods from an
 * init script that runs before this bundle, so ours calls its, which calls the
 * real one. Nothing here swallows a call, changes a return value or eats a
 * throw — a webview that refuses `pushState` on a custom scheme still refuses
 * it, out loud, where the bridge logs it.
 *
 * The `popstate` listener is registered here rather than by the caller so that
 * "every way the URL moves" is one place and one reading. It goes on at the
 * moment this is called, which for the shell is boot — before any island's
 * router registers its own, which is what lets the caller tear the old island
 * down before that router hears a path it doesn't own.
 */
export function watch_history(moved, scope = globalThis) {
	let held = 0;
	const fire = () => {
		if (!held) moved();
	};
	const history = scope.history;
	for (const name of ["pushState", "replaceState"]) {
		const real = history[name].bind(history);
		history[name] = (state, title, url) => {
			const out = real(state, title, url);
			fire();
			return out;
		};
	}
	scope.addEventListener("popstate", fire);

	/**
	 * Move the URL *without* waking the seam — for the one caller that is doing
	 * the swap itself, and for the crossing that already raised its own cover.
	 * Returns whatever `fn` returns.
	 *
	 * A counter and not a flag, so a nested hold can't open the seam early on
	 * the way out; `finally`, so a throw inside `fn` doesn't leave it shut
	 * forever — a seam stuck shut is the old footgun back, silently.
	 */
	return function hold(fn) {
		held++;
		try {
			return fn();
		} finally {
			held--;
		}
	};
}
