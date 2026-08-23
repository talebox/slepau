<script>
	import { Link, navigate } from "routing";
	import { BASE, at } from "./base";
	import FedMap from "@comps/FedMap.svelte";
	import { notifications } from "@stores/notifications";
	import { EXAMPLE } from "@utils/fed_map";
	import { actions, refusal } from "./store";

	let doc;
	// A joining node is a human staring at "Waiting for approval…", so the
	// count must not be missable from here. It rides on the doc view rather
	// than a second request: auth rate-limits 2/s per IP, and a page that asks
	// twice for one header is a page that 429s on a slow phone.
	$: waiting = doc?.waiting ?? 0;

	function refresh() {
		return actions
			.get_fed()
			.then((v) => v.json())
			.then((v) => (doc = v))
			.catch((e) => notifications.addError(refusal(e)));
	}

	const go = (path) => navigate(at(`/fed/${path}`));

	refresh();
</script>

<!-- Starts past the gear's corner — the notch discipline, docs/ui/chrome.md. -->
<h1 class="notch-clear">Federation</h1>

<div class="container">
	{#if doc && !doc.federated}
		<div class="slice">
			<h2>Your box is on its own.</h2>
			<p>{doc.why}</p>
			<p class="hint">
				That is not a fault. One box on its own owns everything it holds,
				routes everything locally, and needs no document to say so — this
				page only starts having answers once there are two.
			</p>
			<!-- The decision is live right here, so this is where the picture
			     has to be. Fictional boxes, the real renderer. -->
			<FedMap doc={EXAMPLE}>
				What two more boxes would look like: home, the shed, the cousin's.
			</FedMap>
			<p>
				Your photos would live on your boxes. Your cousin's box could hold
				a copy it cannot read — a hollow circle above, keeping a full,
				verified copy of everything and opening none of it.
			</p>
			<button on:click={() => go("invites")}>
				Invite a node{waiting ? ` — ${waiting} waiting` : ""}
			</button>
			<p class="hint">
				Inviting your first node is what starts a family.
				<Link to={at("/fed/how")}>How this family works</Link> says what the
				picture means before you commit to one.
			</p>
		</div>
	{:else if doc}
		<div class="slice">
			<FedMap {doc} title="The boxes in this family, and the households they sit in.">
				{doc.nodes.length}
				{doc.nodes.length === 1 ? "box" : "boxes"}, and every new thing is
				kept in {doc.copies} places across {doc.spread}.
				<Link to={at("/fed/how")}>What this means</Link>
			</FedMap>
		</div>
		<div class="slice">
			<h2>
				Epoch <code>{doc.epoch}</code>
			</h2>
			<p>
				One signed file decides who is in this family, who holds which
				pen, and where copies go. Every ceremony below rewrites it and
				signs the next epoch with the family root key. Nothing here
				happens on its own.
			</p>
			<dl>
				<dt>This box</dt>
				<dd>
					{#if doc.me}
						<code>{doc.me}</code> — {doc.my_tier}. Every id it mints
						starts with that quint.
					{:else}
						not named in this document. It verifies the doc and owns
						nothing in it.
					{/if}
				</dd>
				<dt>Root key</dt>
				<dd>
					<code class="fingerprint">{doc.root}</code>
					<br />
					{#if doc.holds_root}
						<b>The root key is here.</b> This box can sign the next epoch.
					{:else}
						The secret half is not on this box, so nothing on this page
						can be signed from here.
					{/if}
				</dd>
				<dt>Wire</dt>
				<dd>
					{#if doc.wired}
						up — a new document goes out to the other boxes on the
						click that signs it. Whether a particular box is there to
						take it is a separate question, and only the flip page
						has to answer it.
					{:else}
						not connected. A signed document stays on this box until
						somebody carries it, which is why flips need a death
						attestation below.
					{/if}
				</dd>
				<dt>Copies</dt>
				<dd>
					{doc.copies} across {doc.spread} —
					<Link to={at("/fed/how")}>what that buys you</Link>
				</dd>
			</dl>
		</div>

		<div class="ceremonies">
			<button on:click={() => go("invites")}>
				Invite a node{waiting ? ` — ${waiting} waiting` : ""}
			</button>
			<button on:click={() => go("flip")}>Move a pen</button>
			<button on:click={() => go("pins")}>Pin copies</button>
			<button on:click={() => go("root")}>Hand over the root key</button>
		</div>

		<div class="slices">
			{#each doc.nodes as node (node.name)}
				<details class="slice">
					<summary>
						<code>{node.name}</code>
						<span class="tier {node.tier}">{node.tier}</span>
						<span class="hint">{node.household}</span>
						<div style="flex-grow:1" />
						{#if node.is_me}<span class="hint">this box</span>{/if}
						{#if node.mobile}<span class="hint">mobile</span>{/if}
						<code>{node.pins.length} pins</code>
					</summary>
					<p>
						{#if node.serves}
							Holds the family key, so it can hand a browser a photo.
						{:else}
							Holds ciphertext only. It keeps bytes safe and can read
							none of them.
						{/if}
					</p>
					<dl>
						<dt>Addresses</dt>
						<dd>
							{#if node.addrs.length}
								{#each node.addrs as addr}<code>{addr}</code>{/each}
							{:else}
								none — it dials us, we can't dial it.
							{/if}
						</dd>
						<dt>Share</dt>
						<dd>
							{#if node.mobile}
								mobile: its pins hold copies, but none of them count
								toward safety. It drives away.
							{:else if node.weight === 0}
								draining: keeps what it has, takes nothing new.
							{:else}
								weight {node.weight}
							{/if}
						</dd>
						<dt>Key</dt>
						<dd><code class="fingerprint">{node.node_pk}</code></dd>
					</dl>
					{#each node.pins as pin}
						<div class="pin row">
							<span class:bad-text={!pin.complete}
								>{pin.complete ? "✓" : "⚠"}</span
							>
							<code>{pin.dataset}</code>
							<span class="hint">{pin.why}</span>
						</div>
					{/each}
				</details>
			{/each}
		</div>

		<div class="slice">
			<b>Who holds which pen</b>
			<p class="hint">
				Nodes own what they mint, so this list is only the exceptions. An
				empty one is the healthy case.
			</p>
			{#each doc.datasets as d (d.dataset)}
				<div class="row">
					<code>{d.dataset}</code> → <code>{d.owner}</code>
					<span class="hint">
						(minted by <code>{d.default_owner || "nobody"}</code>)
					</span>
				</div>
			{:else}
				<div class="hint">No exceptions. Everything is where it was made.</div>
			{/each}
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
	.bad-text {
		color: var(--tone-warn);
	}
	.row {
		display: flex;
		align-items: center;
		gap: 0.6em;
		flex-wrap: wrap;
	}
	.pin {
		margin-block: 0.3em;
	}
	.fingerprint {
		word-break: break-all;
		font-size: 0.8em;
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
	.ceremonies {
		display: flex;
		gap: 1em;
		flex-wrap: wrap;
	}
</style>
