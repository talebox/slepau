<script>
	/**
	 * **The drawer** — one list, whichever of doors / answers / chats is
	 * standing in it.
	 *
	 * The search's answers *replace* the list while there is a query in it: one
	 * list, one place to look, nothing to close afterwards (the finding is the
	 * box's, `store.js`'s `search_chats`; this side owns the query, the ticket
	 * that makes only the newest answer count, and where the cursor stands —
	 * `lib/search.js`, tested bare). Under the rows are the doors: the box's own
	 * thread, always (`lib/rooms.js`, `box_door`), and the roster's people you
	 * have no thread with yet (`threadless`), and the one row that is not a chat
	 * at all (`+ New group`).
	 *
	 * **The query lives here, so closing the drawer ends it** (§2 trap 5): the
	 * drawer is destroyed while it is shut, the list reopens as the list of
	 * chats, and that is the decided behaviour, not an inheritance — navigation
	 * already cleared the search (`open`, `start_new`).
	 *
	 * The panel is the drawer's too, over `lib/picker.js`'s rules; the App's `+`
	 * in the header reaches it through `open_picker` (`App.svelte` waits a
	 * `tick` for the drawer it opens to mount first). Escape's ladder is the
	 * App's: this answers `escape()` for the one transient it owns.
	 */
	import { onDestroy } from "svelte"
	import Takeover from "@comps/Takeover.svelte"
	import {
		assistant_name, conversations, conversations_arrived, current_id, delete_chat,
		load_people, me$, new_chat, people$, rename_chat, room, row_view, search_chats,
		sidebar_open, start_room, switch_chat, transcript,
	} from "./store.js"
	import { gives_drawer, stands_back, took_drawer } from "./lib/picker.js"
	import { box_door, one_to_one_with, threadless } from "./lib/rooms.js"
	import {
		clean, has_query, is_answered, latest, search_key, split, step,
	} from "./lib/search.js"
	import { when } from "./lib/time.js"
	import Picker from "./Picker.svelte"
	import UserImg from "@comps/UserImg.svelte"
	import Wait from "./Wait.svelte"

	/** Narrow, the drawer is a takeover over the chat (the App's one width
	 *  notion, `App.svelte`). */
	export let narrow = false
	/** In front is "the window is visible and focused" (`lib/read.js`): a row's
	 *  dot is only the box's unread where the app stands in front. */
	export let front = false
	/** Leaving a chat for another: the App's fan-out for everything that
	 *  belonged to the old one — the menus, the rows' controls, the selection —
	 *  and the composer's own blank. */
	export let on_leave = () => {}

	/** Everything that belongs to one row goes with it — the row being renamed
	 *  and the row asking to be deleted. The App's `close_transients` reaches
	 *  this; the panel is deliberately not one of its members. */
	export function close_transients() {
		renaming = null
		confirming = null
	}

	// ── The rows ──────────────────────────────────────────────────────
	/** The roster's people you have **no thread with yet** (`lib/rooms.js`,
	 *  `threadless`): the drawer's dim doors, and how the drawer keeps its
	 *  promise that everyone you can talk to is a row. The box's own door is not
	 *  one of them — it stands whether she has threads or not (`box_door`). */
	$: doors = threadless($people$?.list, $conversations, $me$)

	/** The row being renamed, and the name as typed. */
	let renaming = null
	let rename_text = ""
	/** The row asking "delete this?" */
	let confirming = null

	function start_rename(conv) {
		confirming = null
		renaming = conv.id
		rename_text = conv.title || ""
	}

	function finish_rename() {
		const id = renaming
		renaming = null
		if (id) rename_chat(id, rename_text)
	}

	function rename_key(e) {
		e.stopPropagation()
		if (e.key === "Enter") {
			e.preventDefault()
			finish_rename()
		} else if (e.key === "Escape") {
			renaming = null
		}
	}

	function ask_delete(conv) {
		renaming = null
		confirming = conv.id
	}

	function confirm_delete(id) {
		confirming = null
		delete_chat(id)
	}

	const select_all = (el) => {
		el.focus()
		el.select()
	}

	/** A row whose own controls are out (renaming, or asking to be deleted) is
	 *  not a door to anything: the click belongs to the row that is asking. */
	function pick_row(conv) {
		if (renaming === conv.id || confirming === conv.id) return
		open(conv.id)
	}

	// ── Leaving the chat you are in ─────────────────────────────────────
	/** **A draft belongs to the chat it was typed in** (`lib/attach.js`'s tray
	 *  holds the chips): the App's `on_leave` fans the wipe out — the transients
	 *  of every surface, then `Composer.svelte`'s `drop()`. */
	function open(id) {
		clear_search()
		on_leave()
		switch_chat(id)
		if (narrow) sidebar_open.set(false)
	}

	function start_new() {
		clear_search()
		on_leave()
		new_chat()
		if (narrow) sidebar_open.set(false)
	}

	// ── Search (docs/tavla.md §3) ───────────────────────────────────────
	const SEARCH_DEBOUNCE = 120

	let query = ""
	/** The rows the box answered with, and the query they answer. */
	let hits = []
	let asked = ""
	let search_failed = false
	/** Which row Enter opens: the top hit until the arrows move. */
	let cursor = 0
	const tickets = latest()
	let search_timer = null

	$: searching = has_query(query)
	$: answered = is_answered(query, asked)

	function on_search_input() {
		// Typing takes the list back from the picker: one place, one answer, and
		// the last thing your hand touched is the one in front.
		picking = false
		clearTimeout(search_timer)
		// A ticket per keystroke: an answer for a query already typed past is
		// nobody's business when it lands.
		const ticket = tickets.take()
		const q = clean(query)
		if (!q) {
			clear_search()
			return
		}
		search_timer = setTimeout(() => ask(q, ticket), SEARCH_DEBOUNCE)
	}

	async function ask(q, ticket) {
		const answer = await search_chats(q)
		if (!tickets.current(ticket)) return
		hits = answer.hits
		asked = q
		search_failed = !answer.ok
		cursor = 0
	}

	/** Leave the search state: the empty input, the list as it was. */
	function clear_search() {
		clearTimeout(search_timer)
		tickets.take()
		query = ""
		hits = []
		asked = ""
		search_failed = false
		cursor = 0
	}

	/** The input's keymap, as a rule (`lib/search.js::search_key`): Escape
	 *  leaves the search, the arrows move the cursor, Enter opens the row it
	 *  stands on. */
	function on_search_key(e) {
		const what = search_key(e.key, hits, cursor)
		if (what === null) return
		e.preventDefault()
		if (what === "clear") clear_search()
		else if (what === "open") open(hits[cursor].id)
		else cursor = step(cursor, hits.length, what === "down" ? 1 : -1)
	}

	// ── The picker (`docs/tavla.md` §9 step 4) ────────────────────────
	/** The list is the panel's now (a room built from the roster, or the room
	 *  on screen edited). */
	let picking = false
	/** The box is being told: the picker's one button waits for its word. */
	let picking_busy = false
	/** A chat the box has not got yet: the picker starts a room instead of
	 *  adding to one. */
	$: fresh_room = ($transcript?.seq ?? 0) === 0
	/** Did *we* open the drawer for the panel? (`lib/picker.js`.) */
	let drew_drawer = false
	/** The chat the drawer's panel was started from: closing it drops the room
	 *  it made, not the chat you were in — the ✕ stands you back where you
	 *  were instead of leaving you in the empty one. A panel started from the
	 *  drawer's own list has none. */
	let picker_from = null

	/** The panel opens (`App.svelte`'s header `+`, the drawer's `+ New group`):
	 *  it lives in the drawer, so opening it opens the drawer — and `took` says
	 *  whether it was *we* who had to. */
	export function open_picker(from = null, took = took_drawer($sidebar_open)) {
		picker_from = from
		drew_drawer = took
		picking = true
		clear_search()
		load_people()
		sidebar_open.set(true)
	}

	/** The panel is done: the drawer it had to open for itself goes back
	 *  (`lib/picker.js::gives_drawer`). */
	function shut_picker_drawer() {
		if (gives_drawer(narrow, drew_drawer)) sidebar_open.set(false)
		drew_drawer = false
	}

	/** The ✕, and a confirm that landed: the panel goes, and the chat it was
	 *  started from stands you back (`lib/picker.js::stands_back`). */
	function close_picker() {
		picking = false
		shut_picker_drawer()
		if (stands_back(picker_from)) {
			switch_chat(picker_from)
			picker_from = null
		}
	}

	/** The drawer's one act on the list (`+ New group`, its row at the foot):
	 *  the panel opens in its ticks for a *fresh* room. Nothing about the chat
	 *  standing changes until a pick confirms it; the room it will make is a new
	 *  chat — the one you were in is what the ✕ stands you back in
	 *  (`picker_from`), not the empty one this path makes. */
	function start_group() {
		open_picker($current_id)
		on_leave()
		new_chat()
	}

	/** A dim row is a door: a person you have **no thread with yet** — their
	 *  one-to-one if one appeared while the drawer stood (`lib/rooms.js`), else
	 *  a fresh draft with them. **The draft is the safe half** — `store.js`'s
	 *  `start_room` holds the room on this device and the first send carries it,
	 *  so nothing is saved until you say something and no empty room appears on
	 *  anybody else's screen. */
	function pick_person(person) {
		const one = one_to_one_with($conversations, $me$, person)
		if (one) return open(one.id)
		clear_search()
		on_leave()
		new_chat()
		if (narrow) sidebar_open.set(false)
		start_room([person])
	}

	/** The box's own door — **always standing** while she has a name
	 *  (`lib/rooms.js`, `box_door`): a fresh thread with her, which is what
	 *  `+ New chat` used to be. **The box is a place to work, many threads**: the
	 *  thread rows above it continue ones you have, and this dim row is where
	 *  another begins. In a room with people she is the member the ticks keep
	 *  (`Picker.svelte`), answering when named (`lib/rooms.js`'s
	 *  `mention_hint`). */
	function pick_box() {
		start_new()
	}

	/**
	 * The room is the picker's now: a chat the box already has is edited on the
	 * spot — every member's devices hear it (the save's own ping) — and one it
	 * has not got yet holds the pickup here, where the next send carries it
	 * (`store.js`). A box that refused leaves the panel open: the toast says
	 * why, and the pick stands.
	 */
	async function confirm_picker(names, assistant) {
		picking_busy = true
		const view = await start_room(names, assistant)
		picking_busy = false
		if (view) {
			picking = false
			picker_from = null
			shut_picker_drawer()
		}
	}

	/** Escape, wherever the focus is: the picker comes first in the App's
	 *  ladder, and this answers whether it was standing. */
	export function escape() {
		if (!picking) return false
		close_picker()
		return true
	}

	onDestroy(() => {
		clearTimeout(search_timer)
	})
