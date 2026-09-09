<!--
	A run of text that may be anyone's length — a caption the librarian
	wrote, a word someone told, a page's read text — held to `lines` when it
	runs long, with "more" to see the rest. Short text stays plain, and
	whatever follows it (a byline, a button) flows on the same line; past
	the fold it moves under, where the clamp can't cut it off.
-->
<script>
	export let text = ""
	/** Lines to show before the fold */
	export let lines = 3
	/** Past this many characters the fold applies at all */
	export let long_at = 140
	/** A short thing to say after the text — "— you" */
	export let tail = ""
	let open = false
	$: long = String(text ?? "").length > long_at
</script>

{#if long}
	<p class="text" class:clamp={!open} style="--lines: {lines}">{text}</p>
	<p class="after">
		{#if tail}<small>{tail}</small>{/if}
		<slot />
		<button class="fold" on:click={() => (open = !open)}>{open ? "less" : "more"}</button>
	</p>
{:else}
	<p class="text">
		{text}{#if tail}<small>{tail}</small>{/if}
		<slot />
	</p>
{/if}

<style>
	p {
		margin: 0;
		overflow-wrap: anywhere;
	}
	.clamp {
		display: -webkit-box;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: var(--lines);
		overflow: hidden;
	}
	.after {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0 0.5em;
	}
	small {
		margin-left: 0.4em;
		color: var(--text-muted);
		white-space: nowrap;
	}
	.after small {
		margin-left: 0;
	}
	.fold {
		margin: 0;
		padding: 0;
		font-size: inherit;
		background: none;
		border: none;
		color: var(--links);
		cursor: pointer;
	}
	.fold:hover {
		text-decoration: underline;
	}
</style>
