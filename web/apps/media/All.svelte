<script>
	import SelectedButtons from "@comps/SelectedButtons.svelte";
	import { actions, db, editing_id$, search$ } from "./store";
	import { flip } from "svelte/animate";
	import Media from "./Media.svelte";
	import Loading from "@comps/Loading.svelte";
	import { debounce } from "@utils/timeout";

	let medias = [],
		done_after = false,
		loaded_once = false;
	let incoming = db.subscribeTo("views/all/paged", {
		request_on: "subscription",
	});

	$: {
		if ($incoming) {
			const {
				query: { cursor, limit },
			} = $incoming;
			// Reuse objects already on screen; fresh server clones would make
			// Media.svelte re-render and churn the grid for no visual gain
			const by_id = new Map(medias.map((v) => [v.id, v]));
			const merged = $incoming.data.map((v) => by_id.get(v.id) ?? v);
			if (cursor?.after) {
				let i = medias.findIndex((v) => v.id === cursor.after);
				if (i >= 0) {
					// Server data starts at the cursor, so it replaces the list from there on
					medias = [...medias.slice(0, i), ...merged];
					if (merged.length < limit) done_after = true;
				}
			} else {
				loaded_once = true;
				done_after = merged.length < limit;
				medias = merged;
			}
		}
	}

	let selected;

	function add_media() {
		const files = Array.from(this.files);
		// Reset so picking the same file(s) again re-fires `change`
		this.value = "";
		if (!files.length) return;
		actions.media.post_many(files);
	}

	let file_input;
	function on_add() {
		file_input?.click();
	}
	function on_remove() {
		if (!selected?.length) return;
		if (!confirm(`Remove ${selected.length} item(s)? This cannot be undone.`))
			return;
		actions.media.remove_many(selected);
		selected = undefined;
	}

	function on_click(media) {
		if (selected) {
			if (selected.includes(media.id)) {
				selected = selected.filter((id) => id !== media.id);
			} else {
				selected = [...selected, media.id];
			}
		} else {
			$editing_id$ = media.id;
		}
	}

	let fetching_after;
	function on_scroll() {
		if (done_after || fetching_after || !medias.length) return;
		let documentHeight = document.body.scrollHeight;
		let currentScroll = window.scrollY + window.innerHeight;
		// When the user is [modifier]px from the bottom, fire the event.
		let modifier = 30;
		if (currentScroll + modifier > documentHeight) {
			fetching_after = true;
			db.send(
				{
					resource: "views/all/paged",
					value: JSON.stringify({
						cursor: { after: medias[medias.length - 1].id },
						...($search$ ? { search: $search$ } : {}),
					}),
				},
				() => (fetching_after = false),
				() => (fetching_after = false),
			);
		}
	}

	let search = "";
	function on_search() {
		debounce(
			() => {
				$search$ = search;
				db.send({
					resource: "views/all/paged",
					value: JSON.stringify(search ? { search } : {}),
				});
			},
			400,
			"search",
		);
	}
</script>

<svelte:window on:scroll={on_scroll} />

{#if process.env.NODE_ENV === "development"}
	<button
		on:click={() => {
			actions.media.remove_many(medias.map((v) => v.id));
			selected = undefined;
		}}>RemoveAll</button
	>
{/if}

<input
	bind:this={file_input}
	on:change={add_media}
	type="file"
	style="display:none;"
	multiple
/>

<div class="toolbar">
	<input
		type="search"
		placeholder="Search by name or id…"
		bind:value={search}
		on:input={on_search}
	/>
</div>

<div class="grid-r">
	{#each medias as media (media.id)}
		<div
			class="element {selected
				? selected.includes(media.id)
					? 'selected'
					: 'selectable'
				: 'clickable'}"
			animate:flip={{ duration: 500 }}
			on:click={() => {
				on_click(media);
			}}
		>
			<!-- `sizes` is what makes the probe-derived srcset mean anything: without
			     it the browser assumes 100vw and always picks the largest. Both
			     candidates are pre-warmed keys, so a retina cell costs no extra build. -->
			<Media
				{media}
				query="type=image/webp&max=500_2"
				sizes="300px"
				width="300"
				height="300"
			/>
		</div>
	{/each}
</div>

{#if !medias.length}
	{#if !loaded_once}
		<div class="scroll-hint">
			<Loading size="48px" />
		</div>
	{:else if $search$}
		<div class="scroll-hint">No results for "{$search$}".</div>
	{:else}
		<div class="scroll-hint">
			No media yet 🌱<br />
			Drag &amp; drop files anywhere, or click + to upload.
		</div>
	{/if}
{:else if !done_after}
	{#if fetching_after}
		<div class="scroll-hint">
			<Loading size="48px" />
		</div>
	{:else}
		<div class="scroll-hint">
			---------------------- <br />
			Scroll for more 👇
		</div>
	{/if}
{/if}

<SelectedButtons bind:selected {on_add} {on_remove} />

<style>
	.toolbar {
		position: sticky;
		top: 0;
		z-index: 1;
		background: var(--background-body);
		padding-block: 8px;
	}
	.toolbar input {
		width: 100%;
	}
	.scroll-hint {
		margin-block: 1em;
		padding-block: 20vh;
		padding-top: 1em;
		margin: auto;
		text-align: center;
		font-size: 1.4em;
		font-weight: bold;
		/* height: 30vh; */
	}
	.clickable {
		cursor: pointer;
	}
	.clickable:hover{
		outline: 1px solid var(--selection);
	}
	.element {
		position: relative;
		height: 300px;
		max-width: 300px;
	}
</style>