</script>

{#if narrow}
	<Takeover />
	<button class="sidebar-backdrop" on:click={() => sidebar_open.set(false)} aria-label="Close the drawer"></button>
{/if}
<!-- The notch classes only when it stands beside the chat: a takeover
     must not wear them (there is no gear in front of it to dodge). -->
<aside class="sidebar" class:serration-pad={!narrow} class:drawer={narrow}>
	<div class="sidebar-top" class:notch-clear={!narrow}>
		<!-- Search first — and the ✕ on a phone. The input is the one
		     thing a hand reaches for without looking, and it stays put
		     while its answers replace the list below; the list itself is
		     the people and the chats, with no compose mark in front of
		     them. -->
		<input
			class="conv-search"
			type="search"
			placeholder="Search chats"
			aria-label="Search chats"
			enterkeyhint="search"
			autocomplete="off"
			bind:value={query}
			on:input={on_search_input}
			on:keydown={on_search_key}
		/>
		{#if narrow}
			<button class="conv-act close" on:click={() => sidebar_open.set(false)} title="Close">✕</button>
		{/if}
	</div>
	<nav class="conv-list">
		{#if picking}
			<!-- The picker takes the list's place, the way the search's
			     answers do: one list, one answer, nothing to close
			     afterwards but the ✕. It has one mode — the ticks that build a
			     room — whether a room is being started (`+ New group`) or the
			     room on screen is edited (the header's faces). -->
			<Picker
				people={$people$}
				me={$me$}
				picked={$room.others}
				assistant={$assistant_name}
				assistant_in={$room.assistant}
				fresh={fresh_room}
				busy={picking_busy}
				on_confirm={confirm_picker}
				on_close={close_picker}
			/>
		{:else if searching}
			{#each hits as hit, i (hit.id)}
				{@const t = split(hit.title, asked)}
				{@const s = split(hit.snippet, asked)}
				{@const at = when(hit.at)}
				<div
					class="conv-item"
					class:active={hit.id === $current_id}
					class:cursor={i === cursor}
					role="button"
					tabindex="0"
					title={hit.title}
					on:click={() => open(hit.id)}
					on:keydown={(e) => e.key === "Enter" && open(hit.id)}
				>
					<span class="conv-text">
						<span class="conv-title">{t.before}{#if t.hit}<b>{t.hit}</b>{/if}{t.after}</span>
						{#if hit.snippet}<span class="conv-snippet">{s.before}{#if s.hit}<b>{s.hit}</b>{/if}{s.after}</span>{/if}
					</span>
					{#if hit.at}
						<time class="conv-at" datetime={at.datetime} title={at.title}>{at.text}</time>
					{/if}
				</div>
			{:else}
				<!-- Nothing while the answer is still coming: an empty
				     list is not the same thing as "nothing matches" — and
				     neither is said in words (`docs/ui/plan.md` §The chat's
				     own silence). A struck magnifier, its sentence in the
				     title. -->
				{#if answered && !search_failed}
					<div
						class="conv-mark"
						title="Nothing matches."
						role="img"
						aria-label="Nothing matches."
					>
						<svg viewBox="0 0 24 24" aria-hidden="true">
							<circle cx="10.5" cy="10.5" r="6.5" />
							<path d="M15.4 15.4 21 21" />
							<path d="M6.9 14.1 14.1 6.9" />
						</svg>
					</div>
				{/if}
			{/each}
			{#if answered && search_failed}
				<!-- A failure is never silent: the pulse stops and turns
				     amber — *won't come*, not *coming* — and the sentence
				     is the title, one hover away. -->
				<Wait off={true} said="Couldn't search just now." />
			{/if}
		{:else}
			<!-- The box has not answered the list yet (or cannot be
			     reached): a quiet pulse, not a sentence — an empty list is
			     "nothing yet" only after an answer, and words standing in
			     the flow are not this app's (`docs/ui/plan.md` §The chat's
			     own silence). A list the box answered empty stands as it
			     is: the doors under it are the invitation. Motion says
			     *coming*; stopped and amber, *won't come* — the words are
			     the title. -->
			{#if !$conversations.length && !$conversations_arrived}
				<Wait />
			{/if}
			{#each $conversations as conv (conv.id)}
				{@const row = row_view(conv, $me$, $current_id, front, $assistant_name)}
				{@const at = when(row.at)}
				<div
					class="conv-item"
					role="button"
					tabindex="0"
					class:active={conv.id === $current_id}
					class:box={row.box}
					class:confirming={confirming === conv.id}
					on:click={() => pick_row(conv)}
					on:keydown={(e) => e.key === "Enter" && pick_row(conv)}
				>
					{#if conv.running}
						<span class="conv-spinner" />
					{/if}
					{#if renaming === conv.id}
						<input
							class="conv-rename"
							bind:value={rename_text}
							use:select_all
							maxlength="80"
							placeholder={row.title}
							on:keydown={rename_key}
							on:blur={finish_rename}
							on:click|stopPropagation
						/>
					{:else if confirming === conv.id}
						<span class="conv-title">Delete this chat?</span>
						<button class="conv-act yes" on:click|stopPropagation={() => confirm_delete(conv.id)}>Delete</button>
						<button class="conv-act" on:click|stopPropagation={() => (confirming = null)}>Keep</button>
					{:else}
						{#if row.box && $assistant_name}
							<!-- The box's own thread wears its mark (`lib/rooms.js`,
							     `box_thread`): Lyra's chats read as Lyra's at a
							     glance, which is what a chat with the box stops being
							     — an indirection of its own. -->
							<UserImg size={22} user={$assistant_name} />
						{/if}
						{#if row.dot}
							<!-- The member's own dot (`docs/tavla.md` §5): the box's
							     `unread`, cleared the moment this device says what it
							     has rendered. -->
							<span class="conv-dot" role="img" aria-label="Unread" />
						{/if}
						<span class="conv-text">
							<span class="conv-title">{row.title}</span>
							{#if row.preview}<span class="conv-preview">{row.preview}</span>{/if}
						</span>
						{#if row.at}
							<!-- When, at the row's outer edge (`Summary.last`, §3) — a
							     date, not "ago" (`docs/ui/plan.md` §The chat's own
							     silence); the instant and the hover are `lib/time.js`'s
							     one rule. -->
							<time class="conv-at" datetime={at.datetime} title={at.title}>{at.text}</time>
						{/if}
						<span class="conv-acts">
							<button
								class="conv-act"
								title={conv.running ? "Still answering" : "Rename"}
								disabled={conv.running}
								on:click|stopPropagation={() => start_rename(conv)}
							>✎</button>
							<button class="conv-act" title="Delete" on:click|stopPropagation={() => ask_delete(conv)}>✕</button>
						</span>
					{/if}
				</div>
			{/each}
			<!-- **Everyone you can talk to is a row.** The box's own door
			     stands **always** (`lib/rooms.js`, `box_door`): her threads are
			     the rows above, and this dim one — no second line, no time, no
			     acts — is where another begins, because the box is a place to
			     work, many threads. The roster's people are doors only while you
			     have no thread with them (`threadless`): a one-to-one with a
			     person is one thread by nature; hers are not. A roster that
			     failed is never silent (`docs/ui/plan.md` §The chat's own
			     silence). -->
			{#if box_door($assistant_name)}
				<div
					class="conv-item door box"
					role="button"
					tabindex="0"
					title={`New thread with ${$assistant_name}`}
					on:click={pick_box}
					on:keydown={(e) => e.key === "Enter" && pick_box()}
				>
					<UserImg size={22} user={$assistant_name} />
					<span class="conv-text"><span class="conv-title">{$assistant_name}</span></span>
				</div>
			{/if}
			{#if $people$.state === "failed"}
				<p class="conv-empty">Couldn't load people just now.</p>
			{:else if $conversations_arrived}
				{#each doors as person (person.user)}
					<div
						class="conv-item door"
						role="button"
						tabindex="0"
						title={person.user}
						on:click={() => pick_person(person.user)}
						on:keydown={(e) => e.key === "Enter" && pick_person(person.user)}
					>
						<UserImg size={22} user={person.user} photo={person.photo} />
						<span class="conv-text"><span class="conv-title">{person.user}</span></span>
					</div>
				{/each}
			{/if}
			<!-- The one row that is not a chat: a room put together from the
			     roster, which is the act the pencil used to hide. It keeps
			     the picker's own last row and its words (`+ New group`), and
			     it stands at the list's foot whether the list is long or
			     short. -->
			<div
				class="conv-item new-group"
				role="button"
				tabindex="0"
				title="New group"
				on:click={start_group}
				on:keydown={(e) => e.key === "Enter" && start_group()}
			>
				<span class="group-mark" aria-hidden="true">+</span>
				<span class="conv-text"><span class="conv-title">New group</span></span>
			</div>
		{/if}
	</nav>
</aside>

<style>
	/* ── The dot: the box's unread, cleared by the read scene ─────────── */
	:global(main.tavla) .sidebar .conv-dot {
		flex: 0 0 auto;
		width: 0.45rem;
		height: 0.45rem;
		margin: 0 0.1rem;
		border-radius: 999px;
		background: #d0a34c;
	}

	/* ── Search: the input on top ────────────────────────────────────── */

	/* The row's second line: what was last said (`Summary.last`), dim under the
	   name — clipped to one line like the name itself. */
	:global(main.tavla) .sidebar .conv-preview {
		font-size: 0.75rem;
		opacity: 0.6;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	/* A door — a person you have no thread with yet, and the box while she has
	   none: the same row, dim, with no second line and no time, so it reads as
	   an entrance and never as a chat you already have. */
	:global(main.tavla) .sidebar .conv-item.door {
		opacity: 0.5;
	}

	:global(main.tavla) .sidebar .conv-item.door:hover,
	:global(main.tavla) .sidebar .conv-item.door:focus-visible {
		opacity: 0.9;
	}

	/* The one row that is not a chat, at the list's foot: a plus in a disc where
	   the faces are, so it reads as the one thing here that makes a new list. */
	:global(main.tavla) .sidebar .conv-item.new-group {
		margin-top: auto;
		opacity: 0.65;
	}

	:global(main.tavla) .sidebar .conv-item.new-group:hover,
	:global(main.tavla) .sidebar .conv-item.new-group:focus-visible {
		opacity: 1;
	}

	:global(main.tavla) .sidebar .conv-item .group-mark {
		flex: 0 0 auto;
		display: flex;
		align-items: center;
		justify-content: center;
		width: 22px;
		height: 22px;
		box-sizing: border-box;
		border: 1px solid var(--border, #526980);
		border-radius: 999px;
		font-size: 0.8rem;
		line-height: 1;
	}

	/* A list not yet answered is a pulse, not a sentence (`docs/ui/plan.md`
	   §The chat's own silence): motion says *coming*; stopped and amber says
	   *won't come*, and the words wait in the title. The pulse is drawn once
	   (`Wait.svelte`), which carries this rule with it. */

	/* "Nothing matches": a struck magnifier, its sentence in the title. */
	:global(main.tavla) .conv-mark {
		display: flex;
		justify-content: center;
		margin: 1.6rem 0.5rem;
		opacity: 0.45;
	}

	:global(main.tavla) .conv-mark svg {
		width: 1.5rem;
		height: 1.5rem;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.7;
		stroke-linecap: round;
	}

	:global(main.tavla) .sidebar .conv-search {
		flex: 1;
		min-width: 0;
		box-sizing: border-box;
		margin: 0;
		padding: 0.35rem 0.55rem;
		font: inherit;
		font-size: 0.85rem;
		color: inherit;
		background: var(--background-body, #202b38);
		border: 1px solid var(--border, #526980);
		border-radius: 0.4rem;
		outline: none;
	}

	:global(main.tavla) .sidebar .conv-search:focus {
		border-color: #d0a34c;
	}

	/* A result row is a title over an excerpt, with the time beside them. */
	:global(main.tavla) .sidebar .conv-text {
		flex: 1;
		min-width: 0;
		display: flex;
		flex-direction: column;
		gap: 0.05rem;
	}

	:global(main.tavla) .sidebar .conv-text .conv-title {
		flex: 0 0 auto;
	}

	:global(main.tavla) .sidebar .conv-snippet {
		font-size: 0.75rem;
		opacity: 0.6;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	:global(main.tavla) .sidebar .conv-at {
		flex-shrink: 0;
		align-self: flex-start;
		font-size: 0.7rem;
		opacity: 0.5;
	}

	/* The match, wherever it is in the row. */
	:global(main.tavla) .sidebar .conv-item b {
		font-weight: 600;
		color: #d0a34c;
	}

	/* Where the arrows stand; the top hit until they move. */
	:global(main.tavla) .sidebar .conv-item.cursor {
		opacity: 1;
		background: var(--background-body, #202b38);
	}


</style>