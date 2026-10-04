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
	import Catalogue from "./Catalogue.svelte";
	import Confirm from "@comps/Confirm.svelte";
	import PassedSince from "@comps/PassedSince.svelte";
	import { presets_for, GUARDED } from "./store";
	import { words } from "./claims.js";
	import { options_for, unique_names } from "./models.js";

	/** The schema row, as the door answered it: kind, sentence, origin, outcome. */
	export let knob;
	/** What this knob would be after Save — seeded from what's in force. */
	export let value;
	/**
	 * What the `claims` kind draws with (docs/auth_super.md, §11) — the claims
	 * table off the same answer, the doc's boxes for the one control that
	 * picks one, and the box's own lists that cap a person's.
	 */
	export let claims_shape = [];
	export let ceiling = {};
	/**
	 * The box's whole vocabulary of `input>output` caps, a sentence each, off
	 * the same answer as `claims_shape`. The `catalogue` control draws them
	 * as chips; a `binding` names the one it needs.
	 */
	export let caps = [];
	/**
	 * The catalogue's rows **as they stand in the page right now** — the
	 * in-flight list where somebody has edited it, else the door's. Read off
	 * the one `catalogue` knob by `Settings.svelte` (by kind, never by name),
	 * so a binding offers exactly what that list holds.
	 */
	export let catalogue = [];

	const dispatch = createEventDispatcher();
	/** Say what this would become. The page decides what to do with it. */
	const change = (v) => dispatch("change", v);

	const presets = presets_for(knob);
	const options = knob.options ?? [];
	/** The rows a `binding` may pick, and which of them can do its job. */
	$: choices = options_for(knob, catalogue, caps);
	/**
	 * What the select draws: the catalogue's rows, and — where the name in
	 * force has left the list — that name itself. The entry keeps the option
	 * node the select has selected, so editing the catalogue can never make
	 * the browser reset onto a different model: it can only make this option
	 * say it is no longer in the list. Two rows wearing one name draw one
	 * option (`models.js::unique_names`) — a select picks by name.
	 */
	$: listed = unique_names(
		value && !choices.some((o) => o.name === value)
			? [{ name: value, can: false, gone: true }, ...choices]
			: choices
	);
	/**
	 * Why an option can't be picked, said after its name — **the cap it wants,
	 * in the same words the chips use** (`text->image`), so the dropdown and
	 * the list talk about one thing one way. A `gone` row is not a capability
	 * at all: its name has simply left the list.
	 */
	const note = (o) => {
		if (o.gone) return " — no longer in the list";
		if (o.can) return "";
		return o.said ? ` — no ${o.said}` : " — can't do that";
	};
	/** Set if this one is asked about before it goes on — a shell, say. */
	const guard = GUARDED[knob.name];

	/**
	 * **A `zone` row's list, grouped as the tz database writes it.** A zone name
	 * is `Region/City`, so the region is the name's own first segment and the
	 * label is the rest — the page invents no vocabulary here, and the list
	 * itself came from the box (`common::household::zones`: what the box will
	 * honour, which is the only list worth offering). A name with no slash at
	 * all (`UTC`) stands on its own, above the groups.
	 */
	const zone_groups = (options) => {
		const groups = new Map();
		for (const o of options) {
			const [region, ...rest] = o.name.split("/");
			if (!rest.length) continue;
			if (!groups.has(region)) groups.set(region, []);
			groups.get(region).push({ name: o.name, label: rest.join("/").replace(/_/g, " ") });
		}
		return [...groups];
	};
	/** The names that are a region of nothing — `UTC`, and whatever a future
	 *  database adds at the top level. */
	$: bare_zones = options.filter((o) => !o.name.includes("/")).map((o) => o.name);
	$: zone_regions = zone_groups(options);
	/**
	 * The name in force when the box's own list has never heard of it — an alias
	 * set from the installer's env (`US/Eastern`), which the box keeps and parses,
	 * and which a select built only from `options` would silently drop on the next
	 * Save. The same shape a `binding` keeps for a row that has left the catalogue.
	 */
	$: stray_zone = value && !options.some((o) => o.name === value) ? value : "";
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
	 * **A kind the page has no control for draws that fact and nothing else.**
	 * `secret` is the door's and the CLI's (a model's key rides inside its
	 * catalogue row, where the box answers `key_set`), and `retention` is the
	 * pool's own grammar with no row in the table — so neither carries a
	 * control here, and a kind that turns up later says so rather than drawing
	 * something that lies.
	 */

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

	const count_of = (v) => Math.max(0, Math.round(Number(v) || 0));
