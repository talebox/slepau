<script>
	/**
	 * **Hand over the root key** — one section of the family page.
	 *
	 * The ceremony whose whole point is the half it cannot do. Signing
	 * writes *"that box may sign"*; the thing that lets it sign has to be
	 * carried there by hand. Same shape as the flip: a preview from the
	 * server (`dry_run`), and the dangerous path behind a typed
	 * attestation — two boxes that can both sign epoch+1 are two
	 * constitutions, the same failure as a split brain.
	 */
	import Confirm from "@comps/Confirm.svelte";
	import { notifications } from "@stores/notifications";
	import { actions, refusal } from "./store";

	/** The doc in force, from the family page. */
	export let doc;
	/** Re-reads it after a signature. */
	export let refresh;

	let to = "";
	/** Keep signing here too — the second-signer path. */
	let keep_signing = false;
	/** What the server says this would do — never computed here. */
	let plan;
	let blocked;
	/** The split-brain attestation: the taker's name, typed out. */
	let attest = "";
	let confirming;

	// The doc's shape is server-owned; if it arrives without a nodes array
	// (seen once in the wild), render an empty family rather than throw.
	$: nodes = Array.isArray(doc?.nodes) ? doc.nodes : [];
	$: signers = nodes.filter((n) => n.tier === "root");
	/**
	 * Root implies member — a blind holder has no family key, so promoting
	 * one writes a signer that can't read what it signs about.
	 */
	$: takers = nodes.filter((n) => n.serves && n.tier !== "root");
	$: blind = nodes.filter((n) => !n.serves);
	$: attested = plan && attest.trim() === plan.to;
	$: ready = plan && (!plan.split || attested);

	/** Asks the server what this would do, without doing it. */
	function preview() {
		plan = undefined;
		blocked = undefined;
		attest = "";
		if (!to) return;
		actions
			.handover({ to, keep_signing, dry_run: true })
			.then((v) => v.json())
			.then((v) => (plan = v))
			.catch((e) => (blocked = refusal(e)));
	}

	function commit(yes) {
		confirming = false;
		if (!yes || !plan) return;
		actions
			.handover({ to: plan.to, keep_signing: plan.split, dry_run: false })
			.then((v) => v.json())
			.then((v) => {
				notifications.add(
					`${v.to} may sign the document from epoch ${v.epoch} on. Now walk the key over.`,
				);
				plan = undefined;
				attest = "";
				to = "";
				return refresh();
			})
			.catch((e) => notifications.addError(refusal(e)));
	}

	$: {
		to;
		keep_signing;
		preview();
	}
</script>

<p>
	<b>This signs a note saying that box may sign. It sends nothing.</b>
	The root secret never travels — you carry it over yourself, from the
	recovery kit. Until you do, that box is a signer that cannot sign.
</p>
<p class="hint">
	Nobody hands the root key to a box that joined five minutes ago.
</p>

<p>
	Signing today: {#each signers as n}<code>{n.name}</code>{/each}{#if !signers.length}<span
			class="hint">nobody in this document</span
		>{/if}
</p>
<label>
	Hand it to
	<select bind:value={to}>
		<option value="">…</option>
		{#each takers as n}
			<option value={n.name}>{n.name} — {n.household}</option>
		{/each}
	</select>
</label>
{#if blind.length}
	<p class="hint">
		Not listed: {blind.map((n) => n.name).join(", ")} — blind
		holders. A signer that can't read what it signs about is no
		signer.
	</p>
{/if}
<label class="choice">
	<input type="checkbox" bind:checked={keep_signing} />
	<span>
		<b>Keep signing here too</b>
		<br />
		<span class="hint"
			>Two signers, not a hand-over. Leave this off unless you know why
			you want it.</span
		>
	</span>
</label>

{#if blocked}
	<div class="plan warn">{blocked}</div>
{/if}

{#if plan && doc}
	<div class="plan" class:danger={plan.split}>
		<h3>What this would do</h3>
		<p>
			{#if plan.stepping_down}
				Signing moves from <code>{plan.from}</code> to
				<code>{plan.to}</code>, at epoch {plan.epoch + 1}.
			{:else}
				<code>{plan.to}</code> may sign too, from epoch {plan.epoch + 1}
				on.
			{/if}
			From that signature on, {plan.signers_after.length === 1
				? "the family has one signer"
				: `the family has ${plan.signers_after.length} signers`}:
			{#each plan.signers_after as s}<code>{s}</code>{/each}
		</p>

		<h3>What this does not do</h3>
		<p>
			<code>{plan.owed.key}</code> — {plan.owed.what}.
			<br />
			<span class="hint">{plan.owed.how}.</span>
		</p>

		{#if plan.split}
			<div class="attestation">
				<p>
					<b>This is the dangerous one.</b> Two signers means two
					possible next epochs, each validly signed — whichever the
					others hear first wins, and the loser is fenced out of its
					own data.
				</p>
				<p>
					The safe shape is a hand-over: one signer before, one after.
					Only continue if you know why you want two. Type
					<code>{plan.to}</code> to say so:
				</p>
				<input
					class="border"
					bind:value={attest}
					placeholder={plan.to}
					autocomplete="off"
				/>
			</div>
		{/if}

		<button
			class:good={!plan.split}
			class:bad={plan.split}
			disabled={!ready}
			on:click={() => (confirming = true)}
		>
			{plan.split
				? `Sign — ${plan.signers_after.length} boxes may sign`
				: `Hand it over to ${plan.to}`}
		</button>
	</div>
{/if}

{#if confirming && plan}
	<Confirm action={commit} inverted={plan.split}>
		<h2 style="text-align:center">
			Sign <code>{plan.to}</code> in as a signer?
		</h2>
		<div class="about">
			<p>
				Epoch {plan.epoch + 1}, signed with the family root key.
				{#if plan.stepping_down}
					<code>{plan.from}</code> stops signing the moment it reads it.
				{/if}
			</p>
			<p>
				<b>Then walk the key over.</b> Take <code>root.k</code> from the
				recovery kit and put it on <code>{plan.to}</code> yourself —
				until then it's a signer that cannot sign.
			</p>
			{#if plan.split}
				<p class="bad-text">
					You've asked for two signers. Two valid documents at the same
					epoch is a family repaired by hand.
				</p>
			{/if}
		</div>
	</Confirm>
{/if}

<style>
	.hint {
		font-size: 0.85em;
		opacity: 0.75;
	}
	.about {
		max-width: 32em;
	}
	/* A change of subject, not a rule — same seam the pins list uses. */
	.plan {
		margin-top: 1em;
		padding-top: 0.8em;
		border-top: 1px solid color-mix(in oklch, var(--text-main) 8%, transparent);
	}
	.plan.warn {
		border-left: 4px solid var(--tone-warn);
		padding-left: 0.8em;
	}
	.plan.danger {
		border-left: 4px solid var(--tone-bad);
		padding-left: 0.8em;
	}
	.attestation {
		background: color-mix(in oklab, var(--tone-bad) 10%, transparent);
		border-radius: 8px;
		padding: 0.8em;
		margin-block: 1em;
	}
	.bad-text {
		color: var(--tone-bad);
	}
	label {
		display: block;
		margin-block: 0.5em;
	}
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
	code + code {
		margin-left: 0.4em;
	}
	button:disabled {
		opacity: 0.4;
		cursor: not-allowed;
	}
</style>
