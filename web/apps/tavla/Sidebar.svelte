<script>
	/**
	 * **The drawer** — one list, whichever of the household / the box's own
	 * threads is standing in it.
	 *
	 * The owner's ruling (2026-09-27): the drawer is **one switcher over two
	 * partitions by who you are talking to** (`lib/rooms.js`: `people_rows` /
	 * `lyra_rows`). *People* is the household's roster — one row per person,
	 * always standing, the channel you have with them where there is one and a
	 * fresh draft where there is not — and *Lyra* is the box's own threads,
	 * each reading its own name. A person's row opens or starts their chat; a
	 * group is a chat you are in that you add people to from its own header
	 * (the picker's one remaining door), so the drawer has no `+ New group` and
	 * no dim doors left (`threadless` and the second-class row shape went with
	 * the ruling). The switcher that moves the list is `Switcher.svelte`,
	 * placed by **touch**; the list below is the same `{#each}` whichever tab stands.
	 *
	 * **On a phone this *is* the screen** (the owner's ruling, 2026-09-27: *touch
 * goes to chat, back goes to list*): it opens in front — the app's home — at
 * the whole width, the chat behind it standing down rather than peeking out
 * from under a panel. A tap on a row enters the chat (`enter_chat`,
 * `store/room.js`: the chat takes the screen and the browser's own back lands
 * on the list again), and the chat header's back mark is that same road. There
 * is no ✕ and no backdrop: home has nothing to close. On a **desk** — a fine
 * pointer, at every width — the same aside is a column beside the chat, and a
 * pick leaves it standing.
 *
 * The search's answers *replace* the list while there is a query in it: one
	 * list, one place to look, nothing to close afterwards (the finding is the
	 * box's, `store.js`'s `search_chats`; this side owns the query, the ticket
	 * that makes only the newest answer count, and where the cursor stands —
	 * `lib/search.js`, tested bare). **The field filters the list you are in**:
	 * People is local by name (the household is all here, `people_matching`),
	 * Lyra asks the box and narrows its answers to her threads (`lyra_hits`).
	 *
	 * **The query lives here, so closing the drawer ends it** (§2 trap 5): the
	 * drawer is destroyed while it is shut, the list reopens as the list of
	 * chats, and that is the decided behaviour, not an inheritance — navigation
	 * already cleared the search (`open`, `start_new`). The destination you
	 * left the drawer in is not forgotten: `drawer_tab` lives in the store,
	 * beside the drawer's own toggle.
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
		drawer_tab, drop_pickup, enter_chat, hold_room, load_people, me$, new_chat, people$,
		rename_chat, room, row_view, search_chats, sidebar_open, start_room, switch_chat,
		transcript,
	} from "./store.js"
	import { phone } from "./lib/env.js"
	import { gives_drawer, took_drawer } from "./lib/picker.js"
	import {
		face_of, LYRA, lyra_hits, lyra_rows, one_to_one_with, others, PEOPLE,
		people_matching, people_rows,
	} from "./lib/rooms.js"
	import {
		clean, has_query, is_answered, latest, search_key, split, step,
	} from "./lib/search.js"
	import { when } from "./lib/time.js"
	import Picker from "./Picker.svelte"
	import ConvRow from "./ConvRow.svelte"
	import Switcher from "./Switcher.svelte"
	import LyraMark from "./LyraMark.svelte"
	import UserImg from "@comps/UserImg.svelte"
	import Wait from "./Wait.svelte"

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

	// ── The list's two partitions (`docs/tavla.md` §3) ────────────────
	/** The destination in force (`store.js`'s `drawer_tab`) and the rows the
	 *  tab's own rule answers with: People is **one row per person, always
	 *  standing** (`people_rows`), Lyra the box's own threads (`lyra_rows`).
	 *  **The partitions are absolute** (the owner's ruling): a thread of hers
	 *  never stands among people, and a person's or a group's row never stands
	 *  among her threads — the strip switches which half you are looking at, it
	 *  never filters one into the other. A conversation is decided by who is in
	 *  it (`lib/rooms.js`'s own rules), and nothing rides between the halves. */
	$: tab = $drawer_tab
	$: people = people_rows($conversations, $people$?.list, $me$, $assistant_name)
	$: lyra = lyra_rows($conversations, $me$, $assistant_name)
	$: rows = tab === LYRA ? lyra : people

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

	function ask_delete(conv) {
		renaming = null
		confirming = conv.id
	}

	function confirm_delete(id) {
		confirming = null
		delete_chat(id)
	}

	// ── Leaving the chat you are in ─────────────────────────────────────
	/** **A draft belongs to the chat it was typed in** (`lib/attach.js`'s tray
	 *  holds the chips): the App's `on_leave` fans the wipe out — the transients
	 *  of every surface, then `Composer.svelte`'s `drop()`. */
	function open(id) {
		clear_search()
		on_leave()
		switch_chat(id)
		if ($phone) enter_chat()
	}

	function start_new() {
		clear_search()
		on_leave()
		new_chat()
		if ($phone) enter_chat()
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
	/** The People tab's search: the rows by name, locally (`people_matching`)
	 *  — the household is all here, nobody to ask. */
	$: people_found = people_matching(people, query)
	/** The Lyra tab's: the box's own answers, narrowed to her threads
	 *  (`lyra_hits` — this tab's partition of what the box found). */
	$: lyra_found = lyra_hits(hits, $conversations, $me$)
	/** The rows the list draws, whichever the tab and the query. */
	$: listed = tab === PEOPLE && searching ? people_found : rows

	function on_search_input() {
		// Typing takes the list back from the picker: one place, one answer, and
		// the last thing your hand touched is the one in front.
		if (picking) leave_picker()
		clearTimeout(search_timer)
		// **The field filters the list you are in**: the People rows are all
		// here already, so only Lyra has a box to ask.
		const q = clean(query)
		if (tab !== LYRA || !q) {
			forget_hits()
			return
		}
		// A ticket per keystroke: an answer for a query already typed past is
		// nobody's business when it lands.
		const ticket = tickets.take()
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

	/** The box's answers belong to the Lyra tab's query: leaving it takes them,
	 *  and a ticket with them, so an answer still in the air cannot land on
	 *  nobody's list. */
	function forget_hits() {
		tickets.take()
		hits = []
		asked = ""
		search_failed = false
		cursor = 0
	}

	/** Leave the search state: the empty input, the list as it was. */
	function clear_search() {
		clearTimeout(search_timer)
		forget_hits()
		query = ""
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

	/** The switcher's own tap: the destination changes, the panel standing over
	 *  the list goes (a pick belongs to the list you were leafing through —
	 *  holding is not resolving, so the pick stays with the chat it was made
	 *  for), and the query stands — it is answered by whichever list you land
	 *  in, so Lyra is asked for it again. */
	function pick_tab(next) {
		if (next === tab && !picking) return
		if (picking) leave_picker()
		drawer_tab.set(next)
		if (next === LYRA && has_query(query)) on_search_input()
	}

	// ── The picker (`docs/tavla.md` §9 step 4) ────────────────────────
	/** The list is the panel's now: the room on screen, edited — the picker has
	 *  one mode, and its one door is the header's `+` (the owner's ruling: a
	 *  group is a chat you are in that you add people to from its own header). */
	let picking = false
	/** The box is being told: the picker's one button waits for its word. */
	let picking_busy = false
	/** A chat the box has not got yet (its transcript has no seq): a pick for
	 *  one is only *held* here (`arm_pick`), and the first send carries it. */
	$: unborn = ($transcript?.seq ?? 0) === 0
	/** Did *we* open the drawer for the panel? (`lib/picker.js`.) */
	let drew_drawer = false

	/** The panel opens (`App.svelte`'s header `+`): it lives in the drawer, so
	 *  opening it opens the drawer — and `took` says whether it was *we* who
	 *  had to. */
	export function open_picker(took = took_drawer($sidebar_open)) {
		drew_drawer = took
		picking = true
		clear_search()
		load_people()
		sidebar_open.set(true)
	}

	/** The panel is done: the drawer it had to open for itself goes back
	 *  (`lib/picker.js::gives_drawer`). */
	function shut_picker_drawer() {
		if (gives_drawer($phone, drew_drawer)) sidebar_open.set(false)
		drew_drawer = false
	}

	/** The panel goes without the ✕'s bookkeeping (a tab tap, or a query typed
	 *  over it): the drawer stays where it is, and the pick the ticks held stays
	 *  with the chat it was made for — holding is not resolving (`arm_pick`). */
	function leave_picker() {
		picking = false
		drew_drawer = false
	}

	/** **The ✕ is not a confirm** (the owner's ruling): the panel goes, the
	 *  drawer it had to open for itself goes back with it, and the pick its
	 *  ticks held is let go (`store/room.js`'s `drop_pickup` — a room the box
	 *  already has was never held at all, `arm_pick`). */
	function close_picker() {
		picking = false
		drop_pickup()
		shut_picker_drawer()
	}

	/** **A person's row is the door to their chat**: the channel you have with
	 *  them if one appeared while the drawer stood (`lib/rooms.js`,
	 *  `one_to_one_with`), else a fresh draft with them. **The draft is the safe
	 *  half** — `store.js`'s `start_room` holds the room on this device and the
	 *  first send carries it, so nothing is saved until you say something and no
	 *  empty room appears on anybody else's screen. **A person's own chat begins
	 *  with the two of you**: her place is an argument and never a default (the
	 *  owner's report — a tap on a name used to start the chat with the box
	 *  already in it), and asking for her is the header's `+`
	 *  (`Picker.svelte`'s ticks). */
	function pick_person(person) {
		const one = one_to_one_with($conversations, $me$, person)
		if (one) return open(one.id)
		clear_search()
		on_leave()
		new_chat()
		if ($phone) enter_chat()
		start_room([person], false)
	}

	// **The pick as it is made** (`Picker.svelte`'s `on_tick`) — the chat behind
	// the panel is the room being built. It is only *held* for a room the box has
	// not got yet (`store/room.js`'s `hold_room`: no request, nothing saved, the
	// first send carries it), which is what lets the draft in the pane show its
	// people and whether the box is in it. **Holding is not resolving:** the
	// confirm does that (`start_room` — the channel you already have with a
	// person, the PATCH on a room the box has), and a tick that switched chats
	// or PATCHed a room would move the ground under the hand that is picking.
	function arm_pick(names, assistant) {
		if (unborn) hold_room(names, assistant)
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

{#if $phone}
	<!-- **The machine's berth while the list owns the screen.** The list is the
	     phone's whole screen (a takeover, `docs/ui/chrome.md`), and the corner it
	     leaves free is the **top-right**: its floor is the switcher — two
	     destinations and the lit rule that marks the one in force — so the gear
	     cannot stand on it, and the search field's right end is the one place on
	     the list with no word and no mark in it (the berthed gear takes no taps,
	     `Machine.svelte`, so the field still takes them). It is the machine's own
	     side too: tavla's registry entry asks for the right corner, and that is
	     where the gear parks on this island — a berth one short trip away. -->
	<Takeover edge="top" align="end" />
{/if}
<!-- Neither notch class nor berth's dodge here: the gear's corner is tavla's
     right one (`corner`, `@stores/registry`), so the drawer's own edge is free
     — and a takeover must wear no notch class anyway (docs/ui/chrome.md). -->
<aside class="sidebar" class:serration-pad={!$phone}>
	<!-- **The drawer's head** (`Switcher.svelte`): the two destinations,
	     `People | Lyra` — the list column's own switch at its top, and the
	     thumb line under the list on a touch screen (`index.scss` places it by
	     the pointer; the words are a destination switcher — the drawer's own
	     head, not the chat's). One component, and one list below it. -->
	<Switcher {tab} assistant={$assistant_name} on_pick={pick_tab} />
	<div class="sidebar-top">
		<!-- Search first. The input is the one thing a hand reaches for
		     without looking, and it stays put while its answers replace the
		     list below; the list itself is the people and the chats, with no
		     compose mark in front of them. -->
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
	</div>
	<nav class="conv-list">
		{#if picking}
			<!-- The picker takes the list's place, the way the search's
			     answers do: one list, one answer, nothing to close
			     afterwards but the ✕. It has one mode — the ticks that build a
			     room — and one door into it, the header's own faces: the room on
			     screen is the room being edited. -->
			<Picker
				people={$people$}
				me={$me$}
				picked={$room.others}
				assistant={$assistant_name}
				assistant_in={$room.assistant}
				busy={picking_busy}
				on_tick={arm_pick}
				on_confirm={confirm_picker}
				on_close={close_picker}
			/>
		{:else if searching && tab === LYRA}
			<!-- **Lyra's search is the box's** (`search_chats`, `docs/tavla.md`
			     §3): her answers, narrowed to her threads — this tab is hers,
			     and a person's chat is not here to find. -->
			{#each lyra_found as hit, i (hit.id)}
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
			<!-- **The list you are in.** People's is the household
			     (`people_rows`), Lyra's the box's own threads (`lyra_rows`); a
			     query in the field filters the one you are leafing through —
			     locally in People (`people_matching`) — and never one tab's
			     rows standing in the other. A list the box has not answered
			     (or cannot be reached) is a quiet pulse, not a sentence: motion
			     says *coming*; stopped and amber, *won't come* — the words are
			     the title. -->
			{#if !searching && !$conversations.length && !$conversations_arrived}
				<Wait />
			{/if}
			{#if searching && !listed.length}
				<!-- Nothing matches: a struck magnifier, its sentence in the
				     title (`docs/ui/plan.md` §The chat's own silence). -->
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
			{#each listed as r (r.key)}
				{#if r.conv}
					{@const row = row_view(r.conv, $me$, $current_id, front, r.title)}
					{@const who = others(r.conv.members, $me$)[0] ?? ""}
					<ConvRow
						conv={r.conv}
						{row}
						{who}
						photo={face_of(who, $people$.list).photo}
						assistant={$assistant_name}
						me={$me$}
						active={r.conv.id === $current_id}
						renaming={renaming === r.conv.id}
						confirming={confirming === r.conv.id}
						bind:rename_text
						on_open={() => open(r.conv.id)}
						on_rename={() => start_rename(r.conv)}
						on_rename_end={finish_rename}
						on_rename_cancel={() => (renaming = null)}
						on_ask_delete={() => ask_delete(r.conv)}
						on_delete={() => confirm_delete(r.conv.id)}
						on_keep={() => (confirming = null)}
					/>
				{:else}
					<!-- A **fresh row**, and there is no chat on it: a person you
					     have **no channel with yet** — a tap starts the draft
					     `store.js` holds until the first send carries it, nothing
					     saved before then — or the box's own new-thread row at her
					     tab's foot (a tap opens an empty thread of hers,
					     `lib/rooms.js::lyra_rows`). Face and name only: no second
					     line, no time, no dot, no acts, because there is no
					     conversation to say them about. -->
					<div
						class="conv-item fresh"
						class:new-thread={r.draft}
						role="button"
						tabindex="0"
						title={r.title}
						on:click={() => (r.draft ? start_new() : pick_person(r.user))}
						on:keydown={(e) =>
							e.key === "Enter" && (r.draft ? start_new() : pick_person(r.user))}
					>
						{#if r.draft}
							<LyraMark size={22} />
						{:else}
							<UserImg size={22} user={r.user} photo={r.photo} />
						{/if}
						<span class="conv-text"><span class="conv-title">{r.title}</span></span>
					</div>
				{/if}
			{/each}
			<!-- A roster that failed is never silent (`docs/ui/plan.md`): the
			     people you already have a chat with are still rows above, and
			     the ones this cannot know about say so. -->
			{#if tab === PEOPLE && $people$.state === "failed"}
				<p class="conv-empty">Couldn't load people just now.</p>
			{/if}
		{/if}
	</nav>
</aside>

<style>
	/* ── Search: the input on top ────────────────────────────────────── */

	/* A **fresh row** — a person you have no channel with yet, and the box's own
	   new-thread row: face and name only, no second line and no time, because
	   there is no chat on it yet. It is a row like any other (no dim second
	   class, no door): a tap is how the chat begins. */

	/* The box's own new-thread row stands at her list's foot: the box is a
	   place to work, many threads, and this row is where another begins
	   (`lib/rooms.js::lyra_rows`). */
	:global(main.tavla) .sidebar .conv-item.new-thread {
		margin-top: auto;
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

	/* A result row is a title over an excerpt, with the time beside them —
	   the shape itself lives in the drawer's sheet (`index.scss`, `.conv-text`
	   and `.conv-at`), because the chats' rows (`ConvRow.svelte`) draw it too. */

	:global(main.tavla) .sidebar .conv-snippet {
		font-size: 0.75rem;
		opacity: 0.6;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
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