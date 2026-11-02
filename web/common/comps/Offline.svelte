<script>
	/**
	 * **The box isn't there** — the one line every page owes a read that met
	 * the core's offline `503` (`@utils/network`'s `is_offline`), not a
	 * service's refusal.
	 *
	 * It exists because a page that shows *nothing* offline reads as a page
	 * still loading, and a page that shows the wire's own sentence reads as a
	 * bug: the facts — there is no box, and this device is holding N writes —
	 * are one sentence, and they are the same sentence everywhere
	 * (`@utils/offline`). The count is the journal's own (`pending$`); a
	 * browser has no core to answer the 503 and so never mounts this.
	 *
	 * Layout-neutral, like `Loading`: the page places it where its own
	 * first words would have stood.
	 */
	import { pending$ } from "../stores/bridge";
	import { saved_here } from "../utils/offline";
</script>

<p class="offline" role="status">{saved_here($pending$?.count)}</p>

<style>
	.offline {
		margin: 0;
		max-width: 36em;
		opacity: 0.85;
	}
</style>