</script>

<div class="knob" class:inline={knob.kind === "binding"}>
	{#if !headless}
		<!-- **A title, a control, and the sentence behind the title.** No badges
		     and no `×`: what is in force is what the control already shows, and
		     the page does not narrate its own bookkeeping. The one line worth
		     having — why a knob exists, what empty means — is its `sentence`,
		     on hover; `config/knobs.toml` is where all of them are written. -->
		<div class="head">
			<span class="title" title={knob.sentence || undefined}>{knob.title}</span>
		</div>
	{/if}

	{#if knob.kind === "zone"}
		<!-- **A select, not a field.** A zone name is one of the box's own, so it
		     can be picked and never mistyped; the first row is the shipped default —
		     *the machine's own zone*, where a house that never turns this knob lives
		     — and the whole list came from the box with the schema
		     (`common::household::zones`). -->
		<select class="border wide" value={value ?? ""} on:change={(e) => change(e.target.value)}>
			<option value="">This machine's own zone</option>
			{#if stray_zone}
				<option value={stray_zone}>{stray_zone} — as it is set now</option>
			{/if}
			{#each bare_zones as name (name)}
				<option value={name}>{name}</option>
			{/each}
			{#each zone_regions as [region, zones] (region)}
				<optgroup label={region}>
					{#each zones as z (z.name)}
						<option value={z.name}>{z.label}</option>
					{/each}
				</optgroup>
			{/each}
		</select>
	{:else if knob.kind === "text"}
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
					title={o.sentence || undefined}
					on:click={() => change(o.name)}>{o.name}</button
				>
			{/each}
		</div>
	{:else if knob.kind === "set_of"}
		{#each options as o (o.name)}
			<label class="choice">
				<input
					type="checkbox"
					checked={allows(value, o.name)}
					on:change={(e) => toggle_member(o.name, e)}
				/>
				<span title={o.sentence || undefined}>
					<b>{words(o.name)}</b>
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
			{ceiling}
			household
			on:change={(e) => change(e.detail)}
		/>
	{:else if knob.kind === "catalogue"}
		<!-- The models list. Every edit hands back a fresh array, so the page
		     can tell a turned row from the door's own (`models.js::wire_rows`). -->
		<Catalogue
			rows={value ?? []}
			{caps}
			on:change={(e) => change(e.detail)}
		/>
	{:else if knob.kind === "binding"}
		<!-- The rows as they stand in the page, before Save: one just added
		     is already pickable. A row that can't do this job draws disabled
		     — the page never lets a keeper pick a model that can't, and the
		     box refuses at the turn anyway. What it names is the cap, in the
		     chips' own spelling: `embedder — no text->image`. -->
		{#if !listed.length}
			<p class="hint">No models to pick from yet — add one to the list.</p>
		{:else}
			<select
				class="border wide"
				aria-label={knob.title}
				value={value ?? ""}
				on:change={(e) => change(e.target.value)}
			>
				{#if !value}<option value="">none</option>{/if}
				{#each listed as o (o.name)}
					<option value={o.name} disabled={!o.can}>{o.name}{note(o)}</option>
				{/each}
			</select>
		{/if}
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
		padding: 0.45em 0;
	}
	/* **A `binding` is a row, not a paragraph.** The job's name stands left,
	   the model it asks stands right, and the sentence explaining the job
	   hangs under the model it is about — six of them are one screen, not
	   three. The grid is what puts the shared head and the control on a line
	   without moving either out of this component's markup. */
	.knob.inline {
		display: grid;
		grid-template-columns: minmax(6.5em, 0.75fr) minmax(11em, 1.6fr);
		column-gap: 0.7em;
		row-gap: 0.1em;
		align-items: center;
	}
	.knob.inline .head {
		grid-column: 1;
		grid-row: 1;
	}
	.knob.inline .wide {
		grid-column: 2;
		grid-row: 1;
	}
	.knob.inline .hint {
		grid-column: 2;
		grid-row: 2;
	}
	/* …and the line about what the address last said belongs under the model
	   it is about, not under the job's name. */
	.knob.inline .outcome {
		grid-column: 2;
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
	.hint {
		font-size: 0.82em;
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
	.outcome {
		font-size: 0.8em;
		opacity: 0.8;
	}
	.outcome.bad {
		color: var(--tone-bad, tomato);
	}
</style>
