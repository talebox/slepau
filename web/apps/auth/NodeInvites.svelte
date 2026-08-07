<script>
	import Confirm from "@comps/Confirm.svelte";
	import Modal from "@comps/Modal.svelte";
	import PassedSince from "@comps/PassedSince.svelte";
	import { notifications } from "@stores/notifications";
	import { second_to_pretty, parse_seconds } from "@utils/utils";
	import { actions, refusal, TIERS } from "./store";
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

<h1>Invite a node</h1>

<div class="container">
	<div class="slice custody">
		<h2>Before you pick a tier</h2>
		<p>
			<b
				>If you wouldn't hand them the family albums, invite their node as
				a blind holder.</b
			>
		</p>
		<p>
			A tier is not a permission setting — it is which keys the box ends up
			holding, and a key you have handed over is handed over. A blind
			holder is genuinely useful: it keeps a full, verified copy of
			everything and can read none of it. That is the right answer for a
			cousin with a spare disk.
		</p>
	</div>

	{#if doc && !doc.holds_root}
		<div class="slice warn">
			<b>The pen isn't on this box.</b>
			<p>
				Approving a join signs the document, and the family root secret
				isn't here. You can mint links and read this page; the signature
				has to happen on the box that holds it.
			</p>
		</div>
	{/if}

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

	<details class="slice" open>
		<summary><b>Mint a link</b></summary>

		<fieldset>
			<legend>Tier</legend>
			{#each TIERS as t}
				<label class="tier-choice">
					<input type="radio" bind:group={grant.tier} value={t.tier} />
					<span>
						<b>{t.name}</b> — {t.means}
						<br />
						<span class="hint">Receives: {t.gets}</span>
					</span>
				</label>
			{/each}
		</fieldset>

		<label>
			Household
			<input
				class="border"
				bind:value={grant.household}
				placeholder="south, the cousin's, the shed..."
			/>
		</label>
		<p class="hint">
			The unit copies are spread across. Two copies in one house are one
			fire, so a box in its own house is worth more than a second box in
			this one.
		</p>

		<label>
			Share of new data
			<input class="border" type="number" min="0" bind:value={grant.weight} />
		</label>
		<p class="hint">
			Relative, not a percentage. <code>0</code> enrols the box and sends it
			nothing new — useful for a machine you're draining.
		</p>

		<label class="row">
			<input type="checkbox" bind:checked={grant.mobile} />
			<span>
				It travels (a Pi in a rucksack). Pins on it hold copies, and none
				of them count toward safety — otherwise the pool believes data is
				safe and then it drives away.
			</span>
		</label>

		<label>
			Good for <code>{second_to_pretty(Number(max_age) || 0)}</code>
			<input
				class="border"
				bind:value={max_age}
				on:blur={() => (max_age = parse_seconds(max_age, 86400))}
			/>
		</label>
		<p class="hint">At most 7 days, whatever you type here.</p>

		<button class="good" on:click={mint}>Mint node invite</button>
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
	.custody {
		border-left: 4px solid #fa0;
	}
	.warn {
		border-left: 4px solid #f60;
	}
	.warn-text {
		color: #fa0;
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
	label.tier-choice {
		display: flex;
		gap: 0.6em;
		align-items: baseline;
		margin-block: 0.8em;
	}
	.tier {
		border-radius: 6px;
		padding: 0.1em 0.5em;
		font-size: 0.8em;
		background: #8884;
	}
	.tier.member {
		background: #08f6;
	}
	.tier.root {
		background: #f806;
	}
	fieldset {
		border: 1px solid #8886;
		border-radius: 8px;
	}
</style>
