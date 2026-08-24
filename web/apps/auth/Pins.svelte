<script>
	/**
	 * **Pins** — extra copies, decided by a human, and the fourth thing on this
	 * island that signs the placement document.
	 *
	 * It was the laggard (docs/ui/auth.md, "Pins — the laggard"): a bare Save
	 * that signed epoch+1 with no plan, no confirm and no map — the one click
	 * in the family that outran its own consequences. It now speaks the same
	 * sentence as its siblings:
	 *
	 *   state → intent → a **plan the server computed** (`dry_run`, so the
	 *   caption and the act are one code path) → the map morphs into the after
	 *   → a confirm that restates what is about to be signed.
	 *
	 * **One list, not two.** What is pinned today and what you are about to pin
	 * used to sit on one screen with an `<hr>` between them — two truths a
	 * reader had to diff. The list you edit *is* the list; saying what changed
	 * about it is the plan's job, not the reader's.
	 */
	import { Link } from "routing";
	import { at } from "./base";
	import Confirm from "@comps/Confirm.svelte";
	import FedMap from "@comps/FedMap.svelte";
	import { notifications } from "@stores/notifications";
	import { with_pins } from "@utils/fed_map";
	import { debounce } from "@utils/timeout";
	import { actions, refusal } from "./store";

	let doc;
	/** Who the document says may sign — the save below happens there. */
	$: signers = (doc?.nodes || []).filter((n) => n.tier === "root");
	/** Node name → the pin list being edited, before anything is signed. */
	let edits = {};
	/** Node name → what the server says saving that list would do. */
	let plans = {};
	/** Node name → why the server won't even plan it. */
	let blocked = {};
	/** The node whose confirm is up. */
	let confirming;
	/** The map's morph. Off until a plan lands, then it settles. */
	let showing = false;

	function refresh() {
		return actions
			.get_fed()
			.then((v) => v.json())
			.then((v) => {
				doc = v;
				edits = Object.fromEntries(
					(v.nodes || []).map((n) => [
						n.name,
						n.pins.map((p) => ({ dataset: p.dataset, closure: p.closure })),
					]),
				);
				plans = {};
				blocked = {};
			})
			.catch((e) => notifications.addError(refusal(e)));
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
				setTimeout(() => (showing = true), 60);
			})
			.catch((e) => {
				plans = { ...plans, [name]: undefined };
				blocked = { ...blocked, [name]: refusal(e) };
			});
	}

	/**
	 * A keystroke: re-derive, then ask again once the typing stops. One timer
	 * per node, so previewing the shed's pins isn't cancelled by an edit to
	 * the cousin's.
	 */
	function touched(name) {
		edits = edits;
		showing = false;
		debounce(() => preview(name), 400, `pins_${name}`);
	}

	function add(name) {
		edits[name] = [...(edits[name] || []), { dataset: "", closure: true }];
		touched(name);
	}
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
	 *
	 * Falls back to the doc's own reading until a plan lands: both come from
	 * the same `PinView`, so an untouched row is already telling the truth and
	 * this page doesn't have to spend a request per box to find that out.
	 */
	const verdict = (plan, node, dataset) =>
		[
			...(plan?.adding ?? []),
			...(plan?.keeping ?? []),
			...(plan ? [] : node.pins),
		].find((p) => p.dataset === dataset.trim());
	/** The after, from the plan the server answered with — never guessed here. */
	const after = (plan) => [...(plan?.keeping ?? []), ...(plan?.adding ?? [])];

	refresh();
</script>

<!-- Starts past the gear's corner — the notch discipline, docs/ui/chrome.md. -->
<h1 class="notch-clear">Pins</h1>

<div class="container">
	<div class="slice">
		<p>
			A pin tells one box to keep its own copy of a dataset, on top of
			wherever the copies would normally land. It is how a Pi goes camping
			with the photo album in it.
		</p>
		<p>
			<b>Pins are always extra copies, and never count toward safety.</b> A
			pinned copy on a box that drives away is a copy that drives away, so
			the pool keeps placing the real ones as if the pin weren't there.
		</p>
		<p class="hint">
			<b>Closure</b> means "and everything this reaches" — the notes, plus
			the photos inside them. Without it you pin the words and none of the
			pictures, which is a campsite with half the album.
		</p>
		<p class="hint">
			This page checks the <i>plan</i>. Whether the bytes have actually
			landed is the scrub's answer, and it arrives with the wire.
		</p>
		<p class="hint">
			Copies, spread and households, in one picture —
			<Link to={at("/fed/how")}>how this family works</Link>.
		</p>
	</div>

	{#if doc?.federated && !doc.holds_root}
		<div class="slice warn">
			<b>The root key isn't on this box.</b>
			<p>
				Saving pins signs the document, and the family root secret isn't
				here. Plan them from here if you like — the click that signs
				happens on
				{signers.map((n) => n.name).join(", ") ||
					"the box that holds it"}.
			</p>
		</div>
	{/if}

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
						<input
							class="border"
							bind:value={pin.dataset}
							on:input={() => touched(node.name)}
							placeholder="lusab/chunk"
						/>
						<label class="row">
							<input
								type="checkbox"
								bind:checked={pin.closure}
								on:change={() => touched(node.name)}
							/>
							closure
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
					<FedMap
						{doc}
						next={with_pins(doc, node.name, after(plan))}
						{showing}
						max="18rem"
						focus={{ nodes: [node.name], households: [] }}
						title="The box whose copies change."
					>
						<code>{node.name}</code> keeps
						{after(plan).length}
						{after(plan).length === 1 ? "dataset" : "datasets"} of its own,
						on top of wherever the copies would land anyway.
					</FedMap>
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
								stops being kept here. The copies the pool places on its
								own are untouched.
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

			<p class="hint">
				Pins move bytes, never a pen. Saving still writes and signs the
				placement document, because that is where placement lives.
			</p>
		</details>
	{/each}

	{#if doc && !doc.federated}
		<div class="slice">
			<p>{doc.why}</p>
			<p class="hint">
				With one box there is nowhere to keep an extra copy that isn't the
				same disk.
				<Link to={at("/fed/invites")}>Inviting your first node</Link> is
				what starts a family.
			</p>
		</div>
	{/if}

	<div class="ceremonies">
		<Link to={at("/fed")}>← Back to the family</Link>
	</div>
</div>

{#if confirming && plans[confirming]}
	{@const plan = plans[confirming]}
	<Confirm action={commit}>
		<h2 style="text-align:center">
			Save <code>{confirming}</code>'s pins?
		</h2>
		<div class="about">
			<p>
				Epoch {plan.epoch + 1}, signed with the family root key — the same
				document that says who is in this family and who holds which pen.
			</p>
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
						being kept there. Nothing is deleted on this click — the box
						stops being told to hold them.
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
	/* A change of subject, not a rule: the plan is a different voice from the
	   list above it. Same seam the mint form uses. */
	.plan {
		margin-top: 1em;
		padding-top: 0.8em;
		border-top: 1px solid color-mix(in oklch, var(--text-main) 8%, transparent);
	}
	.plan.warn {
		border-left: 4px solid var(--tone-warn);
		padding-left: 0.8em;
	}
	.slice.warn {
		border-left: 4px solid var(--tone-warn);
	}
	.ceremonies {
		display: flex;
		gap: 1em;
		flex-wrap: wrap;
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
