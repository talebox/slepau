<script>
	import { Router, Route } from "routing";
	import Emojis from '@comps/Emojis.svelte';
	import Notifications from "@comps/Notifications.svelte";
	import { notifications } from "@stores/notifications";

	/**
	 * A pick is the page's one act: the emoji goes to the clipboard and the
	 * page says so. It used to be a no-op — the picker fell back to its
	 * default `() => {}` handler and nothing said why
	 * (docs/ui/plan.md §Owed, E2).
	 */
	function copy(emoji) {
		const write = navigator.clipboard?.writeText(emoji);
		if (!write) {
			notifications.addError("Couldn't copy — the clipboard is closed here.");
			return;
		}
		write.then(
			() => notifications.add(`Copied ${emoji}`),
			() => notifications.addError("Couldn't copy — the clipboard is closed here."),
		);
	}
</script>

<Notifications />
<Router basepath="emojis">
	<Route component={Emojis} max={500} on_emoji_selected={copy}/>
</Router>
