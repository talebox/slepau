<script>
	import { Link } from "routing";
	import { at } from "./base";
	import Confirm from "@comps/Confirm.svelte";
	import { notifications } from "@stores/notifications";
	import { debounce } from "@utils/timeout";
	import { actions, refusal } from "./store";

	let doc;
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
	 * Owning means serving reads and taking writes in plaintext, and a blind
	 * holder has no key to unseal what it holds. The endpoint refuses these
	 * too — this only stops the list offering a choice that is never a
	 * choice.
	 */
	$: takers = (doc?.nodes || []).filter((n) => n.serves);
	$: blind = (doc?.nodes || []).filter((n) => !n.serves);

	function refresh() {
		return actions
			.get_fed()
			.then((v) => v.json())
			.then((v) => (doc = v))
			.catch((e) => notifications.addError(refusal(e)));
	}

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
		// Its own timer id: the shared one is the sites search's, and a
		// preview of a pen move should not be cancelled by a keystroke on
		// another page.
		debounce(preview, 400, "fed_flip");
	}

	refresh();
</script>

<Link to={at("/fed")} class="back">← Federation</Link>
<h1>Move a pen</h1>

<div class="container">
	<div class="slice">
		<p>
			A dataset belongs to the box that mints it. Moving it is a
			<b>checkout</b>: you decide, ahead of time, that another box holds
			the pen for a while. Moving it back is a <b>return</b>, and leaves no
			trace in the document.
		</p>
		<p class="hint">
			This is never automatic. Nothing in Talebox takes a pen because a box
			looks down — a machine that guesses wrong here writes two histories
			of the same thing.
		</p>
	</div>

	<div class="slice">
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
					<option value={n.name}
						>{n.name} — {n.tier}, {n.household}</option
					>
				{/each}
			</select>
		</label>
		{#if blind.length}
			<p class="hint">
				Not listed: {blind.map((n) => n.name).join(", ")} — blind
				holders. They keep copies and verify every byte, but they hold no
				key to unseal them, so they can't serve or take writes. Owning is
				both of those.
			</p>
		{/if}
	</div>

	{#if blocked}
		<div class="slice warn">{blocked}</div>
	{/if}

	{#if plan}
		<div class="slice" class:danger={!plan.deliverable.ok}>
			<h2>What this would do</h2>
			<p>
				<code>{plan.dataset}</code> moves from <code>{plan.from}</code> to
				<code>{plan.to}</code>, at
				<b>epoch {plan.epoch + 1}</b>.
				{#if plan.returning}
					This puts it back with the box that mints its prefix, so the
					exception is deleted rather than replaced.
				{/if}
			</p>
			<p>
				From that signature on, <code>{plan.from}</code> serves reads of it
				and refuses writes. Apps holding it open reconnect to
				<code>{plan.to}</code>.
			</p>

			<h3>Can we tell <code>{plan.from}</code>?</h3>
			<p class:good-text={plan.deliverable.ok} class:bad-text={!plan.deliverable.ok}>
				{plan.deliverable.ok ? "Yes." : "No."}
				{plan.deliverable.why}
			</p>
			<p class="hint">
				This is the only question that matters. A box stops writing when
				it <i>reads</i> the new document, not when we sign it — so a flip
				we can't hand over is two boxes taking writes for the same thing.
				The server refuses that outright; this page can't talk it round.
			</p>

			{#if !plan.deliverable.ok}
				<div class="attestation">
					<p>
						<b>This is the dangerous one.</b> Taking a pen from a box
						that never learns it lost it means both of them accept
						writes, and the two histories only meet later — as
						conflicts, if you're lucky.
					</p>
					<p>
						Flipping away from a box that is genuinely <b>dead</b> can't
						split a brain that isn't there. Flipping away from one that
						is merely <b>asleep</b> — unplugged, rebooting, on the wrong
						side of a dropped link — can, and will.
					</p>
					<p>
						Only continue if you know <code>{plan.from}</code> is not
						coming back. Type its name to say so:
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
</div>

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
					You have attested that <code>{plan.from}</code> is dead. It will
					not be told. If it comes back, it fences itself, demotes, and
					replays its divergent tail as conflict copies — nothing is lost
					silently, but somebody has to sort it out.
				</p>
			{/if}
		</div>
	</Confirm>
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
	.about {
		max-width: 32em;
	}
	.warn {
		border-left: 4px solid var(--tone-warn);
	}
	.danger {
		border-left: 4px solid var(--tone-bad);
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
