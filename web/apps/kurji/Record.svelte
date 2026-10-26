<!--
	**One record at its own address** — `/app/kurji/k/{id}`, the page a search
	hit, a notice or a pasted `/x/{id}` link lands on (`@utils/resolve`'s
	`landing_of`, `landing` for a four-quint media id).

	It is deliberately thin, and it invents no second stage: `Details.svelte`
	is mounted once, by `Index.svelte`, over every route, and opens on
	`editing_id$` (`:89`) — so this route's whole job is to *name the record*
	on that store and let the room stand behind it. The walk (←/→) is the
	room's own list as soon as the room behind has one; a bare address walks
	one record, which is what it says.

	And the address follows the stage: closed (`editing_id$` cleared), the
	room is what is on screen, so the bar is written to the room's front
	(`at("")`, replace) rather than holding a record nobody is looking at. A
	reload of `/k/{id}` opens the record again, which is the whole point of a
	landing.
-->
<script>
	import { onDestroy } from "svelte";
	import { navigate } from "routing";
	import { at } from "./base";
	import Room from "./Room.svelte";
	import { editing_id$ } from "./store";

	/** The route's record (`k/{id}`). */
	export let id = undefined;

	/** The one writer of the stage is this route while it is up: the id in the
	 *  address is the id in the viewer. */
	$: editing_id$.set(id);

	// …and the way back out. Only while this route is still the one on
	// screen: an island's own destroy clears `editing_id$` too (`Index.svelte`),
	// and a crossing must never be turned into a move onto this room's front.
	let here = true;
	onDestroy(() => (here = false));
	let was = false;
	$: if (here && id && $editing_id$ === id) was = true;
	$: if (here && was && $editing_id$ !== id) {
		was = false;
		navigate(at(""), { replace: true });
	}
</script>

<Room />
