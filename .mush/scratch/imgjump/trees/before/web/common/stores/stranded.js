/**
 * The mount that can fail, and what the eye gets when it does.
 *
 * `mount_island` (`@stores/islands`) is one `await import()` away from a
 * blank page: the import rejects when the tab is offline, and — the everyday
 * case — after a deploy, when the hashed chunks this tab's bundle points at
 * are gone from the server. The old island is already torn down by then, so
 * without a catch the crossing's cover stays up over nothing and only a
 * manual reload recovers (robustness 2026-09-06, WEB-3).
 *
 * The flow lives here, svelte-free, so a test can reject the import and see
 * what the user sees. `islands.js` supplies the svelte half (the root) and
 * the announce; this file supplies the try, and the stranded island that
 * takes the host when the import doesn't: one sentence, one button. Words on
 * the island are the exception in this shell — the gear is the status — and
 * this is the exception: there is no pixel that says "reload".
 */

/**
 * The sentence, by why the import failed. A tab that is offline is told so;
 * anything else is a deploy that pulled this bundle's chunks, for which a
 * reload is the whole answer.
 */
export const STRANDED = {
	fresh: "New version — reload to continue.",
	offline: "You're offline — reload when you're back.",
};

export const stranded_words = (online) => (online ? STRANDED.fresh : STRANDED.offline);

/**
 * Mount `entry`'s island into `host`, or strand the host when its import
 * fails. Resolves either way — the caller's `show()` is the shell's hottest
 * path, and a rejection out of it is the opaque slab.
 *
 * `load` is the entry's loader (`() => import(...)`); `root(mod)` builds the
 * svelte root in `host` and is what `destroy` unmounts; `announce` publishes
 * the entry (hue, pose, `island$`) — called for a stranded island too, since
 * the URL is that island's and the machine should say so.
 */
export async function mount_with(host, entry, load, { root, announce, online, reload }) {
	let mod;
	try {
		mod = await load();
	} catch (err) {
		// Not rethrown, and not retried: the chunk this bundle asked for is
		// what the server no longer has, and the next import of it fails the
		// same way. A reload fetches the bundle that knows the new names.
		console.warn(`[shell] ${entry.name} didn't load:`, err);
		announce(entry);
		return strand(host, entry, stranded_words(online()), reload);
	}
	// After the await, as the palette always has been: the tilt belongs to the
	// island you are about to see, not to a lazy import you are still waiting on.
	announce(entry);
	// The host may already carry `shell.html`'s cold-link line (SHELL-9), and
	// svelte appends to `target` rather than replacing it — so the standing
	// content goes first. `strand()` below does the same, for the same reason.
	host.replaceChildren();
	const instance = root(mod);
	return { entry, destroy: () => instance.$destroy() };
}

/**
 * The island that stands in for one that didn't load: `words`, and the one
 * thing to do about them. Plain DOM — a svelte root for one sentence would be
 * a second thing that has to load. Same shape as a mounted island (`entry`,
 * `destroy`) so `show()` swaps it like any other; `stranded` so the shell
 * knows a link *to* this island is a crossing worth trying again, not an
 * internal move to no-op on.
 */
export function strand(host, entry, words, reload) {
	const doc = host.ownerDocument;
	const p = doc.createElement("p");
	p.className = "stranded";
	// The host clips and paints its own ground (`shell.scss`); this only has to
	// sit in the middle of it, readable.
	p.style.cssText = "margin:0;padding:3em 1.5em;text-align:center";
	p.textContent = `${words} `;
	const button = doc.createElement("button");
	button.textContent = "Reload";
	button.addEventListener("click", reload);
	p.append(button);
	host.replaceChildren(p);
	return { entry, stranded: true, destroy: () => p.remove() };
}
