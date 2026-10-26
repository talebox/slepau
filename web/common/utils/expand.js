/**
 * **The expansion** — one media element growing into the viewer's stage.
 *
 * The picture, the video's poster, an audio strip and a file's card all lead to
 * the same deep screen (`apps/kurji/Details.svelte`). When that screen opens
 * *in place* (a chat hosting kurji's stage, `apps/tavla/lib/gallery.js`) or over
 * the shell (`apps/talebox/shell.js`'s `show()`), a hand should see the thing it
 * touched become the stage, not a cut. That is one `view-transition-name` on
 * each side of the swap, and `document.startViewTransition` is the browser's own
 * answer:
 *
 *     mark(el)          the clicked element, before the move (the old snapshot)
 *     run(update)       wraps the DOM update; inside it the mark is taken off
 *                       the old element, the update runs, `tick()` flushes
 *                       Svelte, and the incoming stage is named and waited for
 *     clear()           both names off, after the transition
 *
 * **One name, one element per side.** A second marked element would make the
 * name non-unique and the browser would skip the whole transition, so `mark`
 * clears the last one first. The name is a single constant: only one expansion
 * is ever in flight.
 *
 * **Degrade to today's swap.** `startViewTransition` missing (an old engine, a
 * webview), or `prefers-reduced-motion: reduce` — the update simply runs, the
 * names are cleared, and nothing about the move changes. The shell's own cover
 * decides for itself whether it is raised; that is the caller's business
 * (`shell.js` skips it when `armed()`).
 *
 * `[data-vt-stage]` is the incoming side's contract: the viewer's stage wears
 * it (`apps/kurji/Details.svelte`). It can arrive a beat late (the record is a
 * socket answer), so the update callback waits for it briefly rather than
 * capturing a snapshot with no name on it.
 */
import { tick } from "svelte";

/** The one name. A CSS custom property is not enough: a view-transition-name
 *  is a keyword, and both sides must spell it the same. */
export const NAME = "media-expand";

const reduce = globalThis.matchMedia?.("(prefers-reduced-motion: reduce)");

/** the clicked element the old snapshot names */
let marked = null;
/** the incoming stage the new snapshot names */
let stage = null;

/** Can this browser run one at all, with this person's settings? */
export function can() {
	return !!globalThis.document?.startViewTransition && !reduce?.matches;
}

/** Is a marked expansion waiting for the move the caller is about to make?
 *  `shell.js`'s crossing reads this to know not to raise its cover. */
export function armed() {
	return !!marked && can();
}

/** Name the clicked element — call this in the click itself, before any move,
 *  so the old snapshot has it. Guarded: a headless test's stand-in has no
 *  `style`, and naming must never be the thing that breaks a tap. */
export function mark(el) {
	if (!el) return;
	clear();
	try {
		if (el.style) el.style.viewTransitionName = NAME;
	} catch {
		/* no style to name */
	}
	marked = el;
}

/** Both names off. Safe to call at any time, in any environment. */
export function clear() {
	if (marked) {
		try {
			if (marked.style) marked.style.viewTransitionName = "";
		} catch {
			/* nothing to clear */
		}
		marked = null;
	}
	if (stage) {
		try {
			stage.style.viewTransitionName = "";
		} catch {
			/* nothing to clear */
		}
		stage = null;
	}
}

/** The incoming stage can be a socket answer away. Wait for it, but not
 *  forever: a slow record gets the plain swap the browser already does. */
async function place(wait_ms = 300) {
	const until = performance.now() + wait_ms;
	let el = globalThis.document?.querySelector("[data-vt-stage]");
	while (!el && performance.now() < until) {
		await new Promise((r) => setTimeout(r, 16));
		el = globalThis.document?.querySelector("[data-vt-stage]");
	}
	if (!el) return;
	el.style.viewTransitionName = NAME;
	stage = el;
}

/**
 * Run `update` (which must move the DOM into its next state) behind one view
 * transition, when the browser can. Answers what `update` answered.
 *
 * The new snapshot is taken when the callback resolves, so the order inside it
 * matters: the old name comes off **before** the update (or both sides would
 * carry the same name), the update and `tick()` put the new DOM in, and only
 * then is the incoming stage named.
 */
export async function run(update) {
	if (!armed()) {
		try {
			return await update();
		} finally {
			await tick();
			clear();
		}
	}
	let out;
	let ran = false;
	try {
		const transition = globalThis.document.startViewTransition(async () => {
			ran = true;
			if (marked) {
				marked.style.viewTransitionName = "";
			}
			out = await update();
			await tick();
			await place();
		});
		// The caller's next step (dropping the cover, closing the stage) should
		// not wait for the animation; `finished` is only for cleanup.
		transition.finished.then(clear, clear);
		await transition.updateCallbackDone;
	} catch {
		// A transition that refuses (a second one in flight, a policy) must not
		// cost the move: if the callback never ran, the update still has to.
		if (!ran) out = await update();
		clear();
	}
	return out;
}
