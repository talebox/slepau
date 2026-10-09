<script>
	/**
	 * The federation playground — the family map, with its doc on knobs.
	 *
	 * Same two rules as every room: it mounts the **real component**
	 * (`@comps/FedMap.svelte`), and what the knobs build is the **real
	 * input** — a doc shaped exactly like `GET /auth/fed`, so whatever
	 * reads well here reads well on the family page, and a layout bug
	 * found here is a layout bug fixed for everyone.
	 *
	 * The one extra trick is the morph: **pin** the doc as it stands,
	 * keep editing, and flip between the two — the same `next`/`showing`
	 * mechanism every ceremony preview uses, driven by hand.
	 */
	import FedMap from "@comps/FedMap.svelte";
	import { EXAMPLE, EXAMPLE_MOBILE } from "@utils/fed_map";

	const KEY = "fed-playground";

	const row = (n = {}) => ({
		name: "babab",
		household: "home",
		tier: "member",
		weight: 1,
		mobile: false,
		is_me: false,
		/** copies of the thing under discussion: "" = not mentioned, 0 = socket */
		copies: "",
		focus: false,
		...n,
	});
	const from_doc = (doc) =>
		doc.nodes.map(({ name, household, tier, weight, mobile, is_me }) =>
			row({ name, household, tier, weight, mobile, is_me }),
		);

	const DEFAULTS = () => ({ rows: from_doc(EXAMPLE_MOBILE), tone: "", max: 26 });

	let k = DEFAULTS();
	try {
		const s = JSON.parse(localStorage.getItem(KEY));
		if (s?.rows?.length) k = { ...DEFAULTS(), ...s };
	} catch {}
	$: localStorage.setItem(KEY, JSON.stringify(k));

	// A bound field changing inside the array is invisible to Svelte —
	// the inputs poke the whole thing.
	const poke = () => (k = k);

	// The map keys its marks by name, so two rows mid-rename must not both
	// reach it: the first one wins until the name settles.
	$: doc = {
		federated: true,
		nodes: k.rows.filter(
			(r, i) => k.rows.findIndex((q) => q.name === r.name) === i,
		),
	};
	$: holds = k.rows.some((r) => r.copies !== "" && r.copies != null)
		? Object.fromEntries(
				k.rows
					.filter((r) => r.copies !== "" && r.copies != null)
					.map((r) => [r.name, +r.copies]),
			)
		: null;
	$: focus = k.rows.some((r) => r.focus)
		? { nodes: k.rows.filter((r) => r.focus).map((r) => r.name) }
		: null;

	/** The pinned "before". While it stands, the map draws the morph. */
	let pinned = null;
	let after = true;
	const pin = () => {
		pinned = JSON.parse(JSON.stringify(doc));
		after = true;
	};

	/** A fresh quint, for the next box: fiction, so random is fine. */
	const quint = () => {
		const c = "bdfghjklmnprstvz";
		const v = "aiou";
		const p = (s) => s[Math.floor(Math.random() * s.length)];
		return p(c) + p(v) + p(c) + p(v) + p(c);
	};
	const add = () => {
		const house = k.rows[k.rows.length - 1]?.household ?? "home";
		k.rows = [...k.rows, row({ name: quint(), household: house })];
	};
	const drop = (i) => (k.rows = k.rows.filter((_, j) => j !== i));

	const PRESETS = [
		["solo", () => [row({ name: "lusab", tier: "root", is_me: true })]],
		["example", () => from_doc(EXAMPLE)],
		["+ mobile", () => from_doc(EXAMPLE_MOBILE)],
		[
			"big street",
			() => [
				...from_doc(EXAMPLE_MOBILE),
				row({ name: "zopok", household: "the shed", weight: 3 }),
				row({ name: "vituz", household: "the flat", tier: "blind" }),
				row({ name: "ridak", household: "the flat", weight: 0 }),
				row({ name: "mopuh", household: "grandma's", tier: "blind" }),
			],
		],
	];
	const preset = (rows) => {
		k = { ...k, rows: rows() };
		pinned = null;
	};
