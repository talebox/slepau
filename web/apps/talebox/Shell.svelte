<script>
	/**
	 * The shell chrome — the masthead that is the same everywhere
	 * (docs/ui/plan.md, "The shape — shell + islands").
	 *
	 * Owns the gear mark (tapping it opens the gear switcher overlay — the
	 * machine, hero-sized, with labels), the identity slot (who you are) and
	 * the honesty slot (connection / sync state). Islands mount below this,
	 * as their own Svelte roots.
	 */
	import { user_promise } from "@stores/user";
	import SyncStatus from "@comps/SyncStatus.svelte";
	import Gears from "@comps/Gears.svelte";

	let claims = {};
	let logged_in = false;
	// `pending` so the identity slot doesn't flash "Sign in" before whoami
	// resolves — a logged-in user bounced here from the guest door should
	// never see the logged-out chrome, even for a frame.
	let pending = true;
	user_promise.then((v) => {
		claims = v.claims;
		logged_in = v.logged_in;
		pending = false;
	});

	function sign_out() {
		fetch("/auth/logout").then(() => (location.href = "/"));
	}
	function sign_in() {
		location.href = `/login?path=${encodeURIComponent(location.pathname)}`;
	}

	let switcher_open = false;
</script>

	<header class="chrome">
	<button
		class="mark"
		on:click={() => (switcher_open = true)}
		title="Apps"
		aria-label="Apps"
	>
		<!-- A single static gear as the chrome mark. The full machine lives
		     in the switcher overlay (tap this) and the home/guest hero. -->
		<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
			<path
				d="M19.14 12.94c.04-.3.06-.61.06-.94 0-.32-.02-.64-.07-.94l2.03-1.58c.18-.14.23-.41.12-.61l-1.92-3.32c-.12-.22-.37-.29-.59-.22l-2.39.96c-.5-.38-1.03-.7-1.62-.94l-.36-2.54c-.05-.24-.24-.41-.48-.41h-3.84c-.24 0-.43.17-.47.41l-.36 2.54c-.59.24-1.13.56-1.62.94l-2.39-.96c-.22-.08-.47 0-.59.22L2.74 8.87c-.12.21-.08.47.12.61l2.03 1.58c-.05.3-.09.63-.09.94s.02.64.07.94l-2.03 1.58c-.18.14-.23.41-.12.61l1.92 3.32c.12.22.37.29.59.22l2.39-.96c.5.38 1.03.7 1.62.94l.36 2.54c.05.24.24.41.48.41h3.84c.24 0 .44-.17.47-.41l.36-2.54c.59-.24 1.13-.56 1.62-.94l2.39.96c.22.08.47 0 .59-.22l1.92-3.32c.12-.22.07-.47-.12-.61l-2.03-1.58zM12 15.6c-1.98 0-3.6-1.62-3.6-3.6s1.62-3.6 3.6-3.6 3.6 1.62 3.6 3.6-1.62 3.6-3.6 3.6z"
			/>
		</svg>
	</button>

	<div class="grow"></div>

	<div class="slot honesty">
		<SyncStatus watching_socket={false} />
	</div>

	<div class="slot identity">
		{#if pending}
			<span class="identity-pending">…</span>
		{:else if logged_in}
			<button class="identity-btn" on:click={sign_out} title="Sign out">
				<code>{claims.user}</code>
			</button>
		{:else}
			<button class="identity-btn" on:click={sign_in} title="Sign in">
				Sign in
			</button>
		{/if}
	</div>
</header>

{#if switcher_open}
	<!-- The switcher overlay: the whole machine, hero-sized, labelled and
	     tappable. Gears are navigation now, so they meet navigation's bar. -->
	<div
		class="switcher"
		role="dialog"
		aria-label="Apps"
		on:click|self={() => (switcher_open = false)}
		on:keydown={(e) => e.key === "Escape" && (switcher_open = false)}
	>
		<!-- Picking a gear for an island no longer leaves the page, so the
		     overlay has to get out of the way itself — otherwise the switcher
		     sits on top of the island it just opened. -->
		<div class="switcher-gears" on:click={() => (switcher_open = false)}>
			<Gears variant="hero" />
		</div>
		<button class="switcher-close" on:click={() => (switcher_open = false)}>
			Close
		</button>
	</div>
{/if}

<style>
	.chrome {
		display: flex;
		align-items: center;
		gap: 0.6em;
		padding: 0.4em 0.8em;
		position: sticky;
		top: 0;
		z-index: 10;
		background: var(--background);
		border-bottom: 1px solid var(--border);
	}
	.grow {
		flex: 1;
	}
	.mark {
		display: flex;
		align-items: center;
		background: none;
		border: none;
		cursor: pointer;
		color: var(--text-main);
		padding: 0.2em;
	}
	.mark svg {
		width: 2.4em;
		height: 2.4em;
	}
	.slot {
		display: flex;
		align-items: center;
	}
	.identity-pending {
		color: var(--text-muted);
		font-size: 0.9em;
	}
	.identity-btn {
		font: inherit;
		cursor: pointer;
		background: var(--button-base);
		border: 1px solid var(--border);
		border-radius: 20px;
		padding: 0.3em 0.7em;
		color: var(--text-main);
	}
	.identity-btn:hover {
		background: var(--button-hover);
	}
	.identity-btn code {
		font-size: 0.9em;
	}

	.switcher {
		position: fixed;
		inset: 0;
		z-index: 50;
		background: var(--background-body);
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 1em;
		padding: 1em;
	}
	/* the machine insets itself into this, so it is the box — positioned, and
	   sized here rather than negotiated (see Gears.svelte) */
	.switcher-gears {
		position: relative;
		width: min(92vw, 92vh);
		height: min(92vw, 92vh);
	}
	@media (max-width: 800px) {
		.switcher-gears {
			width: 100%;
			height: auto;
			flex: 1;
			min-height: 0;
		}
	}
	.switcher-close {
		font: inherit;
		cursor: pointer;
		background: var(--button-base);
		border: 1px solid var(--border);
		border-radius: 20px;
		padding: 0.5em 1.5em;
	}
</style>
