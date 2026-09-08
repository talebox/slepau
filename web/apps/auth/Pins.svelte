<script>
	/**
	 * **Pins** — extra copies, decided by a human; one section of the
	 * family page. The doc arrives as a prop, the plan comes from the
	 * server (`dry_run`, so the caption and the act are one code path),
	 * and the confirm restates what is about to be signed.
	 *
	 * **One list, not two.** The list you edit *is* the list; saying what
	 * changed about it is the plan's job, not the reader's.
	 */
	import Confirm from "@comps/Confirm.svelte";
	import DatasetPick from "./DatasetPick.svelte";
	import { notifications } from "@stores/notifications";
	import { debounce } from "@utils/timeout";
	import { actions, refusal } from "./store";

	/** The doc in force, from the family page. */
	export let doc;
	/** Re-reads it after a signature. */
	export let refresh;

	/** Node name → the pin list being edited, before anything is signed. */
	let edits = {};
	/** Node name → what the server says saving that list would do. */
	let plans = {};
	/** Node name → why the server won't even plan it. */
	let blocked = {};
	/** The node whose confirm is up. */
	let confirming;

	// Re-seed the edit lists whenever a fresh doc lands.
	$: seed(doc);
	function seed(v) {
		edits = Object.fromEntries(
			(v?.nodes || []).map((n) => [
				n.name,
				n.pins.map((p) => ({ dataset: p.dataset, closure: p.closure })),
			]),
		);
		plans = {};
		blocked = {};
	}

	/** The list as it would be posted: blank rows are somebody still typing. */
	const wanted = (name) =>
		(edits[name] || [])
			.filter((p) => p.dataset.trim())
			.map((p) => ({ dataset: p.dataset.trim(), closure: p.closure }));

	/** Asks the server what saving this list would do, without doing it. */
	function preview(name) {
		actions
			.set_pins(name, { pins: wanted(name), dry_run: true })
			.then((v) => v.json())
			.then((v) => {
				plans = { ...plans, [name]: v };
				blocked = { ...blocked, [name]: undefined };
			})
			.catch((e) => {
				plans = { ...plans, [name]: undefined };
				blocked = { ...blocked, [name]: refusal(e) };
			});
	}

	/**
	 * A keystroke: re-derive, then ask again once the typing stops. One
	 * timer per node, so previewing the shed's pins isn't cancelled by an
	 * edit to the cousin's.
	 */
	function touched(name) {
		edits = edits;
		debounce(() => preview(name), 400, `pins_${name}`);
	}

	function add(name) {
		edits[name] = [...(edits[name] || []), { dataset: "", closure: true }];
		touched(name);
	}

	/** What this node's other rows already pin, so the picker won't offer it twice. */
	const taken = (rows, i) =>
		(rows || []).filter((_, j) => j !== i).map((p) => p.dataset);
	function drop(name, i) {
		edits[name] = edits[name].filter((_, j) => j !== i);
		touched(name);
	}

	function commit(yes) {
		const name = confirming;
		confirming = undefined;
		if (!yes || !name) return;
		actions
			.set_pins(name, { pins: wanted(name), dry_run: false })
			.then((v) => v.json())
			.then((plan) => {
				notifications.add(
					`${name}'s pins saved — placement document epoch ${plan.epoch}.`,
				);
				return refresh();
			})
			.catch((e) => notifications.addError(refusal(e)));
	}

	/**
	 * What the plan says about one row, so the row can say it in place.
	 * Falls back to the doc's own reading until a plan lands.
	 */
	const verdict = (plan, node, dataset) =>
		[
			...(plan?.adding ?? []),
			...(plan?.keeping ?? []),
			...(plan ? [] : node.pins),
		].find((p) => p.dataset === dataset.trim());
	const after = (plan) => [...(plan?.keeping ?? []), ...(plan?.adding ?? [])];
</script>

<p>
	A pin tells one box to keep its own copy of a dataset — how a Pi goes
	camping with the photo album in it.
</p>
<p>
	<b>Pins are extra copies, and never count toward safety.</b> A copy
	that can drive away is not the copy keeping you safe.
</p>
<p class="hint">
	<b>Closure</b> means "and everything this reaches" — the notes plus
	the photos inside them. Without it: the words, none of the pictures.
</p>

