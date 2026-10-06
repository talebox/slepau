<script>
	import { CHUNK } from "@stores/resources/chunk.ts"
	import { at } from "../base";
	import { slide, fade } from "svelte/transition";
	import { flip } from "svelte/animate";
	import { navigate } from "routing";
	import { actions, db, editing_id$, local_settings$, marks } from "../store";
	import { in_front, read_place } from "../read";
	import { scaffold_ink } from "../scaffold";
	import SelectedButtons from "@comps/SelectedButtons.svelte";
	import * as s from "./Well.module.scss";
	import Chunks from "../comps/Chunks.svelte";
	import Receipts from "../comps/Receipts.svelte";
	import { onDestroy, onMount, setContext } from "svelte";
	import { passed_since_pretty } from "@utils/utils";
	import { Link } from "routing";

	// VVVVV This is Common to Views VVVVV
	export let id = "";

	const root = { id: "", props: { title: "Root" } };
	let nodes = undefined,
		parents = [root];
	// **Born unanswered, on purpose.** `{ init: null }` was a dead option —
	// the store API never read `init` — and `init_with: null` would be worse
	// than dead: `request_sub` re-asks a view that still holds `undefined`
	// (`@stores/socket`), which is the one net the app's bridge socket has,
	// and a `null` seed would switch it off. `{#if nodes}` is the guard that
	// keeps the empty well's ghost off the screen either way.
	$: view$ = db.subscribeTo(CHUNK.view_well(id || null));

	$: {
		if ($view$) {
			let father = $view$?.[0];
			let children = $view$?.[1] ?? [];
			parents = father ? [father, root] : [root];
			nodes = children;
		}
	}

	// ── Marking the notes read (`docs/notes.md`, "What is new for me") ──
	// The well is the listing the member reads — the island's landing route —
	// so it is the scene: what this level drew (`drawn`), while it is in front,
	// ~1 s debounced, and on the way out. `read.js` says which place a drawn
	// list names; this only decides *when* to say it. **A read you did not do
	// is worse than a gear you did not clear** — a hidden window, an unfocused
	// one, or the well behind another island marks nothing.
	//
	// One level, honestly: the well draws one level of `views/well/{id}`
	// children (`nodes`, each a `[view, children]` pair), so the place this
	// page can raise is the newest `modified` among *them* — a note only a
	// deeper level draws is a note nobody here was shown. `ViewType::Well`
	// rows carry `modified` (`db/view.rs`). Never the box's own `place` and
	// never a number past what was drawn: a place the member was not shown is
	// a read nobody did.
	$: drawn = (nodes ?? []).map((row) => row[0]);
	let front = in_front();
	$: if (front) marks.mark(read_place(drawn));

	// In front is "the window is visible and focused", read at the moment it
	// is asked: the page hears about it on the two events below, and a blur or
	// a hidden tab that finds a mark still owed says it now, while it is
	// honestly a place this device drew.
	function sync_front() {
		const was = front;
		front = in_front();
		if (was && !front) marks.flush();
	}

	onMount(sync_front);
	// Leaving the well — the tab, the island, a page load — spends the mark
	// now rather than losing the rows just drawn.
	onDestroy(() => marks.flush());

	let selected = undefined;

	const on_remove = () =>
		actions.chunks.del(selected).then(() => (selected = undefined));
	// A new note under this one: a *field* create (`store.js`), so where it
	// hangs is `parents` — the same edge the `-> id` in a line 1 used to spell.
	const on_add = () => {
		actions.chunks.new({ title: "New Chunk", parents: id ? [id] : [] });
	};
	const on_click = (node) => {
		if (!node) return;
		if (selected) {
			if (!node.id) return;
			if (selected.includes(node.id))
				selected = selected.filter((v) => v !== node.id);
			else {
				selected.push(node.id);
				selected = selected;
			}
		}
	};

	setContext("view_type", "well");
	// ^^^^ This is Common to Views ^^^^

	// ── The cards' two zones, and their own retirement ──────────────────
	// **The ink each half draws its icon with** (`../scaffold`): how much is
	// left after this device's uses of it. A device that has never used a
	// zone draws the fresh ink; the tenth use of one takes its icon away.
	$: edit_ink = scaffold_ink($local_settings$.scaffold_edit);
	$: children_ink = scaffold_ink($local_settings$.scaffold_children);

	/** **One use of a zone** — the whole of the counter's wiring; the curve
	 *  is `scaffold.js`'s. Written through the settings store, so the tally
	 *  persists on this device and nowhere else. What it does *not* count: a
	 *  link resolved from inside a note, a keyboard path, a navigation not
	 *  made by this click (the zones are the only callers). */
	const use_zone = (key) =>
		local_settings$.update((s) => ({ ...s, [key]: (s[key] ?? 0) + 1 }));
