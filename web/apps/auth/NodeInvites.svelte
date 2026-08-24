<script>
	import { Link } from "routing";
	import { at } from "./base";
	import Confirm from "@comps/Confirm.svelte";
	import FedMap from "@comps/FedMap.svelte";
	import Modal from "@comps/Modal.svelte";
	import PassedSince from "@comps/PassedSince.svelte";
	import { notifications } from "@stores/notifications";
	import { with_node } from "@utils/fed_map";
	import { second_to_pretty } from "@utils/utils";
	import {
		actions,
		refusal,
		TIERS,
		INVITE_AGES,
		WEIGHT_SAYS,
	} from "./store";
	import Duration from "./Duration.svelte";
	import NodeInviteLink from "./NodeInviteLink.svelte";

	let doc;
	let invites;
	let joins = [];

	/** The one mint whose secret we still have in memory. */
	let minted;
	/** The join we're being asked to sign into the document. */
	let approving;
	/** What the last approval actually did, including what it did not do. */
	let approved;

	let grant = { tier: "blind", household: "", weight: 1, mobile: false };
	let max_age = 86400;

	$: tier_of = (t) => TIERS.find((v) => v.tier === t);
	/**
	 * Only what a link can actually hand over. Root is missing on purpose:
	 * see TIERS in ./store.js.
	 */
	const MINTABLE = TIERS.filter((t) => t.by_link);
	$: weight_says =
		WEIGHT_SAYS[grant.weight] ?? `${grant.weight} times a normal share.`;

	/**
	 * The approval's "after", computed here rather than asked for: the whole
	 * change is in the grant the admin is already looking at, so this is
	 * honest — `doc` → `doc + this node`.
	 */
	let showing = false;
	$: joining = approving
		? {
				name: approving.name,
				tier: approving.grant.tier,
				household: approving.grant.household,
				weight: approving.grant.weight,
				mobile: approving.grant.mobile,
				serves: approving.grant.tier !== "blind",
				is_me: false,
				addrs: approving.addrs ?? [],
				pins: [],
			}
		: null;
	$: next = joining && doc?.federated ? with_node(doc, joining) : null;
	// One transition, on a real change, and it settles.
	$: if (approving) setTimeout(() => (showing = true), 80);
	else showing = false;

	function refresh() {
		return Promise.all([
			actions
				.get_fed()
				.then((v) => v.json())
				.then((v) => (doc = v)),
			actions
				.get_node_invites()
				.then((v) => v.json())
				.then((v) => (invites = v)),
			actions
				.get_joins()
				.then((v) => v.json())
				.then((v) => (joins = v)),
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
				return refresh();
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
				return refresh();
			})
			.catch((e) => notifications.addError(refusal(e)));
	}

	function decline(join) {
		actions
			.del_join(join.id)
			.then(refresh)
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
			.then(refresh)
			.then(() => notifications.add("Invite revoked."))
			.catch((e) => notifications.addError(refusal(e)));
	}

	refresh();
</script>

<!-- Starts past the gear's corner — the notch discipline, docs/ui/chrome.md. -->
<h1 class="notch-clear">Invite a node</h1>

