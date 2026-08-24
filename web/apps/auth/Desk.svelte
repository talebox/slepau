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
	 *   Waiting   — pending joins, oldest first: the order a queue is worked.
	 *   Expiring  — every live link, both kinds, soonest to lapse first.
	 *   The house  — the passive roster, and the named doors into it.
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
	import { user_claims } from "@stores/user";
	import { actions, refusal } from "./store";

	let desk;
	let claims = user_claims;

	/** How often the desk asks again while somebody is looking at it. */
	const EVERY = 20000;
	let timer;

	function refresh() {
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
		if (document.hidden) return;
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

	$: house = !counts
		? ""
		: [
				// an unknown count is left unsaid, not printed as "undefined people"
				counts.people != null ? plural(counts.people, "person", "people") : undefined,
				counts.sites != null ? plural(counts.sites, "site", "sites") : undefined,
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
		invite.kind === "node"
			? at("/fed/invites")
			: at(`/sites/${invite.site}/invites`);

	function revoke(invite) {
		(invite.kind === "node"
			? actions.del_node_invite(invite.id)
			: actions.del_invite(invite.site, invite.id)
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
			<h2>Waiting</h2>
			<p class="hint">
				These boxes have already spent their link. Nothing is granted until
				somebody signs them into the document.
			</p>
			{#each joins as join (join.id)}
				<div class="entry">
					<div class="row">
						<span aria-hidden="true">⏳</span>
						<code><b>{join.name}</b></code>
						<span>wants to join</span>
						<span class="tier {join.grant.tier}">{join.grant.tier}</span>
						<span class="hint">
							household <code>{join.grant.household}</code>,
							<PassedSince epoch_seconds={join.at} /> ago
						</span>
						<div class="grow" />
						<Link to={at("/fed/invites")}>Have a look →</Link>
					</div>
					<div class="row hint">
						{#if signs_here}
							<span class="good-text">Signing happens on this box ✓</span>
						{:else}
							<span class="warn-text">
								The root key isn't here — signing happens on
								<code>{signs_on}</code>.
							</span>
						{/if}
					</div>
				</div>
			{/each}
		</div>
	{/if}

	{#if invites.length}
		<div class="slice">
			<h2>Expiring</h2>
			<p class="hint">
				A link is a promise with a fuse on it. Revoking one signs nothing —
				it just stops working.
			</p>
			{#each invites as invite (invite.id)}
				<div class="row">
					<span aria-hidden="true">🔗</span>
					<Link to={minted_at(invite)}>{says(invite)}</Link>
					{#if invite.site_name}
						<span class="hint">{invite.site_name}</span>
					{/if}
					<span class="hint">
						by <code>{invite.issuer}</code>, {left(invite)} left
					</span>
					<div class="grow" />
					<button class="bad" on:click={() => revoke(invite)}>Revoke</button>
				</div>
			{/each}
		</div>
	{/if}

	{#if quiet}
		<div class="slice verdict">
			<b>Nobody's waiting on you.</b>
			<p class="hint">
				Boxes asking to join, and links about to lapse, land here.
			</p>
		</div>
	{/if}

	{#if counts}
		<div class="slice house">
			<div class="row">
				<span>{house}</span>
				<div class="grow" />
				<Link to={at("/sites")}>Sites →</Link>
				<Link to={at("/fed")}>Federation →</Link>
				<!-- Silent when refused, the home island's rule: an admin who
				     isn't a super doesn't get a door they'd be turned away from. -->
				{#if claims.super}
					<Link to={at("/admins")}>Admins →</Link>
				{/if}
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
	.entry {
		padding-block: 0.4em;
		border-top: 1px solid color-mix(in oklch, var(--text-main) 8%, transparent);
	}
	.entry:first-of-type {
		border-top: none;
	}
	.grow {
		flex-grow: 1;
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
	.good-text {
		color: var(--tone-ok);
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
</style>
