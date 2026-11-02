<script>
	import { at } from "../base";
	import "./Chunk.css";
	import { afterUpdate, getContext, onDestroy } from "svelte";
	import { navigate } from "routing";
	import { bodyToHtml } from "@utils/formatting";
	import { media_html } from "@utils/media_html";
	import { passed_since_pretty, stringToColour } from "@utils/utils";
	import { has_news } from "@utils/news";
	import { freshness } from "./freshness";

	import FaceStack from "@comps/FaceStack.svelte";
	import Player from "@comps/Player.svelte";
	import { user_data } from "../store";
	import { user_claims } from "@stores/user";
	import { owner_face } from "./faces";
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
	/** The face — the box the card's own edge cuts (the markup below). */
	let face;
	/** Is the face cut, or do the words fit? See `judge`. */
	let cut = false;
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

	// The corner's one glance (the owner's ruling, 2026-10-06): **whose note
	// this is** — the owner's face, and none when the owner is you
	// (`faces.js`::owner_face). The photo is the box's
	// (`user_data.get_photos`), so a real face still leads. Who *else* can see
	// the note, with their rings and levels, is `ChunkDetails`'s list, one tap
	// away — not a corner's.
	$: faces = user_data.get_photos(
		owner_face(chunk?.owner, user_claims.user).map((f) => f.user)
	);

	// **A card is a fixed height and a note is often longer than it**: the box
	// is 200–270px (`Chunks.svelte`), while what the view hands a card is an
	// *excerpt* — ten lines or two hundred characters, whichever ends first
	// (`slepau/chunk/src/db/view.rs::excerpt`) — so a note with more words than
	// the card holds is chopped mid-line at the card's own edge. `cut` says
	// whether that is happening, and the sheet fades the edge only while it
	// is (`.face.cut`): a card whose words fit wears no fade, because a fade
	// over words that end in the middle of a card is an edge that lies.
	// The browser's own two numbers are the answer — never a guess at the
	// words. `apps/tavla/lib/long.js` asks the same question of a message body
	// before it folds it; the two islands share no code, so the question is
	// asked here again, in that module's own words.
	const judge = () => {
		cut = !!face && face.scrollHeight > face.clientHeight;
	};
	// **The measure's own re-take.** `afterUpdate` is the words changing —
	// longer text in the same box, a title that wraps to a second line — and
	// the shell is the box changing under them: a redrawn grid, a font
	// arriving, a card that grew because its row did. The browser's layout
	// signal, never a scroll and never a guess (`apps/tavla/lib/re_size.js`,
	// the same shell).
	const watch = (node) => {
		const seen =
			typeof ResizeObserver === "function"
				? new ResizeObserver(judge)
				: null;
		seen?.observe(node);
		return { destroy: () => seen?.disconnect() };
	};
	afterUpdate(judge);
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
	class:with-children={chunk?.children}
	class:unread={has_news(chunk)}
