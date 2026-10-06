<script>
	import { at } from "../base";
	import "./Chunk.css";
	import { getContext, onDestroy } from "svelte";
	import { navigate } from "routing";
	import { bodyToHtml } from "@utils/formatting";
	import { passed_since_pretty, stringToColour } from "@utils/utils";
	import { has_news } from "@utils/news";
	import { freshness } from "./freshness";

	import UserPhotos from "./UserPhotos.svelte";
	import PendingCheck from "./PendingCheck.svelte";
	export let chunk;
	export let selected = false,
		selectable = false;
	const view_type = getContext("view_type");
	// A conflict copy surfaces in place, right where its original lives
	$: conflict_of = chunk?.conflict_of ?? chunk?.props?.conflict_of;
	// This node took the last write for an owner it couldn't reach and is
	// holding it (shared-stage mode). It is on screen because campers must
	// see each other's notes; it is badged because the node that owns this
	// dataset has not seen it yet.
	$: staged = chunk?.staged;
	$: modified =
		(view_type === "well" ? chunk?.props_dynamic?.modified : undefined) ??
		chunk?.modified;

	let mstring;
	let clear;
	function update(modified) {
		clearTimeout(clear);
		let m_d = passed_since_pretty(modified);
		if (m_d) {
			const [v, delay_ms] = m_d;
			mstring = v;
			// if (process.env.NODE_ENV === "development") {
			// 	console.log("Delaying ", delay_ms);
			// }
			clear = setTimeout(() => update(modified), delay_ms);
		}
	}
	$: update(modified);
	onDestroy(() => clearTimeout(clear));
</script>

<div
	class={"chunk"}
	style={`border-radius: ${chunk?.children
		? "2em"
		: ".7em"}; --fresh: ${freshness(modified)};`}
	title={mstring ? `modified ${mstring} ago` : undefined}
	class:selected
	class:selectable
	class:conflict={conflict_of}
	class:staged
	class:unread={has_news(chunk)}
