<script>
	import { onDestroy } from "svelte";
	import Takeover from "./Takeover.svelte";

	let modal;
	export let on_close;
	/** **A phone gets the screen** (the owner's standard; `@apps/tavla/lib/env.js`
	 *  works the same axis): a centred plate is a *desk's* pose, and a coarse
	 *  pointer — a thumb, whatever the width says — makes this surface the
	 *  screen, inset and unrounded. Opt-in, so every `Confirm` keeps its plate;
	 *  the picker that needs the screen asks for it (`Emojis.svelte`). */
	export let full = false;
	/** **…and a desk gets a plate hung off the left edge** — the same surface,
	 *  stood off the screen's own top/left/bottom instead of centred, and
	 *  stopped at the half line on a wide screen so the preview pane beside it
	 *  stays whole (`pages/Edit.svelte`'s own breakpoint: the pane is a width's
	 *  shape). A centred plate is a `Confirm`'s pose; this is the history
	 *  panel's. Opt-in, and the caller asks the *pointer* for it
	 *  (`is_touch$` in `pages/Edit.svelte`), so every `Confirm` keeps its centre,
	 *  a finger never passes it, and `full` still means the screen. */
	export let left = false;

	const handle_keydown = (e) => {
		if (e.key === "Escape") {
			on_close?.();
			return;
		}

		if (e.key === "Tab") {
			// trap focus
			const nodes = modal.querySelectorAll("*");
			const tabbable = Array.from(nodes).filter((n) => n.tabIndex >= 0);

			let index = tabbable.indexOf(document.activeElement);
			if (index === -1 && e.shiftKey) index = 0;

			index += tabbable.length + (e.shiftKey ? -1 : 1);
			index %= tabbable.length;

			tabbable[index].focus();
			e.preventDefault();
		}
	};

	const previously_focused =
		typeof document !== "undefined" && document.activeElement;

	if (previously_focused) {
		onDestroy(() => {
			previously_focused.focus();
		});
	}
</script>

<svelte:window on:keydown={handle_keydown} />

<!-- `aria-modal` means nothing else on screen is available, and the machine is
     on screen — so it leaves the top corner for a berth while this is up
     (docs/ui/chrome.md). The house default for now; a dialog owns no notch and
     knows no bare corner of its own — centred, or (the history panel) a plate
     — so nothing here knows better. This is also every `Confirm`, which wraps
     this. -->
<Takeover />

<div class="modal-background" on:click={() => on_close?.()} />

<div class="modal" class:full class:left role="dialog" aria-modal="true" bind:this={modal}>
	<slot />
</div>

<style>
	.modal-background {
		position: fixed;
		top: 0;
		left: 0;
		width: 100%;
		height: 100%;
		background: rgba(0, 0, 0, 0.3);
	}

	/* `fixed`, not `absolute`: a dialog is centred on the *screen*, and an
	   absolute one with no positioned ancestor hangs off the top of the
	   document instead — invisible above the fold on any page you had to
	   scroll to reach. This is every `Confirm` too. */
	.modal {
		position: fixed;
		left: 50%;
		top: 50%;
		width: calc(100vw - 4em);
		max-width: 32em;
		max-height: calc(100vh - 4em);
		overflow: auto;
		transform: translate(-50%, -50%);
		padding: 2em;
		border-radius: 2em;
		outline: 2px solid var(--border);
		background: var(--background-alt);
	}

	/* **A desk gets a left plate.** The same surface, hung off the left edge
	   rather than centred over it: it stands off the top, left and bottom, and
	   a wide screen stops it at the half line so the preview pane stays whole
	   (`Edit.svelte`'s own `min-width: 768px` — the pane is a width's shape).
	   **The class is the whole switch**, not a pointer query: the panel that
	   wants the plate asks the *pointer* for it in the component (`is_touch$`),
	   so a mouse plugged into a tablet re-poses with no media query to keep in
	   step — and a finger never passes `left` at all. `--background-body`, not
	   the dialog's `--background-alt`: the plate is the *ground* its rows
	   stand on (`History.svelte`'s `.row` wears the alt), and a ground cannot
	   be its own contents. */
	.modal.left {
		left: 0.5em;
		top: 0.5em;
		right: 0.5em;
		bottom: 0.5em;
		width: auto;
		height: auto;
		max-width: 32em;
		max-height: none;
		transform: none;
		background: var(--background-body);
	}
	@media (min-width: 768px) {
		.modal.left {
			right: 50%;
			max-width: none;
		}
	}

	/* …and **a phone gets the screen**: the same surface, with no plate edge at
	   all. `overflow: hidden`, because the guest owns its own scroll — a
	   picker's categories stay put under its field (`Emojis.svelte`'s
	   `.picker`/`.grid`). */
	@media (pointer: coarse) {
		.modal.full {
			inset: 0;
			width: auto;
			height: auto;
			max-width: none;
			max-height: none;
			overflow: hidden;
			transform: none;
			padding: 0;
			border-radius: 0;
			outline: none;
		}
	}
</style>