>
	<!-- **The face is the box the card's own edge cuts** — the title and the
	     body — and it fades where it is cut, so a long note dissolves into the
	     card's ground instead of being sliced through a line mid-glyph
	     (`.face.cut` below; `judge` is what tells it there is more). The corner
	     (`.bottom-tags`) stands outside it, so the faces and the age never
	     dissolve. Placed rather than in flow because a mask fades *its own*
	     box and the words must be cut where the card cuts them: `bottom: 0` is
	     that line (the card's padding box, which is where its own
	     `overflow: hidden` clips — so nothing about where a card's words stop
	     moves), and `--pad` is the card's own padding, one copy. -->
	<div class="face" class:cut bind:this={face} use:watch>
		<!-- The title came in with the excerpt before v2, because line 1 *was*
		     the value's first line. It is a field now (`props.title`), and a body
		     excerpt starts below it, so a card says it out loud. Every listing that
		     draws a note carries that title (`view.rs` — the Notes arm carries only
		     it), so a body with no title above it is a value whose line 1 is no
		     heading: a heading-less draft, honestly blank. -->
		{#if chunk?.props?.title}
			<h1 class="title">{chunk.props.title}</h1>
		{/if}
		<!-- The body a card shows is a field: `body` is the view's own excerpt
		     (`value_short` is a body excerpt now), and a row synthesized from a
		     cached write carries `value` for the same reason. Either way it is a
		     body — line 1 is the title and the block is metadata, and neither is
		     in a card's hands (`docs/notes.md`). -->
		{#if chunk?.body || chunk?.value}
			<!-- The body's own box, watched: more words make it taller, which is
			     one of the two ways `cut` can change. **A note's media is dressed
			     here** (`@utils/media_html`): the formatter's native `<audio>`/
			     `<video>`/`<img>` are drawn in the house's ink and asked at the
			     ladder's own rungs, so a card is the same object the note is. A
			     sound lives on the shell's one element (`@stores/sound`), so
			     recycling this card cannot cut it. -->
			<div class="words" use:watch use:media_html={{ Player, inert: true }}>
				{@html bodyToHtml(chunk.body ?? chunk.value)}
			</div>
		{/if}
	</div>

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
		<!-- **Whose note this is**, in the house's own stack (`FaceStack.svelte`),
		     inside the card's own corner: the owner's one face, and none when it
		     is your own note (`faces.js`::owner_face). The full list of who can
		     see it is `ChunkDetails`'s panel, one tap away. **No permission is
		     shown at all** — the eye, the pencil and the key are gone (the
		     owner's ruling, 2026-10-06). **What comes next here** is the owner's
		     later ask — *other ways to show more information visually without
		     clutter*: a mark for whose device this is, or how fresh the write,
		     would stand in this corner. -->
		{#if faces.length}
			<FaceStack {faces} />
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

		/* **One copy of the card's own padding** — the inset `.face` is placed
		   by — and **how far a cut dissolves**: 2rem, the fold's own sliver in
		   a body's last line (`apps/tavla/lib/long.js::FADE_REM`), on a card
		   that is 200–270px tall. */
		--pad: 1em;
		--cut-fade: 2rem;
		padding: var(--pad);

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
	/* **The face: the words, cut at the card's own edge.** It is the title and
	   the body, one box, and it ends exactly where the card clips
	   (`bottom: 0` — the card's padding box), so the words stop where they
	   always did and the mask below has the card's edge to fade at. The
	   corner tags and the markup a caller slots in (the card's doors) stay
	   outside it: position is what keeps them above it as well as unmasked. */
	.face {
		position: absolute;
		top: var(--pad);
		left: var(--pad);
		right: var(--pad);
		bottom: 0;
		overflow: hidden;
	}
	/* **A body's player owns its band, and offers nothing to press** (owner,
	   2026-11-01). The card's two halves are absolutely positioned siblings over
	   the whole card, so they painted *across* the strip — the pencil and the
	   children mark crossed the pill's own edge, and the save chip read as if it
	   were behind them. So the dressed body is lifted above them for painting.
	   And it is **inert**: a card in a well is a door into the note, and its
	   sound is a picture of the note's body until the note is opened — the
	   preview and a rendered page are where a player is played (`media_html`'s
	   `inert` does the same thing for a keyboard, which `pointer-events` alone
	   cannot). */
	.words :global([data-media-view]) {
		position: relative;
		z-index: 1;
		pointer-events: none;
	}
	/* **A cut is a fade, not an edge** — the house's own idiom
	   (`apps/tavla/index.scss` masks the fold the same way, and for the same
	   reason: the ground under the words is not one colour to lay a gradient
	   in, and this card's moves on hover). Drawn **only where the cut is
	   real** (`cut`, `judge`): a card whose words fit is faded by nothing. */
	.face.cut {
		-webkit-mask-image: linear-gradient(to bottom, #000 calc(100% - var(--cut-fade)), transparent);
		mask-image: linear-gradient(to bottom, #000 calc(100% - var(--cut-fade)), transparent);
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
	/* **The alarms keep their plate; the corner does not** (the owner's ruling,
	   2026-10-06): the conflict and staged marks are states you must see, but the
	   bottom corner stands on the card's own ground now — its old
	   `--background` plate was a hole under a `--background-alt` card, part of
	   why the corner read as ugly. The faces are always read, not dimmed until
	   a hover. */
	.top-tags {
		right: 0;
		top: 0;
		border-bottom-left-radius: 0.7em;
		background: var(--background);
	}
	/* **The corner stands a step in from the card's edge** (the owner's ask,
	   2026-10-06: *they have no margin or spacing to the corner, give it at
	   least 8px bottom/right*): flush in the corner the faces ran into the
	   card's own rounded edge. 8px of the card's ground on both sides — and
	   with no plate of its own (the ruling above) there is no inner corner
	   left for a `border-top-left-radius` to round. */
	.bottom-tags {
		right: 8px;
		bottom: 8px;
	}
	/* **A card with children wears the bigger radius, and its corner pays for
	   it** (owner, 2026-10-06: *make bottom tags separate a bit more from the
	   corner when the chunk card has children (bc of the higher border radius
	   makes it tuch the corner too hard)*). The arc of a `2em` radius comes in
	   toward the corner on its diagonal by about 0.3 × radius
	   (`30px × (1 - 1/√2) ≈ 8.8px`), which is exactly the 8px that clears a
	   `.7em` card — so on a card with children the faces ran into the edge (the
	   inline `border-radius` on `.chunk` is the other half of this fact). 14px
	   is that arc plus the breathing room the small card keeps. */
	.chunk.with-children .bottom-tags {
		right: 14px;
		bottom: 14px;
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