</script>

<div class="play-room">
	<h1>Fed</h1>
	<p>
		The family map, with its doc on knobs. Build any household you like,
		give a box copies (<code>0</code> draws the socket), pin an epoch and
		flip to watch the morph — the same picture the family page draws.
	</p>

	<!-- The stage: the real renderer, nothing else. -->
	<div class="stage">
		<FedMap
			doc={pinned ?? doc}
			next={pinned ? doc : null}
			showing={after}
			{holds}
			{focus}
			tone={k.tone}
			max="{k.max}rem"
		/>
	</div>

	<div class="row bar">
		<label>
			tone
			<select bind:value={k.tone}>
				<option value="">—</option>
				<option value="ok">ok</option>
				<option value="warn">warn</option>
				<option value="bad">bad</option>
			</select>
		</label>
		<label>
			width
			<input type="range" min="14" max="40" bind:value={k.max} />
			{k.max}rem
		</label>
		<div style="flex-grow:1" />
		{#if pinned}
			<label class="row">
				<input type="checkbox" bind:checked={after} />
				after
			</label>
			<button on:click={() => (pinned = null)}>Unpin</button>
		{:else}
			<button on:click={pin} title="Keep this doc as epoch N, then edit epoch N+1">
				Pin as before
			</button>
		{/if}
	</div>

	<div class="grid">
		<b>box</b>
		<b>household</b>
		<b>tier</b>
		<b>weight</b>
		<b>mobile</b>
		<b>me</b>
		<b>copies</b>
		<b>focus</b>
		<span />
		{#each k.rows as r, i}
			<input class="border" bind:value={r.name} on:input={poke} />
			<input class="border" bind:value={r.household} on:input={poke} />
			<select bind:value={r.tier} on:change={poke}>
				<option>blind</option>
				<option>member</option>
				<option>root</option>
			</select>
			<input
				type="number"
				min="0"
				max="4"
				bind:value={r.weight}
				on:input={poke}
			/>
			<input type="checkbox" bind:checked={r.mobile} on:change={poke} />
			<input type="checkbox" bind:checked={r.is_me} on:change={poke} />
			<input
				type="number"
				min="0"
				max="6"
				placeholder="—"
				bind:value={r.copies}
				on:input={poke}
			/>
			<input type="checkbox" bind:checked={r.focus} on:change={poke} />
			<button class="bad" on:click={() => drop(i)}>–</button>
		{/each}
	</div>

	<div class="row">
		<button on:click={add}>Add a box</button>
		<div style="flex-grow:1" />
		{#each PRESETS as [name, rows]}
			<button on:click={() => preset(rows)}>{name}</button>
		{/each}
	</div>

	<p class="note">
		Weight <code>0</code> is draining (dashed). A mobile box hovers over
		its slot. <code>copies</code> is the one input that isn't the doc —
		blank says nothing, <code>0</code> says "should hold one and doesn't".
		Focus dims everyone else.
	</p>
</div>

<style>
	.stage {
		padding: 1.5em 0.5em;
		border: 1px solid var(--border, #ccc);
		border-radius: 8px;
		margin-block: 1em;
	}
	.row {
		display: flex;
		align-items: center;
		gap: 0.6em;
		flex-wrap: wrap;
	}
	.bar {
		margin-block: 0.8em;
	}
	.grid {
		display: grid;
		grid-template-columns: 7em 9em auto 4em auto auto 4.4em auto auto;
		gap: 0.3em 0.6em;
		align-items: center;
		margin-block: 0.8em;
	}
	.grid b {
		font-size: 0.8em;
		opacity: 0.7;
		font-weight: normal;
	}
	.grid input,
	.grid select,
	.grid button,
	.bar select {
		margin: 0;
		padding: 0.2em 0.4em;
	}
	.grid input[type="checkbox"] {
		justify-self: start;
	}
	label {
		display: flex;
		align-items: center;
		gap: 0.4em;
	}
	.note {
		font-size: 0.85em;
		opacity: 0.75;
	}
</style>
