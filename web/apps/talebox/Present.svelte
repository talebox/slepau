<script>
	/**
	 * **Present on…** — the item's own cast act (`docs/vidni.md` §7.10.1's fourth
	 * decision, §7.12), mounted on the surface that *is* the record: kurji's
	 * viewer for a picture, a video, a document or a sound; chunk's note page for
	 * a note; the house's strip inside a note's body for the record it plays.
	 *
	 * **It nominates, it does not cast.** The press writes
	 * `@stores/screens::nomination$` — `{record, kind, title, at}` — and the
	 * shell's one picker opens on it (§7.12). A record's surface does not know
	 * which screens are up and must not grow a second picker, so the whole of it
	 * is one store write and one sentence; the cue is written when a screen is
	 * pressed, and only then.
	 *
	 * **The sentence a press promises** is `stage.js::cast_of`'s — derived from
	 * the same three answers the screen obeys (the channel, the exclusivity, the
	 * hold), so the tooltip cannot say one thing and the room do another. A bed
	 * kind (a sound) is a `play`, not a `present`, and the sentence says so.
	 *
	 * **Not on a screen, not without a record.** A screen has no cast act and no
	 * picker (§1: it is touch and go), so the pose is the gate; a surface with no
	 * record id is a page rather than a record, and there is nothing to nominate.
	 *
	 * `icon` is for a column of icon doors (chunk's note page, the house's strip
	 * in a note's body) where a word would not fit; everywhere else the button
	 * wears its own name, because this is the one place a person discovers that a
	 * picture can go on the wall.
	 */
	import { onDestroy } from "svelte";
	import { pose$ } from "@stores/pose";
	import { drop_nomination, nominate } from "@stores/screens";
	import { cast_of } from "./stage.js";

	/** The record's id — a kurji record, or a chunk note (a note's id). */
	export let record = "";
	/** The record's kind, from the surface that knows it (`kind_of`, or `NOTE`
	 *  for a chunk note) — the wire's hint the screen gates (§4). */
	export let kind = "";
	/** What the picker names it: a file's name, a note's title. */
	export let title = "";
	/** An icon-sized button in a column of them, instead of the word. */
	export let icon = false;

	$: hand = $pose$ === "hand";
	$: deed = cast_of(kind);
	$: promise = `Present ${title || "this"} on a screen — it ${deed.said}`;

	function press() {
		nominate({ record, kind, title });
	}

	// The record's surface leaving takes its own nomination with it — a
	// nomination is about the thing on show, and the thing is not on show any
	// more. Only its own: a newer surface's is newer news (`drop_nomination`).
	onDestroy(() => drop_nomination(record));
</script>

{#if hand && record}
	<button
		class="present"
		class:icon
		data-present-on
		data-present-record={record}
		data-present-kind={kind}
		aria-label="Present on…"
		title={promise}
		on:click|stopPropagation|preventDefault={press}
	>
		{#if icon}
			<!-- one screen, one arrow going into it — the shell's own cast mark
			     (`Cast.svelte`'s act), so the two roads read as one act -->
			<svg viewBox="0 0 24 24" aria-hidden="true">
				<path d="M3 5h18v12H3zM8 21h8" />
				<path class="in" d="M9 9.5 12 12l-3 2.5" />
			</svg>
		{:else}
			<svg viewBox="0 0 24 24" aria-hidden="true">
				<path d="M3 5h18v12H3zM8 21h8" />
				<path class="in" d="M9 9.5 12 12l-3 2.5" />
			</svg>
			<span>Present on…</span>
		{/if}
	</button>
{/if}

<style>
	/* **The record's own act, quiet.** It stands on a surface that already has
	   its own controls (a lightbox's ✕, a note's column of icons), so it is a
	   bordered pill at a smaller size than the house's buttons — legible over a
	   picture, never a second primary. */
	.present {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
		margin: 0;
		padding: 0.35rem 0.6rem;
		border-radius: 999px;
		border: 1px solid var(--border, rgba(127, 127, 127, 0.45));
		background: var(--background-body, #fff);
		color: var(--text-main, #111);
		font: inherit;
		font-size: 0.82rem;
		cursor: pointer;
		white-space: nowrap;
	}

	.present svg {
		width: 1.05rem;
		height: 1.05rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.7;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	.present svg .in {
		stroke-width: 2;
	}

	.present:hover,
	.present:focus-visible {
		background: rgba(127, 127, 127, 0.14);
	}

	/* **A round glyph, the size of a door in a column of doors** (water.css
	   dresses every `<button>` with padding and a margin; both are off here for
	   the reason `Cast.svelte`'s act says). */
	.present.icon {
		width: var(--button-icon-size, 2.6rem);
		height: var(--button-icon-size, 2.6rem);
		padding: 0;
		margin: 0;
		justify-content: center;
		border-radius: 50%;
	}

	.present.icon svg {
		width: 55%;
		height: 55%;
	}
</style>
