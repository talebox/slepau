<script>
	/**
	 * **The media picker's surface** — the component `Edit.svelte` mounts.
	 * The listing itself is `MediaList.svelte`; this file is only the pose it
	 * stands in, because a surface has two of them and the house names both:
	 *
	 * - **A coarse pointer gets the screen** (`lib/env.js::phone`'s rule, and
	 *   `is_touch$`'s own words — *a finger, never a width*): the picker
	 *   occupies the viewport, full bleed, **with no backdrop**, exactly as
	 *   tavla's drawer takes the list on a phone (`Sidebar.svelte`'s
	 *   `.list-front`). So `Takeover.svelte` is mounted with it — the machine
	 *   berths on the one edge this surface leaves bare (the bottom's *start*:
	 *   the action row sits at its end, where the thumb already is) — and the
	 *   sheet fills the screen.
	 * - **A desk gets a plate over a scrim**: `Modal.svelte`, which is the
	 *   house's whole overlay machinery — Escape, the focus trap, the
	 *   previously-focused control restored on close — and it brings its own
	 *   takeover for the berth.
	 *
	 * Why the phone does not simply use `Modal` too: `Modal`'s plate is
	 * `transform: translate(-50%, -50%)`, and a transform is a containing
	 * block for `position: fixed` descendants — a full-screen child could not
	 * escape the plate. `Search.svelte` is the house's precedent for the same
	 * shape (a takeover, its own fixed surface, no dialog), and the editor's
	 * own Escape contract already drops this layer (`Edit.svelte::all_off`).
	 */
	import Modal from "@comps/Modal.svelte";
	import Takeover from "@comps/Takeover.svelte";
	import { is_touch$ } from "../store";
	import MediaList from "./MediaList.svelte";

	/** The chosen records — the editor's insert road */
	export let on_insert;
	/** Files for the one upload door, which the editor owns */
	export let on_upload;
	export let on_close;
</script>

{#if $is_touch$}
	<Takeover edge="bottom" align="start" />
	<div class="screen" role="dialog" aria-modal="true" aria-label="Insert media">
		<MediaList {on_insert} {on_upload} {on_close} phone />
	</div>
{:else}
	<Modal {on_close}>
		<MediaList {on_insert} {on_upload} {on_close} />
	</Modal>
{/if}

<style>
	/* The surface *is* the screen: nothing of the note is on show behind it,
	   so there is no scrim to dim and no plate edge to draw — the top and the
	   bottom pay the safe areas the way the phone's own chrome does. */
	.screen {
		position: fixed;
		inset: 0;
		z-index: 5;
		display: flex;
		flex-direction: column;
		padding: calc(env(safe-area-inset-top, 0px) + 0.5rem) 0.5rem
			calc(env(safe-area-inset-bottom, 0px) + 0.5rem);
		background: var(--background-body);
	}
</style>
