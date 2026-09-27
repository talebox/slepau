<script>
	/**
	 * **The front desk** — auth's landing (docs/ui/auth.md, "The desk").
	 *
	 * Nobody browses auth for fun. Everything an admin does here is *for*
	 * somebody: a box staring at "Waiting for approval…", a cousin holding a
	 * link that is quietly burning down. So the question this screen answers is
	 * not "what does the database contain?" — it is **"who's waiting on me?"**,
	 * and the three bands are that answer in order of who is owed one:
	 *
	 *   Waiting    — pending joins, oldest first: the order a queue is worked.
	 *   Invites    — every live link, both kinds, soonest to lapse first. Not
	 *                a shortlist of the ones about to go: a family hands out a
	 *                handful of links, so the honest screen is all of them,
	 *                with the soonest to lapse at the top.
	 *   The house  — the passive roster, and the named doors into it.
	 *
	 * When both queues are empty the desk still draws those first two bands —
	 * *empty*: each keeps its own mark and its own name, and answers for itself
	 * in one quiet line (`Waiting · nobody's knocking`). It used to draw them as
	 * dashed outlines with a mark floating in them and no words at all, which is
	 * a shape a person cannot read — the doctrine's own test — and it failed
	 * it: the screen looked like a page that hadn't loaded rather than a desk
	 * with nobody at it (docs/ui/plan.md, "Show, don't tell").
	 *
	 * **No approve button here.** A signature comes with a map, an attestation
	 * and an aftermath, and that furniture stays on its own page — the desk's
	 * job is that you cannot miss the knock. Revoking a link *is* desk work: it
	 * signs nothing.
	 *
	 * One request, because it polls. `GET /auth/desk` aggregates server-side for
	 * exactly that reason — auth rate-limits 2/s per IP, and a screen that asked
	 * three doors for one sentence would answer the third with a 429 on a slow
	 * phone. And polling, not a socket: the island's destroy contract is
	 * "nothing to release", and this keeps it true.
	 */
	import { onDestroy } from "svelte";
	import { Link } from "routing";
	import { at } from "./base";
	import PassedSince from "@comps/PassedSince.svelte";
	import { notifications } from "@stores/notifications";
	import { plural, second_to_pretty } from "@utils/utils";
	import { demo } from "@utils/demo";
	import { user_promise } from "@stores/user";
	import { is_super } from "@utils/standing";
	import { actions, refusal } from "./store";

	/**
	 * **Admins see nothing they cannot act on** (docs/auth_super.md,
	 * Decision 3). The queue and the node links already arrive empty for an
	 * admin — `GET /auth/desk` doesn't hand over a row they'd be refused on
	 * — so the only thing left for the screen to decide is which doors to
	 * draw. The house line stays for everyone: `N boxes · epoch E` is a
	 * fact, not a door.
	 */
	let keeper = false;
	user_promise.then((u) => (keeper = is_super(u.claims))).catch(() => {});

	let desk;

	/**
	 * **Fiction, for looking at the page** (@utils/demo): `?demo` fills the
	 * desk with a busy day, `?demo=quiet` with an empty one. Dev builds
	 * only — in production this is always undefined.
	 */
	const DEMO = demo("desk");

	/** How often the desk asks again while somebody is looking at it. */
	const EVERY = 20000;
	let timer;

	function refresh() {
		if (DEMO) {
			desk = DEMO;
			return Promise.resolve();
		}
		return actions
			.get_desk()
			.then((v) => v.json())
			.then((v) => (desk = v))
			.catch((e) => notifications.addError(refusal(e)));
	}

	/**
	 * A join lands *while* the admin stares at the desk, and a front desk that
	 * doesn't notice the doorbell is a bad desk. Stops dead on a hidden tab: a
	 * screen nobody is looking at is owed nothing.
	 */
	function tick() {
		clearTimeout(timer);
		// Fiction doesn't change, so it isn't asked again.
		if (DEMO || document.hidden) return;
		timer = setTimeout(() => refresh().then(tick), EVERY);
	}
	function visibility() {
		// Coming back to the tab is the moment the answer is most likely stale.
		if (!document.hidden) refresh();
		tick();
	}
	onDestroy(() => clearTimeout(timer));

	$: counts = desk?.counts;
	$: joins = desk?.joins ?? [];
	$: invites = desk?.invites ?? [];
	/** The desk has an answer, and the answer is "nothing". */
	$: quiet = desk && !joins.length && !invites.length;

	// The house line: "N people · N boxes · epoch E" (docs/auth_roles.md —
	// there are no sites to count).
	$: house = !counts
		? ""
		: [
				// an unknown count is left unsaid, not printed as "undefined people"
				counts.people != null ? plural(counts.people, "person", "people") : undefined,
				counts.boxes ? plural(counts.boxes, "box", "boxes") : "one box, on its own",
				counts.federated ? `epoch ${counts.epoch}` : undefined,
			]
				.filter(Boolean)
				.join(" · ");

	/** Where the signature a queue row leads to would actually happen. */
	$: signs_here = counts?.holds_root;
	$: signs_on = counts?.signers?.length
		? counts.signers.join(", ")
		: "the box that holds the root key";

	// `second_to_pretty` has nothing to say about less than a second, and a
	// link in its last breath is exactly the row a human might still catch.
	const left = (invite) =>
		second_to_pretty(Math.max(invite.expires - Date.now() / 1000, 0)) ??
		"moments";
	/** What a link is *for*, in the words the page that minted it uses. */
	const says = (invite) =>
		invite.kind === "node"
			? `node invite — ${invite.grant.tier}, ${invite.grant.household}`
			: invite.kind === "reset"
				? `password reset for ${invite.user}`
				: `invite for ${invite.user || "whoever opens it"}`;
	/** …and the page that minted it. */
	const minted_at = (invite) =>
		invite.kind === "node" ? at("/fed") : at("/invites");

	function revoke(invite) {
		(invite.kind === "node"
			? actions.del_node_invite(invite.id)
			: actions.del_invite(invite.id)
		)
			.then(refresh)
			.then(() =>
				notifications.add("Link revoked. Whoever holds it now holds nothing."),
			)
			.catch((e) => notifications.addError(refusal(e)));
	}

	refresh().then(tick);
