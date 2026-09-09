<!--
	The delete ask, with a conscience (docs/anchor.md, wave 2b). Before
	anything goes, it says who still uses it — names capped by `refs.js`,
	so the dialog is the same size whether one note points here or a
	thousand do. Esc keeps (Modal's close), and focus lands on the keep
	button: the destructive action is never the default.
-->
<script>
	import { onMount } from "svelte";
	import Modal from "@comps/Modal.svelte";
	import { delete_ask, claims_line } from "./refs";

	export let count;
	/** `{claimed, titles, more}` — see `refs.js`; absent = nothing claimed. */
	export let claims = undefined;
	export let on_delete;
	export let on_keep;

	$: line = claims ? claims_line({ count, ...claims }) : "";

	let keep;
	onMount(() => keep?.focus());
</script>

<Modal on_close={on_keep}>
	<div class="ask">
		<p class="question">{delete_ask(count)}</p>
		{#if line}
			<p class="conscience">{line}</p>
		{/if}
		<div class="actions">
			<button class="bad" on:click={on_delete}>Delete</button>
			<button bind:this={keep} on:click={on_keep}>
				{count === 1 ? "Keep it" : "Keep them"}
			</button>
		</div>
	</div>
</Modal>

<style>
	.ask {
		display: flex;
		flex-flow: column;
		gap: 0.6em;
	}
	.question {
		font-size: 1.1em;
		font-weight: bold;
		margin: 0;
	}
	.conscience {
		margin: 0;
	}
	.actions {
		display: flex;
		gap: 12px;
		justify-content: flex-end;
		margin-top: 0.8em;
	}
</style>
