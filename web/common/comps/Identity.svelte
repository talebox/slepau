<script>
	/**
	 * Who you are, and the two things you do about it — once, for the whole
	 * system (docs/ui/plan.md: "the drawer/user-card pattern lands once in the
	 * chrome instead of a third copy").
	 *
	 * Chunk and kurji each grew a `User.svelte` and a drawer block around it,
	 * with their own photo, their own Settings and their own Logout. Those are
	 * system concerns wearing an app's clothes: the answer to "who am I" cannot
	 * differ per island, and the doors off this card must not be somewhere
	 * different in each one.
	 *
	 * **The two doors are Settings and Search.** Sign out was the second one and
	 * moved to the account page (`apps/auth/Account.svelte`), where the rest of
	 * what is yours already lives: this card is what you reach for while you are
	 * in an island, and leaving is not (owner's ask: "replace the sign out
	 * button in the identity by a search button"). A standalone door's drawer
	 * keeps a key of its own (`Drawer.svelte`), so no island is without one.
	 *
	 * One card, three mounts:
	 *
	 *   home      the first strip of the sheet (`Home.svelte`)
	 *   launcher  the top corner, so the search is one tap from any island
	 *             (`Shell.svelte`)
	 *   a door    inline in a standalone app's drawer, which has no chrome to
	 *             put this in (`Drawer.svelte`) — where the search button is
	 *             absent, because a door has no overlay to open
	 *
	 * The last is why this is shared rather than shell-only: a standalone door
	 * still has to say who you are (plan: "an island reachable only through the
	 * shell is an island the shell can sink").
	 *
	 * Nothing here opens a socket: the destroy contracts of auth and home are
	 * written against the shell being the only long-lived owner of one.
	 *
	 * What's *yours in this island* — chunk's counts, kurji's quota — arrives
	 * through `identity$`, because an island is a separate Svelte root and
	 * cannot slot into this one. See `@stores/chrome`.
	 */
	import { user_promise } from "@stores/user";
	import { standing } from "@utils/standing";
	import { identity$, open_search } from "@stores/chrome";
	import { login, bytes_to_pretty } from "@utils/utils";
	import { IN_SHELL } from "@utils/base";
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

	let claims = {};
	let logged_in = false;
	// `pending` so the card doesn't flash "Sign in" before whoami resolves — a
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

	// Kurji's per-user stats are growing: `{size, gallery: {count, size},
	// stowed: {count, size}, conversions: {size}?}`. When the island publishes
	// the raw `stats` alongside its `lines` and the new fields are there, one
	// quiet line says what's yours; the old plain `{size}` shape (or no stats
	// at all) keeps today's rendering — the `lines` table alone.
	// The server's field names are the tier's (gallery/stowed); the words
	// here are the places a person knows — uploads, and the attic. Tier
	// verbs never reach a screen (docs/anchor.md).
	/**
	 * **How much room the card has** — measured, because the same card is a
	 * corner on a desk and the whole drawer on a phone, and the row inside it
	 * is not elastic: a face, a name and two doors.
	 *
	 * A narrow card used to wrap the doors onto a line of their own (my first
	 * answer to the sideways scroll, 2026-11-02) and that read worse than the
	 * scroll did — a row of two buttons alone under a gap (owner's eye, the
	 * same day). So the row *fits* instead: below `TIGHT`, the face is 40px
	 * rather than 52 and the doors are 2.4em rather than 2.8em, which is the
	 * 31px that a 219px drawer card was short. The wrap stays as the last
	 * resort for a card narrower than any mount we know.
	 */
	const TIGHT = 300;
	/** …and a card narrower than this fits by giving up more: a 34px face and
	 *  doors at 2.1em. Measured — a 202px drawer card still wrapped at 40/2.4em,
	 *  because the row's own minimum is the face, the name's first word and two
	 *  door targets. Two tiers, not a knob: below `NARROW` the card is a corner
	 *  in a phone's drawer and nothing else. */
	const NARROW = 215;
	let card_w = 0;
	$: tight = card_w > 0 && card_w < TIGHT;
	$: narrow = card_w > 0 && card_w < NARROW;

	$: stats = $identity$?.stats;	$: mine_line =
		stats?.gallery || stats?.stowed
			? [
					stats.gallery &&
						`Uploads ${bytes_to_pretty(stats.gallery.size) ?? "0 B"}`,
					stats.stowed && `attic ${bytes_to_pretty(stats.stowed.size) ?? "0 B"}`,
				]
					.filter(Boolean)
					.join(" · ")
			: "";
</script>

