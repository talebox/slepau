<script>
	/**
	 * Who you are, and the two things you do about it — once, for the whole
	 * system (docs/ui/plan.md: "the drawer/user-card pattern lands once in the
	 * chrome instead of a third copy").
	 *
	 * Chunk and media each grew a `User.svelte` and a drawer block around it,
	 * with their own photo, their own Settings and their own Logout. Those are
	 * system concerns wearing an app's clothes: the answer to "who am I" cannot
	 * differ per island, and the door to sign out must not be somewhere
	 * different in each one.
	 *
	 * Two mounts, one component:
	 *
	 *   variant="chrome"  the masthead button + its popover — the shell
	 *   variant="panel"   an inline card — an app's own door, which has no
	 *                     chrome to put this in
	 *
	 * The second is why this is shared rather than shell-only: a standalone door
	 * still has to let you out (plan: "an island reachable only through the
	 * shell is an island the shell can sink").
	 *
	 * What's *yours in this island* — chunk's counts, media's quota — arrives
	 * through `identity$`, because an island is a separate Svelte root and
	 * cannot slot into this one. See `@stores/chrome`.
	 */
	import { user_promise } from "@stores/user";
	import { identity$ } from "@stores/chrome";
	import { logout, login } from "@utils/utils";
	import { app_href } from "@stores/registry";
	import UserImg from "@comps/UserImg.svelte";

	// Settings is one page for the whole system — your auth-owned account. It
	// doesn't depend on which island you're in, so it lives here rather than
	// being published per-island through `identity$`.
	//
	// An ordinary <a>, not a button + navigate(): the shell's click delegation
	// (shell.js) is what swaps islands on a cross-island link — it calls
	// navigate() *and* show(). Calling navigate() alone, as this used to, leaves
	// the current island mounted; its router has no route for the auth path and
	// renders nothing — the empty-page bug. A plain <a> is picked up by the
	// delegation in the shell, and becomes a real page load on a standalone
	// door, which is the only way across apps there.
	const settings_href = app_href("auth", "/app/account");

	/** "chrome" | "panel" */
	export let variant = "chrome";

	let claims = {};
	let logged_in = false;
	// `pending` so the slot doesn't flash "Sign in" before whoami resolves — a
	// logged-in visit bounced here from the guest door should never see the
	// logged-out chrome, even for a frame.
	let pending = true;
	user_promise
		.then((v) => {
			claims = v.claims;
			logged_in = v.logged_in;
		})
		.catch(() => {})
		.finally(() => (pending = false));

	let open = false;
	$: card_open = variant === "panel" || open;
</script>

{#if variant === "chrome"}
	{#if pending}
		<span class="pending">…</span>
	{:else if logged_in}
		<button
			class="who"
			on:click={() => (open = !open)}
			aria-expanded={open}
			title="You"
		>
			<UserImg size={28} />
			<span class="who-name">{claims.user}</span>
		</button>
	{:else}
		<button class="who" on:click={login} title="Sign in">Sign in</button>
	{/if}
{/if}

{#if card_open}
	{#if variant === "chrome"}
		<!-- Click-away, not a modal: this is a popover over the island, and
		     dismissing it must not be a decision. -->
		<div
			class="away"
			on:click={() => (open = false)}
			on:keydown={(e) => e.key === "Escape" && (open = false)}
			role="presentation"
		/>
	{/if}
	<div class="card fc" class:pop={variant === "chrome"}>
		{#if logged_in}
			<div class="head">
				<UserImg />
				<div class="fc facs">
					<code class="name">{claims.user}</code>
					{#if claims.admin}<span class="tag">admin</span>{/if}
				</div>
			</div>

			{#if $identity$?.lines?.length}
				<!-- The island's own facts about you. Absent is normal: the home
				     island has nothing to add, and an empty table is worse than
				     no table. -->
				<table class="lines">
					{#each $identity$.lines as [label, value]}
						<tr><td>{label}</td><td>{value ?? "—"}</td></tr>
					{/each}
				</table>
			{/if}

			<div class="fc acts">
				<a
					class="act"
					href={settings_href}
					on:click={() => (open = false)}
				>
					Settings
				</a>
				<button class="act" on:click={logout}>Sign out</button>
			</div>
		{:else}
			<button class="act" on:click={login}>Sign in</button>
		{/if}
	</div>
{/if}

<style>
	.pending {
		color: var(--text-muted);
		font-size: 0.9em;
	}
	.who {
		font: inherit;
		cursor: pointer;
		background: var(--button-base);
		border: 1px solid var(--border);
		border-radius: 20px;
		padding: 0.3em 0.7em;
		margin: 0; /* water.css hands buttons 6px right/bottom margins */
		color: var(--text-main);
	}
	.who:hover {
		background: var(--button-hover);
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.5em;
	}
	.who-name {
		font-size: 0.9em;
	}

	.away {
		position: fixed;
		inset: 0;
		z-index: 19;
	}
	.card {
		gap: 0.8em;
	}
	.card.pop {
		position: absolute;
		top: 100%;
		right: 0.6em;
		z-index: 20;
		min-width: 15em;
		padding: 0.8em;
		background: var(--background);
		border: 1px solid var(--border);
		border-radius: 8px;
		box-shadow: 0 8px 24px #0004;
	}
	.head {
		display: flex;
		align-items: center;
		gap: 0.8em;
	}
	.name {
		font-size: 1.05em;
		/* water.css dresses <code> as a chip (5px side padding, ground
		   background) — undressed here so the name and the tag under it
		   share a left edge. */
		padding: 0;
		background: none;
	}
	.tag {
		font-size: 0.75em;
		color: var(--text-muted);
	}
	.lines {
		font-size: 0.85em;
		margin: 0;
	}
	.lines td {
		padding: 2px 4px;
	}
	.lines td:first-child {
		color: var(--text-muted);
		text-align: right;
	}
	.acts {
		gap: 0.4em;
	}
	.act {
		font: inherit;
		cursor: pointer;
		text-align: left;
		text-decoration: none;
		display: block;
		background: var(--button-base);
		border: 1px solid var(--border);
		border-radius: 6px;
		padding: 0.35em 0.7em;
		/* One rule, two elements: Settings is an <a>, Sign out a <button>, and
		   water.css hands buttons 6px right/bottom margins the anchor never
		   gets — without this the pair render different widths. */
		margin: 0;
		color: var(--text-main);
	}
	.act:hover {
		background: var(--button-hover);
	}
</style>
