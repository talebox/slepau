<script>
	/**
	 * Tavla's root — the island the shell mounts at /app/tavla.
	 *
	 * **The gate.** Members only, like chunk and media (docs/ui/auth.md): a
	 * guest has no conversations to load and the first turn would 403; the
	 * gate says "sign in" instead of showing a chat that refuses to chat.
	 *
	 * **The destroy contract.** Nothing to release: the store holds no
	 * socket (turns are per-request SSE), and its module-level conversation
	 * state is localStorage-backed on purpose — coming back to tavla should
	 * land you in the chat you left.
	 */
	import Gate from "@comps/Gate.svelte";
	import { user_assert_logged_in } from "@stores/user";
	import App from "./App.svelte";

	// index.scss scopes itself under `main.tavla`; importing it here bundles
	// it with the island, so the shell gets the styles without a <link>.
	import "./index.scss";
</script>

<Gate assert={user_assert_logged_in}>
	<App />
</Gate>
