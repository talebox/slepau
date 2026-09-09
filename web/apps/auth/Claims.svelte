<script>
	/**
	 * **Every claim is a control; nothing is typed** (docs/auth_super.md, §11).
	 *
	 * One editor, in all four places a claim is drawn: a person's record, the
	 * household's defaults, an invite (twice) and the member's own room. It
	 * used to be three, and they had drifted — only `Users.svelte` ever grew
	 * the `home` picker, and the other two were still a key box, a value box
	 * and an "Add" that asked a human to know JSON.
	 *
	 * **Nothing here knows a claim by name.** `claims_shape` — the flattened
	 * `config/claims.toml`, riding the answers these screens already fetch —
	 * says what the claims are, which control each one wants and what its
	 * resting word is; this draws that, in the order the table sent. A claim
	 * added to the TOML shows up here on its own, and a claim nobody reads
	 * has no control because it has no meaning.
	 *
	 * The record's map only gains a key where a control was *turned*: every
	 * control starts in its resting state — `stays local`, `no limit`, every
	 * tool on, every grant off — and `×` puts it back. That is what keeps a
	 * person's claims empty until somebody meant something.
	 *
	 * The pure half — decode, the resting rule, the sentence — is
	 * `claims.js`, so `node --test` can run what a person reads.
	 */
	import { createEventDispatcher } from "svelte";
	import Size from "./Size.svelte";
	import { SIZES } from "./store";
	import { bytes_to_pretty } from "@utils/utils";
	import {
		all_by_default,
		chosen,
		decode,
		effective,
		for_everyone,
		is_set,
		offerable,
		option_names,
		origin,
		said,
		strangers,
		toggle,
		words,
	} from "./claims.js";

	/** The table, as the door flattened it onto its answer. */
	export let shape = [];
	/** The record's claims. Bound: this writes keys into it and takes them out. */
	export let claims = {};
	/**
	 * The household's, for layering — `everyone.claims`. Undefined where the
	 * screen has no way to know them, and then a control says `set` or its
	 * resting word and never `everyone gets this`.
	 */
	export let defaults = undefined;
	/** Whose record this is, so a turned control can say `set for nina`. */
	export let whose = "";
	/** These *are* the household's defaults — everyone's, not a person's. */
	export let household = false;
	/** Look, don't touch: the member's own room, and an invite already minted. */
	export let readonly = false;
	/** `DocView.nodes`, for the one control that picks a box. */
	export let nodes = [];
	/**
	 * The box's own list, per claim — `{ tools: [...] }`. A tool the box has
	 * turned off is off here too (tavla asks box ∩ person), so it draws
	 * disabled and says so. Empty where the screen can't know the ceiling.
	 */
	export let ceiling = {};

	const dispatch = createEventDispatcher();

	/**
	 * The household's defaults are everyone's *allowances*; a default photo
	 * or birthday would be a fact about nobody — and `tools` and `caps` are a
	 * person's (`everyone = false` in the table), so the settings page keeps
	 * exactly one tools list: the box's own.
	 */
	$: drawn = household ? for_everyone(shape, claims) : (shape ?? []);
	$: unknown = strangers(shape, claims);

	/** Bumped when a value changes from outside a control, so `Size` remounts. */
	let nonce = 0;

	/** The last tap that couldn't be honoured, and why. */
	let refused = "";

	// ── writing ───────────────────────────────────────────────────────────
	function put(name, value) {
		refused = "";
		claims = { ...claims, [name]: value };
		dispatch("change", claims);
	}
	function drop(name) {
		refused = "";
		const next = { ...claims };
		delete next[name];
		claims = next;
		dispatch("change", claims);
		nonce++;
	}

	// ── the node picker ───────────────────────────────────────────────────
	/** An `<optgroup>` per household, in the order the doc listed the boxes. */
	$: houses = (nodes ?? []).reduce((acc, n) => {
		const g = acc.find((g) => g.household === n.household);
		if (g) g.items.push(n);
		else acc.push({ household: n.household, items: [n] });
		return acc;
	}, []);
	/**
	 * A name the doc no longer lists is still this member's home — dropping
	 * it from the list would rewrite it behind the admin's back.
	 */
	const orphan = (v, nodes) =>
		v && !(nodes ?? []).some((n) => n.name === v) ? v : "";

	// ── sizes ─────────────────────────────────────────────────────────────
	// `Size` is bound to, not dispatched from, so a local per claim holds what
	// it writes. Seeded from what is in force, and re-seeded only when the
	// table or the nonce changes — never on every keystroke of a sibling.
	let sizes = {};
	$: seed(drawn, nonce);
	function seed(list, _n) {
		const next = {};
		for (const c of list ?? [])
			if (c.kind === "bytes")
				next[c.name] = decode("bytes", effective(c.name, claims, defaults)) ?? 0;
		sizes = next;
	}
	$: push(sizes);
	function push(map) {
		for (const [name, v] of Object.entries(map ?? {})) {
			const now = decode("bytes", effective(name, claims, defaults)) ?? 0;
			// Zero is a real answer, not an absence: an admin saying *no limit*
			// over a household that says 5 GB has said something.
			if (v !== now) put(name, v);
		}
	}

	// ── set_of ────────────────────────────────────────────────────────────
	function tap(claim, option, e) {
		const next = toggle(claim, effective(claim.name, claims, defaults), option, ceiling);
		if (next === undefined) {
			// An empty list reads as *all of them*, so there is no way to say
			// none — the same guard the box's own tools knob has.
			e.target.checked = true;
			refused = `Empty means ${claim.resting}, so at least one stays on.`;
			return;
		}
		if (next === null) drop(claim.name);
		else put(claim.name, next);
	}
</script>