<div class="card fc" class:tight class:narrow bind:clientWidth={card_w}>
	{#if pending}
		<!-- One frame of "…" beats one frame of "Sign in" over a signed-in face. -->
		<span class="pending">…</span>
	{:else if logged_in}
		<!-- The two doors ride the head row: the space beside your face was
		     empty, and a gear and a magnifier are icons everywhere else in the
		     system. `title` carries the words. -->
		<div class="head">
			<UserImg size={narrow ? 34 : tight ? 40 : 52} />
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
				<!-- **Search**, in the one card that reaches every island: Ctrl-K is
				     the shell's binding, and this is the same act by tap. A
				     <button>, never an <a> — there is no page to go to; the flag
				     it writes is the overlay's own open state (`@stores/chrome`
				     `search$`, bound by `Shell.svelte`).

				     **Only where there is an overlay to open.** Behind an app's own
				     door there is no shell, so no `Search.svelte` — a button that
				     cannot open anything is worse than no button. -->
				{#if IN_SHELL}
					<button
						class="act"
						on:click={open_search}
						title="Search — Ctrl-K"
						aria-label="Search"
					>
						<!-- the launcher's own magnifier, moved here with the job -->
						<svg class="lens" viewBox="0 0 16 16" aria-hidden="true">
							<path
								d="M11.742 10.344a6.5 6.5 0 1 0-1.397 1.398h-.001c.03.04.062.078.098.115l3.85 3.85a1 1 0 0 0 1.415-1.414l-3.85-3.85a1.007 1.007 0 0 0-.115-.1zM12 6.5a5.5 5.5 0 1 1-11 0 5.5 5.5 0 0 1 11 0z"
							/>
						</svg>
					</button>
				{/if}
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
</div>

<style>
	.pending {
		color: var(--text-muted);
		font-size: 0.9em;
	}
	.card {
		gap: 0.55em;
	}
	.head {
		display: flex;
		align-items: center;
		gap: 0.6em;
		/* **The doors give way before the words do** (owner's eye, 2026-11-02: the
		   card had to be scrolled sideways to reach the key on a phone). The row is
		   the face, the name and two fixed-size doors; in a narrow drawer the two
		   together are wider than the card, and clipping a door is the one thing it
		   cannot do. A *tight* card shrinks them to fit (`.card.tight`, below); the
		   wrap here is only for a card narrower than any mount we know. */
		flex-wrap: wrap;
		row-gap: 0.4em;
	}
	/* **A narrow card fits its row instead of wrapping it.** 40 + name + two
	   2.4em doors + two tight gaps is 31px less than the desk's row — the exact
	   room a 219px drawer card was short. */
	.card.tight .head {
		gap: 0.45em;
	}
	.card.tight .act {
		width: 2.4em;
		height: 2.4em;
	}
	.card.tight .act svg {
		width: 1.3em;
		height: 1.3em;
	}
	.card.tight .facs {
		min-width: 0;
	}
	/* …and the narrowest drawer card gives up the last of it: a 34px face, doors
	   at 2.1em, and a head gap thin enough to read as one row still. */
	/* …and the narrowest drawer card cannot hold a face, a name and two door
	   targets in one line at any readable size (measured: a 177px card is ~24px
	   short of the tight row). So the doors stack beside the name — one column
	   of two, which costs one door's width instead of two, and reads as a
	   deliberate corner rather than a wrapped row. */
	.card.narrow .acts {
		flex-direction: column;
	}
	.card.narrow .head {
		gap: 0.3em;
	}
	.card.narrow .act {
		width: 2.1em;
		height: 2.1em;
	}
	.card.narrow .act svg {
		width: 1.15em;
		height: 1.15em;
	}
	.name {
		font-size: 1.05em;
		/* water.css dresses <code> as a chip (5px side padding, ground
		   background) — undressed here so the name and the tag under it
		   share a left edge. */
		padding: 0;
		background: none;
		/* a long name in a tight card gives way rather than pushing the doors out */
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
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
		padding: 1px 4px;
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
	.acts {
		display: flex;
		gap: 0.4em;
		/* …and on the line they wrap to, they stand at the card's right edge
		   (`grow` is what does it on the single-line row). */
		margin-left: auto;
	}
	.act {
		font: inherit;
		cursor: pointer;
		text-decoration: none;
		display: flex;
		align-items: center;
		justify-content: center;
		width: 2.8em;
		height: 2.8em;
		background: var(--button-base);
		border: 1px solid var(--border);
		border-radius: 8px;
		padding: 0;
		/* One rule, two elements: Settings is an <a>, Search a <button>, and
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
		width: 1.5em;
		height: 1.5em;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.6;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	/* The magnifier is drawn, not outlined — the same filled glyph the
	   launcher's field used to carry. */
	.act svg.lens {
		fill: currentColor;
		stroke: none;
	}
	.act:hover {
		background: var(--button-hover);
	}
</style>
