<script>
	/**
	 * **The chat's one stage** (`lib/gallery.js`): kurji's own deep screen over
	 * the chat, drawn while something is open and *loaded* only on the first ask
	 * — a chat that never taps a picture never loads kurji's viewer at all.
	 *
	 * It is mounted once, by `App.svelte`, and not inside the message that was
	 * tapped: a picture can be opened from three places now (the band, her own
	 * words, a call's ledger — `lib/gallery.js`), and a stage per place would be
	 * three drawers of one lightbox.
	 */
	import { close_stage, load_stage, stage$, stage_component$, walk_stage } from "./lib/gallery.js"

	/** Kurji's lightbox, until the first tap wants it. The component's own store
	 *  (`lib/gallery.js`) is also what `lib/open_pictures.js` and the band's
	 *  audio/card doors await, so the stage is mounted before a view transition
	 *  takes its incoming snapshot (`@utils/expand`). */
	$: if ($stage$ && !$stage_component$) {
		load_stage().then((S) => {
			// No stage to open: the tap leaves the chat as it was rather than
			// pretending something happened (and nothing is left open).
			if (!S) close_stage()
		})
	}
</script>

{#if $stage$ && $stage_component$}
	<!-- **Over the chat's own furniture** (the owner's eye, 2026-09-28: the day
	     sticky hung at the top of the room for as long as its five seconds ran):
	     the room is a takeover — it replaces the chat — but the log's furniture is
	     layered above the conversation (`.day-sticky` and a message's `⋯` both
	     stand at 3), so the room's own `z-index: 2` loses to them. This wrapper is
	     the room's layer in the host's ladder: above everything the chat paints
	     (3 the log's furniture, 5 the drop veil, 10 a menu) and under the phone's
	     drawer (100), which is the app's and not the chat's. The machine stays
	     above all of it: `#island` is `contain: layout paint`, and `#chrome` is a
	     sibling outside it. -->
	<div class="viewer">
		<svelte:component
			this={$stage_component$}
			list={$stage$.list}
			id={$stage$.id}
			on_walk={walk_stage}
			on_close={close_stage}
		/>
	</div>
{/if}

<style>
	/* The hosted room's own layer: nothing the chat paints comes through a
	   takeover (see the comment above). */
	.viewer {
		position: relative;
		z-index: 20;
	}
</style>