{#each doc?.nodes || [] as node (node.name)}
	{@const plan = plans[node.name]}
	<details class="slice">
		<summary>
			<code>{node.name}</code>
			<span class="hint">{node.tier}, {node.household}</span>
			{#if node.mobile}<span class="badge">travels</span>{/if}
			<div style="flex-grow:1" />
			<code>{node.pins.length} pins</code>
			{#if node.pins.some((p) => !p.complete)}
				<span class="badge warn">incomplete</span>
			{/if}
		</summary>

		<!-- The one list. What is pinned today, being edited in place. -->
		{#each edits[node.name] || [] as pin, i}
			{@const said = verdict(plan, node, pin.dataset)}
			<div class="pin">
				<div class="row">
					<!-- Over what is not already on this node's list, so the row
					     lands valid (docs/auth_super.md, §12). -->
					<DatasetPick
						known={doc?.known}
						nodes={doc?.nodes}
						bind:value={pin.dataset}
						exclude={taken(edits[node.name], i)}
						placeholder="pick one…"
						on:change={() => touched(node.name)}
					/>
					<label class="row">
						<input
							type="checkbox"
							bind:checked={pin.closure}
							on:change={() => touched(node.name)}
						/>
						and what it reaches
					</label>
					<button class="bad" on:click={() => drop(node.name, i)}>–</button>
				</div>
				{#if said}
					<div class="row hint">
						<span class:warn-text={!said.complete}
							>{said.complete ? "✓" : "⚠"}</span
						>
						<span>{said.why}</span>
					</div>
				{/if}
			</div>
		{:else}
			<div class="hint">Nothing pinned here.</div>
		{/each}

		<div class="row">
			<button on:click={() => add(node.name)}>Add a pin</button>
		</div>

		{#if blocked[node.name]}
			<div class="plan warn">{blocked[node.name]}</div>
		{:else if plan?.changed}
			<div class="plan">
				<h3>What this would do</h3>
				<p>
					<code>{node.name}</code> keeps
					{after(plan).length}
					{after(plan).length === 1 ? "dataset" : "datasets"} of its own,
					on top of wherever the copies would land anyway.
				</p>
				{#each plan.adding as p}
					<div class="row">
						<span class="good-text">+</span>
						<code>{p.dataset}</code>
						<span class="hint">gains a copy here. {p.why}</span>
					</div>
				{/each}
				{#each plan.dropping as p}
					<div class="row">
						<span class="warn-text">–</span>
						<code>{p.dataset}</code>
						<span class="hint">
							stops being kept here — the pool's own copies are
							untouched.
						</span>
					</div>
				{/each}
				<button class="good" on:click={() => (confirming = node.name)}>
					Save — signs epoch {plan.epoch + 1}
				</button>
			</div>
		{:else if plan}
			<p class="hint">
				Nothing to save — this is what the document already says.
			</p>
		{/if}
	</details>
{/each}

{#if confirming && plans[confirming]}
	{@const plan = plans[confirming]}
	<Confirm action={commit}>
		<h2 style="text-align:center">
			Save <code>{confirming}</code>'s pins?
		</h2>
		<div class="about">
			<p>Epoch {plan.epoch + 1}, signed with the family root key.</p>
			<ul>
				{#if plan.adding.length}
					<li>
						{plan.adding.length}
						{plan.adding.length === 1 ? "dataset gains" : "datasets gain"} a
						copy on <code>{confirming}</code>.
					</li>
				{/if}
				{#if plan.dropping.length}
					<li>
						{plan.dropping.length}
						{plan.dropping.length === 1 ? "dataset stops" : "datasets stop"}
						being kept there — nothing is deleted, the box just stops
						being told to hold them.
					</li>
				{/if}
			</ul>
			<p class="hint">
				No pen moves, and none of these copies counts toward safety.
			</p>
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
	.row {
		display: flex;
		align-items: center;
		gap: 0.6em;
		flex-wrap: wrap;
		margin-block: 0.3em;
	}
	.pin {
		margin-block: 0.5em;
	}
	details.slice {
		margin-block: 0.8em;
	}
	/* A change of subject, not a rule: the plan is a different voice from
	   the list above it. Same seam the mint form uses. */
	.plan {
		margin-top: 1em;
		padding-top: 0.8em;
		border-top: 1px solid color-mix(in oklch, var(--text-main) 8%, transparent);
	}
	.plan.warn {
		border-left: 4px solid var(--tone-warn);
		padding-left: 0.8em;
	}
	.plan h3 {
		margin-top: 0;
	}
	.badge {
		border-radius: 6px;
		padding: 0.1em 0.5em;
		font-size: 0.8em;
		background: #8884;
	}
	.badge.warn {
		background: color-mix(in oklab, var(--tone-warn) 25%, transparent);
	}
	.good-text {
		color: var(--tone-ok);
	}
	.warn-text {
		color: var(--tone-warn);
	}
</style>
