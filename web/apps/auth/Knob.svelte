<script>
	/**
	 * One setting, drawn by its kind.
	 *
	 * A kind is a control once, everywhere it appears (config/knobs.toml,
	 * docs/auth_super.md §10), so nothing in here knows a knob by name: the
	 * door says what the knob is and which control it wants, and this draws
	 * that. The two things that *are* by name — which taps to offer, and which
	 * toggles are asked about before they go on — live in `store.js`.
	 *
	 * Nothing here dials anything. The outcome line under an address is what
	 * the box's own traffic last found; there is no probe button, and there is
	 * no door to press one against.
	 */
	import { createEventDispatcher } from "svelte";
	import Duration from "./Duration.svelte";
	import Size from "./Size.svelte";
	import Claims from "./Claims.svelte";
	import Confirm from "@comps/Confirm.svelte";
	import PassedSince from "@comps/PassedSince.svelte";
	import { presets_for, GUARDED } from "./store";

	/** The schema row, as the door answered it: kind, sentence, origin, outcome. */
	export let knob;
	/** What this knob would be after Save — seeded from what's in force. */
	export let value;
	/** Has somebody turned it since the page loaded? */
	export let edited = false;
	/**
	 * What the `claims` kind draws with (docs/auth_super.md, §11) — the claims
	 * table off the same answer, the doc's boxes for the one control that
	 * picks one, and the box's own lists that cap a person's.
	 */
	export let claims_shape = [];
	export let nodes = [];
	export let ceiling = {};

	const dispatch = createEventDispatcher();
	/** Say what this would become. The page decides what to do with it. */
	const change = (v) => dispatch("change", v);

	const presets = presets_for(knob);
	const options = knob.options ?? [];
	/** Set if this one is asked about before it goes on — a shell, say. */
	const guard = GUARDED[knob.name];
	/** `…called` continues the row above it: drawn attached, not as a fresh row. */
	const attached = (knob.title ?? "").startsWith("…");
	/**
	 * A claims knob draws no head of its own: its group's title already says
	 * it, and each claim inside carries its own origin and its own × — a
	 * second `default` tag over the whole map reads like a control and turns
	 * nothing (docs/auth_super.md, §10).
	 */
	const headless = knob.kind === "claims";

	// `Duration` and `Size` are bound to, not dispatched from, so a local holds
	// what they write and the page hears about it here.
	let span = knob.kind === "secs" ? value ?? 0 : 0;
	let size = knob.kind === "bytes" ? value ?? 0 : 0;
	$: if (knob.kind === "secs" && span !== value) change(span);
	$: if (knob.kind === "bytes" && size !== value) change(size);

	/**
	 * `90d,12m` → `{daily, monthly}` and back. The grammar lives between this
	 * control and the reader that parses it, and never in front of a person:
	 * the page draws two counts (docs/auth_super.md, §10).
	 */
	const kept = (said) => {
		const out = { daily: 0, monthly: 0 };
		for (const part of String(said ?? "").split(",")) {
			const m = part.trim().match(/^(\d+)([dm])$/);
			if (m) out[m[2] === "d" ? "daily" : "monthly"] = Number(m[1]);
		}
		return out;
	};
	const said = ({ daily, monthly }) => `${daily}d,${monthly}m`;

	/** A secret is write-only: the box says whether it has one, never what. */
	let secret_text = "";
	let clearing = false;

	/** Empty means all of them, so the toggles start all on. */
	const allows = (v, name) => !v?.length || v.includes(name);
	/** …and so there is no way to say *none*. Don't let a tap say it. */
	let all_off = false;

	function toggle_member(name, e) {
		const on = options.map((o) => o.name).filter((o) => allows(value, o));
		const next = on.includes(name)
			? on.filter((o) => o !== name)
			: [...on, name];
		if (!next.length) {
			e.target.checked = true;
			all_off = true;
			return;
		}
		all_off = false;
		change(next);
	}

	/** A guarded toggle stays off until somebody says yes. */
	let asking = false;
	function toggle_flag(e) {
		if (guard && e.target.checked) {
			e.target.checked = false;
			asking = true;
			return;
		}
		change(e.target.checked);
	}

	function type_secret(v) {
		secret_text = v;
		clearing = false;
		change(v);
	}
	function clear_secret() {
		secret_text = "";
		clearing = true;
		change("");
	}

	const count_of = (v) => Math.max(0, Math.round(Number(v) || 0));
