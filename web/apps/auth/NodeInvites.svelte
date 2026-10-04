<script>
	/**
	 * **Invite a node** — one section of the family page.
	 *
	 * The doc arrives as a prop; the invites and joins are this section's
	 * own, fetched here and refreshed together with the family after an
	 * approval (that click signs the document).
	 */
	import Confirm from "@comps/Confirm.svelte";
	import Modal from "@comps/Modal.svelte";
	import PassedSince from "@comps/PassedSince.svelte";
	import { notifications } from "@stores/notifications";
	import { second_to_pretty } from "@utils/utils";
	import { actions, refusal, TIERS, INVITE_AGES, WEIGHT_SAYS, new_grant } from "./store";
	import Duration from "./Duration.svelte";
	import NodeInviteLink from "./NodeInviteLink.svelte";

	/** The doc in force, from the family page. */
	export let doc;
	/** Re-reads it after a signature. */
	export let refresh;

	let invites;
	let joins = [];

	/** The one mint whose secret we still have in memory. */
	let minted;
	/** The join we're being asked to sign into the document. */
	let approving;
	/** What the last approval actually did, including what it did not do. */
	let approved;

	let grant = new_grant();
	let max_age = 86400;

	$: tier_of = (t) => TIERS.find((v) => v.tier === t);
	/**
	 * Only what a link can actually hand over. Root is missing on purpose:
	 * see TIERS in ./store.js.
	 */
	const MINTABLE = TIERS.filter((t) => t.by_link);
	$: weight_says =
		WEIGHT_SAYS[grant.weight] ?? `${grant.weight} times a normal share.`;

	function refresh_lists() {
		return Promise.all([
			actions
				.get_node_invites()
				.then((v) => v.json())
				.then((v) => (invites = v)),
			actions
				.get_joins()
				.then((v) => v.json())
				// Wire shape is server-owned — a misshapen body renders as
				// "nobody waiting", not a TypeError.
				.then((v) => (joins = Array.isArray(v) ? v : [])),
		]).catch((e) => notifications.addError(refusal(e)));
	}

	function mint() {
		actions
			.new_node_invite({
				grant: { ...grant, weight: Number(grant.weight) || 0 },
				max_age: Number(max_age) || 0,
			})
			.then((v) => v.json())
			.then((v) => {
				minted = v;
				return refresh_lists();
			})
			.then(() => notifications.add("Node invite minted."))
			.catch((e) => notifications.addError(refusal(e)));
	}

	function on_approve(yes) {
		const join = approving;
		approving = undefined;
		if (!yes || !join) return;
		actions
			.approve_join(join.id)
			.then((v) => v.json())
			.then((v) => {
				approved = v;
				return Promise.all([refresh(), refresh_lists()]);
			})
			.catch((e) => notifications.addError(refusal(e)));
	}

	function decline(join) {
		actions
			.del_join(join.id)
			.then(refresh_lists)
			.then(() =>
				notifications.add(
					`${join.name} declined. Its link is already spent — mint another to try again.`,
				),
			)
			.catch((e) => notifications.addError(refusal(e)));
	}

	function revoke(invite) {
		actions
			.del_node_invite(invite.id)
			.then(refresh_lists)
			.then(() => notifications.add("Invite revoked."))
			.catch((e) => notifications.addError(refusal(e)));
	}

	refresh_lists();
</script>

