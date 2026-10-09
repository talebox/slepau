<script>
	/**
	 * **The models list** — one row per model the box can ask (the
	 * `catalogue` kind, docs/auth_super.md, §10).
	 *
	 * A row is a name, an address, the caps it serves and a key the box may
	 * hold. **The list is the value** — every edit hands a fresh array up, and
	 * `Settings.svelte` is the only thing that decides when any of it goes on
	 * the wire.
	 *
	 * Three rules live here and nowhere else:
	 *
	 * - **a model is a line, not a form.** The list is one grid under one
	 *   legend, so name, address, key and caps read *down* the page as well as
	 *   across: five models are five lines, not five paragraphs.
	 * - the key is **write-only and folded away.** The box says whether it
	 *   holds one (`key_set`), never what it is, so a row spends one word on it
	 *   — `set` / `not set` — and the field is opened by the one row somebody
	 *   is about to write a key into. What actually travels is
	 *   `models.js::wire_rows`, at Save.
	 * - **a name is required, and the door is the one who says so.** An
	 *   unnamed row is allowed to sit here and fail on Save with the box's own
	 *   sentence; a browser-side block would have to guess at the rule and
	 *   could refuse a row the box would take.
	 *
	 * The caps are chips, one per cap in the box's own vocabulary, and a chip
	 * says the cap itself — `text->text`, the same words the box's own refusals
	 * use — with the sentence it stands for in the tooltip and in the chip's
	 * name to a reader that can't see it. Off chips are drawn as quiet as text
	 * on purpose — what a model *can* do is the readable line, and the rest is
	 * a menu.
	 */
	import { createEventDispatcher } from "svelte";
	import { row_labels } from "./models.js";

	/** The rows in force, as the page holds them. */
	export let rows = [];
	/** The box's fixed vocabulary of `input>output` caps, a sentence each. */
	export let caps = [];

	const dispatch = createEventDispatcher();
	const change = (next) => dispatch("change", next);

	/** One row replaced, the rest left alone — a fresh array, never a mutation. */
	const put = (i, patch) =>
		change(rows.map((row, j) => (j === i ? { ...row, ...patch } : row)));
	/** Taking a row off shifts the rest up, so nothing stays unfolded. */
	const drop = (i) => {
		folded = new Set();
		change(rows.filter((_, j) => j !== i));
	};
	const add = () => change([...rows, { name: "", url: "", caps: [] }]);

	/** A chip is this cap, on or off for this row. */
	function toggle_cap(i, name) {
		const on = rows[i]?.caps ?? [];
		put(i, {
			caps: on.includes(name) ? on.filter((n) => n !== name) : [...on, name],
		});
	}

	/**
	 * **Which rows have their key field open**, by index — the rows carry no
	 * id and are added and dropped by hand. A fresh `Set` each time, or Svelte
	 * would see the same value and redraw nothing.
	 */
	let folded = new Set();
	const seat = (i, open) => {
		const next = new Set(folded);
		if (open) next.add(i);
		else next.delete(i);
		folded = next;
	};

	/**
	 * What the page says about a row's key: the box's answer where nobody has
	 * touched it, and the keeper's hand where somebody has. Never the key.
	 */
	const key_said = (row) =>
		row.key !== undefined
			? row.key
				? "will be set"
				: "will be cleared"
			: row.key_set
				? "set"
				: "not set";
	/** Is there a key to clear — the box's own, or one just typed? */
	const has_key = (row) => (row.key === undefined ? !!row.key_set : !!row.key);
</script>

