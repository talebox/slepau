<script>
	/**
	 * The guest-door still (docs/ui/federation.md, "the guest door").
	 *
	 * The one map, standing still: the example family — home, the shed, the
	 * cousin's — drawn by the same renderer every ceremony uses, with made-up
	 * input, so the pitch cannot drift from the truth. The trust sentence
	 * under it is the best argument this project has, and this is the first
	 * place a guest can see it.
	 *
	 * Asks who you are never, fetches nothing, moves nothing: the guest door
	 * stays a website. `FedMap` pulls only `@utils/fed_map` (pure geometry) —
	 * no router, no store, no socket rides in with it.
	 */
	import FedMap from "@comps/FedMap.svelte";
	import { EXAMPLE } from "@utils/fed_map";
</script>

<h2>Safe across houses 🏠</h2>
<FedMap
	doc={EXAMPLE}
	max="20rem"
	title="Three boxes, in three households: home, the shed, the cousin's."
>
	Home, the shed, the cousin's — one family.
</FedMap>
<p>
	Your photos live on <b>your boxes</b>.<br />
	Your cousin's box can hold a copy <b>it cannot read</b> —<br />
	the hollow circle, keeping everything and opening none of it.
</p>
