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
	     the room is a takeover — it replaces the chat — so it takes the
	     ladder's room level (`--z-room`, `water.css`), above the log's furniture
	     and the drop veil and above a menu (a menu that outlived the picture it
	     was opened on must not be painted on the room), and under the phone's
	     whole-screen drawer and the family's dialog. The machine stays above all
	     of it: `#island` is `contain: layout paint`, and `#chrome` is a sibling
	     outside it. `docs/ui/chrome.md` §The ladder is the one place the levels
	     are said. -->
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
		z-index: var(--z-room);
	}
</style>
