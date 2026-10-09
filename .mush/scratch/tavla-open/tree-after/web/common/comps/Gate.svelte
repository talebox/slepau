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
	 *
	 * **Two refusals, not one** (docs/ui/auth.md, "The gate learns two
	 * sentences"). A guest is missing a session; a member is missing a role.
	 * They are different facts, they have different fixes, and one ASCII shrug
	 * for both taught nobody either of them:
	 *
	 *   guest   → *"This is for members."* and **Sign in** as the act, through
	 *             `login_href()` so they land back where they knocked.
	 *   member  → what this room is (`what`), a signpost to what *is* theirs,
	 *             and the "someone else" escape demoted to a quiet line. It is
	 *             real — a family shares devices — but it is nobody's main path.
	 *
	 * No silent redirects either way: a member following a stray admin link
	 * should understand where they arrived, not be teleported to their profile
	 * and left to wonder.
	 */
	import { login_href } from "@utils/utils";
	import { app_href } from "@stores/registry";
	import { user_promise } from "@stores/user";

	/** Any of `@stores/user`'s asserts: resolves to a greeting, rejects to why not */
	export let assert;
	/**
	 * What this room is, said to a member who may not open it. One sentence,
	 * in the island's own words — the refusal names the room it refused.
	 */
	export let what = "This one isn't yours.";

	// Who you are and whether the assert passes, asked in one place: a page
	// that answered half of this would be a page that offers a guest the
	// "sign in as someone else" line and calls it a door.
	const asked = user_promise.then(
		(u) =>
			assert().catch((why) =>
				Promise.reject({ guest: !u.logged_in, who: u.claims?.user, why }),
			),
		// Nobody answered `/auth/user` at all. As far as this door is
		// concerned that is a guest, and signing in is still what to try.
		(why) => Promise.reject({ guest: true, why }),
	);
</script>

{#await asked}
	<p class="gate">Figuring out who you are…</p>
{:then}
	<slot />
{:catch refusal}
	<div class="gate fc facs">
		{#if refusal.guest}
			<p>This is for members.</p>
			<a href={login_href()}><button>Sign in</button></a>
		{:else}
			<p>{what}</p>
			<a href={app_href("auth", "/app/account")}>Your account →</a>
			<p class="quiet">
				You're <code>{refusal.who}</code> here.
				<a href={login_href()}>Sign in as someone else</a>
			</p>
		{/if}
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
	.gate p {
		margin: 0;
	}
	.quiet {
		font-size: 0.85em;
		opacity: 0.7;
	}
</style>