</script>

<svelte:document on:visibilitychange={visibility} />

<!-- Starts past the gear's corner — the notch discipline, docs/ui/chrome.md. -->
<h1 class="notch-clear">Front desk</h1>

<div class="container">
	{#if !desk}
		<p class="hint">Having a look…</p>
	{/if}

	{#if joins.length}
		<div class="slice waiting">
			<h2 class="titled">
				Waiting
				<svg class="knock" viewBox="9 1.5 14 13" aria-hidden="true">
					<path class="paper" d="M9 1.5h14L16 8L23 14.5H9L16 8Z" />
					<path class="knob" d="M12.5 14.5h7L16 11.5Z" />
				</svg>
			</h2>
			<!-- The same four lanes the invites get, asking this band's questions:
			     who is at the door, what they were offered, how long they've
			     stood there, and the way in to answer them. -->
			<div class="knocks">
				{#each joins as join (join.id)}
					<span class="what">
						<code><b>{join.name}</b></code>
						<span class="hint">{join.grant.household}</span>
					</span>
					<span class="tier {join.grant.tier}">{join.grant.tier}</span>
					<span class="hint when">
						<PassedSince epoch_seconds={join.at} /> ago
					</span>
					<Link class="peek" to={at("/fed")} title="Have a look">
						<svg viewBox="0 0 32 16" aria-hidden="true">
							<path d="M2 8Q16-2 30 8Q16 18 2 8Z" />
							<circle cx="16" cy="8" r="2.6" />
						</svg>
					</Link>
				{/each}
			</div>
			<!-- Where the signature would happen — a fact about this box, so it is
			     said once under the queue instead of on every row. -->
			<p class="hint signs" class:warn-text={!signs_here}>
				{#if signs_here}
					You can sign these here.
				{:else}
					Signing happens on <code>{signs_on}</code>.
				{/if}
			</p>
		</div>
	{/if}

	{#if invites.length}
		<div class="slice">
			<!-- The one bit of colour on the desk. Two paints, no gradient — the
			     palette's own link and warn, so it sits right in both themes. -->
			<h2 class="titled">
				Invites
				<svg class="ticket" viewBox="0 0 32 16" aria-hidden="true">
					<!-- Three lines it left behind: a link is a thing you sent, and
					     the icon should be leaving. -->
					<path class="trail" d="M1 5h5M2.5 8h6M1 11h4" />
					<path
						class="paper"
						d="M13 3.5A1.5 1.5 0 0 1 14.5 2h16A1.5 1.5 0 0 1 32 3.5v9A1.5 1.5 0 0 1 30.5 14h-16A1.5 1.5 0 0 1 13 12.5Z"
					/>
					<path
						class="flap"
						d="M13 4l9.5 6.4L32 4v-.5A1.5 1.5 0 0 0 30.5 2h-16A1.5 1.5 0 0 0 13 3.5Z"
					/>
				</svg>
			</h2>
			<!-- Four columns, not a wrapping row: names are all different lengths,
			     so a flex line put every "3 hours left" somewhere else and the
			     band read as a pile. What it is, who sent it, how long it has,
			     and the cut — each in its own lane, down the list. -->
			<div class="links">
				{#each invites as invite (invite.id)}
					<span class="what">
						<Link to={minted_at(invite)}>{says(invite)}</Link>
					</span>
					<span class="hint by">by <code>{invite.issuer}</code></span>
					<span class="hint when">{left(invite)} left</span>
					<!-- A raffle ticket, torn. An invite *is* a ticket — one use, a
					     stub, a fuse — and the two halves keep the perforation they
					     came apart on, so they'd still fit back together if you
					     hadn't. 2:1, the shape a ticket actually is. -->
					<button
						class="revoke"
						on:click={() => revoke(invite)}
						title="Revoke this link"
						aria-label="Revoke this link"
					>
						<svg viewBox="0 0 32 16" aria-hidden="true">
							<path
								class="stub"
								d="M2.5 3H13l-1.3 2 1.3 2-1.3 2 1.3 2-1.3 2H2.5A1.5 1.5 0 0 1 1 11.5v-7A1.5 1.5 0 0 1 2.5 3Z"
							/>
							<path
								class="stub"
								d="M29.5 3H19l1.3 2-1.3 2 1.3 2-1.3 2 1.3 2H29.5A1.5 1.5 0 0 0 31 11.5v-7A1.5 1.5 0 0 0 29.5 3Z"
							/>
							<circle class="hole" cx="4.6" cy="8" r="1.1" />
							<circle class="hole" cx="27.4" cy="8" r="1.1" />
						</svg>
					</button>
				{/each}
			</div>
		</div>
	{/if}

	{#if quiet}
		<div class="slice verdict">
			<b>Nobody's waiting on you.</b>
			<!-- The two bands, drawn empty: each keeps the mark it wears when it
			     has rows *and* the name those rows hang under, and says in one
			     quiet line what is not there. The dashes went with the
			     wordlessness — an outline with a glyph in it read as a thing that
			     failed to load, not as a queue with nobody in it. -->
			<div class="idle-bands">
				<div class="idle-band waiting">
					<svg class="knock" viewBox="9 1.5 14 13" aria-hidden="true">
						<path class="paper" d="M9 1.5h14L16 8L23 14.5H9L16 8Z" />
						<path class="knob" d="M12.5 14.5h7L16 11.5Z" />
					</svg>
					<span class="band-name">Waiting</span>
					<span class="band-said">nobody's knocking</span>
				</div>
				<div class="idle-band">
					<svg class="ticket" viewBox="0 0 32 16" aria-hidden="true">
						<path class="trail" d="M1 5h5M2.5 8h6M1 11h4" />
						<path
							class="paper"
							d="M13 3.5A1.5 1.5 0 0 1 14.5 2h16A1.5 1.5 0 0 1 32 3.5v9A1.5 1.5 0 0 1 30.5 14h-16A1.5 1.5 0 0 1 13 12.5Z"
						/>
						<path
							class="flap"
							d="M13 4l9.5 6.4L32 4v-.5A1.5 1.5 0 0 0 30.5 2h-16A1.5 1.5 0 0 0 13 3.5Z"
						/>
					</svg>
					<span class="band-name">Invites</span>
					<span class="band-said">no live links</span>
				</div>
			</div>
		</div>
	{/if}

	{#if counts}
		<div class="slice house">
			<div class="row house-row">
				<span class="cell">{house}</span>
				<span class="cell doors">
					<!-- One list of people — roles live on each record there
					     (super-only to change), so there is no Admins room. -->
					<Link class="door" to={at("/users")}>People →</Link>
					<Link class="door" to={at("/invites")}>Invites →</Link>
					{#if keeper}
						<Link class="door" to={at("/fed")}>Federation →</Link>
						<Link class="door" to={at("/settings")}>Settings →</Link>
					{/if}
				</span>
			</div>
		</div>
	{/if}
</div>

<style>
	.container {
		display: flex;
		flex-flow: column;
		gap: 1em;
		max-width: 52em;
	}
	.hint {
		font-size: 0.85em;
		opacity: 0.75;
	}
	.row {
		display: flex;
		align-items: center;
		gap: 0.6em;
		flex-wrap: wrap;
		margin-block: 0.3em;
	}

	.house-row {
		flex-direction: column;
		align-items: stretch;
	}
	.house-row .cell {
		display: flex;
		justify-content: center;
		align-items: center;
		gap: 0.6em;
		flex-wrap: wrap;
	}

	.grow {
		flex-grow: 1;
	}
	/* The quiet desk's picture of its two bands: shallow rows, each headed by
	   the mark and the name its band wears when it has something to show, and
	   answering for itself in a line. They used to be dashed outlines with a
	   mark floating in them and no words — the dashes said "empty", but with
	   nothing to read beside them the whole card read as a page that hadn't
	   loaded. Declared here, before `.waiting`, so the waiting band's own
	   warning edge — the rule below — keeps the left border. */
	.idle-bands {
		display: flex;
		flex-flow: column;
		gap: 0.45em;
		margin-top: 1.1em;
	}
	.idle-band {
		display: flex;
		align-items: center;
		gap: 0.6em;
		padding: 0.45em 1em;
		border: 1px solid var(--border);
		border-radius: 8px;
	}
	.band-name {
		font-weight: 600;
		opacity: 0.9;
	}
	.band-said {
		font-size: 0.85em;
		opacity: 0.7;
	}
	/* A band with no words owes its mark a little more room than a heading
	   needs. */
	.idle-band .knock {
		width: 1.15em;
		height: 1.05em;
	}
	.idle-band .ticket {
		width: 2.4em;
		height: 1.2em;
	}
	/* The marks are at rest, not absent: half-there, like the desk. */
	.idle-band svg {
		opacity: 0.5;
	}
	/* The knock is the one thing that must not be missable. */
	.waiting {
		border-left: 4px solid var(--tone-warn);
	}
	.verdict {
		text-align: center;
		padding-block: 1.5em;
	}
	/* The archive, beneath the work: same slice, quieter edge. */
	.house {
		outline-style: dashed;
	}
	/* Doors, not prose — they look like what they are. `:global` because the
	   <a> is `Link`'s, and a component's scoped styles don't reach inside it;
	   still an anchor, so middle-click and "open in a new tab" survive. */
	.house :global(.door) {
		display: inline-block;
		padding: 0.35em 0.8em;
		background: var(--button-base);
		border: 1px solid var(--border);
		border-radius: 8px;
		color: var(--text-main);
		text-decoration: none;
	}
	.house :global(.door:hover) {
		background: var(--button-hover);
	}
	/* One grid for the whole band, so the lanes line up down the list
	   instead of per row. `minmax(0, 1fr)` is what lets a long name shorten
	   itself rather than shove the clock sideways. */
	.links {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto auto auto;
		align-items: center;
		column-gap: 0.9em;
		row-gap: 0.15em;
	}
	/* The queue's own lanes: who, what they were offered, how long, the way
	   in. Its own grid, because a name is not the width of an invite. */
	.knocks {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto auto auto;
		align-items: center;
		column-gap: 0.9em;
		row-gap: 0.3em;
	}
	.signs {
		margin: 0.2em 0 0;
	}
	.what {
		display: flex;
		align-items: baseline;
		gap: 0.5em;
		min-width: 0;
	}
	.what :global(a) {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.by,
	.when {
		white-space: nowrap;
	}
	.when {
		text-align: right;
	}
	/* The cut is a small, quiet thing to click — the red outline made every
	   row look like a warning about itself. */
	.revoke {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 3.4em;
		height: 2.2em;
		padding: 0;
		margin: 0;
		border-radius: 8px;
	}
	.revoke svg {
		width: 2.6em;
		height: 1.3em;
	}
	.revoke .stub {
		fill: currentColor;
	}
	/* The punch reads as the ground showing through the ticket. */
	.revoke .hole {
		fill: var(--background);
	}
	/* The two halves part on hover — the click's own sentence, said before
	   it happens. */
	.revoke .stub {
		/* Rotate about the half's own middle, not the viewBox's origin. */
		transform-box: fill-box;
		transform-origin: center;
		transition: transform 0.12s ease-out;
	}
	.revoke:hover .stub:first-of-type {
		transform: translateX(-1px) rotate(-2deg);
	}
	.revoke:hover .stub:nth-of-type(2) {
		transform: translateX(1px) rotate(2deg);
	}
	.revoke:hover {
		color: var(--tone-bad);
	}

	.warn-text {
		color: var(--tone-warn);
	}
	.tier {
		border-radius: 6px;
		padding: 0.1em 0.5em;
		font-size: 0.8em;
		background: #8884;
	}
	.tier.member {
		background: color-mix(in oklab, var(--links) 40%, transparent);
	}
	.tier.root {
		background: color-mix(in oklab, var(--tone-warn) 40%, transparent);
	}
	h2 {
		margin-block: 0 0.2em;
	}
	.titled {
		display: flex;
		align-items: center;
		gap: 0.5em;
	}
	.ticket {
		width: 2em;
		height: 1em;
		flex: 0 0 auto;
	}
	.ticket .trail,
	.knock .trail {
		stroke: var(--tone-warn);
		stroke-width: 1.6;
		stroke-linecap: round;
		fill: none;
	}
	.knock {
		width: 0.9em;
		height: 0.82em;
		flex: 0 0 auto;
	}
	.knock .paper {
		fill: var(--links);
	}
	.knock .knob {
		fill: var(--tone-warn);
	}
	/* The way in, as a mark: an eye, monotone like the button it sits in.
	   `:global` because the <a> is `Link`'s own. */
	.knocks :global(.peek) {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 3.4em;
		height: 2.2em;
		border-radius: 8px;
		border: 1px solid var(--border);
		background: var(--button-base);
		color: var(--text-main);
	}
	.knocks :global(.peek:hover) {
		background: var(--button-hover);
	}
	.knocks :global(.peek svg) {
		width: 2.6em;
		height: 1.3em;
		fill: currentColor;
	}
	/* The pupil reads as the ground showing through the eye. */
	.knocks :global(.peek svg circle) {
		fill: var(--background);
	}
	.ticket .paper {
		fill: var(--links);
	}
	.ticket .flap {
		fill: var(--tone-warn);
	}
</style>