>
	<!-- The title came in with the excerpt before v2, because line 1 *was*
	     the value's first line. It is a field now (`props.title`), and a body
	     excerpt starts below it, so a card says it out loud. A Notes row
	     carries no props, and a body with no title above it is honest. -->
	{#if chunk?.props?.title}
		<h1 class="title">{chunk.props.title}</h1>
	{/if}
	<!-- The body a card shows is a field: `body` is the view's own excerpt
	     (`value_short` is a body excerpt now), and a row synthesized from a
	     cached write carries `value` for the same reason. Either way it is a
	     body — line 1 is the title and the block is metadata, and neither is
	     in a card's hands (`docs/notes.md`). -->
	{#if chunk?.body || chunk?.value}
		{@html bodyToHtml(chunk.body ?? chunk.value)}
	{/if}

	<slot />

	<div class="top-tags">
		<PendingCheck id={chunk?.id} />
		{#if staged}
			<span
				class="staged-tag"
				title="Held here for the box that owns it, which this one can't reach. It will be sent when they meet again — nothing is merged in the meantime."
			>
				⛺
			</span>
		{/if}
		{#if conflict_of}
			<a
				class="conflict-tag"
				href={at("/conflicts")}
				title={`Conflict copy of ${conflict_of}. Nothing was merged — resolve it in the inbox.`}
				on:click|stopPropagation|preventDefault={() =>
					navigate(at("/conflicts"))}
			>
				⚠️
			</a>
		{/if}
		<slot {chunk} name="top-tags" />
	</div>
	<div class="bottom-tags">
		<slot name="bottom-tags" />
		{#if chunk?.props?.access?.length}
			<div class="photos">
				<UserPhotos {chunk} />
			</div>
		{/if}
		{#if chunk?.access}
			<div class="tag icon">
				{#if chunk.access === "Read"}
					<svg fill="currentColor" viewBox="0 0 16 16">
						<path
							d="M16 8s-3-5.5-8-5.5S0 8 0 8s3 5.5 8 5.5S16 8 16 8M1.173 8a13.133 13.133 0 0 1 1.66-2.043C4.12 4.668 5.88 3.5 8 3.5c2.12 0 3.879 1.168 5.168 2.457A13.133 13.133 0 0 1 14.828 8c-.058.087-.122.183-.195.288-.335.48-.83 1.12-1.465 1.755C11.879 11.332 10.119 12.5 8 12.5c-2.12 0-3.879-1.168-5.168-2.457A13.134 13.134 0 0 1 1.172 8z"
						/>
						<path
							d="M8 5.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5M4.5 8a3.5 3.5 0 1 1 7 0 3.5 3.5 0 0 1-7 0"
						/>
					</svg>
				{:else if chunk.access === "Write"}
					<svg fill="currentColor" viewBox="0 0 16 16" style="padding:2px">
						<path
							d="M12.146.146a.5.5 0 0 1 .708 0l3 3a.5.5 0 0 1 0 .708l-10 10a.5.5 0 0 1-.168.11l-5 2a.5.5 0 0 1-.65-.65l2-5a.5.5 0 0 1 .11-.168l10-10zM11.207 2.5 13.5 4.793 14.793 3.5 12.5 1.207zm1.586 3L10.5 3.207 4 9.707V10h.5a.5.5 0 0 1 .5.5v.5h.5a.5.5 0 0 1 .5.5v.5h.293zm-9.761 5.175-.106.106-1.528 3.821 3.821-1.528.106-.106A.5.5 0 0 1 5 12.5V12h-.5a.5.5 0 0 1-.5-.5V11h-.5a.5.5 0 0 1-.468-.325z"
						/>
					</svg>
				{:else if chunk.access === "Admin"}
					<svg fill="currentColor" viewBox="0 0 16 16">
						<path
							d="M0 8a4 4 0 0 1 7.465-2H14a.5.5 0 0 1 .354.146l1.5 1.5a.5.5 0 0 1 0 .708l-1.5 1.5a.5.5 0 0 1-.708 0L13 9.207l-.646.647a.5.5 0 0 1-.708 0L11 9.207l-.646.647a.5.5 0 0 1-.708 0L9 9.207l-.646.647A.5.5 0 0 1 8 10h-.535A4 4 0 0 1 0 8m4-3a3 3 0 1 0 2.712 4.285A.5.5 0 0 1 7.163 9h.63l.853-.854a.5.5 0 0 1 .708 0l.646.647.646-.647a.5.5 0 0 1 .708 0l.646.647.646-.647a.5.5 0 0 1 .708 0l.646.647.793-.793-1-1h-6.63a.5.5 0 0 1-.451-.285A3 3 0 0 0 4 5"
						/>
						<path d="M4 8a1 1 0 1 1-2 0 1 1 0 0 1 2 0" />
					</svg>
				{/if}
			</div>
		{/if}
		<!-- The age used to sit here as an unlabeled code (`4 d`, `2.4 M`).
		     The card's edge carries it now (`--fresh`), and the sentence stays
		     for the people who must read it — a tooltip and a screen reader. -->
		{#if mstring}
			<span class="said">modified {mstring} ago</span>
		{/if}
	</div>
</div>

<style>
	.chunk {
		background: var(--background-alt);
		border-radius: 2em;

		/* Freshness is the card's own edge: a hairline of the accent whose
		   alpha is the write's age (`freshness(modified)`, 0..1) — the same
		   value the well sorts by, said without a word. At 0 it is a fully
		   transparent border, so a cold card adds no line. Static on purpose:
		   the edge is a state, not a motion. */
		border: 1px solid
			color-mix(
				in srgb,
				var(--selection) calc(var(--fresh, 0) * 40%),
				transparent
			);

		/* white-space: nowrap; */

		transition: box-shadow 0.1s;
		/* outline: var(--border) solid 1px; */

		padding: 1em;

		overflow: hidden;
		cursor: pointer;
		font-size: 0.9em;

		position: absolute;
		top: 0;
		left: 0;
		width: 100%;
		height: 100%;
	}
	.chunk:hover {
		background: var(--background);
	}
	/* **A card with news at or below it says so in bold** — the same word the
	   gear uses for new (`@utils/news::BOLD`), the title's own weight and not a
	   dot beside it. h1 is 600 here (`water.css`), so `bold` is 700: heavier,
	   not just heavier than nothing. A Notes row's `unread` is that note; a well
	   card's is that note or anything under it, so the well bolds the parents
	   the owner asked about. */
	.chunk.unread .title {
		font-weight: bold;
	}
	.chunk.conflict {
		outline: 2px dashed #d2b42d;
		outline-offset: -2px;
	}
	/* Provisional, not lost: dotted rather than the conflict's dashed, and
		 a cooler colour, so the two states never read as the same warning. */
	.chunk.staged {
		outline: 2px dotted #4d8fd2;
		outline-offset: -2px;
	}
	.top-tags,
	.bottom-tags {
		pointer-events: none;
		display: flex;
		flex-direction: column;
		position: absolute;
		/* overflow-x: hidden; */
		background: var(--background);
	}

	/* @media (hover: hover) and (pointer: fine) {
		@supports (backdrop-filter: blur(12px)) {
			.top-tags,
			.bottom-tags {
				backdrop-filter: blur(12px);
				background: var(--background-transparent-2);
			}
		}
	} */
	.top-tags {
		right: 0;
		top: 0;
		border-bottom-left-radius: 0.7em;
	}
	.bottom-tags {
		right: 0;
		bottom: 0;
		border-top-left-radius: 0.7em;
		opacity: 0.5;
		transition: opacity 200ms;
	}
	.chunk:hover .bottom-tags {
		opacity: 1;
	}
	@media (hover: hover) and (pointer: fine) {
		.bottom-tags {
			opacity: 0.2;
		}
		.chunk:hover .bottom-tags {
			opacity: 1;
		}
	}

	.photos,
	.tag {
		display: flex;
		justify-content: center;
		align-items: center;
		--size: 45px;
		width: var(--size);
		height: var(--size);
	}
	.photos {
		flex-wrap: wrap;
		position: absolute;
		gap: 2px;
		right: 2px;
		top: calc(var(--size) * -1 - 2px);
	}
	.tag.icon {
		padding: 8px;
	}
	/* The age, said rather than shown: the edge already carries it, the
	   `title` repeats it at the pointer, and this is what a screen reader
	   gets. The standard clip recipe — a node a person never sees. */
	.said {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
	}
	/* The tags row ignores the pointer; this one wants it */
	.conflict-tag {
		pointer-events: auto;
		text-align: center;
		text-decoration: none;
		padding: 6px;
		font-size: 1.1em;
	}
	/* No link behind it: there is nothing for a human to resolve, only
		 something to know. */
	.staged-tag {
		text-align: center;
		padding: 6px;
		font-size: 1.1em;
	}
</style>