{#if joins?.length}
	<div class="joins">
		<h3>Waiting for you</h3>
		<p class="hint">
			Their link is spent, nothing granted yet — approving is what
			signs them in.
		</p>
		{#each joins as join (join.id)}
			<div class="row">
				<code>{join.name}</code>
				<span class="tier {join.grant.tier}">{join.grant.tier}</span>
				<span class="hint">
					household <code>{join.grant.household}</code>, asked
					<PassedSince epoch_seconds={join.at} /> ago
				</span>
				<div style="flex-grow:1" />
				<button class="bad" on:click={() => decline(join)}>Decline</button>
				<button class="good" on:click={() => (approving = join)}
					>Approve</button
				>
			</div>
		{/each}
	</div>
{/if}

<div class="field">
	<span class="field-label">Tier</span>
	{#each MINTABLE as t}
		<label class="choice">
			<input type="radio" bind:group={grant.tier} value={t.tier} />
			<span>
				<b>{t.name}</b> — {t.means}
			</span>
		</label>
	{/each}
	<!-- <p class="hint">
		Root isn't offered here — the secret never travels. It has its own
		ceremony, below.
	</p> -->
</div>

<div class="field">
	<label class="field-label" for="household">Household</label>
	<input
		id="household"
		class="border wide"
		bind:value={grant.household}
		placeholder="south"
	/>
	<p class="hint">
		A house, a flat, the shed. Two copies in one house are one fire —
		a box in its own house is worth more.
	</p>
	<p class="hint">
		This is only a <b>suggestion</b>: the joining box names its own
		house at join, and the record signs the box's word. The approval
		screen shows the household that will actually be signed.
	</p>
</div>

<div class="field">
	<label class="field-label" for="weight">Share of new data</label>
	<input
		id="weight"
		type="range"
		min="0"
		max="4"
		step="1"
		bind:value={grant.weight}
	/>
	<p><b>{grant.weight}</b> — {weight_says}</p>
</div>

<div class="field">
	<label class="choice">
		<input type="checkbox" bind:checked={grant.mobile} />
		<span>
			<b>It travels</b> — a Pi in a rucksack.
			<br />
			<span class="hint"
				>Its copies never count toward safety — otherwise they're
				"safe" right up until they drive away.</span
			>
		</span>
	</label>
</div>

<div class="field">
	<span class="field-label">Good for</span>
	<Duration bind:value={max_age} presets={INVITE_AGES} />
</div>

<div class="field">
	<!-- The button carries the consequence of the tier it will mint, not one
	     line down: custody is key possession, chosen at invite time, and the
	     default is the box that can stand in. -->
	<button class="good mint" on:click={mint}>
		<span>Mint node invite</span>
		<span class="consequence">{tier_of(grant.tier)?.gets}</span>
	</button>
</div>

{#if invites?.items?.length}
	<div class="field">
		<b>Links still live</b>
		{#each invites.items as invite (invite.id)}
			<div class="row">
				<code>{invite.id}</code>
				<span class="tier {invite.grant.tier}">{invite.grant.tier}</span>
				<span class="hint">
					{invite.grant.household}, by <code>{invite.issuer}</code>,
					expires in
					{second_to_pretty(
						Math.max(invite.expires - Date.now() / 1000, 0),
					)}
				</span>
				<div style="flex-grow:1" />
				<button class="bad" on:click={() => revoke(invite)}>Revoke</button>
			</div>
		{/each}
	</div>
{/if}

{#if minted}
	<Modal on_close={() => (minted = undefined)}>
		<NodeInviteLink invite={minted} />
		<div style="text-align:center;margin-top:1em">
			<button on:click={() => (minted = undefined)}>Done</button>
		</div>
	</Modal>
{/if}

{#if approving}
	<Confirm action={on_approve}>
		<h2 style="text-align:center">
			Sign <code>{approving.name}</code> into the document?
		</h2>
		<div class="about">
			<p>This click <b>is</b> the signature. It will:</p>
			<ul>
				<li>
					write <code>{approving.name}</code> into the record
					as a <b>{approving.grant.tier}</b> in household
					<code>{approving.grant.household}</code>;
				</li>
				<li>
					sign it with the family root key at
					<b>epoch {doc ? doc.epoch + 1 : "+1"}</b>, which fences every box
					still on the old one;
				</li>
				<li>
					give that box the first quint <code>{approving.name}</code> for
					every id it ever mints.
				</li>
			</ul>
			<p>{tier_of(approving.grant.tier)?.means}</p>
			{#if approving.household}
				<p class="hint">
					That household is the box's own — it named its house at
					join, and that word, not the invite's suggestion, is what
					gets signed.
				</p>
			{:else}
				<p class="hint">
					The box posted no household, so the invite's suggestion is
					what gets signed.
				</p>
			{/if}
			{#if approving.grant.tier === "blind"}
				<p class="hint">It hands over no keys.</p>
			{:else}
				<!-- The custody line, said out loud where the click is. -->
				<p class="warn-text">
					This machine will be able to read everything in the pool.
				</p>
				<p class="hint">
					The family key follows on the wire, sealed to that box's own
					key — the next screen says what travels how.
				</p>
			{/if}
		</div>
	</Confirm>
{/if}

{#if approved}
	<Modal on_close={() => (approved = undefined)}>
		<div class="about">
			<h2 style="text-align:center">
				<code>{approved.node}</code> is in, at epoch {approved.epoch}
			</h2>
			<p>
				It is a <b>{approved.tier}</b> in household
				<code>{approved.household}</code>.
			</p>
			<!-- The road, in the server's words: whether a wire forms to the
			     new box, and so whether the family key follows. -->
			<p class:warn-text={!approved.delivered}>{approved.why}</p>
			<p><b>What that box gets, and how:</b></p>
			<ul>
				{#each approved.keys as k}
					<li>
						<code>{k.key}</code> — {k.what}.
						<br />
						<span class="hint">{k.how}.</span>
					</li>
				{/each}
			</ul>
		</div>
		<div style="text-align:center;margin-top:1em">
			<button on:click={() => (approved = undefined)}>Done</button>
		</div>
	</Modal>
{/if}

<style>
	.hint {
		font-size: 0.85em;
		opacity: 0.75;
	}
	.joins {
		margin-bottom: 1em;
	}
	.joins h3 {
		margin-top: 0;
	}
	/* A change of subject, not a rule: 8% of the text color reads as a
	   seam in both schemes. No <hr>. */
	.field {
		padding-block: 1em;
		border-top: 1px solid color-mix(in oklch, var(--text-main) 8%, transparent);
	}
	.field > p:last-child {
		margin-bottom: 0;
	}
	.field-label {
		display: block;
		font-weight: bold;
		opacity: 0.8;
		margin-bottom: 0.5em;
	}
	/* Grid, not flex: the text column can be any length without the
	   control dropping onto its own line, and every control lines up. */
	label.choice {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 0.6em;
		align-items: start;
		margin-block: 0.8em;
	}
	label.choice input {
		margin: 0.25em 0 0 0;
	}
	input.wide {
		width: 100%;
		max-width: 22em;
		margin: 0;
	}
	input[type="range"] {
		width: 100%;
		max-width: 22em;
		margin: 0;
	}
	.warn-text {
		color: var(--tone-warn);
	}
	.about {
		max-width: 32em;
	}
	.row {
		display: flex;
		align-items: center;
		gap: 0.6em;
		flex-wrap: wrap;
	}
	label {
		display: block;
		margin-block: 0.5em;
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
	/* The mint button says what the tier it will mint does, so the consequence
	   is under the pointer and not one line down. */
	button.mint {
		display: flex;
		flex-direction: column;
		gap: 0.2em;
		align-items: center;
		text-align: center;
	}
	button.mint .consequence {
		font-size: 0.8em;
		font-weight: normal;
		opacity: 0.9;
	}
</style>
