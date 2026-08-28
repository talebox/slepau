<script>
	/**
	 * **The family page** — every federation action lives here now.
	 *
	 * The ceremonies used to be four separate pages, each fetching the same
	 * doc, each repeating the solo-box state, the root-key warning and a
	 * trail of cross-links. Now this page fetches the doc once and mounts
	 * each ceremony as a section; the shared furniture appears exactly once,
	 * and the only other federation page is the tutorial (`/fed/how`).
	 */
	import { Link } from "routing";
	import { at } from "./base";
	import { notifications } from "@stores/notifications";
	import { EXAMPLE, hue_of } from "@utils/fed_map";
	import { plural } from "@utils/utils";
	import FedMap from "@comps/FedMap.svelte";
	import { demo } from "@utils/demo";
	import { actions, refusal } from "./store";
	import NodeInvites from "./NodeInvites.svelte";
	import Flip from "./Flip.svelte";
	import Pins from "./Pins.svelte";
	import RootKey from "./RootKey.svelte";

	let doc;
	// A joining node is a human staring at "Waiting for approval…", so the
	// count must not be missable from here. It rides on the doc view rather
	// than a second request: auth rate-limits 2/s per IP, and a page that asks
	// twice for one header is a page that 429s on a slow phone.
	$: waiting = doc?.waiting ?? 0;

	function refresh() {
		// Fiction, for looking at the page (@utils/demo): the federated state
		// on a `dev up` box of one. Dev builds only — in production this is
		// always undefined and the branch folds away.
		const d = demo("fed");
		if (d) {
			doc = d;
			return Promise.resolve();
		}
		return actions
			.get_fed()
			.then((v) => v.json())
			.then((v) => {
				check_shape(v);
				doc = v;
			})
			.catch((e) => notifications.addError(refusal(e)));
	}

	// The app once threw `TypeError: … 'i.length'` from this page — a doc
	// arriving without its arrays, cause still unknown (not version skew,
	// not a failed fetch). Log the body whole, once, so the next sighting
	// names it; the guards below keep the page standing meanwhile.
	let misshapen_logged = false;
	function check_shape(v) {
		if (misshapen_logged || !v?.federated) return;
		if (Array.isArray(v.nodes) && Array.isArray(v.datasets)) return;
		misshapen_logged = true;
		console.error("fed doc arrived misshapen:", JSON.stringify(v));
	}

	// Household then name — households come out contiguous, and the same
	// doc always reads the same way.
	function by_household(nodes) {
		const m = new Map();
		for (const n of [...(nodes ?? [])].sort(
			(a, b) =>
				a.household.localeCompare(b.household) || a.name.localeCompare(b.name),
		))
			m.set(n.household, [...(m.get(n.household) ?? []), n]);
		return [...m.entries()];
	}
	$: all_nodes = Array.isArray(doc?.nodes) ? doc.nodes : [];
	$: households = doc?.federated ? by_household(all_nodes) : [];

	refresh();
</script>

<!-- Starts past the gear's corner — the notch discipline, docs/ui/chrome.md. -->
<h1 class="notch-clear">Federation</h1>

