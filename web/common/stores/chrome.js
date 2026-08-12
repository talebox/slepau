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
 *     $: identity$.set({ settings: at("/settings/"), lines: [["Owned", n]] })
 *     onDestroy(() => identity$.set(null))
 */
import { writable } from "svelte/store";

/**
 * `null`, or:
 *   `settings`  where this island keeps your settings, if it has such a page
 *   `lines`     `[label, value]` pairs about you *in this island*
 */
export const identity$ = writable(null);
