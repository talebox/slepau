<script>
	/**
	 * **A conversation's row in the drawer** — one face, one name, and the
	 * facts the box answered with: the name the tab's own rule gave it
	 * (`lib/rooms.js::tab_title`; `store.js`'s `row_view` carries the rest),
	 * the last line under it when there is one (`Summary.last`, §3), when, and
	 * the box's unread dot.
	 *
	 * One row for every chat, whichever partition it stands in: a person's
	 * channel, a group, one of the box's own threads — and the box's mark only
	 * on a thread of hers (`row.box`, `lib/rooms.js::box_thread`). The rows a
	 * fresh draft stands as (a person you have no channel with, the box's own
	 * new-thread row, the group door) are not this: there is no conversation to
	 * draw.
	 *
	 * **A row is a door, nothing else** (the owner's ruling): the pencil and the
	 * bin that used to hang on it are gone. A chat's name is set — and the
	 * chat itself deleted — on its own settings screen (`ChatSettings.svelte`,
	 * `Settings` in the chat header's `⋯` menu), which is where a chat that
	 * does not exist yet, or that you are not in, simply has nothing to say.
	 */
	import { when } from "./lib/time.js"
	import { chat_face } from "./lib/face.js"
	import FaceStack from "@comps/FaceStack.svelte"
	import LyraMark from "./LyraMark.svelte"

	export let conv
	/** The facts the tab's rule named it with: `{title, dot, preview, at, box}`. */
	export let row
	/** **The room's people besides you, as faces** (`lib/rooms.js::faces_of`): one
	 *  disc for a channel with a person, **a stack for a group** — and a group is
	 *  exactly a room whose row says more than one, because a pair has one channel
	 *  of its own and stands as that person's row (`lib/rooms.js::people_rows`).
	 *  `[]` for the box's own thread: it wears her mark instead. */
	export let faces = []
	export let assistant = ""
	export let active = false
	/** **The list's head row takes the corner's dodge with the search** on a phone
	 *  (`Sidebar.svelte`'s `notch_head`: the parked gear stands over the list's
	 *  top, so the row under the search field wears `.notch-clear` too). A prop
	 *  and not a rule of its own: the row at the head of a list is the list's
	 *  fact, not this row's. */
	export let notch_clear = false
	export let on_open = () => {}

	$: at = row.at ? when(row.at) : null
	/** **The chat's own face** (`lib/face.js::chat_face`, `docs/tavla.md` §0):
	 *  a chat the box named itself once carries `<emoji> <title>` in its own
	 *  title, and the emoji is the face it wears where her generic mark stood —
	 *  with the words alone in the name beside it, never the emoji twice.
	 *  **Only a chat that is hers** ([`chat_face`]'s `hers`, `row.box`): a group's
	 *  mark is its own people (`FaceStack.svelte`), so its title keeps whatever
	 *  it carries, emoji and all. */
	$: face = chat_face(row.title, row.box)
</script>

<div
	class="conv-item"
	class:notch-clear={notch_clear}
	role="button"
	tabindex="0"
	class:active
	class:box={row.box}
	on:click={on_open}
	on:keydown={(e) => e.key === "Enter" && on_open()}
>
	{#if conv.running}
		<span class="conv-spinner" />
	{/if}
	<!-- **One face, or a room's worth of them** — the title's own story
	     (`lib/rooms.js`, `tab_title`: a one-to-one the person, the box's
	     thread its own name, a room its people) said again at a glance: the
	     box's rows wear her mark — **or the chat's own face, where the chat is
	     hers and named itself once** (`lib/face.js::chat_face`) — a person's their
	     own disc
	     (`UserImg` — the photo auth holds, or the mark their name draws), and a
	     **group wears all of its people**, a stack the header's own line readers
	     already know (`FaceStack.svelte`; the owner's ask, 2026-09-28: *actually
	     show all the participants icons … in a way that won't read as too small
	     or busy*). -->
	{#if row.box && assistant}
		{#if face.face}
			<span class="conv-face" role="img" title={row.title} aria-label={row.title}
				>{face.face}</span
			>
		{:else}
			<LyraMark size={22} />
		{/if}
	{:else if faces.length}
		<FaceStack {faces} last={conv.last?.author} />
	{/if}
	{#if row.dot}
		<!-- The member's own dot (`docs/tavla.md` §5): the box's `unread`,
		     cleared the moment this device says what it has rendered. -->
		<span class="conv-dot" role="img" aria-label="Unread" />
	{/if}
	<span class="conv-text">
		<span class="conv-title">{face.name}</span>
		{#if row.preview}<span class="conv-preview">{row.preview}</span>{/if}
	</span>
	{#if at}
		<!-- When, at the row's outer edge (`Summary.last`, §3) — a date, not
		     "ago" (`docs/ui/plan.md` §The chat's own silence); the instant and
		     the hover are `lib/time.js`'s one rule. -->
		<time class="conv-at" datetime={at.datetime} title={at.title}>{at.text}</time>
	{/if}
</div>

<style>
	/* ── The dot: the box's unread, cleared by the read scene ─────────── */
	:global(main.tavla .sidebar) .conv-dot {
		flex: 0 0 auto;
		width: 0.45rem;
		height: 0.45rem;
		margin: 0 0.1rem;
		border-radius: 999px;
		background: #d0a34c;
	}

	/* **The chat's own face** (`lib/face.js::split_face`): the emoji the title
	   opens with, in her mark's 22px leading slot — the row's own text size, a
	   shade up, so it reads as a mark and not as a word. */
	:global(main.tavla .sidebar) .conv-face {
		flex: 0 0 auto;
		width: 1.375rem;
		font-size: 1.1rem;
		line-height: 1;
		text-align: center;
	}

	/* The row's second line: what was last said (`Summary.last`), dim under the
	   name — clipped to one line like the name itself. */
	:global(main.tavla .sidebar) .conv-preview {
		font-size: 0.75rem;
		opacity: 0.6;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
</style>
