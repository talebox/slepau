<script>
	/**
	 * **A refusal, said once, where the act was** — as a mark, never as words
	 * standing in the flow (`docs/ui/plan.md` §The chat's own silence): a red
	 * `!` whose sentence is its `title`/`aria-label`, and **a tap brings the
	 * words themselves** — a refusal's reason is the one transient sentence
	 * this app keeps, and it is never narration.
	 *
	 * It stands in the surface the act was asked from (the message's opened
	 * menu, the selection bar's own row), so what a person reads is tied to
	 * the act that failed.
	 */
	export let said

	/** The words, brought on the first tap and put away on the next. */
	let open = false
</script>

<span class="refusal">
	<button
		class="refusal-mark"
		title={said}
		aria-label={said}
		aria-expanded={open}
		on:click={() => (open = !open)}
	>!</button>
	{#if open}
		<span class="refusal-words" role="status">{said}</span>
	{/if}
</span>

<style>
	.refusal {
		display: flex;
		align-items: baseline;
		gap: 0.35rem;
		padding: 0.2rem 0.4rem 0.3rem;
	}

	.refusal-mark {
		flex: 0 0 auto;
		margin: 0;
		padding: 0 0.15rem;
		border: none;
		background: none;
		color: #e0605c;
		font-size: 0.85rem;
		font-weight: 700;
		line-height: 1;
		cursor: pointer;
	}

	.refusal-words {
		font-size: 0.78rem;
		line-height: 1.35;
		color: #e0605c;
	}
</style>