{#each drawn as claim (claim.name + "#" + nonce)}
	{@const from = origin(claim.name, claims, defaults)}
	{@const value = effective(claim.name, claims, defaults)}
	<div class="claim">
		<div class="head">
			<span class="title">{claim.title}</span>
			{#if claim.who === "member"}
				<span class="state grey">{readonly ? "yours" : "their own"}</span>
			{:else if readonly}
				<!-- A receipt, not a control: where the value came from is the
				     admin's question, and this is the member's own room. -->
			{:else if from === "set"}
				<span class="state set"
					>{whose ? `set for ${whose}` : "set"}</span
				>
				{#if !readonly}
					<button
						class="undo"
						title={is_set(defaults, claim.name)
							? "Back to the household's"
							: "Back to " + claim.resting}
						on:click={() => drop(claim.name)}>×</button
					>
				{/if}
			{:else if from === "everyone"}
				<span class="state grey">everyone gets this</span>
			{:else}
				<span class="state grey">{claim.resting}</span>
			{/if}
		</div>

		<p class="hint">{claim.sentence}</p>

		{#if claim.who === "member"}
			<!-- Theirs, on their own Account. An admin reads it and nothing more. -->
			<div class="row">
				<code>{decode("text", value) || claim.resting || "not set"}</code>
			</div>
		{:else if claim.kind === "node"}
			<select
				class="border"
				disabled={readonly}
				value={decode("node", value) ?? ""}
				on:change={(e) =>
					e.target.value ? put(claim.name, e.target.value) : drop(claim.name)}
			>
				<option value="">{claim.resting}</option>
				{#each houses as house (house.household)}
					<optgroup label={house.household}>
						{#each house.items as node (node.name)}
							<option value={node.name}
								>{node.name}{node.is_me ? " — this box" : ""}</option
							>
						{/each}
					</optgroup>
				{/each}
				{#if orphan(decode("node", value), nodes)}
					<option value={decode("node", value)}
						>{decode("node", value)}</option
					>
				{/if}
			</select>
			{#if !(nodes ?? []).length && !readonly}
				<p class="hint">One box, so everything stays local.</p>
			{/if}
		{:else if claim.kind === "bytes"}
			{#if readonly}
				<div class="row">
					<code
						>{decode("bytes", value)
							? bytes_to_pretty(decode("bytes", value))
							: claim.resting}</code
					>
				</div>
			{:else}
				<Size bind:value={sizes[claim.name]} presets={SIZES} custom />
			{/if}
		{:else if claim.kind === "set_of"}
			{@const allowed = offerable(claim, ceiling)}
			{@const on = chosen(claim, value, ceiling)}
			{#each claim.options ?? [] as o (o.name)}
				<label class="choice" class:capped={!allowed.includes(o.name)}>
					<input
						type="checkbox"
						disabled={readonly || !allowed.includes(o.name)}
						checked={allowed.includes(o.name) && on.includes(o.name)}
						on:change={(e) => tap(claim, o.name, e)}
					/>
					<span>
						<b>{words(o.name)}</b>{#if o.sentence}&nbsp;— {o.sentence}{/if}
						{#if !allowed.includes(o.name)}
							<span class="state grey">off for the whole box</span>
						{/if}
					</span>
				</label>
			{/each}
			{#if all_by_default(claim) && option_names(claim).length && !option_names(claim).some((o) => !on.includes(o))}
				<p class="hint">Every one of them, which is {claim.resting}.</p>
			{/if}
		{:else}
			<div class="row"><code>{said(value)}</code></div>
		{/if}
	</div>
{/each}

{#if refused}
	<p class="hint warn">{refused}</p>
{/if}

<!-- Anything the table doesn't name: a service's business, shown as it is and
     removable, never addable from a screen. The map stays open for services,
     not for keyboards. -->
{#each unknown as name (name)}
	<div class="claim stranger">
		<div class="head">
			<code>{name}</code>
			<span class="said">{said(claims[name])}</span>
			{#if !readonly}
				<button class="undo" title="Take it off" on:click={() => drop(name)}
					>×</button
				>
			{/if}
		</div>
	</div>
{/each}

{#if !drawn.length && !unknown.length}
	<p class="hint">Nothing to turn here.</p>
{/if}

<style>
	.claim {
		display: flex;
		flex-flow: column;
		gap: 0.4em;
		padding: 0.6em 0;
	}
	.claim + .claim {
		border-top: 1px solid color-mix(in oklch, var(--text-main) 8%, transparent);
	}
	.head {
		display: flex;
		flex-flow: row;
		flex-wrap: wrap;
		gap: 0.5em;
		align-items: baseline;
	}
	.title {
		font-weight: bold;
	}
	.state {
		font-size: 0.8em;
		opacity: 0.8;
	}
	.state.grey {
		opacity: 0.45;
	}
	.state.set {
		color: var(--links);
	}
	button.undo {
		margin: 0;
		padding: 0 0.4em;
		line-height: 1;
		background: transparent;
		outline: 1px solid var(--border);
	}
	.hint {
		font-size: 0.85em;
		opacity: 0.75;
		margin: 0;
		max-width: 44em;
	}
	.hint.warn {
		opacity: 1;
		color: var(--tone-warn, orange);
	}
	.row {
		display: flex;
		flex-flow: row;
		gap: 0.5em;
		align-items: center;
	}
	.choice {
		display: flex;
		flex-flow: row;
		gap: 0.6em;
		align-items: baseline;
		margin: 0;
	}
	/* A tool the box has off: still shown, so nobody wonders where it went. */
	.choice.capped {
		opacity: 0.5;
	}
	.said {
		opacity: 0.7;
		font-size: 0.9em;
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	select {
		min-width: 12em;
	}
</style>
