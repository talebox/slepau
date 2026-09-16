<script>
	import "./Chunk.css";
	import { bodyToHtml } from "@utils/formatting";
	import { db } from "../store";

	export let id = undefined;
	export let chunk = undefined;

	$: chunk$ = id
		? db.subscribeTo(`chunks/${id}`, { request_on: "undefined" })
		: undefined;
	$: chunk = $chunk$;
	
	// $: console.log(chunk)
</script>

<!-- The editor's view carries the whole `body` and no `value` at all: a
     field client renders what the view has (`docs/notes.md`). -->
{#if chunk?.body}
	{@html bodyToHtml(chunk.body)}
	<slot {chunk} />
{/if}
