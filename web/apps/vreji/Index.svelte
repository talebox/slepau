<script>
	/**
	 * vreji's root — the caretaker's room (docs/ui/vreji.md).
	 *
	 * One screen, three answers: *is our data safe*, *did anything happen that
	 * shouldn't have*, *is the house alive*. They are the head's three lines,
	 * not three sections — the plan's band names are its vocabulary, never
	 * furniture, because nobody meets a band.
	 *
	 * No router, no pages: the chips and the window are the whole control
	 * surface and they live in the URL. The store runs one gather per view
	 * change and each panel renders its slice.
	 *
	 * **The destroy contract.** Nothing outlives the room: it holds no socket,
	 * every fetch belongs to the store's gather, and the loop the heartbeat
	 * drives is released by `Room`'s `onDestroy` (`store.js`'s `stop()`, the
	 * rule in `loop.js`) — so the heartbeat goes on ticking with no subscriber
	 * left to wake, and an unmounted vreji asks the log nothing at all. Before
	 * that release existed this line was false, and measurably so: one visit
	 * kept asking nine questions every 30 s for the page's whole life
	 * (docs/ui/audit_apps.md, V1).
	 */
	// The island's own furniture. Imported here — not by a door's html — so
	// it rides the island's lazy bundle through the only door there is.
	import "./island.scss";
	import Gate from "@comps/Gate.svelte";
	import Notifications from "@comps/Notifications.svelte";
	import { user_assert_super } from "@stores/user";
	import Room from "./Room.svelte";
</script>

<Notifications />
<div class="room">
	<Gate assert={user_assert_super} what="This room is the caretaker's.">
		<Room />
	</Gate>
</div>
