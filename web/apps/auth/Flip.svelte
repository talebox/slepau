<script>
	/**
	 * **Move a pen** — one section of the family page.
	 *
	 * Owns nothing but the ceremony: the doc arrives as a prop, and the
	 * shared furniture (solo-box state, the root-key warning, the how link)
	 * lives on the page that mounts this. The preview is the server's
	 * (`dry_run`) — never computed here.
	 */
	import Confirm from "@comps/Confirm.svelte";
	import { notifications } from "@stores/notifications";
	import { debounce } from "@utils/timeout";
	import { actions, refusal } from "./store";

	/** The doc in force, from the family page. */
	export let doc;
	/** Re-reads it after a signature. */
	export let refresh;

	let dataset = "";
	let to = "";
	/** What the server says this would do — never computed here. */
	let plan;
	let blocked;
	/** The death attestation: the node name, typed out. */
	let attest = "";
	let confirming;

	$: suggestions = doc
		? [
				...doc.datasets.map((d) => d.dataset),
				...doc.nodes.flatMap((n) => [`${n.name}/chunk`, `${n.name}/media`]),
			]
		: [];
	$: attested = plan && attest.trim() === plan.from;
	$: ready = plan && (plan.deliverable.ok || attested);
	/**
	 * Blind holders can't own: no key, nothing to serve. The endpoint
	 * refuses them too — this only keeps the list honest.
	 */
	$: takers = (doc?.nodes || []).filter((n) => n.serves);
	$: blind = (doc?.nodes || []).filter((n) => !n.serves);

	/** Asks the server what this would do, without doing it. */
	function preview() {
		plan = undefined;
		blocked = undefined;
		attest = "";
		if (!dataset.trim() || !to.trim()) return;
		actions
			.flip({ dataset: dataset.trim(), to: to.trim(), dry_run: true })
			.then((v) => v.json())
			.then((v) => (plan = v))
			.catch((e) => (blocked = refusal(e)));
	}

	function commit(yes) {
		confirming = false;
		if (!yes || !plan) return;
		actions
			.flip({
				dataset: plan.dataset,
				to: plan.to,
				dead: !plan.deliverable.ok,
				dry_run: false,
			})
			.then((v) => v.json())
			.then((v) => {
				notifications.add(
					`${v.dataset} is ${v.to}'s now — placement document epoch ${v.epoch}.`,
				);
				plan = undefined;
				attest = "";
				return refresh();
			})
			.catch((e) => notifications.addError(refusal(e)));
	}

	$: {
		dataset;
		to;
		// Its own timer id, so a keystroke elsewhere can't cancel it.
		debounce(preview, 400, "fed_flip");
	}
</script>

<p>
	A dataset belongs to the box that made it. Moving the pen is a
	<b>checkout</b>, decided ahead of time — never automatic, and refusable.
</p>

<label>
	Dataset
	<input
		class="border"
		list="datasets"
		bind:value={dataset}
		placeholder="lusab/chunk"
	/>
</label>
<datalist id="datasets">
	{#each suggestions as s}<option value={s} />{/each}
</datalist>

<label>
	Give the pen to
	<select bind:value={to}>
		<option value="">…</option>
		{#each takers as n}
			<option value={n.name}>{n.name} — {n.tier}, {n.household}</option>
		{/each}
	</select>
</label>
{#if blind.length}
	<p class="hint">
		Not listed: {blind.map((n) => n.name).join(", ")} — blind holders.
		They keep copies they can't open, and a pen needs opening.
	</p>
{/if}

{#if blocked}
	<div class="plan warn">{blocked}</div>
{/if}

{#if plan}
	<div class="plan" class:danger={!plan.deliverable.ok}>
		<h3>What this would do</h3>
		<p>
			<code>{plan.dataset}</code> moves from <code>{plan.from}</code> to
			<code>{plan.to}</code>, at
			<b>epoch {plan.epoch + 1}</b>.
			{#if plan.returning}
				That's a return — the pen goes back home and the exception
				disappears.
			{/if}
		</p>
		<p>
			From then on <code>{plan.from}</code> answers reads and refuses
			writes; open apps reconnect to <code>{plan.to}</code>.
		</p>

		<h3>Can we tell <code>{plan.from}</code>?</h3>
		<p class:good-text={plan.deliverable.ok} class:bad-text={!plan.deliverable.ok}>
			{plan.deliverable.ok ? "Yes." : "No."}
			{plan.deliverable.why}
		</p>
		<p class="hint">
			The only question that matters. A flip
			<code>{plan.from}</code> never hears about is two boxes writing
			the same thing — refused outright.
		</p>

		{#if !plan.deliverable.ok}
			<div class="attestation">
				<p>
					<b>This is the dangerous one.</b> A box that never learns it
					lost the pen keeps writing — a <b>split brain</b>.
				</p>
				<p>
					Only continue if <code>{plan.from}</code> is NOT coming back
					— not asleep, not just unplugged. Type its name to say so:
				</p>
				<input
					class="border"
					bind:value={attest}
					placeholder={plan.from}
					autocomplete="off"
				/>
			</div>
		{/if}

		<button
			class:good={plan.deliverable.ok}
			class:bad={!plan.deliverable.ok}
			disabled={!ready}
			on:click={() => (confirming = true)}
		>
			{plan.deliverable.ok
				? "Move the pen"
				: `Move the pen — ${plan.from} is dead`}
		</button>
	</div>
{/if}

{#if confirming && plan}
	<Confirm action={commit} inverted={!plan.deliverable.ok}>
		<h2 style="text-align:center">
			Sign <code>{plan.dataset}</code> over to <code>{plan.to}</code>?
		</h2>
		<div class="about">
			<p>
				Epoch {plan.epoch + 1}, signed with the family root key.
				<code>{plan.from}</code> stops writing the moment it reads it.
			</p>
			{#if !plan.deliverable.ok}
				<p class="bad-text">
					You've said <code>{plan.from}</code> is dead, so it won't be
					told. If it comes back, its stray writes turn into conflict
					copies — nothing vanishes silently, but somebody sorts them out.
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
	.good-text {
		color: #6c6;
	}
	.bad-text {
		color: #f77;
	}
	label {
		display: block;
		margin-block: 0.5em;
	}
	button:disabled {
		opacity: 0.4;
		cursor: not-allowed;
	}
</style>
