<script>
	/**
	 * A refusal, as the room says it everywhere: the status (or the road's own
	 * name), the endpoint's code, the endpoint's own words, and — when the
	 * code is one the room knows — the one sentence saying what it means
	 * (`speech.js::refusal_note`). It draws only; whoever fetched owns the
	 * `error` object and hands it down. `label` names the road when there is no
	 * status to show (`"audition"`, `"mic"`); a status of 0 is the stream's.
	 */
	import { refusal_note } from "./speech.js";

	export let error;
	export let label = "";
</script>

<div class="refusal" data-play="refusal">
	<p>
		<b>{label || (error.status === 0 ? "stream" : error.status)}</b>
		{#if error.code}<code>{error.code}</code>{/if}
		{error.message}
	</p>
	{#if refusal_note(error.code)}
		<p class="quiet">{refusal_note(error.code)}</p>
	{/if}
</div>

<style>
	.refusal {
		border-left: 3px solid var(--tone-bad, #b00);
		padding: 0.35em 0.6em;
		background: color-mix(in srgb, var(--tone-bad, #b00) 8%, transparent);
	}
	.refusal p {
		margin: 0.15em 0;
	}
	.refusal code {
		margin-right: 0.4em;
	}
	.quiet {
		opacity: 0.7;
	}
</style>