<div class="container">
	{#if joins.length}
		<div class="slice">
			<h2>Waiting for you</h2>
			<p class="hint">
				These boxes have already spent their link. Nothing has been
				granted yet — approving is what writes them into the document.
			</p>
			{#each joins as join (join.id)}
				<div class="slice row">
					<code>{join.name}</code>
					<span class="tier {join.grant.tier}">{join.grant.tier}</span>
					<span class="hint">
						household <code>{join.grant.household}</code>, asked
						<PassedSince epoch_seconds={join.at} /> ago
					</span>
					<div style="flex-grow:1" />
					<button class="bad" on:click={() => decline(join)}
						>Decline</button
					>
					<button class="good" on:click={() => (approving = join)}
						>Approve</button
					>
				</div>
			{/each}
		</div>
	{/if}

	{#if doc && !doc.holds_root}
		<div class="slice warn">
			<b>The root key isn't on this box.</b>
			<p>
				Approving a join signs the document, and the family root secret
				isn't here. You can mint links and read this page; the signature
				has to happen on the box that holds it.
			</p>
		</div>
	{/if}

	<div class="slice custody">
		<b
			>If you wouldn't hand them the family albums, invite their node as a
			blind holder.</b
		>
		<p class="hint">
			A tier is which keys that box ends up holding, and a key you have
			handed over is handed over —
			<Link to={at("/fed/how")}>how this family works</Link>.
		</p>
	</div>

	<details class="slice" open>
		<summary><b>Mint a link</b></summary>

		<div class="field">
			<span class="field-label">Tier</span>
			{#each MINTABLE as t}
				<label class="choice">
					<input type="radio" bind:group={grant.tier} value={t.tier} />
					<span>
						<b>{t.name}</b> — {t.means}
						<br />
						<span class="hint">{t.gets}</span>
					</span>
				</label>
			{/each}
			<p class="hint">
				Signing for the family is not something a link can hand over — the
				root secret never travels. It has
				<Link to={at("/fed/root")}>its own ceremony</Link>, in person, from
				the recovery kit.
			</p>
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
				The unit copies are spread across — a house, a flat, the shed. Two
				copies in one house are one fire, so a box in its own house is
				worth more than a second box in this one.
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
						>Pins on it hold copies, and none of them count toward
						safety — otherwise the pool believes data is safe and then
						it drives away.</span
					>
				</span>
			</label>
		</div>

		<div class="field">
			<span class="field-label">Good for</span>
			<Duration bind:value={max_age} presets={INVITE_AGES} />
		</div>

		<div class="field">
			<button class="good" on:click={mint}>Mint node invite</button>
		</div>
	</details>

	{#if invites?.items?.length}
		<div class="slice">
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
					<button class="bad" on:click={() => revoke(invite)}>Revoke</button
					>
				</div>
			{/each}
		</div>
	{/if}

	<div class="ceremonies">
		<Link to={at("/fed")}>← Back to the family</Link>
	</div>
</div>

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
			{#if next}
				<FedMap
					{doc}
					{next}
					{showing}
					max="18rem"
					focus={{
						nodes: [approving.name],
						households: [approving.grant.household],
					}}
				>
					The box appearing, and the household it lands in.
				</FedMap>
			{/if}
			<p>This click <b>is</b> the signature. It will:</p>
			<ul>
				<li>
					write <code>{approving.name}</code> into the placement document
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
			<p class="hint">
				It does <b>not</b> hand over any key. Keys travel over the enrolled
				channel, and the next screen says which ones are still owed.
			</p>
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
			{#if approved.delivered}
				<p>
					The new document went out to the other boxes on this click.
					Any that were off take it the moment they reconnect — nothing
					to carry, nothing to run.
				</p>
			{:else}
				<p class="warn-text">
					This box has no wire, so the new document hasn't left it. Copy
					<code>&lt;pool&gt;/fed/doc.json</code> onto the other boxes, or
					run <code>talebox doc push</code> once a wire is up. They keep
					working on the old epoch until they read it.
				</p>
			{/if}
			<p><b>Still owed to that box:</b></p>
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
	.container {
		display: flex;
		flex-flow: column;
		gap: 1em;
		max-width: 46em;
	}
	.hint {
		font-size: 0.85em;
		opacity: 0.75;
	}
	/* A change of subject, not a rule: 8% of the text color reads as a
	   seam in both schemes. No <hr>. */
	.field {
		padding-block: 1em;
		border-top: 1px solid color-mix(in oklch, var(--text-main) 8%, transparent);
	}
	.field:first-of-type {
		border-top: none;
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
	.custody {
		border-left: 4px solid var(--tone-warn);
	}
	.warn {
		border-left: 4px solid var(--tone-warn);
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
	.ceremonies {
		display: flex;
		gap: 1em;
		flex-wrap: wrap;
	}
</style>