<div class="rows">
	{#if rows.length}
		<!-- The legend, once. Three fields read across every row below it. -->
		<div class="legend">
			<span>Name</span>
			<span>Address</span>
			<span>Key</span>
		</div>
	{/if}
	{#each rows as row, i (i)}
		<!-- `display: contents`: this wrapper is a row of the list's grid, and
		     a box of its own would be one cell of it. -->
		<div class="model">
			<input
				class="border name"
				type="text"
				value={row.name ?? ""}
				placeholder="household-big"
				on:input={(e) => put(i, { name: e.target.value })}
			/>
			<input
				class="border url"
				type="text"
				value={row.url ?? ""}
				placeholder="http://tarak:8079"
				on:input={(e) => put(i, { url: e.target.value })}
			/>
			<!-- Write-only: the box says whether it holds a key, never what. -->
			<button
				class="key"
				class:on={has_key(row)}
				class:open={folded.has(i)}
				title={has_key(row) ? "Change or clear the key" : "Set a key"}
				on:click={() => seat(i, !folded.has(i))}>{key_said(row)}</button
			>
			<button
				class="undo"
				title="Take it off the list"
				on:click={() => drop(i)}>×</button
			>

			{#if folded.has(i)}
				<div class="fold">
					<input
						class="border"
						type="password"
						autocomplete="off"
						value={row.key ?? ""}
						placeholder="type a new key"
						on:input={(e) => put(i, { key: e.target.value })}
					/>
					{#if has_key(row)}
						<button class="bad" on:click={() => put(i, { key: "" })}>Clear it</button>
					{/if}
				</div>
			{/if}

			<div class="caps">
				{#each row_labels(row, caps) as cap (cap.name)}
					<button
						type="button"
						class="chip"
						class:on={cap.on}
						title={cap.sentence}
						aria-label={cap.sentence}
						aria-pressed={cap.on}
						on:click={() => toggle_cap(i, cap.name)}>{cap.said}</button
					>
				{/each}
			</div>
		</div>
	{/each}
</div>

<button type="button" class="add" on:click={add}>+ Add a model</button>

<style>
	/* One grid for the whole list, so a column is a column all the way down
	   and not four fields that happen to stand in a line. Every cell says its
	   own column: auto-placement alone would run a row on into the next. */
	.rows {
		display: grid;
		grid-template-columns: minmax(7em, 0.9fr) minmax(9em, 1.4fr) auto auto;
		column-gap: 0.5em;
		row-gap: 0.3em;
		align-items: center;
	}
	.legend,
	.model {
		display: contents;
	}
	.model .name {
		grid-column: 1;
	}
	.model .url {
		grid-column: 2;
	}
	.model .key {
		grid-column: 3;
	}
	.model .undo {
		grid-column: 4;
	}
	.legend span {
		font-size: 0.78em;
		opacity: 0.5;
	}
	/* The chips close a model — the rule under them is the list's own. */
	.caps {
		grid-column: 1 / -1;
		display: flex;
		flex-wrap: wrap;
		gap: 0.3em;
		padding-bottom: 0.5em;
		border-bottom: 1px solid color-mix(in oklch, var(--text-main) 8%, transparent);
	}
	/* The field opens in the address's own column, where the key belongs. */
	.fold {
		grid-column: 2 / -1;
		display: flex;
		flex-flow: row;
		gap: 0.4em;
		align-items: center;
	}
	.fold input {
		flex: 1;
		max-width: 22em;
	}
	/* A field is a line of a table, not a box: water.css's 10px of padding
	   three times over is what made five models a page and a half. */
	.model input {
		width: 100%;
		min-width: 0;
		margin: 0;
		padding: 0.3em 0.55em;
		font-size: 0.95em;
		border-radius: 4px;
	}
	button.key {
		margin: 0;
		padding: 0.12em 0.5em;
		font-size: 0.78em;
		line-height: 1.6;
		white-space: nowrap;
		background: transparent;
		outline: 1px solid var(--border);
		opacity: 0.65;
	}
	button.key.on,
	button.key.open {
		opacity: 1;
		color: var(--links);
	}
	button.key.open {
		outline: 2px solid var(--links);
	}
	button.undo {
		margin: 0;
		padding: 0 0.45em;
		font-size: 0.85em;
		line-height: 1.6;
		background: transparent;
		outline: 1px solid var(--border);
		opacity: 0.7;
	}
	/* What a model can do is the readable line; the rest of the vocabulary is
	   a menu, and a menu is quiet. */
	button.chip {
		margin: 0;
		padding: 0.1em 0.5em;
		font-size: 0.78em;
		border-radius: 999px;
		background: transparent;
		outline: 1px solid color-mix(in oklch, var(--text-main) 14%, transparent);
		opacity: 0.45;
	}
	button.chip.on {
		opacity: 1;
		background: var(--button-hover);
		outline: 2px solid var(--links);
	}
	button.add {
		align-self: start;
		margin: 0.5em 0 0;
		padding: 0.25em 0.8em;
		font-size: 0.9em;
		background: transparent;
		outline: 1px solid var(--border);
	}
	.hint {
		font-size: 0.82em;
		opacity: 0.7;
		margin: 0.5em 0 0;
		max-width: 44em;
	}

	/* A phone: the grid becomes a stack of small fields — name, address, the
	   key and the × on their own line, then the caps. A row you scroll
	   through sideways is worse than a row that stands up. */
	@media (max-width: 40em) {
		.rows {
			display: block;
		}
		.legend {
			display: none;
		}
		.model input {
			margin-bottom: 0.3em;
		}
	}
</style>
