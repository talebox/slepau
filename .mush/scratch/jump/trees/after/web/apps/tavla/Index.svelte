<script>
	/**
	 * Tavla's root — the island the shell mounts at /app/tavla.
	 *
	 * **The gate.** Members only, like chunk and kurji (docs/ui/auth.md): a
	 * guest has no conversations to load and the first turn would 403; the
	 * gate says "sign in" instead of showing a chat that refuses to chat.
	 *
	 * **The destroy contract.** Nothing to release: the store's views are
	 * `SocketDB` subscriptions held by the components that render them, so
	 * unmounting lets `/tavla/stream` go on its own (`@stores/socket`). A
	 * turn in flight is the box's, not this page's — it keeps answering,
	 * and coming back attaches to it. The chat you left is remembered in
	 * the cache, so you land in it again.
	 */
	import Gate from "@comps/Gate.svelte";
	import Notifications from "@comps/Notifications.svelte";
	import { user_assert_logged_in } from "@stores/user";
	import App from "./App.svelte";

	// index.scss scopes itself under `main.tavla`; importing it here bundles
	// it with the island, so the shell gets the styles without a <link>.
	import "./index.scss";
</script>

<!-- Notifications stay outside the gate, the way kurji's root mounts them: a
     refusal is still a page that may have something to say — and now the
     composer's uploads cross through the shared batch door (`store/tray.js`),
     whose card (`comps/Upload.svelte`) lands here. Before this the stack had
     nowhere to go in tavla and a drop was silent. -->
<Notifications />
<Gate assert={user_assert_logged_in}>
	<App />
</Gate>
