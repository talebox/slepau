<script>
	/**
	 * **A conversation's row in the drawer** — one face, one name, and the
	 * facts the box answered with: the name the tab's own rule gave it
	 * (`lib/rooms.js::tab_title`; `store.js`'s `row_view` carries the rest),
	 * the last line under it when there is one (`Summary.last`, §3), when, the
	 * box's unread dot, and the row's own acts behind the hand.
	 *
	 * One row for every chat, whichever partition it stands in: a person's
	 * channel, a group, one of the box's own threads — and the box's mark only
	 * on a thread of hers (`row.box`, `lib/rooms.js::box_thread`). The rows a
	 * fresh draft stands as (a person you have no channel with, the box's own
	 * new-thread row) are not this: there is no conversation to draw.
	 *
	 * The acts are **marks**, their names in the title and the aria-label
	 * (`docs/ui/plan.md` §The chat's own silence), and a chat with another
	 * person is not renamed (`renamable`): its name is who it is with. The
	 * rename/delete transients are the drawer's state, passed in — this
	 * component owns nothing but the drawing.
	 */
	import { renamable } from "./lib/rooms.js"
	import { when } from "./lib/time.js"
	import ActIcon from "./ActIcon.svelte"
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
	export let me = ""
	export let active = false
	export let renaming = false
	export let confirming = false
	export let rename_text = ""
	export let on_open = () => {}
	export let on_rename = () => {}
	export let on_rename_end = () => {}
	export let on_rename_cancel = () => {}
	export let on_ask_delete = () => {}
	export let on_delete = () => {}
	export let on_keep = () => {}

	const select_all = (el) => {
		el.focus()
		el.select()
	}

	function rename_key(e) {
		e.stopPropagation()
		if (e.key === "Enter") {
			e.preventDefault()
			on_rename_end()
		} else if (e.key === "Escape") on_rename_cancel()
	}

	/** A row whose own controls are out (renaming, or asking to be deleted) is
	 *  not a door to anything: the click belongs to the row that is asking. */
	function pick() {
		if (renaming || confirming) return
		on_open()
	}

	$: at = row.at ? when(row.at) : null
</script>

<div
	class="conv-item"
	role="button"
	tabindex="0"
	class:active
	class:box={row.box}
	class:confirming
	on:click={pick}
	on:keydown={(e) => e.key === "Enter" && pick()}
>
	{#if conv.running}
		<span class="conv-spinner" />
	{/if}
	{#if renaming}
		<input
			class="conv-rename"
			bind:value={rename_text}
			use:select_all
			maxlength="80"
			placeholder={row.title}
			on:keydown={rename_key}
			on:blur={on_rename_end}
			on:click|stopPropagation
		/>
	{:else if confirming}
		<span class="conv-title">Delete this chat?</span>
		<button class="conv-act yes" on:click|stopPropagation={on_delete}>Delete</button>
		<button class="conv-act" on:click|stopPropagation={on_keep}>Keep</button>
	{:else}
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
		<span class="conv-acts">
			<!-- The acts are **marks**, and their names are the title and the
			     aria-label (`docs/ui/plan.md` §The chat's own silence): a pencil
			     says rename, a bin says delete. `✕` is kept for *closing* things,
			     never for a delete.

			     **A chat with another person is not renamed** (the owner's ruling,
			     WhatsApp's and ours): its name is who it is with, and the pencil
			     is not drawn where what it writes is read by nothing
			     (`lib/rooms.js::renamable`). A group's name is the group's own,
			     and the box's threads are yours alone. -->
			{#if renamable(conv.members, me)}
				<button
					class="conv-act"
					title={conv.running ? "Still answering" : "Rename"}
					aria-label="Rename"
					disabled={conv.running}
					on:click|stopPropagation={on_rename}
				><ActIcon id="edit" /></button>
			{/if}
			<button
				class="conv-act"
				title="Delete"
				aria-label="Delete"
				on:click|stopPropagation={on_ask_delete}
			><ActIcon id="delete" /></button>
		</span>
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
