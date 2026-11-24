<script>
	import { onDestroy, onMount } from "svelte";
	import Takeover from "./Takeover.svelte";

	/**
	 * **The family's dialog — and the one surface nothing may paint over.**
	 *
	 * Every picker (`Emojis`, both `MediaPicker`s), every `Confirm`, the
	 * history panel and every settings plate wraps this. It used to be two
	 * `div`s with no `z-index` at all, on the theory that a dialog is mounted
	 * "on top" by being mounted last — which is false the moment the caller
	 * sits in a stacking context of its own. Tavla's media picker is mounted
	 * by the composer, inside `main.tavla .chat-area`, which is
	 * `isolation: isolate`; a message's menu is mounted at the island's root
	 * at z 40. The picker could not be given any number that would beat that
	 * menu, because it was not in the menu's plane at all (the owner's
	 * screenshot, 2026-11-05: *the … from messages is showing in media
	 * picker*).
	 *
	 * **A modal dialog is in the browser's top layer**, and the top layer is
	 * above *every* stacking context — it is not a number, so nobody can
	 * outbid it. That is the whole fix, and it is structural: a menu, a
	 * tooltip, a sticky header, a hosted room or a `z-index: 9999` can no
	 * longer land on it, wherever the caller mounted it. docs/ui/chrome.md
	 * §The ladder says the same in prose.
	 *
	 * The trade, honestly: a `dialog` is modal for the whole document, so
	 * nothing else is clickable while it is up (it was `aria-modal` before —
	 * true by decree, now true in fact), and a caller that meant to draw a
	 * control *over* a dialog cannot (`pages/Edit.svelte`'s X used to be
	 * lifted over a full-screen picker by a number; a finger now closes the
	 * picker with the picker's own × — see that file's comment). Native
	 * Escape, `inert`, the focus trap and focus restore are the browser's
	 * now, which is why the hand-rolled `Tab` trap and the window-wide
	 * `Escape` listener are gone: a Confirm over a picker closes the Confirm,
	 * and only the Confirm.
	 */
	let modal;
	export let on_close;
	/** **The dialog's own name** (`aria-label`): a `role="dialog"` with no name is a
	 *  shape a screen reader announces as *dialog* and nothing more. A caller
	 *  that knows what the question is says it (`apps/rilti/Menu.svelte` names the
	 *  picker `Add “Bell Buoy” to…`); the plates and `Confirm`s that are already
	 *  self-evident leave it empty. */
	export let label = "";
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

	/** **The top layer**, entered as the dialog is created.
	 *
	 * The dialog is marked `open` in the markup, so it is a laid-out page
	 * element for the frame it is built in: a picker's field may take the
	 * caret and a grid may measure itself in its own `onMount` (both do), and
	 * the promotion a line later changes nothing they saw. `showModal()` is
	 * then called once, synchronously, before the browser paints the frame —
	 * so there is no flash of a non-modal dialog. A browser without
	 * `showModal()` keeps the plain `open` dialog and `--z-modal`, which is
	 * the best a number can do. */
	onMount(() => {
		if (!modal || !modal.isConnected || typeof modal.showModal !== "function")
			return;
		modal.removeAttribute("open");
		modal.showModal();
	});

	/** Escape is the browser's own now (`cancel`, which a *modal* dialog gets
	 * before anything under it — so the top-most dialog closes, not every
	 * listener on the page). `preventDefault` keeps the element open until
	 * the caller's own state takes it out: `on_close` is the one road out. */
	const cancel = (e) => {
		e.preventDefault();
		on_close?.();
	};

	/** **A click outside the plate is a dismissal; a click on its padding is
	 * not.** `::backdrop` is this element's pseudo-element, so a click on it
	 * is dispatched at the dialog itself (the browser's own answer, no
	 * listener on the page). The plate's own box is the dialog's, though, so
	 * the coordinates are the test: inside it, the click belongs to the
	 * surface. */
	const away = (e) => {
		if (e.target !== modal) return;
		const r = modal.getBoundingClientRect();
		if (e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom)
			on_close?.();
	};

	const previously_focused =
		typeof document !== "undefined" && document.activeElement;

	if (previously_focused) {
		onDestroy(() => {
			previously_focused.focus();
		});
	}
</script>

<!-- `aria-modal` means nothing else on screen is available, and the machine is
     on screen — so it leaves the top corner for a berth while this is up
     (docs/ui/chrome.md). The house default for now; a dialog owns no notch and
     knows no bare corner of its own — centred, or (the history panel) a plate
     — so nothing here knows better. This is also every `Confirm`, which wraps
     this. -->
<Takeover />

<!-- `open` is in the markup on purpose — see the `onMount` above. `.modal` is
     the plate itself (one box, one element: every caller's styles inside the
     slot stand on it), and its level is the top layer's, not the ladder's.

     **No `role="dialog"`**: a `<dialog>` already has that role, and a second
     spelling is an a11y warning (`a11y-no-redundant-roles`) rather than a name. -->
<!-- svelte-ignore a11y-click-events-have-key-events a11y-no-noninteractive-element-interactions -->
<dialog
	class="modal"
	class:full
	class:left
	open
	aria-modal="true"
	aria-label={label || undefined}
	bind:this={modal}
	on:cancel={cancel}
	on:click={away}
>
	<slot />
</dialog>

<style>
	/* The dimming, and the click-outside surface: the browser renders a modal
	   dialog's `::backdrop` in the top layer, under the dialog and over
	   everything else — so it is the `.modal-background` div this used to be,
	   with no element to keep in step and no level to be outranked by. */
	.modal::backdrop {
		background: rgba(0, 0, 0, 0.3);
	}

	/* `fixed`, not `absolute`: a dialog is centred on the *screen*, and an
	   absolute one with no positioned ancestor hangs off the top of the
	   document instead — invisible above the fold on any page you had to
	   scroll to reach. This is every `Confirm` too.

	   **The UA's dialog box is reset here, one property at a time** — a
	   `dialog:modal` arrives with `inset: 0` (which would stretch a centred
	   plate with no height to the bottom of the screen), `margin: auto`
	   (which would re-centre this box against the left half it is already
	   transform-centred in), a `solid` border and `CanvasText` ink. Three of
	   those are the wrong answer for a house plate, so the plate says what it
	   means instead of what the browser guessed. */
	.modal {
		position: fixed;
		/* **A dialog takes its own touch.** `pointer-events` is inherited, and a
		   dialog in the top layer is painting over a page that may have stood
		   itself down — `main.tavla.list-front` is `visibility: hidden;
		   pointer-events: none` on the chat (`index.scss`). The top layer escapes
		   the *visibility* (the picker stays on screen over the list) but it does
		   not escape an inherited property, so a picker left over a stood-down
		   chat painted with every tap inside it going nowhere, over a document
		   `:modal` had already made inert: a screen that answered nothing at all
		   (the owner's report, 2026-11-10). The dialog is the surface on top, so
		   it is the surface that takes the touch; nothing under it can be reached
		   either way. */
		pointer-events: auto;
		left: 50%;
		top: 50%;
		right: auto;
		bottom: auto;
		margin: 0;
		border: none;
		color: inherit;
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
