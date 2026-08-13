<script>
	/**
	 * The guest door's federation still (docs/ui/federation.md, D).
	 *
	 * *"Your photos live on your boxes. Your cousin's box can hold a copy it
	 * cannot read."* That is the best argument this project has, and until this
	 * it was said nowhere a guest could see it.
	 *
	 * A **still**: the same map every screen in auth's panel draws, with the
	 * fictional family in it and nothing moving. The page did not move — the
	 * component travelled, which is the whole reason it lives in `web/common`.
	 */
	import FedMap from "@comps/FedMap.svelte";
	import { EXAMPLE } from "@utils/fed_map";
</script>

<h2>Yours, and still safe 🏘</h2>
<p>
	Your photos live on <b>your</b> boxes.<br />
	Your cousin's box can hold a copy it <b>cannot read</b>.
</p>
<div class="map">
	<FedMap
		doc={EXAMPLE}
		max="20rem"
		title="Three boxes in three households, holding one family's things."
	>
		A hollow circle keeps everything and opens none of it.
	</FedMap>
</div>
<p>One house burning is not one family losing its pictures.</p>

<style>
	.map {
		margin: 1.5em auto;
	}
</style>
