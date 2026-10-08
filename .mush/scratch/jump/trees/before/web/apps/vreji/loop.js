/**
 * The room's loop, as a value: what a tick may reach, and the release that
 * makes `Index.svelte`'s destroy contract true.
 *
 * `start()` subscribed `view$` and `refresh$` and nothing ever unsubscribed.
 * The module outlives the island, so one visit to vreji kept asking the log
 * nine questions every 30 s for the rest of the page's life — while
 * `Index.svelte:14-17` promised the room "costs nothing once the island is
 * gone" (docs/ui/plan.md §Owed, V1).
 *
 * Two facts, both here rather than in a component, because this lane can hold
 * a pure rule and cannot mount one (`docs/app_testing.md` lane 3 is still a
 * plan): a tick only reaches the log while the room is *held* — the island on
 * screen — and only while the tab is *visible*, since a background room has
 * nobody looking at the paint. `stop()` drops the subscriptions themselves: a
 * released room isn't merely ignored, it has nothing left for the heartbeat
 * to wake.
 */
export function create_loop({ is_visible = () => true } = {}) {
	let held = false;
	const release = [];
	return {
		/** True while the room on screen owns the loop. */
		get held() {
			return held;
		},
		/** Subscriptions still live — what the release is measured on. */
		get watching() {
			return release.length;
		},
		/** Whether a heartbeat tick should reach the log now. */
		tickable() {
			return held && is_visible();
		},
		/**
		 * Take the loop: `attach(keep)` runs once and hands every subscription
		 * to `keep`, so the release can find them again. False when the loop is
		 * already held — one room is on screen at a time, and a second hold
		 * would double every ask.
		 */
		hold(attach) {
			if (held) return false;
			held = true;
			attach((off) => release.push(off));
			return true;
		},
		/** Let the room go: every subscription dropped, ready to hold again. */
		stop() {
			held = false;
			release.splice(0).forEach((off) => off());
		},
	};
}
