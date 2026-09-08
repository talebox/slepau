<script>
	/**
	 * Where a view is born (`docs/kurji.md`, "Where views are born, and
	 * live") and where reviewing lives — **and nowhere else**
	 * (`docs/kurji.md`, "Honesty"). Composing and editing are the same
	 * screen: `Views.svelte` mints a blank view up front, so this always
	 * has a real id to work against — a keystroke edits the same record a
	 * "New view" tap already created, autosaved (`docs/ui/chrome.md`'s
	 * tick), never a separate draft with its own lifecycle.
	 *
	 * Three things happen here and only here:
	 * 1. **Inventory-first.** Before a filter is chosen, what the corpus
	 *    actually holds — kinds, how things arrived, and now (`GET
	 *    /lanli/vocabulary`, `docs/kurji.md`, seam 6's carried-along door)
	 *    the named breakdown itself: "3 people named, 14 events guessed,
	 *    61 things that look like invoices" — each a tap that starts the
	 *    membership. Absent or failing, the kind/arrival probes still
	 *    stand alone — never an error in the person's face.
	 * 2. **Filters stack, with a live count and a live preview.** `all of /
	 *    any of / none of` — one level, three words — debounced so a
	 *    keystroke never becomes a request (`views.js`'s
	 *    `debounce_trailing`, the `store.js` coalescing idiom generalized).
	 * 3. **The near-misses.** One tap in, one tap out — each a fence told —
	 *    off `GET /media/views/{id}/edge`. This is the only place they ever
	 *    show; the built page (`ViewPage.svelte`) never asks and never
	 *    counts at anyone.
	 */
	import { onDestroy } from "svelte";
	import { Link, navigate } from "routing";
	import { at } from "./base";
	import LensBar from "./LensBar.svelte";
	import ViewGrid from "./ViewGrid.svelte";
	import Media from "./Media.svelte";
	import Loading from "@comps/Loading.svelte";
	import { fetchE } from "@utils/network";
	import { ts_of_day } from "./librarian";
	import {
		VIEWS_PATH,
		view_path,
		GROUPS,
		GROUP_WORD,
		FILTER_TYPES,
		KIND_FACETS,
		ARRIVALS,
		make_filter,
		filter_label,
		empty_membership,
		is_blank_membership,
		add_filter,
		remove_filter,
		add_folder,
		remove_folder,
		SHAPES,
		layout_wire,
		shape_of,
		group_of,
		count_label,
		inventory_line,
		edge_line,
		refusal_sentence,
		debounce_trailing,
		get_view,
		patch_view,
		delete_view,
		fence_view,
		fence_refusals,
		edge_of,
		is_fresh_untouched,
	} from "./views";

	export let id;

	let name = "";
	let membership = empty_membership();
	let shape = "flat";
	let group_label = "";
	let count; // the live count off the record's own count door
	let loaded = false;
	let gone = false;
	let saving = false;
	let last_error = "";

	let preview; // bound ViewGrid — refreshed after every save

	$: layout = layout_wire(shape, group_label);

	let stamp = 0;
	async function load(view_id) {
		const s = ++stamp;
		loaded = false;
		gone = false;
		const v = await get_view(view_id).catch(() => null);
		if (s !== stamp) return;
		if (!v) {
			gone = true;
			return;
		}
		name = v.name;
		membership = v.membership;
		shape = shape_of(v.layout);
		group_label = group_of(v.layout);
		count = v.count;
		loaded = true;
		refresh_edge();
	}
	$: load(id);

	// ── the save: one debounced PATCH, the record's own count comes back
	// off the same read the count door already answers with.
	const save = debounce_trailing(async () => {
		saving = true;
		try {
			await patch_view(id, { name, membership, layout });
			const v = await get_view(id);
			count = v.count;
			last_error = "";
		} catch (e) {
			last_error = refusal_sentence(e);
		} finally {
			saving = false;
			preview?.refresh();
			refresh_edge();
		}
	}, 400)

	function set_name(v) {
		name = v;
		save();
	}
	function set_membership(m) {
		membership = m;
		save();
	}
	function set_shape(v) {
		shape = v;
		save();
	}
	function set_group_label(v) {
		group_label = v;
		save();
	}

	// ── inventory-first: what the corpus holds, before a filter is chosen.
	// Only offered while the membership is still blank — the moment
	// something is picked, this isn't "before" any more.
	let inventory = [];
	let inventory_loading = false;
	let lanli_line = "";

	async function load_lanli_line() {
		try {
			const stats = await fetchE("/lanli/stats", { quiet: true }).then((r) => r.json())
			const bits = []
			if (stats.labels) bits.push(`${stats.labels} label${stats.labels === 1 ? "" : "s"} found`)
			if (stats.told) bits.push(`${stats.told} thing${stats.told === 1 ? "" : "s"} told`)
			lanli_line = bits.length ? `The librarian: ${bits.join(", ")}.` : ""
		} catch {
			lanli_line = ""
		}
	}

	/**
	 * The corpus's own vocabulary, cheaply and honestly: each kind/arrival
	 * probe patches the record to one candidate filter, reads its real
	 * count off the count door, then restores whatever was there before —
	 * real numbers off real doors, no guessing. `GET /lanli/vocabulary`
	 * answers the named breakdown (label/person/event) the same way,
	 * already pre-counted, so those rows are additive: one plain GET,
	 * appended, never touching the record under edit. Absent or failing
	 * — no lanli, or it errors — just means today's rows only, never an
	 * error surfaced to the person composing a view.
	 */
	async function load_inventory() {
		if (inventory_loading || inventory.length) return
		inventory_loading = true
		const before = membership
		const rows = []
		const probes = [
			...KIND_FACETS.map((k) => make_filter("kind", k)),
			...ARRIVALS.map((a) => make_filter("arrival", a)),
		]
		for (const f of probes) {
			try {
				await patch_view(id, { membership: { all_of: [f], any_of: [], none_of: [], folders: [] } })
				const v = await get_view(id)
				rows.push({ filter: f, count: v.count })
			} catch {
				rows.push({ filter: f, count: null })
			}
		}
		await patch_view(id, { membership: before }).catch(() => {})
		try {
			const vocabulary = await fetchE("/lanli/vocabulary", { quiet: true }).then((r) => r.json())
			rows.push(...vocabulary)
		} catch {
			// no lanli, or it refused — the kind/arrival rows still stand
		}
		inventory = rows.filter((r) => r.count)
		inventory_loading = false
	}
	$: if (loaded && is_blank_membership(membership)) {
		load_inventory()
		if (!lanli_line) load_lanli_line()
	}

	function use_inventory_row(row) {
		inventory = []
		set_membership(add_filter(membership, "all_of", row.filter))
	}

	// ── the near-misses — this screen's alone (`docs/kurji.md`, "there is
	// no separate review room")
	let edge;
	async function refresh_edge() {
		edge = await edge_of(id).catch(() => undefined)
	}
	async function fence_in(media_id) {
		try {
			// 200 even on a refusal — the sentence rides `refused`, never a
			// thrown error (`slepau/media/src/views.rs`'s `views_fence`).
			const result = await fence_view(id, { in: [media_id] })
			const [why] = fence_refusals(result)
			last_error = why ?? ""
			preview?.refresh()
			refresh_edge()
			const v = await get_view(id)
			count = v.count
		} catch (e) {
			last_error = refusal_sentence(e)
		}
	}
	async function fence_out(media_id) {
		try {
			await fence_view(id, { out: [media_id] })
			preview?.refresh()
			refresh_edge()
			const v = await get_view(id)
			count = v.count
		} catch (e) {
			last_error = refusal_sentence(e)
		}
	}

	// ── filter add row ─────────────────────────────────────────────────────
	let add_group = "all_of";
	let add_type = "kind";
	let add_value = KIND_FACETS[0];
	let add_from = "";
	let add_to = "";
	$: add_meta = FILTER_TYPES.find((t) => t.type === add_type);

	/** A type change picks a sane default for its own input, rather than
	 * carrying over the last type's stray value (a leftover "image" once
	 * the picker has moved on to "How it arrived"). */
	function set_add_type(t) {
		add_type = t;
		const meta = FILTER_TYPES.find((f) => f.type === t);
		add_value = meta?.input === "choice" ? meta.options[0] : "";
	}

	function add_current_filter() {
		let filter;
		if (add_type === "date_range") {
			filter = make_filter("date_range", { from: ts_of_day(add_from), to: ts_of_day(add_to) });
		} else {
			if (!add_value) return;
			filter = make_filter(add_type, add_value);
		}
		set_membership(add_filter(membership, add_group, filter));
		if (add_meta?.input === "text") add_value = "";
	}

	let folder_input = "";
	function add_current_folder() {
		const path = folder_input.trim();
		if (!path) return;
		set_membership(add_folder(membership, path));
		folder_input = "";
	}

	onDestroy(() => {
		save.cancel();
		if (loaded && is_fresh_untouched({ name, membership, layout })) {
			// Never touched — the abandoned-draft courtesy (`views.js`,
			// `is_fresh_untouched`): a "New view" tap and a change of mind
			// leaves nothing on the shelf.
			delete_view(id).catch(() => {});
		}
	});
