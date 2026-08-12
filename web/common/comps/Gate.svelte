<script>
	/**
	 * The gate an island has to be, because in the shell there is no door.
	 *
	 * Behind its own door an app asks who you are in `index.js`, against the
	 * loading screen in its html, and mounts its root only once the answer is
	 * yes. The shell has neither: the registry mounts the root directly, so an
	 * app not everyone may open has to say so itself.
	 *
	 * Through that door this costs nothing — `user_promise` is one shared,
	 * already-settled promise by the time the root is built, so the slot is
	 * what renders and the loading screen stays the thing you saw.
	 */
	import { login_href } from "@utils/utils";

	/** Any of `@stores/user`'s asserts: resolves to a greeting, rejects to why not */
	export let assert;

	const asked = assert();
</script>

{#await asked}
	<p class="gate">Figuring out who you are…</p>
{:then}
	<slot />
{:catch why}
	<div class="gate fc facs">
		<p>{why}</p>
		<a href={login_href()}>Sign in as someone else</a>
	</div>
{/await}

<style>
	.gate {
		gap: 0.8em;
		padding: 2em 1em;
		text-align: center;
		align-items: center;
		color: var(--text-muted);
	}
</style>
