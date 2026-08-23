<script>
	/**
	 * Vreji's root — the caretaker's room, one screen of three bands
	 * (docs/ui/vreji.md): **Safe** (the verdict and its history), **Watched**
	 * (the watchman), **Alive** (the story and the canvas). No router, no
	 * pages: the chips and the window are the whole control surface, and they
	 * live in the URL. The bands read `$view$`/`$refresh$` from the store and
	 * refetch themselves; this root is the gate and the order.
	 *
	 * **The destroy contract.** Nothing to release: vreji holds no socket,
	 * every fetch belongs to a component under this one, and the store's
	 * heartbeat is a module-level interval that costs nothing once the island
	 * is gone (its listeners have no subscribers left to wake).
	 */
	// The island's own furniture. Imported here — not by a door's html — so
	// it rides the island's lazy bundle through the only door there is.
	import "./island.scss";
	import Gate from "@comps/Gate.svelte";
	import Notifications from "@comps/Notifications.svelte";
	import { user_assert_super } from "@stores/user";
	import Safe from "./Safe.svelte";
	import Watched from "./Watched.svelte";
	import Alive from "./Alive.svelte";
</script>

<Notifications />
<div class="room">
	<Gate assert={user_assert_super} what="This room is the caretaker's.">
		<Safe />
		<Watched />
		<Alive />
	</Gate>
</div>
