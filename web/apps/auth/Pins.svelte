<script>
	import { Link } from "routing";
	import { at } from "./base";
	import { notifications } from "@stores/notifications";
	import { actions, refusal } from "./store";

	let doc;
	/** Node name -> the pin list being edited, before it is signed. */
	let edits = {};

	function refresh() {
		return actions
			.get_fed()
			.then((v) => v.json())
			.then((v) => {
				doc = v;
				edits = Object.fromEntries(
					(v.nodes || []).map((n) => [
						n.name,
						n.pins.map((p) => ({
							dataset: p.dataset,
							closure: p.closure,
						})),
					]),
				);
			})
			.catch((e) => notifications.addError(refusal(e)));
	}

	function add(name) {
		edits[name] = [...edits[name], { dataset: "", closure: true }];
	}
	function drop(name, i) {
		edits[name] = edits[name].filter((_, j) => j !== i);
	}
	function save(name) {
		const pins = edits[name].filter((p) => p.dataset.trim());
		actions
			.set_pins(
				name,
				pins.map((p) => ({ dataset: p.dataset.trim(), closure: p.closure })),
			)
			.then((v) => v.json())
			.then((epoch) => {
				notifications.add(`${name}'s pins saved — document epoch ${epoch}.`);
				return refresh();
			})
			.catch((e) => notifications.addError(refusal(e)));
	}

	refresh();
</script>

<Link to={at("/fed")} class="back">← Federation</Link>
<h1>Pins</h1>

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
	</div>

	{#each doc?.nodes || [] as node (node.name)}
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

			{#each node.pins as pin}
				<div class="row">
					<span class:warn-text={!pin.complete}
						>{pin.complete ? "✓" : "⚠"}</span
					>
					<code>{pin.dataset}</code>
					<span class="hint">{pin.why}</span>
				</div>
			{:else}
				<div class="hint">Nothing pinned here.</div>
			{/each}

			<hr />

			{#each edits[node.name] || [] as pin, i}
				<div class="row">
					<input
						class="border"
						bind:value={pin.dataset}
						placeholder="lusab/chunk"
					/>
					<label class="row">
						<input type="checkbox" bind:checked={pin.closure} />
						closure
					</label>
					<button class="bad" on:click={() => drop(node.name, i)}>–</button>
				</div>
			{/each}
			<div class="row">
				<button on:click={() => add(node.name)}>Add a pin</button>
				<div style="flex-grow:1" />
				<button class="good" on:click={() => save(node.name)}>
					Save — signs epoch {doc.epoch + 1}
				</button>
			</div>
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
			</p>
		</div>
	{/if}
</div>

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
	.row {
		display: flex;
		align-items: center;
		gap: 0.6em;
		flex-wrap: wrap;
		margin-block: 0.3em;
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
	.warn-text {
		color: var(--tone-warn);
	}
</style>
