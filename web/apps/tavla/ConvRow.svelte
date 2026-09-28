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
	import LyraMark from "./LyraMark.svelte"
	import UserImg from "@comps/UserImg.svelte"

	export let conv
	/** The facts the tab's rule named it with: `{title, dot, preview, at, box}`. */
	export let row
	/** The room's first person besides you — the face the row draws. `""` for
	 *  a room with nobody else (the box's own thread wears her mark). */
	export let who = ""
	export let photo
	export let assistant = ""
	export let active = false
	export let on_open = () => {}

	$: at = row.at ? when(row.at) : null
</script>

<div
	class="conv-item"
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
	<!-- **One face and one name, every row** — the title's own story
	     (`lib/rooms.js`, `tab_title`: a one-to-one the person, the box's
	     thread its own name, a room its people) said again at a glance: the
	     box's rows wear her mark, a person's their own disc (`UserImg` — the
	     photo auth holds, or the mark their name draws), a room the first of
	     its people, which is the name its title begins with. -->
	{#if row.box && assistant}
		<LyraMark size={22} />
	{:else if who}
		<UserImg size={22} user={who} {photo} />
	{/if}
	{#if row.dot}
		<!-- The member's own dot (`docs/tavla.md` §5): the box's `unread`,
		     cleared the moment this device says what it has rendered. -->
		<span class="conv-dot" role="img" aria-label="Unread" />
	{/if}
	<span class="conv-text">
		<span class="conv-title">{row.title}</span>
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
