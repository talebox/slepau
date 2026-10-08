<script>
	/**
	 * The upload card — what `common/stores/media.ts`'s `post_many` puts in
	 * the stack while a drop crosses: the same one bar, two lanes
	 * (`@comps/Lanes.svelte`, `docs/ingest_status.md` §4b), fed from the
	 * upload's **own** progress, client-side — no box round trip, no
	 * endpoint. The row is `common/utils/uploads.js`'s `upload_row`: files
	 * landed over the batch's whole count, bytes landed (the files that
	 * crossed plus what the pool has on the wire) over the batch's own total.
	 *
	 * It owns no state, exactly like the ingest card: the notification stack
	 * holds it by the batch's own id and updates it in place, and the card
	 * finds its entry by that id rather than taking the row as a prop. A
	 * finished batch replaces the card with the plain sentence the toast
	 * always said (`media.ts`'s `uploaded_line`, 10 s), so this card only
	 * ever draws a wait; a partial failure is the sentence's `failed` count,
	 * never a lane pretending those bytes landed.
	 */
	import { notifications } from "@stores/notifications";
	import { bytes_to_pretty } from "@utils/utils";
	import { upload_bar } from "@utils/uploads";
	import Lanes from "./Lanes.svelte";

	/** The batch's own id (`media.ts`'s `drop_id`) — the card's key in the
	 * stack, and how it finds the row it draws. */
	export let id;

	$: row = $notifications[id]?.value;
	$: bar = upload_bar(row, bytes_to_pretty);
</script>

{#if row}
	<div class="upload">
		<b class="name">Uploading</b>
		<Lanes files={bar.files} bytes={bar.bytes} />
	</div>
{/if}

<style>
	.upload {
		/* wider than the stack's 10rem toast strip: the two ends need their
		   room, or the bar between them is a sliver */
		width: 20rem;
	}

	.name {
		display: block;
		margin: 0 0 0.3em;
		font-weight: 600;
	}
</style>