</script>

<div class="main">
	<div class="toolbar serration-pad">
		<LensBar active="views" on_home={() => navigate(at(VIEWS_PATH))}>
			<Link class="tool" to={at(view_path(id))} title="See the built view">Done</Link>
		</LensBar>
	</div>

	{#if gone}
		<div class="tip fc"><span>This view is gone — it may have been deleted.</span></div>
	{:else if !loaded}
		<div class="hint"><Loading size="48px" /></div>
	{:else}
		<div class="builder">
			<label class="name-row">
				<span>Name</span>
				<input value={name} on:change={(e) => set_name(e.target.value)} placeholder="wedding" />
			</label>

			{#if is_blank_membership(membership)}
				<section class="inventory">
					<h3>What you've got</h3>
					<p class="hint-line">
						Before you pick a filter — here's what's actually in your library. Tap
						one to start.
					</p>
					{#if inventory_loading}
						<div class="hint"><Loading size="28px" /></div>
					{:else if inventory.length}
						<div class="chips">
							{#each inventory as row}
								<button class="chip" on:click={() => use_inventory_row(row)}>
									{inventory_line(row.filter, row.count)}
								</button>
							{/each}
						</div>
					{/if}
					{#if lanli_line}<p class="hint-line">{lanli_line}</p>{/if}
				</section>
			{/if}

			<section class="groups">
				{#each GROUPS as group}
					<div class="group">
						<h4>{GROUP_WORD[group]}</h4>
						<div class="chips">
							{#each membership[group] as f, i (i)}
								<span class="chip filled">
									{filter_label(f)}
									<button
										class="x"
										title="Remove this filter"
										on:click={() => set_membership(remove_filter(membership, group, i))}
									>
										×
									</button>
								</span>
							{:else}
								<span class="none">nothing yet</span>
							{/each}
						</div>
					</div>
				{/each}

				<div class="add-row">
					<select bind:value={add_group}>
						{#each GROUPS as g}<option value={g}>{GROUP_WORD[g]}</option>{/each}
					</select>
					<select value={add_type} on:change={(e) => set_add_type(e.target.value)}>
						{#each FILTER_TYPES as t}<option value={t.type}>{t.label}</option>{/each}
					</select>
					{#if add_meta?.input === "choice"}
						<select bind:value={add_value}>
							{#each add_meta.options as o}<option value={o}>{o}</option>{/each}
						</select>
					{:else if add_meta?.input === "range"}
						<input type="date" bind:value={add_from} title="From" />
						<input type="date" bind:value={add_to} title="To" />
					{:else}
						<input bind:value={add_value} placeholder="wedding" on:keydown={(e) => e.key === "Enter" && add_current_filter()} />
					{/if}
					<button on:click={add_current_filter}>Add</button>
				</div>
			</section>

			<section class="folders">
				<h4>Folders (the real thing, held whole)</h4>
				<div class="chips">
					{#each membership.folders as path}
						<span class="chip filled">
							{path}
							<button class="x" title="Stop including this folder" on:click={() => set_membership(remove_folder(membership, path))}>×</button>
						</span>
					{/each}
				</div>
				<div class="add-row">
					<input bind:value={folder_input} placeholder="hosts/laptop/research" on:keydown={(e) => e.key === "Enter" && add_current_folder()} />
					<button on:click={add_current_folder}>Add</button>
				</div>
			</section>

			<section class="layout-row">
				<h4>Layout</h4>
				<select value={shape} on:change={(e) => set_shape(e.target.value)}>
					{#each SHAPES as s}<option value={s.value}>{s.label}</option>{/each}
				</select>
				{#if shape === "group-by"}
					<input value={group_label} on:change={(e) => set_group_label(e.target.value)} placeholder="the label to group by" />
				{/if}
			</section>

			<div class="count-line">
				{saving ? "Saving…" : count_label(count)}
				{#if last_error}<span class="err">{last_error}</span>{/if}
			</div>

			{#if edge?.near?.length}
				<section class="near">
					<h4>Near misses — {edge_line(edge)}</h4>
					<p class="hint-line">One tap in, one tap out. This is the only place these show.</p>
					<div class="near-list">
						{#each edge.near as media_id (media_id)}
							<div class="near-item">
								<Media media={{ id: media_id }} query="type=image/webp&max=500_2" grid />
								<div class="near-actions">
									<button on:click={() => fence_in(media_id)}>In</button>
									<button on:click={() => fence_out(media_id)}>Out</button>
								</div>
							</div>
						{/each}
					</div>
				</section>
			{/if}

			<section class="preview">
				<h4>Preview</h4>
				<ViewGrid bind:this={preview} {id} {layout} limit={24} on_remove={fence_out} empty_title="No matches yet." empty_emoji="🔍" />
			</section>
		</div>
	{/if}
</div>

<style>
	.main {
		position: absolute;
		inset: 0;
		overflow: auto;
	}
	.toolbar {
		position: sticky;
		top: 0;
		z-index: 1;
		background: var(--background-body);
		padding-bottom: 4px;
		border-bottom: 1px solid var(--border);
	}
	.toolbar :global(.tool) {
		text-decoration: none;
	}
	.hint {
		display: flex;
		justify-content: center;
		padding: 2em 0;
	}
	.builder {
		display: flex;
		flex-direction: column;
		gap: 16px;
		padding: 12px;
		max-width: 56rem;
	}
	.name-row {
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	.name-row input {
		font-size: 1.2em;
		font-weight: bold;
	}
	.hint-line {
		color: var(--text-muted);
		font-size: 0.9em;
		margin: 4px 0;
	}
	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.chip {
		border: 1px solid var(--border);
		border-radius: 999px;
		padding: 4px 10px;
		background: none;
		cursor: pointer;
		font-size: 0.9em;
	}
	.chip.filled {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		cursor: default;
	}
	.chip .x {
		border: none;
		background: none;
		cursor: pointer;
		padding: 0;
		color: var(--text-muted);
	}
	.none {
		color: var(--text-muted);
		font-size: 0.9em;
	}
	.groups .group {
		margin-bottom: 8px;
	}
	.add-row {
		display: flex;
		gap: 6px;
		flex-wrap: wrap;
		align-items: center;
		margin-top: 8px;
	}
	.count-line {
		font-weight: bold;
	}
	.err {
		display: block;
		font-weight: normal;
		color: var(--danger, #c33);
	}
	.near-list {
		display: flex;
		gap: 10px;
		overflow-x: auto;
	}
	.near-item {
		display: flex;
		flex-direction: column;
		gap: 4px;
		width: 7rem;
		flex: none;
	}
	.near-item :global(img) {
		aspect-ratio: 1;
	}
	.near-actions {
		display: flex;
		gap: 4px;
	}
	.near-actions button {
		flex: 1;
	}
	.preview {
		border-top: 1px solid var(--border);
		padding-top: 8px;
	}
</style>
