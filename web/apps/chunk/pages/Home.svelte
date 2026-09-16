<script>
	import { navigate } from "routing";
	import Loading from "../comps/Loading.svelte";
	import { bodyToHtml } from "@utils/formatting";
	import { diagrams } from "@utils/diagrams";
	import { fetchE } from "@utils/network";

	let preview = fetchE("/api/chunks/")
		.then((v) => v.json())
		.then((v) => bodyToHtml(v.body ?? v.value));
</script>

{#await preview}
	<div style="text-align: center;">
		<Loading size="64px" />
	</div>
{:then preview}
	<div class="page" use:diagrams>
		{@html preview}
	</div>
{/await}