<div class="container">
	{#if doc && !doc.federated}
		<div class="slice plain">
			<h2>Your box is on its own.</h2>
			<p>{doc.why}</p>
			<p class="hint">
				No rush — every family starts as one box. This page gets
				interesting at two.
			</p>
			<!-- The decision is live right here, so this is where the map has
			     to be. Fictional boxes, the real renderer. -->
			<FedMap
				doc={EXAMPLE}
				holds={{ lusab: 1, damuh: 1, tuvok: 1 }}
				tone="ok"
				max="24rem"
				title="A family of three: home, the shed, the cousin's."
			>
				What a family of three could look like.
			</FedMap>
			<p>
				Your photos stay on your boxes. The cousin's holds a copy it
				can't even read — that's what a dark window means.
			</p>
			<p class="hint">
				Inviting your first node starts the family.
				<Link to={at("/fed/how")}>How this family works</Link> has the
				full tour.
			</p>
		</div>

		<details class="slice" open={!!waiting}>
			<summary>
				<b>Invite a node</b>
				{#if waiting}<span class="badge">{waiting} waiting</span>{/if}
			</summary>
			<NodeInvites {doc} {refresh} />
		</details>
	{:else if doc}
		<!-- The map, then the vitals — the one line the page owes you —
		     then the inventory: expand a box for its details. -->
		<div class="slice plain">
			<FedMap doc={doc} max="28rem" />
			<p class="vitals">
				<b>
					{all_nodes.length}
					{all_nodes.length === 1 ? "box" : "boxes"} in {households.length}
					{households.length === 1 ? "household" : "households"}
				</b>
				— every new thing kept in {doc.copies} places across {doc.spread}.
			</p>
			{#each households as [household, nodes] (household)}
				<h3 class="house" style="--h:{hue_of(household)}">{household}</h3>
				{#each nodes as node (node.name)}
					<details class="node">
						<summary>
							<code>{node.name}</code>
							<span class="tier {node.tier}">{node.tier}</span>
							{#if node.is_me}<span class="hint">this box</span>{/if}
							{#if node.mobile}<span class="hint">mobile</span>{/if}
							{#if !node.mobile && node.weight === 0}
								<span class="hint">draining</span>
							{/if}
							<div style="flex-grow:1" />
							{#if !node.mobile && node.weight !== 0}
								<code class="hint">weight {node.weight}</code>
							{/if}
							{#if node.pins?.length}
								<code class="hint">{plural(node.pins.length, "pin", "pins")}</code>
							{/if}
						</summary>
						<!-- Terse on purpose: the chips above name the states, the
						     tutorial explains them. Nobody rereads a paragraph per box. -->
						<dl>
							<dt>Addresses</dt>
							<dd>
								{#if node.addrs?.length}
									{#each node.addrs as addr}<code>{addr}</code>{/each}
								{:else}
									none
								{/if}
							</dd>
							{#if node.pins?.length}
								<dt>Pins</dt>
								<dd>
									{#each node.pins as p (p.dataset)}
										<div class="row">
											<code>{p.dataset}</code>
											{#if !p.complete}<span class="hint">copying…</span>{/if}
										</div>
									{/each}
								</dd>
							{/if}
							<dt>Key</dt>
							<dd><code class="fingerprint">{node.node_pk}</code></dd>
						</dl>
					</details>
				{/each}
			{/each}
		</div>

		<!-- Exceptions speak; health is silent. -->
		{#if !doc.wired}
			<div class="slice warn">
				<b>No wire.</b> A signed document stays on this box until somebody
				carries it over.
			</div>
		{/if}
		{#if !doc.holds_root}
			<div class="slice warn">
				<b>The root key isn't on this box.</b>
				Plan any ceremony from here — the click that signs happens on
				{all_nodes
					.filter((n) => n.tier === "root")
					.map((n) => n.name)
					.join(", ") || "the box that holds it"}.
			</div>
		{/if}

		<!-- The ceremonies. Each one rewrites the placement doc and signs
		     the next epoch. -->
		<details class="slice" open={!!waiting}>
			<summary>
				<b>Invite a node</b>
				{#if waiting}<span class="badge">{waiting} waiting</span>{/if}
			</summary>
			<NodeInvites {doc} {refresh} />
		</details>

		<details class="slice">
			<summary><b>Move a pen</b></summary>
			<Flip {doc} {refresh} />
		</details>

		<details class="slice">
			<summary><b>Pins</b> <span class="hint">extra copies</span></summary>
			<Pins {doc} {refresh} />
		</details>

		<details class="slice">
			<summary><b>Hand over the root key</b></summary>
			<RootKey {doc} {refresh} />
		</details>

		<div class="slice plain">
			<dl>
				<dt>Epoch</dt>
				<dd>
					<code>{doc.epoch}</code> — every ceremony above rewrites the
					signed document and signs the next one.
				</dd>
				<dt>This box</dt>
				<dd>
					{#if doc.me}
						<code>{doc.me}</code> — {doc.my_tier}. Every id it mints
						starts with that quint.
					{:else}
						not named in the document — it reads along and owns
						nothing.
					{/if}
				</dd>
				<dt>Root key</dt>
				<dd>
					<code class="fingerprint">{doc.root}</code>
					<br />
					{#if doc.holds_root}
						<b>The root key is here.</b> This box can sign the next epoch.
					{:else}
						The secret half lives elsewhere — signing happens there,
						not here.
					{/if}
				</dd>
				{#if doc.datasets?.length}
					<dt>Pens moved</dt>
					<dd>
						{#each doc.datasets as d (d.dataset)}
							<div class="row">
								<code>{d.dataset}</code> → <code>{d.owner}</code>
								<span class="hint">
									(minted by <code>{d.default_owner || "nobody"}</code>)
								</span>
							</div>
						{/each}
					</dd>
				{/if}
			</dl>
			<p class="hint">
				<Link to={at("/fed/how")}>How this family works</Link> — boxes,
				households, tiers, pens.
			</p>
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
	}
	.fingerprint {
		word-break: break-all;
		font-size: 0.8em;
	}
	.warn {
		border-left: 4px solid var(--tone-warn);
	}
	.vitals {
		margin-top: 0;
	}
	/* The map is the inventory: a house heading, then a row per box that
	   opens into its details. */
	.house {
		font-style: italic;
		font-weight: normal;
		margin: 0.6em 0 0.2em;
		/* The same hue its plot wears on the map — identity, never state. */
		color: oklch(var(--paint-l, 0.55) 0.08 var(--h, 150));
	}
	details.node {
		margin: 0.15em 0 0.15em 0.8em;
	}
	details.node > summary {
		display: flex;
		align-items: center;
		gap: 0.6em;
		flex-wrap: wrap;
		cursor: pointer;
	}
	details.node > summary::before {
		content: "▸";
		opacity: 0.6;
	}
	details.node[open] > summary::before {
		transform: rotate(90deg);
	}
	details.node[open] {
		margin-bottom: 0.8em;
	}
	details.node > :not(summary) {
		margin-left: 1.2em;
	}
	.badge {
		border-radius: 6px;
		padding: 0.1em 0.5em;
		font-size: 0.8em;
		background: color-mix(in oklab, var(--tone-warn) 40%, transparent);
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
	dl {
		display: grid;
		grid-template-columns: max-content 1fr;
		gap: 0.3em 1em;
		margin: 0;
	}
	dt {
		font-weight: bold;
		opacity: 0.8;
	}
	dd {
		margin: 0;
	}

</style>