</script>

<div class="knob" class:attached>
	{#if !headless}
		<div class="head">
			<span class="title">{knob.title}</span>
			{#if knob.origin?.from === "set"}
				<span class="state set">set here</span>
				<button
					class="undo"
					title="Back to default"
					on:click={() => dispatch("default")}>×</button
				>
			{:else if knob.origin?.from === "env"}
				<span class="state">from the box's config</span>
			{:else}
				<span class="state grey">default</span>
			{/if}
			{#if edited}<span class="state unsaved">unsaved</span>{/if}
		</div>
	{/if}

	{#if knob.sentence}<p class="hint">{knob.sentence}</p>{/if}

	{#if knob.kind === "url" || knob.kind === "text"}
		<input
			class="border wide"
			type="text"
			value={value ?? ""}
			placeholder={knob.default ?? ""}
			on:input={(e) => change(e.target.value)}
		/>
	{:else if knob.kind === "text_long"}
		<textarea
			class="border wide"
			rows="6"
			value={value ?? ""}
			placeholder="Nothing yet."
			on:input={(e) => change(e.target.value)}
		/>
	{:else if knob.kind === "secret"}
		<div class="row">
			<span class="badge" class:on={knob.value && !clearing}>
				{clearing ? "will be cleared" : knob.value ? "set" : "not set"}
			</span>
			<input
				class="border"
				type="password"
				autocomplete="off"
				value={secret_text}
				placeholder="type a new one"
				on:input={(e) => type_secret(e.target.value)}
			/>
			{#if knob.value}
				<button class="bad" on:click={clear_secret}>Clear it</button>
			{/if}
		</div>
		<p class="hint">Leave it be and it stays as it is. Empty clears it.</p>
	{:else if knob.kind === "secs"}
		<Duration bind:value={span} {presets} custom />
	{:else if knob.kind === "bytes"}
		<Size bind:value={size} {presets} custom />
	{:else if knob.kind === "count"}
		<div class="row wrap">
			{#each presets as [n, label] (n)}
				<button
					type="button"
					class="preset"
					class:on={value === n}
					on:click={() => change(n)}>{label}</button
				>
			{/each}
			<input
				class="border custom"
				type="number"
				min="0"
				value={value ?? 0}
				on:blur={(e) => change(count_of(e.target.value))}
			/>
		</div>
	{:else if knob.kind === "retention"}
		<!-- Two counts, never the `90d,12m` grammar: the box keeps that many
		     daily copies and that many monthly ones, and the string is the
		     control's business (docs/auth_super.md, §10). -->
		<div class="row wrap">
			<label class="choice">
				<input
					class="border custom"
					type="number"
					min="0"
					value={kept(value).daily}
					on:blur={(e) =>
						change(said({ ...kept(value), daily: count_of(e.target.value) }))}
				/>
				<span>daily</span>
			</label>
			<label class="choice">
				<input
					class="border custom"
					type="number"
					min="0"
					value={kept(value).monthly}
					on:blur={(e) =>
						change(said({ ...kept(value), monthly: count_of(e.target.value) }))}
				/>
				<span>monthly</span>
			</label>
		</div>
	{:else if knob.kind === "bool"}
		<label class="choice">
			<input type="checkbox" checked={!!value} on:change={toggle_flag} />
			<span>{value ? "on" : "off"}</span>
		</label>
	{:else if knob.kind === "one_of"}
		<div class="row wrap">
			{#each options as o (o.name)}
				<button
					type="button"
					class="preset"
					class:on={value === o.name}
					on:click={() => change(o.name)}>{o.name}</button
				>
			{/each}
		</div>
		<ul class="says">
			{#each options as o (o.name)}
				{#if o.sentence}
					<li class:on={value === o.name}>
						<b>{o.name}</b> — {o.sentence}
					</li>
				{/if}
			{/each}
		</ul>
	{:else if knob.kind === "set_of"}
		{#each options as o (o.name)}
			<label class="choice">
				<input
					type="checkbox"
					checked={allows(value, o.name)}
					on:change={(e) => toggle_member(o.name, e)}
				/>
				<span>
					<b>{o.name}</b>{#if o.sentence}&nbsp;— {o.sentence}{/if}
				</span>
			</label>
		{/each}
		{#if all_off}
			<p class="hint warn">
				Empty means all of them, so at least one stays on.
			</p>
		{/if}
	{:else if knob.kind === "claims"}
		<!-- The household's own row of the same editor a person's record gets:
		     every claim, one control each, nothing typed. Titled by its group —
		     **Everyone gets** — and never a count. -->
		<Claims
			shape={claims_shape}
			claims={value ?? {}}
			{nodes}
			{ceiling}
			household
			on:change={(e) => change(e.detail)}
		/>
	{:else}
		<p class="hint">No control for a <code>{knob.kind}</code> yet.</p>
	{/if}

	<!-- What the box's own traffic last found at this address. -->
	{#if knob.outcome}
		<div class="outcome" class:bad={!knob.outcome.answered}>
			{#if knob.outcome.answered}
				answered
			{:else}
				refused{knob.outcome.why ? `: ${knob.outcome.why}` : ""},
			{/if}
			<PassedSince epoch_seconds={knob.outcome.at} /> ago
		</div>
	{:else if knob.kind === "url"}
		<div class="outcome grey">never tried</div>
	{/if}
</div>

{#if asking}
	<Confirm
		action={(yes) => {
			if (yes) change(true);
			asking = false;
		}}
	>
		<h2 style="text-align:center">{guard.title}</h2>
		<p style="max-width:24em">{guard.says}</p>
	</Confirm>
{/if}

<style>
	.knob {
		display: flex;
		flex-flow: column;
		gap: 0.4em;
		padding: 0.6em 0;
	}
	/* A continuation (`…called`) hangs under its row, not as a fresh one. */
	.knob.attached {
		padding-top: 0;
		margin-left: 1.4em;
	}
	.knob.attached .title {
		font-weight: normal;
		opacity: 0.9;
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
	.state.unsaved {
		color: var(--tone-warn, orange);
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
	.row.wrap {
		flex-wrap: wrap;
	}
	.wide {
		width: 100%;
		max-width: 32em;
		margin: 0;
	}
	.choice {
		display: flex;
		flex-flow: row;
		gap: 0.6em;
		align-items: baseline;
	}
	.badge {
		font-size: 0.8em;
		padding: 0.1em 0.5em;
		border-radius: 6px;
		outline: 1px solid var(--border);
		opacity: 0.7;
	}
	.badge.on {
		opacity: 1;
		color: var(--links);
	}
	button.preset {
		margin: 0;
		padding: 0.3em 0.9em;
		font-size: 0.95em;
		background: transparent;
		outline: 1px solid var(--border);
	}
	button.preset.on {
		background: var(--button-hover);
		outline: 2px solid var(--links);
		font-weight: bold;
	}
	input.custom {
		width: 7em;
		margin: 0;
		padding: 0.3em 0.6em;
		font-size: 0.95em;
	}
	.says {
		margin: 0;
		padding-left: 1.2em;
		font-size: 0.85em;
		opacity: 0.7;
	}
	.says li.on {
		opacity: 1;
		font-weight: bold;
	}
	.outcome {
		font-size: 0.8em;
		opacity: 0.8;
	}
	.outcome.grey {
		opacity: 0.45;
	}
	.outcome.bad {
		color: var(--tone-bad, tomato);
	}
</style>
