/**
 * The one channel from an island to the chrome.
 *
 * An island is its own Svelte root, so it cannot slot a component into the
 * chrome's tree (docs/ui/plan.md, "The shape"). But some of what the chrome
 * shows is a fact only the island holds — chunk knows how many chunks you can
 * see, media knows your quota — and those belong in the identity popover, not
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
import { get, writable } from "svelte/store";

/**
 * `null`, or:
 *   `lines`  `[label, value]` pairs about you *in this island*
 */
export const identity$ = writable(null);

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
 * How many surfaces in this island currently own the whole screen.
 *
 * The third thing only the island knows, and the one the notch discipline
 * cannot answer. That discipline is for an island's *standing* furniture — a
 * breadcrumb, a toolbar, a heading — which lays out around the machine because
 * the machine is the room's edge and the furniture is in the room. A takeover
 * is not furniture: chunk's editor, media's lightbox, a drawer, any modal.
 * It replaces the room. Making one of those pad around the corner gear is the
 * wrong answer twice over — it shifts a screen that had nothing to dodge, and
 * it leaves the gear painted over a surface that is supposed to be the only
 * thing you can see or touch.
 *
 * So a takeover says so, and the shell drops the machine behind the island for
 * as long as it is up (`Shell.svelte`, `body.takeover` in `shell.scss`). It is
 * counted rather than a flag because two can be up at once — a confirm over an
 * editor — and the machine comes back when the last one goes.
 *
 * Nobody writes this by hand: mount `@comps/Takeover.svelte` inside the block
 * that renders the surface, and the count is kept for you.
 */
export const takeovers$ = writable(0);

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
