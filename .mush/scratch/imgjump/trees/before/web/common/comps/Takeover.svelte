<script>
	/**
	 * "This surface owns the screen — machine, here is where you may stand."
	 *
	 * Mount it inside the block that renders a takeover (docs/ui/chrome.md,
	 * "Overlap: the notch discipline"):
	 *
	 *     {#if editing}
	 *       <Takeover edge="bottom" align="end" />
	 *       <div class="editor"> … </div>
	 *     {/if}
	 *
	 * It draws nothing. All it does is hold an entry in `@stores/chrome` up for
	 * exactly as long as it is mounted, which the machine turns into a pose: the
	 * gear rolls out through the serration, the serration retracts behind it,
	 * and the gear comes back in as a detached crescent on the edge you named —
	 * where it goes on ticking and jamming, because the surface that just took
	 * the screen is usually the one making the news.
	 *
	 * **You are choosing an empty corner of your own surface**, and only you can:
	 * the shell has no idea what an editor's toolbar or a lightbox's header look
	 * like. Pick the side and the end that your surface leaves bare.
	 *
	 * Until one does, the default is the bottom border, centred — the spot the
	 * status dot has held on every screen in this house for years, which is the
	 * best evidence there is that nothing else wants it. One house answer beats
	 * eleven screens each drifting to their own; an app that knows better moves
	 * it, and none has to before the pose works.
	 *
	 * With `edge={null}` the machine leaves the screen altogether. That is the
	 * answer for a surface that genuinely has nowhere to put it — and only that,
	 * because a surface with news and no gear on screen is the bug this pose was
	 * built to fix.
	 *
	 * A component rather than a function because the lifetime we want is a
	 * *block's*, and in Svelte that is a component's. `{#if}` creates and
	 * destroys this on the same edges as the surface beside it, so there is no
	 * flag to remember to clear and no way for the two to disagree — the bug
	 * `identity$` next door has to ask callers to avoid by hand.
	 *
	 * The entry goes up at init rather than in `onMount`: it has to be there
	 * before the browser paints the surface, or the gear leaves a frame late.
	 */
	import { onDestroy } from "svelte";
	import { takeovers$ } from "@stores/chrome";

	/** which border the gear sits on: "top" | "bottom" | "left" | "right", or
	 *  `null` for "leave the screen" — see above */
	export let edge = "bottom";
	/** which end of it: "start" | "center" | "end" (of a side border, "end" is
	 *  the bottom) */
	export let align = "center";
	/** …and how far in from that end, px. Ignored when centered. */
	export let off = 100;

	/** identity, not equality: two takeovers may want the same berth */
	const id = {};
	// Reactive, so a surface may move the berth as its own layout changes (a
	// phone's lightbox and a desktop's don't leave the same corner bare).
	$: takeovers$.update((l) => {
		const at = l.findIndex((x) => x.id === id);
		const me = { id, edge, align, off };
		if (at < 0) return [...l, me];
		const n = [...l];
		n[at] = me;
		return n;
	});
	onDestroy(() => takeovers$.update((l) => l.filter((x) => x.id !== id)));
</script>
