<script>
	/**
	 * Who you are, and the two things you do about it — once, for the whole
	 * system (docs/ui/plan.md: "the drawer/user-card pattern lands once in the
	 * chrome instead of a third copy").
	 *
	 * Chunk and kurji each grew a `User.svelte` and a drawer block around it,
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
	 * What's *yours in this island* — chunk's counts, kurji's quota — arrives
	 * through `identity$`, because an island is a separate Svelte root and
	 * cannot slot into this one. See `@stores/chrome`.
	 */
	import { user_promise } from "@stores/user";
	import { standing } from "@utils/standing";
	import { identity$ } from "@stores/chrome";
	import { logout, login, bytes_to_pretty } from "@utils/utils";
	import { app_href } from "@stores/registry";
	import { in_app, families, switch_family } from "@stores/bridge";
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

	// Kurji's per-user stats are growing: `{size, gallery: {count, size},
	// stowed: {count, size}, conversions: {size}?}`. When the island publishes
	// the raw `stats` alongside its `lines` and the new fields are there, one
	// quiet line says what's yours; the old plain `{size}` shape (or no stats
	// at all) keeps today's rendering — the `lines` table alone.
	// The server's field names are the tier's (gallery/stowed); the words
	// here are the places a person knows — uploads, and the attic. Tier
	// verbs never reach a screen (docs/anchor.md).
	$: stats = $identity$?.stats;
	$: mine_line =
		stats?.gallery || stats?.stowed
			? [
					stats.gallery &&
						`Uploads ${bytes_to_pretty(stats.gallery.size) ?? "0 B"}`,
					stats.stowed && `attic ${bytes_to_pretty(stats.stowed.size) ?? "0 B"}`,
				]
					.filter(Boolean)
					.join(" · ")
			: "";

	// ── the families this install holds ───────────────────────────────────
	// The multi-family switcher lives in the one identity card because that
	// card is mounted on both kinds of door — home's panel and a standalone
	// door's drawer — and the list is account-level, like Settings and Sign
	// out (docs/family_client.md, F6). A browser holds none: the bridge
	// answers [], the section stays away, and nothing here invents a family.
	let held = [];
	let switching = null;
	let switch_error = "";
	if (in_app)
		families().then(
			(v) => (held = v),
			() => {}
		);
	/**
	 * Move to another family this install holds. A real page load on success,
	 * not a swap: every island re-mounts against the new family's journal,
	 * token and caches, and no router ever learns a second family exists.
	 * A refusal is the core's sentence, verbatim — and the card stays put.
	 */
	function switch_to(root) {
		if (switching) return;
		switching = root;
		switch_error = "";
		switch_family(root).then(
			() => (location.href = "/app"),
			(reason) => {
				switching = null;
				switch_error = String(reason);
			}
		);
	}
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
			<!-- The two doors ride the head row: the space beside your face was
			     empty, and a gear and a way out are icons everywhere else in the
			     system. `title` carries the words. -->
			<div class="head">
				<UserImg />
				<div class="fc facs">
					<code class="name">{claims.user}</code>
					{#if standing(claims) !== "member"}<span class="tag"
							>{standing(claims)}</span
						>{/if}
				</div>
				<div class="grow" />
				<div class="acts">
					<a
						class="act"
						href={settings_href}
						on:click={() => (open = false)}
						title="Settings"
						aria-label="Settings"
					>
						<svg viewBox="0 0 24 24" aria-hidden="true">
							<circle cx="12" cy="12" r="3.2" />
							<path
								d="M12 2.6l1.5 2.7 3-.6.6 3 2.7 1.5-1.6 2.6 1.6 2.6-2.7 1.5-.6 3-3-.6L12 21.4l-1.5-2.7-3 .6-.6-3-2.7-1.5L3.8 12 2.2 9.4l2.7-1.5.6-3 3 .6z"
							/>
						</svg>
					</a>
					<!-- <button
						class="act"
						on:click={logout}
						title="Sign out"
						aria-label="Sign out"
					>
						<svg class="key" viewBox="0 0 16 16" aria-hidden="true">
							<path
								d="M 14.633702,8.7984413 14.946791,10.89653 12.848702,11.209619 12.639977,9.8108929 11.241251,10.019619 11.037463,8.4949426 12.138341,6.98981"
							/>
							<path
								d="M 10.890849,8.4166433 10,9.4999998 l -1,-1 -1,1 H 6.663 C 6.0835085,10.721675 4.8521471,11.500279 3.5,11.5 0.74267715,11.499431 -0.93112019,8.4590312 0.5429231,6.1288963 2.0169664,3.7987613 5.48129,4.0087369 6.663,6.4999998 l 4.21517,0.024896 z M 2.5,8.9999998 c 1.3333328,0 1.3333328,-2 0,-2 -1.3333328,0 -1.3333328,2 0,2 z"
							/>
							<path
								class="spark"
								d="M 10.911796,6.0556381 C 9.8437819,4.6813918 9.8437819,4.6813918 9.8437819,4.6813918"
							/>
							<path class="spark" d="M 11.640449,6.1528371 12.440783,4.6549865" />
							<path class="spark" d="M 12.246231,6.6612931 13.592026,6.3991949" />
						</svg>
					</button> -->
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

			{#if mine_line}
				<p class="mine">{mine_line}</p>
			{/if}

		{:else}
			<button class="act wide" on:click={login}>Sign in</button>
		{/if}

		<!-- The families this install holds. One of them is just "here"; a tap on
		     another moves the whole app there (a real page load, never a route).
		     "Add a family" is a key, never a server, so it leaves the SPA for the
		     shell's own screen — the same door `#change-node` has always been. -->
		{#if held.length}
			<div class="families">
				{#each held as f (f.root)}
					<button
						class="fam"
						class:here={f.active}
						disabled={f.active || !!switching}
						title={f.active ? "The family you're in" : `Switch to ${f.name}`}
						on:click={() => switch_to(f.root)}
					>
						<code>{f.name}</code>
						{#if f.active}<span class="tag">here</span>{/if}
						{#if switching === f.root}<span class="tag">switching…</span>{/if}
					</button>
				{/each}
				<a class="fam add" href="/#change-node" on:click={() => (open = false)}>
					Add a family
				</a>
			</div>
			{#if switch_error}<p class="err">{switch_error}</p>{/if}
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
	.mine {
		margin: 0;
		font-size: 0.85em;
		color: var(--text-muted);
	}
	.grow {
		flex: 1;
	}
	/* Families: the rows are the switches; "here" is a stamp, not a second
	   tap target, so the active row is disabled and reads as the answer. */
	.families {
		display: flex;
		flex-direction: column;
		gap: 0.15em;
		border-top: 1px solid var(--border);
		padding-top: 0.6em;
	}
	.fam {
		font: inherit;
		font-size: 0.85em;
		cursor: pointer;
		display: flex;
		align-items: center;
		gap: 0.5em;
		text-align: left;
		padding: 0.3em 0.45em;
		margin: 0;
		background: none;
		border: 1px solid transparent;
		border-radius: 6px;
		color: var(--text-main);
		text-decoration: none;
	}
	.fam:hover:not(:disabled) {
		background: var(--button-hover);
	}
	.fam:disabled {
		cursor: default;
	}
	.fam.here {
		border-color: var(--border);
	}
	.fam code {
		/* undressed like `.name`: a family row is a row, not a chip */
		padding: 0;
		background: none;
	}
	.fam .tag {
		margin-left: auto;
	}
	.fam.add {
		color: var(--text-muted);
	}
	.err {
		margin: 0;
		font-size: 0.85em;
		color: var(--tone-bad, red);
	}
	.acts {
		display: flex;
		gap: 0.4em;
	}
	.act {
		font: inherit;
		cursor: pointer;
		text-decoration: none;
		display: flex;
		align-items: center;
		justify-content: center;
		width: 3.4em;
		height: 3.4em;
		background: var(--button-base);
		border: 1px solid var(--border);
		border-radius: 8px;
		padding: 0;
		/* One rule, two elements: Settings is an <a>, Sign out a <button>, and
		   water.css hands buttons 6px right/bottom margins the anchor never
		   gets — without this the pair render different widths. */
		margin: 0;
		color: var(--text-main);
	}
	/* The signed-out card has one door and it says its name. */
	.act.wide {
		width: auto;
		padding: 0.35em 0.7em;
	}
	.act svg {
		width: 1.9em;
		height: 1.9em;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.6;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	/* The key is drawn, not outlined — only its three sparks are strokes. */
	.act svg.key {
		fill: currentColor;
		stroke: none;
	}
	.act svg.key .spark {
		stroke: currentColor;
		stroke-width: 0.5;
	}
	.act:hover {
		background: var(--button-hover);
	}
</style>