</script>

<svelte:window on:focus={sync_front} on:blur={sync_front} />
<svelte:document on:visibilitychange={sync_front} />

<div class="breadcrumb" in:slide>
	{#if id}
		<button on:click={() => history.back()} class="back">
			<svg fill="currentColor" viewBox="0 0 16 16">
				<path
					fill-rule="evenodd"
					d="M11.354 1.646a.5.5 0 0 1 0 .708L5.707 8l5.647 5.646a.5.5 0 0 1-.708.708l-6-6a.5.5 0 0 1 0-.708l6-6a.5.5 0 0 1 .708 0z"
				/>
			</svg>
		</button>
	{/if}

	{#each parents.reverse() as parent, i (parent.id)}
		<div
			in:slide
			animate:flip={{ duration: 500 }}
			style={`cursor:pointer;padding-right:.5em`}
			style:font-size={i === parents.length - 1 ? "1.6em" : "1em"}
			style:border-right={i === parents.length - 1
				? "initial"
				: "1px solid #8888"}
		>
			<Link to={at(`/well/${parent.id || ""}`)}>
				{parent.props?.title ??
					"<" +
						passed_since_pretty(
							parent?.props_dynamic?.modified,
						)?.[0] +
						">"}
			</Link>
		</div>
	{/each}
	<!-- The one quiet door to what you deleted lately; the drawer has the rest -->
	<a
		class="trash"
		href={at("/trash")}
		title="What you deleted lately"
		on:click|stopPropagation|preventDefault={() => navigate(at("/trash"))}>Trash</a
	>
</div>

<div class="container">
	<Receipts />
	{#if nodes}
		{#if nodes.length}
			<Chunks chunks={nodes.map((v) => v[0])} {selected} let:chunk>
				<div class="clickable" on:click={() => on_click(chunk)}>
					{#if !selected}
						<div
							class={s.left}
							style="background-color: oklch(from green l c h / {0.1 * edit_ink});"
							on:click|stopPropagation={() => {
								use_zone("scaffold_edit");
								$editing_id$ = chunk.id;
							}}
						>
							<!-- The pencil: this half opens the note in the editor.
							     `scaffold_ink` dims it use by use, and at ten it is
							     gone (`../scaffold`). -->
							<svg
								aria-hidden="true"
								fill="currentColor"
								viewBox="0 0 16 16"
								style:opacity={edit_ink}
							>
								<path
									d="M12.146.146a.5.5 0 0 1 .708 0l3 3a.5.5 0 0 1 0 .708l-10 10a.5.5 0 0 1-.168.11l-5 2a.5.5 0 0 1-.65-.65l2-5a.5.5 0 0 1 .11-.168l10-10zM11.207 2.5 13.5 4.793 14.793 3.5 12.5 1.207zm1.586 3L10.5 3.207 4 9.707V10h.5a.5.5 0 0 1 .5.5v.5h.5a.5.5 0 0 1 .5.5v.5h.293zm-9.761 5.175-.106.106-1.528 3.821 3.821-1.528.106-.106A.5.5 0 0 1 5 12.5V12h-.5a.5.5 0 0 1-.5-.5V11h-.5a.5.5 0 0 1-.468-.325z"
								/>
							</svg>
						</div>
						<div
							class={s.right}
							style="background-color: oklch(from blue l c h / {0.1 * children_ink});"
							on:click|stopPropagation={() => {
								use_zone("scaffold_children");
								navigate(chunk.id);
							}}
						>
							<!-- The children glyph: a dash with three dots under it,
							     as the owner drew it. It retires like the pencil. -->
							<svg
								aria-hidden="true"
								fill="currentColor"
								viewBox="0 0 16 16"
								style:opacity={children_ink}
							>
								<path d="M2 4.6h12v1.2H2z" />
								<circle cx="3.6" cy="10.4" r="1.2" />
								<circle cx="8" cy="10.4" r="1.2" />
								<circle cx="12.4" cy="10.4" r="1.2" />
							</svg>
						</div>
					{/if}
				</div>
			</Chunks>
		{:else}
			<!-- An empty well is one ghost card in the cards' own grid: the well's
			     shape drawn dashed, the plus where a card's picture would be. The
			     shape is the invitation; the label is for those who cannot see it
			     (`docs/ui/plan.md`). -->
			<div style="gap: 20px; padding: 12px" class="grid-r">
				<button
					class="ghost"
					on:click={on_add}
					aria-label="Write the first note"
				>
					<svg aria-hidden="true" fill="currentColor" viewBox="0 0 16 16">
						<path
							fill-rule="evenodd"
							d="M8 2a.5.5 0 0 1 .5.5v5h5a.5.5 0 0 1 0 1h-5v5a.5.5 0 0 1-1 0v-5h-5a.5.5 0 0 1 0-1h5v-5A.5.5 0 0 1 8 2Z"
						/>
					</svg>
				</button>
			</div>
		{/if}
	{/if}
</div>

<SelectedButtons bind:selected {on_add} {on_remove} />

<slot />

<style>
	.clickable {
		position: absolute;
		width: 100%;
		height: 100%;
		top: 0;
		left: 0;
	}
	.back {
		position: absolute;
		/* Absolute, so the bar's padding cannot place it: it names the same
		   notch the crumb's contents do, and takes the same beat to follow the
		   gear. */
		left: var(--gear-notch-w, 0px);
		transition: left 0.1s linear;
		top: 0;
		height: 100%;
		border-radius: 0;
		background: var(--background-transparent-2);
	}
	/* The notch discipline (docs/ui/chrome.md): the corner belongs to the gear
	   by decree — the crumb's *contents* start past it and follow it out on a
	   visit — and the serration is status-bar-class, so the bar pads it like
	   one. Standalone door: no machine, no vars, no-op. */
	.breadcrumb {
		position: fixed;
		/* **A ground, not a wash.** The bar does not scroll, so a card that
		   scrolls under it lays its heading behind this background — and at
		   `--background-transparent`'s 80% that heading read straight through
		   the crumb as grey ghost text over the note's own title (owner,
		   2026-10-06: *why does this specific instance look so ugly*). The bar
		   is the one surface that stays put while a well scrolls, so it holds
		   ground; a desk keeps its wash (below), where the blur smears what
		   passes under it instead of spelling it out. */
		background: var(--background);
		top: 0;
		/* **The ground spans the whole top row; only the contents follow the
		   gear.** `left: var(--gear-notch-w)` moved the bar itself, which left
		   the strip under the gear unpainted — whatever the bar was meant to
		   cover showed through beside the crumb. The padding is what follows
		   now, so the crumb still clears the gear. */
		left: 0;
		padding-left: var(--gear-notch-w, 0px);
		height: 70px;
		padding-top: var(--serration-h, 0px);
		transition: padding-left 0.1s linear;
		/* padding-block: 1em; */
		gap: 0.7em;
		right: 0;
		display: flex;
		flex-flow: row nowrap;
		justify-content: center;
		align-items: center;
		overflow: hidden;
		z-index: 1;
	}
	/* To disable blurring on slow mobile devices */
	@media (hover: hover) and (pointer: fine) {
		@supports (backdrop-filter: blur(5px)) {
			.breadcrumb {
				backdrop-filter: blur(8px);
				/* **A desk's crumb is a wash over the notes, never the plate the
				   touch branch wears** (`--background-transparent`'s 80%: on a
				   coarse pointer the bar is the one thing that stays put, so it
				   holds its ground). The pair the shared sheet mints for this,
				   `--background-transparent-2`, is 13% — so thin that a bar with
				   a blur under it read as nothing at all (owner, 2026-10-06:
				   *make that breadcrumb a tad more prominent when non-touch*).
				   Same ground, a share the eye can find, and the number is this
				   file's to tune: 13% was the floor, 80% is the plate. */
				background: color-mix(
					in srgb,
					var(--background-transparent) 45%,
					transparent
				);
			}
		}
	}
	.breadcrumb > * {
		margin: 0;
	}
	.trash {
		position: absolute;
		right: 0;
		top: var(--serration-h, 0px);
		height: calc(100% - var(--serration-h, 0px));
		display: flex;
		align-items: center;
		padding-inline: 1em;
		font-size: 0.85em;
		opacity: 0.6;
		color: inherit;
		text-decoration: none;
	}
	.trash:hover {
		opacity: 1;
	}
	.breadcrumb * {
		transition: font-size 0.5s;
	}
	.container {
		padding-top: 80px;
	}
	/* An empty well wears the well's own card, undrawn: dashed, a plus where
	   a card's picture would be — the door into writing the first note. The
	   measurements are `Chunks.svelte`'s `.chunk` (min 200px / max 270px),
	   so the ghost sits in the grid at exactly a card's size. */
	.ghost {
		min-height: 200px;
		max-height: 270px;
		width: 100%;
		display: grid;
		place-items: center;
		border: 2px dashed var(--border);
		border-radius: 2em;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
	}
	.ghost:hover {
		border-color: var(--text-muted);
		color: var(--text-main);
	}
	.ghost svg {
		width: 2em;
		height: 2em;
	}
</style>
