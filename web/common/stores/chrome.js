/**
 * The one channel from an island to the chrome.
 *
 * An island is its own Svelte root, so it cannot slot a component into the
 * chrome's tree (docs/ui/plan.md, "The shape"). But some of what the chrome
 * shows is a fact only the island holds — chunk knows how many chunks you can
 * see, kurji knows your quota — and those belong in the identity popover, not
 * in a third copy of a user card per app.
 *
 * So: one store, written by the island, read by the chrome. Nothing else goes
 * through here. If the chrome starts wanting a second kind of fact, it wants a
 * second field on this payload, not a second mechanism.
 *
 * Publishing is part of the destroy contract: an island that sets this must
 * clear it on destroy, or the chrome will report the last island's numbers as
 * if they were this one's.
 *
 *     $: identity$.set({ lines: [["Owned", n]] })
 *     onDestroy(() => identity$.set(null))
 */
import { derived, get, writable } from "svelte/store";

/**
 * `null`, or:
 *   `lines`  `[label, value]` pairs about you *in this island*
 */
export const identity$ = writable(null);

/**
 * The chrome's search, as a door an island can knock on.
 *
 * `identity$` above is the island talking to the chrome; this is the other
 * way, and it exists for one reason — the way into the search is a magnifier
 * on the identity card (`@comps/Identity.svelte`), and that card is worn by
 * islands that have no shell tree to reach into. Ctrl-K and that button are
 * the same act.
 *
 * The flag **is** the overlay's open state rather than a request to open it:
 * the shell binds `Search.svelte`'s `open` to it (`Shell.svelte`), so the
 * overlay's own close — Escape, the ×, a row — writes `false` back and
 * nothing has to be cleared afterwards.
 *
 * **And it is a door, not a decoration.** Only the shell mounts the overlay,
 * so a card behind an app's own door must not draw the button at all
 * (`Identity.svelte` guards it with `IN_SHELL`).
 */
export const search$ = writable(false);

/** open the chrome's search — the identity card's magnifier, Ctrl-K's twin */
export const open_search = () => search$.set(true);

/**
 * The tick contract (docs/ui/chrome.md, "The tick contract").
 *
 * The other thing only the island knows: whether its work is landing. The
 * chrome turns that into the one ambient fact it carries — the gear pays a
 * visit when something happened, and squats on the corner when something
 * broke. Four events, and they are the four an island already has:
 *
 *     fired()      an action left — a save, a delete, an upload
 *     landed()     …and the server took it. One pitch.
 *     failed()     …and it didn't. The gear drops out of mesh.
 *     resolved()   the failure is dealt with; catch up and go home.
 *
 * `remote()` is the fifth and it isn't the island's: it is another member's
 * save arriving over the socket as a resource ping. Same forward pitch — the
 * gear doesn't care whose hand turned the machine — counted separately only so
 * the chrome can be told to ignore them if co-editing turns out noisy.
 *
 * Counters, not a queue, and monotonic ones: the chrome reads the difference
 * since the frame before, so a reader that misses a frame (a background tab,
 * a slow phone) coalesces instead of losing the news. `jams` counts the
 * *outstanding* failures, so the gear stays parked while any of them is.
 *
 * Nothing here knows what a gear is, and the chrome never calls back into an
 * island. If a second kind of news ever turns up it wants a fifth counter on
 * this payload, not a second mechanism — same rule as `identity$` above.
 */
export const work$ = writable({ inflight: 0, ticks: 0, remotes: 0, jams: 0 });

/**
 * The surfaces in this island that currently own the whole screen, innermost
 * last — and, for each, where the machine may stand while it is up.
 *
 * The third thing only the island knows, and the one the notch discipline
 * cannot answer. That discipline is for an island's *standing* furniture — a
 * breadcrumb, a toolbar, a heading — which lays out around the machine because
 * the machine is the room's edge and the furniture is in the room. A takeover
 * is not furniture: chunk's editor, kurji's lightbox, a drawer, any modal.
 * It replaces the room. Making one of those pad around the corner gear is the
 * wrong answer twice over — it shifts a screen that had nothing to dodge, and
 * it leaves the gear painted over a surface that is supposed to be the only
 * thing you can see or touch.
 *
 * Hiding the machine instead was the wrong answer once more. The surfaces that
 * take the screen are the ones *making the news*: chunk's editor is where the
 * autosave lands, kurji's lightbox is where renames and shares land. Standing
 * the machine down for their whole duration throws away the one indicator the
 * system exists to show, for exactly as long as you are doing the thing it
 * reports on.
 *
 * So a takeover doesn't send the machine away — it **gives it a berth**: an
 * edge of the screen, and an end of that edge, where a detached half-gear can
 * live without sitting on anything. Only the surface knows which corner of
 * itself is empty, so only the surface can say (`@comps/Takeover.svelte`):
 *
 *     <Takeover edge="bottom" align="end" />   // …down there, out of the way
 *     <Takeover />                             // …nowhere: leave the screen
 *
 * A list rather than a flag because two can be up at once — a confirm over an
 * editor — and the innermost one is the one on top, so it picks. The machine
 * comes home when the last one goes.
 *
 * Nobody writes this by hand: mount `@comps/Takeover.svelte` inside the block
 * that renders the surface, and the entry is kept for you.
 */
export const takeovers$ = writable([]);

/**
 * …and the one the machine reads: the innermost takeover's berth, or `null`
 * for "stay home". An entry with no `edge` is a takeover that wants the
 * machine off the screen entirely.
 */
export const berth$ = derived(takeovers$, (l) => (l.length ? l[l.length - 1] : null));

const bump = (d) => work$.update((w) => ({ ...w, ...d(w) }));

/** an action left the island */
export const fired = () => bump((w) => ({ inflight: w.inflight + 1 }));
/** …and landed. `n` for a batch that was always one action to the person. */
export const landed = (n = 1) =>
	bump((w) => ({ inflight: Math.max(0, w.inflight - 1), ticks: w.ticks + n }));
/** …or didn't */
export const failed = () =>
	bump((w) => ({ inflight: Math.max(0, w.inflight - 1), jams: w.jams + 1 }));
/** …and was sorted out. The save it was carrying counts, late. */
export const resolved = () =>
	bump((w) => ({ jams: Math.max(0, w.jams - 1), ticks: w.ticks + 1 }));
/** somebody else in the household saved something */
export const remote = (n = 1) => bump((w) => ({ remotes: w.remotes + n }));

/**
 * The four events as one call, because almost every action an island takes is
 * a promise and the bookkeeping is the same every time.
 *
 * The part worth stating out loud is what a success does to an *older*
 * failure. A jam is outstanding until something clears it, and nothing else
 * can: the write that failed is gone, and no island is going to retry it on
 * your behalf. What proves the trouble is over is **the next write that
 * lands** — so one does, and the backlog it was holding goes with it, ticking
 * as it clears. That is the catch-up whirr, and it is why `resolved()` says
 * the save it was carrying "counts, late".
 *
 * A save is not required to be the *same* save. You edit, you go through a
 * tunnel, the save fails and the gear parks; you come back, save anything at
 * all, and the machine re-engages. Insisting on the original write would
 * leave the gear squatting on the corner over a draft the person has since
 * moved on from.
 *
 * Rejections pass straight through — every caller's `catch` still runs, and
 * nothing here changes what an island does about its own errors.
 */
export function report(promise) {
	fired();
	return promise.then(
		(v) => {
			landed();
			for (let n = get(work$).jams; n > 0; n--) resolved();
			return v;
		},
		(e) => {
			failed();
			throw e;
		}
	);
}
